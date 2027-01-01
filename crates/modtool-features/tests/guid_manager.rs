//! English tests for the AutoIt GUID-manager backend port.

use std::fs;
use std::path::Path;

use modtool_features::guid::{
    ASSETS_XML_RELATIVE, CACHE_FILE_NAME, FixScope, GUID_MIN, GuidCache, GuidField,
    GuidManagerError, ReleaseRoots, UsedGuidsSource, add_guids_from_texts_file, change_mod_guid,
    fix_double_guids, guid_check, is_sep_mod, load_used_guids, mod_guids, release_unused_guids,
    resolve_mod_folder, scan_double_guids,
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
fn double_guid_scan_and_fix_skip_disabled_mods() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("mods");
    let disabled = root.join("-disabled");
    mod_assets(
        &disabled,
        &[
            (1_500_000_001, 1_500_000_002),
            (1_500_000_001, 1_500_000_003),
        ],
    );
    let original = read(&disabled.join(ASSETS));

    let scan = scan_double_guids(&root);
    assert_eq!(scan.mods_scanned, 0);
    assert!(
        scan.duplicate_guids.is_empty(),
        "{:#?}",
        scan.duplicate_guids
    );

    let mut registry = GuidRegistry::new();
    let report = fix_double_guids(&root, &mut registry).unwrap();
    assert!(report.assignments.is_empty(), "{:#?}", report.assignments);
    assert!(
        report.rewritten_assets.is_empty(),
        "{:#?}",
        report.rewritten_assets
    );
    assert_eq!(read(&disabled.join(ASSETS)), original);

    let check = guid_check(&root, &[1_500_000_001]);
    assert_eq!(check.scanned, 1);
    assert_eq!(
        check.matches,
        vec![modtool_features::guid::GuidCheckMatch {
            guid: 1_500_000_001,
            mod_name: "-disabled".to_owned(),
        }],
        "{:#?}",
        check.matches
    );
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

/// A mod that is switched off (its folder starts with "-") still holds its
/// numbers. Given free, a new object could get one of them and clash with the
/// mod as soon as it is switched on again. The original gives them free
/// (47976, 47985).
#[test]
fn release_unused_guids_keeps_the_numbers_of_switched_off_mods() {
    let dir = tempfile::tempdir().unwrap();
    let game = dir.path().join("game");
    let target = dir.path().join("new_mods");
    mod_assets(
        &game.join("mods/-off in the game"),
        &[(1_500_000_011, 1_500_000_012)],
    );
    mod_assets(
        &target.join("-off in new_mods"),
        &[(1_500_000_013, 1_500_000_014)],
    );
    mod_assets(&target.join("_on"), &[(1_500_000_015, 1_500_000_016)]);
    let mut previous = GuidRegistry::with_legacy_reservations();
    for guid in [
        1_500_000_011u32,
        1_500_000_013,
        1_500_000_015,
        1_500_000_099, // in no mod any more
    ] {
        previous.insert(Guid::new(guid), "old-scan");
    }
    let roots = ReleaseRoots {
        modtool_xml_dir: None,
        game_mods_dir: Some(game.join("mods")),
        target_mods_dir: Some(target),
        target_prefix: Some("_".to_owned()),
        docklands_texts: None,
    };
    let report = release_unused_guids(&previous, &roots);
    assert_eq!(report.released, vec![1_500_000_099]);
    for guid in 1_500_000_011u32..=1_500_000_016 {
        assert!(report.registry.contains(Guid::new(guid)), "{guid}");
    }
    assert_eq!(report.scanned_files, 3);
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
    // Only the fixed ones and those of the Docklands are in no mod.
    let mut reserved = LEGACY_RESERVED_GUIDS.to_vec();
    reserved.push(1_500_000_009);
    reserved.sort_unstable();
    assert_eq!(report.reserved, reserved);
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
    // `StringLeft(...) = "yard_"` (63595) does not look at the case, and neither does Windows.
    assert_eq!(is_sep_mod("_YARD_x"), Some("Ship yard"));
    assert_eq!(is_sep_mod("__Field_x"), Some("Farm Field"));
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

#[test]
fn a_changed_guid_is_replaced_inside_guid_lists() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("_ListMod");
    let xml = "<ModOps>\n  <ModOp Type=\"add\" GUID=\"1400000001,1400000002\" Path=\"/Values\">\n    <Asset>\n      <Template>Product</Template>\n      <Values>\n        <Standard>\n          <GUID>1400000001</GUID>\n        </Standard>\n      </Values>\n    </Asset>\n  </ModOp>\n</ModOps>\n";
    write(&folder.join(ASSETS), xml);
    assert_eq!(
        change_mod_guid(&folder, 1_400_000_001, 1_400_000_099).unwrap(),
        2,
        "Standard/GUID plus one list token"
    );
    let after = read(&folder.join(ASSETS));
    assert!(after.contains("<GUID>1400000099</GUID>"));
    assert!(
        after.contains("GUID=\"1400000099,1400000002\""),
        "joined GUID list must be rewritten:\n{after}"
    );
}

#[test]
fn fix_renumbers_guid_lists_in_a_later_mod() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("mods");
    let a = root.join("aaa_mod");
    let b = root.join("bbb_mod");
    mod_assets(&a, &[(1_500_000_000, 1_500_000_001)]);
    write(
        &b.join(ASSETS),
        "<ModOps>\n  <ModOp Type=\"replace\" GUID=\"1500000000,1500000002\" Path=\"/\">\n    <Asset>\n      <Template>Product</Template>\n      <Values>\n        <Standard>\n          <GUID>1500000000</GUID>\n          <InfoDescription>1500000003</InfoDescription>\n        </Standard>\n      </Values>\n    </Asset>\n  </ModOp>\n</ModOps>\n",
    );
    let mut registry = GuidRegistry::new();
    let report = fix_double_guids(&root, &mut registry).unwrap();
    assert_eq!(report.assignments.len(), 1);
    let b_text = read(&b.join(ASSETS));
    assert_eq!(b_text.matches("<GUID>1400000000</GUID>").count(), 1);
    assert!(
        b_text.contains("GUID=\"1400000000,1500000002\""),
        "cross-mod whole-mod rename must rewrite the list token:\n{b_text}"
    );
}

#[test]
fn guid_lists_rewrite_first_middle_last_and_both_quotes_keeping_other_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("_Lists");
    let xml = "<ModOps>\r\n  <!-- comment GUID=\"111,222\" and 111 stay -->\r\n  <ModOp Type=\"add\" GUID=\"111,222,333\" Path=\"/Values\"/>\r\n  <ModOp Type=\"add\" GUID=\"222,111,333\" Path=\"/Values\"/>\r\n  <ModOp Type=\"add\" GUID=\"222,333,111\" Path=\"/Values\"/>\r\n  <ModOp Type=\"add\" GUID='111,444' Path=\"/Values\"/>\r\n  <ModOp Type=\"add\" GUID = \"111,555\" Path=\"/Values\"/>\r\n</ModOps>\r\n";
    write(&folder.join(ASSETS), xml);
    assert_eq!(change_mod_guid(&folder, 111, 999).unwrap(), 5);
    let expected = xml
        .replace("GUID=\"111,222,333\"", "GUID=\"999,222,333\"")
        .replace("GUID=\"222,111,333\"", "GUID=\"222,999,333\"")
        .replace("GUID=\"222,333,111\"", "GUID=\"222,333,999\"")
        .replace("GUID='111,444'", "GUID='999,444'")
        .replace("GUID = \"111,555\"", "GUID = \"999,555\"");
    assert_eq!(read(&folder.join(ASSETS)), expected);
}

#[test]
fn guid_list_rewrite_keeps_prefixes_values_paths_attributes_and_comments() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("_Prefix");
    let xml = "<ModOps>\r\n  <!-- 111 stays; comment GUID=\"1111,1112\" stays -->\r\n  <ModOp Type=\"add\" GUID=\"111,1111,1112\" Path=\"/Values/Item[Product='111']\">\r\n    <Value>111</Value>\r\n    <Value>1111</Value>\r\n    <GUID>111</GUID>\r\n  </ModOp>\r\n  <Other Tag=\"111\" />\r\n</ModOps>\r\n";
    write(&folder.join(ASSETS), xml);
    assert_eq!(change_mod_guid(&folder, 111, 999).unwrap(), 5);
    let expected = xml
        .replace("GUID=\"111,1111,1112\"", "GUID=\"999,1111,1112\"")
        .replace(
            "Path=\"/Values/Item[Product='111']\"",
            "Path=\"/Values/Item[Product='999']\"",
        )
        .replace("<Value>111</Value>", "<Value>999</Value>")
        .replace("<GUID>111</GUID>", "<GUID>999</GUID>")
        .replace("<Other Tag=\"111\" />", "<Other Tag=\"999\" />");
    assert_eq!(read(&folder.join(ASSETS)), expected);
    assert!(read(&folder.join(ASSETS)).contains("<Value>1111</Value>"));
    assert!(read(&folder.join(ASSETS)).contains("comment GUID=\"1111,1112\""));
}

fn encode_ansi(text: &str) -> Vec<u8> {
    text.chars()
        .map(|ch| match ch {
            'ö' => 0xF6,
            ch if ch.is_ascii() => ch as u8,
            other => panic!("not in fixture: {other:?}"),
        })
        .collect()
}

fn encode_utf16_le_bom(text: &str) -> Vec<u8> {
    let mut bytes = vec![0xFF, 0xFE];
    for unit in text.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    bytes
}

#[test]
fn change_mod_guid_keeps_ansi_and_utf16_encoding_and_bytes() {
    let original_text = "<ModOps>\r\n  <!-- ö comment -->\r\n  <ModOp Type=\"add\" GUID=\"1400000001,1400000002\" Path=\"/Values\"><Value>ö</Value></ModOp>\r\n  <ModOp Type=\"add\" GUID=\"1400000001\" Path=\"/Values\"><Value>ö</Value></ModOp>\r\n</ModOps>\r\n";
    let expected_text = original_text
        .replace(
            "GUID=\"1400000001,1400000002\"",
            "GUID=\"1400000099,1400000002\"",
        )
        .replace("GUID=\"1400000001\"", "GUID=\"1400000099\"");
    for (name, encoder, expected_encoding) in [
        (
            "ansi",
            encode_ansi as fn(&str) -> Vec<u8>,
            modtool_core::asset_xml::Encoding::Windows1252,
        ),
        (
            "utf16",
            encode_utf16_le_bom as fn(&str) -> Vec<u8>,
            modtool_core::asset_xml::Encoding::Utf16Le { bom: true },
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join(name);
        fs::create_dir_all(folder.join(ASSETS).parent().unwrap()).unwrap();
        let original_bytes = encoder(original_text);
        fs::write(folder.join(ASSETS), &original_bytes).unwrap();
        assert_eq!(
            change_mod_guid(&folder, 1_400_000_001, 1_400_000_099).unwrap(),
            2,
            "{name}"
        );
        let after = fs::read(folder.join(ASSETS)).unwrap();
        assert_eq!(after, encoder(&expected_text), "{name}");
        let doc = modtool_core::asset_xml::Document::parse_bytes(&after).unwrap();
        assert_eq!(doc.encoding(), expected_encoding, "{name}");
        if name == "ansi" {
            assert!(after.contains(&0xF6));
            assert!(!after.windows(2).any(|pair| pair == [0xC3, 0xB6]));
            assert!(!after.windows(3).any(|w| w == [0xEF, 0xBF, 0xBD]));
        }
    }
}

type RenameModOpFact = (Option<String>, Option<String>, Option<String>, String);

fn rename_modop_facts(xml: &str) -> Vec<RenameModOpFact> {
    let document = modtool_core::asset_xml::Document::parse(xml).expect("parse XML");
    document
        .descendants_named(document.root(), "ModOp")
        .map(|modop| {
            let guid = document.attr(modop, "GUID").map(|value| value.into_owned());
            let op_type = document.attr(modop, "Type").map(|value| value.into_owned());
            let path = document.attr(modop, "Path").map(|value| value.into_owned());
            let inner: String = document
                .children(modop)
                .map(|child| document.subtree_to_string(child))
                .collect();
            (guid, op_type, path, inner)
        })
        .collect()
}

#[test]
fn guid_rename_ignores_modop_text_in_comment_cdata_and_attribute() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("_Edges");
    let xml = "<ModOps>\n  <!-- <ModOp GUID=\"14000,14001\" Type=\"add\" Path=\"/fake1\"/> -->\n  <![CDATA[<ModOp GUID=\"14000,14001\" Type=\"add\" Path=\"/fake2\"/>]]>\n  <Other Note=\"<ModOp GUID='14000,14001' Type='add' Path='/fake3'>\" />\n  <ModOp GUID=\"14000,14001\" Type=\"add\" Path=\"/Values\"><Value>14000</Value></ModOp>\n</ModOps>\n";
    write(&folder.join(ASSETS), xml);
    assert_eq!(change_mod_guid(&folder, 14000, 99999).unwrap(), 2);
    let after = read(&folder.join(ASSETS));
    let expected = xml
        .replace(
            "<ModOp GUID=\"14000,14001\" Type=\"add\" Path=\"/Values\">",
            "<ModOp GUID=\"99999,14001\" Type=\"add\" Path=\"/Values\">",
        )
        .replace("<Value>14000</Value>", "<Value>99999</Value>");
    assert_eq!(rename_modop_facts(&after), rename_modop_facts(&expected));
    assert_eq!(after, expected);
    assert!(after.contains("<!-- <ModOp GUID=\"14000,14001\" Type=\"add\" Path=\"/fake1\"/> -->"));
    assert!(
        after.contains("<![CDATA[<ModOp GUID=\"14000,14001\" Type=\"add\" Path=\"/fake2\"/>]]>")
    );
    assert!(
        after.contains("<Other Note=\"<ModOp GUID='14000,14001' Type='add' Path='/fake3'>\" />")
    );
}

#[test]
fn guid_rename_unclosed_element_before_modop_keeps_other_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("_Unclosed");
    let xml = "<ModOps><Broken><ModOp GUID=\"14000,14001\" Type=\"add\" Path=\"/Values\"><Item><Building>1</Building></Item></ModOp></ModOps>";
    write(&folder.join(ASSETS), xml);
    assert_eq!(change_mod_guid(&folder, 14000, 99999).unwrap(), 1);
    let after = read(&folder.join(ASSETS));
    let expected = xml.replace("GUID=\"14000,14001\"", "GUID=\"99999,14001\"");
    assert_eq!(rename_modop_facts(&after), rename_modop_facts(&expected));
    assert_eq!(after, expected);
}

#[test]
fn guid_rename_nested_modop_updates_every_listed_attribute() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("_Nested");
    let xml = "<ModOps><ModOp GUID=\"14000,14001\" Type=\"add\" Path=\"/Outer\"><Item><ModOp GUID=\"14000,14002\" Type=\"add\" Path=\"/Inner\"><Item><Building>2</Building></Item></ModOp></Item></ModOp></ModOps>";
    write(&folder.join(ASSETS), xml);
    assert_eq!(change_mod_guid(&folder, 14000, 99999).unwrap(), 2);
    let after = read(&folder.join(ASSETS));
    let expected = xml
        .replace("GUID=\"14000,14001\"", "GUID=\"99999,14001\"")
        .replace("GUID=\"14000,14002\"", "GUID=\"99999,14002\"");
    assert_eq!(rename_modop_facts(&after), rename_modop_facts(&expected));
    assert_eq!(after, expected);
}
