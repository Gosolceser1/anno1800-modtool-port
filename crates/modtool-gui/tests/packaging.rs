//! Names and checks of mods, and the shipped 7-Zip.

use std::fs;

use modtool_gui::data::packaging::{sanitize_mod_folder_name, zip_pack, zip_unpack};
use modtool_gui::program::resources::Resources;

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
fn editor_export_self_check_validates_modops_and_reports_lint() {
    use modtool_gui::data::packaging::validate_export_modops;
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
