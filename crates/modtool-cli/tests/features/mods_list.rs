use super::*;

#[test]
fn mods_list_reports_active_passive_source_and_find_guid() {
    let temp = tempdir().unwrap();
    let anno = temp.path().join("anno");
    let mods = anno.join("mods");
    write_file(
        &mods.join("_ProductMod/modtool.tag"),
        "[ModTool]\nProduct\n",
    );
    write_file(
        &mods.join("_ProductMod/data/config/export/main/asset/assets.xml"),
        "<ModOps><ModOp Type=\"replace\" GUID=\"1400000001\"><Asset><Template>Product</Template><Values><Standard><GUID>1400000001</GUID></Standard></Values></Asset></ModOp></ModOps>",
    );
    write_file(
        &mods.join("_ProductMod/modinfo.json"),
        r#"{"ModID":"my-mod","Version":"1.0.0","ModName":{"English":"My Mod"},"Category":{"English":"Gameplay"}}"#,
    );
    write_file(&mods.join("-PassiveMod/modtool.tag"), "[ModTool]\nItem\n");
    fs::create_dir_all(mods.join("AlienMod")).unwrap();
    write_file(&mods.join("TaggedEmpty/modtool.tag"), "[ModTool]\n\n");
    write_file(
        &mods.join("TaggedEmpty/data/config/export/main/asset/assets.xml"),
        "<ModOps><ModOp Type=\"replace\" GUID=\"1400000005\"><Asset><Template>FactoryBuilding7</Template><Values><Standard><GUID>1400000005</GUID></Standard></Values></Asset></ModOp></ModOps>",
    );
    write_file(&mods.join("0fert_Test/modtool.tag"), "[ModTool]\nProduct\n");

    let output = run_ok(&["features", "mods-list", "--anno-dir", s(&anno), "--json"]);
    let report = json_stdout(&output);
    assert_eq!(report["mode"], 0);
    assert_eq!(report["modtool_first"], true);
    assert_eq!(report["sorter"], "_");
    let active = report["lists"]["active"].as_array().unwrap();
    let names: Vec<&str> = active
        .iter()
        .map(|entry| entry["folder_name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"_ProductMod"), "{names:?}");
    assert!(names.contains(&"AlienMod"), "{names:?}");
    assert!(names.contains(&"TaggedEmpty"), "{names:?}");
    assert!(names.contains(&"0fert_Test"), "{names:?}");
    assert!(!names.contains(&"-PassiveMod"), "{names:?}");
    let passive = report["lists"]["passive"].as_array().unwrap();
    assert_eq!(passive.len(), 1);
    assert_eq!(passive[0]["folder_name"], "-PassiveMod");
    assert_eq!(passive[0]["origin"], "ModTool");
    assert_eq!(passive[0]["content_type"], "Item");
    assert_eq!(report["lists"]["source"], Value::Null);

    let entry = |folder: &str| -> &Value {
        active
            .iter()
            .find(|entry| entry["folder_name"] == folder)
            .unwrap_or_else(|| panic!("missing entry {folder}"))
    };
    let product = entry("_ProductMod");
    assert_eq!(product["origin"], "ModTool");
    assert_eq!(product["content_type"], "Product");
    assert_eq!(product["read_tag"], "Product");
    assert_eq!(product["has_assets_xml"], true);
    assert_eq!(product["list_icon"], "lv_mod.bmp");
    assert_eq!(product["tag"]["first_line"], "[ModTool]");
    assert_eq!(product["tag"]["content_type"], "Product");
    assert_eq!(product["tag"]["line_count"], 2);
    assert_eq!(product["modinfo"]["mod_id"], "my-mod");
    assert_eq!(product["modinfo"]["name"], "My Mod");
    assert_eq!(product["modinfo"]["category"], "Gameplay");

    let alien = entry("AlienMod");
    assert_eq!(alien["origin"], "Alien");
    assert_eq!(alien["content_type"], "");
    assert_eq!(alien["has_assets_xml"], false);
    assert_eq!(alien["list_icon"], "lv_mod_ALIEN.bmp");
    assert_eq!(alien["tag"], Value::Null);
    assert_eq!(alien["modinfo"], Value::Null);

    // Empty second tag line falls back to the assets.xml template.
    let tagged = entry("TaggedEmpty");
    assert_eq!(tagged["origin"], "ModTool");
    assert_eq!(tagged["content_type"], "FactoryBuilding7");

    // sorter("_") only overrides `_0fert_*`; plain `0fert_*` stays "Product".
    assert_eq!(entry("0fert_Test")["content_type"], "Product");
    let output = run_ok(&[
        "features",
        "mods-list",
        "--anno-dir",
        s(&anno),
        "--modtool-first",
        "false",
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["modtool_first"], false);
    assert_eq!(report["sorter"], "");
    let active = report["lists"]["active"].as_array().unwrap();
    let fert = active
        .iter()
        .find(|entry| entry["folder_name"] == "0fert_Test")
        .unwrap();
    assert_eq!(fert["content_type"], "Fertility");

    // Text output.
    let output = run_ok(&["features", "mods-list", "--anno-dir", s(&anno)]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("active:"), "{stdout}");
    assert!(stdout.contains("passive: 1 mod folder(s)"), "{stdout}");
    assert!(stdout.contains("_ProductMod"), "{stdout}");

    // Modes 1, 2 and 3.
    let output = run_ok(&[
        "features",
        "mods-list",
        "--anno-dir",
        s(&anno),
        "--mode",
        "1",
        "--json",
    ]);
    assert_eq!(json_stdout(&output)["lists"]["passive"], Value::Null);
    let output = run_ok(&[
        "features",
        "mods-list",
        "--anno-dir",
        s(&anno),
        "--mode",
        "2",
        "--json",
    ]);
    assert_eq!(json_stdout(&output)["lists"]["active"], Value::Null);

    let source_root = temp.path().join("source-mods");
    write_file(
        &source_root.join("SrcMod/modtool.tag"),
        "[ModTool]\nProduct\n",
    );
    let output = run_ok(&[
        "features",
        "mods-list",
        "--mode",
        "3",
        "--root",
        s(&source_root),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["lists"]["active"], Value::Null);
    assert_eq!(report["lists"]["passive"], Value::Null);
    assert_eq!(report["lists"]["source"][0]["folder_name"], "SrcMod");
    assert_eq!(report["lists"]["source"][0]["content_type"], "Product");

    // MODFIND: search <anno>/mods or an explicit --root.
    let output = run_ok(&[
        "features",
        "mods-list",
        "--anno-dir",
        s(&anno),
        "--find-guid",
        "1400000001",
        "--json",
    ]);
    let found = json_stdout(&output);
    assert_eq!(found["query"], "1400000001");
    assert_eq!(found["count"], 1);
    assert_eq!(found["matches"][0], "_ProductMod");
    let output = run_ok(&[
        "features",
        "mods-list",
        "--root",
        s(&mods),
        "--find-guid",
        "1400000005",
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("mod-find: 1 match(es)"), "{stdout}");
    assert!(stdout.contains("TaggedEmpty"), "{stdout}");

    // Errors.
    let stderr = run_err(&["features", "mods-list"]);
    assert!(stderr.contains("--anno-dir"), "{stderr}");
    let stderr = run_err(&["features", "mods-list", "--mode", "3"]);
    assert!(stderr.contains("--mode 3 requires --root"), "{stderr}");
    let stderr = run_err(&["features", "mods-list", "--find-guid", "1"]);
    assert!(
        stderr.contains("--find-guid requires --root or --anno-dir"),
        "{stderr}"
    );
    let stderr = run_err(&[
        "features",
        "mods-list",
        "--anno-dir",
        s(&temp.path().join("missing-anno")),
    ]);
    assert!(stderr.contains("not a directory"), "{stderr}");
}
