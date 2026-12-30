//! Temp-dir tests for the quick-save / ModTool persistence helpers (Wave 5D):
//! `<ModTool>` write/parse round-trips (`SAVEMODTOOLDATA`/`LOADMODTOOLDATA`),
//! `.quick` save/load/consume (`DEFSAVE`/`DEFLOAD`), language text files
//! (`SAVELANGUAGES`/`ADDTHISTEXT`) and error paths. No test writes into the
//! shipped `ModTool_5.5` tree.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use modtool_features::translation::{GameTextDictionary, Language};
use modtool_gui::packaging::{
    LANGUAGE_TEXT_FILES, MOD_GUID_BASE, TextEntry, texts_modops_xml, validate_export_modops,
};
use modtool_gui::quicksave::{
    CleanupReport, DEFAULT_LOADED_VERSION, GUI_CHECKED, GUI_UNCHECKED, MOD_WRAPPER_PATTERN,
    ModToolData, ModToolVersionDate, QuickControl, QuickListView, QuickSave, QuickSaveKind,
    QuickSaveRequest, QuickSaveWorkspace, TriggerMode, TriggerState, TriggerTarget,
    apply_add_this_text, apply_modtool_data_to_xml, cleanup_editor_files, clear_quick_files,
    consume_quick, load_language_file, load_languages, load_modtool_data, load_quick,
    mod_texts_dir, modtool_block_xml, parse_menu_string, parse_modtool_data, pending_text_entries,
    quick_check_state, quick_listview_path, quick_save_path, render_language_modops,
    restore_editor_state, save_languages, save_quick, sorted_mod_folder_name,
    write_modtool_data_file,
};
use modtool_gui::resources::Resources;
use modtool_mods::compiler::LegacyEditor;
use modtool_mods::guid::Guid;
use modtool_mods::{IssueCode, ModOpsDocument};

const ASSET_GUID: &str = "1400001000";

fn product_assets() -> String {
    format!(
        r#"<?xml version="1.0"?>
<ModOps>
  <ModOp GUID="114341" Type="addNextSibling">
    <Asset>
      <Template>Product</Template>
      <Values>
        <Standard><GUID>{ASSET_GUID}</GUID><Name>Test Product</Name></Standard>
      </Values>
    </Asset>
  </ModOp>
</ModOps>
"#
    )
}

fn factory_assets() -> String {
    format!(
        r#"<?xml version="1.0"?>
<ModOps>
  <ModOp GUID="114341" Type="addNextSibling">
    <Asset>
      <Template>FactoryBuilding7</Template>
      <Values>
        <Standard><GUID>{ASSET_GUID}</GUID><Name>Test Factory</Name></Standard>
      </Values>
    </Asset>
  </ModOp>
</ModOps>
"#
    )
}

fn assets_with_modtool(guid: &str, inner: &str) -> String {
    format!(
        r#"<ModOps>
  <ModOp GUID="114341" Type="addNextSibling">
    <Asset>
      <Template>Product</Template>
      <Values><Standard><GUID>{guid}</GUID></Standard></Values>
      <ModTool>
{inner}
      </ModTool>
    </Asset>
  </ModOp>
</ModOps>"#
    )
}

fn sample_trigger() -> TriggerState {
    let object = Guid::parse("1010266").unwrap();
    TriggerState {
        mode: TriggerMode::Objects,
        unhide_object: TriggerTarget::with_amount(object, 1),
        unlock_object: TriggerTarget::with_amount(object, 1),
        unhide_population: TriggerTarget::EMPTY,
        unlock_population: TriggerTarget::EMPTY,
    }
}

fn sample_tiers() -> Vec<String> {
    let mut tiers: Vec<String> = (0..14).map(|_| "0".to_owned()).collect();
    tiers[0] = "1010207".to_owned();
    tiers[13] = "1010208".to_owned();
    tiers
}

fn full_data() -> ModToolData {
    ModToolData {
        version: Some("24.10.2022".to_owned()),
        menu_string: Some("prev;112790;1010207;2;next;112791;1010208;1".to_owned()),
        trigger_state: Some(sample_trigger()),
        regions: Some("Moderate;Colony01".to_owned()),
        author: Some("Test Author & Co".to_owned()),
        product_lists: vec![
            ("112790".to_owned(), "1".to_owned()),
            ("112791".to_owned(), "2".to_owned()),
        ],
        effect_lists: vec!["112790".to_owned(), "112791".to_owned()],
        tiers: Some(sample_tiers()),
        production_chain: Some("1400001001".to_owned()),
        item_harbour_activity: vec!["500001".to_owned(), "500002".to_owned()],
        item_origins: vec![
            ("123536".to_owned(), "50".to_owned()),
            ("123537".to_owned(), "25".to_owned()),
        ],
        item_craftable: Some((true, false)),
    }
}

fn header_only_data(extra: impl FnOnce(&mut ModToolData)) -> ModToolData {
    let mut data = ModToolData {
        version: Some("24.10.2022".to_owned()),
        menu_string: Some("prev;112790;1010207;2;next;112791;1010208;1".to_owned()),
        trigger_state: Some(sample_trigger()),
        regions: Some("Moderate;Colony01".to_owned()),
        author: Some("Test Author & Co".to_owned()),
        ..ModToolData::default()
    };
    extra(&mut data);
    data
}

fn temp_file(dir: &Path, name: &str, content: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, content).unwrap();
    path
}

fn file_name(path: &Path) -> String {
    path.file_name().unwrap().to_string_lossy().into_owned()
}

fn make_junction(link: &Path, target: &Path) -> bool {
    Command::new("cmd")
        .arg("/C")
        .arg(format!(
            "mklink /J \"{}\" \"{}\"",
            link.display(),
            target.display()
        ))
        .output()
        .map(|output| output.status.success())
        .unwrap_or(false)
}

// ===========================================================================
// <ModTool> write / parse round-trips
// ===========================================================================

#[test]
fn product_modtool_block_round_trips_and_validates() {
    let data = full_data();
    let (updated, notes) = apply_modtool_data_to_xml(
        &product_assets(),
        LegacyEditor::Product,
        &data,
        "Fallback Author",
    )
    .expect("SAVEMODTOOLDATA succeeds");

    // Validated output.
    let document = ModOpsDocument::parse(&updated).expect("valid ModOps");
    assert!(
        document.errors().next().is_none(),
        "{:?}",
        document.issues()
    );
    assert_eq!(validate_export_modops(&updated).unwrap(), notes);

    // All header tags + Product-specific tag, escaped XML.
    assert!(updated.contains("<ModToolVersion>24.10.2022</ModToolVersion>"));
    assert!(
        updated.contains("<ModToolMenu>prev;112790;1010207;2;next;112791;1010208;1</ModToolMenu>")
    );
    assert!(updated.contains("<ModToolTrigger>1;1010266;1;1010266;1;;;;</ModToolTrigger>"));
    assert!(updated.contains("<ModToolRegions>Moderate;Colony01</ModToolRegions>"));
    assert!(updated.contains("<ModToolAuthor>Test Author &amp; Co</ModToolAuthor>"));
    assert!(updated.contains("<ModToolProductList>112790;1;112791;2</ModToolProductList>"));
    assert!(!updated.contains("ModToolEffectList"));
    assert!(!updated.contains("ModToolTiers"));
    assert!(!updated.contains("ModToolProductionChain"));
    assert!(!updated.contains("ModToolItemHarbourActivity"));
    assert!(!updated.contains("ModToolItemOrigin"));
    assert!(!updated.contains("ModToolItemCraftable"));

    // Rest of the asset is preserved.
    let ops = document.ops();
    assert_eq!(ops.len(), 1);
    let dom = document.document();
    let root = dom.root_element().unwrap();
    let modop = dom
        .child_elements(root)
        .find(|&child| dom.name(child) == Some("ModOp"))
        .unwrap();
    assert_eq!(
        dom.path_text(modop, &["Asset", "Values", "Standard", "Name"])
            .as_deref(),
        Some("Test Product")
    );
    assert_eq!(
        dom.path_text(modop, &["Asset", "Values", "Standard", "GUID"])
            .as_deref(),
        Some(ASSET_GUID)
    );

    // Parse back (LOADMODTOOLDATA).
    let block = parse_modtool_data(&updated)
        .expect("parse succeeds")
        .expect("ModTool block present");
    assert_eq!(block.asset_guid, ASSET_GUID);
    assert_eq!(block.loaded_version, "24.10.2022");
    assert_eq!(
        block.version_date,
        Some(ModToolVersionDate::new(2022, 10, 24))
    );
    assert!(!block.old_version_warning);
    assert_eq!(block.menu_fields, 4);
    assert!(!block.origins_legacy_format);
    assert_eq!(block.menu.len(), 2);
    assert_eq!(block.menu[0].action.token(), "prev");
    assert_eq!(block.menu[0].menu_guid, "112790");
    assert_eq!(block.menu[0].entry_guid, "1010207");
    assert_eq!(block.menu[0].default_position, "2");
    assert_eq!(block.menu[1].action.token(), "next");
    assert_eq!(block.menu[1].menu_guid, "112791");
    assert_eq!(block.menu[1].entry_guid, "1010208");
    assert_eq!(block.menu[1].default_position, "1");

    assert_eq!(block.data.version.as_deref(), Some("24.10.2022"));
    assert_eq!(block.data.menu_string, data.menu_string);
    assert_eq!(block.data.trigger_state, Some(sample_trigger()));
    assert_eq!(block.data.regions.as_deref(), Some("Moderate;Colony01"));
    assert_eq!(block.data.author.as_deref(), Some("Test Author & Co"));
    assert_eq!(block.data.product_lists, data.product_lists);
    assert!(block.data.effect_lists.is_empty());
    assert!(block.data.tiers.is_none());
    assert!(block.data.production_chain.is_none());
    assert!(block.data.item_harbour_activity.is_empty());
    assert!(block.data.item_origins.is_empty());
    assert!(block.data.item_craftable.is_none());

    // Running SAVEMODTOOLDATA again replaces instead of duplicating.
    let again =
        apply_modtool_data_to_xml(&updated, LegacyEditor::Product, &data, "Fallback Author")
            .unwrap()
            .0;
    let document = ModOpsDocument::parse(&again).unwrap();
    let dom = document.document();
    let root = dom.root_element().unwrap();
    let modop = dom
        .child_elements(root)
        .find(|&child| dom.name(child) == Some("ModOp"))
        .unwrap();
    let asset = dom.child(modop, "Asset").unwrap();
    assert_eq!(dom.children_named(asset, "ModTool").count(), 1);
    assert_eq!(again.matches("<ModTool>").count(), 1);

    // Missing ModOp/Asset is a structured error.
    assert!(apply_modtool_data_to_xml("<ModOps/>", LegacyEditor::Product, &data, "A").is_err());
    assert!(apply_modtool_data_to_xml("not xml", LegacyEditor::Product, &data, "A").is_err());
}

#[test]
fn factory_farm_public_item_vehicle_modtool_modes_round_trip() {
    let data = full_data();
    let temp = tempfile::tempdir().unwrap();

    // Factory: tiers, production chain, effect list.
    let factory_path = temp_file(temp.path(), "factory.xml", &factory_assets());
    let report = write_modtool_data_file(
        &factory_path,
        LegacyEditor::Factory,
        &data,
        "Fallback Author",
    )
    .unwrap();
    assert_eq!(report.path, factory_path);
    assert_eq!(report.bytes, fs::metadata(&factory_path).unwrap().len());
    assert_eq!(
        report.block_xml,
        modtool_block_xml(LegacyEditor::Factory, &data, "Fallback Author")
    );
    assert!(report.block_xml.starts_with("<ModTool>\n"));
    assert!(report.block_xml.ends_with("</ModTool>"));
    let text = fs::read_to_string(&factory_path).unwrap();
    assert!(text.contains("<ModToolVersion>24.10.2022</ModToolVersion>"));
    assert!(text.contains("<ModToolAuthor>Test Author &amp; Co</ModToolAuthor>"));
    assert!(text.contains(&format!(
        "<ModToolTiers>{}</ModToolTiers>",
        sample_tiers().join(";")
    )));
    assert!(text.contains("<ModToolProductionChain>1400001001</ModToolProductionChain>"));
    assert!(text.contains("<ModToolEffectList>112790;112791</ModToolEffectList>"));
    assert!(!text.contains("ModToolProductList"));
    let document = ModOpsDocument::parse(&text).unwrap();
    assert!(
        document.errors().next().is_none(),
        "{:?}",
        document.issues()
    );
    let block = load_modtool_data(&factory_path).unwrap().unwrap();
    let expected = header_only_data(|d| {
        d.tiers = data.tiers.clone();
        d.production_chain = data.production_chain.clone();
        d.effect_lists = data.effect_lists.clone();
    });
    assert!(block.data.product_lists.is_empty());
    assert_eq!(block.data.tiers, expected.tiers);
    assert_eq!(block.data.production_chain, expected.production_chain);
    assert_eq!(block.data.effect_lists, expected.effect_lists);
    assert_eq!(block.data.author, expected.author);
    assert_eq!(block.data.trigger_state, expected.trigger_state);
    assert_eq!(block.menu.len(), 2);

    // Farm: effect list only.
    let farm_path = temp_file(temp.path(), "farm.xml", &product_assets());
    write_modtool_data_file(&farm_path, LegacyEditor::Farm, &data, "Fallback Author").unwrap();
    let farm = load_modtool_data(&farm_path).unwrap().unwrap();
    assert_eq!(farm.data.effect_lists, data.effect_lists);
    assert!(farm.data.tiers.is_none());
    assert!(farm.data.production_chain.is_none());
    assert!(farm.data.product_lists.is_empty());

    // Public: same effect list branch as Farm (48818).
    let public_path = temp_file(temp.path(), "public.xml", &product_assets());
    write_modtool_data_file(&public_path, LegacyEditor::Public, &data, "Fallback Author").unwrap();
    let public = load_modtool_data(&public_path).unwrap().unwrap();
    assert_eq!(public.data.effect_lists, data.effect_lists);
    assert!(public.data.tiers.is_none());

    // Item: harbour activity, origins, craftable flags.
    let item_path = temp_file(temp.path(), "item.xml", &product_assets());
    write_modtool_data_file(&item_path, LegacyEditor::Item, &data, "Fallback Author").unwrap();
    let item_text = fs::read_to_string(&item_path).unwrap();
    assert!(
        item_text
            .contains("<ModToolItemHarbourActivity>500001;500002</ModToolItemHarbourActivity>")
    );
    assert!(item_text.contains("<ModToolItemOrigin>123536;50;123537;25</ModToolItemOrigin>"));
    assert!(item_text.contains("<ModToolItemCraftable>1;0</ModToolItemCraftable>"));
    let item = load_modtool_data(&item_path).unwrap().unwrap();
    assert_eq!(item.data.item_harbour_activity, data.item_harbour_activity);
    assert_eq!(item.data.item_origins, data.item_origins);
    assert_eq!(item.data.item_craftable, Some((true, false)));
    assert!(item.data.effect_lists.is_empty());

    // Vehicle: header tags only (plus author), no mode-specific fields.
    let vehicle_path = temp_file(temp.path(), "vehicle.xml", &product_assets());
    write_modtool_data_file(
        &vehicle_path,
        LegacyEditor::Vehicle,
        &data,
        "Fallback Author",
    )
    .unwrap();
    let vehicle = load_modtool_data(&vehicle_path).unwrap().unwrap();
    assert_eq!(vehicle.data.menu_string, data.menu_string);
    assert!(vehicle.data.product_lists.is_empty());
    assert!(vehicle.data.effect_lists.is_empty());
    assert!(vehicle.data.tiers.is_none());
    assert!(vehicle.data.production_chain.is_none());
    assert!(vehicle.data.item_harbour_activity.is_empty());
    assert!(vehicle.data.item_origins.is_empty());
    assert!(vehicle.data.item_craftable.is_none());

    // Defaults: 14 zero tiers, 0;0 craftable, fallback author, default trigger.
    let empty_path = temp_file(temp.path(), "defaults.xml", &factory_assets());
    let defaults = ModToolData::default();
    write_modtool_data_file(
        &empty_path,
        LegacyEditor::Factory,
        &defaults,
        "Fallback Author",
    )
    .unwrap();
    let parsed = load_modtool_data(&empty_path).unwrap().unwrap();
    assert_eq!(parsed.data.version, None);
    assert_eq!(parsed.data.menu_string, None);
    assert!(parsed.menu.is_empty());
    assert_eq!(parsed.data.regions, None);
    assert_eq!(parsed.data.author.as_deref(), Some("Fallback Author"));
    assert_eq!(parsed.data.tiers, Some(vec!["0".to_owned(); 14]));
    assert_eq!(parsed.data.production_chain, None);
    assert_eq!(parsed.data.trigger_state, Some(TriggerState::default()));
    assert_eq!(parsed.loaded_version, DEFAULT_LOADED_VERSION);
    assert_eq!(
        parsed.version_date,
        Some(ModToolVersionDate::new(2020, 1, 1))
    );
    assert!(parsed.old_version_warning, "2020 version + mod GUID");
    assert_eq!(parsed.menu_fields, 3);
    assert!(parsed.origins_legacy_format);

    let item_defaults_path = temp_file(temp.path(), "item_defaults.xml", &product_assets());
    write_modtool_data_file(
        &item_defaults_path,
        LegacyEditor::Item,
        &defaults,
        "Fallback Author",
    )
    .unwrap();
    let item_defaults = load_modtool_data(&item_defaults_path).unwrap().unwrap();
    assert_eq!(item_defaults.data.item_craftable, Some((false, false)));
    assert_eq!(
        item_defaults.data.author.as_deref(),
        Some("Fallback Author")
    );
    assert_eq!(item_defaults.data.tiers, None);

    // Factory save without tiers: writer emits the 14-zero default.
    let no_tiers_path = temp_file(temp.path(), "no_tiers.xml", &factory_assets());
    let header = header_only_data(|_| {});
    write_modtool_data_file(
        &no_tiers_path,
        LegacyEditor::Factory,
        &header,
        "Fallback Author",
    )
    .unwrap();
    let parsed = load_modtool_data(&no_tiers_path).unwrap().unwrap();
    assert_eq!(parsed.data.tiers, Some(vec!["0".to_owned(); 14]));
    // Factory default production chain falls back to the caller's data only;
    // write_modtool_data itself never invents one.
    assert_eq!(parsed.data.production_chain, None);
}

#[test]
fn modtool_write_error_paths() {
    let temp = tempfile::tempdir().unwrap();
    let missing = temp.path().join("missing.xml");
    let err =
        write_modtool_data_file(&missing, LegacyEditor::Product, &full_data(), "A").unwrap_err();
    assert!(err.contains("cannot read"), "{err}");
    assert!(!missing.exists());

    let dir = temp.path().join("dir");
    fs::create_dir(&dir).unwrap();
    assert!(write_modtool_data_file(&dir, LegacyEditor::Product, &full_data(), "A").is_err());

    let bad = temp_file(temp.path(), "bad.xml", "this is not xml");
    let err = write_modtool_data_file(&bad, LegacyEditor::Product, &full_data(), "A").unwrap_err();
    assert!(err.contains("SAVEMODTOOLDATA failed"), "{err}");
    assert_eq!(fs::read_to_string(&bad).unwrap(), "this is not xml");

    let no_asset = temp_file(temp.path(), "empty.xml", "<ModOps/>");
    let err =
        write_modtool_data_file(&no_asset, LegacyEditor::Product, &full_data(), "A").unwrap_err();
    assert!(err.contains("SAVEMODTOOLDATA failed"), "{err}");
    assert_eq!(fs::read_to_string(&no_asset).unwrap(), "<ModOps/>");

    // Loader: missing file / invalid XML / no Standard GUID.
    assert!(load_modtool_data(&missing).is_err());
    let not_xml = temp_file(temp.path(), "not.xml", "<ModOps><ModOp>");
    assert!(load_modtool_data(&not_xml).is_err() || load_modtool_data(&not_xml).unwrap().is_none());
    let no_guid = temp_file(
        temp.path(),
        "no_guid.xml",
        "<ModOps><ModOp GUID=\"1\" Type=\"replace\" Path=\"/\"><Asset><Template>Product</Template></Asset></ModOp></ModOps>",
    );
    let err = load_modtool_data(&no_guid).unwrap_err();
    assert!(err.contains("Standard/GUID"), "{err}");

    // Valid values but no <ModTool> child: Ok(None).
    let no_block = temp_file(
        temp.path(),
        "no_block.xml",
        "<ModOps><ModOp GUID=\"1\" Type=\"replace\" Path=\"/\"><Asset><Values><Standard><GUID>100451</GUID></Standard></Values></Asset></ModOp></ModOps>",
    );
    assert_eq!(load_modtool_data(&no_block).unwrap(), None);
    assert!(
        parse_modtool_data("<ModOps/>")
            .unwrap_err()
            .contains("Standard/GUID")
    );
}

#[test]
fn modtool_write_decodes_declared_legacy_encoding_to_utf8() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("latin1.xml");
    let mut bytes: Vec<u8> = Vec::new();
    bytes.extend_from_slice(
        b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?>\n<ModOps>\n  <ModOp GUID=\"114341\" Type=\"addNextSibling\">\n    <Asset>\n      <Template>Product</Template>\n      <Values>\n        <Standard><GUID>1400001000</GUID><Name>Caf\xE9</Name></Standard>\n      </Values>\n    </Asset>\n  </ModOp>\n</ModOps>\n",
    );
    fs::write(&path, &bytes).unwrap();
    let report =
        write_modtool_data_file(&path, LegacyEditor::Product, &full_data(), "Author").unwrap();
    assert!(report.bytes > 0);
    let updated = fs::read_to_string(&path).unwrap();
    assert!(updated.contains("Café"), "{updated}");
    assert!(updated.contains("encoding=\"utf-8\""), "{updated}");
    let block = load_modtool_data(&path).unwrap().unwrap();
    assert_eq!(block.asset_guid, ASSET_GUID);
    assert_eq!(block.data.product_lists, full_data().product_lists);

    // Undecodable bytes (no declared encoding) are an honest error and the
    // file is left untouched.
    let broken = temp.path().join("broken_encoding.xml");
    let raw = [0x3C, 0x4D, 0xFF, 0xFE, 0x00, 0x01];
    fs::write(&broken, raw).unwrap();
    let err = write_modtool_data_file(&broken, LegacyEditor::Product, &full_data(), "Author")
        .unwrap_err();
    assert!(
        err.contains("cannot decode") || err.contains("SAVEMODTOOLDATA failed"),
        "{err}"
    );
    assert_eq!(fs::read(&broken).unwrap(), raw);
}

#[test]
fn modtool_parser_error_and_legacy_format_rules() {
    // Unknown trigger mode.
    let bad_trigger = assets_with_modtool(ASSET_GUID, "<ModToolTrigger>9;;;;;;;;</ModToolTrigger>");
    let err = parse_modtool_data(&bad_trigger).unwrap_err();
    assert!(err.contains("ModToolTrigger"), "{err}");

    // Empty trigger tag is malformed.
    let empty_trigger = assets_with_modtool(ASSET_GUID, "<ModToolTrigger/>");
    assert!(parse_modtool_data(&empty_trigger).is_err());

    // Wrong menu width for the version (new version needs 4 fields).
    let bad_menu = assets_with_modtool(
        ASSET_GUID,
        "<ModToolVersion>24.10.2022</ModToolVersion><ModToolMenu>prev;112790;1010207</ModToolMenu>",
    );
    let err = parse_modtool_data(&bad_menu).unwrap_err();
    assert!(err.contains("not a multiple of 4"), "{err}");

    // Unknown menu action.
    let bad_action = assets_with_modtool(
        ASSET_GUID,
        "<ModToolVersion>24.10.2022</ModToolVersion><ModToolMenu>sideways;112790;1010207;2</ModToolMenu>",
    );
    let err = parse_modtool_data(&bad_action).unwrap_err();
    assert!(err.contains("unknown action"), "{err}");
    assert!(parse_menu_string("prev;112790;1010207;2", 3).is_err());
    assert_eq!(parse_menu_string("", 4).unwrap(), Vec::new());

    // Odd product list / origin pairs.
    let odd_products = assets_with_modtool(
        ASSET_GUID,
        "<ModToolProductList>112790;1;112791</ModToolProductList>",
    );
    assert!(
        parse_modtool_data(&odd_products)
            .unwrap_err()
            .contains("odd number")
    );
    let odd_origins = assets_with_modtool(
        ASSET_GUID,
        "<ModToolVersion>24.10.2022</ModToolVersion><ModToolItemOrigin>123536</ModToolItemOrigin>",
    );
    assert!(
        parse_modtool_data(&odd_origins)
            .unwrap_err()
            .contains("odd number")
    );

    // Legacy version (< 2022/06/12) + mod-range GUID: 3-field menu, 3 is
    // reported, legacy origins list (no weights).
    let legacy = assets_with_modtool(
        ASSET_GUID,
        "<ModToolVersion>01.01.2020</ModToolVersion>\
         <ModToolMenu>prev;112790;1010207;replace;112791;1010208</ModToolMenu>\
         <ModToolItemOrigin>123536;123537</ModToolItemOrigin>\
         <ModToolAuthor>Old Author</ModToolAuthor>",
    );
    let block = parse_modtool_data(&legacy).unwrap().unwrap();
    assert!(block.old_version_warning);
    assert_eq!(block.menu_fields, 3);
    assert_eq!(block.menu.len(), 2);
    assert_eq!(block.menu[0].action.token(), "prev");
    assert_eq!(block.menu[0].default_position, "1");
    assert_eq!(block.menu[1].action.token(), "replace");
    assert_eq!(block.menu[1].default_position, "1");
    assert!(block.origins_legacy_format);
    assert_eq!(
        block.data.item_origins,
        vec![
            ("123536".to_owned(), String::new()),
            ("123537".to_owned(), String::new())
        ]
    );
    assert_eq!(block.data.author.as_deref(), Some("Old Author"));

    // Same old version on a vanilla GUID: no old-version warning, so the menu
    // is read with 4 fields; origins are still legacy (cutoff has no GUID
    // condition, 48980).
    let legacy_vanilla = assets_with_modtool(
        "100451",
        "<ModToolVersion>01.01.2020</ModToolVersion>\
         <ModToolMenu>prev;112790;1010207;2</ModToolMenu>\
         <ModToolItemOrigin>123536</ModToolItemOrigin>",
    );
    let block = parse_modtool_data(&legacy_vanilla).unwrap().unwrap();
    assert!(!block.old_version_warning);
    assert_eq!(block.menu_fields, 4);
    assert_eq!(block.menu.len(), 1);
    assert_eq!(block.menu[0].default_position, "2");
    assert!(block.origins_legacy_format);
    assert_eq!(
        block.data.item_origins,
        vec![("123536".to_owned(), String::new())]
    );

    // Version between the two cutoffs: newest menu (4 fields), legacy origins.
    let middle = assets_with_modtool(
        ASSET_GUID,
        "<ModToolVersion>01.07.2022</ModToolVersion>\
         <ModToolMenu>prev;112790;1010207;2</ModToolMenu>\
         <ModToolItemOrigin>123536</ModToolItemOrigin>",
    );
    let block = parse_modtool_data(&middle).unwrap().unwrap();
    assert!(!block.old_version_warning);
    assert_eq!(block.menu_fields, 4);
    assert!(block.origins_legacy_format);

    // New version: weighted origins, no legacy flag.
    let modern = assets_with_modtool(
        ASSET_GUID,
        "<ModToolVersion>24.10.2022</ModToolVersion>\
         <ModToolItemOrigin>123536;50;123537;25</ModToolItemOrigin>\
         <ModToolItemCraftable>0;1</ModToolItemCraftable>\
         <ModToolTiers>1010207;0</ModToolTiers>",
    );
    let block = parse_modtool_data(&modern).unwrap().unwrap();
    assert!(!block.old_version_warning);
    assert!(!block.origins_legacy_format);
    assert_eq!(
        block.data.item_origins,
        vec![
            ("123536".to_owned(), "50".to_owned()),
            ("123537".to_owned(), "25".to_owned())
        ]
    );
    assert_eq!(block.data.item_craftable, Some((false, true)));
    assert_eq!(
        block.data.tiers,
        Some(vec!["1010207".to_owned(), "0".to_owned()])
    );

    // Item craftable with the wrong field count is ignored (source only acts
    // when StringSplit returns exactly 2 entries), not an error.
    let odd_craftable = assets_with_modtool(
        ASSET_GUID,
        "<ModToolVersion>24.10.2022</ModToolVersion><ModToolItemCraftable>1</ModToolItemCraftable>",
    );
    let block = parse_modtool_data(&odd_craftable).unwrap().unwrap();
    assert_eq!(block.data.item_craftable, None);

    // Case-insensitive actions and whitespace-trimmed values.
    let trimmed = assets_with_modtool(
        ASSET_GUID,
        "<ModToolVersion>24.10.2022</ModToolVersion>\n  <ModToolMenu>\n    NEXT;112791;1010208;3\n  </ModToolMenu>\n  <ModToolAuthor>  Trimmed Author  </ModToolAuthor>",
    );
    let block = parse_modtool_data(&trimmed).unwrap().unwrap();
    assert_eq!(
        block.menu[0].action,
        modtool_gui::quicksave::MenuAction::Next
    );
    assert_eq!(block.menu[0].default_position, "3");
    assert_eq!(block.data.author.as_deref(), Some("Trimmed Author"));
    assert_eq!(
        block.data.menu_string.as_deref(),
        Some("NEXT;112791;1010208;3")
    );
}

#[test]
fn modtool_block_round_trips_through_rewrite() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp_file(temp.path(), "assets.xml", &factory_assets());
    let data = header_only_data(|d| {
        d.tiers = full_data().tiers.clone();
        d.production_chain = full_data().production_chain.clone();
        d.effect_lists = full_data().effect_lists.clone();
    });
    write_modtool_data_file(&path, LegacyEditor::Factory, &data, "Fallback").unwrap();
    let block = load_modtool_data(&path).unwrap().unwrap();
    // Write the parsed block back unchanged: parse again equals the first
    // block (data + menu + derived fields).
    let (rewritten, _) = apply_modtool_data_to_xml(
        &fs::read_to_string(&path).unwrap(),
        LegacyEditor::Factory,
        &block.data,
        "Fallback",
    )
    .unwrap();
    let second = parse_modtool_data(&rewritten).unwrap().unwrap();
    assert_eq!(block, second);
}

// ===========================================================================
// Language texts (SAVELANGUAGES / ADDTHISTEXT)
// ===========================================================================

#[test]
fn add_this_text_dictionary_update_and_pending_entries() {
    let entries = pending_text_entries("1400000001", "New Name", "1400000002", "New Desc");
    assert_eq!(
        entries,
        vec![
            TextEntry::new("1400000001", "New Name"),
            TextEntry::new("1400000002", "New Desc")
        ]
    );
    let mut dictionary = GameTextDictionary::new();
    apply_add_this_text(
        &mut dictionary,
        "1400000001",
        "New Name",
        "1400000002",
        "New Desc",
    );
    assert_eq!(dictionary.text_for_id("1400000001"), "New Name");
    assert_eq!(dictionary.text_for_id("1400000002"), "New Desc");
    assert_eq!(dictionary.text_for_id("999"), "999");
    // ADDTHISTEXT overwrites existing entries (DICTREPLACE).
    apply_add_this_text(&mut dictionary, "1400000001", "Renamed", "1400000002", "");
    assert_eq!(dictionary.text_for_id("1400000001"), "Renamed");
    assert_eq!(dictionary.text_for_id("1400000002"), "");
}

#[test]
fn save_languages_writes_all_eleven_and_load_round_trips() {
    let temp = tempfile::tempdir().unwrap();
    let gui_dir = temp.path().join("mod/data/config/gui");
    let name = "New <Name> & \"Quoted\"";
    let desc = "A description & more";
    let mut entries = pending_text_entries("1400000001", name, "1400000002", desc);
    entries.push(TextEntry::new("1010253", "vanilla asset id is skipped"));
    entries.push(TextEntry::new("1400000003", ""));
    entries.push(TextEntry::new("", "empty guid is skipped"));

    let report = save_languages(&gui_dir, &entries, None).unwrap();
    assert_eq!(report.gui_dir, gui_dir);
    assert_eq!(report.files.len(), 11);
    assert_eq!(report.entries_written, 2);
    assert_eq!(report.skipped_entries, 3);
    assert_eq!(report.notes.len(), 1);
    assert!(
        report.notes[0].contains("MissingGuid"),
        "{}",
        report.notes[0]
    );
    assert!(report.notes[0].contains("legacy"), "{}", report.notes[0]);
    let names: Vec<String> = report.files.iter().map(|path| file_name(path)).collect();
    assert_eq!(
        names,
        LANGUAGE_TEXT_FILES
            .iter()
            .map(|name| (*name).to_owned())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        Language::ALL
            .iter()
            .map(|language| language.text_file_name())
            .collect::<Vec<_>>(),
        names
    );

    let expected = render_language_modops(&entries);
    assert_eq!(
        expected,
        texts_modops_xml(&entries).unwrap(),
        "mod-range entries exist, so the packaging renderer is used"
    );
    // The legacy validator error is exactly the accepted MissingGuid finding.
    assert!(validate_export_modops(&expected).is_err());
    let modops = ModOpsDocument::parse(&expected).unwrap();
    let errors: Vec<_> = modops.errors().collect();
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].code, IssueCode::MissingGuid);
    assert!(expected.contains("<ModOp Type=\"add\" Path=\"/TextExport/Texts\">"));
    assert!(expected.contains("<GUID>1400000001</GUID>"));
    assert!(expected.contains("<Text>New &lt;Name&gt; &amp; &quot;Quoted&quot;</Text>"));
    assert!(expected.contains("<Text>A description &amp; more</Text>"));
    assert!(!expected.contains("1010253"));
    assert!(!expected.contains("1400000003"));
    assert!(!expected.contains("empty guid"));

    for file in &report.files {
        assert!(file.is_file(), "{}", file.display());
        assert_eq!(fs::read_to_string(file).unwrap(), expected);
    }

    // Load all eleven back: XML-unescaped text round-trips verbatim.
    let loaded = load_languages(&gui_dir, None).unwrap();
    assert_eq!(loaded.files.len(), 11);
    let expected_entries = vec![
        TextEntry::new("1400000001", name),
        TextEntry::new("1400000002", desc),
    ];
    for (file, expected_name) in loaded.files.iter().zip(LANGUAGE_TEXT_FILES) {
        assert_eq!(file.file_name, expected_name);
        assert_eq!(file.entries, expected_entries, "{}", file.file_name);
    }
    assert_eq!(loaded.first().unwrap().file_name, "texts_english.xml");
    assert_eq!(
        loaded.file("texts_german.xml").unwrap().entries,
        expected_entries
    );
    assert_eq!(
        load_language_file(&gui_dir.join("texts_taiwanese.xml")).unwrap(),
        expected_entries
    );
}

#[test]
fn save_languages_subset_empty_and_validation_rules() {
    let temp = tempfile::tempdir().unwrap();
    let entries = pending_text_entries("1400000001", "Name", "1400000002", "Desc");

    // Specified subset writes only those files.
    let subset_dir = temp.path().join("subset");
    let report = save_languages(
        &subset_dir,
        &entries,
        Some(&[Language::English, Language::German]),
    )
    .unwrap();
    assert_eq!(report.files.len(), 2);
    assert!(subset_dir.join("texts_english.xml").is_file());
    assert!(subset_dir.join("texts_german.xml").is_file());
    assert!(!subset_dir.join("texts_french.xml").exists());
    let loaded = load_languages(&subset_dir, Some(&[Language::German])).unwrap();
    assert_eq!(loaded.files.len(), 1);
    assert_eq!(loaded.files[0].file_name, "texts_german.xml");
    assert_eq!(loaded.files[0].entries.len(), 2);
    // Loading all eleven from a subset folder reports the missing file.
    let err = load_languages(&subset_dir, None).unwrap_err();
    assert!(err.contains("texts_french.xml"), "{err}");
    let err = load_languages(&subset_dir, Some(&[Language::French])).unwrap_err();
    assert!(err.contains("texts_french.xml"), "{err}");

    // Duplicate languages are rejected.
    let err = save_languages(
        &subset_dir,
        &entries,
        Some(&[Language::English, Language::English]),
    )
    .unwrap_err();
    assert!(err.contains("duplicate language"), "{err}");
    // Duplicates on load are rejected too (before reading files).
    assert!(load_languages(&subset_dir, Some(&[Language::English, Language::English])).is_err());

    // Empty subset: nothing written, directory not even created.
    let empty_subset_dir = temp.path().join("empty_subset");
    let report = save_languages(&empty_subset_dir, &entries, Some(&[])).unwrap();
    assert!(report.files.is_empty());
    assert_eq!(report.entries_written, 2);
    assert!(!empty_subset_dir.exists());
    let loaded = load_languages(&empty_subset_dir, Some(&[])).unwrap();
    assert!(loaded.files.is_empty());
    assert!(loaded.file("texts_english.xml").is_none());
    assert!(loaded.first().is_none());

    // No mod-range entries: all 11 files still written with the legacy empty
    // TextExport/Texts ModOp (SAVELANGUAGE always wrote them).
    let empty_dir = temp.path().join("empty_texts");
    let vanilla = vec![
        TextEntry::new("1010253", "vanilla"),
        TextEntry::new("1400000004", ""),
    ];
    let report = save_languages(&empty_dir, &vanilla, None).unwrap();
    assert_eq!(report.files.len(), 11);
    assert_eq!(report.entries_written, 0);
    assert_eq!(report.skipped_entries, 2);
    assert_eq!(report.notes.len(), 1);
    assert!(report.notes[0].contains("MissingGuid"));
    let content = fs::read_to_string(empty_dir.join("texts_english.xml")).unwrap();
    assert_eq!(content, render_language_modops(&vanilla));
    assert_eq!(
        content,
        "<ModOps>\n  <ModOp Type=\"add\" Path=\"/TextExport/Texts\">\n\t</ModOp>\n</ModOps>\n"
    );
    assert!(!content.contains("<Text>"));
    assert!(validate_export_modops(&content).is_err());
    let loaded = load_languages(&empty_dir, None).unwrap();
    assert_eq!(loaded.files.len(), 11);
    assert!(loaded.files.iter().all(|file| file.entries.is_empty()));
}

#[test]
fn language_error_paths_and_link_refusal() {
    let temp = tempfile::tempdir().unwrap();
    let entries = pending_text_entries("1400000001", "Name", "1400000002", "Desc");

    // Missing file on load.
    let missing = temp.path().join("nope/texts_english.xml");
    let err = load_language_file(&missing).unwrap_err();
    assert!(err.contains("cannot read"), "{err}");

    // Wrong root element (retail TextExport/Texts instead of ModOps patch).
    let wrong_root = temp_file(
        temp.path(),
        "retail.xml",
        "<TextExport><Texts><Text><GUID>1400000001</GUID><Text>X</Text></Text></Texts></TextExport>",
    );
    let err = load_language_file(&wrong_root).unwrap_err();
    assert!(err.contains("expected <ModOps>"), "{err}");

    // Missing <GUID> / inner <Text> / empty GUID.
    let no_guid = temp_file(
        temp.path(),
        "no_guid.xml",
        "<ModOps><ModOp Type=\"add\" Path=\"/TextExport/Texts\"><Text><Text>x</Text></Text></ModOp></ModOps>",
    );
    assert!(load_language_file(&no_guid).unwrap_err().contains("<GUID>"));
    let no_text = temp_file(
        temp.path(),
        "no_text.xml",
        "<ModOps><ModOp Type=\"add\" Path=\"/TextExport/Texts\"><Text><GUID>1400000001</GUID></Text></ModOp></ModOps>",
    );
    assert!(load_language_file(&no_text).unwrap_err().contains("<Text>"));
    let empty_guid = temp_file(
        temp.path(),
        "empty_guid.xml",
        "<ModOps><ModOp Type=\"add\" Path=\"/TextExport/Texts\"><Text><GUID> </GUID><Text>x</Text></Text></ModOp></ModOps>",
    );
    assert!(
        load_language_file(&empty_guid)
            .unwrap_err()
            .contains("empty <GUID>")
    );

    // Undecodable / rootless garbage is an honest error.
    let garbage = temp.path().join("garbage.xml");
    fs::write(&garbage, [0u8, 1, 2, 3, 255]).unwrap();
    assert!(load_language_file(&garbage).is_err());

    // A folder with only some of the eleven files fails load_languages(None)
    // naming the first missing file.
    let partial_dir = temp.path().join("partial");
    fs::create_dir_all(&partial_dir).unwrap();
    fs::write(
        partial_dir.join("texts_english.xml"),
        render_language_modops(&entries),
    )
    .unwrap();
    let loaded = load_languages(&partial_dir, Some(&[Language::English])).unwrap();
    assert_eq!(loaded.files.len(), 1);
    let err = load_languages(&partial_dir, None).unwrap_err();
    assert!(err.contains("texts_german.xml"), "{err}");

    // Target gui_dir is an existing file -> error.
    let file_target = temp_file(temp.path(), "not_a_dir", "x");
    let err = save_languages(&file_target, &entries, None).unwrap_err();
    assert!(err.contains("not a directory"), "{err}");

    // Invalid Windows folder name -> filesystem error naming the path.
    let invalid = temp.path().join("bad|name");
    let err = save_languages(&invalid, &entries, Some(&[Language::English])).unwrap_err();
    assert!(err.contains("bad|name"), "{err}");

    // Existing text file replaced by a directory -> atomic write error.
    let dir_collision = temp.path().join("collision");
    fs::create_dir_all(dir_collision.join("texts_english.xml")).unwrap();
    let err = save_languages(&dir_collision, &entries, Some(&[Language::English])).unwrap_err();
    assert!(err.contains("not a regular file"), "{err}");

    // Reparse/symlink gui_dir is refused and its target stays untouched.
    let outside = temp.path().join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("keep.txt"), "keep").unwrap();
    let link_dir = temp.path().join("linked_gui");
    if make_junction(&link_dir, &outside) {
        let err = save_languages(&link_dir, &entries, Some(&[Language::English])).unwrap_err();
        assert!(err.contains("link/reparse"), "{err}");
        assert!(!outside.join("texts_english.xml").exists());
        assert_eq!(
            fs::read_to_string(outside.join("keep.txt")).unwrap(),
            "keep"
        );
        let _ = fs::remove_dir(&link_dir);
    }

    // MOD_GUID_BASE mirrors $G_BASEGUIDLOWEST.
    assert_eq!(MOD_GUID_BASE, 1_400_000_000);
}

// ===========================================================================
// Quick save / quick load (.quick files)
// ===========================================================================

fn sample_request(kind: QuickSaveKind) -> QuickSaveRequest {
    QuickSaveRequest {
        kind,
        current_icon: "C:/ModTool/res/icon_product.png".to_owned(),
        controls: vec![
            QuickControl::new("Edit", 1, "My Product", GUI_UNCHECKED, ""),
            QuickControl::new("Button", 1, "Save", GUI_CHECKED, "Save tip"),
            QuickControl::new("Button", 2, "Cancel", quick_check_state(false), ""),
            QuickControl::new("ComboBox", 1, "Selected", "2", ""),
            QuickControl::new("SysListView32", 1, "", GUI_UNCHECKED, ""),
        ],
        list_views: vec![QuickListView {
            instance: 1,
            rows: vec![
                vec!["Name".to_owned(), "GUID".to_owned()],
                vec!["Other".to_owned(), "2".to_owned()],
            ],
        }],
    }
}

#[test]
fn quick_save_and_load_round_trip_with_listview_sidecar() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = QuickSaveWorkspace::new(temp.path().join("ModTool"));
    assert_eq!(workspace.temp_dir(), workspace.app_dir().join("Temp"));

    // DEFSAVE paths for all six editors.
    let expected_names = [
        "products.quick",
        "farms.quick",
        "factories.quick",
        "items.quick",
        "vehicles.quick",
        "public.quick",
    ];
    for (kind, expected) in QuickSaveKind::ALL.into_iter().zip(expected_names) {
        assert_eq!(kind.file_name(), expected);
        assert_eq!(kind.file_stem(), expected.trim_end_matches(".quick"));
        let path = quick_save_path(workspace.app_dir(), kind);
        assert_eq!(path, workspace.temp_dir().join(expected));
        assert_eq!(workspace.quick_path(kind), path);
        assert_eq!(kind.editor(), kind.editor());
        assert_eq!(QuickSaveKind::from_editor(kind.editor()), kind);
        assert_eq!(
            QuickSaveKind::parse_file_name(&expected.to_ascii_uppercase()),
            Some(kind)
        );
        let sidecar = workspace.list_view_path(kind, 2);
        assert_eq!(sidecar, quick_listview_path(&path, 2));
        assert_eq!(
            file_name(&sidecar),
            format!("{}_SysListView32_2.quick", kind.file_stem())
        );
    }
    assert_eq!(QuickSaveKind::parse_file_name("other.quick"), None);
    assert_eq!(
        mod_texts_dir(Path::new("C:/new_mods/_MyMod")),
        Path::new("C:/new_mods/_MyMod/data/config/gui")
    );
    assert_eq!(sorted_mod_folder_name(true, "Pack"), "_Pack");
    assert_eq!(sorted_mod_folder_name(false, "Pack"), "Pack");

    // DEFSAVE.
    let request = sample_request(QuickSaveKind::Product);
    let report = save_quick(&workspace, &request).unwrap();
    assert_eq!(report.kind, QuickSaveKind::Product);
    assert_eq!(report.path, workspace.quick_path(QuickSaveKind::Product));
    assert_eq!(report.controls, 5);
    assert_eq!(report.list_view_files.len(), 1);
    let sidecar_path = workspace.list_view_path(QuickSaveKind::Product, 1);
    assert_eq!(report.list_view_files[0], sidecar_path);
    assert_eq!(report.removed_files, 0);
    let main_text = fs::read_to_string(&report.path).unwrap();
    let sidecar_text = fs::read_to_string(&sidecar_path).unwrap();
    assert_eq!(sidecar_text, "2\r\nName|GUID\r\nOther|2\r\n");
    assert_eq!(
        main_text,
        "C:\\ModTool\\res\\icon_product.png\r\n\
         Edit_1|My Product|4|\r\n\
         Button_1|Save|1|Save tip\r\n\
         Button_2|Cancel|4|\r\n\
         ComboBox_1|Selected|2|\r\n\
         SysListView32_1||4|\r\n"
    );
    assert_eq!(report.bytes, (main_text.len() + sidecar_text.len()) as u64);

    // DEFLOAD (read-only) returns the exact state.
    let loaded = load_quick(&workspace, QuickSaveKind::Product)
        .unwrap()
        .expect("quick file exists");
    let expected_save = QuickSave {
        kind: QuickSaveKind::Product,
        path: report.path.clone(),
        current_icon: "C:\\ModTool\\res\\icon_product.png".to_owned(),
        controls: {
            let mut controls = request.controls.clone();
            controls[0].state = GUI_UNCHECKED.to_owned();
            controls[1].state = GUI_CHECKED.to_owned();
            controls[2].state = GUI_UNCHECKED.to_owned();
            controls[4].state = GUI_UNCHECKED.to_owned();
            controls
        },
        list_views: request.list_views.clone(),
    };
    assert_eq!(loaded, expected_save);
    assert_eq!(loaded.control("Edit", 1).unwrap().text, "My Product");
    assert_eq!(loaded.control("Button", 1).unwrap().tip, "Save tip");
    assert!(loaded.control("Button", 3).is_none());
    assert_eq!(loaded.list_view(1).unwrap().rows.len(), 2);
    assert_eq!(loaded.list_view(1).unwrap().rows[1], vec!["Other", "2"]);
    assert_eq!(loaded.sidecar_paths(), vec![sidecar_path.clone()]);
    // load_quick leaves the file in place.
    assert!(report.path.is_file());

    // consume_quick (DEFLOAD) returns the state and deletes main + sidecar.
    let consumed = consume_quick(&workspace, QuickSaveKind::Product)
        .unwrap()
        .expect("quick file exists");
    assert_eq!(consumed, expected_save);
    assert!(!report.path.exists());
    assert!(!sidecar_path.exists());
    assert_eq!(
        load_quick(&workspace, QuickSaveKind::Product).unwrap(),
        None
    );
    assert_eq!(
        consume_quick(&workspace, QuickSaveKind::Product).unwrap(),
        None
    );
    // Other editors' quick files were untouched.
    assert_eq!(load_quick(&workspace, QuickSaveKind::Farm).unwrap(), None);
}

#[test]
fn quick_save_edge_cases_replace_stale_sidecars_and_empty_lists() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = QuickSaveWorkspace::new(temp.path().join("ModTool"));

    // SysListView32 control without list-view rows gets an empty sidecar.
    let mut request = QuickSaveRequest::new(QuickSaveKind::Farm, "farm_icon.png");
    request
        .controls
        .push(QuickControl::new("SysListView32", 1, "", GUI_UNCHECKED, ""));
    let report = save_quick(&workspace, &request).unwrap();
    assert_eq!(report.list_view_files.len(), 1);
    assert_eq!(
        fs::read_to_string(&report.list_view_files[0]).unwrap(),
        "0\r\n"
    );
    let loaded = load_quick(&workspace, QuickSaveKind::Farm)
        .unwrap()
        .unwrap();
    assert_eq!(loaded.current_icon, "farm_icon.png");
    assert_eq!(loaded.list_views, vec![QuickListView::empty(1)]);
    assert_eq!(loaded.list_views[0].rows.len(), 0);

    // Re-saving without the SysListView32 control removes the stale sidecar.
    let replacement = QuickSaveRequest::new(QuickSaveKind::Farm, "farm_icon2.png")
        .with_control(QuickControl::new("Edit", 1, "Only", GUI_UNCHECKED, ""));
    let report = save_quick(&workspace, &replacement).unwrap();
    assert_eq!(report.removed_files, 1);
    assert!(!workspace.list_view_path(QuickSaveKind::Farm, 1).exists());
    assert_eq!(report.list_view_files.len(), 0);
    let loaded = load_quick(&workspace, QuickSaveKind::Farm)
        .unwrap()
        .unwrap();
    assert!(loaded.list_views.is_empty());
    assert_eq!(loaded.controls.len(), 1);

    // Saving another editor's quick file leaves the farm file alone.
    let product = QuickSaveRequest::new(QuickSaveKind::Product, "p.png")
        .with_control(QuickControl::new("Edit", 1, "P", GUI_UNCHECKED, ""));
    save_quick(&workspace, &product).unwrap();
    assert!(workspace.quick_path(QuickSaveKind::Product).is_file());
    assert!(workspace.quick_path(QuickSaveKind::Farm).is_file());
    assert_eq!(
        load_quick(&workspace, QuickSaveKind::Farm)
            .unwrap()
            .unwrap()
            .controls[0]
            .text,
        "Only"
    );

    // Multiple ListView instances keep numeric-order sidecars and rows.
    let mut multi = QuickSaveRequest::new(QuickSaveKind::Item, "item.png");
    multi
        .controls
        .push(QuickControl::new("SysListView32", 2, "", GUI_UNCHECKED, ""));
    multi
        .controls
        .push(QuickControl::new("SysListView32", 1, "", GUI_UNCHECKED, ""));
    multi.list_views.push(QuickListView {
        instance: 1,
        rows: vec![vec!["one".to_owned()]],
    });
    multi.list_views.push(QuickListView {
        instance: 2,
        rows: vec![vec!["two".to_owned(), "2b".to_owned()]],
    });
    let report = save_quick(&workspace, &multi).unwrap();
    assert_eq!(report.list_view_files.len(), 2);
    assert_eq!(
        file_name(&report.list_view_files[0]),
        "items_SysListView32_2.quick"
    );
    assert_eq!(
        file_name(&report.list_view_files[1]),
        "items_SysListView32_1.quick"
    );
    let loaded = load_quick(&workspace, QuickSaveKind::Item)
        .unwrap()
        .unwrap();
    assert_eq!(loaded.list_views.len(), 2);
    assert_eq!(loaded.list_view(2).unwrap().rows, vec![vec!["two", "2b"]]);
    assert_eq!(loaded.list_view(1).unwrap().rows, vec![vec!["one"]]);
}

#[test]
fn quick_save_validation_and_load_error_paths() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = QuickSaveWorkspace::new(temp.path().join("ModTool"));

    let expect_save_err =
        |workspace: &QuickSaveWorkspace, request: QuickSaveRequest, needle: &str| {
            let err = save_quick(workspace, &request).unwrap_err();
            assert!(
                err.to_ascii_lowercase()
                    .contains(&needle.to_ascii_lowercase()),
                "expected {needle:?} in {err:?}"
            );
        };

    // Field separators / newlines / class name / instance validation.
    expect_save_err(
        &workspace,
        QuickSaveRequest::new(QuickSaveKind::Product, "i.png").with_control(QuickControl::new(
            "Edit",
            1,
            "A|B",
            GUI_UNCHECKED,
            "",
        )),
        "'|'",
    );
    expect_save_err(
        &workspace,
        QuickSaveRequest::new(QuickSaveKind::Product, "i.png")
            .with_control(QuickControl::new("Edit", 1, "A", "4|5", "")),
        "'|'",
    );
    expect_save_err(
        &workspace,
        QuickSaveRequest::new(QuickSaveKind::Product, "i.png").with_control(QuickControl::new(
            "Edit",
            1,
            "A",
            GUI_UNCHECKED,
            "tip\nline",
        )),
        "line breaks",
    );
    expect_save_err(
        &workspace,
        QuickSaveRequest::new(QuickSaveKind::Product, "i.png").with_control(QuickControl::new(
            "",
            1,
            "A",
            GUI_UNCHECKED,
            "",
        )),
        "must not be empty",
    );
    expect_save_err(
        &workspace,
        QuickSaveRequest::new(QuickSaveKind::Product, "i.png").with_control(QuickControl::new(
            " Edit",
            1,
            "A",
            GUI_UNCHECKED,
            "",
        )),
        "whitespace",
    );
    expect_save_err(
        &workspace,
        QuickSaveRequest::new(QuickSaveKind::Product, "i.png").with_control(QuickControl::new(
            "Edit",
            0,
            "A",
            GUI_UNCHECKED,
            "",
        )),
        "instance 0",
    );
    expect_save_err(
        &workspace,
        QuickSaveRequest::new(QuickSaveKind::Product, "i.png")
            .with_control(QuickControl::new("Edit", 1, "A", GUI_UNCHECKED, ""))
            .with_control(QuickControl::new("Edit", 1, "B", GUI_UNCHECKED, "")),
        "duplicate quick-save control",
    );
    expect_save_err(
        &workspace,
        QuickSaveRequest::new(QuickSaveKind::Product, "i.png")
            .with_list_view(QuickListView::empty(1)),
        "no SysListView32",
    );
    expect_save_err(
        &workspace,
        QuickSaveRequest::new(QuickSaveKind::Product, "i.png")
            .with_control(QuickControl::new("SysListView32", 1, "", GUI_UNCHECKED, ""))
            .with_list_view(QuickListView::empty(1))
            .with_list_view(QuickListView::empty(1)),
        "duplicate quick-save list view",
    );
    expect_save_err(
        &workspace,
        QuickSaveRequest::new(QuickSaveKind::Product, "i.png")
            .with_control(QuickControl::new("SysListView32", 1, "", GUI_UNCHECKED, ""))
            .with_list_view(QuickListView {
                instance: 1,
                rows: vec![vec!["A|B".to_owned()]],
            }),
        "'|'",
    );
    expect_save_err(
        &workspace,
        QuickSaveRequest::new(QuickSaveKind::Product, "i.png")
            .with_control(QuickControl::new("Edit", 1, "A", GUI_UNCHECKED, ""))
            .with_list_view(QuickListView::empty(0)),
        ">= 1",
    );
    expect_save_err(
        &workspace,
        QuickSaveRequest::new(QuickSaveKind::Product, "icon\nline"),
        "line breaks",
    );
    // Nothing was written by the failed validations.
    assert!(!workspace.temp_dir().exists());

    // Missing quick file -> Ok(None).
    assert_eq!(
        load_quick(&workspace, QuickSaveKind::Product).unwrap(),
        None
    );
    assert_eq!(
        consume_quick(&workspace, QuickSaveKind::Product).unwrap(),
        None
    );

    // Hand-written malformed files.
    let temp_dir = workspace.temp_dir();
    fs::create_dir_all(&temp_dir).unwrap();
    let path = workspace.quick_path(QuickSaveKind::Product);

    fs::write(&path, "").unwrap();
    let err = load_quick(&workspace, QuickSaveKind::Product).unwrap_err();
    assert!(err.contains("empty"), "{err}");
    // consume keeps the malformed file untouched.
    assert!(consume_quick(&workspace, QuickSaveKind::Product).is_err());
    assert!(path.is_file());

    fs::write(&path, "icon.png\r\nEdit_1|text|4\r\n").unwrap();
    let err = load_quick(&workspace, QuickSaveKind::Product).unwrap_err();
    assert!(err.contains("line 2"), "{err}");
    assert!(err.contains("found 3"), "{err}");
    assert!(consume_quick(&workspace, QuickSaveKind::Product).is_err());
    assert!(path.is_file());

    fs::write(&path, "icon.png\r\nEdit_1|a|b|4|extra\r\n").unwrap();
    let err = load_quick(&workspace, QuickSaveKind::Product).unwrap_err();
    assert!(err.contains("found 5"), "{err}");

    fs::write(&path, "icon.png\r\nEdit|a|4|tip\r\n").unwrap();
    assert!(
        load_quick(&workspace, QuickSaveKind::Product)
            .unwrap_err()
            .contains("CLASS_INSTANCE")
    );

    fs::write(&path, "icon.png\r\nEdit_x|a|4|tip\r\n").unwrap();
    assert!(
        load_quick(&workspace, QuickSaveKind::Product)
            .unwrap_err()
            .contains("non-numeric")
    );

    fs::write(&path, "icon.png\r\nEdit_0|a|4|tip\r\n").unwrap();
    assert!(
        load_quick(&workspace, QuickSaveKind::Product)
            .unwrap_err()
            .contains("instance 0")
    );

    fs::write(&path, "icon.png\r\nEdit_1|a|4|tip\r\nEdit_1|b|4|tip2\r\n").unwrap();
    assert!(
        load_quick(&workspace, QuickSaveKind::Product)
            .unwrap_err()
            .contains("duplicate control")
    );

    // SysListView32 without its sidecar.
    fs::write(&path, "icon.png\r\nSysListView32_1||4|\r\n").unwrap();
    let err = load_quick(&workspace, QuickSaveKind::Product).unwrap_err();
    assert!(err.contains("sidecar"), "{err}");

    // Malformed sidecars.
    let sidecar = quick_listview_path(&path, 1);
    fs::write(&sidecar, "not-a-number\r\n").unwrap();
    let err = load_quick(&workspace, QuickSaveKind::Product).unwrap_err();
    assert!(err.contains("invalid list-view row count"), "{err}");
    fs::write(&sidecar, "2\r\nOnly one row\r\n").unwrap();
    let err = load_quick(&workspace, QuickSaveKind::Product).unwrap_err();
    assert!(err.contains("declares 2 rows"), "{err}");
    fs::write(&sidecar, "1\r\nrow\r\nextra\r\n").unwrap();
    let err = load_quick(&workspace, QuickSaveKind::Product).unwrap_err();
    assert!(err.contains("extra lines"), "{err}");
    fs::write(&sidecar, "1\r\nName|GUID\r\n").unwrap();
    let loaded = load_quick(&workspace, QuickSaveKind::Product)
        .unwrap()
        .unwrap();
    assert_eq!(loaded.list_views[0].rows, vec![vec!["Name", "GUID"]]);
    // "].xml" is preserved verbatim (LISTVIEWFROMFILE used to strip it).
    fs::write(&sidecar, "1\r\n15000000 [Bauern].xml|15000000\r\n").unwrap();
    let loaded = load_quick(&workspace, QuickSaveKind::Product)
        .unwrap()
        .unwrap();
    assert_eq!(loaded.list_views[0].rows[0][0], "15000000 [Bauern].xml");
}

#[test]
fn clear_quick_files_removes_only_direct_quick_files() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = QuickSaveWorkspace::new(temp.path().join("ModTool"));
    // Missing Temp -> 0.
    assert_eq!(clear_quick_files(&workspace).unwrap(), 0);

    let temp_dir = workspace.temp_dir();
    fs::create_dir_all(temp_dir.join("sub.quick")).unwrap();
    fs::write(temp_dir.join("notes.txt"), "keep").unwrap();
    fs::write(temp_dir.join("sub.quick/keep.txt"), "keep").unwrap();
    fs::write(temp_dir.join("products.quick"), "x").unwrap();
    fs::write(temp_dir.join("products_SysListView32_1.quick"), "x").unwrap();
    fs::write(temp_dir.join("farms.QUICK"), "x").unwrap();
    fs::write(temp_dir.join("notquick.quick.bak"), "x").unwrap();

    let removed = clear_quick_files(&workspace).unwrap();
    assert_eq!(removed, 3);
    assert!(!temp_dir.join("products.quick").exists());
    assert!(!temp_dir.join("products_SysListView32_1.quick").exists());
    assert!(!temp_dir.join("farms.QUICK").exists());
    assert!(temp_dir.join("notes.txt").is_file());
    assert!(temp_dir.join("sub.quick/keep.txt").is_file());
    assert!(temp_dir.join("notquick.quick.bak").is_file());
    assert_eq!(clear_quick_files(&workspace).unwrap(), 0);

    // Temp path that is a file is an error.
    let other = QuickSaveWorkspace::new(temp.path().join("OtherApp"));
    fs::create_dir_all(other.app_dir()).unwrap();
    fs::write(other.temp_dir(), "not a dir").unwrap();
    assert!(clear_quick_files(&other).is_err());

    // Temp path that is a reparse point is refused.
    let victim = temp.path().join("victim");
    fs::create_dir_all(&victim).unwrap();
    fs::write(victim.join("keep.quick"), "keep").unwrap();
    let linked_app = temp.path().join("LinkedApp");
    fs::create_dir_all(&linked_app).unwrap();
    let linked_temp = linked_app.join("Temp");
    if make_junction(&linked_temp, &victim) {
        let linked_workspace = QuickSaveWorkspace::new(&linked_app);
        let err = clear_quick_files(&linked_workspace).unwrap_err();
        assert!(err.contains("link/reparse"), "{err}");
        assert!(victim.join("keep.quick").is_file());
        let _ = fs::remove_dir(&linked_temp);
    }
}

// ===========================================================================
// CLEANUP / _FILEDELETE (43318–43322, 65750–65811)
// ===========================================================================

fn write_test_file(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, contents).unwrap();
}

#[test]
fn cleanup_editor_files_empty_filter_removes_wrappers_quick_and_cache() {
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path().join("ModTool");
    let editor = app.join("EditorFiles");
    let temp_dir = app.join("Temp");
    assert_eq!(MOD_WRAPPER_PATTERN, "*_MOD].xml");

    // Wrappers at the root, one level down and two levels down, with mixed
    // case in the suffix (Windows wildcard matching is case-insensitive).
    for rel in [
        "1400000001 [Alpha_MOD].xml",
        "_lProdChainMODs/1400000002 [Chain_MOD].xml",
        "_lProdChainMODs/nested/1400000003 [Deep_MOD].xml",
        "_lMODs/1400000004 [Upper_MOD].XML",
    ] {
        write_test_file(&editor.join(rel), "wrapper");
    }
    // Non-wrappers and a directory named like a wrapper stay untouched.
    write_test_file(&editor.join("1400000005 [Plain].xml"), "keep");
    write_test_file(
        &editor.join("_lMODs/1400000006 [Dir_MOD].xml/keep.txt"),
        "keep",
    );

    write_test_file(&temp_dir.join("products.quick"), "q");
    write_test_file(&temp_dir.join("products_SysListView32_1.quick"), "q");
    write_test_file(&temp_dir.join("farms.QUICK"), "q");
    write_test_file(&temp_dir.join("guids.cache"), "c");
    write_test_file(&temp_dir.join("icons.CACHE"), "c");
    write_test_file(&temp_dir.join("notes.txt"), "keep");
    // Nested quick/cache files are not direct children of Temp and stay.
    write_test_file(&temp_dir.join("Research/nested.quick"), "keep");
    write_test_file(&temp_dir.join("Research/nested.cache"), "keep");
    // Directories named *.quick / *.cache are skipped.
    fs::create_dir_all(temp_dir.join("dir.quick")).unwrap();
    fs::create_dir_all(temp_dir.join("dir.cache")).unwrap();

    let report = cleanup_editor_files(&app, "");
    assert_eq!(
        report,
        CleanupReport {
            mod_wrappers_deleted: 4,
            quick_files_deleted: 3,
            cache_files_deleted: 2,
            warnings: Vec::new(),
        }
    );
    assert_eq!(report.total_deleted(), 9);
    assert!(!editor.join("1400000001 [Alpha_MOD].xml").exists());
    assert!(
        !editor
            .join("_lProdChainMODs/1400000002 [Chain_MOD].xml")
            .exists()
    );
    assert!(
        !editor
            .join("_lProdChainMODs/nested/1400000003 [Deep_MOD].xml")
            .exists()
    );
    assert!(!editor.join("_lMODs/1400000004 [Upper_MOD].XML").exists());
    assert!(editor.join("1400000005 [Plain].xml").is_file());
    assert!(
        editor
            .join("_lMODs/1400000006 [Dir_MOD].xml/keep.txt")
            .is_file()
    );
    assert!(!temp_dir.join("products.quick").exists());
    assert!(!temp_dir.join("products_SysListView32_1.quick").exists());
    assert!(!temp_dir.join("farms.QUICK").exists());
    assert!(!temp_dir.join("guids.cache").exists());
    assert!(!temp_dir.join("icons.CACHE").exists());
    assert!(temp_dir.join("notes.txt").is_file());
    assert!(temp_dir.join("Research/nested.quick").is_file());
    assert!(temp_dir.join("Research/nested.cache").is_file());
    assert!(temp_dir.join("dir.quick").is_dir());
    assert!(temp_dir.join("dir.cache").is_dir());

    // Idempotent: nothing left to delete.
    let second = cleanup_editor_files(&app, "");
    assert_eq!(second, CleanupReport::default());
}

#[test]
fn cleanup_editor_files_filter_is_case_insensitive_full_path_substring() {
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path().join("ModTool");
    let editor = app.join("EditorFiles");
    let temp_dir = app.join("Temp");

    for rel in [
        "1400000001 [Alpha_MOD].xml",
        "_lMODs/1400000002 [One_MOD].xml",
        "_lProdChainMODs/1400000003 [Two_MOD].xml",
        "_lProdChainMODs/nested/LMODS/1400000004 [Three_MOD].xml",
    ] {
        write_test_file(&editor.join(rel), "wrapper");
    }
    write_test_file(&temp_dir.join("products.quick"), "q");
    write_test_file(&temp_dir.join("farms.quick"), "q");
    write_test_file(&temp_dir.join("guids.cache"), "c");
    write_test_file(&temp_dir.join("icons.cache"), "c");

    // `StringInStr($SCP & $SCF, $FILTER)` with AutoIt's default
    // case-insensitive mode: matches `_lMODs` and `LMODS` path components,
    // keeps `_lProdChainMODs`; quick files are still deleted, caches are kept
    // because the filter is non-empty.
    let report = cleanup_editor_files(&app, "lmods");
    assert_eq!(
        report,
        CleanupReport {
            mod_wrappers_deleted: 2,
            quick_files_deleted: 2,
            cache_files_deleted: 0,
            warnings: Vec::new(),
        }
    );
    assert!(editor.join("1400000001 [Alpha_MOD].xml").is_file());
    assert!(!editor.join("_lMODs/1400000002 [One_MOD].xml").exists());
    assert!(
        editor
            .join("_lProdChainMODs/1400000003 [Two_MOD].xml")
            .is_file()
    );
    assert!(
        !editor
            .join("_lProdChainMODs/nested/LMODS/1400000004 [Three_MOD].xml")
            .exists()
    );
    assert!(temp_dir.join("guids.cache").is_file());
    assert!(temp_dir.join("icons.cache").is_file());

    // Filter matches the file-name part case-insensitively ("alpha" matches
    // `[Alpha_MOD].xml`); quick files are still removed, caches still kept.
    write_test_file(
        &editor.join("_pProductsMODs/1400000010 [aLpHa_MOD].xml"),
        "w",
    );
    write_test_file(&editor.join("1400000011 [Beta_MOD].xml"), "w");
    write_test_file(&temp_dir.join("items.quick"), "q");
    let report = cleanup_editor_files(&app, "alpha");
    assert_eq!(report.mod_wrappers_deleted, 2);
    assert_eq!(report.quick_files_deleted, 1);
    assert_eq!(report.cache_files_deleted, 0);
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    assert!(!editor.join("1400000001 [Alpha_MOD].xml").exists());
    assert!(
        !editor
            .join("_pProductsMODs/1400000010 [aLpHa_MOD].xml")
            .exists()
    );
    assert!(editor.join("1400000011 [Beta_MOD].xml").is_file());
    assert!(temp_dir.join("guids.cache").is_file());

    // A folder-qualified filter matches against the full path with
    // backslashes, and only that folder's wrappers are removed.
    write_test_file(
        &editor.join("_tFactoriesMODs/1400000012 [Gamma_MOD].xml"),
        "w",
    );
    write_test_file(&editor.join("_sShipsMODs/1400000013 [Delta_MOD].xml"), "w");
    let report = cleanup_editor_files(&app, "EditorFiles\\_tFactoriesMODs");
    assert_eq!(report.mod_wrappers_deleted, 1);
    assert_eq!(report.quick_files_deleted, 0);
    assert_eq!(report.cache_files_deleted, 0);
    assert!(
        !editor
            .join("_tFactoriesMODs/1400000012 [Gamma_MOD].xml")
            .exists()
    );
    assert!(
        editor
            .join("_sShipsMODs/1400000013 [Delta_MOD].xml")
            .is_file()
    );

    // A filter that matches nothing keeps every wrapper, but Temp\*.quick is
    // still deleted (CLEANUP deletes quick files unconditionally).
    write_test_file(&temp_dir.join("vehicles.quick"), "q");
    let report = cleanup_editor_files(&app, "no-such-mod");
    assert_eq!(report.mod_wrappers_deleted, 0);
    assert_eq!(report.quick_files_deleted, 1);
    assert_eq!(report.cache_files_deleted, 0);
    assert!(editor.join("1400000011 [Beta_MOD].xml").is_file());
    assert!(
        editor
            .join("_sShipsMODs/1400000013 [Delta_MOD].xml")
            .is_file()
    );
    assert!(temp_dir.join("guids.cache").is_file());
    assert!(temp_dir.join("icons.cache").is_file());
}

#[test]
fn cleanup_editor_files_refuses_shipped_tree_and_skips_links() {
    // The real shipped tree is refused and stays untouched.
    let resources = Resources::discover(None, None, None, None, None);
    if let Some(shipped) = &resources.modtool_dir {
        let temp_before = fs::read_dir(shipped.join("Temp")).unwrap().count();
        let report = cleanup_editor_files(shipped, "");
        assert_eq!(report.total_deleted(), 0);
        assert!(
            report
                .warnings
                .iter()
                .any(|warning| warning.contains("refusing")),
            "{:?}",
            report.warnings
        );
        assert_eq!(
            fs::read_dir(shipped.join("Temp")).unwrap().count(),
            temp_before
        );
        let report = cleanup_editor_files(&shipped.join("EditorFiles"), "");
        assert_eq!(report.total_deleted(), 0);
        assert!(
            report.warnings[0].contains("refusing"),
            "{:?}",
            report.warnings
        );
        let report = cleanup_editor_files(&shipped.join("Temp"), "");
        assert_eq!(report.total_deleted(), 0);
        assert!(
            report.warnings[0].contains("refusing"),
            "{:?}",
            report.warnings
        );
    }

    // A structural `<root>/ModTool_5.5/ModTool/res` layout is refused too.
    let temp = tempfile::tempdir().unwrap();
    let dist = temp.path().join("ModTool_5.5");
    fs::create_dir_all(dist.join("ModTool/res")).unwrap();
    let fake_app = dist.join("ModTool");
    let fake_editor = fake_app.join("EditorFiles");
    let fake_temp = fake_app.join("Temp");
    write_test_file(&fake_editor.join("1400000001 [Fake_MOD].xml"), "wrapper");
    write_test_file(&fake_temp.join("products.quick"), "q");
    write_test_file(&fake_temp.join("guids.cache"), "c");
    for candidate in [
        dist.as_path(),
        fake_app.as_path(),
        fake_temp.as_path(),
        fake_editor.as_path(),
    ] {
        let report = cleanup_editor_files(candidate, "");
        assert_eq!(report.total_deleted(), 0, "{}", candidate.display());
        assert!(
            report
                .warnings
                .iter()
                .any(|warning| warning.contains("refusing")),
            "{}: {:?}",
            candidate.display(),
            report.warnings
        );
    }
    assert!(fake_editor.join("1400000001 [Fake_MOD].xml").is_file());
    assert!(fake_temp.join("products.quick").is_file());
    assert!(fake_temp.join("guids.cache").is_file());

    // Links/reparse points are skipped, never followed, and their targets
    // keep every file.
    let victim = temp.path().join("victim");
    write_test_file(&victim.join("1400000003 [Victim_MOD].xml"), "keep");
    write_test_file(&victim.join("keep.quick"), "keep");
    write_test_file(&victim.join("keep.cache"), "keep");

    // Junction as Temp: EditorFiles is still cleaned, the target is untouched.
    let app = temp.path().join("Sandbox");
    write_test_file(&app.join("EditorFiles/1400000002 [Real_MOD].xml"), "w");
    if make_junction(&app.join("Temp"), &victim) {
        let report = cleanup_editor_files(&app, "");
        assert_eq!(report.mod_wrappers_deleted, 1);
        assert_eq!(report.quick_files_deleted, 0);
        assert_eq!(report.cache_files_deleted, 0);
        assert!(
            report
                .warnings
                .iter()
                .any(|warning| warning.contains("link/reparse")),
            "{:?}",
            report.warnings
        );
        assert!(victim.join("1400000003 [Victim_MOD].xml").is_file());
        assert!(victim.join("keep.quick").is_file());
        assert!(victim.join("keep.cache").is_file());
        let _ = fs::remove_dir(app.join("Temp"));
    }

    // Junction as EditorFiles: Temp is still cleaned, the target is untouched.
    let app2 = temp.path().join("Sandbox2");
    write_test_file(&app2.join("Temp/keep.quick"), "q");
    if make_junction(&app2.join("EditorFiles"), &victim) {
        let report = cleanup_editor_files(&app2, "");
        assert_eq!(report.mod_wrappers_deleted, 0);
        assert_eq!(report.quick_files_deleted, 1);
        assert!(
            report
                .warnings
                .iter()
                .any(|warning| warning.contains("link/reparse")),
            "{:?}",
            report.warnings
        );
        assert!(victim.join("1400000003 [Victim_MOD].xml").is_file());
        let _ = fs::remove_dir(app2.join("EditorFiles"));
    }

    // Junction as app_dir: refused entirely.
    let linked_app = temp.path().join("LinkedSandbox");
    if make_junction(&linked_app, &victim) {
        let report = cleanup_editor_files(&linked_app, "");
        assert_eq!(report.total_deleted(), 0);
        assert!(
            report
                .warnings
                .iter()
                .any(|warning| warning.contains("link/reparse")),
            "{:?}",
            report.warnings
        );
        assert!(victim.join("1400000003 [Victim_MOD].xml").is_file());
        assert!(victim.join("keep.quick").is_file());
        let _ = fs::remove_dir(&linked_app);
    }

    // Missing app dir is a silent no-op; a file is refused with a warning.
    let missing = cleanup_editor_files(&temp.path().join("does-not-exist"), "");
    assert_eq!(missing, CleanupReport::default());
    let file_app = temp.path().join("not-a-dir");
    fs::write(&file_app, "x").unwrap();
    let file_report = cleanup_editor_files(&file_app, "");
    assert_eq!(file_report.total_deleted(), 0);
    assert!(
        file_report
            .warnings
            .iter()
            .any(|warning| warning.contains("not a directory")),
        "{:?}",
        file_report.warnings
    );
}

#[test]
fn restore_editor_state_loads_modtool_block_and_consumes_quick_state() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = QuickSaveWorkspace::new(temp.path().join("ModTool"));
    let assets_path = temp_file(temp.path(), "assets.xml", &factory_assets());
    let data = header_only_data(|d| {
        d.tiers = full_data().tiers.clone();
        d.production_chain = full_data().production_chain.clone();
        d.effect_lists = full_data().effect_lists.clone();
    });
    write_modtool_data_file(&assets_path, LegacyEditor::Factory, &data, "Fallback").unwrap();
    let block = load_modtool_data(&assets_path).unwrap().unwrap();

    // Pending quick file for Factory.
    let request = QuickSaveRequest::new(QuickSaveKind::Factory, "C:/icon.png").with_control(
        QuickControl::new("Edit", 1, "Factory Name", GUI_UNCHECKED, ""),
    );
    let report = save_quick(&workspace, &request).unwrap();
    assert!(report.path.is_file());

    // LOADMODTOOLDATA + DEFLOAD: block + quick, quick files consumed.
    let state = restore_editor_state(&workspace, QuickSaveKind::Factory, &assets_path).unwrap();
    assert_eq!(state.kind, QuickSaveKind::Factory);
    assert_eq!(state.block.as_ref(), Some(&block));
    let quick = state.quick.as_ref().expect("quick state restored");
    assert_eq!(quick.controls[0].text, "Factory Name");
    assert_eq!(quick.current_icon, "C:\\icon.png");
    assert!(!report.path.exists());

    // Second restore without a quick file: block only.
    let state = restore_editor_state(&workspace, QuickSaveKind::Factory, &assets_path).unwrap();
    assert_eq!(state.block.as_ref(), Some(&block));
    assert_eq!(state.quick, None);

    // Assets XML without <ModTool> still consumes the quick file (source only
    // returns early on the GUID check).
    let plain_path = temp_file(
        temp.path(),
        "plain.xml",
        &format!(
            "<ModOps><ModOp GUID=\"1\" Type=\"replace\" Path=\"/\"><Asset><Values><Standard><GUID>{ASSET_GUID}</GUID></Standard></Values></Asset></ModOp></ModOps>"
        ),
    );
    save_quick(&workspace, &request).unwrap();
    let state = restore_editor_state(&workspace, QuickSaveKind::Factory, &plain_path).unwrap();
    assert_eq!(state.block, None);
    assert!(state.quick.is_some());
    assert!(!report.path.exists());

    // Abort path: assets XML without Standard/GUID returns Err and leaves the
    // quick file untouched.
    let bad_path = temp_file(temp.path(), "bad_assets.xml", "<ModOps/>");
    save_quick(&workspace, &request).unwrap();
    let err = restore_editor_state(&workspace, QuickSaveKind::Factory, &bad_path).unwrap_err();
    assert!(err.contains("Standard/GUID"), "{err}");
    assert!(report.path.is_file());
    assert!(
        load_quick(&workspace, QuickSaveKind::Factory)
            .unwrap()
            .is_some()
    );

    // Missing assets file: Err, quick file still pending.
    let missing = temp.path().join("missing_assets.xml");
    assert!(restore_editor_state(&workspace, QuickSaveKind::Factory, &missing).is_err());
    assert!(report.path.is_file());

    // A malformed quick file makes the restore fail after the block parsed;
    // the malformed file remains (consume only deletes on success).
    fs::write(&report.path, "icon.png\r\nnot-a-control-line\r\n").unwrap();
    assert!(restore_editor_state(&workspace, QuickSaveKind::Factory, &assets_path).is_err());
    assert!(report.path.is_file());
}

// ===========================================================================
// Shipped tree safety
// ===========================================================================

#[test]
fn helpers_never_write_into_the_shipped_modtool_tree() {
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ModTool_5.5/ModTool");
    let shipped = shipped.canonicalize().ok();
    let before: Vec<bool> = match &shipped {
        Some(root) => QuickSaveKind::ALL
            .iter()
            .map(|kind| root.join("Temp").join(kind.file_name()).exists())
            .collect(),
        None => Vec::new(),
    };
    let before_texts: Vec<bool> = match &shipped {
        Some(root) => LANGUAGE_TEXT_FILES
            .iter()
            .map(|name| root.join("data/config/gui").join(name).exists())
            .collect(),
        None => Vec::new(),
    };

    // Exercise every writing helper against temp directories only.
    let temp = tempfile::tempdir().unwrap();
    let workspace = QuickSaveWorkspace::new(temp.path().join("ModTool"));
    let request = QuickSaveRequest::new(QuickSaveKind::Product, "C:/icon.png")
        .with_control(QuickControl::new("Edit", 1, "Name", GUI_UNCHECKED, ""));
    let report = save_quick(&workspace, &request).unwrap();
    assert!(report.path.starts_with(temp.path()));
    let assets = temp_file(temp.path(), "assets.xml", &product_assets());
    write_modtool_data_file(&assets, LegacyEditor::Product, &full_data(), "Author").unwrap();
    assert!(assets.starts_with(temp.path()));
    let entries = pending_text_entries("1400000001", "Name", "1400000002", "Desc");
    let lang_dir = temp.path().join("gui");
    let lang_report = save_languages(&lang_dir, &entries, None).unwrap();
    assert!(
        lang_report
            .files
            .iter()
            .all(|file| file.starts_with(temp.path()))
    );
    // The shipped tree's quick files / mod language folder are unchanged.
    if let Some(root) = &shipped {
        let after: Vec<bool> = QuickSaveKind::ALL
            .iter()
            .map(|kind| root.join("Temp").join(kind.file_name()).exists())
            .collect();
        assert_eq!(before, after, "no quick files created in the shipped tree");
        let after_texts: Vec<bool> = LANGUAGE_TEXT_FILES
            .iter()
            .map(|name| root.join("data/config/gui").join(name).exists())
            .collect();
        assert_eq!(
            before_texts, after_texts,
            "no language files created in the shipped tree"
        );
    }
}
