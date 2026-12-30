//! English tests for the AutoIt GUID-manager backend port.

use std::fs;
use std::path::Path;

use modtool_features::guid::{
    ASSETS_XML_RELATIVE, CACHE_FILE_NAME, FixScope, GUID_MIN, GuidCache, GuidField,
    GuidManagerError, LANGUAGE_TEXT_FILES, PARTICIPANTS, Region, ReleaseRoots, UsedGuidsSource,
    add_guids_from_texts_file, add_used_guid, change_mod_guid, convert_guid, default_workforce_catalog,
    fix_double_guids, guid_check, is_free_guid, is_sep_mod, load_used_guids, read_xml_list_guids,
    mod_guids, release_unused_guids, resolve_mod_folder, scan_double_guids,
    valid_guid,
};
use modtool_mods::guid::{DEFAULT_BASE_GUID, Guid, GuidRegistry, LEGACY_RESERVED_GUIDS};

const BASE: u32 = DEFAULT_BASE_GUID;
const ASSETS: &str = ASSETS_XML_RELATIVE;

fn write(path: &Path, content: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn mod_assets(mod_root: &Path, entries: &[(u32, u32)]) {
    let mut xml = String::from("<Assets>\n");
    for (guid, info) in entries {
        xml.push_str(&format!(
            "  <Asset>\n    <Template>Product</Template>\n    <Values>\n      <Standard>\n        <GUID>{guid}</GUID>\n        <InfoDescription>{info}</InfoDescription>\n      </Standard>\n    </Values>\n  </Asset>\n"
        ));
    }
    xml.push_str("</Assets>\n");
    write(&mod_root.join(ASSETS), &xml);
}

fn texts(mod_root: &Path, name: &str, guids: &[u32]) {
    let mut xml = String::from("<TextExport><Texts>\n");
    for guid in guids {
        xml.push_str(&format!(
            "  <Text><GUID>{guid}</GUID><Text>Name {guid}</Text></Text>\n"
        ));
    }
    xml.push_str("</Texts></TextExport>\n");
    write(&mod_root.join("data/config/gui").join(name), &xml);
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

#[test]
fn valid_and_free_guid_semantics() {
    assert_eq!(valid_guid("1400000001"), "1400000001");
    assert_eq!(valid_guid(" 001400000001 "), "1400000001");
    assert_eq!(valid_guid("15000000"), "1400000000");
    assert_eq!(valid_guid("2147483646"), "2147483646");
    assert_eq!(valid_guid("2147483647"), "1400000000");
    assert_eq!(valid_guid("-3"), "1400000000");

    let mut registry = GuidRegistry::new();
    assert_eq!(registry.base(), BASE);
    assert!(is_free_guid(BASE, &registry), "base GUID is free");
    assert!(
        !is_free_guid(BASE - 1, &registry),
        "below base is not a mod GUID"
    );
    assert!(add_used_guid(BASE, &mut registry));
    assert!(!add_used_guid(BASE, &mut registry));
    assert!(!is_free_guid(BASE, &registry));
    assert!(!add_used_guid(BASE - 1, &mut registry));
    assert_eq!(registry.len(), 1);
    assert_eq!(registry.allocate().unwrap().value(), BASE + 1);

    // A custom base is honoured consistently by both helpers.
    let mut custom = GuidRegistry::with_base(1_500_000_000);
    assert!(!add_used_guid(1_450_000_000, &mut custom));
    assert!(add_used_guid(1_500_000_000, &mut custom));
    assert!(!is_free_guid(1_500_000_000, &custom));
    assert!(
        !is_free_guid(1_450_000_000, &custom),
        "below the configured base is never a free mod GUID"
    );
}

#[test]
fn convert_guid_matches_region_rules() {
    let catalog = default_workforce_catalog();
    // In-region workforce GUID is kept.
    let kept = convert_guid("1010052", "Moderate", &catalog);
    assert_eq!(kept.guid, "1010052");
    assert!(!kept.converted);
    assert_eq!(kept.selected_participant, None);

    // Out-of-region workforce GUID becomes the region default participant.
    let converted = convert_guid("1010052", "Arctic", &catalog);
    assert_eq!(converted.guid, "112653");
    assert!(converted.converted);
    assert_eq!(converted.selected_participant, Some(7));
    assert_eq!(Region::Arctic.workforce()[0], 112_653);

    let converted = convert_guid("112653", "Colony01", &catalog);
    assert_eq!(converted.guid, "1010366");
    assert_eq!(converted.selected_participant, Some(5));
    let converted = convert_guid("114340", "Moderate", &catalog);
    assert_eq!(converted.guid, "1010052");
    assert_eq!(converted.selected_participant, Some(0));
    let converted = convert_guid("1010366", "Africa", &catalog);
    assert_eq!(converted.guid, "114340");
    assert_eq!(converted.selected_participant, Some(9));

    // Multi-region assets clear the field.
    let cleared = convert_guid("1010052", "Moderate;Colony01", &catalog);
    assert_eq!(cleared.guid, "");
    assert!(!cleared.converted);

    // Non-workforce GUIDs, unknown regions and blanks pass through.
    assert_eq!(
        convert_guid("15000000", "Arctic", &catalog).guid,
        "15000000"
    );
    assert_eq!(convert_guid("1010052", "Unknown", &catalog).guid, "1010052");
    assert_eq!(convert_guid("", "Moderate", &catalog).guid, "");
}

#[test]
fn workforce_list_reads_real_distribution_data() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../ModTool_5.5/ModTool/EditorFiles/_lWorkforce");
    let guids = read_xml_list_guids(&folder).expect("bundled _lWorkforce list is readable");
    assert_eq!(guids, default_workforce_catalog());
    assert_eq!(guids.len(), 12);
    assert_eq!(guids[0], 1_010_052);
    assert_eq!(guids[11], 124_478);
    let converted = convert_guid("1010052", "Arctic", &guids);
    assert_eq!(converted.guid, "112653");
    assert_eq!(PARTICIPANTS[7].workforce, 112_653);
}

#[test]
fn xml_list_fallback_and_duplicates() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("_lTest");
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("xml.list"),
        "1010052 [Farmer].xml\n1010115 [Worker].xml\n1010052 [Farmer copy].xml\nno number.xml\n",
    )
    .unwrap();
    let guids = read_xml_list_guids(&folder).unwrap();
    assert_eq!(guids, vec![1_010_052, 1_010_115]);

    let fallback = dir.path().join("_lFiles");
    fs::create_dir_all(&fallback).unwrap();
    fs::write(fallback.join("112653 [Explorer].xml"), "<x/>").unwrap();
    fs::write(fallback.join("112654 [Technician].xml"), "<x/>").unwrap();
    assert_eq!(
        read_xml_list_guids(&fallback).unwrap(),
        vec![112_653, 112_654]
    );
    assert!(read_xml_list_guids(&dir.path().join("missing")).is_err());
}

#[test]
fn guid_cache_roundtrip_and_used_guid_sources() {
    let dir = tempfile::tempdir().unwrap();
    let cache_path = dir.path().join(CACHE_FILE_NAME);
    let docklands = dir.path().join("texts_english.xml");
    write(
        &docklands,
        "<TextExport><Texts><Text><GUID>1500000001</GUID><Text>A</Text></Text><Text><GUID>500</GUID><Text>B</Text></Text></Texts></TextExport>",
    );

    // No cache file: seeded with the legacy reserved GUIDs + Docklands texts.
    let seeded = load_used_guids(&cache_path, Some(&docklands), BASE);
    assert_eq!(seeded.source, UsedGuidsSource::Seeded);
    assert_eq!(seeded.reserved, LEGACY_RESERVED_GUIDS.len());
    assert_eq!(seeded.docklands_guids, 1);
    assert_eq!(seeded.cache_entries, 0);
    assert!(seeded.registry.contains(Guid::new(1_700_009_001)));
    assert!(seeded.registry.contains(Guid::new(1_500_000_001)));

    let mut cache = GuidCache::new();
    let (parsed, skipped) = GuidCache::parse(
        "\u{feff}1500000010\r\nnot-a-guid\r\n\r\n1500000010\r\n1500000011\r\n0\r\n",
    );
    assert_eq!(parsed.len(), 2);
    assert_eq!(skipped, 3);
    cache.insert(1_500_000_010);
    cache.insert(1_500_000_011);
    cache.insert(1_500_000_011);
    assert_eq!(cache.len(), 2);
    assert_eq!(cache.to_text(), "1500000010\r\n1500000011\r\n");
    cache.save(&cache_path).unwrap();
    let (loaded, skipped) = GuidCache::load(&cache_path).unwrap().unwrap();
    assert_eq!(loaded, cache);
    assert_eq!(skipped, 0);

    let loaded = load_used_guids(&cache_path, Some(&docklands), BASE);
    assert_eq!(loaded.source, UsedGuidsSource::Cache);
    assert_eq!(loaded.cache_entries, 2);
    assert!(loaded.registry.contains(Guid::new(1_500_000_010)));
    assert!(
        loaded.registry.contains(Guid::new(1_700_009_001)),
        "reserved GUIDs survive a cache hit (original defect)"
    );
    assert!(loaded.registry.contains(Guid::new(1_500_000_001)));

    let from_cache = cache.to_registry();
    assert!(from_cache.contains(Guid::new(1_500_000_010)));
    assert!(from_cache.contains(Guid::new(1_700_009_001)));

    // An empty cache falls back to the seeded source.
    fs::write(&cache_path, "garbage\r\n").unwrap();
    let empty = load_used_guids(&cache_path, None, BASE);
    assert_eq!(empty.source, UsedGuidsSource::Seeded);
    assert_eq!(empty.skipped_cache_lines, 1);
}

#[test]
fn texts_file_adds_only_mod_range_guids() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("texts_german.xml");
    write(
        &path,
        "<TextExport><Texts><Text><GUID>1500000001</GUID><Text>A</Text></Text><Text><GUID>1500000002</GUID><Text>B</Text></Text><Text><GUID>24921</GUID><Text>C</Text></Text></Texts></TextExport>",
    );
    let mut registry = GuidRegistry::new();
    let added = add_guids_from_texts_file(&mut registry, &path, BASE).unwrap();
    assert_eq!(added, 2);
    assert!(registry.contains(Guid::new(1_500_000_001)));
    assert!(registry.contains(Guid::new(1_500_000_002)));
    assert!(!registry.contains(Guid::new(24_921)));

    let real = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/retail-live/data/config/gui/texts_english.xml");
    if real.is_file() {
        let mut registry = GuidRegistry::new();
        let added = add_guids_from_texts_file(&mut registry, &real, BASE).unwrap();
        assert_eq!(added, 0, "retail texts contain no mod-range GUIDs");
    }
}

#[test]
fn scan_detects_cross_mod_same_mod_and_skips_separator_folders() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("mods");
    mod_assets(&root.join("aaa_mod"), &[(1_500_000_000, 1_500_000_001)]);
    mod_assets(&root.join("bbb_mod"), &[(1_500_000_000, 1_500_000_003)]);
    mod_assets(&root.join("ccc_mod"), &[(1_500_000_004, 1_500_000_001)]);
    mod_assets(
        &root.join("ddd_mod"),
        &[
            (1_500_000_005, 1_500_000_006),
            (1_500_000_005, 1_500_000_007),
        ],
    );
    mod_assets(&root.join("_yard_sep"), &[(1_500_000_000, 1_500_000_010)]);
    mod_assets(
        &root.join("z_normal_mod"),
        &[(1_500_000_012, 1_500_000_011)],
    );
    write(&root.join("broken_mod").join(ASSETS), "<Assets><Asset>");
    fs::create_dir_all(root.join("empty_mod")).unwrap();

    let scan = scan_double_guids(&root);
    assert_eq!(
        scan.mods_scanned, 5,
        "aaa, bbb, ccc, ddd, z_normal_mod; broken skipped"
    );
    assert_eq!(scan.skipped_sep_mods, vec!["_yard_sep (Ship yard)"]);
    assert_eq!(scan.duplicate_guids.len(), 3, "{:#?}", scan.duplicate_guids);
    assert!(
        scan.warnings
            .iter()
            .any(|warning| warning.contains("broken_mod"))
    );

    let guids: Vec<(u32, &str, bool)> = scan
        .duplicate_guids
        .iter()
        .map(|duplicate| {
            (
                duplicate.guid,
                duplicate.mod_name.as_str(),
                duplicate.same_mod,
            )
        })
        .collect();
    assert!(guids.contains(&(1_500_000_000, "bbb_mod", false)));
    assert!(guids.contains(&(1_500_000_001, "ccc_mod", false)));
    assert!(guids.contains(&(1_500_000_005, "ddd_mod", true)));
    assert!(
        !guids
            .iter()
            .any(|(_, name, _)| *name == "_yard_sep" || *name == "z_normal_mod")
    );

    let bbb = scan
        .duplicate_guids
        .iter()
        .find(|duplicate| duplicate.mod_name == "bbb_mod")
        .unwrap();
    assert_eq!(bbb.first_mod, "aaa_mod");
    assert_eq!(bbb.field, GuidField::StandardGuid);
    assert_eq!(bbb.first_field, GuidField::StandardGuid);
    let ccc = scan
        .duplicate_guids
        .iter()
        .find(|duplicate| duplicate.mod_name == "ccc_mod")
        .unwrap();
    assert_eq!(ccc.field, GuidField::InfoDescription);
    assert_eq!(ccc.first_field, GuidField::InfoDescription);

    // Missing folder is a clean diagnostic, not a panic.
    let missing = scan_double_guids(&dir.path().join("nope"));
    assert_eq!(missing.mods_scanned, 0);
    assert!(!missing.warnings.is_empty());
}

#[test]
fn fix_renumbers_cross_mod_and_same_mod_duplicates() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("mods");
    let a = root.join("aaa_mod");
    let b = root.join("bbb_mod");
    let c = root.join("ccc_mod");
    let d = root.join("ddd_mod");

    mod_assets(&a, &[(1_500_000_000, 1_500_000_001)]);
    mod_assets(&b, &[(1_500_000_000, 1_500_000_003)]);
    // A reference to the duplicated GUID inside the later mod's XML.
    let b_assets = b.join(ASSETS);
    let mut b_xml = read(&b_assets);
    b_xml = b_xml.replace(
        "</Assets>",
        "  <Asset>1500000000</Asset>\n  <!-- keep 1500000000 comment -->\n</Assets>",
    );
    fs::write(&b_assets, b_xml).unwrap();
    texts(&b, "texts_german.xml", &[1_500_000_000, 1_500_000_003]);
    texts(&b, "texts_extra.xml", &[1_500_000_000]);

    mod_assets(&c, &[(1_500_000_004, 1_500_000_001)]);
    texts(&c, "texts_english.xml", &[1_500_000_001, 1_500_000_004]);
    texts(&c, "texts_english_notes.xml", &[1_500_000_001]);

    mod_assets(
        &d,
        &[
            (1_500_000_005, 1_500_000_006),
            (1_500_000_005, 1_500_000_007),
        ],
    );
    let original_a = read(&a.join(ASSETS));

    let mut registry = GuidRegistry::new();
    let report = fix_double_guids(&root, &mut registry).unwrap();
    assert_eq!(report.assignments.len(), 3, "{:#?}", report.assignments);
    assert!(report.warnings.is_empty(), "{:#?}", report.warnings);
    assert_eq!(
        report.rewritten_assets,
        vec!["bbb_mod", "ccc_mod", "ddd_mod"]
    );
    assert_eq!(
        report.rewritten_texts,
        vec![
            "bbb_mod/data/config/gui/texts_german.xml",
            "bbb_mod/data/config/gui/texts_extra.xml",
            "ccc_mod/data/config/gui/texts_english.xml",
            "ccc_mod/data/config/gui/texts_english_notes.xml",
        ]
    );

    let b_assign = report
        .assignments
        .iter()
        .find(|assignment| assignment.mod_name == "bbb_mod")
        .unwrap();
    assert_eq!(b_assign.old_guid, 1_500_000_000);
    assert_eq!(b_assign.new_guid, BASE);
    assert_eq!(b_assign.scope, FixScope::WholeMod);
    assert_eq!(b_assign.fields, vec![GuidField::StandardGuid]);

    let c_assign = report
        .assignments
        .iter()
        .find(|assignment| assignment.mod_name == "ccc_mod")
        .unwrap();
    assert_eq!(c_assign.old_guid, 1_500_000_001);
    assert_eq!(c_assign.new_guid, BASE + 1);
    assert_eq!(c_assign.fields, vec![GuidField::InfoDescription]);

    let d_assign = report
        .assignments
        .iter()
        .find(|assignment| assignment.mod_name == "ddd_mod")
        .unwrap();
    assert_eq!(d_assign.old_guid, 1_500_000_005);
    assert_eq!(d_assign.new_guid, BASE + 2);
    assert_eq!(d_assign.scope, FixScope::LaterOccurrence);
    assert_eq!(d_assign.occurrences, 1);

    // First mod untouched.
    assert_eq!(read(&a.join(ASSETS)), original_a);
    // Later mod's assets and texts replaced, comment preserved.
    let b_text = read(&b_assets);
    assert!(!b_text.contains(">1500000000<"));
    assert!(b_text.contains(&format!("<GUID>{BASE}</GUID>")));
    assert!(b_text.contains(&format!("<Asset>{BASE}</Asset>")));
    assert!(b_text.contains("<!-- keep 1500000000 comment -->"));
    assert_eq!(
        read(&b.join("data/config/gui/texts_german.xml"))
            .matches(&format!("<GUID>{BASE}</GUID>"))
            .count(),
        1
    );
    assert!(read(&b.join("data/config/gui/texts_german.xml")).contains("<GUID>1500000003</GUID>"));
    assert!(
        read(&b.join("data/config/gui/texts_extra.xml")).contains(&format!("<GUID>{BASE}</GUID>"))
    );
    assert!(
        read(&c.join("data/config/gui/texts_english.xml"))
            .contains(&format!("<GUID>{}</GUID>", BASE + 1))
    );
    // Same-mod duplicate: first occurrence keeps the GUID, second is renumbered.
    let d_text = read(&d.join(ASSETS));
    assert_eq!(d_text.matches("<GUID>1500000005</GUID>").count(), 1);
    assert_eq!(
        d_text
            .matches(&format!("<GUID>{}</GUID>", BASE + 2))
            .count(),
        1
    );

    // Re-scan is clean, and a second fix is a no-op.
    let rescan = scan_double_guids(&root);
    assert!(
        rescan.duplicate_guids.is_empty(),
        "{:#?}",
        rescan.duplicate_guids
    );
    let second = fix_double_guids(&root, &mut registry).unwrap();
    assert!(second.assignments.is_empty());
    assert!(second.rewritten_assets.is_empty());
}

#[test]
fn a_changed_guid_is_replaced_everywhere_in_its_mod() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("_Beer");
    let xml = "\u{feff}<ModOps>\r\n<ModOp Path=\"//Asset[Values/Standard/GUID='1500000000']\" GUID='1500000000'/>\r\n<GUID>1500000000</GUID><Icon>1500000000.png</Icon></ModOps>";
    fs::create_dir_all(folder.join(ASSETS).parent().unwrap()).unwrap();
    fs::write(folder.join(ASSETS), xml).unwrap();
    texts(&folder, "texts_german.xml", &[1_500_000_000, 1_500_000_001]);
    assert_eq!(change_mod_guid(&folder, 1_500_000_000, BASE).unwrap(), 4);
    let new = read(&folder.join(ASSETS));
    let expected = xml
        .replace("'1500000000'", "'1400000000'")
        .replace(">1500000000<", ">1400000000<");
    assert_eq!(new, expected, "nothing else changes");
    let texts = read(&folder.join("data/config/gui/texts_german.xml"));
    assert!(texts.contains("<GUID>1400000000</GUID>") && texts.contains("<GUID>1500000001</GUID>"));
    let guids = mod_guids(&folder).unwrap();
    assert!(guids.is_empty(), "no Standard element: {guids:?}");
}

#[test]
fn guid_check_scans_values_standard_guid() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("new_mods");
    write(
        &root.join("mod_a").join(ASSETS),
        "<ModOps><ModOp GUID=\"1\" Type=\"replace\" Path=\"/\"><Asset><Template>Product</Template><Values><Standard><GUID>1500000001</GUID></Standard></Values></Asset></ModOp><ModOp GUID=\"2\" Type=\"replace\" Path=\"/\"><Asset><Values><Standard><GUID>1500000001</GUID></Standard></Values></Asset></ModOp></ModOps>",
    );
    write(
        &root.join("mod_b").join(ASSETS),
        "<Assets><Asset><Values><Standard><GUID>1500000002</GUID></Standard></Values></Asset></Assets>",
    );
    fs::create_dir_all(root.join("empty")).unwrap();

    let report = guid_check(&root, &[1_500_000_001, 1_500_000_002, 99]);
    assert_eq!(report.scanned, 2);
    assert_eq!(
        report.matches,
        vec![
            modtool_features::guid::GuidCheckMatch {
                guid: 1_500_000_001,
                mod_name: "mod_a".to_owned()
            },
            modtool_features::guid::GuidCheckMatch {
                guid: 1_500_000_002,
                mod_name: "mod_b".to_owned()
            },
        ]
    );
    assert!(
        guid_check(&dir.path().join("missing"), &[1])
            .matches
            .is_empty()
    );
}

#[test]
fn release_unused_guids_rescans_and_preserves_reserved() {
    let dir = tempfile::tempdir().unwrap();
    let editor = dir.path().join("EditorFiles");
    let game = dir.path().join("game");
    let target = dir.path().join("new_mods");
    let docklands = dir.path().join("Docklands/texts_english.xml");

    write(
        &editor.join("_tAll/foo_MOD].xml"),
        "<Assets><Asset><Values><Standard><GUID>1500000001</GUID><InfoDescription>1500000002</InfoDescription></Standard><Skin><SkinName>1500000003</SkinName><SkinDescription>1500000004</SkinDescription></Skin></Values></Asset></Assets>",
    );
    write(&editor.join("_tAll/readme.txt"), "ignored");
    write(&editor.join("_tAll/.hidden_MOD].xml"), "<Assets/>");
    write(&editor.join("_tAll/broken_MOD].xml"), "<Assets><Asset>");
    mod_assets(&game.join("mods/gmod"), &[(1_500_000_005, 1_500_000_006)]);
    mod_assets(&target.join("_pmod"), &[(1_500_000_007, 1_500_000_008)]);
    write(
        &docklands,
        "<TextExport><Texts><Text><GUID>1500000009</GUID><Text>A</Text></Text></Texts></TextExport>",
    );

    let mut previous = GuidRegistry::with_legacy_reservations();
    for guid in [
        1_500_000_001u32,
        1_500_000_004,
        1_500_000_099, // no longer present -> released
    ] {
        previous.insert(Guid::new(guid), "old-scan");
    }
    previous.insert(Guid::new(500), "catalog");

    let roots = ReleaseRoots {
        modtool_xml_dir: Some(editor.join("_tAll")),
        game_mods_dir: Some(game.join("mods")),
        target_mods_dir: Some(target.clone()),
        target_prefix: Some("_".to_owned()),
        docklands_texts: Some(docklands.clone()),
    };
    let mut report = release_unused_guids(&previous, &roots);
    assert_eq!(report.released, vec![1_500_000_099]);
    assert_eq!(
        report.added,
        vec![
            1_500_000_002,
            1_500_000_003,
            1_500_000_005,
            1_500_000_006,
            1_500_000_007,
            1_500_000_008,
            1_500_000_009
        ]
    );
    assert_eq!(
        report.scanned_files, 4,
        "foo_MOD].xml, broken_MOD].xml (diagnosed), one game mod, one target mod"
    );
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("broken_MOD"))
    );
    let registry = &mut report.registry;
    for guid in [
        1_500_000_001,
        1_500_000_002,
        1_500_000_003,
        1_500_000_004,
        1_500_000_005,
        1_500_000_006,
        1_500_000_007,
        1_500_000_008,
        1_500_000_009,
    ] {
        assert!(
            registry.contains(Guid::new(guid)),
            "GUID {guid} should be used"
        );
    }
    assert!(!registry.contains(Guid::new(1_500_000_099)));
    for reserved in LEGACY_RESERVED_GUIDS {
        assert!(
            registry.contains(Guid::new(*reserved)),
            "reserved {reserved} preserved"
        );
    }
    assert!(
        registry.contains(Guid::new(500)),
        "non-mod known GUID preserved"
    );
    assert_eq!(registry.allocate().unwrap().value(), BASE);
}

#[test]
fn prefix_resolution_and_separator_detection() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("new_mods");
    fs::create_dir_all(root.join("_prefixed")).unwrap();
    fs::create_dir_all(root.join("plain")).unwrap();
    assert_eq!(
        resolve_mod_folder(&root, "prefixed", "_"),
        Some(root.join("_prefixed"))
    );
    assert_eq!(
        resolve_mod_folder(&root, "_prefixed", "_"),
        Some(root.join("_prefixed")),
        "an already-prefixed name is not doubled"
    );
    assert_eq!(
        resolve_mod_folder(&root, "plain", "_"),
        Some(root.join("plain"))
    );
    assert_eq!(resolve_mod_folder(&root, "missing", "_"), None);
    assert_eq!(is_sep_mod("_dock_trade"), Some("Docklands, Trade"));
    assert_eq!(is_sep_mod("_res_tech"), Some("Research"));
    assert_eq!(is_sep_mod("_0pop_tier"), Some("Population"));
    assert_eq!(is_sep_mod("_lst_effect"), Some("Effect list"));
    assert_eq!(is_sep_mod("_pub_global"), Some("Global"));
    assert_eq!(is_sep_mod("_0fert_farm"), Some("Fertility"));
    assert_eq!(is_sep_mod("_normal_mod"), None);
    assert_eq!(LANGUAGE_TEXT_FILES.len(), 11);
    assert_eq!(GUID_MIN, 1_400_000_000);
}

#[test]
fn cache_save_reports_io_error_for_invalid_directory() {
    let dir = tempfile::tempdir().unwrap();
    let blocker = dir.path().join("blocker");
    fs::write(&blocker, "file, not a directory").unwrap();
    let cache = GuidCache::new();
    let error = cache.save(&blocker.join(CACHE_FILE_NAME)).unwrap_err();
    assert!(matches!(error, GuidManagerError::Io { .. }));
    let missing = GuidCache::load(&blocker.join(CACHE_FILE_NAME)).unwrap();
    assert!(missing.is_none());
}
