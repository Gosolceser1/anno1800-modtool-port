//! Tests for the in-process WatchDog query replacements (`catalog_query.rs`):
//! `SHOWPRODUCER` / `SHOWCOSUMENTS` / `SHOWRELATEDITEMS` over a synthetic
//! retail-like catalog.

use std::fs;

use modtool_gui::catalog_query::{
    assets_with_descendant_path, assets_with_descendant_value, find_related_items,
    related_item_filename, show_consumers, show_producer,
};
use modtool_gui::loader::load_assets_file;
use modtool_gui::texts::GameTexts;

fn synthetic_catalog() -> (tempfile::TempDir, modtool_gui::loader::LoadedCatalog) {
    let dir = tempfile::tempdir().expect("tempdir");
    let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<AssetList><Assets>
<Asset><Template>FactoryBuilding</Template><Values><Standard><GUID>100</GUID><Name>Nested Factory</Name></Standard><FactoryBase><FactoryOutputs><Item><Product>555</Product></Item></FactoryOutputs><FactoryInputs><Item><Product>777</Product></Item></FactoryInputs></FactoryBase></Values></Asset>
<Asset><Template>FactoryBuilding</Template><Values><Standard><GUID>101</GUID><Name>Second Factory</Name></Standard><FactoryBase><FactoryOutputs><Item><Product>555</Product></Item><Item><Product>556</Product></Item></FactoryOutputs><FactoryInputs><Item><Product>777</Product></Item></FactoryInputs></FactoryBase></Values></Asset>
<Asset><Template>PublicServiceBuilding</Template><Values><Standard><GUID>102</GUID><Name>Market</Name></Standard><PublicServiceOutputs><Item><Product>555</Product></Item></PublicServiceOutputs></Values></Asset>
<Asset><Template>FactoryBuilding</Template><Values><Standard><GUID>103</GUID><Name>Flat Outputs</Name></Standard><FactoryOutputs><Item><Product>555</Product></Item></FactoryOutputs></Values></Asset>
<Asset><Template>Product</Template><Values><Standard><GUID>555</GUID><Name>Hops</Name></Standard></Values></Asset>
</Assets></AssetList>
"#;
    let path = dir.path().join("assets.xml");
    fs::write(&path, xml).expect("write assets");
    let loaded = load_assets_file(&path, &mut |_| {}).expect("catalog loads");
    (dir, loaded)
}

#[test]
fn show_producer_and_consumers_match_watchdog_queries() {
    let (_dir, loaded) = synthetic_catalog();
    // Non-abstract producers: nested FactoryBase/FactoryOutputs and flat
    // FactoryOutputs both match; the product asset itself does not.
    assert_eq!(
        show_producer(&loaded, "555", false),
        vec!["100", "101", "103"]
    );
    assert_eq!(show_consumers(&loaded, "777"), vec!["100", "101"]);
    // Abstract producers use PublicServiceOutputs subtree matching.
    assert_eq!(show_producer(&loaded, "555", true), vec!["102"]);
    // Product 556 is only produced by asset 101.
    assert_eq!(show_producer(&loaded, "556", false), vec!["101"]);
    // Unknown / empty GUIDs return no matches.
    assert!(show_producer(&loaded, "999999", false).is_empty());
    assert!(show_producer(&loaded, "", false).is_empty());
    assert!(show_consumers(&loaded, "555").is_empty());
    assert!(show_consumers(&loaded, "  ").is_empty());
}

#[test]
fn generic_descendant_queries() {
    let (_dir, loaded) = synthetic_catalog();
    assert_eq!(
        assets_with_descendant_path(&loaded, "FactoryOutputs", &["*", "Product"], "555"),
        vec!["100", "101", "103"]
    );
    assert_eq!(
        assets_with_descendant_path(&loaded, "FactoryInputs", &["*", "Product"], "777"),
        vec!["100", "101"]
    );
    assert_eq!(
        assets_with_descendant_value(&loaded, "PublicServiceOutputs", "555"),
        vec!["102"]
    );
    assert!(
        assets_with_descendant_path(&loaded, "FactoryOutputs", &["*", "Product"], "").is_empty()
    );
    assert!(assets_with_descendant_value(&loaded, "", "555").is_empty());
}

fn related_catalog() -> (tempfile::TempDir, modtool_gui::loader::LoadedCatalog) {
    let dir = tempfile::tempdir().expect("tempdir");
    let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<AssetList><Assets>
<Asset><Template>ItemEffectTargetPool</Template><Values><Standard><GUID>900100</GUID><Name>Boost</Name></Standard><ItemEffectTargetPool><EffectTargetGUIDs><Item><GUID>10000</GUID></Item><Item><GUID>10001</GUID></Item></EffectTargetGUIDs></ItemEffectTargetPool></Values></Asset>
<Asset><Template>ItemEffectTargetPool</Template><Values><Standard><GUID>900200</GUID><Name>Boost2</Name></Standard><ItemEffectTargetPool><EffectTargetGUIDs><Item><GUID>10000</GUID></Item></EffectTargetGUIDs></ItemEffectTargetPool></Values></Asset>
<Asset><Template>ItemEffectTargetPool</Template><Values><Standard><GUID>900300</GUID><Name>Other</Name></Standard><ItemEffectTargetPool><EffectTargetGUIDs><Item><GUID>88888</GUID></Item></EffectTargetGUIDs></ItemEffectTargetPool></Values></Asset>
<Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>2003</GUID><Name>Item Three</Name></Standard><ItemEffect><EffectTargets><Item><GUID>10000</GUID></Item></EffectTargets></ItemEffect></Values></Asset>
<Asset><Template>TownhallItem</Template><Values><Standard><GUID>2004</GUID><Name>Item Four</Name></Standard><ItemEffect><EffectTargets><Item><GUID>900100</GUID></Item></EffectTargets></ItemEffect></Values></Asset>
<Asset><Template>CultureItem</Template><Values><Standard><GUID>2005</GUID><Name>Item Five</Name></Standard><ItemEffect><EffectTargets><Item><GUID>777</GUID></Item></EffectTargets></ItemEffect></Values></Asset>
<Asset><Template>Product</Template><Values><Standard><GUID>2006</GUID><Name>Not An Item</Name></Standard><ItemEffect><EffectTargets><Item><GUID>10000</GUID></Item></EffectTargets></ItemEffect></Values></Asset>
<Asset><Template>QuestItem</Template><Values><Standard><GUID>2007</GUID><Name>Item Seven</Name></Standard><ItemEffect><EffectTargets><Item><GUID>777</GUID></Item><Item><GUID>10000</GUID></Item></EffectTargets></ItemEffect></Values></Asset>
<Asset><Template>ShipSpecialist</Template><Values><Standard><GUID>2008</GUID><Name>Item Eight</Name></Standard><ItemEffect><EffectTargets><Item><GUID>900200</GUID></Item><Item><GUID>10000</GUID></Item></EffectTargets></ItemEffect></Values></Asset>
<Asset><Template>VehicleItem</Template><Values><Standard><GUID>2009</GUID><Name>Item Nine</Name></Standard><ItemEffect><EffectTargets><Item><GUID>10001</GUID></Item></EffectTargets></ItemEffect></Values></Asset>
</Assets></AssetList>
"#;
    let path = dir.path().join("assets.xml");
    fs::write(&path, xml).expect("write assets");
    let loaded = load_assets_file(&path, &mut |_| {}).expect("catalog loads");
    (dir, loaded)
}

fn synthetic_texts(pairs: &[(&str, &str)]) -> (tempfile::TempDir, GameTexts) {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("texts_test.xml");
    let mut xml = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?><TextExport><Texts>");
    for (guid, text) in pairs {
        xml.push_str(&format!(
            "<Text><GUID>{guid}</GUID><Text>{text}</Text></Text>"
        ));
    }
    xml.push_str("</Texts></TextExport>");
    fs::write(&path, xml).expect("write texts");
    let texts = GameTexts::load(&path).expect("load synthetic texts");
    (dir, texts)
}

#[test]
fn find_related_items_matches_watchdog_direct_and_indirect_rules() {
    let (_dir, loaded) = related_catalog();
    let targets = vec!["10000".to_owned()];
    let report = find_related_items(&loaded, &targets);
    // Effect lists targeting 10000 (900100 and 900200), not 900300.
    assert_eq!(report.effect_lists, vec!["900100", "900200"]);
    // 2003 direct; 2004 indirect via effect list 900100; 2007 direct on its
    // second target GUID; 2009 targets 10001 only (not a requested target).
    // 2008 lists effect 900200 first, so it classifies as indirect and stops
    // (WatchDog's first-match loop order; the later direct 10000 is ignored).
    // 2005 targets nothing related and the Product 2006 is not an item.
    assert_eq!(report.direct, vec!["2003", "2007"]);
    assert_eq!(report.indirect, vec!["2004", "2008"]);
    assert_eq!(report.merged_guids(), vec!["2003", "2007", "2004", "2008"]);
    assert!(!report.is_empty());

    // A second target (10001) matches effect list 900100 only; 2009 directly
    // targets 10001 and 2004 still targets the matched effect list 900100.
    let report = find_related_items(&loaded, &["10001".to_owned()]);
    assert_eq!(report.effect_lists, vec!["900100"]);
    assert_eq!(report.direct, vec!["2009"]);
    assert_eq!(report.indirect, vec!["2004"]);

    // Unknown/empty targets: nothing matched, no effect-list scan.
    assert!(find_related_items(&loaded, &[]).is_empty());
    assert!(find_related_items(&loaded, &[" ".to_owned()]).is_empty());
    assert!(find_related_items(&loaded, &["424242".to_owned()]).is_empty());

    // Filename format matches WatchDog `match_filename`: TEXTFORID name,
    // fixed "name" fallback for untranslated GUIDs.
    let (_texts_dir, texts) = synthetic_texts(&[("2003", "Item Three"), ("2004", "Item Four")]);
    let report = find_related_items(&loaded, &targets);
    assert_eq!(
        report.direct_filenames(&texts),
        vec!["2003 [Item Three].xml", "2007 [name].xml"]
    );
    assert_eq!(
        report.indirect_filenames(&texts),
        vec!["2004 [Item Four].xml", "2008 [name].xml"]
    );
    assert_eq!(related_item_filename(" 42 ", &texts), "42 [name].xml");
    let (_empty_dir, empty_texts) = synthetic_texts(&[("77", "  ")]);
    assert_eq!(related_item_filename("77", &empty_texts), "77 [name].xml");
    assert_eq!(
        related_item_filename("2003", &empty_texts),
        "2003 [name].xml"
    );
}
