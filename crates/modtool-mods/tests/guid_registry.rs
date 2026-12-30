use std::fs;
use std::path::Path;

use modtool_anno::catalog::build_catalog;
use modtool_mods::{
    Guid, GuidCollectError, GuidError, GuidRegistry, LEGACY_RESERVED_GUIDS, ModOpsDocument,
    validate_mod_relative_path,
};
use tempfile::tempdir;

fn write(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, content).unwrap();
}

fn catalog_xml(guids: &[&str]) -> String {
    let mut xml = String::from("<AssetList><Groups><Group><Assets>");
    for (index, guid) in guids.iter().enumerate() {
        xml.push_str(&format!(
            "<Asset><Template>Product</Template><Values><Standard><GUID>{guid}</GUID><Name>P{index}</Name></Standard></Values></Asset>"
        ));
    }
    xml.push_str("</Assets></Group></Groups></AssetList>");
    xml
}

#[test]
fn collects_catalog_guids_and_allocates_around_them() {
    let catalog =
        build_catalog(catalog_xml(&["1400000000", "1400000002", "999272"]).as_bytes()).unwrap();
    let mut registry = GuidRegistry::new();
    assert_eq!(registry.collect_catalog(&catalog), 3);
    assert_eq!(registry.len(), 3);
    assert!(registry.contains(Guid::new(1_400_000_000)));
    assert!(registry.contains(Guid::new(999_272)));
    // 1400000000 is taken, 1400000001 is the first free ID.
    assert_eq!(registry.allocate().unwrap(), Guid::new(1_400_000_001));
    assert_eq!(registry.allocate().unwrap(), Guid::new(1_400_000_003));

    // Collecting the same catalogue again does not duplicate entries.
    assert_eq!(registry.collect_catalog(&catalog), 0);
    assert_eq!(registry.len(), 5);

    // Duplicate GUIDs inside a catalogue become witness collisions, not new IDs.
    let duplicate = build_catalog(catalog_xml(&["10", "10"]).as_bytes()).unwrap();
    let mut dup_registry = GuidRegistry::new();
    assert_eq!(dup_registry.collect_catalog(&duplicate), 1);
    let collisions = dup_registry.collisions();
    assert_eq!(collisions.len(), 1);
    assert_eq!(collisions[0].guid, Guid::new(10));
    assert_eq!(collisions[0].sources.len(), 2);
    assert!(
        collisions[0]
            .sources
            .iter()
            .all(|source| source.starts_with("catalog#"))
    );
}

#[test]
fn collects_guids_from_modops_documents_files_and_folders() {
    let xml = "<ModOps>\
        <ModOp GUID=\"1400000000\" Type=\"Replace\" Path=\"/\"><Asset><Values><Standard><GUID>1400000001</GUID><Name>N</Name><InfoDescription>1400000002</InfoDescription></Standard><Text><GUID>1400000002</GUID><Text>Hello</Text></Text></Values></Asset></ModOp>\
        <ModOp GUID=\"120055\" Type=\"add\" Path=\"/Values/List\"><Item><Product>1400000001</Product></Item></ModOp>\
        </ModOps>";
    let document = ModOpsDocument::parse(xml).unwrap();
    let mut registry = GuidRegistry::new();
    // ModOp/@GUID values and every <GUID> element value are collected;
    // plain numeric references (e.g. <Product>, InfoDescription) are not.
    assert_eq!(
        document.referenced_guids(),
        &[
            Guid::new(1_400_000_000),
            Guid::new(1_400_000_001),
            Guid::new(1_400_000_002),
            Guid::new(120_055)
        ]
    );
    assert_eq!(registry.collect_modops(&document, "inline"), 4);
    assert_eq!(registry.len(), 4);
    assert_eq!(registry.allocate().unwrap(), Guid::new(1_400_000_003));

    // File and folder collection.
    let temp = tempdir().unwrap();
    let assets = temp
        .path()
        .join("mods/MyMod/data/config/export/main/asset/assets.xml");
    write(
        &assets,
        "<?xml version=\"1.0\"?>\n<ModOps>\n  <ModOp GUID=\"1400000010\" Type=\"Replace\" Path=\"/\"><Asset><Values><Standard><GUID>1400000010</GUID><Name>A</Name></Standard></Values></Asset></ModOp>\n</ModOps>\n",
    );
    let mut file_registry = GuidRegistry::new();
    assert_eq!(file_registry.collect_mod_file(&assets).unwrap(), 1);
    assert!(file_registry.contains(Guid::new(1_400_000_010)));
    let mut folder_registry = GuidRegistry::new();
    assert_eq!(
        folder_registry
            .collect_mod_folder(&temp.path().join("mods/MyMod"))
            .unwrap(),
        1
    );
    assert!(folder_registry.contains(Guid::new(1_400_000_010)));
    let witnesses: Vec<_> = folder_registry
        .witnesses(Guid::new(1_400_000_010))
        .collect();
    assert_eq!(witnesses.len(), 1);
    assert!(witnesses[0].ends_with("assets.xml"));

    let missing = temp.path().join("mods/EmptyMod");
    fs::create_dir_all(&missing).unwrap();
    let error = folder_registry.collect_mod_folder(&missing).unwrap_err();
    assert!(
        matches!(error, GuidCollectError::MissingAssetsXml(ref path) if path.ends_with("assets.xml")),
        "{error:?}"
    );

    // Collecting two mods that reference the same GUID records a collision.
    let assets2 = temp
        .path()
        .join("mods/OtherMod/data/config/export/main/asset/assets.xml");
    write(
        &assets2,
        "<ModOps><ModOp GUID=\"1400000010\" Type=\"add\" Path=\"/Values/List\"/></ModOps>",
    );
    let mut both = GuidRegistry::new();
    both.collect_mod_folder(&temp.path().join("mods/MyMod"))
        .unwrap();
    both.collect_mod_folder(&temp.path().join("mods/OtherMod"))
        .unwrap();
    let collisions = both.collisions();
    assert_eq!(collisions.len(), 1);
    assert_eq!(collisions[0].guid, Guid::new(1_400_000_010));
    assert_eq!(collisions[0].sources.len(), 2);
}

#[test]
fn collects_catalog_files_and_reports_errors() {
    let temp = tempdir().unwrap();
    let catalog_path = temp.path().join("assets.xml");
    write(&catalog_path, &catalog_xml(&["1400000100", "1400000102"]));
    let mut registry = GuidRegistry::with_base(1_400_000_100);
    assert_eq!(registry.collect_catalog_file(&catalog_path).unwrap(), 2);
    assert_eq!(registry.allocate().unwrap(), Guid::new(1_400_000_101));

    let error = registry
        .collect_catalog_file(&temp.path().join("missing.xml"))
        .unwrap_err();
    assert!(matches!(error, GuidCollectError::Io { .. }), "{error:?}");

    let bad = temp.path().join("bad.xml");
    write(&bad, "<!DOCTYPE AssetList [<!ENTITY x \"y\">]><AssetList/>");
    let error = registry.collect_catalog_file(&bad).unwrap_err();
    assert!(matches!(error, GuidCollectError::Catalog(_)), "{error:?}");

    // A DTD/entity declaration is a fatal parse error, not a silent skip.
    let dtd_mod = temp.path().join("dtd_mod.xml");
    write(
        &dtd_mod,
        "<!DOCTYPE ModOps [<!ENTITY x \"y\">]><ModOps><ModOp GUID=\"1\" Type=\"add\" Path=\"/\"/></ModOps>",
    );
    let error = registry.collect_mod_file(&dtd_mod).unwrap_err();
    assert!(matches!(error, GuidCollectError::ModOps(_)), "{error:?}");
}

#[test]
fn legacy_reservations_mirror_getusedguids() {
    let mut registry = GuidRegistry::with_legacy_reservations();
    assert_eq!(registry.len(), LEGACY_RESERVED_GUIDS.len());
    assert_eq!(registry.len(), 19);
    for &value in LEGACY_RESERVED_GUIDS {
        assert!(registry.contains(Guid::new(value)));
        assert_eq!(
            registry.witnesses(Guid::new(value)).collect::<Vec<_>>(),
            vec!["legacy-builtin"]
        );
    }
    // None of the reservations are near the base, so the default allocation
    // starts at 1,400,000,000.
    assert_eq!(registry.allocate().unwrap(), Guid::new(1_400_000_000));
    assert_eq!(registry.allocate().unwrap(), Guid::new(1_400_000_001));
}

#[test]
fn registry_insert_str_and_allocator_from_custom_start() {
    let mut registry = GuidRegistry::new();
    assert_eq!(
        registry.insert_str("1400000005", "manual").unwrap(),
        Guid::new(1_400_000_005)
    );
    assert_eq!(
        registry.insert_str("01400000005", "manual"),
        Err(GuidError::Invalid("01400000005".to_owned()))
    );
    assert_eq!(registry.len(), 1);
    // allocate_from honours the legacy GETFREEGUID($NEWGUID) start argument.
    assert_eq!(
        registry
            .allocate_from(Guid::new(1_400_000_005), "manual-start")
            .unwrap(),
        Guid::new(1_400_000_006)
    );
    assert_eq!(registry.allocate().unwrap(), Guid::new(1_400_000_000));
    // Starts below the base are clamped to the base.
    assert_eq!(
        registry.allocate_from(Guid::new(5), "clamped").unwrap(),
        Guid::new(1_400_000_001)
    );
    assert_eq!(
        registry.guids().collect::<Vec<_>>(),
        vec![
            Guid::new(1_400_000_000),
            Guid::new(1_400_000_001),
            Guid::new(1_400_000_005),
            Guid::new(1_400_000_006),
        ]
    );
}

#[test]
fn mod_relative_path_helper_rejects_traversal() {
    assert!(validate_mod_relative_path("data/config/gui/texts_en.xml").is_ok());
    for raw in [
        "",
        "../evil.xml",
        "..\\evil.xml",
        "a/../../b.xml",
        "/absolute/path",
        "C:\\Windows\\system.ini",
        "data/CON",
        "data/name.",
        "data/name ",
        "data/file.txt:stream",
    ] {
        assert!(
            validate_mod_relative_path(raw).is_err(),
            "{raw:?} should be rejected"
        );
    }
}
