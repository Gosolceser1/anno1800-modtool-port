//! English integration tests for the AutoIt export/output builder and
//! splitter-export port (`modtool_features::export`).
//!
//! Synthetic fixtures cover every ported function and the defect fixes.
//! Real-data tests use the read-only retail extraction in `target/retail-live`
//! and the shipped `ModTool_5.5/ModTool` distributions and skip gracefully
//! when those folders are absent.  Nothing is written outside `tempfile`
//! directories (or the test-local scratch folder `target/tmp/export-port/`).

use std::fs;
use std::path::{Path, PathBuf};

use modtool_anno::legacy_split::LocalSource;
use modtool_core::asset_xml::{Document, NodeId};
use modtool_features::buildmenu::{
    BuildMenuList, BuildMenuRow, FactoryTierData, InsertMode, NameTable, PoolListRow, Tier1Branch,
    Tier2Branch,
};
use modtool_features::export::{
    AssetType, ChainOutputRequest, ExportError, ExportLayout, ExportOutputs, ExportPlan,
    ExportRequest, ExportTemplatesOptions, ExtraResource, InstallOptions, LanguagesRequest,
    ModInfo, ModInfoRequest, ModToolData, ModelDimensions, ModelRequest, OverwritePolicy,
    PRODUCT_STORAGE_LIST_GUID, SaveXml, SplitAssetsOptions, SplitTemplateList,
    TriggerExportRequest, add_file, add_file_documents, asset_type, build_mod, derive_export_names,
    export_templates, find_t_all_wrapper, fix_model, get2_val, is_asset_valid, make_json,
    make_json_file, merge_xml, modtool_xml, output_model, plan_export, product_icon_filename,
    product_list_modops, region_string, region_suffix, render_export_outputs,
    restore_standard_template_filter, scan_duplicate_guids, sorter_prefix, split_assets,
    split_template_filter_path, vehicle_skin_language_entries, write_modinfo_file,
    write_modtool_data, xget_model_string,
};
use modtool_features::translation::{GameTextDictionary, MOD_GUI_DIR};
use modtool_features::triggers::{
    TriggerMode, TriggerNames, TriggerOutputOptions, TriggerState, TriggerTarget,
};
use modtool_mods::compiler::LegacyEditor;
use modtool_mods::guid::{Guid, GuidRegistry};
use modtool_mods::store::InstallAction;

// ---------------------------------------------------------------------------
// Helpers and synthetic fixtures
// ---------------------------------------------------------------------------

fn workspace_root() -> Option<PathBuf> {
    let mut dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    loop {
        if dir.join("ModTool_5.5").join("ModTool").is_dir() && dir.join("Cargo.toml").is_file() {
            return Some(dir);
        }
        if !dir.pop() {
            return None;
        }
    }
}

fn real_app_dir() -> Option<PathBuf> {
    let app = workspace_root()?.join("ModTool_5.5").join("ModTool");
    app.join("bin")
        .join("assetsplit.txt")
        .is_file()
        .then_some(app)
}

fn retail_live() -> Option<PathBuf> {
    let root = workspace_root()?.join("target").join("retail-live");
    root.join("data/config/export/main/asset/assets.xml")
        .is_file()
        .then_some(root)
}

fn write_file(path: &Path, content: impl AsRef<[u8]>) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create fixture parent");
    }
    fs::write(path, content).expect("write fixture");
}

fn read_text(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn parse_file(path: &Path) -> Document {
    let bytes = fs::read(path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
    Document::parse_bytes(&bytes)
        .unwrap_or_else(|error| panic!("parse {}: {error}", path.display()))
}

fn parse_text(text: &str) -> Document {
    Document::parse(text).expect("parse XML text")
}

fn modops_of(document: &Document) -> Vec<NodeId> {
    let root = document.root_element().expect("root element");
    document
        .child_elements(root)
        .filter(|&child| document.name(child) == Some("ModOp"))
        .collect()
}

fn path_text_of(document: &Document, node: NodeId, path: &[&str]) -> Option<String> {
    document
        .path_text(node, path)
        .map(|value| value.trim().to_owned())
}

fn asset_guid_of(document: &Document, modop: NodeId) -> Option<String> {
    path_text_of(document, modop, &["Asset", "Values", "Standard", "GUID"])
}

fn dictionary(pairs: &[(&str, &str)]) -> GameTextDictionary {
    let mut dictionary = GameTextDictionary::new();
    for (guid, text) in pairs {
        dictionary.add_text(guid, text);
    }
    dictionary
}

fn trigger_names(pairs: &[(&str, &str)]) -> TriggerNames {
    let mut names = TriggerNames::new();
    for (guid, text) in pairs {
        names.insert(Guid::parse(guid).expect("numeric trigger name GUID"), *text);
    }
    names
}

/// Minimal app folder for export tests: `res/modtool.tag`, the real chain
/// templates when the distribution is present (else a synthetic equivalent),
/// and the standard directories.
fn test_app(temp: &tempfile::TempDir) -> PathBuf {
    let app = temp.path().join("app");
    fs::create_dir_all(app.join("res")).unwrap();
    fs::create_dir_all(app.join("EditorFiles/_tAll")).unwrap();
    fs::create_dir_all(app.join("bin")).unwrap();
    fs::create_dir_all(app.join("modgraphics")).unwrap();
    write_file(&app.join("res/modtool.tag"), b"[ModTool]\r\n");
    if let Some(real) = real_app_dir() {
        for name in ["chain_add.xml", "chain_replace.xml"] {
            let source = real.join("res").join(name);
            if source.is_file() {
                fs::copy(&source, app.join("res").join(name)).unwrap();
            }
        }
    }
    if !app.join("res/chain_add.xml").is_file() {
        write_file(&app.join("res/chain_add.xml"), SYNTH_CHAIN_ADD);
    }
    if !app.join("res/chain_replace.xml").is_file() {
        write_file(&app.join("res/chain_replace.xml"), SYNTH_CHAIN_REPLACE);
    }
    app
}

fn layout_for(app: &Path, new_mods: &Path) -> ExportLayout {
    ExportLayout::new(app)
        .with_new_mods_dir(new_mods)
        .with_author("Test Author")
        .with_version("24.10.2022")
}

const SYNTH_CHAIN_ADD: &str = r#"  <ModOp GUID="500029" Type="addNextSibling">
    <Asset>
      <Template>ProductionChain</Template>
      <Values>
        <Standard>
          <GUID>@guid</GUID>
          <Name>production chain</Name>
          <IconFilename>@icon</IconFilename>
        </Standard>
        <ProductionChain>
          <Building>@building</Building>
          @tiers
        </ProductionChain>
        <Locked/>
      </Values>
    </Asset>
  </ModOp>
"#;

const SYNTH_CHAIN_REPLACE: &str = r#"  <ModOp GUID="@guid" Type="replace" Path='/'>
    <Asset>
      <Template>ProductionChain</Template>
      <Values>
        <Standard>
          <GUID>@guid</GUID>
          <Name>production chain</Name>
          <IconFilename>@icon</IconFilename>
        </Standard>
        <ProductionChain>
          <Building>@building</Building>
          @tiers
        </ProductionChain>
        <Locked/>
      </Values>
    </Asset>
  </ModOp>
"#;

const ICON_BYTES: &[u8] = b"\x89PNG\r\n\x1a\nsynthetic-icon-bytes";

/// Synthetic asset body shared by the save fixtures.
fn asset_body(guid: &str, template: &str, name: &str, desc_guid: &str) -> String {
    format!(
        r#"<Asset>
<Template>{template}</Template>
<Values>
<Standard>
<GUID>{guid}</GUID>
<Name>{name}</Name>
<IconFilename>data/modgraphics/icons/icon_test.png</IconFilename>
<InfoDescription>{desc_guid}</InfoDescription>
</Standard>
<Object>
<Variations>
<Item>
<Filename>data/graphics/test/model.cfg</Filename>
</Item>
</Variations>
</Object>
</Values>
</Asset>"#
    )
}

fn save_with_asset(guid: &str, asset: &str) -> String {
    save_with_asset_anchor(guid, asset, "114341")
}

fn save_with_asset_anchor(guid: &str, asset: &str, anchor: &str) -> String {
    let numeric: u64 = guid.parse().unwrap_or(0);
    let op = if numeric >= 1_400_000_000 {
        format!("GUID='{anchor}' Type=\"addNextSibling\"")
    } else {
        format!("GUID='{guid}' Type=\"Replace\" Path=\"/\"")
    };
    format!("<!-- Author: Test Author -->\n<ModOps>\n<ModOp {op}>\n{asset}\n</ModOp>\n</ModOps>\n")
}

/// Synthetic factory save: new GUID `1400001000`, name, icon, description GUID.
fn factory_save() -> String {
    // SAVEFACTORY7 uses the farm/factory anchor 100451 for new assets.
    save_with_asset_anchor(
        "1400001000",
        &asset_body(
            "1400001000",
            "FactoryBuilding7",
            "Test Factory",
            "1400001002",
        ),
        "100451",
    )
}

fn factory_registry() -> GuidRegistry {
    let mut registry = GuidRegistry::with_legacy_reservations();
    for guid in ["1400001000", "1400001001", "1400001002"] {
        registry.insert_str(guid, "test fixture").unwrap();
    }
    registry
}

fn begin_trigger_state() -> TriggerState {
    let object = Guid::parse("1010266").unwrap();
    TriggerState {
        mode: TriggerMode::Objects,
        unhide_object: TriggerTarget::with_amount(object, 1),
        unlock_object: TriggerTarget::with_amount(object, 1),
        unhide_population: TriggerTarget::EMPTY,
        unlock_population: TriggerTarget::EMPTY,
    }
}

fn factory_request(temp: &tempfile::TempDir) -> ExportRequest {
    let app = test_app(temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    let icon = temp.path().join("icon.png");
    write_file(&icon, ICON_BYTES);
    // Model source folder under the app's modgraphics cache.
    write_file(
        &app.join("modgraphics/data/graphics/test/model.cfg"),
        b"<Model>\n  <ADJUST_TO_TERRAIN_HEIGHT>\n</Model>\n",
    );
    write_file(
        &app.join("modgraphics/data/graphics/test/model.ifo"),
        b"<Info>\n  <Foo>bar</Foo>\n</Info>\n<Trailing>kept</Trailing>\n",
    );
    write_file(
        &app.join("modgraphics/data/graphics/test/texture.dds"),
        b"fake texture",
    );

    let mut request =
        ExportRequest::new(layout, LegacyEditor::Factory, "Test Factory", "1400001000")
            .with_description("A test factory", "1400001002")
            .with_region("Moderate")
            .with_save_xml(factory_save())
            .with_names(NameTable::from_pairs([
                ("1400001000", "Test Factory"),
                ("1010192", "Brick"),
                ("1010207", "Clay"),
                ("1010205", "Water"),
            ]))
            .with_guid_registry(factory_registry())
            .with_icon(&icon)
            .with_model(ModelRequest {
                model_path: "data/graphics/test/model.cfg".to_owned(),
                dimensions: ModelDimensions::new(4.0, 6.0).unwrap(),
                zero_terrain_height: true,
                copy_graphics_folder: true,
                add_build_blocker: true,
            })
            .with_languages(LanguagesRequest {
                dictionary: dictionary(&[
                    ("1400001000", "Test Factory"),
                    ("1400001001", "Brick Chain"),
                    ("1400001002", "A test factory"),
                ]),
                output_guid: "1400001001".to_owned(),
                ..LanguagesRequest::default()
            })
            .with_modinfo(ModInfoRequest::default())
            .with_install(InstallOptions {
                target: Some(temp.path().join("game/mods")),
                backup_existing: false,
                dry_run: false,
            });
    request.outputs = ExportOutputs {
        chain: Some(ChainOutputRequest {
            icon: "data/modgraphics/icons/icon_test_factory.png".to_owned(),
            chain_guid: "1400001001".to_owned(),
            tiers: FactoryTierData {
                branches: vec![Tier1Branch {
                    building: "1010192".to_owned(),
                    tier2: vec![Tier2Branch {
                        building: "1010207".to_owned(),
                        tier3: vec!["1010205".to_owned()],
                    }],
                }],
            },
        }),
        pools: vec![PoolListRow {
            name: "112790".to_owned(),
            guid: "112790".to_owned(),
        }],
        build_menu: Some(BuildMenuList {
            rows: vec![BuildMenuRow {
                menu_name: "Test Menu".to_owned(),
                position_label: "before".to_owned(),
                object_name: "Test Factory".to_owned(),
                menu_id: "112790".to_owned(),
                position_id: "1010207".to_owned(),
                mode: InsertMode::Before,
                emergency_position: 1,
            }],
        }),
        cursor_position: 2,
        triggers: Some(TriggerExportRequest {
            state: begin_trigger_state(),
            options: TriggerOutputOptions::default(),
            names: trigger_names(&[("1010266", "Brick")]),
        }),
        create_reset_trigger: true,
    };
    request.modtool.trigger_state = Some(begin_trigger_state());
    request
}

// ---------------------------------------------------------------------------
// GET2VAL / names / ASSETTYPE / ISASSETVALID
// ---------------------------------------------------------------------------

#[test]
fn get2val_defaults_and_validation() {
    assert_eq!(
        ModelDimensions::default(),
        ModelDimensions {
            width: 3.0,
            height: 3.0
        }
    );
    // The original dialog prefilled 3 / 3; empty fields keep that default.
    let defaults = get2_val("", "  ").unwrap();
    assert_eq!((defaults.width, defaults.height), (3.0, 3.0));
    let dims = get2_val("4", "6").unwrap();
    assert_eq!((dims.width, dims.height), (4.0, 6.0));
    let dims = get2_val("2.5", "3.5").unwrap();
    assert_eq!((dims.width, dims.height), (2.5, 3.5));
    // Defect fix: non-numeric / zero / negative input used to become 0.
    for (width, height) in [
        ("abc", "3"),
        ("3", "abc"),
        ("0", "3"),
        ("-1", "3"),
        ("NaN", "3"),
    ] {
        let error = get2_val(width, height).unwrap_err();
        assert!(
            matches!(error, ExportError::InvalidInput(_)),
            "{width}/{height} -> {error}"
        );
    }
    assert!(ModelDimensions::new(0.0, 3.0).is_err());
    assert!(ModelDimensions::new(3.0, f64::INFINITY).is_err());
}

#[test]
fn region_and_name_derivation_matches_createmod() {
    assert_eq!(region_string(true, false, true, false), "Moderate;Arctic");
    assert_eq!(region_string(false, false, false, false), "");
    assert_eq!(
        region_string(true, true, true, true),
        "Moderate;Colony01;Arctic;Africa"
    );
    assert_eq!(
        region_suffix("Moderate;Colony01;Arctic;Africa"),
        "_aw_nw_ar_en"
    );
    assert_eq!(region_suffix(""), "");
    assert_eq!(sorter_prefix(true), "_");
    assert_eq!(sorter_prefix(false), "");

    let layout = ExportLayout::new("C:/modtool");
    // Factory: cleaned name + region suffix; icon name without suffix.
    let names = derive_export_names(
        &layout,
        LegacyEditor::Factory,
        "Grüne Bäckerei!",
        None,
        "Moderate;Arctic",
    )
    .unwrap();
    assert_eq!(names.icon_name, "gruene_baeckerei_");
    assert_eq!(names.default_mod_name, "gruene_baeckerei__aw_ar");
    assert_eq!(names.folder_name, "_gruene_baeckerei__aw_ar");

    // Item and Vehicle do not get a region suffix (53169–53174).
    let names =
        derive_export_names(&layout, LegacyEditor::Item, "Angler", None, "Moderate").unwrap();
    assert_eq!(names.default_mod_name, "angler");
    assert_eq!(names.folder_name, "_angler");
    let names =
        derive_export_names(&layout, LegacyEditor::Vehicle, "Ship 01", None, "Arctic").unwrap();
    assert_eq!(names.default_mod_name, "ship_01");

    // Dialog override is cleaned verbatim (no suffix appended).
    let names = derive_export_names(
        &layout,
        LegacyEditor::Factory,
        "Test Factory",
        Some("My/Mod Name"),
        "Moderate",
    )
    .unwrap();
    assert_eq!(names.mod_name, "my_mod_name");
    assert_eq!(names.folder_name, "_my_mod_name");
    // Path traversal characters are removed/replaced by CLEANSTRING.
    let names = derive_export_names(
        &layout,
        LegacyEditor::Product,
        "..\\evil/path",
        Some("..\\..\\escape"),
        "",
    )
    .unwrap();
    assert_eq!(names.mod_name, "____escape");
    // The folder name carries the default "_" sorter prefix (SORTER()).
    assert_eq!(names.folder_name, "_____escape");
    assert!(!names.mod_name.contains('/') && !names.mod_name.contains('\\'));

    // Empty cleaned names are rejected instead of producing icon_.png.
    assert!(matches!(
        derive_export_names(&layout, LegacyEditor::Product, "", None, ""),
        Err(ExportError::InvalidInput(_))
    ));
    assert!(matches!(
        derive_export_names(&layout, LegacyEditor::Product, "ok", Some("??\\"), ""),
        Err(ExportError::InvalidInput(_))
    ));

    // SORTER(): modtool_first = 0 removes the prefix.
    let no_prefix = layout.clone().with_modtool_first(false);
    let names = derive_export_names(&no_prefix, LegacyEditor::Product, "Hello", None, "").unwrap();
    assert_eq!(names.folder_name, "hello");
}

#[test]
fn asset_type_classifies_original_modified_and_mod_assets() {
    let temp = tempfile::TempDir::new().unwrap();
    let t_all = temp.path().join("_tAll");
    write_file(&t_all.join("1001 [Original].xml"), "<ModOps/>");
    write_file(&t_all.join("1002 [Original].xml"), "<ModOps/>");
    write_file(&t_all.join("1002 [zz_MOD].xml"), "<ModOps/>");

    assert_eq!(asset_type("1001", Some(&t_all)), AssetType::Original);
    assert_eq!(
        asset_type("1002", Some(&t_all)),
        AssetType::ModifiedOriginal
    );
    assert_eq!(asset_type("1400000001", Some(&t_all)), AssetType::ModAsset);
    assert_eq!(asset_type("1400000001", None), AssetType::ModAsset);
    // Missing cache cannot know about _MOD wrappers: original.
    assert_eq!(asset_type("1002", None), AssetType::Original);
    // Existing file paths are handled like FILENAMEFROMID's FileExists shortcut.
    assert_eq!(
        asset_type(&t_all.join("1002 [zz_MOD].xml").to_string_lossy(), None),
        AssetType::ModifiedOriginal
    );
    assert_eq!(
        asset_type(&t_all.join("1001 [Original].xml").to_string_lossy(), None),
        AssetType::Original
    );
    assert_eq!(AssetType::Original.code(), 0);
    assert_eq!(AssetType::ModifiedOriginal.code(), 1);
    assert_eq!(AssetType::ModAsset.code(), 2);

    // FILENAMEFROMID/PREFER_MOD: the _MOD wrapper wins when requested, the
    // sorted first wrapper otherwise.
    let preferred = find_t_all_wrapper(&t_all, "1002", true).unwrap().unwrap();
    assert!(preferred.to_string_lossy().contains("zz_MOD"));
    let plain = find_t_all_wrapper(&t_all, "1002", false).unwrap().unwrap();
    assert!(plain.to_string_lossy().contains("[Original]"));
    assert!(find_t_all_wrapper(&t_all, "9999", true).unwrap().is_none());
    // Zero-byte wrappers are ignored.
    write_file(&t_all.join("1003 [Empty].xml"), b"");
    assert!(find_t_all_wrapper(&t_all, "1003", true).unwrap().is_none());
}

#[test]
fn is_asset_valid_dead_helper_semantics() {
    let filters = vec![
        "Guildhouse".to_owned(),
        "FactoryBuilding*".to_owned(),
        "Trade*".to_owned(),
    ];
    assert!(is_asset_valid("Guildhouse", &filters, false));
    assert!(!is_asset_valid("Guildhouse", &filters, true));
    assert!(is_asset_valid("FactoryBuilding7", &filters, false));
    assert!(is_asset_valid("SlotFactoryBuilding7", &filters, false));
    assert!(!is_asset_valid("Product", &filters, false));
    assert!(is_asset_valid("Product", &filters, true));
    // Empty filter array returns $EXCLUDE (68746).
    assert!(is_asset_valid("Anything", &[], true));
    assert!(!is_asset_valid("Anything", &[], false));
}

// ---------------------------------------------------------------------------
// MAKEJSON
// ---------------------------------------------------------------------------

#[test]
fn make_json_writes_valid_escaped_metadata() {
    let assets = r#"<ModOps>
  <ModOp GUID="114341" Type="addNextSibling">
    <Asset>
      <Template>PublicBuilding</Template>
      <Values>
        <Standard>
          <GUID>1400000401</GUID>
          <Name>Quoted "Name" \ slash</Name>
          <InfoDescription>1400000402</InfoDescription>
        </Standard>
      </Values>
    </Asset>
  </ModOp>
  <ModOp GUID="500029" Type="addNextSibling">
    <Asset>
      <Template>ProductionChain</Template>
      <Values>
        <Standard><GUID>1400000403</GUID><Name>chain</Name></Standard>
      </Values>
    </Asset>
  </ModOp>
  <ModOp GUID="130248" Type="addnextSibling">
    <Asset>
      <Template>Trigger</Template>
      <Values>
        <Standard><GUID>1400000404</GUID><Name>Register</Name></Standard>
      </Values>
    </Asset>
  </ModOp>
</ModOps>"#;
    let dictionary = dictionary(&[
        ("1400000401", "Quoted \"Name\" \\ slash\nsecond line"),
        ("1400000403", "Chain \"text\""),
    ]);
    let info = make_json(assets, "my \"mod\"", "Author \"A\"", &dictionary).unwrap();
    assert_eq!(info.version, "1");
    // Trigger GUID 1400000404 is not localized -> only 0401 and 0403.
    assert_eq!(info.mod_id, "modtool_1400000401_1400000403");
    let expected_description = "Quoted \"Name\" \\ slash\nsecond line,Chain \"text\"";
    assert_eq!(
        info.category.english.as_deref(),
        Some("PublicBuilding,ProductionChain,Trigger")
    );
    assert_eq!(info.mod_name.english, "my \"mod\"");
    assert_eq!(
        info.description.english.as_deref(),
        Some(expected_description)
    );
    assert_eq!(info.creator_name, "Author \"A\"");
    assert_eq!(info.incompatible_ids, vec![None]);
    assert!(info.mod_dependencies.is_none());
    assert!(info.known_issues.is_none());
    assert!(info.dlc_dependencies.is_none());
    assert!(info.creator_contact.is_none());
    assert!(info.image.is_none());
    // All eleven language keys carry the same values, in the original order.
    for (language, category) in info.category.entries() {
        assert_eq!(
            category.as_deref(),
            Some("PublicBuilding,ProductionChain,Trigger"),
            "{language}"
        );
    }
    for (language, name) in info.mod_name.entries() {
        assert_eq!(name, "my \"mod\"", "{language}");
    }
    for (language, description) in info.description.entries() {
        assert_eq!(
            description.as_deref(),
            Some(expected_description),
            "{language}"
        );
    }

    // Fix: the original string concatenation produced invalid JSON for quotes,
    // backslashes and newlines.  The serde output must parse and round-trip.
    let json = info.to_json().unwrap();
    let value: serde_json::Value = serde_json::from_str(&json).expect("valid JSON");
    assert_eq!(value["Version"], "1");
    assert_eq!(value["ModID"], "modtool_1400000401_1400000403");
    assert_eq!(
        value["Category"]["English"],
        "PublicBuilding,ProductionChain,Trigger"
    );
    assert_eq!(value["ModName"]["Chinese"], "my \"mod\"");
    assert_eq!(value["Description"]["Taiwanese"], expected_description);
    assert_eq!(value["IncompatibleIds"][0], serde_json::Value::Null);
    assert_eq!(value["ModDependencies"], serde_json::Value::Null);
    assert_eq!(value["KnownIssues"], serde_json::Value::Null);
    assert_eq!(value["DLCDependencies"], serde_json::Value::Null);
    assert_eq!(value["CreatorContact"], serde_json::Value::Null);
    assert_eq!(value["Image"], serde_json::Value::Null);
    assert_eq!(value["CreatorName"], "Author \"A\"");
    // Field order follows the AutoIt writer (Version, ModID, ... Image).
    let version_at = json.find("\"Version\"").unwrap();
    let modid_at = json.find("\"ModID\"").unwrap();
    let image_at = json.find("\"Image\"").unwrap();
    assert!(version_at < modid_at && modid_at < image_at);
    let roundtrip = ModInfo::from_json(&json).unwrap();
    assert_eq!(roundtrip, info);
}

#[test]
fn make_json_category_null_empty_and_no_guid_errors() {
    let assets = r#"<ModOps><ModOp GUID='114341' Type="addNextSibling"><Asset><Values><Standard><GUID>1400000500</GUID></Standard></Values></Asset></ModOp></ModOps>"#;
    let info = make_json(assets, "NoTemplates", "Author", &dictionary(&[])).unwrap();
    assert!(info.category.english.is_none());
    assert!(info.description.english.is_none());
    assert_eq!(info.mod_id, "modtool");
    // All eleven entries are null.
    for (language, category) in info.category.entries() {
        assert!(category.is_none(), "{language}");
    }
    // The original returned 0 and wrote nothing when no GUID existed; the port
    // surfaces a structured error.
    let error = make_json("<ModOps/>", "X", "Y", &GameTextDictionary::new()).unwrap_err();
    assert!(matches!(error, ExportError::InvalidInput(_)));
    let error = make_json("<NotModOps/>", "X", "Y", &GameTextDictionary::new()).unwrap_err();
    assert!(matches!(error, ExportError::InvalidInput(_)));
}

#[test]
fn write_modinfo_file_and_safe_name() {
    let temp = tempfile::TempDir::new().unwrap();
    let assets = r#"<ModOps><ModOp GUID='114341' Type="addNextSibling"><Asset><Template>Product</Template><Values><Standard><GUID>1400000600</GUID></Standard></Values></Asset></ModOp></ModOps>"#;
    let info = make_json(
        assets,
        "Test",
        "Author",
        &dictionary(&[("1400000600", "Test")]),
    )
    .unwrap();
    let report = write_modinfo_file(temp.path(), &info, "modinfo.Json").unwrap();
    assert_eq!(report.path, temp.path().join("modinfo.Json"));
    assert!(report.bytes > 0);
    let parsed = ModInfo::from_json(&read_text(&report.path)).unwrap();
    assert_eq!(parsed, info);
    // A nested or traversal name is rejected.
    for bad in ["sub/modinfo.json", "../modinfo.json", "C:\\modinfo.json"] {
        let error = write_modinfo_file(temp.path(), &info, bad).unwrap_err();
        assert!(
            matches!(error, ExportError::UnsafePath { .. }),
            "{bad} -> {error}"
        );
    }
    // Empty name falls back to the original file name.
    let report = write_modinfo_file(temp.path(), &info, "").unwrap();
    assert_eq!(report.path, temp.path().join("modinfo.Json"));
}

#[test]
fn modinfo_roundtrips_shipped_zzz_trigger_file() {
    let Some(app) = real_app_dir() else {
        return;
    };
    let shipped = app.join("res/zzzTrigger/modinfo.Json");
    if !shipped.is_file() {
        return;
    }
    let text = read_text(&shipped);
    let parsed =
        ModInfo::from_json(&text).expect("shipped modinfo.Json must parse with the port model");
    assert_eq!(parsed.version, "1");
    assert_eq!(parsed.mod_id, "modtool_1400000012");
    assert_eq!(parsed.mod_name.english, "salama_die_seherin");
    assert_eq!(
        parsed.description.english.as_deref(),
        Some("Salama die Seherin")
    );
    assert_eq!(
        parsed.category.english.as_deref(),
        Some("TownhallItem,Trigger,Trigger")
    );
    assert_eq!(parsed.creator_name, "Pogobuckel");
    assert_eq!(parsed.incompatible_ids, vec![None]);
}

#[test]
fn make_json_on_shipped_zzz_trigger_assets() {
    let Some(app) = real_app_dir() else {
        return;
    };
    let assets = app.join("res/zzzTrigger/data/config/export/main/asset/assets.xml");
    if !assets.is_file() {
        return;
    }
    let bytes = fs::read(&assets).unwrap();
    let document = Document::parse_bytes(&bytes).unwrap();
    // The shipped mod uses [ModOps] with two real Trigger assets (2100000001 and
    // 2100000002), each localized by the game's texts in the real catalog.
    let info = make_json(
        &read_text(&assets),
        "salama_die_seherin",
        "Pogobuckel",
        &dictionary(&[
            ("2100000001", "Register Trigger"),
            ("2100000002", "Emergency Unlock"),
        ]),
    )
    .unwrap();
    assert_eq!(info.mod_id, "modtool_2100000001_2100000002");
    assert_eq!(info.category.english.as_deref(), Some("Trigger,Trigger"));
    assert_eq!(
        info.description.english.as_deref(),
        Some("Register Trigger,Emergency Unlock")
    );
    assert_eq!(modops_of(&document).len(), 2);
    // The shipped modinfo.Json format (same keys/null layout) parses and the
    // generated document has the same schema.
    let generated: serde_json::Value = serde_json::from_str(&info.to_json().unwrap()).unwrap();
    for key in [
        "Version",
        "ModID",
        "IncompatibleIds",
        "ModDependencies",
        "Category",
        "ModName",
        "Description",
        "KnownIssues",
        "DLCDependencies",
        "CreatorName",
        "CreatorContact",
        "Image",
    ] {
        assert!(generated.get(key).is_some(), "missing key {key}");
    }
    let languages = [
        "Chinese",
        "English",
        "French",
        "German",
        "Italian",
        "Japanese",
        "Korean",
        "Polish",
        "Russian",
        "Spanish",
        "Taiwanese",
    ];
    for map_key in ["Category", "ModName", "Description"] {
        for language in languages {
            assert!(
                generated[map_key].get(language).is_some(),
                "missing {map_key}/{language}"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// OUTPUTMODEL / XGETMODELSTRING
// ---------------------------------------------------------------------------

#[test]
fn output_model_and_xget_model_string_prefer_mod_and_fall_back() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    let t_all = app.join("EditorFiles/_tAll");
    let wrapper = |filename: &str, model: &str| {
        format!(
            "<ModOps>\n  <ModOp GUID=\"100\" Type=\"Replace\" Path=\"/\">\n    <Asset>\n      <Values>\n        <Object>\n          <Variations>\n            <Item>\n              <Filename>{model}</Filename>\n            </Item>\n            <Item>\n              <Filename>data/graphics/second.cfg</Filename>\n            </Item>\n          </Variations>\n        </Object>\n      </Values>\n    </Asset>\n  </ModOp>\n</ModOps>\n"
        )
        .replace("__NAME__", filename)
    };
    write_file(
        &t_all.join("500 [Original].xml"),
        wrapper("Original", "data/graphics/old.cfg"),
    );
    write_file(
        &t_all.join("500 [Original_MOD].xml"),
        wrapper("Original_MOD", "data/graphics/new&mod.cfg"),
    );
    // Same GUID with a non-_MOD name that would sort before the original.
    write_file(
        &t_all.join("500 [Aaa].xml"),
        wrapper("Aaa", "data/graphics/aaa.cfg"),
    );
    write_file(
        &t_all.join("600 [Only].xml"),
        wrapper("Only", "data/graphics/only.cfg"),
    );

    // Prefer the _MOD wrapper deterministically (also over sorted-first files).
    assert_eq!(
        xget_model_string(&layout, "500", None).unwrap().as_deref(),
        Some("data/graphics/new&mod.cfg")
    );
    // Fallback GUID is used when the primary GUID has no wrapper.
    assert_eq!(
        xget_model_string(&layout, "777", Some("600"))
            .unwrap()
            .as_deref(),
        Some("data/graphics/only.cfg")
    );
    // Unknown GUID: no error, no value.
    assert!(
        xget_model_string(&layout, "999", Some("998"))
            .unwrap()
            .is_none()
    );
    // A wrapper without Object/Filename returns None instead of crashing.
    write_file(
        &t_all.join("700 [NoObject].xml"),
        "<ModOps><ModOp><Asset><Values/></Asset></ModOp></ModOps>",
    );
    assert!(xget_model_string(&layout, "700", None).unwrap().is_none());

    // OUTPUTMODEL writes the escaped <Filename> value and returns it.
    let out = temp.path().join("tmp_model.xml");
    let model = output_model(&layout, "500", &out).unwrap();
    assert_eq!(model.as_deref(), Some("data/graphics/new&mod.cfg"));
    let written = read_text(&out);
    assert_eq!(
        written,
        "<Filename>data/graphics/new&amp;mod.cfg</Filename>\n"
    );
    assert!(
        parse_text(&format!("<Root>{written}</Root>"))
            .root_element()
            .is_some()
    );
    // No wrapper -> None and no output file (the previous file is untouched).
    let missing = temp.path().join("missing_model.xml");
    assert!(output_model(&layout, "123", &missing).unwrap().is_none());
    assert!(!missing.exists());
}

#[test]
fn xget_model_string_real_fertility_wrapper() {
    let Some(app) = real_app_dir() else {
        return;
    };
    let source = app.join("EditorFiles/Fertility_old/100656 [Paprikafeld].xml");
    if !source.is_file() {
        return;
    }
    let temp = tempfile::TempDir::new().unwrap();
    let layout = layout_for(&temp.path().join("app"), &temp.path().join("new_mods"));
    let t_all = layout.t_all_dir();
    fs::create_dir_all(&t_all).unwrap();
    fs::copy(&source, t_all.join("100656 [Paprikafeld].xml")).unwrap();
    let model = xget_model_string(&layout, "100656", None).unwrap();
    assert_eq!(
        model.as_deref(),
        Some("data/graphics/buildings/production/agriculture_11/agriculture_11_field_01.cfg")
    );
    let out = temp.path().join("tmp_model.xml");
    let written = output_model(&layout, "100656", &out).unwrap();
    assert_eq!(written, model);
    assert!(read_text(&out).contains("agriculture_11_field_01.cfg"));
}

// ---------------------------------------------------------------------------
// FIXMODEL
// ---------------------------------------------------------------------------

#[test]
fn fix_model_copies_cfg_ifo_and_builds_blocker() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    let model_dir = app.join("modgraphics/data/graphics/test");
    write_file(
        &model_dir.join("model.cfg"),
        b"<Model>\n  <ADJUST_TO_TERRAIN_HEIGHT>\n  <X>1</X>\n</Model>\n",
    );
    write_file(
        &model_dir.join("model.ifo"),
        b"<Info>\n  <Foo>bar</Foo>\n</Info>\n<Trailing>kept</Trailing>\n",
    );
    write_file(&model_dir.join("texture.dds"), b"texture");

    let mod_dir = temp.path().join("mod");
    let request = ModelRequest {
        model_path: "data/graphics/test/model.cfg".to_owned(),
        dimensions: ModelDimensions::new(4.0, 6.0).unwrap(),
        zero_terrain_height: true,
        copy_graphics_folder: false,
        add_build_blocker: true,
    };
    let report = fix_model(&layout, &mod_dir, &request, LegacyEditor::Factory).unwrap();
    assert!(report.copied_cfg && report.copied_ifo);
    assert_eq!(report.terrain_height_zeroed, 1);
    assert!(report.build_blocker_added);
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    assert_eq!(
        report.cfg_destination,
        Some(mod_dir.join("data/graphics/test/model.cfg"))
    );
    assert_eq!(
        report.ifo_destination,
        Some(mod_dir.join("data/graphics/test/model.ifo"))
    );

    let cfg = read_text(&mod_dir.join("data/graphics/test/model.cfg"));
    assert!(cfg.contains("<ADJUST_TO_TERRAIN_HEIGHT>0</ADJUST_TO_TERRAIN_HEIGHT>"));
    assert!(cfg.contains("  <X>1</X>\n")); // indentation of the marker line is kept
    let ifo = read_text(&mod_dir.join("data/graphics/test/model.ifo"));
    assert!(ifo.contains("  <BuildBlocker>\n"));
    assert!(ifo.contains("      <xf>2</xf>\n      <zf>3</zf>"));
    assert!(ifo.contains("      <xf>-2</xf>\n      <zf>3</zf>"));
    assert!(ifo.contains("      <xf>-2</xf>\n      <zf>-3</zf>"));
    assert!(ifo.contains("      <xf>2</xf>\n      <zf>-3</zf>"));
    // Fix: everything after </Info> is preserved; the blocker goes before it.
    assert!(ifo.contains("</BuildBlocker>\n</Info>\n<Trailing>kept</Trailing>\n"));
    assert!(!mod_dir.join("data/graphics/test/texture.dds").exists());

    // Existing <BuildBlocker> is respected.
    write_file(
        &model_dir.join("model.ifo"),
        b"<Info>\n  <BuildBlocker>\n    <Position/>\n  </BuildBlocker>\n</Info>\n",
    );
    let report = fix_model(&layout, &mod_dir, &request, LegacyEditor::Factory).unwrap();
    assert!(!report.build_blocker_added);
    let ifo = read_text(&mod_dir.join("data/graphics/test/model.ifo"));
    assert_eq!(ifo.matches("<BuildBlocker>").count(), 1);

    // Vehicle never gets a generated BuildBlocker (53277–53353 rule).
    write_file(&model_dir.join("model.ifo"), b"<Info>\n  <Foo/>\n</Info>\n");
    let report = fix_model(&layout, &mod_dir, &request, LegacyEditor::Vehicle).unwrap();
    assert!(!report.build_blocker_added);
    assert!(!read_text(&mod_dir.join("data/graphics/test/model.ifo")).contains("BuildBlocker"));
}

#[test]
fn fix_model_variants_and_missing_inputs() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    let model_dir = app.join("modgraphics/data/graphics/test");
    write_file(
        &model_dir.join("model.cfg"),
        b"<Model>\n  <ADJUST_TO_TERRAIN_HEIGHT />\n</Model>\n",
    );
    write_file(
        &model_dir.join("model.ifo"),
        b"<Info>\r\n  <Foo/>\r\n</Info>\r\n",
    );
    write_file(&model_dir.join("texture.dds"), b"texture");

    // Half dimensions format as 1.5 / -1.5 and CRLF files get CRLF output.
    let mod_dir = temp.path().join("mod");
    let request = ModelRequest {
        model_path: "data\\graphics\\test\\model.cfg".to_owned(),
        dimensions: ModelDimensions::default(),
        zero_terrain_height: true,
        copy_graphics_folder: true,
        add_build_blocker: true,
    };
    let report = fix_model(&layout, &mod_dir, &request, LegacyEditor::Factory).unwrap();
    assert!(report.copied_graphics_folder);
    assert_eq!(report.graphics_files_copied, 3);
    assert!(mod_dir.join("data/graphics/test/texture.dds").is_file());
    assert_eq!(report.terrain_height_zeroed, 1);
    let ifo = read_text(&mod_dir.join("data/graphics/test/model.ifo"));
    assert!(ifo.contains("      <xf>1.5</xf>\r\n      <zf>1.5</zf>"));
    assert!(ifo.contains("      <xf>-1.5</xf>\r\n      <zf>-1.5</zf>"));

    // Missing source .cfg: a warning, no empty .cfg written (original wrote an
    // empty file from an empty FileReadToArray result).
    let missing_mod = temp.path().join("missing_mod");
    let mut missing = request.clone();
    missing.model_path = "data/graphics/nope/none.cfg".to_owned();
    let report = fix_model(&layout, &missing_mod, &missing, LegacyEditor::Factory).unwrap();
    assert!(!report.copied_cfg && !report.copied_ifo);
    assert!(!missing_mod.join("data/graphics/nope/none.cfg").exists());
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("missing"))
    );

    // Missing .ifo: .cfg is copied and a warning is returned.
    write_file(&model_dir.join("only.cfg"), b"<Model/>");
    let mut only_cfg = request.clone();
    only_cfg.model_path = "data/graphics/test/only.cfg".to_owned();
    only_cfg.copy_graphics_folder = false;
    let mod_only = temp.path().join("only_mod");
    let report = fix_model(&layout, &mod_only, &only_cfg, LegacyEditor::Factory).unwrap();
    assert!(report.copied_cfg && !report.copied_ifo);
    assert!(mod_only.join("data/graphics/test/only.cfg").is_file());
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains(".ifo"))
    );

    // .ifo without </Info>: no blocker, warning, file copied unchanged.
    write_file(&model_dir.join("model.ifo"), b"<Info>\n  <Foo/>\n");
    let report = fix_model(&layout, &mod_dir, &request, LegacyEditor::Factory).unwrap();
    assert!(!report.build_blocker_added);
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("</Info>"))
    );

    // Unsafe model path escapes are rejected.
    let mut unsafe_model = request.clone();
    unsafe_model.model_path = "../../evil.cfg".to_owned();
    let error = fix_model(&layout, &mod_dir, &unsafe_model, LegacyEditor::Factory).unwrap_err();
    assert!(matches!(error, ExportError::UnsafePath { .. }));
}

// ---------------------------------------------------------------------------
// SAVEMODTOOLDATA
// ---------------------------------------------------------------------------

#[test]
fn modtool_xml_covers_editor_modes() {
    let data = ModToolData {
        version: Some("24.10.2022".to_owned()),
        menu_string: Some("prev;112790;1010207;2".to_owned()),
        trigger_state: Some(begin_trigger_state()),
        regions: Some("Moderate;Arctic".to_owned()),
        author: Some("Test Author".to_owned()),
        product_lists: vec![("112790".to_owned(), "1".to_owned())],
        effect_lists: vec!["112790".to_owned(), "112791".to_owned()],
        tiers: Some(vec!["1010207".to_owned(), String::new()]),
        production_chain: Some("1400001001".to_owned()),
        item_harbour_activity: vec!["500001".to_owned()],
        item_origins: vec![("123536".to_owned(), "50".to_owned())],
        item_craftable: Some((true, false)),
    };
    let product = modtool_xml(LegacyEditor::Product, &data, "Fallback");
    assert!(product.starts_with("<ModTool>\n"));
    assert!(product.ends_with("</ModTool>"));
    assert!(product.contains("<ModToolVersion>24.10.2022</ModToolVersion>"));
    assert!(product.contains("<ModToolMenu>prev;112790;1010207;2</ModToolMenu>"));
    assert!(product.contains("<ModToolTrigger>1;1010266;1;1010266;1;;;;</ModToolTrigger>"));
    assert!(product.contains("<ModToolRegions>Moderate;Arctic</ModToolRegions>"));
    assert!(product.contains("<ModToolAuthor>Test Author</ModToolAuthor>"));
    assert!(product.contains("<ModToolProductList>112790;1</ModToolProductList>"));
    assert!(!product.contains("ModToolEffectList"));
    assert!(!product.contains("ModToolTiers"));

    let factory = modtool_xml(LegacyEditor::Factory, &data, "Fallback");
    assert!(factory.contains("<ModToolTiers>1010207;0</ModToolTiers>"));
    assert!(factory.contains("<ModToolProductionChain>1400001001</ModToolProductionChain>"));
    assert!(factory.contains("<ModToolEffectList>112790;112791</ModToolEffectList>"));
    assert!(!factory.contains("ModToolProductList"));

    let farm = modtool_xml(LegacyEditor::Farm, &data, "Fallback");
    assert!(farm.contains("<ModToolEffectList>112790;112791</ModToolEffectList>"));
    assert!(!farm.contains("ModToolTiers"));
    let public = modtool_xml(LegacyEditor::Public, &data, "Fallback");
    assert!(public.contains("<ModToolEffectList>112790;112791</ModToolEffectList>"));

    let item = modtool_xml(LegacyEditor::Item, &data, "Fallback");
    assert!(item.contains("<ModToolItemHarbourActivity>500001</ModToolItemHarbourActivity>"));
    assert!(item.contains("<ModToolItemOrigin>123536;50</ModToolItemOrigin>"));
    assert!(item.contains("<ModToolItemCraftable>1;0</ModToolItemCraftable>"));

    let vehicle = modtool_xml(LegacyEditor::Vehicle, &data, "Fallback");
    assert!(vehicle.contains("<ModToolMenu>prev;112790;1010207;2</ModToolMenu>"));
    assert!(!vehicle.contains("ModToolEffectList"));

    // Defaults: 14 zero tiers for a factory, 0;0 craftable for an item, author
    // fallback and the default always-true trigger string.
    let empty = ModToolData::default();
    let factory = modtool_xml(LegacyEditor::Factory, &empty, "Fallback Author");
    let expected_tiers = vec!["0"; 14].join(";");
    assert!(factory.contains(&format!("<ModToolTiers>{expected_tiers}</ModToolTiers>")));
    assert!(factory.contains("<ModToolAuthor>Fallback Author</ModToolAuthor>"));
    assert!(factory.contains("<ModToolTrigger>3;;;;;;;;</ModToolTrigger>"));
    let item = modtool_xml(LegacyEditor::Item, &empty, "Fallback Author");
    assert!(item.contains("<ModToolItemCraftable>0;0</ModToolItemCraftable>"));
    // No menu/version/regions when empty.
    assert!(!item.contains("ModToolMenu"));
    assert!(!item.contains("ModToolVersion"));
    assert!(!item.contains("ModToolRegions"));

    // XML escaping in values.
    let escaped = modtool_xml(
        LegacyEditor::Product,
        &ModToolData {
            author: Some("A & B <C>".to_owned()),
            ..ModToolData::default()
        },
        "",
    );
    assert!(escaped.contains("<ModToolAuthor>A &amp; B &lt;C&gt;</ModToolAuthor>"));
    assert!(parse_text(&escaped).root_element().is_some());
}

#[test]
fn write_modtool_data_replaces_existing_block() {
    let save = factory_save();
    let data = ModToolData {
        version: Some("24.10.2022".to_owned()),
        author: Some("Test Author".to_owned()),
        regions: Some("Moderate".to_owned()),
        production_chain: Some("1400001001".to_owned()),
        ..ModToolData::default()
    };
    let updated =
        write_modtool_data(&save, LegacyEditor::Factory, &data, "Default Author").unwrap();
    let document = parse_text(&updated);
    let ops = modops_of(&document);
    assert_eq!(ops.len(), 1);
    let asset = document
        .find_path(ops[0], &["Asset"])
        .expect("asset element");
    let modtool = document.child(asset, "ModTool").expect("ModTool child");
    assert_eq!(
        path_text_of(&document, modtool, &["ModToolAuthor"]).as_deref(),
        Some("Test Author")
    );
    assert_eq!(
        path_text_of(&document, modtool, &["ModToolProductionChain"]).as_deref(),
        Some("1400001001")
    );
    assert_eq!(
        path_text_of(&document, modtool, &["ModToolTrigger"]).as_deref(),
        Some("3;;;;;;;;")
    );
    // Running it again replaces instead of duplicating the block.
    let again =
        write_modtool_data(&updated, LegacyEditor::Factory, &data, "Default Author").unwrap();
    let document = parse_text(&again);
    let asset = document
        .find_path(modops_of(&document)[0], &["Asset"])
        .unwrap();
    assert_eq!(document.children_named(asset, "ModTool").count(), 1);
    // The rest of the asset is preserved (defect: the original only touched
    // the ModTool child).
    let value = path_text_of(
        &document,
        modops_of(&document)[0],
        &["Asset", "Values", "Standard", "Name"],
    );
    assert_eq!(value.as_deref(), Some("Test Factory"));
    // Missing ModOp/Asset is a structured error.
    assert!(matches!(
        write_modtool_data("<ModOps/>", LegacyEditor::Product, &data, "A"),
        Err(ExportError::InvalidInput(_))
    ));
}

// ---------------------------------------------------------------------------
// XMLADDFILE / MERGEXML
// ---------------------------------------------------------------------------

fn modop_xml(guid: &str, name: &str) -> String {
    format!(
        "<ModOp GUID='{guid}' Type=\"Replace\" Path=\"/\"><Asset><Template>Item</Template><Values><Standard><GUID>{guid}</GUID><Name>{name}</Name></Standard></Values></Asset></ModOp>"
    )
}

#[test]
fn add_file_replaces_guids_and_appends_patch() {
    let base = format!(
        "<ModOps>\n  <!-- keep me -->\n  {}\n  {}\n</ModOps>\n",
        modop_xml("100", "Original B"),
        modop_xml("101", "Original C"),
    );
    let patch = format!(
        "<ModOps>\n  <!-- patch comment -->\n  {}\n  {}\n</ModOps>\n",
        modop_xml("100", "Replaced B"),
        modop_xml("200", "New D"),
    );
    let mut base_doc = parse_text(&base);
    let patch_doc = parse_text(&patch);
    let report = add_file_documents(&mut base_doc, &patch_doc).unwrap();
    assert!(!report.created_base);
    assert_eq!(report.removed_modops, 1);
    assert_eq!(report.appended_modops, 2);
    assert_eq!(report.appended_comments, 1);
    assert_eq!(report.patched_guids, vec!["100", "200"]);
    let document = parse_text(&report.base_xml);
    let ops = modops_of(&document);
    let guids: Vec<String> = ops
        .iter()
        .filter_map(|&op| asset_guid_of(&document, op))
        .collect();
    assert_eq!(guids, vec!["101", "100", "200"]);
    let names: Vec<String> = ops
        .iter()
        .filter_map(|&op| path_text_of(&document, op, &["Asset", "Values", "Standard", "Name"]))
        .collect();
    assert_eq!(names, vec!["Original C", "Replaced B", "New D"]);
    let xml = &report.base_xml;
    assert!(xml.contains("<!-- keep me -->"));
    assert!(xml.contains("<!-- patch comment -->"));
}

#[test]
fn add_file_creates_missing_base_and_ignores_nested_standard_guids() {
    let temp = tempfile::TempDir::new().unwrap();
    let patch = temp.path().join("patch.xml");
    write_file(
        &patch,
        format!("<ModOps>{}</ModOps>", modop_xml("300", "Patched")),
    );
    // Missing base: created as <ModOps> with the <!-- MENU --> comment.
    let base = temp.path().join("new/assets.xml");
    let report = add_file(&base, &patch).unwrap();
    assert!(report.created_base);
    assert_eq!(report.appended_modops, 1);
    let created = read_text(&base);
    assert!(created.contains("<!-- MENU -->"));
    assert!(created.contains("<GUID>300</GUID>"));
    assert!(parse_file(&base).root_element().is_some());
    // The patch file is only read, never modified.
    assert!(read_text(&patch).contains("Patched"));

    // Defect test: a base ModOp whose *nested* Standard/GUID equals the patch
    // asset GUID (e.g. a trigger asset inside another ModOp) must not be
    // deleted; the original `//ModOp[//Standard/GUID=...]` XPath did that.
    let base_xml = format!(
        "<ModOps>\n{}\n<ModOp GUID='500' Type=\"Replace\" Path=\"/\"><Asset><Values><Standard><GUID>500</GUID></Standard><Trigger><Standard><GUID>300</GUID></Standard></Trigger></Values></Asset></ModOp>\n</ModOps>\n",
        modop_xml("400", "Unrelated"),
    );
    let mut base_doc = parse_text(&base_xml);
    let patch_doc = parse_text(&format!("<ModOps>{}</ModOps>", modop_xml("300", "Patched")));
    let report = add_file_documents(&mut base_doc, &patch_doc).unwrap();
    assert_eq!(
        report.removed_modops, 0,
        "nested Standard/GUID must not delete ModOp 500"
    );
    assert_eq!(report.appended_modops, 1);
    let document = parse_text(&report.base_xml);
    let guids: Vec<String> = modops_of(&document)
        .iter()
        .filter_map(|&op| asset_guid_of(&document, op))
        .collect();
    assert_eq!(guids, vec!["400", "500", "300"]);

    // A patch without a <ModOps> root is rejected instead of looping forever.
    let mut fresh = parse_text("<ModOps/>");
    let bad_patch = parse_text("<Asset><Template>X</Template></Asset>");
    let error = add_file_documents(&mut fresh, &bad_patch).unwrap_err();
    assert!(matches!(error, ExportError::InvalidInput(_)));
}

#[test]
fn merge_xml_appends_without_losing_target_ops() {
    let temp = tempfile::TempDir::new().unwrap();
    let target = temp.path().join("target.xml");
    let patch = temp.path().join("patch.xml");
    write_file(
        &target,
        format!("<ModOps>\n  {}\n</ModOps>\n", modop_xml("10", "Target A")),
    );
    write_file(
        &patch,
        format!(
            "<ModOps>\n  {}\n  {}\n</ModOps>\n",
            modop_xml("20", "Patch B"),
            modop_xml("30", "Patch C")
        ),
    );
    let report = merge_xml(&patch, &target).unwrap();
    assert_eq!(report.appended_modops, 2);
    assert_eq!(report.target_modops, 3);
    let document = parse_file(&target);
    let guids: Vec<String> = modops_of(&document)
        .iter()
        .filter_map(|&op| asset_guid_of(&document, op))
        .collect();
    assert_eq!(guids, vec!["10", "20", "30"]);

    // Defect: a patch without any <ModOp> line used to wipe the target's ops.
    write_file(
        &target,
        format!("<ModOps>\n  {}\n</ModOps>\n", modop_xml("10", "Target A")),
    );
    write_file(&patch, "<ModOps></ModOps>\n");
    let report = merge_xml(&patch, &target).unwrap();
    assert_eq!(report.appended_modops, 0);
    assert_eq!(report.target_modops, 1);
    let document = parse_file(&target);
    assert_eq!(
        asset_guid_of(&document, modops_of(&document)[0]).as_deref(),
        Some("10")
    );

    // Missing inputs are structured errors; a non-ModOps patch is rejected.
    assert!(matches!(
        merge_xml(&temp.path().join("nope.xml"), &target),
        Err(ExportError::MissingInput(_))
    ));
    write_file(&patch, "<Asset/>");
    assert!(matches!(
        merge_xml(&patch, &target),
        Err(ExportError::InvalidInput(_))
    ));
}

#[test]
fn merge_xml_with_real_shipped_trigger_patch() {
    let Some(app) = real_app_dir() else {
        return;
    };
    let patch = app.join("res/zzzTrigger/data/config/export/main/asset/assets.xml");
    if !patch.is_file() {
        return;
    }
    let temp = tempfile::TempDir::new().unwrap();
    let target = temp.path().join("target.xml");
    write_file(
        &target,
        "<ModOps>\n  <ModOp GUID='1' Type=\"Replace\" Path=\"/\"><Asset><Values><Standard><GUID>1</GUID></Standard></Values></Asset></ModOp>\n</ModOps>\n",
    );
    let report = merge_xml(&patch, &target).unwrap();
    assert_eq!(report.appended_modops, 2);
    assert_eq!(report.target_modops, 3);
    let document = parse_file(&target);
    let templates: Vec<String> = modops_of(&document)
        .iter()
        .filter_map(|&op| path_text_of(&document, op, &["Asset", "Template"]))
        .collect();
    assert_eq!(templates, vec!["Trigger", "Trigger"]);
}

// ---------------------------------------------------------------------------
// EXPORTTEMPLATES
// ---------------------------------------------------------------------------

const SYNTH_TEMPLATES: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<Templates>
  <Group>
    <Name>TestGroup</Name>
    <Template>
      <Name>Product</Name>
      <Properties>
        <Product>
          <Name>1400000001</Name>
          <Empty />
        </Product>
      </Properties>
    </Template>
    <Template>
      <Name>GuildhouseItem</Name>
      <Properties>
        <Item>
          <Allocation>HarborOffice</Allocation>
        </Item>
      </Properties>
    </Template>
    <Template>
      <Name>Bad/Name</Name>
      <Properties>
        <X>1</X>
      </Properties>
    </Template>
  </Group>
</Templates>
"#;

#[test]
fn export_templates_synthetic_comments_and_safety() {
    let temp = tempfile::TempDir::new().unwrap();
    let templates = temp.path().join("templates.xml");
    write_file(&templates, SYNTH_TEMPLATES);
    let target = temp.path().join("out");
    fs::create_dir_all(&target).unwrap();
    let dictionary = dictionary(&[("1400000001", "Named Product -- with dash")]);
    let report = export_templates(&ExportTemplatesOptions {
        templates_xml: templates.clone(),
        target_dir: target.clone(),
        dictionary: Some(&dictionary),
    })
    .unwrap();
    assert_eq!(report.templates_dir, target.join("Templates"));
    assert_eq!(report.templates_written, 3);
    assert_eq!(report.comments_inserted, 1);
    assert!(report.files.iter().all(|file| file.is_file()));
    assert!(
        report
            .files
            .iter()
            .any(|file| file.ends_with("Product.xml"))
    );
    assert!(
        report
            .files
            .iter()
            .any(|file| file.ends_with("GuildhouseItem.xml"))
    );
    let sanitized = report
        .files
        .iter()
        .find(|file| file.file_name().unwrap().to_string_lossy() == "Bad_Name.xml")
        .expect("sanitized unsafe template name");
    assert!(sanitized.starts_with(&report.templates_dir));
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("sanitized"))
    );

    let product = read_text(&report.templates_dir.join("Product.xml"));
    assert!(product.trim_start().starts_with("<Template>\n"));
    assert!(product.trim_end().ends_with("</Template>"));
    // ` />` collapsed to `/>` as in 68556.
    assert!(product.contains("<Empty/>"));
    // Localized comment after the line; XML-safe comment (no `--`).
    assert!(
        product.contains(
            "          <Name>1400000001</Name>\n  <!-- Named Product - - with dash -->\n"
        )
    );
    assert!(!product.contains("-- with dash -->"));
    // Unknown raw values get no comment.
    assert!(!read_text(&report.templates_dir.join("GuildhouseItem.xml")).contains("<!--"));
    // The generated templates parse as XML.
    for file in &report.files {
        let wrapped = format!("<Root>{}</Root>", read_text(file));
        assert!(parse_text(&wrapped).root_element().is_some());
    }

    // A missing templates.xml is a structured error (the original returned 0).
    let error = export_templates(&ExportTemplatesOptions {
        templates_xml: temp.path().join("missing.xml"),
        target_dir: target.clone(),
        dictionary: None,
    })
    .unwrap_err();
    assert!(matches!(error, ExportError::MissingInput(_)));
}

#[test]
fn export_templates_handles_unclosed_blocks_duplicates_and_empty_names() {
    let temp = tempfile::TempDir::new().unwrap();
    let templates = temp.path().join("templates.xml");
    write_file(
        &templates,
        r#"<?xml version="1.0"?>
<Templates>
  <Template>
    <Name>First</Name>
    <Properties><X>1</X></Properties>
  </Template>
  <Template>
    <Name>First</Name>
    <Properties><X>2</X></Properties>
  </Template>
  <Template>
    <Properties><X>3</X></Properties>
  </Template>
  <Template>
    <Name>Unclosed</Name>
    <Properties><X>4</X></Properties>
"#,
    );
    let target = temp.path().join("out");
    let report = export_templates(&ExportTemplatesOptions {
        templates_xml: templates,
        target_dir: target.clone(),
        dictionary: None,
    })
    .unwrap();
    // First is overwritten by the second block (same as the original FileOpen
    // overwrite), the nameless block is skipped, the unclosed block is written
    // with a warning instead of crashing.
    assert_eq!(report.templates_written, 2);
    assert!(read_text(&target.join("Templates/First.xml")).contains("<X>2</X>"));
    assert!(read_text(&target.join("Templates/Unclosed.xml")).contains("<X>4</X>"));
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("duplicate"))
    );
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("no <Name>"))
    );
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("unclosed"))
    );
}

#[test]
fn export_templates_real_retail_templates() {
    let Some(retail) = retail_live() else {
        return;
    };
    let templates = retail.join("data/config/export/main/asset/templates.xml");
    let temp = tempfile::TempDir::new().unwrap();
    let target = temp.path().join("out");
    let report = export_templates(&ExportTemplatesOptions {
        templates_xml: templates.clone(),
        target_dir: target.clone(),
        dictionary: None,
    })
    .unwrap();
    // The live 2026 templates.xml holds 988 real <Template> blocks.
    // 988 real <Template> blocks; the 544 inline <Template>Reference</Template>
    // lines inside <Properties> are not blocks (XMLISTAGOPEN/CLOSE semantics).
    assert_eq!(report.templates_written, 988);
    // The only warning is the file-name sanitization of a template whose name
    // contains `/` ("StarterObject Enter/Leave Point"); nothing is skipped.
    assert!(
        report
            .warnings
            .iter()
            .all(|warning| warning.contains("sanitized")),
        "{:?}",
        report.warnings
    );
    let product = report.templates_dir.join("Product.xml");
    assert!(product.is_file());
    let text = read_text(&product);
    assert!(text.trim_start().starts_with("<Template>"));
    assert!(text.trim_end().ends_with("</Template>"));
    assert!(text.contains("<Name>Product</Name>"));
    // Every written template parses as XML when wrapped in a root.
    for file in report.files.iter().take(40) {
        let wrapped = format!("<Root>{}</Root>", read_text(file));
        let document = Document::parse(&wrapped).expect("parse exported template");
        assert!(document.root_element().is_some(), "{}", file.display());
    }
}

// ---------------------------------------------------------------------------
// SPLITASSETS
// ---------------------------------------------------------------------------

fn split_fixture(temp: &tempfile::TempDir, assets_xml: &str) -> LocalSource {
    let source = temp.path().join("source");
    write_file(&source.join("assets.xml"), assets_xml);
    write_file(&source.join("templates.xml"), SPLIT_TEMPLATES);
    write_file(&source.join("properties.xml"), SPLIT_PROPERTIES);
    write_file(&source.join("texts_english.xml"), SPLIT_TEXTS);
    LocalSource {
        assets: source.join("assets.xml"),
        templates: source.join("templates.xml"),
        properties: source.join("properties.xml"),
        texts: Some(source.join("texts_english.xml")),
    }
}

const SPLIT_TEMPLATES: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<Templates>
  <Group>
    <Name>TestTemplates</Name>
    <Template>
      <Name>Guildhouse</Name>
      <Properties>
        <Standard>
          <Comments />
          <InfoDescription>0</InfoDescription>
          <Version>main</Version>
        </Standard>
        <Building>
          <AssociatedRegions>Colony01</AssociatedRegions>
        </Building>
      </Properties>
    </Template>
    <Template>
      <Name>Product</Name>
      <Properties>
        <Standard>
          <Version>main</Version>
        </Standard>
        <Product>
          <Name />
        </Product>
      </Properties>
    </Template>
  </Group>
</Templates>
"#;

const SPLIT_PROPERTIES: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<Properties>
  <Groups>
    <Group>
      <DefaultValues>
        <Standard>
          <Comments />
          <InfoDescription>0</InfoDescription>
          <Version>main</Version>
        </Standard>
        <TextPool>
          <Text>0</Text>
        </TextPool>
      </DefaultValues>
      <Name>Default</Name>
    </Group>
  </Groups>
</Properties>
"#;

const SPLIT_TEXTS: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<TextExport>
  <Texts>
    <Text><GUID>1001</GUID><Text>Guildhouse Name</Text></Text>
    <Text><GUID>1003</GUID><Text>Product Name</Text></Text>
  </Texts>
</TextExport>
"#;

const SPLIT_ASSETS: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<Assets>
  <Asset>
    <Template>Guildhouse</Template>
    <Values>
      <Standard>
        <GUID>1001</GUID>
        <Name>guild_origin</Name>
        <InfoDescription>1002</InfoDescription>
        <Version>custom</Version>
      </Standard>
      <Building>
        <AssociatedRegions>Colony01</AssociatedRegions>
      </Building>
    </Values>
  </Asset>
  <Asset>
    <Template>Product</Template>
    <Values>
      <Standard>
        <GUID>1003</GUID>
        <Name>product_origin</Name>
        <InfoDescription>1004</InfoDescription>
        <Version>custom</Version>
      </Standard>
      <Product>
        <Name>1005</Name>
      </Product>
    </Values>
  </Asset>
</Assets>
"#;

#[test]
fn split_assets_uses_gui_filter_file_not_used_templates() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    // The splitter GUI edits bin/assetsplit.txt; the old code read
    // bin/used_templates.txt because SPLITASSETS passed only `-u`.
    write_file(&app.join("bin/assetsplit.txt"), "Guildhouse\n");
    write_file(&app.join("bin/used_templates.txt"), "Product\n");
    let source = split_fixture(&temp, SPLIT_ASSETS);
    let target = temp.path().join("user-target");

    let options = SplitAssetsOptions::new(app.clone(), target.clone(), source.clone());
    let report = split_assets(&options).unwrap();
    assert_eq!(report.assets_dir, target.join("Assets"));
    assert_eq!(report.template_count, 1);
    assert_eq!(
        report.template_list_file,
        Some(app.join("bin/assetsplit.txt"))
    );
    assert_eq!(report.summary.assets_scanned, 2);
    // Only Guildhouse (GUID 1001) is extracted; Product is in the other list.
    assert_eq!(report.summary.assets_matched, 1);
    assert_eq!(report.summary.extracted_top_level, 1);
    // The splitter creates BaseAssetGUID unconditionally and SPLITASSETS
    // deletes it afterwards (68741), so it is gone after a successful run.
    assert!(report.base_asset_folder_removed);
    assert!(!target.join("Assets/BaseAssetGUID").exists());
    // -t sorts into template subfolders, -f/-c are active.
    let extracted = fs::read_dir(target.join("Assets/Guildhouse"))
        .expect("Guildhouse subfolder")
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    assert_eq!(extracted.len(), 1, "{extracted:?}");
    assert!(extracted[0].contains("1001"), "{extracted:?}");
    let wrapper = read_text(&target.join("Assets/Guildhouse").join(&extracted[0]));
    assert!(wrapper.contains("<Template>Guildhouse</Template>"));
    assert!(wrapper.contains("<AssociatedRegions>Colony01</AssociatedRegions>"));

    // Fallback: when assetsplit.txt is absent, used_templates.txt is used.
    fs::remove_file(app.join("bin/assetsplit.txt")).unwrap();
    let target2 = temp.path().join("user-target-2");
    let options2 = SplitAssetsOptions::new(&app, &target2, source.clone());
    let report2 = split_assets(&options2).unwrap();
    assert_eq!(
        report2.template_list_file,
        Some(app.join("bin/used_templates.txt"))
    );
    assert_eq!(report2.summary.assets_matched, 1);
    assert!(target2.join("Assets/Product").is_dir());
    assert!(!target2.join("Assets/Guildhouse").exists());

    // Explicit list file and other flag combinations.
    let filter = temp.path().join("filter.txt");
    write_file(&filter, "Product\n");
    let target3 = temp.path().join("user-target-3");
    let mut options3 = SplitAssetsOptions::new(&app, &target3, source.clone());
    options3.template_list = SplitTemplateList::File(filter);
    options3.subfolders = false;
    options3.fixes = false;
    options3.comments = false;
    let report3 = split_assets(&options3).unwrap();
    assert_eq!(report3.summary.extracted_top_level, 1);
    assert!(fs::read_dir(target3.join("Assets")).unwrap().any(|entry| {
        entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .contains("1003")
    }));
    // A missing explicit list is a structured error.
    let mut bad = SplitAssetsOptions::new(&app, temp.path().join("user-target-4"), source);
    bad.template_list = SplitTemplateList::File(temp.path().join("nope.txt"));
    assert!(matches!(split_assets(&bad), Err(ExportError::Split(_))));
}

#[test]
fn restore_standard_template_filter_handles_backup_spellings() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = temp.path().join("app");
    write_file(&app.join("bin/assetsplit.txt"), "Edited\n");
    write_file(&app.join("bin/assetsplit.Backup"), "Standard\n");
    let restored = restore_standard_template_filter(&app).unwrap();
    assert_eq!(restored, split_template_filter_path(&app));
    assert_eq!(read_text(&restored), "Standard\n");
    // Lower-case backup spelling also works.
    fs::remove_file(app.join("bin/assetsplit.Backup")).unwrap();
    write_file(&app.join("bin/assetsplit.backup"), "Standard2\n");
    restore_standard_template_filter(&app).unwrap();
    assert_eq!(read_text(&restored), "Standard2\n");
    // Missing backup is a structured error (GUI showed "Error restoring backup.").
    fs::remove_file(app.join("bin/assetsplit.backup")).unwrap();
    assert!(matches!(
        restore_standard_template_filter(&app),
        Err(ExportError::MissingInput(_))
    ));
}

/// Extract real `<Asset>` blocks (without `BaseAssetGUID`) of one template from
/// the retail `assets.xml` without parsing the 289 MB document.
fn extract_real_assets(assets_xml: &Path, template: &str, limit: usize) -> Option<String> {
    let text = fs::read_to_string(assets_xml).ok()?;
    let marker = format!("<Template>{template}</Template>");
    let mut output = String::from("<Assets>\n");
    let mut cursor = 0usize;
    let mut collected = 0usize;
    while collected < limit {
        let start = text[cursor..].find("<Asset>")? + cursor;
        let end = text[start..].find("</Asset>")? + start + "</Asset>".len();
        let block = &text[start..end];
        cursor = end;
        if block.contains(&marker) && !block.contains("<BaseAssetGUID>") {
            output.push_str(block);
            output.push('\n');
            collected += 1;
        }
    }
    if collected == 0 {
        return None;
    }
    output.push_str("</Assets>\n");
    Some(output)
}

#[test]
fn split_assets_real_retail_guildhouse_item_subset() {
    let Some(retail) = retail_live() else {
        return;
    };
    let assets_xml = retail.join("data/config/export/main/asset/assets.xml");
    let Some(subset) = extract_real_assets(&assets_xml, "GuildhouseItem", 3) else {
        return;
    };
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let source_dir = temp.path().join("source");
    write_file(&source_dir.join("assets.xml"), subset);
    // Real templates/properties/texts are used read-only.
    let source = LocalSource {
        assets: source_dir.join("assets.xml"),
        templates: retail.join("data/config/export/main/asset/templates.xml"),
        properties: retail.join("data/config/export/main/asset/properties.xml"),
        texts: Some(retail.join("data/config/gui/texts_english.xml")),
    };
    write_file(&app.join("bin/assetsplit.txt"), "GuildhouseItem\n");
    let target = temp.path().join("split-target");
    let options = SplitAssetsOptions::new(&app, &target, source);
    let report = split_assets(&options).unwrap();
    assert_eq!(report.summary.assets_scanned, 3);
    assert_eq!(report.summary.assets_matched, 3);
    assert_eq!(report.summary.extracted_top_level, 3);
    assert!(
        report.summary.warnings.is_empty(),
        "{:?}",
        report.summary.warnings
    );
    let folder = target.join("Assets/GuildhouseItem");
    let mut files: Vec<_> = fs::read_dir(&folder)
        .expect("GuildhouseItem output folder")
        .map(|entry| entry.unwrap().path())
        .collect();
    files.sort();
    assert_eq!(files.len(), 3);
    let first = parse_file(&files[0]);
    let root = first.root_element().unwrap();
    assert_eq!(first.name(root), Some("ModOps"));
    // Real translated names from texts_english.xml appear in the file names.
    assert!(
        files
            .iter()
            .any(|file| file.to_string_lossy().contains("Angler")),
        "{files:?}"
    );
    // Real comments from -c mention localized text (e.g. the item name).
    let text = read_text(&files[0]);
    assert!(
        text.contains("<!--"),
        "expected translated comments in {}",
        files[0].display()
    );
}

// ---------------------------------------------------------------------------
// Duplicate-GUID scan / plan_export
// ---------------------------------------------------------------------------

#[test]
fn scan_duplicate_guids_reports_other_mods_and_normalizes() {
    let temp = tempfile::TempDir::new().unwrap();
    let mods = temp.path().join("new_mods");
    let write_mod = |folder: &str, guids: &[&str]| {
        let asset = asset_body(guids[0], "Product", "X", "0");
        write_file(
            &mods
                .join(folder)
                .join("data/config/export/main/asset/assets.xml"),
            save_with_asset(guids[0], &asset),
        );
    };
    write_mod("_mod_a", &["1400002000"]);
    write_mod("_mod_b", &["1400002001"]);
    write_mod("_mod_c", &["1400002000"]);
    fs::create_dir_all(mods.join("_no_assets")).unwrap();
    write_file(
        &mods.join(".hidden/data/config/export/main/asset/assets.xml"),
        save_with_asset("1400002000", &asset_body("1400002000", "Product", "X", "0")),
    );
    // Malformed assets.xml is skipped, not fatal.
    write_file(
        &mods.join("_broken/data/config/export/main/asset/assets.xml"),
        "<ModOps><ModOp>",
    );

    let affected = scan_duplicate_guids(
        &mods,
        &["1400002000".to_owned(), "01400002000".to_owned()],
        None,
    )
    .unwrap();
    assert_eq!(affected, vec!["_mod_a", "_mod_c"]);
    // Excluding the export's own target folder avoids the self-report.
    let affected = scan_duplicate_guids(&mods, &["1400002000".to_owned()], Some("_mod_c")).unwrap();
    assert_eq!(affected, vec!["_mod_a"]);
    // Missing new_mods directory -> empty result; empty GUID list -> empty.
    assert!(
        scan_duplicate_guids(
            &temp.path().join("missing"),
            &["1400002000".to_owned()],
            None
        )
        .unwrap()
        .is_empty()
    );
    assert!(scan_duplicate_guids(&mods, &[], None).unwrap().is_empty());
}

#[test]
fn plan_export_reports_names_paths_and_duplicates() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    // Another mod already uses GUID 1400001000.
    let other = layout
        .new_mods_dir
        .join("_other_mod/data/config/export/main/asset/assets.xml");
    write_file(
        &other,
        save_with_asset(
            "1400001000",
            &asset_body("1400001000", "FactoryBuilding7", "Other", "0"),
        ),
    );
    let icon = temp.path().join("icon.png");
    write_file(&icon, ICON_BYTES);
    let mut request = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Factory,
        "Test Factory",
        "1400001000",
    )
    .with_description("A test factory", "1400001002")
    .with_region("Moderate")
    .with_icon(&icon)
    .with_model(ModelRequest::new("data/graphics/test/model.cfg"));
    request.save = SaveXml::Inline(factory_save());
    request.modinfo = Some(ModInfoRequest::default());
    let plan: ExportPlan = plan_export(&request).unwrap();
    assert_eq!(plan.editor, LegacyEditor::Factory);
    assert_eq!(plan.icon_name, "test_factory");
    assert_eq!(plan.mod_name, "test_factory_aw");
    assert_eq!(plan.folder_name, "_test_factory_aw");
    assert_eq!(plan.mod_dir, layout.new_mods_dir.join("_test_factory_aw"));
    assert!(!plan.exists);
    assert_eq!(plan.tag_type, "Factory");
    assert_eq!(
        plan.assets_xml_path,
        plan.mod_dir
            .join("data/config/export/main/asset/assets.xml")
    );
    assert_eq!(
        plan.icon_destination,
        Some(
            plan.mod_dir
                .join("data/modgraphics/icons/icon_test_factory.png")
        )
    );
    assert_eq!(
        plan.mirror_icon_destination,
        Some(app.join("modgraphics/data/modgraphics/icons/icon_test_factory.png"))
    );
    assert_eq!(
        plan.model_cfg_destination,
        Some(plan.mod_dir.join("data/graphics/test/model.cfg"))
    );
    assert_eq!(
        plan.model_ifo_destination,
        Some(plan.mod_dir.join("data/graphics/test/model.ifo"))
    );
    assert_eq!(plan.language_dir, plan.mod_dir.join(MOD_GUI_DIR));
    assert_eq!(plan.modinfo_path, Some(plan.mod_dir.join("modinfo.Json")));
    assert_eq!(plan.install_path, None);
    // Duplicate scan covers the asset GUID and description GUID; the plan uses
    // the GUIDs already present in the save document.
    assert_eq!(plan.duplicate_guids, vec!["_other_mod"]);
    assert!(plan.collector_guids.contains(&"1400001000".to_owned()));
    assert!(plan.collector_guids.contains(&"1400001002".to_owned()));

    // Public writes modinfo by default; non-Public only on request.
    let public = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Public,
        "Test Public",
        "1400001100",
    );
    assert!(plan_export(&public).unwrap().modinfo_path.is_some());
    let product = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Product,
        "Test Product",
        "1400001200",
    );
    assert!(plan_export(&product).unwrap().modinfo_path.is_none());
    // Sorter prefix affects folder and install path, not the mod name.
    let no_prefix = layout.clone().with_modtool_first(false);
    let mut request = ExportRequest::new(
        no_prefix,
        LegacyEditor::Factory,
        "Test Factory",
        "1400001000",
    )
    .with_region("Moderate");
    request.save = SaveXml::Inline(factory_save());
    request.install.target = Some(temp.path().join("game/mods"));
    let plan = plan_export(&request).unwrap();
    assert_eq!(plan.folder_name, "test_factory_aw");
    assert_eq!(
        plan.install_path,
        Some(temp.path().join("game/mods/test_factory_aw"))
    );

    // Existing folder is reported for the overwrite prompt.
    let mut existing = request.clone();
    existing.mod_name = Some("other_mod".to_owned());
    existing.layout = layout.clone();
    existing.install.target = None;
    let plan = plan_export(&existing).unwrap();
    assert!(plan.exists);
}

// ---------------------------------------------------------------------------
// build_mod: full pipeline
// ---------------------------------------------------------------------------

fn text_entries(document: &Document) -> Vec<(String, String)> {
    let root = document.root_element().expect("root element");
    let mut entries = Vec::new();
    for text in document.descendants_named(root, "Text") {
        let Some(guid) = document.child(text, "GUID") else {
            continue;
        };
        let Some(value) = document.child(text, "Text") else {
            continue;
        };
        let guid = document
            .text_content(guid)
            .map(|value| value.trim().to_owned())
            .unwrap_or_default();
        let value = document
            .text_content(value)
            .map(|value| value.into_owned())
            .unwrap_or_default();
        if !guid.is_empty() {
            entries.push((guid, value));
        }
    }
    entries
}

#[test]
fn build_mod_factory_full_pipeline_creates_complete_folder() {
    let temp = tempfile::TempDir::new().unwrap();
    let request = factory_request(&temp);
    let layout = request.layout.clone();
    let plan = plan_export(&request).unwrap();
    assert!(!plan.exists);
    assert_eq!(plan.mod_dir, layout.new_mods_dir.join("_test_factory_aw"));

    let result = build_mod(&request).unwrap();
    assert!(result.created);
    assert_eq!(result.mod_name, "test_factory_aw");
    assert_eq!(result.folder_name, "_test_factory_aw");
    assert_eq!(result.mod_dir, layout.new_mods_dir.join("_test_factory_aw"));
    assert_eq!(result.plan.mod_dir, result.mod_dir);
    assert!(!result.replaced_existing);
    assert!(result.leftover_paths.is_empty());
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert!(result.duplicate_guids.is_empty());
    assert!(result.install_error.is_none());

    // --- modtool.tag -----------------------------------------------------
    assert_eq!(result.tag_contents, "[ModTool]\r\nFactory\r\n");
    assert_eq!(
        fs::read(result.mod_dir.join("modtool.tag")).unwrap(),
        result.tag_contents.as_bytes()
    );

    // --- file list -------------------------------------------------------
    for expected in [
        "data/config/export/main/asset/assets.xml",
        "modtool.tag",
        "modinfo.Json",
        "data/modgraphics/icons/icon_test_factory.png",
        "data/graphics/test/model.cfg",
        "data/graphics/test/model.ifo",
        "data/graphics/test/texture.dds",
    ] {
        assert!(
            result.files.iter().any(|file| file == expected),
            "missing {expected} in {:?}",
            result.files
        );
        assert!(
            result.mod_dir.join(expected).is_file(),
            "missing on disk: {expected}"
        );
    }
    let mut expected_files = 1 + 1 + 1 + 11 + 1 + 3;
    for language in [
        "english",
        "german",
        "french",
        "italian",
        "chinese",
        "japanese",
        "korean",
        "polish",
        "russian",
        "spanish",
        "taiwanese",
    ] {
        let relative = format!("data/config/gui/texts_{language}.xml");
        assert!(result.files.contains(&relative), "missing {relative}");
        assert!(result.mod_dir.join(&relative).is_file());
        expected_files += 0;
    }
    assert_eq!(result.files.len(), 18, "{:?}", result.files);
    assert_eq!(expected_files, 18);
    // No staging leftovers in new_mods.
    let new_mods_entries: Vec<String> = fs::read_dir(&layout.new_mods_dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(new_mods_entries, vec!["_test_factory_aw"]);

    // --- icon ------------------------------------------------------------
    let icon = result.icon.as_ref().expect("icon report");
    assert!(icon.copied && icon.mirrored);
    assert_eq!(
        icon.destination,
        Some(
            result
                .mod_dir
                .join("data/modgraphics/icons/icon_test_factory.png")
        )
    );
    assert_eq!(
        icon.mirror_destination,
        Some(
            layout
                .app_dir()
                .join("modgraphics/data/modgraphics/icons/icon_test_factory.png")
        )
    );
    assert_eq!(
        fs::read(icon.destination.as_ref().unwrap()).unwrap(),
        ICON_BYTES
    );
    assert_eq!(
        fs::read(icon.mirror_destination.as_ref().unwrap()).unwrap(),
        ICON_BYTES
    );

    // --- model (FIXMODEL) -------------------------------------------------
    let model = result.model.as_ref().expect("model report");
    assert!(model.copied_cfg && model.copied_ifo && model.copied_graphics_folder);
    assert_eq!(model.graphics_files_copied, 3);
    assert_eq!(model.terrain_height_zeroed, 1);
    assert!(model.build_blocker_added);
    assert_eq!(
        model.cfg_destination,
        Some(result.mod_dir.join("data/graphics/test/model.cfg"))
    );
    assert_eq!(
        model.ifo_destination,
        Some(result.mod_dir.join("data/graphics/test/model.ifo"))
    );
    let cfg = read_text(model.cfg_destination.as_ref().unwrap());
    assert!(cfg.contains("<ADJUST_TO_TERRAIN_HEIGHT>0</ADJUST_TO_TERRAIN_HEIGHT>"));
    let ifo = read_text(model.ifo_destination.as_ref().unwrap());
    assert!(ifo.contains("<BuildBlocker>"));
    assert!(ifo.contains("      <xf>2</xf>\n      <zf>3</zf>"));
    assert!(ifo.contains("      <xf>-2</xf>\n      <zf>-3</zf>"));
    assert!(ifo.ends_with("</BuildBlocker>\n</Info>\n<Trailing>kept</Trailing>\n"));

    // --- SAVELANGUAGES ----------------------------------------------------
    assert_eq!(result.languages.files.len(), 11);
    assert_eq!(result.languages.entries_per_file, 3);
    for file in &result.languages.files {
        assert!(
            file.starts_with(&result.mod_dir),
            "{} not remapped",
            file.display()
        );
        assert!(file.is_file());
    }
    let english = result.mod_dir.join("data/config/gui/texts_english.xml");
    let document = parse_file(&english);
    let root = document.root_element().unwrap();
    assert_eq!(document.name(root), Some("ModOps"));
    let modop = document.child_elements(root).next().unwrap();
    assert_eq!(document.attr(modop, "Type").as_deref(), Some("add"));
    assert_eq!(
        document.attr(modop, "Path").as_deref(),
        Some("/TextExport/Texts")
    );
    assert_eq!(
        text_entries(&document),
        vec![
            ("1400001001".to_owned(), "Brick Chain".to_owned()),
            ("1400001000".to_owned(), "Test Factory".to_owned()),
            ("1400001002".to_owned(), "A test factory".to_owned()),
        ]
    );
    // All eleven files contain the same entries (SAVELANGUAGES contract).
    let baseline = fs::read(&english).unwrap();
    for file in &result.languages.files {
        assert_eq!(fs::read(file).unwrap(), baseline, "{}", file.display());
    }

    // --- assets.xml output order and content -----------------------------
    let assets_path = result.assets_xml_path();
    let assets = parse_file(&assets_path);
    let ops = modops_of(&assets);
    let templates: Vec<String> = ops
        .iter()
        .filter_map(|&op| path_text_of(&assets, op, &["Asset", "Template"]))
        .collect();
    // The pool-list and build-menu ModOps carry no <Asset>/<Template>; only the
    // asset, chain, two triggers and the reset register contribute templates.
    assert_eq!(
        templates,
        vec![
            "FactoryBuilding7",
            "ProductionChain",
            "Trigger",
            "Trigger",
            "Trigger"
        ]
    );
    assert_eq!(ops.len(), 7);

    // (0) editor asset + ModTool block
    assert_eq!(assets.attr(ops[0], "GUID").as_deref(), Some("100451"));
    assert_eq!(
        assets.attr(ops[0], "Type").as_deref(),
        Some("addNextSibling")
    );
    assert_eq!(
        asset_guid_of(&assets, ops[0]).as_deref(),
        Some("1400001000")
    );
    let modtool = {
        let asset = assets.find_path(ops[0], &["Asset"]).unwrap();
        let children: Vec<String> = assets
            .child_elements(asset)
            .filter_map(|child| assets.name(child).map(str::to_owned))
            .collect();
        assert_eq!(
            children.last().map(String::as_str),
            Some("ModTool"),
            "{children:?}"
        );
        assets.child(asset, "ModTool").unwrap()
    };
    assert_eq!(
        path_text_of(&assets, modtool, &["ModToolVersion"]).as_deref(),
        Some("24.10.2022")
    );
    assert_eq!(
        path_text_of(&assets, modtool, &["ModToolMenu"]).as_deref(),
        Some("prev;112790;1010207;2")
    );
    assert_eq!(
        path_text_of(&assets, modtool, &["ModToolTrigger"]).as_deref(),
        Some("1;1010266;1;1010266;1;;;;")
    );
    assert_eq!(
        path_text_of(&assets, modtool, &["ModToolRegions"]).as_deref(),
        Some("Moderate")
    );
    assert_eq!(
        path_text_of(&assets, modtool, &["ModToolAuthor"]).as_deref(),
        Some("Test Author")
    );
    assert_eq!(
        path_text_of(&assets, modtool, &["ModToolTiers"]).as_deref(),
        Some(vec!["0"; 14].join(";").as_str())
    );
    assert_eq!(
        path_text_of(&assets, modtool, &["ModToolProductionChain"]).as_deref(),
        Some("1400001001")
    );
    assert_eq!(
        path_text_of(&assets, modtool, &["ModToolEffectList"]).as_deref(),
        Some("112790")
    );
    assert_ne!(
        path_text_of(&assets, ops[0], &["Asset", "Values", "Standard", "Name"]).as_deref(),
        None
    );

    // (1) OUTPUTPRODUCTIONCHAIN
    assert_eq!(assets.attr(ops[1], "GUID").as_deref(), Some("500029"));
    assert_eq!(
        assets.attr(ops[1], "Type").as_deref(),
        Some("addNextSibling")
    );
    assert_eq!(
        path_text_of(
            &assets,
            ops[1],
            &["Asset", "Values", "ProductionChain", "Building"]
        )
        .as_deref(),
        Some("1400001000")
    );
    assert_eq!(
        path_text_of(&assets, ops[1], &["Asset", "Values", "Standard", "GUID"]).as_deref(),
        Some("1400001001")
    );
    assert_eq!(
        path_text_of(
            &assets,
            ops[1],
            &["Asset", "Values", "Standard", "IconFilename"]
        )
        .as_deref(),
        Some("data/modgraphics/icons/icon_test_factory.png")
    );
    let tier1 = assets
        .find_path(ops[1], &["Asset", "Values", "ProductionChain", "Tier1"])
        .expect("Tier1 element");
    let tier1_item = assets.child_elements(tier1).next().unwrap();
    assert_eq!(
        path_text_of(&assets, tier1_item, &["Building"]).as_deref(),
        Some("1010192")
    );
    let tier2 = assets.child(tier1_item, "Tier2").unwrap();
    let tier2_item = assets.child_elements(tier2).next().unwrap();
    assert_eq!(
        path_text_of(&assets, tier2_item, &["Building"]).as_deref(),
        Some("1010207")
    );
    let tier3 = assets.child(tier2_item, "Tier3").unwrap();
    let tier3_item = assets.child_elements(tier3).next().unwrap();
    assert_eq!(
        path_text_of(&assets, tier3_item, &["Building"]).as_deref(),
        Some("1010205")
    );

    // (2) OUTPUTPOOLLISTS
    assert_eq!(assets.attr(ops[2], "Type").as_deref(), Some("add"));
    assert_eq!(assets.attr(ops[2], "GUID").as_deref(), Some("112790"));
    assert_eq!(
        assets.attr(ops[2], "Path").as_deref(),
        Some("/Values/ItemEffectTargetPool/EffectTargetGUIDs")
    );
    assert_eq!(
        path_text_of(&assets, ops[2], &["Item", "GUID"]).as_deref(),
        Some("1400001000")
    );

    // (3) OUTPUTBUILDMENU: original menu (< base) receives the CHAIN GUID.
    assert_eq!(
        assets.attr(ops[3], "Type").as_deref(),
        Some("addPrevSibling")
    );
    assert_eq!(assets.attr(ops[3], "GUID").as_deref(), Some("112790"));
    let menu_path = assets.attr(ops[3], "Path").unwrap().into_owned();
    assert!(
        menu_path.starts_with(
            "/Values/ConstructionCategory/BuildingList/Item[Building=1010207 or (position()=1 "
        ),
        "{menu_path}"
    );
    assert_eq!(
        path_text_of(&assets, ops[3], &["Item", "Building"]).as_deref(),
        Some("1400001001")
    );

    // (4)+(5) OUTPUTTRIGGERS: unhide then unlock, allocated 1400000000/1.
    let allocated: Vec<String> = result
        .allocated_guids()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(allocated, vec!["1400000000", "1400000001", "1400000002"]);
    for (index, expected_role) in [(4usize, "UnhideAssets"), (5usize, "UnlockAssets")] {
        let op = ops[index];
        assert_eq!(assets.attr(op, "Type").as_deref(), Some("addnextSibling"));
        assert_eq!(assets.attr(op, "GUID").as_deref(), Some("130248"));
        assert_eq!(
            path_text_of(&assets, op, &["Asset", "Template"]).as_deref(),
            Some("Trigger")
        );
        let expected_guid = if index == 4 {
            "1400000000"
        } else {
            "1400000001"
        };
        assert_eq!(
            path_text_of(&assets, op, &["Asset", "Values", "Standard", "GUID"]).as_deref(),
            Some(expected_guid)
        );
        assert_eq!(
            path_text_of(&assets, op, &["Asset", "Values", "Standard", "Name"]).as_deref(),
            Some("MOD Trigger")
        );
        assert_eq!(
            path_text_of(
                &assets,
                op,
                &["Asset", "Values", "Trigger", "TriggerCondition", "Template"]
            )
            .as_deref(),
            Some("ConditionEvent")
        );
        assert_eq!(
            path_text_of(
                &assets,
                op,
                &[
                    "Asset",
                    "Values",
                    "Trigger",
                    "TriggerCondition",
                    "Values",
                    "ConditionEvent",
                    "ConditionEvent"
                ]
            )
            .as_deref(),
            Some("ObjectBuilt")
        );
        assert_eq!(
            path_text_of(
                &assets,
                op,
                &[
                    "Asset",
                    "Values",
                    "Trigger",
                    "TriggerCondition",
                    "Values",
                    "ConditionEvent",
                    "ContextAsset"
                ]
            )
            .as_deref(),
            Some("1010266")
        );
        let action = assets
            .find_path(
                op,
                &[
                    "Asset",
                    "Values",
                    "Trigger",
                    "TriggerActions",
                    "Item",
                    "TriggerAction",
                    "Values",
                    "ActionUnlockAsset",
                    expected_role,
                ],
            )
            .unwrap_or_else(|| panic!("missing {expected_role} action block"));
        let items: Vec<String> = assets
            .children_named(action, "Item")
            .filter_map(|item| path_text_of(&assets, item, &["Asset"]))
            .collect();
        assert_eq!(items, vec!["1400001000".to_owned()]);
    }
    let generation = result
        .rendered
        .trigger_generation
        .as_ref()
        .expect("trigger generation");
    assert_eq!(generation.triggers.len(), 2);
    let menu = result.build_menu().expect("build-menu output");
    assert_eq!(menu.menu_string, "prev;112790;1010207;2");
    assert!(menu.xml.contains("addPrevSibling"));
    assert_eq!(result.rendered.registry.len(), factory_registry().len() + 3);
    assert!(
        result
            .rendered
            .registry
            .contains(Guid::parse("1400000000").unwrap())
    );
    assert!(
        result
            .rendered
            .registry
            .contains(Guid::parse("1400000002").unwrap())
    );

    // (6) XML_OUTPUTTRIGGERRESET: registers both trigger assets.
    let reset = ops[6];
    assert_eq!(
        assets.attr(reset, "Type").as_deref(),
        Some("addNextSibling")
    );
    assert_eq!(assets.attr(reset, "GUID").as_deref(), Some("130248"));
    assert_eq!(
        path_text_of(&assets, reset, &["Asset", "Values", "Standard", "GUID"]).as_deref(),
        Some("1400000002")
    );
    assert_eq!(
        path_text_of(&assets, reset, &["Asset", "Values", "Standard", "Name"]).as_deref(),
        Some("Register")
    );
    let mut register_assets: Vec<String> = assets
        .descendants_named(reset, "TriggerAsset")
        .filter_map(|node| {
            assets
                .text_content(node)
                .map(|value| value.trim().to_owned())
        })
        .collect();
    register_assets.sort();
    assert_eq!(register_assets, vec!["1400000000", "1400000001"]);

    // --- production chain wrapper in EditorFiles/_tAll --------------------
    let chain_record = result.rendered.chain.as_ref().expect("chain outcome");
    assert_eq!(chain_record.chain_guid, "1400001001");
    assert_eq!(chain_record.template, "chain_add.xml");
    let wrapper = chain_record.t_all_file.clone();
    assert_eq!(
        wrapper.file_name().unwrap().to_string_lossy(),
        "1400001001 [ PC Test Factory_MOD].xml"
    );
    let wrapper_doc = parse_file(&wrapper);
    let wrapper_ops = modops_of(&wrapper_doc);
    assert_eq!(wrapper_ops.len(), 1);
    assert_eq!(
        wrapper_doc.attr(wrapper_ops[0], "GUID").as_deref(),
        Some("500029")
    );
    assert_eq!(
        path_text_of(
            &wrapper_doc,
            wrapper_ops[0],
            &["Asset", "Values", "ProductionChain", "Building"]
        )
        .as_deref(),
        Some("1400001000")
    );

    // --- MAKEJSON ---------------------------------------------------------
    let modinfo = result.modinfo.as_ref().expect("modinfo report");
    assert_eq!(modinfo.path, result.mod_dir.join("modinfo.Json"));
    assert_eq!(modinfo.info.version, "1");
    assert_eq!(modinfo.info.mod_id, "modtool_1400001000_1400001001");
    // OBJTOLANGDICT maps the chain GUID to the object name, so the description
    // of a chain-carrying mod lists the object name twice (legacy behavior).
    assert_eq!(
        modinfo.info.description.english.as_deref(),
        Some("Test Factory,Test Factory")
    );
    assert_eq!(
        modinfo.info.category.english.as_deref(),
        Some("FactoryBuilding7,ProductionChain,Trigger,Trigger,Trigger")
    );
    assert_eq!(modinfo.info.mod_name.english, "test_factory_aw");
    assert_eq!(modinfo.info.creator_name, "Test Author");
    let parsed_json: serde_json::Value = serde_json::from_str(&read_text(&modinfo.path))
        .expect("generated modinfo.Json is valid JSON");
    assert_eq!(parsed_json["ModID"], "modtool_1400001000_1400001001");
    assert_eq!(
        parsed_json["Category"]["German"],
        "FactoryBuilding7,ProductionChain,Trigger,Trigger,Trigger"
    );
    assert_eq!(
        parsed_json["Description"]["French"],
        "Test Factory,Test Factory"
    );

    // --- AUTOINSTALL ------------------------------------------------------
    let install = result.install.as_ref().expect("install outcome");
    assert_eq!(install.action, InstallAction::Install);
    assert!(!install.dry_run);
    assert_eq!(
        install.target,
        layout
            .new_mods_dir
            .parent()
            .unwrap()
            .join("game/mods/_test_factory_aw")
    );
    assert_eq!(
        fs::read(
            install
                .target
                .join("data/config/export/main/asset/assets.xml")
        )
        .unwrap(),
        fs::read(&assets_path).unwrap()
    );
    assert!(install.target.join("modinfo.Json").is_file());
    assert!(
        install
            .target
            .join("data/modgraphics/icons/icon_test_factory.png")
            .is_file()
    );
}

#[test]
fn build_mod_public_writes_default_modinfo_and_vehicle_skips_build_blocker() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    let model_dir = app.join("modgraphics/data/graphics/test");
    write_file(&model_dir.join("model.cfg"), b"<Model/>\n");
    write_file(&model_dir.join("model.ifo"), b"<Info>\n  <Foo/>\n</Info>\n");
    let icon = temp.path().join("icon.png");
    write_file(&icon, ICON_BYTES);

    // --- Public: MAKEJSON runs by default, BuildBlocker is inserted --------
    let save = save_with_asset(
        "1400001100",
        &asset_body("1400001100", "PublicBuilding", "Test Public", "1400001101"),
    );
    let request = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Public,
        "Test Public",
        "1400001100",
    )
    .with_description("A public building", "1400001101")
    .with_region("Moderate")
    .with_save_xml(save)
    .with_icon(&icon)
    .with_model(ModelRequest::new("data/graphics/test/model.cfg"))
    .with_languages(LanguagesRequest::new(dictionary(&[
        ("1400001100", "Test Public"),
        ("1400001101", "A public building"),
    ])));
    let result = build_mod(&request).unwrap();
    assert_eq!(result.folder_name, "_test_public_aw");
    assert_eq!(result.mod_dir, layout.new_mods_dir.join("_test_public_aw"));
    let modinfo = result.modinfo.as_ref().expect("Public must write MAKEJSON");
    assert_eq!(modinfo.info.mod_id, "modtool_1400001100");
    assert_eq!(
        modinfo.info.description.english.as_deref(),
        Some("Test Public")
    );
    assert_eq!(
        modinfo.info.category.english.as_deref(),
        Some("PublicBuilding")
    );
    assert_eq!(modinfo.info.mod_name.english, "test_public_aw");
    assert_eq!(modinfo.info.creator_name, "Test Author");
    let model = result.model.as_ref().unwrap();
    assert!(model.build_blocker_added);
    let ifo = read_text(model.ifo_destination.as_ref().unwrap());
    assert!(ifo.contains("      <xf>1.5</xf>\n      <zf>1.5</zf>"));
    assert!(ifo.contains("      <xf>-1.5</xf>\n      <zf>-1.5</zf>"));
    assert!(result.mod_dir.join("modtool.tag").is_file());
    assert_eq!(result.tag_contents, "[ModTool]\r\nPublic\r\n");
    let assets = parse_file(&result.assets_xml_path());
    let ops = modops_of(&assets);
    assert_eq!(ops.len(), 1);
    assert_eq!(
        path_text_of(&assets, ops[0], &["Asset", "ModTool", "ModToolTrigger"]).as_deref(),
        Some("3;;;;;;;;")
    );
    // No build menu / pools / triggers were requested: no ModToolMenu/EffectList.
    let modtool = assets
        .child(assets.find_path(ops[0], &["Asset"]).unwrap(), "ModTool")
        .unwrap();
    assert!(assets.child(modtool, "ModToolMenu").is_none());
    assert!(assets.child(modtool, "ModToolEffectList").is_none());
    // SAFELANGUAGES wrote the object name and description entries.
    let english = parse_file(&result.mod_dir.join("data/config/gui/texts_english.xml"));
    assert_eq!(
        text_entries(&english),
        vec![
            ("1400001100".to_owned(), "Test Public".to_owned()),
            ("1400001101".to_owned(), "A public building".to_owned()),
        ]
    );

    // --- Vehicle: no region suffix, no BuildBlocker, no modinfo ------------
    let save = save_with_asset(
        "1400001200",
        &asset_body("1400001200", "Ship", "Test Ship", "0"),
    );
    let mut request = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Vehicle,
        "Test Ship",
        "1400001200",
    )
    .with_region("Moderate")
    .with_save_xml(save)
    .with_model(ModelRequest::new("data/graphics/test/model.cfg"));
    request.languages = Some(LanguagesRequest::new(dictionary(&[(
        "1400001200",
        "Test Ship",
    )])));
    let result = build_mod(&request).unwrap();
    assert_eq!(result.folder_name, "_test_ship");
    assert_eq!(result.tag_contents, "[ModTool]\r\nVehicle\r\n");
    assert!(result.modinfo.is_none());
    assert!(!result.mod_dir.join("modinfo.Json").exists());
    assert!(!result.files.iter().any(|file| file.contains("modinfo")));
    let model = result.model.as_ref().unwrap();
    assert!(!model.build_blocker_added);
    assert!(!read_text(model.ifo_destination.as_ref().unwrap()).contains("BuildBlocker"));
    assert_eq!(
        text_entries(&parse_file(
            &result.mod_dir.join("data/config/gui/texts_english.xml")
        )),
        vec![("1400001200".to_owned(), "Test Ship".to_owned())]
    );
}

#[test]
fn build_mod_overwrite_policy_atomicity_and_self_save() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    let target = layout.new_mods_dir.join("_test_factory_aw");
    write_file(&target.join("old-marker.txt"), "old mod content");
    write_file(
        &target.join("data/config/export/main/asset/assets.xml"),
        save_with_asset(
            "1400001000",
            &asset_body("1400001000", "FactoryBuilding7", "Old Factory", "0"),
        ),
    );
    let request = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Factory,
        "Test Factory",
        "1400001000",
    )
    .with_region("Moderate")
    .with_save_xml(factory_save());

    // Preflight sees the folder; the default policy refuses and keeps it.
    let plan = plan_export(&request).unwrap();
    assert!(plan.exists);
    let error = build_mod(&request).unwrap_err();
    assert!(matches!(error, ExportError::ModExists(_)), "{error}");
    assert!(target.join("old-marker.txt").is_file());
    assert_eq!(
        fs::read_dir(&layout.new_mods_dir).unwrap().count(),
        1,
        "no staging folder may be left behind"
    );

    // A failure during rendering (missing production-chain template) must not
    // touch the existing mod folder either (the original DirRemove'd it first).
    fs::remove_file(app.join("res/chain_add.xml")).unwrap();
    fs::remove_file(app.join("res/chain_replace.xml")).unwrap();
    let mut failing = request.clone();
    failing.overwrite = OverwritePolicy::Replace;
    failing.outputs.chain = Some(ChainOutputRequest {
        icon: "data/modgraphics/icons/icon_test.png".to_owned(),
        chain_guid: "1400001001".to_owned(),
        tiers: FactoryTierData::default(),
    });
    let error = build_mod(&failing).unwrap_err();
    assert!(matches!(error, ExportError::BuildMenu(_)), "{error}");
    assert!(
        target.join("old-marker.txt").is_file(),
        "old mod must survive a failed export"
    );
    assert_eq!(fs::read_dir(&layout.new_mods_dir).unwrap().count(), 1);

    // Saving from *inside* the replaced folder: the save file is read before
    // the old folder is swapped out, so the input cannot be lost.
    write_file(
        &target.join("data/config/export/main/asset/assets.xml"),
        format!("<!-- original save marker -->\n{}", factory_save()),
    );
    let mut self_save = request.clone();
    self_save.overwrite = OverwritePolicy::Replace;
    self_save.save = SaveXml::File(target.join("data/config/export/main/asset/assets.xml"));
    let result = build_mod(&self_save).unwrap();
    assert!(result.replaced_existing);
    assert!(!target.join("old-marker.txt").exists());
    let assets = read_text(&result.assets_xml_path());
    assert!(assets.contains("<!-- original save marker -->"));
    assert!(assets.contains("<ModTool>"));
    assert!(assets.contains("<Name>Test Factory</Name>"));

    // Duplicate GUIDs in another mod are reported; the export's own target
    // folder (here the old _test_factory_aw) is not a duplicate.
    let other = layout
        .new_mods_dir
        .join("_other_mod/data/config/export/main/asset/assets.xml");
    write_file(
        &other,
        save_with_asset(
            "1400001000",
            &asset_body("1400001000", "FactoryBuilding7", "Other Factory", "0"),
        ),
    );
    let mut duplicate_check = request.clone();
    duplicate_check.save = SaveXml::Inline(factory_save());
    duplicate_check.outputs = ExportOutputs::default();
    let plan = plan_export(&duplicate_check).unwrap();
    assert_eq!(plan.duplicate_guids, vec!["_other_mod"]);
    duplicate_check.overwrite = OverwritePolicy::Replace;
    let result = build_mod(&duplicate_check).unwrap();
    assert_eq!(result.duplicate_guids, vec!["_other_mod"]);
    assert!(
        result
            .warnings
            .iter()
            .any(|warning| warning.contains("double GUIDs found in: _other_mod")),
        "{:?}",
        result.warnings
    );
}

#[test]
fn build_mod_install_backup_dry_run_and_failure_reporting() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    let game_mods = temp.path().join("game/mods");
    write_file(&game_mods.join("_simple_mod/old.txt"), "old installed mod");
    let save = save_with_asset(
        "1400001300",
        &asset_body("1400001300", "GuildhouseItem", "Simple Mod", "0"),
    );

    // Backup policy: the old installed mod is moved to -<name>.0001.
    let request = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Item,
        "Simple Mod",
        "1400001300",
    )
    .with_save_xml(save.clone())
    .with_install(InstallOptions {
        target: Some(game_mods.clone()),
        backup_existing: true,
        dry_run: false,
    });
    let result = build_mod(&request).unwrap();
    assert_eq!(result.folder_name, "_simple_mod");
    let install = result.install.as_ref().expect("install outcome");
    assert_eq!(install.action, InstallAction::Backup);
    let backup = install.backup_path.as_ref().expect("backup path");
    assert_eq!(backup, &game_mods.join("-_simple_mod.0001"));
    assert_eq!(read_text(&backup.join("old.txt")), "old installed mod");
    assert!(
        game_mods
            .join("_simple_mod/data/config/export/main/asset/assets.xml")
            .is_file()
    );
    assert!(game_mods.join("_simple_mod/modtool.tag").is_file());
    // The installed files match the new_mods folder.
    assert_eq!(
        fs::read(game_mods.join("_simple_mod/data/config/export/main/asset/assets.xml")).unwrap(),
        fs::read(result.assets_xml_path()).unwrap()
    );

    // Dry-run install: plan only, nothing is copied to the game directory.
    let dry_target = temp.path().join("game/mods-dry");
    let dry = ExportRequest::new(layout.clone(), LegacyEditor::Item, "Dry Run", "1400001310")
        .with_save_xml(save_with_asset(
            "1400001310",
            &asset_body("1400001310", "GuildhouseItem", "Dry Run", "0"),
        ))
        .with_install(InstallOptions {
            target: Some(dry_target.clone()),
            backup_existing: false,
            dry_run: true,
        });
    let result = build_mod(&dry).unwrap();
    assert_eq!(result.folder_name, "_dry_run");
    let install = result.install.as_ref().expect("dry-run outcome");
    assert!(install.dry_run);
    assert_eq!(install.action, InstallAction::Install);
    assert!(!dry_target.join("_dry_run").exists());
    assert!(!layout.new_mods_dir.join("_dry_run/assets.xml").is_file());
    assert!(
        layout
            .new_mods_dir
            .join("_dry_run/data/config/export/main/asset/assets.xml")
            .is_file()
    );

    // Install failure: the mod folder is still created and the failure is
    // reported in install_error + warnings (AUTOINSTALL's "Error installing MOD!").
    let broken_root = temp.path().join("game/mods-broken");
    write_file(
        &broken_root,
        "a file where the mod root should be a directory",
    );
    let failing = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Item,
        "Failing Mod",
        "1400001320",
    )
    .with_save_xml(save_with_asset(
        "1400001320",
        &asset_body("1400001320", "GuildhouseItem", "Failing Mod", "0"),
    ))
    .with_install(InstallOptions {
        target: Some(broken_root.clone()),
        backup_existing: false,
        dry_run: false,
    });
    let result = build_mod(&failing).unwrap();
    assert_eq!(result.folder_name, "_failing_mod");
    assert!(result.install.is_none());
    let message = result.install_error.expect("install error message");
    assert!(message.contains("MOD NOT installed"), "{message}");
    assert!(
        result
            .warnings
            .iter()
            .any(|warning| warning.contains("MOD NOT installed"))
    );
    assert!(
        result
            .mod_dir
            .join("data/config/export/main/asset/assets.xml")
            .is_file()
    );
}

#[test]
fn build_mod_validation_and_non_fatal_warnings() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));

    // Empty cleaned object name.
    let empty_name = ExportRequest::new(layout.clone(), LegacyEditor::Item, "", "1400001400");
    assert!(matches!(
        plan_export(&empty_name),
        Err(ExportError::InvalidInput(_))
    ));
    assert!(matches!(
        build_mod(&empty_name),
        Err(ExportError::InvalidInput(_))
    ));

    // Invalid tag content type (line break / comment delimiter).
    let mut bad_tag =
        ExportRequest::new(layout.clone(), LegacyEditor::Item, "Bad Tag", "1400001400")
            .with_tag_type("Bad--Tag");
    bad_tag.save = SaveXml::Inline(save_with_asset(
        "1400001400",
        &asset_body("1400001400", "GuildhouseItem", "Bad Tag", "0"),
    ));
    assert!(matches!(
        plan_export(&bad_tag),
        Err(ExportError::Metadata(_))
    ));

    // Missing save file.
    let missing_save = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Item,
        "Missing Save",
        "1400001400",
    )
    .with_save_file(temp.path().join("does-not-exist.xml"));
    assert!(matches!(
        plan_export(&missing_save),
        Err(ExportError::MissingInput(_))
    ));
    assert!(matches!(
        build_mod(&missing_save),
        Err(ExportError::MissingInput(_))
    ));

    // Save document without ModOp/Asset: render fails before anything is written.
    let empty_save = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Item,
        "Empty Save",
        "1400001400",
    )
    .with_save_xml("<ModOps/>\n");
    let error = build_mod(&empty_save).unwrap_err();
    assert!(matches!(error, ExportError::InvalidInput(_)), "{error}");
    assert!(!layout.new_mods_dir.join("_empty_save").exists());
    assert!(
        !layout.new_mods_dir.exists(),
        "nothing may be created for a failed export"
    );

    // Wrong root element is reported as a ModOps validation problem.
    let wrong_root = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Item,
        "Wrong Root",
        "1400001400",
    )
    .with_save_xml("<Asset><Values/></Asset>");
    let error = plan_export(&wrong_root).unwrap_err();
    assert!(
        matches!(
            error,
            ExportError::InvalidSaveXml(_) | ExportError::ModOps(_)
        ),
        "{error}"
    );

    // Unsafe modinfo name / model path are rejected in the preflight.
    let mut bad_modinfo =
        ExportRequest::new(layout.clone(), LegacyEditor::Item, "Bad Info", "1400001400")
            .with_save_xml(save_with_asset(
                "1400001400",
                &asset_body("1400001400", "GuildhouseItem", "Bad Info", "0"),
            ));
    bad_modinfo.modinfo = Some(ModInfoRequest {
        file_name: Some("../modinfo.json".to_owned()),
        ..ModInfoRequest::default()
    });
    assert!(matches!(
        plan_export(&bad_modinfo),
        Err(ExportError::UnsafePath { .. })
    ));
    let bad_model = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Item,
        "Bad Model",
        "1400001400",
    )
    .with_save_xml(save_with_asset(
        "1400001400",
        &asset_body("1400001400", "GuildhouseItem", "Bad Model", "0"),
    ))
    .with_model(ModelRequest::new("../evil.cfg"));
    assert!(matches!(
        plan_export(&bad_model),
        Err(ExportError::UnsafePath { .. })
    ));

    // Missing icon and missing model are non-fatal warnings; the export still
    // produces a usable mod folder.
    let mut warnings_request =
        ExportRequest::new(layout.clone(), LegacyEditor::Item, "Warn Me", "1400001400")
            .with_save_xml(save_with_asset(
                "1400001400",
                &asset_body("1400001400", "GuildhouseItem", "Warn Me", "0"),
            ))
            .with_icon(temp.path().join("missing-icon.png"))
            .with_model(ModelRequest::new("data/graphics/missing/model.cfg"));
    warnings_request.mirror_icon_to_app = false;
    let result = build_mod(&warnings_request).unwrap();
    assert_eq!(result.folder_name, "_warn_me");
    let icon = result.icon.as_ref().unwrap();
    assert!(!icon.copied && !icon.mirrored);
    assert!(
        result
            .warnings
            .iter()
            .any(|warning| warning.contains("icon source is missing"))
    );
    assert!(
        result
            .warnings
            .iter()
            .any(|warning| warning.contains("model source file is missing"))
    );
    assert!(
        !result
            .mod_dir
            .join("data/modgraphics/icons/icon_warn_me.png")
            .exists()
    );
    assert!(
        !result
            .mod_dir
            .join("data/graphics/missing/model.cfg")
            .exists()
    );
    assert!(result.assets_xml_path().is_file());
}

#[test]
fn render_export_outputs_is_side_effect_free_without_chain() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    let request = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Item,
        "Render Only",
        "1400001500",
    )
    .with_save_xml(save_with_asset(
        "1400001500",
        &asset_body("1400001500", "GuildhouseItem", "Render Only", "0"),
    ));
    let rendered = render_export_outputs(&request).unwrap();
    let document = parse_text(&rendered.assets_xml);
    let ops = modops_of(&document);
    assert_eq!(ops.len(), 1);
    assert!(path_text_of(&document, ops[0], &["Asset", "ModTool", "ModToolAuthor"]).is_some());
    assert_eq!(rendered.allocated_guids, Vec::<Guid>::new());
    assert!(rendered.build_menu.is_none());
    assert!(rendered.chain.is_none());
    assert!(rendered.trigger_generation.is_none());
    assert!(rendered.reset_trigger.is_none());
    assert!(rendered.duplicate_guids.is_empty());
    // No mod folder and no audio/trigger files were created by rendering.
    assert!(!layout.new_mods_dir.exists());
    assert!(!layout.new_mods_dir.join("_render_only").exists());

    // The default ModToolTrigger is the always-true radio (3).
    assert_eq!(
        path_text_of(&document, ops[0], &["Asset", "ModTool", "ModToolTrigger"]).as_deref(),
        Some("3;;;;;;;;")
    );
}

#[test]
fn vehicle_skin_language_entries_reads_skin_wrappers() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    let t_all = app.join("EditorFiles/_tAll");
    write_file(
        &t_all.join("5000 [Skin_MOD].xml"),
        r#"<ModOps><ModOp GUID='5000' Type="Replace" Path="/"><Asset><Template>Skin</Template><Values>
<Standard><GUID>5000</GUID><Name>Skin</Name></Standard>
<Skin><SkinName>5001</SkinName><SkinDescription>5002</SkinDescription></Skin>
</Values></Asset></ModOp></ModOps>"#,
    );
    write_file(
        &t_all.join("5010 [Skin no desc].xml"),
        r#"<ModOps><ModOp GUID='5010' Type="Replace" Path="/"><Asset><Values>
<Skin><SkinName>5011</SkinName></Skin>
</Values></Asset></ModOp></ModOps>"#,
    );
    let dictionary = dictionary(&[
        ("5000", "Red Skin"),
        ("5001", "Bright Red"),
        ("5002", "A red paint job"),
        ("5010", "No Description Skin"),
        ("5011", "No Description Skin"),
    ]);
    let entries = vehicle_skin_language_entries(
        &layout,
        &["5000".to_owned(), "5010".to_owned(), "9999".to_owned()],
        &dictionary,
    )
    .unwrap();
    assert_eq!(
        entries,
        vec![
            ("5001".to_owned(), "Red Skin".to_owned()),
            ("5002".to_owned(), "A red paint job".to_owned()),
            ("5011".to_owned(), "No Description Skin".to_owned()),
        ]
    );
}

// ---------------------------------------------------------------------------
// Real retail full export
// ---------------------------------------------------------------------------

fn retag_real_asset(block: &str, new_guid: &str, new_desc: &str, new_name: &str) -> String {
    let standard = block.find("<Standard>").expect("<Standard> in real asset");
    let guid_start = block[standard..].find("<GUID>").unwrap() + standard + "<GUID>".len();
    let guid_end = block[guid_start..].find("</GUID>").unwrap() + guid_start;
    let original_guid = block[guid_start..guid_end].to_owned();
    let mut output = block.replacen(
        &format!("<GUID>{original_guid}</GUID>"),
        &format!("<GUID>{new_guid}</GUID>"),
        1,
    );
    let desc_start = output.find("<InfoDescription>").unwrap() + "<InfoDescription>".len();
    let desc_end = output[desc_start..].find("</InfoDescription>").unwrap() + desc_start;
    let original_desc = output[desc_start..desc_end].to_owned();
    output = output.replacen(
        &format!("<InfoDescription>{original_desc}</InfoDescription>"),
        &format!("<InfoDescription>{new_desc}</InfoDescription>"),
        1,
    );
    let name_start = output.find("<Name>").unwrap() + "<Name>".len();
    let name_end = output[name_start..].find("</Name>").unwrap() + name_start;
    let original_name = output[name_start..name_end].to_owned();
    output = output.replacen(
        &format!("<Name>{original_name}</Name>"),
        &format!("<Name>{new_name}</Name>"),
        1,
    );
    output
}

#[test]
fn real_retail_item_build_mod_end_to_end() {
    let Some(retail) = retail_live() else {
        return;
    };
    let assets_xml = retail.join("data/config/export/main/asset/assets.xml");
    let Some(block) = extract_real_assets(&assets_xml, "GuildhouseItem", 1) else {
        return;
    };
    // xtract_real_assets wraps the blocks in <Assets> for the splitter; the
    // export needs the bare <Asset> subtree.
    let inner_start = block.find("<Asset>").unwrap();
    let inner_end = block.rfind("</Asset>").unwrap() + "</Asset>".len();
    let real_item = retag_real_asset(
        &block[inner_start..inner_end],
        "1400001900",
        "1400001901",
        "Real Retail Item",
    );
    assert!(real_item.contains("<Template>GuildhouseItem</Template>"));
    assert!(real_item.contains("<GUID>1400001900</GUID>"));
    assert!(real_item.contains("<InfoDescription>1400001901</InfoDescription>"));
    assert!(real_item.contains("<Allocation>HarborOffice</Allocation>"));

    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    write_file(
        &app.join("modgraphics/data/graphics/test/model.cfg"),
        b"<Model>\n  <ADJUST_TO_TERRAIN_HEIGHT>\n</Model>\n",
    );
    write_file(
        &app.join("modgraphics/data/graphics/test/model.ifo"),
        b"<Info>\n  <Foo>bar</Foo>\n</Info>\n",
    );
    let icon = temp.path().join("icon.png");
    write_file(&icon, ICON_BYTES);

    let mut registry = GuidRegistry::with_legacy_reservations();
    for guid in ["1400001900", "1400001901"] {
        registry.insert_str(guid, "test fixture").unwrap();
    }
    // SAVEITEM uses the item anchor 191388 for new assets (57266-57290).
    let save = save_with_asset_anchor("1400001900", &real_item, "191388");
    let mut request = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Item,
        "Real Retail Item",
        "1400001900",
    )
    .with_description("Real retail item description", "1400001901")
    .with_region("Moderate")
    .with_save_xml(save)
    .with_names(NameTable::from_pairs([("1400001900", "Real Retail Item")]))
    .with_guid_registry(registry)
    .with_icon(&icon)
    .with_model(ModelRequest::new("data/graphics/test/model.cfg"))
    .with_languages(LanguagesRequest::new(dictionary(&[
        ("1400001900", "Real Retail Item"),
        ("1400001901", "Real retail item description"),
    ])))
    .with_modinfo(ModInfoRequest::default());
    request.outputs = ExportOutputs {
        build_menu: Some(BuildMenuList {
            rows: vec![BuildMenuRow {
                menu_name: "Harbour".to_owned(),
                position_label: "before".to_owned(),
                object_name: "Anchor".to_owned(),
                menu_id: "112790".to_owned(),
                position_id: "192450".to_owned(),
                mode: InsertMode::Before,
                emergency_position: 1,
            }],
        }),
        cursor_position: 1,
        triggers: Some(TriggerExportRequest {
            state: TriggerState::default(),
            options: TriggerOutputOptions::default(),
            names: trigger_names(&[("1400001900", "Real Retail Item")]),
        }),
        create_reset_trigger: true,
        ..ExportOutputs::default()
    };

    let result = build_mod(&request).unwrap();
    assert_eq!(result.folder_name, "_real_retail_item");
    assert_eq!(
        result.mod_dir,
        layout.new_mods_dir.join("_real_retail_item")
    );
    assert!(result.install.is_none());
    // Allocated: always-true trigger 1400000000, reset trigger 1400000001.
    assert_eq!(
        result
            .allocated_guids()
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
        vec!["1400000000", "1400000001"]
    );

    // --- assets.xml: real fields + build menu + trigger + reset + ModTool ---
    let assets = parse_file(&result.assets_xml_path());
    let ops = modops_of(&assets);
    assert_eq!(ops.len(), 4, "{:?}", ops.len());
    assert_eq!(assets.attr(ops[0], "GUID").as_deref(), Some("191388"));
    assert_eq!(
        assets.attr(ops[0], "Type").as_deref(),
        Some("addNextSibling")
    );
    assert_eq!(
        path_text_of(&assets, ops[0], &["Asset", "Template"]).as_deref(),
        Some("GuildhouseItem")
    );
    assert_eq!(
        path_text_of(&assets, ops[0], &["Asset", "Values", "Standard", "GUID"]).as_deref(),
        Some("1400001900")
    );
    assert_eq!(
        path_text_of(&assets, ops[0], &["Asset", "Values", "Standard", "Name"]).as_deref(),
        Some("Real Retail Item")
    );
    assert_eq!(
        path_text_of(
            &assets,
            ops[0],
            &["Asset", "Values", "Standard", "InfoDescription"]
        )
        .as_deref(),
        Some("1400001901")
    );
    // Genuine retail fields survived the export pipeline.
    let raw = result.assets_xml();
    assert!(raw.contains("<Allocation>HarborOffice</Allocation>"));
    assert!(raw.contains("<FactoryUpgrade>"));
    assert!(raw.contains("<ItemEffect>"));
    assert!(raw.contains("<ExpeditionAttribute>"));
    assert!(raw.contains("<ModTool>"));

    // Build-menu ModOp for an original menu without chain -> object GUID.
    assert_eq!(assets.attr(ops[1], "GUID").as_deref(), Some("112790"));
    assert_eq!(
        assets.attr(ops[1], "Type").as_deref(),
        Some("addPrevSibling")
    );
    assert_eq!(
        path_text_of(&assets, ops[1], &["Item", "Building"]).as_deref(),
        Some("1400001900")
    );

    // Always-true trigger + its reset register.
    assert_eq!(
        path_text_of(
            &assets,
            ops[2],
            &["Asset", "Values", "Trigger", "TriggerCondition", "Template"]
        )
        .as_deref(),
        Some("ConditionAlwaysTrue")
    );
    assert_eq!(
        path_text_of(&assets, ops[2], &["Asset", "Values", "Standard", "GUID"]).as_deref(),
        Some("1400000000")
    );
    assert_eq!(
        path_text_of(&assets, ops[3], &["Asset", "Values", "Standard", "GUID"]).as_deref(),
        Some("1400000001")
    );
    let reset_assets: Vec<String> = assets
        .descendants_named(ops[3], "TriggerAsset")
        .filter_map(|node| {
            assets
                .text_content(node)
                .map(|value| value.trim().to_owned())
        })
        .collect();
    assert_eq!(reset_assets, vec!["1400000000"]);

    // --- modinfo.Json: category pattern matches the shipped trigger mod -----
    let modinfo = result.modinfo.as_ref().expect("modinfo written");
    assert_eq!(modinfo.info.mod_id, "modtool_1400001900");
    assert_eq!(
        modinfo.info.description.english.as_deref(),
        Some("Real Retail Item")
    );
    assert_eq!(
        modinfo.info.category.english.as_deref(),
        Some("GuildhouseItem,Trigger,Trigger")
    );
    assert_eq!(modinfo.info.mod_name.english, "real_retail_item");
    let json: serde_json::Value = serde_json::from_str(&read_text(&modinfo.path)).unwrap();
    assert_eq!(json["ModID"], "modtool_1400001900");
    assert_eq!(
        json["Category"]["English"],
        "GuildhouseItem,Trigger,Trigger"
    );

    // --- translations, tag, icon, model, chain wrapper ----------------------
    let english = parse_file(&result.mod_dir.join("data/config/gui/texts_english.xml"));
    assert_eq!(
        text_entries(&english),
        vec![
            ("1400001900".to_owned(), "Real Retail Item".to_owned()),
            (
                "1400001901".to_owned(),
                "Real retail item description".to_owned()
            ),
        ]
    );
    assert_eq!(result.tag_contents, "[ModTool]\r\nItem\r\n");
    assert!(
        result
            .mod_dir
            .join("data/modgraphics/icons/icon_real_retail_item.png")
            .is_file()
    );
    let model = result.model.as_ref().expect("model report");
    assert!(model.build_blocker_added);
    assert!(read_text(model.ifo_destination.as_ref().unwrap()).contains("<BuildBlocker>"));
    // No production chain was requested: no _tAll chain wrapper.
    let t_all_entries: Vec<String> = fs::read_dir(app.join("EditorFiles/_tAll"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(t_all_entries.is_empty(), "{t_all_entries:?}");
    // The generated folder is a valid legacy mod folder for the installer.
    let store = modtool_mods::ModStore::new(temp.path().join("check/mods"));
    let outcome = store
        .install(&modtool_mods::InstallRequest::new(&result.mod_dir))
        .unwrap();
    assert_eq!(outcome.action, InstallAction::Install);
}

// ---------------------------------------------------------------------------
// Public re-exports and further defect coverage
// ---------------------------------------------------------------------------

#[test]
fn export_module_reexports_buildmenu_output_builders() {
    // The three OUTPUT* builders already ported in `buildmenu` are available
    // through the export module for GUI/CLI callers.
    let pool = modtool_features::export::output_pool_lists(
        &[PoolListRow {
            name: "112790".to_owned(),
            guid: "112790".to_owned(),
        }],
        "1400000001",
    )
    .unwrap();
    assert!(pool.contains("<ModOp Type=\"add\" GUID='112790'"));
    assert!(pool.contains("<!-- Pool Lists -->"));
    assert!(pool.contains("<GUID>1400000001</GUID>"));

    let layout = modtool_features::buildmenu::BuildMenuLayout::new("C:/modtool", "C:/mods");
    let menu = modtool_features::export::output_build_menu(
        &BuildMenuList {
            rows: vec![BuildMenuRow {
                menu_name: "Harbour".to_owned(),
                position_label: "before".to_owned(),
                object_name: "Test".to_owned(),
                menu_id: "112790".to_owned(),
                position_id: "1010207".to_owned(),
                mode: InsertMode::Before,
                emergency_position: 1,
            }],
        },
        "1400000001",
        None,
        3,
        &layout,
    )
    .unwrap();
    assert!(menu.xml.contains("addPrevSibling"));
    assert_eq!(menu.menu_string, "prev;112790;1010207;3");
    assert!(
        modtool_features::buildmenu::output_pool_lists(
            &[PoolListRow {
                name: "112790".to_owned(),
                guid: "112790".to_owned()
            }],
            "1400000001"
        )
        .is_some()
    );
}

#[test]
fn make_json_deduplicates_guids_and_keeps_template_duplicates() {
    let assets = r#"<ModOps>
  <ModOp GUID='1' Type="Replace" Path="/"><Asset><Template>Product</Template><Values><Standard><GUID>1400000601</GUID></Standard><Nested><Standard><GUID>1400000601</GUID></Standard></Nested></Values></Asset></ModOp>
  <ModOp GUID='2' Type="Replace" Path="/"><Asset><Template>Product</Template><Values><Standard><GUID>1400000602</GUID></Standard></Values></Asset></ModOp>
</ModOps>"#;
    let info = make_json(
        assets,
        "Dedupe",
        "Author",
        &dictionary(&[("1400000601", "Name One"), ("1400000602", "Name Two")]),
    )
    .unwrap();
    // The repeated Standard/GUID contributes one ID suffix and one text.
    assert_eq!(info.mod_id, "modtool_1400000601_1400000602");
    assert_eq!(
        info.description.english.as_deref(),
        Some("Name One,Name Two")
    );
    // Template duplicates are kept, matching the shipped zzzTrigger format.
    assert_eq!(info.category.english.as_deref(), Some("Product,Product"));
}

#[test]
fn render_export_outputs_reallocates_chain_guid_when_equal_to_object() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    let mut request = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Factory,
        "Test Factory",
        "1400001000",
    )
    .with_region("Moderate")
    .with_save_xml(factory_save())
    .with_names(NameTable::from_pairs([("1400001000", "Test Factory")]))
    .with_guid_registry(factory_registry());
    request.outputs.chain = Some(ChainOutputRequest {
        icon: "data/modgraphics/icons/icon_test_factory.png".to_owned(),
        // The original allocated a fresh GUID only after selecting the
        // template (defect fixed in buildmenu); the port pre-allocates first.
        chain_guid: "1400001000".to_owned(),
        tiers: FactoryTierData::default(),
    });
    let rendered = render_export_outputs(&request).unwrap();
    let chain = rendered.chain.as_ref().expect("chain outcome");
    assert_eq!(chain.chain_guid, "1400000000");
    assert_eq!(chain.template, "chain_add.xml");
    assert_eq!(
        rendered
            .allocated_guids
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
        vec!["1400000000"]
    );
    assert!(
        rendered
            .registry
            .contains(Guid::parse("1400000000").unwrap())
    );
    let document = parse_text(&rendered.assets_xml);
    let ops = modops_of(&document);
    assert_eq!(ops.len(), 2);
    assert_eq!(document.attr(ops[1], "GUID").as_deref(), Some("500029"));
    assert_eq!(
        path_text_of(&document, ops[1], &["Asset", "Values", "Standard", "GUID"]).as_deref(),
        Some("1400000000")
    );
    assert_eq!(
        chain.t_all_file.file_name().unwrap().to_string_lossy(),
        "1400000000 [ PC Test Factory_MOD].xml"
    );
    assert!(chain.t_all_file.is_file());
    assert!(
        !layout.new_mods_dir.exists(),
        "rendering must not create the mod folder"
    );
}

#[test]
fn build_mod_vehicle_skin_languages_follow_savelanguage() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    write_file(
        &app.join("EditorFiles/_tAll/5000 [Skin_MOD].xml"),
        r#"<ModOps><ModOp GUID='5000' Type="Replace" Path="/"><Asset><Template>Skin</Template><Values>
<Standard><GUID>5000</GUID><Name>Skin</Name></Standard>
<Skin><SkinName>5001</SkinName><SkinDescription>5002</SkinDescription></Skin>
</Values></Asset></ModOp></ModOps>"#,
    );
    let save = save_with_asset(
        "1400001200",
        &asset_body("1400001200", "Ship", "Test Ship", "0"),
    );
    let request = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Vehicle,
        "Test Ship",
        "1400001200",
    )
    .with_region("Moderate")
    .with_save_xml(save)
    .with_languages(LanguagesRequest {
        dictionary: dictionary(&[
            ("1400001200", "Test Ship"),
            ("5000", "Red Skin"),
            ("5002", "A red paint job"),
        ]),
        skin_guids: vec!["5000".to_owned()],
        ..LanguagesRequest::default()
    });
    // Vehicle: no region suffix in the folder name.
    let result = build_mod(&request).unwrap();
    assert_eq!(result.folder_name, "_test_ship");
    let english = parse_file(&result.mod_dir.join("data/config/gui/texts_english.xml"));
    assert_eq!(
        text_entries(&english),
        vec![
            ("1400001200".to_owned(), "Test Ship".to_owned()),
            ("5001".to_owned(), "Red Skin".to_owned()),
            ("5002".to_owned(), "A red paint job".to_owned()),
        ]
    );
    // All eleven languages carry the skin rows too (SAVELANGUAGE loops).
    for file in &result.languages.files {
        assert_eq!(
            fs::read(file).unwrap(),
            fs::read(result.mod_dir.join("data/config/gui/texts_english.xml")).unwrap()
        );
    }
}

#[test]
fn xml_merge_and_add_file_preserve_legacy_encodings() {
    let temp = tempfile::TempDir::new().unwrap();
    // ISO-8859-1 base with a Latin-1 umlaut (0xE4) and declaration.
    let mut base_bytes =
        b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?>\n<ModOps>\n<ModOp GUID='1' Type=\"Replace\" Path=\"/\"><Asset><Values><Standard><GUID>1</GUID><Name>B".to_vec();
    base_bytes.push(0xE4);
    base_bytes.extend_from_slice(b"ckerei</Name></Standard></Values></Asset></ModOp>\n</ModOps>\n");

    let patch = temp.path().join("patch.xml");
    write_file(
        &patch,
        format!("<ModOps>{}</ModOps>", modop_xml("2", "Patched")),
    );
    let base = temp.path().join("base.xml");
    fs::write(&base, &base_bytes).unwrap();
    let report = add_file(&base, &patch).unwrap();
    assert!(!report.created_base);
    let after = fs::read(&base).unwrap();
    // Defect fix: the file keeps its declaration, encoding and Latin-1 bytes.
    assert!(after.starts_with(b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?>"));
    assert!(
        after
            .windows(3)
            .any(|window| window == b"B\xe4c".as_slice()),
        "Latin-1 bytes must survive XMLADDFILE"
    );
    assert!(
        std::str::from_utf8(&after).is_err(),
        "ISO-8859-1 bytes are not UTF-8"
    );
    let document = Document::parse_bytes(&after).unwrap();
    let ops = modops_of(&document);
    assert_eq!(ops.len(), 2);
    assert_eq!(asset_guid_of(&document, ops[0]).as_deref(), Some("1"));
    assert_eq!(
        path_text_of(&document, ops[0], &["Asset", "Values", "Standard", "Name"]).as_deref(),
        Some("Bäckerei")
    );
    assert!(report.base_xml.contains("Bäckerei"));

    // MERGEXML keeps the target encoding too.
    let target = temp.path().join("target.xml");
    fs::write(&target, &base_bytes).unwrap();
    write_file(
        &patch,
        format!("<ModOps>{}</ModOps>", modop_xml("3", "Merged")),
    );
    let report = merge_xml(&patch, &target).unwrap();
    assert_eq!(report.appended_modops, 1);
    let after = fs::read(&target).unwrap();
    assert!(after.starts_with(b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?>"));
    assert!(
        after
            .windows(3)
            .any(|window| window == b"B\xe4c".as_slice())
    );
    let document = Document::parse_bytes(&after).unwrap();
    assert_eq!(modops_of(&document).len(), 2);
}

#[test]
fn build_mod_normalizes_legacy_encoding_to_utf8() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    // A legacy save declared as ISO-8859-1 with a Latin-1 umlaut.
    let mut save_bytes =
        b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?>\n<!-- Author: Test Author -->\n<ModOps>\n<ModOp GUID='114341' Type=\"addNextSibling\">\n<Asset>\n<Template>GuildhouseItem</Template>\n<Values>\n<Standard>\n<GUID>1400001600</GUID>\n<Name>B".to_vec();
    save_bytes.push(0xE4);
    save_bytes.extend_from_slice(
        b"ckerei</Name>\n</Standard>\n</Values>\n</Asset>\n</ModOp>\n</ModOps>\n",
    );
    let save = temp.path().join("save.xml");
    fs::write(&save, &save_bytes).unwrap();

    let request = ExportRequest::new(layout.clone(), LegacyEditor::Item, "Bäckerei", "1400001600")
        .with_save_file(&save);
    let result = build_mod(&request).unwrap();
    assert_eq!(result.folder_name, "_baeckerei");
    let output = fs::read(result.assets_xml_path()).unwrap();
    let text = String::from_utf8(output).expect("generated assets.xml must be UTF-8");
    // BEAUTIFYXML drops the declaration, so the file is read as UTF-8.
    assert!(
        text.starts_with("<ModOps>\r\n  <!-- Author: Test Author -->\r\n  <ModOp "),
        "{text}"
    );
    assert!(text.contains("<Name>B\u{e4}ckerei</Name>"), "{text}");
    let document = parse_file(&result.assets_xml_path());
    let ops = modops_of(&document);
    assert_eq!(
        path_text_of(&document, ops[0], &["Asset", "Values", "Standard", "Name"]).as_deref(),
        Some("Bäckerei")
    );
    let english = parse_file(&result.mod_dir.join("data/config/gui/texts_english.xml"));
    assert_eq!(
        text_entries(&english),
        vec![("1400001600".to_owned(), "Bäckerei".to_owned())]
    );
}

#[test]
fn make_json_file_operates_on_a_mod_folder() {
    let temp = tempfile::TempDir::new().unwrap();
    let assets = r#"<ModOps><ModOp GUID='114341' Type="addNextSibling"><Asset><Template>Product</Template><Values><Standard><GUID>1400000610</GUID></Standard></Values></Asset></ModOp></ModOps>"#;
    write_file(
        &temp.path().join("data/config/export/main/asset/assets.xml"),
        assets,
    );
    let report = make_json_file(
        temp.path(),
        "Mod Folder Mod",
        "Author",
        &dictionary(&[("1400000610", "Mod Folder Mod")]),
    )
    .unwrap();
    assert_eq!(report.path, temp.path().join("modinfo.Json"));
    assert_eq!(report.info.mod_id, "modtool_1400000610");
    assert_eq!(
        report.info.description.english.as_deref(),
        Some("Mod Folder Mod")
    );
    assert_eq!(report.info.mod_name.english, "Mod Folder Mod");
    assert_eq!(report.info.category.english.as_deref(), Some("Product"));
    // Missing assets.xml is a structured error instead of a silent 0.
    let missing = temp.path().join("missing");
    assert!(matches!(
        make_json_file(&missing, "X", "Y", &dictionary(&[])),
        Err(ExportError::MissingInput(_))
    ));
}

#[test]
fn build_mod_modinfo_overrides() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    let save = save_with_asset(
        "1400001700",
        &asset_body("1400001700", "PublicBuilding", "Object Name", "1400001701"),
    );
    let mut request = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Public,
        "Object Name",
        "1400001700",
    )
    .with_description("Description Text", "1400001701")
    .with_save_xml(save)
    .with_languages(LanguagesRequest::new(dictionary(&[
        ("1400001700", "Object Name"),
        ("1400001701", "Description Text"),
    ])))
    .with_modinfo(ModInfoRequest {
        mod_name: Some("Custom Name".to_owned()),
        author: Some("Custom Author".to_owned()),
        version: Some("2".to_owned()),
        file_name: Some("modinfo.json".to_owned()),
        dictionary: Some(dictionary(&[("1400001700", "Custom Object")])),
        extra_texts: vec![("1400001700".to_owned(), "Overridden Name".to_owned())],
    });
    request.mirror_icon_to_app = false;
    let result = build_mod(&request).unwrap();
    let report = result.modinfo.as_ref().expect("modinfo report");
    assert_eq!(report.path, result.mod_dir.join("modinfo.json"));
    assert!(report.path.is_file());
    // On Windows `modinfo.json` and `modinfo.Json` are the same file; the
    // report path and the file list keep the requested spelling.
    assert!(result.files.contains(&"modinfo.json".to_owned()));
    assert_eq!(report.info.version, "2");
    assert_eq!(report.info.mod_id, "modtool_1400001700");
    assert_eq!(report.info.mod_name.english, "Custom Name");
    assert_eq!(report.info.creator_name, "Custom Author");
    // extra_texts are applied after OBJTOLANGDICT and win over the language
    // dictionary (used e.g. for ADDGUITEXT texts added before MAKEJSON).
    assert_eq!(
        report.info.description.english.as_deref(),
        Some("Overridden Name")
    );
}

#[test]
fn build_mod_copies_extra_resources_and_validates_them() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    let extra_file = temp.path().join("extra/script.txt");
    write_file(&extra_file, "script body");
    let extra_dir = temp.path().join("extra/skin");
    write_file(&extra_dir.join("skin.dds"), b"skin texture");
    write_file(&extra_dir.join("nested/info.xml"), "<Skin/>");
    let save = save_with_asset(
        "1400001800",
        &asset_body("1400001800", "Ship", "Extra Ship", "0"),
    );
    let mut request = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Vehicle,
        "Extra Ship",
        "1400001800",
    )
    .with_save_xml(save)
    .with_extra_resources([
        ExtraResource::file(&extra_file, "data/scripts/extra.txt"),
        ExtraResource::directory(&extra_dir, "data/graphics/skins/extra"),
    ]);
    request.install.target = Some(temp.path().join("game/mods"));
    let result = build_mod(&request).unwrap();
    assert_eq!(
        read_text(&result.mod_dir.join("data/scripts/extra.txt")),
        "script body"
    );
    assert_eq!(
        fs::read(result.mod_dir.join("data/graphics/skins/extra/skin.dds")).unwrap(),
        b"skin texture"
    );
    assert!(
        result
            .mod_dir
            .join("data/graphics/skins/extra/nested/info.xml")
            .is_file()
    );
    assert_eq!(
        result.extra_resources,
        vec![
            "data/graphics/skins/extra/nested/info.xml".to_owned(),
            "data/graphics/skins/extra/skin.dds".to_owned(),
            "data/scripts/extra.txt".to_owned(),
        ]
    );
    for expected in [
        "data/scripts/extra.txt",
        "data/graphics/skins/extra/skin.dds",
        "data/graphics/skins/extra/nested/info.xml",
    ] {
        assert!(
            result.files.contains(&expected.to_owned()),
            "{:?}",
            result.files
        );
    }
    let install = result.install.as_ref().expect("install outcome");
    assert!(install.target.join("data/scripts/extra.txt").is_file());
    assert!(
        install
            .target
            .join("data/graphics/skins/extra/skin.dds")
            .is_file()
    );

    // Unsafe, missing and empty-root resources are rejected in the preflight.
    let bad_relative = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Vehicle,
        "Bad Extra",
        "1400001801",
    )
    .with_extra_resources([ExtraResource::file(&extra_file, "../escape.txt")]);
    assert!(matches!(
        plan_export(&bad_relative),
        Err(ExportError::UnsafePath { .. })
    ));
    let missing = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Vehicle,
        "Missing Extra",
        "1400001802",
    )
    .with_extra_resources([ExtraResource::file(
        temp.path().join("nope.txt"),
        "data/nope.txt",
    )]);
    assert!(matches!(
        plan_export(&missing),
        Err(ExportError::MissingInput(_))
    ));
    let empty_root = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Vehicle,
        "Empty Extra",
        "1400001803",
    )
    .with_extra_resources([ExtraResource::directory(&extra_dir, "")]);
    assert!(matches!(
        plan_export(&empty_root),
        Err(ExportError::InvalidInput(_))
    ));
}

// ---------------------------------------------------------------------------
// SAVEPRODUCT warehouse list ModOps + original export parity (56135–56175)
// ---------------------------------------------------------------------------

fn original_beweis_getreide_assets() -> Option<PathBuf> {
    let path = workspace_root()?
        .join("_research/original-run/restart/state/mod_beweis_getreide_aw")
        .join("_beweis_getreide_aw/data/config/export/main/asset/assets.xml");
    path.is_file().then_some(path)
}

fn product_list_op_tuples(xml: &str) -> Vec<(String, String, String, Option<String>)> {
    let wrapped = format!("<ModOps>{xml}</ModOps>");
    let document = parse_text(&wrapped);
    modops_of(&document)
        .into_iter()
        .map(|op| {
            (
                document.attr(op, "Type").unwrap_or_default().into_owned(),
                document.attr(op, "GUID").unwrap_or_default().into_owned(),
                document.attr(op, "Path").unwrap_or_default().into_owned(),
                path_text_of(&document, op, &["Item", "Product"]),
            )
        })
        .collect()
}

/// Every ModOp emitted by `product_list_modops` matches the original
/// `_beweis_getreide_aw` export (the warehouse `ProductList` triple per list row
/// + the fixed `120055` `ProductStorageList` triple).
#[test]
fn product_list_modops_matches_original_beweis_getreide_export() {
    let Some(sample_path) = original_beweis_getreide_assets() else {
        eprintln!("skipping: original _beweis_getreide_aw export sample not found");
        return;
    };
    let sample = parse_file(&sample_path);
    let ops = modops_of(&sample);
    let first = ops[0];
    let list_value = path_text_of(&sample, first, &["Asset", "ModTool", "ModToolProductList"])
        .expect("ModToolProductList in original export");
    let parts: Vec<&str> = list_value.split(';').collect();
    let mut rows: Vec<(String, String)> = Vec::new();
    for pair in parts.chunks(2) {
        let Some(list) = pair
            .first()
            .map(|value| value.trim())
            .filter(|v| !v.is_empty())
        else {
            continue;
        };
        let position = pair.get(1).map(|value| value.trim()).unwrap_or("");
        rows.push((list.to_owned(), position.to_owned()));
    }
    assert_eq!(
        rows.iter()
            .map(|(list, _)| list.as_str())
            .collect::<Vec<_>>(),
        vec!["502037", "501959", "502004", "502023", "502233", "502018"]
    );

    let guid = path_text_of(&sample, first, &["Asset", "Values", "Standard", "GUID"])
        .expect("GUID in original export");
    assert_eq!(guid, "1400000000");
    assert_eq!(PRODUCT_STORAGE_LIST_GUID, "120055");

    let original_ops: Vec<_> = ops
        .iter()
        .filter(|&&op| {
            let guid_attr = sample.attr(op, "GUID").unwrap_or_default();
            let path = sample.attr(op, "Path").unwrap_or_default();
            guid_attr == "120055" || path.starts_with("/Values/ProductList/List")
        })
        .map(|&op| {
            (
                sample.attr(op, "Type").unwrap_or_default().into_owned(),
                sample.attr(op, "GUID").unwrap_or_default().into_owned(),
                sample.attr(op, "Path").unwrap_or_default().into_owned(),
                path_text_of(&sample, op, &["Item", "Product"]),
            )
        })
        .collect();
    let generated = product_list_modops(&guid, &rows);
    let generated_tuples = product_list_op_tuples(&generated);
    assert_eq!(generated_tuples.len(), 21, "6 lists x 3 + 3 for 120055");
    assert_eq!(generated_tuples, original_ops);
    // Valid ModOps XML with the exact 2-space indentation of the source writer.
    assert!(generated.starts_with(
        "  <ModOp Type=\"add\" GUID=\"502037\" Path=\"/Values/ProductList/List\">\n    <Item>\n      <Product>1400000000</Product>\n    </Item>\n  </ModOp>\n"
    ));
    assert!(generated.contains(
        "  <ModOp Type=\"remove\" GUID=\"502037\" Path=\"/Values/ProductList/List/Item[Product=1400000000]\" />\n"
    ));
    assert!(generated.ends_with(
        "  <ModOp Type=\"add\" GUID=\"120055\" Path=\"/Values/ProductStorageList/ProductList\">\n    <Item>\n      <Product>1400000000</Product>\n    </Item>\n  </ModOp>\n"
    ));
}

#[test]
fn product_list_modops_position_uses_addprevsibling_and_empty_guid_is_empty() {
    assert_eq!(
        product_list_modops("", &[("501959".to_owned(), String::new())]),
        ""
    );
    let generated =
        product_list_modops("1400000000", &[("501959".to_owned(), "502037".to_owned())]);
    let tuples = product_list_op_tuples(&generated);
    assert_eq!(
        tuples,
        vec![
            (
                "add".to_owned(),
                "501959".to_owned(),
                "/Values/ProductList/List".to_owned(),
                Some("1400000000".to_owned()),
            ),
            (
                "remove".to_owned(),
                "501959".to_owned(),
                "/Values/ProductList/List/Item[Product=1400000000]".to_owned(),
                None,
            ),
            (
                "addprevsibling".to_owned(),
                "501959".to_owned(),
                "/Values/ProductList/List/Item[Product='502037']".to_owned(),
                Some("1400000000".to_owned()),
            ),
            (
                "add".to_owned(),
                "120055".to_owned(),
                "/Values/ProductStorageList/ProductList".to_owned(),
                Some("1400000000".to_owned()),
            ),
            (
                "remove".to_owned(),
                "120055".to_owned(),
                "/Values/ProductStorageList/ProductList/Item[Product=1400000000]".to_owned(),
                None,
            ),
            (
                "add".to_owned(),
                "120055".to_owned(),
                "/Values/ProductStorageList/ProductList".to_owned(),
                Some("1400000000".to_owned()),
            ),
        ]
    );
}

#[test]
fn product_icon_filename_matches_saveproduct_clean_name() {
    assert_eq!(
        product_icon_filename("Beweis Getreide"),
        "data/modgraphics/icons/icon_beweis_getreide.png"
    );
    // CLEANSTRING: umlauts transliterated, spaces -> `_`, lower-case (56050–56056).
    assert_eq!(
        product_icon_filename("Äpfel & Öl"),
        "data/modgraphics/icons/icon_aepfel___oel.png"
    );
}
