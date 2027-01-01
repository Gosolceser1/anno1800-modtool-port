use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use modtool_anno::catalog::{
    AssetFamily, AssetQuery, CATALOG_SCHEMA_VERSION, build_catalog, family_for_template,
};
use modtool_anno::splitter::{SplitOptions, split_bytes};
use modtool_core::asset_xml::Document;
use tempfile::tempdir;

#[test]
fn catalog_indexes_real_retail_assets_xml() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/retail-sample2/data/config/export/main/asset/assets.xml");
    if !path.is_file() {
        eprintln!("skipping real assets.xml catalog test: sample not present");
        return;
    }
    let bytes = fs::read(&path).unwrap();
    let catalog = build_catalog(&bytes).unwrap();
    assert_eq!(catalog.schema_version, CATALOG_SCHEMA_VERSION);
    assert_eq!(catalog.schema_version, 2);
    // <Asset> is also the name of scalar GUID references; only definitions
    // under <Assets> belong in the catalog (51,260 raw elements - 2,394 refs).
    assert_eq!(catalog.asset_count, 48_866);
    assert_eq!(catalog.assets.len(), 48_866);
    assert!(catalog.assets.iter().all(|asset| !asset.guid.is_empty()));
    assert_eq!(catalog.template_counts.get("Text"), Some(&11_147));
    assert_eq!(catalog.template_counts.get("Achievement"), Some(&2));
    assert!(catalog.duplicate_guids.is_empty());
    let text = catalog.find_guids("999272").next().unwrap();
    assert_eq!(text.template, "Text");
    assert_eq!(text.name, "OnlineText");
    let base = catalog.find_guids("101254").next().unwrap();
    assert!(base.template.is_empty());
    assert_eq!(base.base_asset_guid.as_deref(), Some("1010343"));
    assert_eq!(base.effective_template, "ResidenceBuilding7");
    assert_eq!(
        catalog
            .find_guids("1010343")
            .next()
            .unwrap()
            .effective_template,
        "ResidenceBuilding7"
    );
    assert_eq!(
        catalog.find_guids("1010343").next().unwrap().template,
        "ResidenceBuilding7"
    );
    // 265 BaseAssetGUID-only definitions inherit their template; every chain
    // resolves against the retail catalog.
    assert_eq!(catalog.inherited_template_count, 265);
    assert_eq!(catalog.unresolved_template_count, 0);
    assert_eq!(catalog.effective_template_counts.len(), 393);
    assert_eq!(
        catalog.effective_template_counts.get("ResidenceBuilding7"),
        Some(&7)
    );
    assert_eq!(
        catalog.effective_template_counts.get("TradeShip"),
        Some(&69)
    );
    assert_eq!(catalog.effective_template_counts.get("WarShip"), Some(&93));
    assert_eq!(
        catalog.by_effective_template("ResidenceBuilding7").count(),
        7
    );
    assert_eq!(catalog.by_template("TradeShip").count(), 42);

    // Coarse editor families classify both declared and inherited templates.
    assert_eq!(family_for_template("Product"), AssetFamily::Product);
    assert_eq!(
        family_for_template("Product_Ammunition"),
        AssetFamily::Product
    );
    assert_eq!(family_for_template("FarmBuilding"), AssetFamily::Farm);
    assert_eq!(family_for_template("Farmfield"), AssetFamily::Farm);
    assert_eq!(
        family_for_template("HeavyFactoryBuilding"),
        AssetFamily::Factory
    );
    assert_eq!(
        family_for_template("PublicServiceBuilding"),
        AssetFamily::PublicBuilding
    );
    assert_eq!(family_for_template("WarShip"), AssetFamily::Ship);
    assert_eq!(family_for_template("GuildhouseItem"), AssetFamily::Item);
    assert_eq!(family_for_template("Text"), AssetFamily::Other);
    // Recovered res/templateGroups.xml members.
    assert_eq!(
        family_for_template("FactoryBuilding7_Arctic"),
        AssetFamily::Factory
    );
    assert_eq!(family_for_template("FreeAreaBuilding"), AssetFamily::Farm);
    assert_eq!(
        family_for_template("PublicServiceBuildingWithBus"),
        AssetFamily::PublicBuilding
    );
    assert_eq!(
        family_for_template("HarborOffice"),
        AssetFamily::PublicBuilding
    );
    assert_eq!(family_for_template("ShipSpecialist"), AssetFamily::Item);
    assert_eq!(family_for_template("AirShip"), AssetFamily::Ship);
    assert_eq!(family_for_template("DivingBellShip"), AssetFamily::Ship);
    let base_family = family_for_template(&base.effective_template);
    assert_eq!(base_family, AssetFamily::Other);

    // Query helpers used by the CLI and GUI.
    let by_guid = catalog.query(&AssetQuery {
        guid: Some("101254".to_string()),
        ..AssetQuery::default()
    });
    assert_eq!(by_guid.len(), 1);
    assert_eq!(by_guid[0].family(), AssetFamily::Other);
    let residences = catalog.query(&AssetQuery {
        effective_template: Some("ResidenceBuilding7".to_string()),
        ..AssetQuery::default()
    });
    assert_eq!(residences.len(), 7);
    assert_eq!(
        catalog
            .query(&AssetQuery {
                family: Some(AssetFamily::Product),
                ..AssetQuery::default()
            })
            .len(),
        106
    );
    let search = catalog.query(&AssetQuery {
        search: Some("residence_colony01".to_string()),
        ..AssetQuery::default()
    });
    assert!(search.iter().any(|asset| asset.guid == "101254"));
    let limited = catalog.query(&AssetQuery {
        family: Some(AssetFamily::Product),
        limit: Some(3),
        ..AssetQuery::default()
    });
    assert_eq!(limited.len(), 3);
    let family: AssetFamily = "public_building".parse().unwrap();
    assert_eq!(family, AssetFamily::PublicBuilding);
    assert_eq!(family.to_string(), "public_building");
    assert!("nonsense".parse::<AssetFamily>().is_err());
}

#[test]
fn catalog_indexes_the_current_live_assets_xml() {
    // Prefer the archive-order-resolved live extraction; fall back to the
    // per-archive extraction made while validating the resolver.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let candidates = [
        root.join("target/retail-live/data/config/export/main/asset/assets.xml"),
        root.join("target/retail-current/data33/data/config/export/main/asset/assets.xml"),
    ];
    let Some(path) = candidates.iter().find(|path| path.is_file()) else {
        eprintln!("skipping live assets.xml catalog test: live extraction not present");
        return;
    };
    let bytes = fs::read(path).unwrap();
    assert_eq!(bytes.len(), 289_292_488);
    let catalog = build_catalog(&bytes).unwrap();
    // These counts match the reference docs for the current install:
    // 96,102 asset definitions, 104,190 raw <Asset> tags (the rest are scalar
    // references), 556 BaseAssetGUID-inherited definitions, 0 duplicates.
    assert_eq!(catalog.asset_count, 96_102);
    assert_eq!(catalog.template_counts.len(), 646);
    assert_eq!(catalog.effective_template_counts.len(), 645);
    assert_eq!(catalog.inherited_template_count, 556);
    assert_eq!(catalog.unresolved_template_count, 0);
    assert!(catalog.duplicate_guids.is_empty());
    assert_eq!(catalog.template_counts.get("Text"), Some(&26_843));
    assert_eq!(
        catalog.effective_template_counts.get("Audio"),
        Some(&22_600)
    );
    assert_eq!(catalog.effective_template_counts.get("Product"), Some(&280));
    assert_eq!(
        catalog.effective_template_counts.get("FreeAreaBuilding"),
        Some(&6)
    );
    assert_eq!(
        catalog.effective_template_counts.get("TradeShip"),
        Some(&128)
    );
    let free_area = catalog
        .by_effective_template("FreeAreaBuilding")
        .next()
        .unwrap();
    assert_eq!(free_area.family(), AssetFamily::Farm);
}

#[test]
fn catalog_handles_synthetic_schema_and_duplicates() {
    let xml = br#"<AssetList><Groups><Group><Assets>
      <Asset><Template>Product</Template><Values><Standard><GUID>10</GUID><Name>A</Name></Standard></Values></Asset>
      <Asset><Template>Product</Template><Values><Standard><GUID>10</GUID><Name>B</Name></Standard></Values></Asset>
      <Asset><Values><Standard><GUID>20</GUID><Name>C</Name></Standard></Values></Asset>
    </Assets></Group></Groups></AssetList>"#;
    let catalog = build_catalog(xml).unwrap();
    assert_eq!(catalog.asset_count, 3);
    assert_eq!(catalog.template_counts.get("Product"), Some(&2));
    assert_eq!(catalog.duplicate_guids, vec!["10".to_string()]);
    assert_eq!(catalog.by_template("Product").count(), 2);
}

#[test]
fn catalog_resolves_multihop_chains_and_reports_cycles_and_missing_bases() {
    let xml = br#"<AssetList><Groups><Group><Assets>
      <Asset><Template>Product</Template><Values><Standard><GUID>1</GUID><Name>Root</Name></Standard></Values></Asset>
      <Asset><BaseAssetGUID>1</BaseAssetGUID><Values><Standard><GUID>2</GUID><Name>Child</Name></Standard></Values></Asset>
      <Asset><BaseAssetGUID>2</BaseAssetGUID><Values><Standard><GUID>3</GUID><Name>Grandchild</Name></Standard></Values></Asset>
      <Asset><BaseAssetGUID>999</BaseAssetGUID><Values><Standard><GUID>4</GUID><Name>Orphan</Name></Standard></Values></Asset>
      <Asset><BaseAssetGUID>6</BaseAssetGUID><Values><Standard><GUID>5</GUID><Name>CycleA</Name></Standard></Values></Asset>
      <Asset><BaseAssetGUID>5</BaseAssetGUID><Values><Standard><GUID>6</GUID><Name>CycleB</Name></Standard></Values></Asset>
    </Assets></Group></Groups></AssetList>"#;
    let catalog = build_catalog(xml).unwrap();
    assert_eq!(catalog.asset_count, 6);
    assert_eq!(
        catalog.find_guids("1").next().unwrap().effective_template,
        "Product"
    );
    assert_eq!(
        catalog.find_guids("2").next().unwrap().effective_template,
        "Product"
    );
    assert_eq!(
        catalog.find_guids("3").next().unwrap().effective_template,
        "Product"
    );
    assert!(
        catalog
            .find_guids("4")
            .next()
            .unwrap()
            .effective_template
            .is_empty()
    );
    assert!(
        catalog
            .find_guids("5")
            .next()
            .unwrap()
            .effective_template
            .is_empty()
    );
    assert!(
        catalog
            .find_guids("6")
            .next()
            .unwrap()
            .effective_template
            .is_empty()
    );
    // Every empty effective template is counted as unresolved, including
    // orphaned and cyclic chains.
    assert_eq!(catalog.inherited_template_count, 2);
    assert_eq!(catalog.unresolved_template_count, 3);
    assert_eq!(catalog.effective_template_counts.get("Product"), Some(&3));
    assert_eq!(catalog.effective_template_counts.get(""), Some(&3));
    assert_eq!(catalog.by_effective_template("Product").count(), 3);
}

#[test]
fn splitter_writes_modtool_style_files_and_sanitizes_names() {
    let xml = br#"<AssetList><Groups><Group><Assets>
      <Asset><Template>Achievement</Template><Values><Standard><GUID>400002</GUID><Name>Winter: Is Coming?</Name></Standard><Data><Text>A &amp; B</Text><Empty /></Data></Values></Asset>
      <Asset><Template>Product</Template><Values><Standard><GUID>10</GUID><Name>Product</Name></Standard></Values></Asset>
      <Asset><BaseAssetGUID>10</BaseAssetGUID><Values><Standard><GUID>11</GUID><Name>Derived</Name></Standard></Values></Asset>
    </Assets></Group></Groups></AssetList>"#;
    let temp = tempdir().unwrap();
    let selected = SplitOptions {
        templates: BTreeSet::from(["Achievement".to_string()]),
        ..SplitOptions::default()
    };
    let summary = split_bytes(xml, temp.path(), &selected).unwrap();
    assert_eq!(summary.asset_count, 3);
    assert_eq!(summary.matched_assets, 1);
    assert_eq!(summary.written_files, 1);
    assert_eq!(summary.skipped_missing_guid, 0);
    let entries: Vec<_> = fs::read_dir(temp.path()).unwrap().collect();
    assert_eq!(entries.len(), 1);
    let file = entries[0].as_ref().unwrap().path();
    assert_eq!(
        file.file_name().unwrap().to_str().unwrap(),
        "400002 [Winter_ Is Coming_].xml"
    );
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.starts_with("<ModOps><ModOp GUID=\"400002\" Type=\"replace\" Path=\"/\"><Asset>"));
    let document = Document::parse(&text).unwrap();
    let root = document.root_element().unwrap();
    assert_eq!(document.name(root), Some("ModOps"));
    assert_eq!(document.descendants_named(root, "Asset").count(), 1);
    let asset = document.descendants_named(root, "Asset").next().unwrap();
    assert_eq!(
        document
            .path_text(asset, &["Values", "Data", "Text"])
            .as_deref(),
        Some("A & B")
    );
    assert_eq!(
        document
            .path_text(asset, &["Values", "Standard", "Name"])
            .as_deref(),
        Some("Winter: Is Coming?")
    );

    let all_dir = temp.path().join("all");
    let all = SplitOptions {
        by_template: true,
        ..SplitOptions::default()
    };
    let summary = split_bytes(xml, &all_dir, &all).unwrap();
    assert_eq!(summary.matched_assets, 3);
    assert_eq!(summary.written_files, 3);
    assert!(all_dir.join("Achievement").is_dir());
    assert!(all_dir.join("Product").is_dir());
    // Derived assets are classified under the inherited template, not Unknown.
    assert!(all_dir.join("Product").join("11 [Derived].xml").is_file());
    assert!(!all_dir.join("Unknown").exists());
    // A --template filter also matches assets that inherit the template.
    let product_dir = temp.path().join("product");
    let products = SplitOptions {
        templates: BTreeSet::from(["Product".to_string()]),
        by_template: true,
        ..SplitOptions::default()
    };
    let summary = split_bytes(xml, &product_dir, &products).unwrap();
    assert_eq!(summary.matched_assets, 2);
    assert_eq!(summary.written_files, 2);
    assert!(
        product_dir
            .join("Product")
            .join("10 [Product].xml")
            .is_file()
    );
    assert!(
        product_dir
            .join("Product")
            .join("11 [Derived].xml")
            .is_file()
    );

    // Exact GUID selection also works for inherited assets.
    let guid_dir = temp.path().join("guid");
    let by_guid = SplitOptions {
        guids: BTreeSet::from(["11".to_string()]),
        by_template: true,
        ..SplitOptions::default()
    };
    let summary = split_bytes(xml, &guid_dir, &by_guid).unwrap();
    assert_eq!(summary.matched_assets, 1);
    assert_eq!(summary.written_files, 1);
    assert!(guid_dir.join("Product").join("11 [Derived].xml").is_file());
}
