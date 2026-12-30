//! Tests for the WatchDog (MOD Composer/Manager) port.

mod support;

use std::fs;

use modtool_core::asset_xml::{Document, NodeId};
use modtool_tools::common::{ToolsError, csharp_inner_text, import_node};
use modtool_tools::pretty::serialize_pretty_bytes;
use modtool_tools::watchdog::{
    G_ALL_FACTORIES, G_ALL_FARMS, G_ALL_ITEMS, G_ALL_PRODUCTS, G_ALL_PUBLIC, G_ALL_SKINS,
    G_ALL_VEHICLES, OpenReport, PackStatus, WATCHDOG_HELP, WatchDog, WatchDogLayout,
    group_templates, node_list_xpath, translate,
};
use modtool_tools::xpath::select_nodes;
use support::{
    EFFECT_BOOST, EFFECT_BOOST_TWO, T_ALL_ONE_MOD, T_ALL_TWO_MODS, TRADE_CONTRACT, Workspace,
    crlf_lines, retail_scenario_assets, watchdog_workspace,
};

fn open_watchdog() -> (Workspace, WatchDog) {
    let (workspace, layout) = watchdog_workspace();
    let (watchdog, _report) = WatchDog::open(layout, "english").unwrap();
    (workspace, watchdog)
}

fn xpath_values(document: &Document, expression: &str) -> Vec<String> {
    let root = document.root_element().unwrap();
    select_nodes(document, root, expression)
        .unwrap()
        .into_iter()
        .map(|node| csharp_inner_text(document, node))
        .collect()
}

// ---------------------------------------------------------------------------
// Startup, template lists, getNodeList / listByValue
// ---------------------------------------------------------------------------

#[test]
fn open_loads_dictionary_and_collection_and_template_groups_match_the_csharp_arrays() {
    let (workspace, layout) = watchdog_workspace();
    let (watchdog, report): (WatchDog, OpenReport) = WatchDog::open(layout, "english").unwrap();
    assert_eq!(report.language, "english");
    assert!(!report.collection_created);
    assert_eq!(report.collection_assets, 10);
    assert_eq!(report.translator_entries, 7);
    assert_eq!(watchdog.language(), "english");
    assert_eq!(watchdog.translate("2001"), "Product One");
    assert_eq!(watchdog.translate("missing"), "");
    assert_eq!(translate(&std::collections::HashMap::new(), "x"), "");
    // The port never creates WD.ready/finish during startup.
    assert!(!workspace.exists("bin/WD.finish"));
    assert!(!workspace.exists("bin/WD.ready"));

    // C# arrays g_allSkins/g_allProducts/g_allFarms/g_allFactories/g_allItems/
    // g_allVehicles/g_allPublic (WatchDog 44-60).
    assert_eq!(G_ALL_SKINS, &["Skin"]);
    assert_eq!(G_ALL_PRODUCTS, &["Product"]);
    assert_eq!(G_ALL_FARMS.len(), 7);
    assert_eq!(G_ALL_FARMS[0], "FarmBuilding");
    assert_eq!(G_ALL_FARMS[6], "FreeAreaBuilding_Arctic");
    assert_eq!(G_ALL_FACTORIES.len(), 6);
    assert_eq!(G_ALL_FACTORIES[5], "FactoryBuilding7_BuildPermit");
    assert_eq!(G_ALL_ITEMS.len(), 8);
    assert_eq!(G_ALL_ITEMS[7], "ItemSpecialAction");
    assert_eq!(
        G_ALL_VEHICLES,
        &["TradeShip", "AirShip", "TradeShipPermit", "WarShip"]
    );
    assert_eq!(G_ALL_PUBLIC.len(), 15);
    assert_eq!(G_ALL_PUBLIC[14], "Market");
    assert_eq!(group_templates("*").unwrap().len(), 42);
    assert_eq!(group_templates(";Product").unwrap(), vec!["Product"]);
    assert!(group_templates("unknown").is_none());
    assert_eq!(
        node_list_xpath("Template", &["Product", "FarmBuilding"]),
        "//Asset[Template='Product' or Template='FarmBuilding']"
    );
}

#[test]
fn get_node_list_and_list_by_value_preserve_document_order_and_duplicates() {
    let (_workspace, watchdog) = open_watchdog();
    let products = watchdog
        .get_node_list("Template", &["Product", "FarmBuilding"])
        .unwrap();
    assert_eq!(products.len(), 3);
    assert_eq!(
        watchdog.list_by_value("Template", &["Product"]).unwrap(),
        vec!["2001", "2005"]
    );
    assert_eq!(
        watchdog
            .list_by_value("Template", &["Product", "FarmBuilding"])
            .unwrap(),
        vec!["2001", "2002", "2005"]
    );
    assert_eq!(
        watchdog.list_by_value("Template", &["Guildhouse"]).unwrap(),
        vec!["7001"]
    );
    assert!(
        watchdog
            .list_by_value("Template", &["Nope"])
            .unwrap()
            .is_empty()
    );
    // Every hard-coded group resolves as expected.
    assert_eq!(
        watchdog.list_by_value("Template", G_ALL_PRODUCTS).unwrap(),
        vec!["2001", "2005"]
    );
    assert_eq!(
        watchdog.list_by_value("Template", G_ALL_FARMS).unwrap(),
        vec!["2002"]
    );
    assert_eq!(
        watchdog.list_by_value("Template", G_ALL_FACTORIES).unwrap(),
        vec!["3001"]
    );
    assert_eq!(
        watchdog.list_by_value("Template", G_ALL_ITEMS).unwrap(),
        vec!["2003", "2004"]
    );
    assert_eq!(
        watchdog.list_by_value("Template", G_ALL_VEHICLES).unwrap(),
        vec!["4001"]
    );
    // g_allPublic includes 'Guildhouse', so 7001 belongs to that group too.
    assert_eq!(
        watchdog.list_by_value("Template", G_ALL_PUBLIC).unwrap(),
        vec!["5001", "7001"]
    );
    assert_eq!(
        watchdog.list_by_value("Template", G_ALL_SKINS).unwrap(),
        vec!["6001"]
    );
    // Empty value lists are rejected instead of building invalid XPath.
    let error = watchdog.get_node_list("Template", &[]).unwrap_err();
    assert!(
        matches!(error, ToolsError::InvalidArguments(_)),
        "{error:?}"
    );
}

#[test]
fn list_by_value_skips_assets_without_guid() {
    let workspace = Workspace::new();
    workspace.write("source_xml/texts_english.xml", support::TEXTS_XML);
    workspace.write(
        "bin/collection.xml",
        "<ModOps><ModOp><Asset><Template>Product</Template><Values><Standard><GUID>1</GUID></Standard></Values></Asset></ModOp><ModOp><Asset><Template>Product</Template><Values><Standard><Name>NoGuid</Name></Standard></Values></Asset></ModOp><ModOp><Asset><Values><Standard><GUID>3</GUID></Standard></Values></Asset></ModOp></ModOps>",
    );
    workspace.dir("EditorFiles/_tAll");
    workspace.dir("EditorFiles/_lEffects");
    let root = workspace.root().to_path_buf();
    let layout = WatchDogLayout::from_modtool_root(&root, &root.join("mods"));
    let (watchdog, report) = WatchDog::open(layout, "english").unwrap();
    assert_eq!(report.collection_assets, 2);
    assert_eq!(
        watchdog
            .get_node_list("Template", &["Product"])
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        watchdog.list_by_value("Template", &["Product"]).unwrap(),
        vec!["1"]
    );
}

// ---------------------------------------------------------------------------
// CreateResult
// ---------------------------------------------------------------------------

#[test]
fn create_result_evaluates_all_comparisons_case_insensitively_and_once_per_asset() {
    let (workspace, mut watchdog) = open_watchdog();

    // Numeric: 2001 has StackLimit 10 and "abc"; unparseable nodes are ignored.
    let report = watchdog
        .create_result(";Product", "Values//StackLimit", "5", "greater than")
        .unwrap();
    assert_eq!(report.matched_assets, 1);
    assert_eq!(report.assets_considered, 2);
    assert_eq!(report.result_lines, vec!["2001 [Product One].xml"]);
    assert_eq!(
        watchdog
            .create_result(";Product", "Values//StackLimit", "11", "lesser than")
            .unwrap()
            .result_lines,
        vec!["2001 [Product One].xml"]
    );
    // Invalid RHS number: no asset matches rather than retaining a flag.
    assert!(
        watchdog
            .create_result(";Product", "Values//StackLimit", "abc", "greater than")
            .unwrap()
            .result_lines
            .is_empty()
    );
    // is true / is false.
    assert_eq!(
        watchdog
            .create_result(";Product", "Values//Flag", "", "is true")
            .unwrap()
            .result_lines,
        vec!["2001 [Product One].xml"]
    );
    assert!(
        watchdog
            .create_result(";Product", "Values//Flag", "", "is false")
            .unwrap()
            .result_lines
            .is_empty()
    );
    assert_eq!(
        watchdog
            .create_result(";Farm", "Values//Flag", "", "is false")
            .unwrap()
            .result_lines,
        vec!["2002 [Farm Two].xml"]
    );

    // contains: case-insensitive and de-duplicated even though 2001 has two
    // matching Tags nodes (C# added the filename once per matching node).
    let report = watchdog
        .create_result(";Product", "Values//Tags", "ALPHA", "contains")
        .unwrap();
    assert_eq!(report.matched_assets, 1);
    assert_eq!(report.result_lines.len(), 1);
    assert_eq!(report.result_lines, vec!["2001 [Product One].xml"]);

    // does not contain: universal over non-empty nodes; an asset with no
    // Tags nodes matches, 2001 (which contains alpha) does not.
    assert_eq!(
        watchdog
            .create_result(";Product", "Values//Tags", "alpha", "does not contain")
            .unwrap()
            .result_lines,
        vec!["2005 [name].xml"]
    );
    assert_eq!(
        watchdog
            .create_result(";Product", "Values//Tags", "zzz", "does not contain")
            .unwrap()
            .result_lines,
        vec!["2001 [Product One].xml", "2005 [name].xml"]
    );

    // is equal to / is not equal to (case-insensitive).
    assert_eq!(
        watchdog
            .create_result(";Farm", "Template", "farmbuilding", "is equal to")
            .unwrap()
            .result_lines,
        vec!["2002 [Farm Two].xml"]
    );
    assert_eq!(
        watchdog
            .create_result(";Farm", "Template", "other", "is not equal to")
            .unwrap()
            .result_lines,
        vec!["2002 [Farm Two].xml"]
    );
    assert!(
        watchdog
            .create_result(";Farm", "Template", "farmbuilding", "is not equal to")
            .unwrap()
            .result_lines
            .is_empty()
    );

    // `*` covers every group; Product assets appear in document order, and a
    // missing translation falls back to "name".
    assert_eq!(
        watchdog
            .create_result("*", "Template", "Product", "is equal to")
            .unwrap()
            .result_lines,
        vec!["2001 [Product One].xml", "2005 [name].xml"]
    );
    // The same `*` group through Process (dispatch case "*").
    let outcome = watchdog
        .process(&[
            "*".to_owned(),
            "Template".to_owned(),
            "Product".to_owned(),
            "is equal to".to_owned(),
        ])
        .unwrap();
    assert!(outcome.finish_written);
    assert_eq!(
        fs::read(watchdog.layout().result_path.clone()).unwrap(),
        crlf_lines(&["2001 [Product One].xml", "2005 [name].xml"])
    );

    // AutoIt-style factory filter XPaths, including positional items under a
    // wildcard: Values//FactoryInputs/*/Product.
    assert_eq!(
        watchdog
            .create_result(
                ";Product",
                "Values//FactoryInputs/*/Product",
                "1010001",
                "is equal to"
            )
            .unwrap()
            .result_lines,
        vec!["2001 [Product One].xml"]
    );
    assert_eq!(
        watchdog
            .create_result(
                ";Product",
                "Values//FactoryInputs/*/Product",
                "1010002",
                "is equal to"
            )
            .unwrap()
            .result_lines,
        vec!["2001 [Product One].xml"]
    );
    assert_eq!(
        watchdog
            .create_result(
                ";Product",
                "Values//FactoryOutputs/Item/Product",
                "1010017",
                "is equal to"
            )
            .unwrap()
            .result_lines,
        vec!["2001 [Product One].xml"]
    );
    assert!(
        watchdog
            .create_result(
                ";Product",
                "Values//FactoryOutputs/Item/Product",
                "1010001",
                "is equal to"
            )
            .unwrap()
            .result_lines
            .is_empty()
    );

    // The result file uses CRLF and the command writes WD.finish.
    let result_path = watchdog.layout().result_path.clone();
    let finish_path = watchdog.layout().finish_path.clone();
    let outcome = watchdog
        .process(&[
            ";Product".to_owned(),
            "Values//StackLimit".to_owned(),
            "5".to_owned(),
            "greater than".to_owned(),
        ])
        .unwrap();
    assert!(outcome.finish_written);
    assert!(outcome.artifacts.contains(&result_path));
    assert!(outcome.artifacts.contains(&finish_path));
    assert_eq!(
        fs::read(&result_path).unwrap(),
        crlf_lines(&["2001 [Product One].xml"])
    );
    assert!(finish_path.exists());
    let _ = workspace;
}

#[test]
fn create_result_reports_invalid_operators_xpath_and_malformed_assets() {
    let (workspace, mut watchdog) = open_watchdog();
    let error = watchdog
        .create_result(";Product", "Template", "Product", "bogus operator")
        .unwrap_err();
    assert!(
        matches!(error, ToolsError::InvalidComparison(_)),
        "{error:?}"
    );
    let error = watchdog
        .create_result(";Product", "//[", "x", "is equal to")
        .unwrap_err();
    assert!(matches!(error, ToolsError::XPath { .. }), "{error:?}");

    // Process wraps errors but still writes WD.finish (fix for the old hang).
    fs::remove_file(watchdog.layout().finish_path.clone()).ok();
    let error = watchdog
        .process(&[
            ";Product".to_owned(),
            "Template".to_owned(),
            "Product".to_owned(),
            "bogus operator".to_owned(),
        ])
        .unwrap_err();
    assert!(
        matches!(error, ToolsError::InvalidComparison(_)),
        "{error:?}"
    );
    assert!(watchdog.layout().finish_path.exists());

    // Missing GUID in a selected Product asset is a structured error.
    let workspace2 = Workspace::new();
    workspace2.write("source_xml/texts_english.xml", support::TEXTS_XML);
    workspace2.write(
        "bin/collection.xml",
        "<ModOps><ModOp><Asset><Template>Product</Template><Values><Standard><Name>NoGuid</Name></Standard></Values></Asset></ModOp></ModOps>",
    );
    workspace2.dir("EditorFiles/_tAll");
    workspace2.dir("EditorFiles/_lEffects");
    let root = workspace2.root().to_path_buf();
    let layout = WatchDogLayout::from_modtool_root(&root, &root.join("mods"));
    let (mut wd2, _) = WatchDog::open(layout, "english").unwrap();
    let error = wd2
        .create_result(";Product", "Template", "Product", "is equal to")
        .unwrap_err();
    assert!(
        matches!(error, ToolsError::MissingElement { .. }),
        "{error:?}"
    );

    // Missing Template checked by CreateResult's dead read: exercise through
    // the explicit node-list API with a template-less asset.
    let workspace3 = Workspace::new();
    workspace3.write("source_xml/texts_english.xml", support::TEXTS_XML);
    workspace3.write(
        "bin/collection.xml",
        "<ModOps><ModOp><Asset><Values><Standard><GUID>1</GUID></Standard></Values></Asset></ModOp></ModOps>",
    );
    workspace3.dir("EditorFiles/_tAll");
    workspace3.dir("EditorFiles/_lEffects");
    let root = workspace3.root().to_path_buf();
    let layout = WatchDogLayout::from_modtool_root(&root, &root.join("mods"));
    let (mut wd3, _) = WatchDog::open(layout, "english").unwrap();
    let asset: NodeId = {
        let root = wd3.collection().root_element().unwrap();
        select_nodes(wd3.collection(), root, "//Asset").unwrap()[0]
    };
    let error = wd3
        .create_result_for_nodes(";Product", &[asset], "Template", "x", "is equal to")
        .unwrap_err();
    assert!(
        matches!(error, ToolsError::MissingElement { .. }),
        "{error:?}"
    );
    let _ = (workspace, workspace2);
}

// ---------------------------------------------------------------------------
// ShowAll
// ---------------------------------------------------------------------------

#[test]
fn show_all_returns_unique_inner_text_values_in_order() {
    let (workspace, watchdog) = open_watchdog();
    let finish_path = watchdog.layout().finish_path.clone();
    fs::remove_file(&finish_path).ok();
    let report = watchdog.show_all("//Template").unwrap();
    assert!(finish_path.exists());
    assert_eq!(report.matched_nodes, 10);
    assert_eq!(
        report.values,
        vec![
            "Product",
            "FarmBuilding",
            "GuildhouseItem",
            "HarborOfficeItem",
            "FactoryBuilding7",
            "TradeShip",
            "PowerplantBuilding",
            "Skin",
            "Guildhouse",
        ]
    );
    let result_path = watchdog.layout().result_path.clone();
    assert_eq!(
        fs::read(&result_path).unwrap(),
        crlf_lines(&report.values.iter().map(String::as_str).collect::<Vec<_>>())
    );

    // //Asset/Values/Standard/GUID: 10 distinct GUIDs.
    let guids = watchdog.show_all("//Asset/Values/Standard/GUID").unwrap();
    assert_eq!(guids.values.len(), 10);
    assert_eq!(guids.values[0], "2001");
    assert_eq!(guids.values[9], "7001");

    // Empty selection produces an empty result file, not an error.
    let empty = watchdog.show_all("//DoesNotExist").unwrap();
    assert!(empty.values.is_empty());
    assert_eq!(fs::read(&result_path).unwrap(), b"");
    let _ = workspace;
}

#[test]
fn show_all_invalid_xpath_is_an_error_and_process_still_signals_completion() {
    let (_workspace, mut watchdog) = open_watchdog();
    let result_path = watchdog.layout().result_path.clone();
    fs::write(&result_path, b"KEEP").unwrap();
    let error = watchdog.show_all("//[").unwrap_err();
    assert!(matches!(error, ToolsError::XPath { .. }), "{error:?}");
    // Direct API does not clobber the previous result file on an error.
    assert_eq!(fs::read(&result_path).unwrap(), b"KEEP");

    fs::remove_file(watchdog.layout().finish_path.clone()).ok();
    let error = watchdog
        .process(&["show_all".to_owned(), "//[".to_owned()])
        .unwrap_err();
    assert!(matches!(error, ToolsError::XPath { .. }), "{error:?}");
    assert!(watchdog.layout().finish_path.exists());
    assert_eq!(fs::read(&result_path).unwrap(), b"KEEP");
}

// ---------------------------------------------------------------------------
// CreateCollection / startup auto-create
// ---------------------------------------------------------------------------

#[test]
fn create_collection_imports_every_modop_and_reloads_memory() {
    let (workspace, mut watchdog) = open_watchdog();
    workspace.write("EditorFiles/_tAll/A.xml", T_ALL_TWO_MODS);
    workspace.write("EditorFiles/_tAll/B.xml", T_ALL_ONE_MOD);
    let report = watchdog.create_collection().unwrap();
    assert_eq!(report.files, 2);
    assert_eq!(report.modops_imported, 3);
    assert!(report.in_memory_reloaded);
    assert_eq!(report.collection_path, workspace.path("bin/collection.xml"));
    // Both ModOps of A.xml (8001, 8002) and B.xml (8003) were imported; the
    // C# implementation dropped 8002 (first-only SelectSingleNode bug).
    let saved = workspace.read("bin/collection.xml");
    assert!(saved.contains("<GUID>8001</GUID>"));
    assert!(saved.contains("<GUID>8002</GUID>"));
    assert!(saved.contains("<GUID>8003</GUID>"));
    // The in-memory collection was reloaded (stale-collection fix).
    assert_eq!(
        watchdog.list_by_value("Template", &["Product"]).unwrap(),
        vec!["8001", "8002", "8003"]
    );
    // Direct CreateCollection does not write WD.finish (Process adds it).
    assert!(!workspace.exists("bin/WD.finish"));

    // Process case writes the finish marker and reports artifacts.
    fs::remove_file(workspace.path("bin/WD.finish")).ok();
    let outcome = watchdog.process(&["create_collection".to_owned()]).unwrap();
    assert!(outcome.finish_written);
    assert!(workspace.exists("bin/WD.finish"));
    assert!(
        outcome
            .artifacts
            .contains(&watchdog.layout().collection_path)
    );
    assert!(outcome.artifacts.contains(&watchdog.layout().finish_path));

    // Empty _tAll: exact C# bytes for an empty <ModOps></ModOps>.
    fs::remove_file(workspace.path("EditorFiles/_tAll/A.xml")).unwrap();
    fs::remove_file(workspace.path("EditorFiles/_tAll/B.xml")).unwrap();
    watchdog.create_collection().unwrap();
    assert_eq!(
        fs::read(workspace.path("bin/collection.xml")).unwrap(),
        b"<ModOps>\r\n</ModOps>"
    );
    assert!(
        watchdog
            .list_by_value("Template", &["Product"])
            .unwrap()
            .is_empty()
    );
}

#[test]
fn create_collection_errors_are_structured_and_do_not_replace_the_collection() {
    let (workspace, mut watchdog) = open_watchdog();
    let original = workspace.read_bytes("bin/collection.xml");
    // Malformed file (C# XmlDocument.Load would throw).
    workspace.write("EditorFiles/_tAll/bad.xml", "<ModOps><broken");
    let error = watchdog.create_collection().unwrap_err();
    assert!(matches!(error, ToolsError::Data { .. }), "{error:?}");
    assert_eq!(workspace.read_bytes("bin/collection.xml"), original);
    fs::remove_file(workspace.path("EditorFiles/_tAll/bad.xml")).unwrap();

    // File without //ModOp: C# ImportNode(null) threw.
    workspace.write("EditorFiles/_tAll/empty.xml", "<Other />");
    let error = watchdog.create_collection().unwrap_err();
    assert!(
        matches!(error, ToolsError::MissingElement { .. }),
        "{error:?}"
    );
    assert_eq!(workspace.read_bytes("bin/collection.xml"), original);
    fs::remove_file(workspace.path("EditorFiles/_tAll/empty.xml")).unwrap();

    // Missing _tAll directory.
    fs::remove_dir_all(workspace.path("EditorFiles/_tAll")).unwrap();
    let error = watchdog.create_collection().unwrap_err();
    assert!(
        matches!(error, ToolsError::MissingDirectory(_)),
        "{error:?}"
    );
}

#[test]
fn open_bootstraps_collection_when_missing_and_validates_startup_inputs() {
    let (workspace, layout) = watchdog_workspace();
    fs::remove_file(workspace.path("bin/collection.xml")).unwrap();
    workspace.write("EditorFiles/_tAll/one.xml", T_ALL_ONE_MOD);
    let (watchdog, report) = WatchDog::open(layout, "english").unwrap();
    assert!(report.collection_created);
    assert_eq!(report.collection_assets, 1);
    assert_eq!(
        watchdog.list_by_value("Template", &["Product"]).unwrap(),
        vec!["8003"]
    );
    assert!(workspace.exists("bin/collection.xml"));
    assert!(!workspace.exists("bin/WD.finish"));
    assert!(!workspace.exists("bin/WD.ready"));

    // Missing language file.
    let (_workspace2, layout2) = watchdog_workspace();
    fs::remove_file(layout2.source_xml_dir.join("texts_english.xml")).unwrap();
    let error = WatchDog::open(layout2, "english").unwrap_err();
    assert!(matches!(error, ToolsError::MissingInput(_)), "{error:?}");

    // Missing collection and no _tAll: startup cannot build the collection.
    let (workspace3, layout3) = watchdog_workspace();
    fs::remove_file(workspace3.path("bin/collection.xml")).unwrap();
    fs::remove_dir_all(workspace3.path("EditorFiles/_tAll")).unwrap();
    let error = WatchDog::open(layout3, "english").unwrap_err();
    assert!(
        matches!(error, ToolsError::MissingDirectory(_)),
        "{error:?}"
    );

    // Main's argument handling: -h banner, no args syntax, language opens.
    let (workspace4, layout4) = watchdog_workspace();
    let error = WatchDog::open_from_args(layout4.clone(), &["-h".to_owned()]).unwrap_err();
    match error {
        ToolsError::Help(text) => assert_eq!(text, WATCHDOG_HELP),
        other => panic!("expected Help, got {other:?}"),
    }
    let error = WatchDog::open_from_args(layout4.clone(), &[]).unwrap_err();
    assert!(
        matches!(error, ToolsError::InvalidArguments(_)),
        "{error:?}"
    );
    let (opened, report) = WatchDog::open_from_args(layout4, &["english".to_owned()]).unwrap();
    assert_eq!(report.language, "english");
    assert_eq!(opened.translate("2001"), "Product One");
    let _ = workspace4;
}

// ---------------------------------------------------------------------------
// AddAsset
// ---------------------------------------------------------------------------

#[test]
fn add_asset_replaces_existing_modop_and_appends_new_asset() {
    let (workspace, mut watchdog) = open_watchdog();
    let input = workspace.write(
        "work/edited.xml",
        "<ModOps><ModOp GUID=\"2001\" Type=\"Replace\" Path=\"/\"><Asset><Template>Product</Template><Values><Standard><GUID>2001</GUID><Name>Product One Edited</Name></Standard></Values></Asset></ModOp></ModOps>",
    );
    fs::remove_file(watchdog.layout().finish_path.clone()).ok();
    let report = watchdog.add_asset(&input).unwrap();
    assert_eq!(report.guid, "2001");
    assert_eq!(report.removed_assets, 1);
    assert_eq!(report.removed_modops, 1);
    assert!(watchdog.layout().finish_path.exists());

    // In memory: old 2001 ModOp removed and new one appended last.
    assert_eq!(
        watchdog.list_by_value("Template", &["Product"]).unwrap(),
        vec!["2005", "2001"]
    );
    assert_eq!(watchdog.show_all("//Name").unwrap().values.len(), 10);
    assert!(
        watchdog
            .show_all("//Name")
            .unwrap()
            .values
            .contains(&"Product One Edited".to_owned())
    );
    assert!(
        !watchdog
            .show_all("//Name")
            .unwrap()
            .values
            .contains(&"Product One".to_owned())
    );
    // Saved collection contains the edit.
    let saved = workspace.read("bin/collection.xml");
    assert!(saved.contains("<Name>Product One Edited</Name>"));
    assert!(!saved.contains("<Name>Product One</Name>"));
}

#[test]
fn add_asset_removes_all_duplicate_guids_but_keeps_unrelated_assets_in_a_modop() {
    // Duplicate GUIDs in two separate ModOps are both removed.
    let workspace = Workspace::new();
    workspace.write("source_xml/texts_english.xml", support::TEXTS_XML);
    workspace.write(
        "bin/collection.xml",
        "<ModOps><ModOp GUID=\"1\"><Asset><Template>Product</Template><Values><Standard><GUID>1</GUID><Name>Dup A</Name></Standard></Values></Asset></ModOp><ModOp GUID=\"1\"><Asset><Template>Product</Template><Values><Standard><GUID>1</GUID><Name>Dup B</Name></Standard></Values></Asset></ModOp><ModOp GUID=\"2\"><Asset><Template>Product</Template><Values><Standard><GUID>2</GUID><Name>Keep</Name></Standard></Values></Asset></ModOp></ModOps>",
    );
    workspace.dir("EditorFiles/_tAll");
    workspace.dir("EditorFiles/_lEffects");
    let root = workspace.root().to_path_buf();
    let layout = WatchDogLayout::from_modtool_root(&root, &root.join("mods"));
    let (mut watchdog, _) = WatchDog::open(layout, "english").unwrap();
    let input = workspace.write(
        "edited.xml",
        "<ModOps><ModOp GUID=\"1\"><Asset><Template>Product</Template><Values><Standard><GUID>1</GUID><Name>Dup New</Name></Standard></Values></Asset></ModOp></ModOps>",
    );
    let report = watchdog.add_asset(&input).unwrap();
    assert_eq!(report.removed_assets, 2);
    assert_eq!(report.removed_modops, 2);
    assert_eq!(
        watchdog.list_by_value("Template", &["Product"]).unwrap(),
        vec!["2", "1"]
    );
    let saved =
        Document::parse_bytes(&fs::read(workspace.path("bin/collection.xml")).unwrap()).unwrap();
    assert_eq!(
        xpath_values(&saved, "//Asset/Values/Standard/GUID"),
        vec!["2", "1"]
    );
    assert_eq!(
        xpath_values(&saved, "//Asset/Values/Standard/Name"),
        vec!["Keep", "Dup New"]
    );

    // An unrelated Asset sharing the old ModOp is not deleted.
    let workspace2 = Workspace::new();
    workspace2.write("source_xml/texts_english.xml", support::TEXTS_XML);
    workspace2.write(
        "bin/collection.xml",
        "<ModOps><ModOp GUID=\"1\"><Asset><Template>Product</Template><Values><Standard><GUID>1</GUID><Name>One</Name></Standard></Values></Asset><Asset><Template>Product</Template><Values><Standard><GUID>2</GUID><Name>Two</Name></Standard></Values></Asset></ModOp></ModOps>",
    );
    workspace2.dir("EditorFiles/_tAll");
    workspace2.dir("EditorFiles/_lEffects");
    let root = workspace2.root().to_path_buf();
    let layout = WatchDogLayout::from_modtool_root(&root, &root.join("mods"));
    let (mut watchdog2, _) = WatchDog::open(layout, "english").unwrap();
    let input2 = workspace2.write(
        "edited.xml",
        "<ModOps><ModOp GUID=\"1\"><Asset><Template>Product</Template><Values><Standard><GUID>1</GUID><Name>One New</Name></Standard></Values></Asset></ModOp></ModOps>",
    );
    let report = watchdog2.add_asset(&input2).unwrap();
    assert_eq!(report.removed_assets, 1);
    assert_eq!(report.removed_modops, 0);
    assert_eq!(
        watchdog2.list_by_value("Template", &["Product"]).unwrap(),
        vec!["2", "1"]
    );
    let saved = workspace2.read("bin/collection.xml");
    assert!(saved.contains("<Name>Two</Name>"));
    assert!(saved.contains("<Name>One New</Name>"));
    assert!(!saved.contains("<Name>One</Name>"));
}

#[test]
fn add_asset_validates_input_collection_and_modop_shape() {
    let (workspace, mut watchdog) = open_watchdog();
    // Input without //ModOp.
    let bad = workspace.write("bad_no_modop.xml", "<Other />");
    let error = watchdog.add_asset(&bad).unwrap_err();
    assert!(
        matches!(error, ToolsError::MissingElement { .. }),
        "{error:?}"
    );
    // Input without GUID.
    let bad = workspace.write(
        "bad_no_guid.xml",
        "<ModOps><ModOp><Asset><Template>Product</Template></Asset></ModOp></ModOps>",
    );
    let error = watchdog.add_asset(&bad).unwrap_err();
    assert!(
        matches!(error, ToolsError::MissingElement { .. }),
        "{error:?}"
    );
    // Malformed input.
    let bad = workspace.write("bad_xml.xml", "<ModOps><broken");
    let error = watchdog.add_asset(&bad).unwrap_err();
    assert!(matches!(error, ToolsError::Data { .. }), "{error:?}");
    // Collection whose root is not ModOps.
    let workspace2 = Workspace::new();
    workspace2.write("source_xml/texts_english.xml", support::TEXTS_XML);
    workspace2.write(
        "bin/collection.xml",
        "<Assets><Asset><Template>Product</Template></Asset></Assets>",
    );
    workspace2.dir("EditorFiles/_tAll");
    workspace2.dir("EditorFiles/_lEffects");
    let root = workspace2.root().to_path_buf();
    let layout = WatchDogLayout::from_modtool_root(&root, &root.join("mods"));
    let (mut wd2, _) = WatchDog::open(layout, "english").unwrap();
    let input = workspace2.write(
        "edited.xml",
        "<ModOps><ModOp><Asset><Template>Product</Template><Values><Standard><GUID>1</GUID></Standard></Values></Asset></ModOp></ModOps>",
    );
    let error = wd2.add_asset(&input).unwrap_err();
    assert!(matches!(error, ToolsError::Data { .. }), "{error:?}");

    // A successful Process call writes WD.finish and the collection.
    let valid = workspace.write(
        "work/valid.xml",
        "<ModOps><ModOp GUID=\"2001\"><Asset><Template>Product</Template><Values><Standard><GUID>2001</GUID><Name>Edited Via Process</Name></Standard></Values></Asset></ModOp></ModOps>",
    );
    fs::remove_file(watchdog.layout().finish_path.clone()).ok();
    let outcome = watchdog
        .process(&["add_asset".to_owned(), valid.to_string_lossy().into_owned()])
        .unwrap();
    assert!(outcome.finish_written);
    assert!(
        outcome
            .artifacts
            .contains(&watchdog.layout().collection_path)
    );
    assert!(
        workspace
            .read("bin/collection.xml")
            .contains("Edited Via Process")
    );

    // Process wrapper writes WD.finish and returns artifacts.
    fs::remove_file(watchdog.layout().finish_path.clone()).ok();
    let outcome = watchdog
        .process(&["add_asset".to_owned(), bad.to_string_lossy().into_owned()])
        .unwrap_err();
    assert!(matches!(outcome, ToolsError::Data { .. }), "{outcome:?}");
    assert!(watchdog.layout().finish_path.exists());
    let _ = workspace;
}

// ---------------------------------------------------------------------------
// AddModToPck
// ---------------------------------------------------------------------------

const PACK_SOURCE: &str = r#"<ModOps><ModOp GUID="1" Type="Replace" Path="/"><Asset><Template>Product</Template><Values><Standard><GUID>500</GUID><Name>New</Name></Standard></Values></Asset></ModOp><ModOp GUID="2"><Item><Building>77</Building><Asset>88</Asset></Item></ModOp></ModOps>"#;

#[test]
fn add_mod_to_pck_creates_destination_and_replaces_nodes_by_xpath() {
    let (workspace, mut watchdog) = open_watchdog();
    let source = workspace.write("work/src.xml", PACK_SOURCE);
    let dest = workspace.path("work/dest.xml");
    let xpath = "//ModOp[Asset/Values/Standard/GUID=\"500\"]";
    let report = watchdog.add_mod_to_pck(&source, &dest, xpath).unwrap();
    assert_eq!(report.status, PackStatus::Ok);
    assert!(report.dest_created);
    assert_eq!(
        fs::read(watchdog.layout().result_path.clone()).unwrap(),
        b"OK"
    );
    assert!(watchdog.layout().finish_path.exists());
    let document = Document::parse_bytes(&fs::read(&dest).unwrap()).unwrap();
    assert_eq!(
        xpath_values(&document, "//ModOp/Asset/Values/Standard/GUID"),
        vec!["500"]
    );
    assert_eq!(
        xpath_values(&document, "//ModOp/Asset/Values/Standard/Name"),
        vec!["New"]
    );

    // Existing destination node with the same XPath is removed and replaced;
    // unrelated ModOps remain.
    workspace.write(
        "work/dest.xml",
        "<ModOps><ModOp GUID=\"1\"><Asset><Template>Product</Template><Values><Standard><GUID>500</GUID><Name>Old</Name></Standard></Values></Asset></ModOp><ModOp GUID=\"3\"><Asset><Template>Product</Template><Values><Standard><GUID>900</GUID><Name>Other</Name></Standard></Values></Asset></ModOp></ModOps>",
    );
    fs::remove_file(watchdog.layout().finish_path.clone()).ok();
    let report = watchdog.add_mod_to_pck(&source, &dest, xpath).unwrap();
    assert_eq!(report.status, PackStatus::Ok);
    assert!(!report.dest_created);
    let document = Document::parse_bytes(&fs::read(&dest).unwrap()).unwrap();
    assert_eq!(
        xpath_values(&document, "//ModOp/Asset/Values/Standard/GUID"),
        vec!["900", "500"]
    );
    assert_eq!(
        xpath_values(&document, "//ModOp/Asset/Values/Standard/Name"),
        vec!["Other", "New"]
    );
    assert_eq!(
        fs::read(watchdog.layout().result_path.clone()).unwrap(),
        b"OK"
    );

    // Unquoted numeric predicate and deep trigger paths select ModOps too.
    let dest2 = workspace.path("work/dest2.xml");
    let report = watchdog
        .add_mod_to_pck(&source, &dest2, "/ModOps/ModOp[Item/Building=77]")
        .unwrap();
    assert_eq!(report.status, PackStatus::Ok);
    let document = Document::parse_bytes(&fs::read(&dest2).unwrap()).unwrap();
    assert_eq!(xpath_values(&document, "//ModOp/Item/Building"), vec!["77"]);

    // C# evaluates the path on the XmlDocument (document-node context), so a
    // relative path such as `ModOps/ModOp[...]` also selects the root's ModOp.
    let dest3 = workspace.path("work/dest3.xml");
    let report = watchdog
        .add_mod_to_pck(&source, &dest3, "ModOps/ModOp[Item/Building=77]")
        .unwrap();
    assert_eq!(report.status, PackStatus::Ok);
    let document = Document::parse_bytes(&fs::read(&dest3).unwrap()).unwrap();
    assert_eq!(xpath_values(&document, "//ModOp/Item/Building"), vec!["77"]);
}

#[test]
fn add_mod_to_pck_reports_err1_and_err2_and_handles_malformed_dest_as_new() {
    let (workspace, mut watchdog) = open_watchdog();
    let source = workspace.write("work/src.xml", PACK_SOURCE);
    let dest = workspace.write(
        "work/dest.xml",
        "<ModOps><ModOp GUID=\"9\"><Asset><Values><Standard><GUID>900</GUID></Standard></Values></Asset></ModOp></ModOps>",
    );
    let dest_before = workspace.read("work/dest.xml");
    let result_path = watchdog.layout().result_path.clone();
    let finish_path = watchdog.layout().finish_path.clone();

    // ERR1: source cannot be loaded.
    let missing = workspace.path("work/missing.xml");
    let report = watchdog
        .add_mod_to_pck(
            &missing,
            &dest,
            "//ModOp[Asset/Values/Standard/GUID=\"500\"]",
        )
        .unwrap();
    assert_eq!(report.status, PackStatus::Err1);
    assert_eq!(fs::read(&result_path).unwrap(), b"ERR1");
    assert!(finish_path.exists());
    assert_eq!(workspace.read("work/dest.xml"), dest_before);

    // ERR1: source is malformed.
    let malformed = workspace.write("work/malformed.xml", "<ModOps><broken");
    let report = watchdog
        .add_mod_to_pck(&malformed, &dest, "//ModOp")
        .unwrap();
    assert_eq!(report.status, PackStatus::Err1);
    assert_eq!(fs::read(&result_path).unwrap(), b"ERR1");
    assert_eq!(workspace.read("work/dest.xml"), dest_before);

    // ERR2: XPath selects nothing in the source.
    let report = watchdog
        .add_mod_to_pck(
            &source,
            &dest,
            "//ModOp[Asset/Values/Standard/GUID=\"404\"]",
        )
        .unwrap();
    assert_eq!(report.status, PackStatus::Err2);
    assert_eq!(fs::read(&result_path).unwrap(), b"ERR2");
    assert!(finish_path.exists());
    assert_eq!(workspace.read("work/dest.xml"), dest_before);

    // Malformed destination is treated like a missing file (C# catch ->
    // LoadXml("<ModOps></ModOps>")) and replaced by a fresh document.
    workspace.write("work/broken_dest.xml", "<ModOps><broken");
    let broken_dest = workspace.path("work/broken_dest.xml");
    let report = watchdog
        .add_mod_to_pck(
            &source,
            &broken_dest,
            "//ModOp[Asset/Values/Standard/GUID=\"500\"]",
        )
        .unwrap();
    assert_eq!(report.status, PackStatus::Ok);
    assert!(report.dest_created);
    let document = Document::parse_bytes(&fs::read(&broken_dest).unwrap()).unwrap();
    assert_eq!(
        xpath_values(&document, "//ModOp/Asset/Values/Standard/GUID"),
        vec!["500"]
    );

    // A destination node deeper than the root: C# RemoveChild threw.
    let deep_dest = workspace.write(
        "work/deep_dest.xml",
        "<ModOps><ModOp GUID=\"1\"><Asset><Template>Product</Template><Values><Standard><GUID>500</GUID></Standard></Values></Asset></ModOp></ModOps>",
    );
    let deep_before = workspace.read("work/deep_dest.xml");
    let error = watchdog
        .add_mod_to_pck(&source, &deep_dest, "/ModOps/ModOp/Asset")
        .unwrap_err();
    assert!(matches!(error, ToolsError::Data { .. }), "{error:?}");
    assert_eq!(workspace.read("work/deep_dest.xml"), deep_before);

    // Process wrapper on a protocol error still returns Ok with artifacts.
    let outcome = watchdog
        .process(&[
            "AddModToPck".to_owned(),
            source.to_string_lossy().into_owned(),
            dest.to_string_lossy().into_owned(),
            "//ModOp[Asset/Values/Standard/GUID=\"404\"]".to_owned(),
        ])
        .unwrap();
    assert!(outcome.finish_written);
    assert!(outcome.artifacts.contains(&result_path));
    assert_eq!(fs::read(&result_path).unwrap(), b"ERR2");
}

// ---------------------------------------------------------------------------
// Compose
// ---------------------------------------------------------------------------

fn write_compose_mods(workspace: &Workspace) {
    workspace.write(
        "new_mods/ModA/data/config/export/main/asset/assets.xml",
        "<ModOps><ModOp GUID=\"9001\" Type=\"Replace\" Path=\"/\"><Asset><Template>Product</Template><Values><Standard><GUID>9001</GUID><Name>Mod A Product</Name></Standard></Values></Asset></ModOp></ModOps>",
    );
    workspace.write(
        "new_mods/ModA/data/config/gui/texts_english.xml",
        "<ModOps><ModOp GUID=\"t1\"><Text><GUID>9001</GUID><Text>Mod A</Text></Text></ModOp></ModOps>",
    );
    workspace.write(
        "new_mods/ModA/data/config/gui/texts_french.xml",
        "<ModOps><broken",
    );
    workspace.write("new_mods/ModA/data/modgraphics/a.txt", "from-A-top");
    workspace.write("new_mods/ModA/data/modgraphics/sub/b.txt", "from-A-nested");
    workspace.write("new_mods/ModA/data/sounds/s.txt", "sound-A");
    workspace.write(
        "new_mods/ModB/data/config/export/main/asset/assets.xml",
        "<ModOps><ModOp GUID=\"9002\" Type=\"Replace\" Path=\"/\"><Asset><Template>FarmBuilding</Template><Values><Standard><GUID>9002</GUID><Name>Mod B Farm</Name></Standard></Values></Asset></ModOp></ModOps>",
    );
    workspace.write(
        "new_mods/ModB/data/config/gui/texts_english.xml",
        "<ModOps><ModOp GUID=\"t2\"><Text><GUID>9002</GUID><Text>Mod B</Text></Text></ModOp></ModOps>",
    );
    workspace.write(
        "new_mods/ModB/data/config/gui/texts_spanish.xml",
        "<ModOps><ModOp GUID=\"t3\"><Text><GUID>9002</GUID><Text>Mod B ES</Text></Text></ModOp></ModOps>",
    );
    workspace.write("new_mods/ModB/data/modgraphics/a.txt", "from-B-top");
    workspace.write("new_mods/ModB/data/modgraphics/sub/b.txt", "from-B-nested");
    workspace.write("new_mods/ModB/data/other/o.txt", "other-B");
}

#[test]
fn compose_builds_the_package_files_copy_rules_assets_and_language_documents() {
    let (workspace, mut watchdog) = open_watchdog();
    write_compose_mods(&workspace);
    let target = workspace.path("packages/MyPack");
    // A pre-existing target directory must be replaced.
    workspace.write("packages/MyPack/old.txt", "old");
    let lines = vec![
        "ModA*Product".to_owned(),
        "ModB*Farm".to_owned(),
        "BadLine".to_owned(),
        "Bad*Name*Extra".to_owned(),
        "../Escape*X".to_owned(),
    ];
    let report = watchdog.compose(&target, &lines).unwrap();
    assert_eq!(report.packages_valid, 2);
    assert_eq!(report.packages_skipped, 3);
    assert_eq!(report.assets_modops, 2);
    assert_eq!(report.data_dirs_copied, 4);
    assert_eq!(report.files_copied, 5);
    assert_eq!(report.result_lines, lines);
    assert!(!workspace.exists("packages/MyPack/old.txt"));
    assert_eq!(report.warnings.len(), 4, "{:?}", report.warnings);
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("malformed") || warning.contains("language"))
    );
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("BadLine"))
    );
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("Escape"))
    );

    // Metadata files.
    assert_eq!(
        fs::read(workspace.path("packages/MyPack/modtool.tag")).unwrap(),
        b"[ModTool]\r\nMOD package"
    );
    assert_eq!(
        fs::read(workspace.path("packages/MyPack/package_dir.txt")).unwrap(),
        b"ModA\r\nModB\r\n"
    );
    assert_eq!(
        fs::read(workspace.path("packages/MyPack/package_info.txt")).unwrap(),
        b"ModA (Product)\r\nModB (Farm)\r\n"
    );
    // WD.result contains the original lines, including skipped ones.
    assert_eq!(
        fs::read(watchdog.layout().result_path.clone()).unwrap(),
        crlf_lines(&lines.iter().map(String::as_str).collect::<Vec<_>>())
    );
    assert!(watchdog.layout().finish_path.exists());

    // assets.xml: both mods' ModOps appended in package order.
    let assets = fs::read_to_string(
        workspace.path("packages/MyPack/data/config/export/main/asset/assets.xml"),
    )
    .unwrap();
    assert!(assets.contains("<GUID>9001</GUID>"));
    assert!(assets.contains("<GUID>9002</GUID>"));
    let assets_doc = Document::parse(&assets).unwrap();
    assert_eq!(
        xpath_values(&assets_doc, "//ModOp/Asset/Values/Standard/GUID"),
        vec!["9001", "9002"]
    );

    // 11 language files; english merges both mods, spanish only B, empty ones
    // are byte-identical to the C# LoadXml/Save output.
    let gui = workspace.path("packages/MyPack/data/config/gui");
    let mut language_files: Vec<String> = fs::read_dir(&gui)
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    language_files.sort();
    assert_eq!(
        language_files,
        vec![
            "texts_chinese.xml",
            "texts_english.xml",
            "texts_french.xml",
            "texts_german.xml",
            "texts_italian.xml",
            "texts_japanese.xml",
            "texts_korean.xml",
            "texts_polish.xml",
            "texts_russian.xml",
            "texts_spanish.xml",
            "texts_taiwanese.xml",
        ]
    );
    let english = fs::read_to_string(gui.join("texts_english.xml")).unwrap();
    let english_doc = Document::parse(&english).unwrap();
    assert_eq!(
        xpath_values(&english_doc, "//ModOp/Text/Text"),
        vec!["Mod A", "Mod B"]
    );
    let spanish = fs::read_to_string(gui.join("texts_spanish.xml")).unwrap();
    let spanish_doc = Document::parse(&spanish).unwrap();
    assert_eq!(
        xpath_values(&spanish_doc, "//ModOp/Text/Text"),
        vec!["Mod B ES"]
    );
    // French file was malformed in ModA, so it stays empty; german etc. too.
    for language in [
        "french",
        "german",
        "italian",
        "chinese",
        "japanese",
        "korean",
        "polish",
        "russian",
        "taiwanese",
    ] {
        assert_eq!(
            fs::read(gui.join(format!("texts_{language}.xml"))).unwrap(),
            b"<ModOps>\r\n</ModOps>",
            "{language}"
        );
    }
    let language_report = report
        .languages
        .iter()
        .find(|language| language.language == "english")
        .unwrap();
    assert_eq!(language_report.modops, 2);
    assert_eq!(
        report
            .languages
            .iter()
            .find(|language| language.language == "german")
            .unwrap()
            .modops,
        0
    );

    // CopyAll force semantics: top-level files are not overwritten by a later
    // mod, nested files are.
    assert_eq!(
        workspace.read("packages/MyPack/data/modgraphics/a.txt"),
        "from-A-top"
    );
    assert_eq!(
        workspace.read("packages/MyPack/data/modgraphics/sub/b.txt"),
        "from-B-nested"
    );
    assert_eq!(
        workspace.read("packages/MyPack/data/sounds/s.txt"),
        "sound-A"
    );
    assert_eq!(
        workspace.read("packages/MyPack/data/other/o.txt"),
        "other-B"
    );
}

#[test]
fn compose_handles_no_packages_and_process_wiring() {
    let (workspace, mut watchdog) = open_watchdog();
    let target = workspace.path("packages/EmptyPack");
    let report = watchdog.compose(&target, &[]).unwrap();
    assert_eq!(report.packages_valid, 0);
    assert_eq!(report.assets_modops, 0);
    assert_eq!(
        fs::read(workspace.path("packages/EmptyPack/data/config/export/main/asset/assets.xml"))
            .unwrap(),
        b"<ModOps>\r\n</ModOps>"
    );
    assert_eq!(
        fs::read(workspace.path("packages/EmptyPack/data/config/gui/texts_english.xml")).unwrap(),
        b"<ModOps>\r\n</ModOps>"
    );
    assert_eq!(
        fs::read(workspace.path("packages/EmptyPack/modtool.tag")).unwrap(),
        b"[ModTool]\r\nMOD package"
    );
    assert!(!workspace.exists("packages/EmptyPack/package_dir.txt"));
    assert_eq!(
        fs::read(watchdog.layout().result_path.clone()).unwrap(),
        b""
    );
    assert!(watchdog.layout().finish_path.exists());

    // Process case: compose target and packages from cmd[1..].
    write_compose_mods(&workspace);
    let target2 = workspace.path("packages/ViaProcess");
    let outcome = watchdog
        .process(&[
            "compose".to_owned(),
            target2.to_string_lossy().into_owned(),
            "ModA*Product".to_owned(),
        ])
        .unwrap();
    assert!(outcome.finish_written);
    assert!(outcome.artifacts.contains(&target2));
    assert_eq!(
        fs::read(watchdog.layout().result_path.clone()).unwrap(),
        b"ModA*Product\r\n"
    );
    assert_eq!(
        fs::read(workspace.path("packages/ViaProcess/package_dir.txt")).unwrap(),
        b"ModA\r\n"
    );
    assert!(workspace.exists("packages/ViaProcess/data/modgraphics/sub/b.txt"));
    assert!(!workspace.exists("packages/ViaProcess/data/other/o.txt"));
}

#[test]
fn compose_preflights_inputs_before_replacing_the_target_and_validates_target_safety() {
    let (workspace, mut watchdog) = open_watchdog();
    let target = workspace.write("packages/Keep/target.txt", "KEEP");
    let target_dir = workspace.path("packages/Keep");

    // Missing mod data directory: error before deleting the existing target.
    let error = watchdog
        .compose(&target_dir, &["MissingMod*Product".to_owned()])
        .unwrap_err();
    assert!(matches!(error, ToolsError::Compose(_)), "{error:?}");
    assert_eq!(workspace.read("packages/Keep/target.txt"), "KEEP");

    // Mod data exists but assets.xml is missing: error, target preserved.
    workspace.dir("new_mods/ModC/data");
    let error = watchdog
        .compose(&target_dir, &["ModC*Product".to_owned()])
        .unwrap_err();
    assert!(matches!(error, ToolsError::Compose(_)), "{error:?}");
    assert_eq!(workspace.read("packages/Keep/target.txt"), "KEEP");

    // Malformed assets.xml: error, target preserved.
    workspace.write(
        "new_mods/ModC/data/config/export/main/asset/assets.xml",
        "<ModOps><broken",
    );
    let error = watchdog
        .compose(&target_dir, &["ModC*Product".to_owned()])
        .unwrap_err();
    assert!(matches!(error, ToolsError::Compose(_)), "{error:?}");
    assert_eq!(workspace.read("packages/Keep/target.txt"), "KEEP");

    // Unsafe targets: inside the mods tree, an input root/ancestor, or a
    // directory containing WatchDog inputs.
    for unsafe_target in [
        workspace.path("new_mods"),
        workspace.path("EditorFiles"),
        workspace.path("source_xml"),
        workspace.path("bin"),
        workspace.root().to_path_buf(),
    ] {
        let error = watchdog.compose(&unsafe_target, &[]).unwrap_err();
        assert!(
            matches!(error, ToolsError::UnsafePath(_)),
            "{unsafe_target:?}: {error:?}"
        );
    }
    assert_eq!(workspace.read("packages/Keep/target.txt"), "KEEP");
    assert!(workspace.exists("new_mods/ModC/data"));

    // Target that is an existing file is rejected.
    let error = watchdog.compose(&target, &[]).unwrap_err();
    assert!(matches!(error, ToolsError::UnsafePath(_)), "{error:?}");
    let _ = target;
}

// ---------------------------------------------------------------------------
// SortList (5.55)
// ---------------------------------------------------------------------------

#[test]
fn sort_list_reorders_traders_and_keeps_original_order_in_backup() {
    let (workspace, mut watchdog) = open_watchdog();
    workspace.write(
        "Temp/Docklands/131764 [TradeContractFeature].xml",
        TRADE_CONTRACT,
    );
    let source_path = watchdog.layout().docklands_trade_contract_path.clone();
    let backup_path = watchdog.layout().traders_backup_path.clone();
    let result_path = watchdog.layout().result_path.clone();
    assert!(!result_path.exists());

    let names = vec![
        "A".to_owned(),
        "C".to_owned(),
        "A".to_owned(),
        "Missing".to_owned(),
    ];
    let report = watchdog.sort_list(&names).unwrap();
    assert_eq!(report.requested, 4);
    assert_eq!(report.traders_written, 3);
    assert_eq!(report.missing, vec!["Missing"]);
    assert_eq!(report.source, source_path);
    assert_eq!(report.backup, backup_path);
    assert!(workspace.exists("bin/WD.finish"));
    assert!(!result_path.exists());

    // Backup keeps the original order B, A, C.
    let backup = Document::parse_bytes(&fs::read(&backup_path).unwrap()).unwrap();
    assert_eq!(
        xpath_values(&backup, "//Traders/Item/TraderName"),
        vec!["B", "A", "C"]
    );
    assert_eq!(
        xpath_values(&backup, "//Traders/Item/Id"),
        vec!["2", "1", "3"]
    );
    // Source now contains A, C, A (duplicates preserved, missing skipped).
    let source = Document::parse_bytes(&fs::read(&source_path).unwrap()).unwrap();
    assert_eq!(
        xpath_values(&source, "//Traders/Item/TraderName"),
        vec!["A", "C", "A"]
    );
    assert_eq!(
        xpath_values(&source, "//Traders/Item/Id"),
        vec!["1", "3", "1"]
    );
    // Non-Traders asset data is preserved.
    assert_eq!(
        xpath_values(&source, "//Asset/Values/Standard/GUID"),
        vec!["131764"]
    );

    // Restore the original fixture and use Process: C, B -> C, B.
    workspace.write(
        "Temp/Docklands/131764 [TradeContractFeature].xml",
        TRADE_CONTRACT,
    );
    fs::remove_file(watchdog.layout().finish_path.clone()).ok();
    let outcome = watchdog
        .process(&["SortList".to_owned(), "C".to_owned(), "B".to_owned()])
        .unwrap();
    assert!(outcome.finish_written);
    assert!(outcome.artifacts.contains(&source_path));
    let source = Document::parse_bytes(&fs::read(&source_path).unwrap()).unwrap();
    assert_eq!(
        xpath_values(&source, "//Traders/Item/TraderName"),
        vec!["C", "B"]
    );

    // Empty list clears the Traders block; backup still holds the previous
    // (C, B) order and a warning documents the behaviour.
    let report = watchdog.sort_list(&[]).unwrap();
    assert_eq!(report.requested, 0);
    assert_eq!(report.traders_written, 0);
    assert!(!report.warnings.is_empty());
    let source = Document::parse_bytes(&fs::read(&source_path).unwrap()).unwrap();
    assert!(xpath_values(&source, "//Traders/Item/TraderName").is_empty());
    let backup = Document::parse_bytes(&fs::read(&backup_path).unwrap()).unwrap();
    assert_eq!(
        xpath_values(&backup, "//Traders/Item/TraderName"),
        vec!["C", "B"]
    );
}

#[test]
fn sort_list_errors_are_structured() {
    let (workspace, mut watchdog) = open_watchdog();
    // Missing source.
    let error = watchdog.sort_list(&["A".to_owned()]).unwrap_err();
    assert!(matches!(error, ToolsError::Io { .. }), "{error:?}");
    // Malformed source.
    workspace.write(
        "Temp/Docklands/131764 [TradeContractFeature].xml",
        "<ModOps><broken",
    );
    let error = watchdog.sort_list(&["A".to_owned()]).unwrap_err();
    assert!(matches!(error, ToolsError::Data { .. }), "{error:?}");
    // No Traders element.
    workspace.write(
        "Temp/Docklands/131764 [TradeContractFeature].xml",
        "<ModOps><ModOp GUID=\"1\"><Asset><Values><Standard><GUID>1</GUID></Standard></Values></Asset></ModOp></ModOps>",
    );
    let error = watchdog.sort_list(&["A".to_owned()]).unwrap_err();
    assert!(
        matches!(error, ToolsError::MissingElement { .. }),
        "{error:?}"
    );
    // No ModOp.
    workspace.write(
        "Temp/Docklands/131764 [TradeContractFeature].xml",
        "<ModOps><Traders><Item><TraderName>A</TraderName></Item></Traders></ModOps>",
    );
    let error = watchdog.sort_list(&["A".to_owned()]).unwrap_err();
    assert!(
        matches!(error, ToolsError::MissingElement { .. }),
        "{error:?}"
    );
}

// ---------------------------------------------------------------------------
// FindByTarget / find_items_by_target
// ---------------------------------------------------------------------------

#[test]
fn find_by_target_scans_effects_in_sorted_order_and_find_items_classifies_direct_and_indirect() {
    let (workspace, mut watchdog) = open_watchdog();
    workspace.write("EditorFiles/_lEffects/900100 [Boost].xml", EFFECT_BOOST);
    workspace.write(
        "EditorFiles/_lEffects/900200 [Boost2].xml",
        EFFECT_BOOST_TWO,
    );
    let targets = vec!["10000".to_owned()];
    assert_eq!(
        watchdog.find_by_target(&targets).unwrap(),
        vec!["900100", "900200"]
    );
    // A file is returned once even when several of its GUIDs match.
    let both = vec!["10000".to_owned(), "900200".to_owned()];
    assert_eq!(
        watchdog.find_by_target(&both).unwrap(),
        vec!["900100", "900200"]
    );
    assert!(watchdog.find_by_target(&[]).unwrap().is_empty());

    let report = watchdog.find_items_by_target(&targets).unwrap();
    assert_eq!(report.targets, targets);
    assert_eq!(report.effect_files, vec!["900100", "900200"]);
    // 2003 directly targets 10000; 2004 targets the effect asset 900100 (found
    // by FindByTarget), so it is indirect. 2004 has no translation -> fixed
    // "name" fallback (C# produced "2004 [].xml").
    assert_eq!(report.direct, vec!["2003 [Item Three].xml"]);
    assert_eq!(report.indirect, vec!["2004 [name].xml"]);
    assert_eq!(
        fs::read(watchdog.layout().result1_path.clone()).unwrap(),
        crlf_lines(&["2004 [name].xml"])
    );
    assert_eq!(
        fs::read(watchdog.layout().result2_path.clone()).unwrap(),
        crlf_lines(&["2003 [Item Three].xml"])
    );
    assert!(watchdog.layout().finish_path.exists());

    // Process case.
    fs::remove_file(watchdog.layout().finish_path.clone()).ok();
    let outcome = watchdog
        .process(&["find_items_by_target".to_owned(), "10000".to_owned()])
        .unwrap();
    assert!(outcome.finish_written);
    assert!(outcome.artifacts.contains(&watchdog.layout().result1_path));
    assert!(outcome.artifacts.contains(&watchdog.layout().result2_path));
}

#[test]
fn find_by_target_errors_on_missing_effects_directory_and_malformed_files() {
    let (workspace, watchdog) = open_watchdog();
    fs::remove_dir_all(workspace.path("EditorFiles/_lEffects")).unwrap();
    let error = watchdog.find_by_target(&["1".to_owned()]).unwrap_err();
    assert!(
        matches!(error, ToolsError::MissingDirectory(_)),
        "{error:?}"
    );

    workspace.dir("EditorFiles/_lEffects");
    workspace.write("EditorFiles/_lEffects/bad.xml", "<Effects><broken");
    let error = watchdog.find_by_target(&["1".to_owned()]).unwrap_err();
    assert!(matches!(error, ToolsError::Data { .. }), "{error:?}");
}

// ---------------------------------------------------------------------------
// Splines through WatchDog
// ---------------------------------------------------------------------------

#[test]
fn watchdog_read_and_replace_splines_write_protocol_files_and_use_watchdog_order() {
    let (workspace, mut watchdog) = open_watchdog();
    let mods = workspace.path("mods");
    let mods_arg = mods.to_string_lossy().into_owned();
    let xpath = "//SplineData/v[Name='110934_103943']/ApproximationPoints/i".to_owned();
    let result_path = watchdog.layout().result_path.clone();
    let finish_path = watchdog.layout().finish_path.clone();

    // Direct ReadSplines uses layout.world_map_path ([Map] 000).
    let report = watchdog.read_splines(&xpath).unwrap();
    assert_eq!(report.world_map, watchdog.layout().world_map_path);
    assert_eq!(
        report.read.as_ref().unwrap().points,
        vec![("5.000000".to_owned(), "6.000000".to_owned())]
    );
    assert_eq!(workspace.read("bin/splines.txt"), "5.000000|6.000000\r\n");
    assert_eq!(fs::read(&result_path).unwrap(), b"OK");
    assert!(finish_path.exists());

    // Process ReadSplines derives [Map] 000 from cmd[1] (AnnoMods).
    fs::remove_file(&finish_path).ok();
    let outcome = watchdog
        .process(&["ReadSplines".to_owned(), mods_arg.clone(), xpath.clone()])
        .unwrap();
    assert!(outcome.finish_written);
    assert!(
        outcome
            .artifacts
            .contains(&watchdog.layout().world_map_path)
    );
    assert_eq!(fs::read(&result_path).unwrap(), b"OK");

    // Direct ReplaceSplines uses WatchDog ordering: reversed ApproximationPoints
    // are written forwards (unlike AssetFix).
    workspace.write(
        "bin/splines.txt",
        "110934;103943;1\n10;0;20\n11;0;21\n12;0;22\n",
    );
    let report = watchdog.replace_splines().unwrap();
    let replace = report.replace.unwrap();
    assert!(replace.forward_updated && replace.reverse_updated);
    assert_eq!(
        xpath_values(
            &Document::parse_bytes(&fs::read(&watchdog.layout().world_map_path).unwrap()).unwrap(),
            "//SplineData/v[Name='103943_110934']/ControlPoints/i/x"
        ),
        vec!["12", "11", "10"]
    );
    assert_eq!(
        xpath_values(
            &Document::parse_bytes(&fs::read(&watchdog.layout().world_map_path).unwrap()).unwrap(),
            "//SplineData/v[Name='103943_110934']/ApproximationPoints/i/x"
        ),
        vec!["10", "11", "12"]
    );
    assert_eq!(fs::read(&result_path).unwrap(), b"OK");

    // Process ReplaceSplines path derivation.
    fs::remove_file(&finish_path).ok();
    let outcome = watchdog
        .process(&["ReplaceSplines".to_owned(), mods_arg.clone()])
        .unwrap();
    assert!(outcome.finish_written);
    assert_eq!(fs::read(&result_path).unwrap(), b"OK");
    assert!(watchdog.layout().finish_path.exists());

    // Invalid XPath in ReadSplines is a structured error (process still
    // finishes).
    fs::remove_file(&finish_path).ok();
    let error = watchdog
        .process(&["ReadSplines".to_owned(), mods_arg, "//[".to_owned()])
        .unwrap_err();
    assert!(matches!(error, ToolsError::XPath { .. }), "{error:?}");
    assert!(finish_path.exists());
}

// ---------------------------------------------------------------------------
// Process handshake fixes and no-op commands
// ---------------------------------------------------------------------------

#[test]
fn process_writes_finish_for_noops_unknown_commands_and_errors() {
    let (_workspace, mut watchdog) = open_watchdog();
    let finish = watchdog.layout().finish_path.clone();
    let result = watchdog.layout().result_path.clone();

    // field_factor is a no-op in C# but previously never wrote WD.finish.
    fs::remove_file(&finish).ok();
    let outcome = watchdog
        .process(&["field_factor".to_owned(), "1.5".to_owned()])
        .unwrap();
    assert!(outcome.finish_written);
    assert!(finish.exists());
    assert!(!result.exists());
    // create_icon_lib likewise.
    fs::remove_file(&finish).ok();
    let outcome = watchdog.process(&["create_icon_lib".to_owned()]).unwrap();
    assert!(outcome.finish_written);
    assert!(finish.exists());
    // Direct no-op methods report that they are stubs and do not touch files.
    fs::remove_file(&finish).ok();
    let noop = watchdog.set_field_size(1.5);
    assert!(!noop.implemented);
    assert_eq!(noop.command, "field_factor");
    let noop = watchdog.create_icon_lib();
    assert!(!noop.implemented);
    assert!(!finish.exists());

    // Invalid float, unknown command, empty command, invalid arguments: all
    // structured errors and all leave WD.finish behind (no GUI hang).
    let error_cases: [(&str, Vec<String>); 5] = [
        (
            "field_factor",
            vec!["field_factor".to_owned(), "not-a-float".to_owned()],
        ),
        ("unknown_command", vec!["unknown_command".to_owned()]),
        ("empty", vec![]),
        ("AddModToPck", vec!["AddModToPck".to_owned()]),
        ("compose", vec!["compose".to_owned()]),
    ];
    for (name, cmd) in error_cases {
        fs::remove_file(&finish).ok();
        let error = watchdog.process(&cmd).unwrap_err();
        if name == "unknown_command" {
            assert!(matches!(error, ToolsError::UnknownCommand(_)), "{error:?}");
        } else {
            assert!(
                !matches!(error, ToolsError::UnknownCommand(_)),
                "{name}: {error:?}"
            );
        }
        assert!(
            finish.exists(),
            "finish missing after error for {name}: {error:?}"
        );
    }

    // find_items_by_target with no targets is valid: both result files empty,
    // finish written.
    fs::remove_file(&finish).ok();
    let outcome = watchdog
        .process(&["find_items_by_target".to_owned()])
        .unwrap();
    assert!(outcome.finish_written);
    assert!(finish.exists());
    assert_eq!(
        fs::read(watchdog.layout().result1_path.clone()).unwrap(),
        b""
    );
    assert_eq!(
        fs::read(watchdog.layout().result2_path.clone()).unwrap(),
        b""
    );
}

#[test]
fn watchdog_copy_matches_copytree_and_supports_verbose() {
    let (workspace, watchdog) = open_watchdog();
    workspace.write("copy_src/a.txt", "a");
    workspace.write("copy_src/sub/b.txt", "b");
    let report = watchdog
        .copy(
            &workspace.path("copy_src"),
            &workspace.path("copy_dst"),
            true,
            false,
        )
        .unwrap();
    assert_eq!(workspace.read("copy_dst/a.txt"), "a");
    assert_eq!(workspace.read("copy_dst/sub/b.txt"), "b");
    assert_eq!(report.files_copied, 2);
    assert!(report.log.iter().any(|line| line.starts_with("Copying ")));
}

// ---------------------------------------------------------------------------
// Real retail data
// ---------------------------------------------------------------------------

#[test]
fn real_scenario_assets_can_be_loaded_and_queried_with_xpath() {
    let Some(real_assets) = retail_scenario_assets() else {
        return; // retail extraction absent: skip gracefully
    };
    let document = Document::parse_bytes(&fs::read(&real_assets).unwrap()).unwrap();
    let mut collection = Document::parse("<ModOps></ModOps>").unwrap();
    let collection_root = collection.root_element().unwrap();
    let mut templates: Vec<String> = Vec::new();
    let mut imported = 0usize;
    for asset in modtool_tools::common::all_elements(&document) {
        if document.name(asset) != Some("Asset") {
            continue;
        }
        let Some(template) = document
            .child(asset, "Template")
            .map(|node| csharp_inner_text(&document, node))
        else {
            continue;
        };
        let modop = collection.new_element("ModOp").unwrap();
        let imported_asset = import_node(&mut collection, &document, asset)
            .unwrap()
            .unwrap();
        collection.append_child(modop, imported_asset).unwrap();
        collection.append_child(collection_root, modop).unwrap();
        templates.push(template);
        imported += 1;
        if imported >= 25 {
            break;
        }
    }
    assert!(imported > 0, "real scenario assets produced no assets");
    let mut seen = std::collections::HashSet::new();
    let expected_unique: Vec<String> = templates
        .iter()
        .filter(|template| seen.insert((*template).clone()))
        .cloned()
        .collect();

    let workspace = Workspace::new();
    workspace.write("source_xml/texts_english.xml", support::TEXTS_XML);
    workspace.write_bytes("bin/collection.xml", &serialize_pretty_bytes(&collection));
    workspace.dir("EditorFiles/_tAll");
    workspace.dir("EditorFiles/_lEffects");
    let mods = workspace.root().join("mods");
    let layout = WatchDogLayout::from_modtool_root(workspace.root(), &mods);
    let (watchdog, report) = WatchDog::open(layout, "english").unwrap();
    assert_eq!(report.collection_assets, imported);
    let all = watchdog.show_all("//Asset/Template").unwrap();
    assert_eq!(all.matched_nodes, imported);
    assert_eq!(all.values, expected_unique);
    let first_template = expected_unique[0].clone();
    let expected_occurrences = templates
        .iter()
        .filter(|template| **template == first_template)
        .count();
    let nodes = watchdog
        .get_node_list("Template", &[first_template.as_str()])
        .unwrap();
    assert_eq!(nodes.len(), expected_occurrences);
}
