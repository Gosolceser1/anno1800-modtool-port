//! Mod-folder packaging tests (`CREATEMOD`/`SAVELANGUAGES`/`modinfo.json`).

use std::fs;
use std::path::PathBuf;

use modtool_gui::packaging::{
    LANGUAGE_TEXT_FILES, MOD_GUID_BASE, ModPackageRequest, TextEntry, package_mod,
    sanitize_mod_folder_name, texts_modops_xml, zip_pack, zip_unpack,
};
use modtool_gui::resources::Resources;
use modtool_mods::{GuidRangeRegistry, ModInfo, check_mod_path};

const ASSETS: &str = r#"<?xml version="1.0"?>
<ModOps>
  <ModOp GUID="191388" Type="addNextSibling">
    <Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>2000100000</GUID><Name>Test Item</Name></Standard></Values></Asset>
  </ModOp>
</ModOps>
"#;

#[test]
fn texts_modops_follow_save_language_and_mod_range_rule() {
    assert_eq!(texts_modops_xml(&[]), None);
    // Only mod-range GUIDs (>= 1400000000) with non-empty text are written.
    let entries = vec![
        TextEntry::new("1400000001", "My <Mod> & Co"),
        TextEntry::new("2000100002", "Description"),
        TextEntry::new("1010253", "vanilla asset id is skipped"),
        TextEntry::new("1400000003", ""),
        TextEntry::new("", "empty guid is skipped"),
    ];
    let xml = texts_modops_xml(&entries).expect("mod-range entries exist");
    assert!(xml.starts_with("<ModOps>\n"));
    assert!(xml.contains("<ModOp Type=\"add\" Path=\"/TextExport/Texts\">"));
    assert!(xml.contains("<GUID>1400000001</GUID>"));
    assert!(xml.contains("<Text>My &lt;Mod&gt; &amp; Co</Text>"));
    assert!(xml.contains("<GUID>2000100002</GUID>"));
    assert!(!xml.contains("1010253"));
    assert!(!xml.contains("1400000003"));
    assert!(xml.ends_with("</ModOps>\n"));
    // Vanilla-only entries produce no file.
    assert_eq!(
        texts_modops_xml(&[TextEntry::new("1010253", "vanilla")]),
        None
    );
    assert_eq!(MOD_GUID_BASE, 1_400_000_000);
    assert_eq!(LANGUAGE_TEXT_FILES.len(), 11);
    assert_eq!(LANGUAGE_TEXT_FILES[0], "texts_english.xml");
    assert_eq!(LANGUAGE_TEXT_FILES[10], "texts_taiwanese.xml");
}

#[test]
fn mod_folder_names_are_validated() {
    assert_eq!(sanitize_mod_folder_name("My Mod").unwrap(), "My Mod");
    assert_eq!(
        sanitize_mod_folder_name("Cool-Mod_1.0").unwrap(),
        "Cool-Mod_1.0"
    );
    for bad in [
        "", "   ", " My Mod ", ".", "..", "a/b", "a\\b", ".hidden", "-backup", "CON", "com1.txt",
        "trail.", "trail ", "a*b", "a?b", "a:b", "a|b", "a<b",
    ] {
        assert!(
            sanitize_mod_folder_name(bad).is_err(),
            "{bad:?} should be rejected"
        );
    }
}

#[test]
fn package_mod_writes_assets_legacy_metadata_texts_and_modinfo() {
    let temp = tempfile::tempdir().unwrap();
    let target = temp.path().join("new_mods");
    let modinfo = ModInfo::new("packaged-mod-vadim", "1.0.0", "Items", "Packaged Mod")
        .with_creator("Vadim")
        .with_description_english("A packaged mod.");
    let texts = vec![
        TextEntry::new("2000100000", "Test Item"),
        TextEntry::new("2000100001", "A new description."),
        TextEntry::new("1010253", "not written"),
    ];
    let packaged = package_mod(&ModPackageRequest {
        target_root: &target,
        folder_name: "Packaged Mod",
        content_type: "Item",
        description: Some("Packaged mod description"),
        assets_xml: ASSETS,
        texts: &texts,
        modinfo: Some(&modinfo),
        overwrite: false,
    })
    .expect("packaging succeeds");
    assert_eq!(packaged.folder, target.join("Packaged Mod"));
    assert!(packaged.notes.is_empty(), "{:?}", packaged.notes);
    // Expected file set, sorted.
    let mut expected = vec![
        "data/config/export/main/asset/assets.xml".to_owned(),
        "modinfo.json".to_owned(),
        "modtool.desc".to_owned(),
        "modtool.tag".to_owned(),
    ];
    for file in LANGUAGE_TEXT_FILES {
        expected.push(format!("data/config/gui/{file}"));
    }
    expected.sort();
    assert_eq!(packaged.files, expected);

    // Legacy metadata.
    assert_eq!(
        fs::read_to_string(packaged.folder.join("modtool.tag")).unwrap(),
        "[ModTool]\nItem\n\nGUIDs used:\n2000100000\n"
    );
    assert_eq!(
        fs::read_to_string(packaged.folder.join("modtool.desc")).unwrap(),
        "Packaged mod description"
    );
    // Modern metadata.
    let written_info = fs::read_to_string(packaged.folder.join("modinfo.json")).unwrap();
    assert_eq!(ModInfo::from_json_str(&written_info).unwrap(), modinfo);
    // Language files (SAVELANGUAGES writes the same ModOps text file for all
    // 11 language files in this slice).
    let english =
        fs::read_to_string(packaged.folder.join("data/config/gui/texts_english.xml")).unwrap();
    assert!(english.contains("<GUID>2000100000</GUID>"));
    assert!(english.contains("<Text>A new description.</Text>"));
    assert!(!english.contains("1010253"));
    assert_eq!(
        english,
        fs::read_to_string(packaged.folder.join("data/config/gui/texts_german.xml")).unwrap()
    );

    // The packaged folder passes the offline updated-loader mod check (no
    // game data XPath checks, but modinfo/ModOps/1800-subset/GUID rules).
    let registry_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_research/guid-ranges/1800-guids.md");
    if registry_path.is_file() {
        let registry = GuidRangeRegistry::load_markdown(&registry_path, 7).unwrap();
        let report = check_mod_path(&packaged.folder, Some(&registry));
        assert!(report.is_ok(), "{:?}", report.findings);
        assert_eq!(report.warnings(), 0, "{:?}", report.findings);
    }

    // Existing folder: error without overwrite, replaced with overwrite.
    let error = package_mod(&ModPackageRequest {
        target_root: &target,
        folder_name: "Packaged Mod",
        content_type: "Item",
        description: None,
        assets_xml: ASSETS,
        texts: &[],
        modinfo: None,
        overwrite: false,
    })
    .unwrap_err();
    assert!(error.contains("already exists"), "{error}");

    let replaced = package_mod(&ModPackageRequest {
        target_root: &target,
        folder_name: "Packaged Mod",
        content_type: "Item",
        description: None,
        assets_xml: ASSETS,
        texts: &[],
        modinfo: None,
        overwrite: true,
    })
    .expect("overwrite succeeds");
    assert!(!replaced.folder.join("modtool.desc").exists());
    assert!(!replaced.folder.join("modinfo.json").exists());
    assert!(
        replaced
            .notes
            .iter()
            .any(|note| note.contains("modinfo.json not written"))
    );
    // No mod-range texts -> no texts_<lang>.xml files were written.
    assert!(
        !replaced
            .folder
            .join("data/config/gui/texts_english.xml")
            .exists()
    );
}

#[test]
fn package_mod_validates_before_writing_and_reports_compat_notes() {
    let temp = tempfile::tempdir().unwrap();
    let target = temp.path().join("new_mods");

    // Unsafe folder name.
    let error = package_mod(&ModPackageRequest {
        target_root: &target,
        folder_name: "../escape",
        content_type: "Item",
        description: None,
        assets_xml: ASSETS,
        texts: &[],
        modinfo: None,
        overwrite: false,
    })
    .unwrap_err();
    assert!(error.contains("path or reserved characters"), "{error}");
    assert!(!target.exists());

    // Invalid ModOps (missing Type).
    let error = package_mod(&ModPackageRequest {
        target_root: &target,
        folder_name: "Broken",
        content_type: "Item",
        description: None,
        assets_xml: r#"<ModOps><ModOp GUID="10" Path="/Values/X" /></ModOps>"#,
        texts: &[],
        modinfo: None,
        overwrite: false,
    })
    .unwrap_err();
    assert!(error.contains("ModOps errors"), "{error}");
    assert!(!target.join("Broken").exists());

    // Invalid modinfo.
    let bad_info = ModInfo::new("bad-vadim", "1.0", "Items", "Bad");
    let error = package_mod(&ModPackageRequest {
        target_root: &target,
        folder_name: "BadInfo",
        content_type: "Item",
        description: None,
        assets_xml: ASSETS,
        texts: &[],
        modinfo: Some(&bad_info),
        overwrite: false,
    })
    .unwrap_err();
    assert!(error.contains("Version"), "{error}");
    assert!(!target.join("BadInfo").exists());

    // Anno 1800 compat lint findings become non-fatal notes.
    let packaged = package_mod(&ModPackageRequest {
        target_root: &target,
        folder_name: "Compat",
        content_type: "Item",
        description: None,
        assets_xml: r#"<ModOps><ModOp GUID="10" Type="explode" Path="/Values/X" /></ModOps>"#,
        texts: &[],
        modinfo: None,
        overwrite: false,
    })
    .expect("compat warnings do not block packaging");
    assert!(
        packaged
            .notes
            .iter()
            .any(|note| note.contains("unknown_type") && note.contains("warning")),
        "{:?}",
        packaged.notes
    );
}

#[test]
fn editor_export_self_check_validates_modops_and_reports_lint() {
    use modtool_gui::packaging::validate_export_modops;
    // Legacy 1800 export shape (what SAVEPRODUCT writes) passes cleanly.
    let good = format!(
        "<?xml version=\"1.0\"?>\n<!-- Author: Test -->\n<ModOps>\n<ModOp GUID='114341' Type=\"addNextSibling\">\n{ASSETS_EXPORT}\n</ModOp>\n</ModOps>\n"
    );
    assert_eq!(validate_export_modops(&good).unwrap(), Vec::<String>::new());
    // Broken XML is fatal.
    assert!(validate_export_modops("<ModOps><ModOp>").is_err());
    // Missing Type is a fatal ModOps error.
    assert!(
        validate_export_modops(r#"<ModOps><ModOp GUID="10" Path="/Values/X" /></ModOps>"#).is_err()
    );
    // Anno 1800 lint findings are returned as notes, not errors.
    let notes = validate_export_modops(
        r#"<ModOps><ModOp GUID="10" Type="explode" Path="/Values/X" /></ModOps>"#,
    )
    .unwrap();
    assert!(
        notes.iter().any(|note| note.contains("unknown_type")),
        "{notes:?}"
    );
}

const ASSETS_EXPORT: &str = r#"<Asset><Template>Product</Template><Values><Standard><GUID>1010253</GUID><Name>cotton</Name></Standard></Values></Asset>"#;

#[test]
fn packages_are_packed_and_unpacked_with_the_shipped_7zip() {
    let resources = Resources::discover(None, None, None, None, None);
    let temp = tempfile::tempdir().unwrap();
    let stage = temp.path().join("stage");
    for (file, text) in [
        ("[Sessions] ModTool/data/ä b.txt", "one"),
        ("_Beer/modtool.tag", "two"),
    ] {
        fs::create_dir_all(stage.join(file).parent().unwrap()).unwrap();
        fs::write(stage.join(file), text).unwrap();
    }
    let package = temp.path().join("pack.7z");
    zip_pack(&resources, &package, &stage.join("*")).unwrap();
    let target = temp.path().join("target");
    fs::create_dir_all(target.join("_Beer")).unwrap();
    fs::write(target.join("_Beer/modtool.tag"), "old").unwrap();
    zip_unpack(&resources, &package, &target, "*").unwrap();
    let read = |file: &str| fs::read_to_string(target.join(file)).unwrap();
    assert_eq!(read("[Sessions] ModTool/data/ä b.txt"), "one");
    assert_eq!(read("_Beer/modtool.tag"), "two");

    // Packing again leaves nothing of the old package behind.
    fs::remove_dir_all(stage.join("_Beer")).unwrap();
    zip_pack(&resources, &package, &stage.join("*")).unwrap();
    let target = temp.path().join("again");
    zip_unpack(&resources, &package, &target, "*").unwrap();
    assert!(target.join("[Sessions] ModTool").is_dir());
    assert!(!target.join("_Beer").exists());
    let error = zip_pack(&resources, &package, &temp.path().join("nothing")).unwrap_err();
    assert!(!error.is_empty());
    assert!(package.is_file(), "a failure keeps the package");
}

#[test]
fn unsafe_and_broken_packages_are_refused() {
    let mut resources = Resources::discover(None, None, None, None, None);
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("source");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("a.txt"), "x").unwrap();
    let package = temp.path().join("pack.7z");
    zip_pack(&resources, &package, &source.join("*")).unwrap();
    let program = resources.modtool_dir.clone().unwrap().join("bin/7z.exe");
    let renamed = std::process::Command::new(program)
        .arg("rn")
        .arg(&package)
        .args(["a.txt", "..\\evil.txt"])
        .output()
        .unwrap();
    assert!(renamed.status.success());
    let target = temp.path().join("deep/target");
    let error = zip_unpack(&resources, &package, &target, "*").unwrap_err();
    assert!(error.contains("not a safe package"), "{error}");
    assert!(!temp.path().join("deep/evil.txt").exists());

    fs::write(&package, "no archive").unwrap();
    assert!(zip_unpack(&resources, &package, &target, "*").is_err());

    resources.modtool_dir = Some(temp.path().to_path_buf());
    let error = zip_unpack(&resources, &package, &target, "*").unwrap_err();
    assert!(error.contains("7-Zip is missing"), "{error}");
}
