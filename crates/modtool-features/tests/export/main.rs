//! Saving mods: `export::build_mod` and what it is made of, and the backend of
//! the asset splitter window. Writes only into temporary folders.

mod build_mod;
mod build_mod_checks;
mod build_mod_dependencies;
mod build_mod_options;
mod joined_real_data;
mod make_json;
mod model;
mod names;
mod plan;
mod real_retail;
mod reexports;
mod render;
mod save_product;
mod split_assets;
mod templates;
mod type_spelling;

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
    PRODUCT_STORAGE_LIST_GUID, SPLIT_MARK_FILE, SaveXml, SplitAssetsOptions, SplitTemplateList,
    TriggerExportRequest, add_file_documents, asset_type, build_mod, build_modinfo,
    derive_export_names, export_templates, find_t_all_wrapper, fix_model, foreign_output,
    modtool_xml, plan_export, product_icon_filename, product_list_modops, region_string,
    region_suffix, render_export_outputs, restore_standard_template_filter, scan_duplicate_guids,
    sorter_prefix, split_assets, split_template_filter_path, vehicle_skin_language_entries,
    write_modinfo_file, write_modtool_data,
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
        format!("GUID='{guid}' Type=\"replace\" Path=\"/\"")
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
        b"<Model>\n  <ADJUST_TO_TERRAIN_HEIGHT>1</ADJUST_TO_TERRAIN_HEIGHT>\n</Model>\n",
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

fn make_json(
    assets: &str,
    name: &str,
    author: &str,
    dictionary: &GameTextDictionary,
) -> Result<ModInfo, ExportError> {
    build_modinfo(assets, name, author, dictionary, "1")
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
