use super::*;

#[test]
fn mods_anno_cli_lists_sorted_mods_and_filters() {
    let scratch = cli_scratch_dir();
    let anno = scratch.path().join("Anno1800");
    let mods = anno.join("mods");
    write_file(&mods.join("ModB/modtool.tag"), "[ModTool]\nProduct\n");
    fs::create_dir_all(mods.join("modA")).unwrap();
    write_file(&mods.join("_ModC/modtool.tag"), "[ModTool]\nItem\n");
    fs::create_dir_all(mods.join("EmptyMod")).unwrap();
    write_file(&mods.join("CaseMod/MODTOOL.TAG"), "[ModTool]\nFarm\n");
    write_file(&mods.join("-disabled/modtool.tag"), "[ModTool]\nItem\n");
    write_file(&mods.join(".hidden/modtool.tag"), "[ModTool]\nItem\n");
    write_file(&mods.join("loose.txt"), "plain file entry");
    write_file(&mods.join("-disabled.txt"), "hidden by dash");
    write_file(&mods.join(".hidden.txt"), "hidden by dot");

    let expected_all =
        serde_json::json!(["CaseMod", "EmptyMod", "loose.txt", "modA", "ModB", "_ModC"]);
    let expected_tagged = serde_json::json!(["CaseMod", "ModB", "_ModC"]);
    let expected_untagged = serde_json::json!(["EmptyMod", "loose.txt", "modA"]);

    // Default filter is all (anno_mods): hidden/disabled entries are skipped.
    let output = run_ok(&["features", "mods-anno", "--anno-dir", s(&anno), "--json"]);
    let report = json_stdout(&output);
    assert_eq!(report["anno_dir"].as_str().unwrap(), s(&anno));
    assert_eq!(report["mods_dir"].as_str().unwrap(), s(&mods));
    assert_eq!(report["mods_dir_exists"], true);
    assert_eq!(report["filter"], "all");
    assert_eq!(report["filter_type"], 0);
    assert_eq!(report["count"], 6);
    assert_eq!(report["mods"], expected_all);

    let output = run_ok(&[
        "features",
        "mods-anno",
        "--anno-dir",
        s(&anno),
        "--filter",
        "tagged",
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["filter"], "tagged");
    assert_eq!(report["filter_type"], 1);
    assert_eq!(report["count"], 3);
    assert_eq!(report["mods"], expected_tagged);

    let output = run_ok(&[
        "features",
        "mods-anno",
        "--anno-dir",
        s(&anno),
        "--filter",
        "untagged",
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["filter"], "untagged");
    assert_eq!(report["filter_type"], 2);
    assert_eq!(report["count"], 3);
    assert_eq!(report["mods"], expected_untagged);

    // Filter names are case-insensitive.
    let output = run_ok(&[
        "features",
        "mods-anno",
        "--anno-dir",
        s(&anno),
        "--filter",
        "TAGGED",
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["filter"], "tagged");
    assert_eq!(report["mods"], expected_tagged);

    // Text output lists sorted names.
    let output = run_ok(&["features", "mods-anno", "--anno-dir", s(&anno)]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains(&format!(
            "mods-anno: 6 mod(s) in {} (filter all)",
            mods.display()
        )),
        "{stdout}"
    );
    assert!(stdout.contains("  _ModC"), "{stdout}");
    assert!(stdout.contains("  ModB"), "{stdout}");

    // Existing anno folder without a mods directory: empty list, no error.
    let no_mods = scratch.path().join("NoMods");
    fs::create_dir_all(&no_mods).unwrap();
    let output = run_ok(&["features", "mods-anno", "--anno-dir", s(&no_mods), "--json"]);
    let report = json_stdout(&output);
    assert_eq!(report["mods_dir_exists"], false);
    assert_eq!(report["count"], 0);
    assert_eq!(report["mods"], serde_json::json!([]));
    let output = run_ok(&["features", "mods-anno", "--anno-dir", s(&no_mods)]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("mods folder missing"), "{stdout}");

    // Edge/error inputs.
    assert!(
        run_err(&[
            "features",
            "mods-anno",
            "--anno-dir",
            s(&scratch.path().join("missing_anno")),
        ])
        .contains("Anno folder is not a directory")
    );
    assert!(
        run_err(&[
            "features",
            "mods-anno",
            "--anno-dir",
            s(&anno),
            "--filter",
            "weird",
        ])
        .contains("unknown --filter")
    );
}
