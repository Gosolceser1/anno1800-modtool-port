use super::*;

#[test]
fn translation_refresh_cli_loads_mod_texts_and_reports() {
    let scratch = cli_scratch_dir();
    let root = scratch.path().join("new_mods");
    write_file(
        &root.join("_mod_a/data/config/gui/texts_english.xml"),
        "<TextExport><Texts>\
         <Text><GUID>500</GUID><Text>Hello</Text></Text>\
         <Text><GUID>1400000001</GUID><Text>Mod Name</Text></Text>\
         </Texts></TextExport>",
    );
    write_file(
        &root.join("_mod_a/data/config/gui/texts_german.xml"),
        "<TextExport><Texts>\
         <Text><GUID>500</GUID><Text>Hallo</Text></Text>\
         <Text><GUID>1400000001</GUID><Text>Mod Name DE</Text></Text>\
         </Texts></TextExport>",
    );
    let mod_b_texts = "<TextExport><Texts>\
         <Text><GUID>500</GUID><Text>Hello override</Text></Text>\
         <Text><GUID>600</GUID><Text>[AssetData(500) Text]</Text></Text>\
         <Text><GUID></GUID><Text>Empty guid</Text></Text>\
         <Text><GUID>700</GUID></Text>\
         </Texts></TextExport>";
    write_file(
        &root.join("_mod_b/data/config/gui/texts_english.xml"),
        mod_b_texts,
    );
    write_file(
        &root.join("_mod_empty/data/config/export/main/asset/assets.xml"),
        "<ModOps/>",
    );
    write_file(
        &root.join("-disabled/data/config/gui/texts_english.xml"),
        "<TextExport><Texts><Text><GUID>701</GUID><Text>Disabled</Text></Text></Texts></TextExport>",
    );
    write_file(
        &root.join(".hidden/data/config/gui/texts_english.xml"),
        "<TextExport><Texts><Text><GUID>702</GUID><Text>Hidden</Text></Text></Texts></TextExport>",
    );
    write_file(&root.join("notes.txt"), "not a folder");

    // Default scan: 3 folders (enabled dirs), 2 loaded, 1 missing; _mod_b
    // overrides GUID 500 and resolves one [AssetData] placeholder.
    let output = run_ok(&[
        "features",
        "translation-refresh",
        "--root",
        s(&root),
        "--game-language",
        "english",
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["root"].as_str().unwrap(), s(&root));
    assert_eq!(report["direct"], false);
    assert_eq!(report["game_language"], "english");
    assert_eq!(report["texts_file"], Value::Null);
    assert_eq!(report["seeded_entries"], 0);
    assert_eq!(report["dictionary_entries"], 3);
    assert_eq!(report["folders_scanned"], 3);
    assert_eq!(report["files_loaded"], 2);
    assert_eq!(report["missing_files"], 1);
    assert_eq!(report["errors"].as_array().unwrap().len(), 0);
    assert_eq!(report["entries_updated"], 4);
    assert_eq!(report["replaced_existing"], 1);
    assert_eq!(report["skipped_entries"], 2);
    assert_eq!(report["asset_data_replaced"], 1);
    assert_eq!(report["used_guids"], serde_json::json!(["1400000001"]));

    // Text output carries all requested counters.
    let output = run_ok(&[
        "features",
        "translation-refresh",
        "--root",
        s(&root),
        "--game-language",
        "english",
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("translation-refresh:"), "{stdout}");
    assert!(stdout.contains("3 folder(s) scanned"), "{stdout}");
    assert!(
        stdout.contains("2 loaded, 1 missing, 0 error(s)"),
        "{stdout}"
    );
    assert!(
        stdout.contains("4 updated, 1 replaced existing, 2 skipped, 1 asset replacement(s)"),
        "{stdout}"
    );
    assert!(stdout.contains("new GUIDs (1): 1400000001"), "{stdout}");

    // German picks texts_german.xml only.
    let output = run_ok(&[
        "features",
        "translation-refresh",
        "--root",
        s(&root),
        "--game-language",
        "german",
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["game_language"], "german");
    assert_eq!(report["folders_scanned"], 3);
    assert_eq!(report["files_loaded"], 1);
    assert_eq!(report["missing_files"], 2);
    assert_eq!(report["entries_updated"], 2);
    assert_eq!(report["replaced_existing"], 0);
    assert_eq!(report["used_guids"], serde_json::json!(["1400000001"]));
    assert_eq!(report["dictionary_entries"], 2);

    // --direct treats the root as a single mod folder ($DIRECT = 1).
    let output = run_ok(&[
        "features",
        "translation-refresh",
        "--root",
        s(&root.join("_mod_a")),
        "--direct",
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["direct"], true);
    assert_eq!(report["folders_scanned"], 1);
    assert_eq!(report["files_loaded"], 1);
    assert_eq!(report["missing_files"], 0);
    assert_eq!(report["entries_updated"], 2);

    // --texts seeds the dictionary, so overridden keys count as replaced.
    let game_texts = scratch.path().join("texts_english.xml");
    write_file(
        &game_texts,
        "<Texts>\
         <Text><GUID>500</GUID><Text>Original</Text></Text>\
         <Text><GUID>999</GUID><Text>Only game</Text></Text>\
         </Texts>",
    );
    let output = run_ok(&[
        "features",
        "translation-refresh",
        "--root",
        s(&root),
        "--texts",
        s(&game_texts),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["texts_file"].as_str().unwrap(), s(&game_texts));
    assert_eq!(report["seeded_entries"], 2);
    assert_eq!(report["dictionary_entries"], 4);
    assert_eq!(report["entries_updated"], 4);
    assert_eq!(report["replaced_existing"], 2);

    // --app-dir derives <app-dir>/new_mods and seeds from source_xml.
    let app = scratch.path().join("app");
    write_file(
        &app.join("new_mods/_app_mod/data/config/gui/texts_english.xml"),
        "<TextExport><Texts><Text><GUID>800</GUID><Text>App mod</Text></Text></Texts></TextExport>",
    );
    write_file(
        &app.join("source_xml/texts_english.xml"),
        "<Texts><Text><GUID>500</GUID><Text>Original</Text></Text></Texts>",
    );
    let output = run_ok(&[
        "features",
        "translation-refresh",
        "--app-dir",
        s(&app),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["root"].as_str().unwrap(), s(&app.join("new_mods")));
    assert_eq!(
        report["texts_file"].as_str().unwrap(),
        s(&app.join("source_xml").join("texts_english.xml"))
    );
    assert_eq!(report["seeded_entries"], 1);
    assert_eq!(report["dictionary_entries"], 2);
    assert_eq!(report["folders_scanned"], 1);
    assert_eq!(report["files_loaded"], 1);
    assert_eq!(report["entries_updated"], 1);
    assert_eq!(report["replaced_existing"], 0);

    // --anno-dir derives <anno-dir>/mods without seeding game texts.
    let anno = scratch.path().join("Anno1800");
    write_file(
        &anno.join("mods/_anno_mod/data/config/gui/texts_english.xml"),
        "<TextExport><Texts><Text><GUID>801</GUID><Text>Anno mod</Text></Text></Texts></TextExport>",
    );
    let output = run_ok(&[
        "features",
        "translation-refresh",
        "--anno-dir",
        s(&anno),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["root"].as_str().unwrap(), s(&anno.join("mods")));
    assert_eq!(report["texts_file"], Value::Null);
    assert_eq!(report["folders_scanned"], 1);
    assert_eq!(report["files_loaded"], 1);
    assert_eq!(report["dictionary_entries"], 1);

    // Malformed language file: reported in errors, remaining folders load.
    let bad_root = scratch.path().join("bad_new_mods");
    write_file(
        &bad_root.join("_good/data/config/gui/texts_english.xml"),
        "<TextExport><Texts><Text><GUID>802</GUID><Text>Good</Text></Text></Texts></TextExport>",
    );
    write_file(
        &bad_root.join("_bad/data/config/gui/texts_english.xml"),
        "<!DOCTYPE TextExport [<!ENTITY x \"y\">]><TextExport/>",
    );
    let output = run_ok(&[
        "features",
        "translation-refresh",
        "--root",
        s(&bad_root),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["folders_scanned"], 2);
    assert_eq!(report["files_loaded"], 1);
    assert_eq!(report["errors"].as_array().unwrap().len(), 1);
    assert!(
        report["errors"][0]["path"]
            .as_str()
            .unwrap()
            .contains("_bad")
    );
    assert!(!report["errors"][0]["message"].as_str().unwrap().is_empty());
    let stdout = String::from_utf8_lossy(
        &run_ok(&["features", "translation-refresh", "--root", s(&bad_root)]).stdout,
    )
    .into_owned();
    assert!(stdout.contains("error:"), "{stdout}");

    // Edge/error inputs.
    assert!(
        run_err(&["features", "translation-refresh"]).contains("one of --root"),
        "missing root flags must error"
    );
    assert!(
        run_err(&[
            "features",
            "translation-refresh",
            "--root",
            s(&scratch.path().join("missing")),
        ])
        .contains("mod folder root not found")
    );
    assert!(
        run_err(&[
            "features",
            "translation-refresh",
            "--root",
            s(&root),
            "--game-language",
            "bad/lang",
        ])
        .contains("invalid --game-language")
    );
    assert!(
        run_err(&[
            "features",
            "translation-refresh",
            "--root",
            s(&root),
            "--texts",
            s(&scratch.path().join("missing_texts.xml")),
        ])
        .contains("texts file not found")
    );
    assert!(
        run_err(&[
            "features",
            "translation-refresh",
            "--app-dir",
            s(&scratch.path().join("missing_app")),
        ])
        .contains("app folder not found")
    );
    assert!(
        run_err(&[
            "features",
            "translation-refresh",
            "--anno-dir",
            s(&scratch.path().join("missing_anno")),
        ])
        .contains("Anno folder is not a directory")
    );

    // Read-only: mod language files are untouched.
    assert_eq!(
        fs::read_to_string(root.join("_mod_b/data/config/gui/texts_english.xml")).unwrap(),
        mod_b_texts
    );
}
