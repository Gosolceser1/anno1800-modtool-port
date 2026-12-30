use super::*;

#[test]
fn settings_show_reports_ini_and_defaults_read_only() {
    let temp = tempdir().unwrap();
    let app = temp.path().join("app");
    // Windows-1252 byte 0xE4 ("Jäger") exercises legacy encoding detection.
    let mut ini = Vec::new();
    ini.extend_from_slice(
        b"lang_gui=0\r\nlang=german\r\ngamepath=C:\\Games\\Anno 1800\r\nbase_guid=1400000123\r\nmodtool_first=1\r\nuser_name=J",
    );
    ini.push(0xE4);
    ini.extend_from_slice(b"ger\r\nunknown_key=abc\r\n<users>\r\nJ");
    ini.push(0xE4);
    ini.extend_from_slice(b"ger=1400000123\r\n</users>\r\n");
    write_file(&app.join("AssetEditor.ini"), &ini);
    let output = run_ok(&["features", "settings-show", "--app-dir", s(&app), "--json"]);
    let report = json_stdout(&output);
    assert_eq!(report["existed"], true);
    assert_eq!(report["needs_setup"], false);
    assert_eq!(report["encoding"], "Windows-1252");
    assert_eq!(report["settings"]["language"]["name"], "English");
    assert_eq!(report["settings"]["language"]["index"], 0);
    assert_eq!(report["settings"]["game_language"], "german");
    assert_eq!(
        report["settings"]["game_path"], "C:\\Games\\Anno 1800",
        "{report}"
    );
    assert_eq!(report["settings"]["base_guid"], 1400000123u64);
    assert_eq!(report["settings"]["user_name"], "Jäger");
    assert_eq!(report["settings"]["modtool_first"], true);
    assert_eq!(report["settings"]["sorter"], "_");
    assert_eq!(report["unknown_keys"], 1);
    assert_eq!(report["users_loaded"], 1);
    assert!(
        report["settings"]["users"]
            .as_array()
            .unwrap()
            .iter()
            .any(|user| user["name"] == "Jäger" && user["base_guid"] == 1400000123u64),
        "{report}"
    );
    assert!(
        report["settings"]["extra_lines"]
            .as_array()
            .unwrap()
            .iter()
            .any(|line| line == "unknown_key=abc")
    );
    assert!(
        report["config_path"]
            .as_str()
            .unwrap()
            .ends_with("AssetEditor.ini")
    );
    assert!(
        report["paths"]["source_xml_dir"]
            .as_str()
            .unwrap()
            .ends_with("source_xml")
    );
    assert_eq!(report["effective_game_language"], "english");
    assert_eq!(report["game_texts_missing"], true);

    // Text output.
    let output = run_ok(&["features", "settings-show", "--app-dir", s(&app)]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("settings:"), "{stdout}");
    assert!(stdout.contains("AssetEditor.ini"), "{stdout}");
    assert!(stdout.contains("English"), "{stdout}");

    // Missing INI: effective defaults, read-only (nothing created).
    let empty_app = temp.path().join("empty-app");
    fs::create_dir_all(&empty_app).unwrap();
    let output = run_ok(&[
        "features",
        "settings-show",
        "--app-dir",
        s(&empty_app),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["existed"], false);
    assert_eq!(report["needs_setup"], true);
    assert_eq!(report["bytes"], 0);
    assert_eq!(report["settings"]["base_guid"], 1400000000u64);
    assert_eq!(report["settings"]["language"]["name"], "German");
    assert_eq!(report["settings"]["modtool_first"], true);
    assert!(!empty_app.join("AssetEditor.ini").exists());
    assert_eq!(fs::read_dir(&empty_app).unwrap().count(), 0);

    // Malformed values fall back to defaults with warnings.
    let bad_app = temp.path().join("bad-app");
    write_file(
        &bad_app.join("AssetEditor.ini"),
        "base_guid=notanumber\r\nlang_gui=99\r\n",
    );
    let output = run_ok(&[
        "features",
        "settings-show",
        "--app-dir",
        s(&bad_app),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["existed"], true);
    assert_eq!(report["settings"]["base_guid"], 1400000000u64);
    assert!(
        !report["warnings"].as_array().unwrap().is_empty(),
        "{report}"
    );
}
