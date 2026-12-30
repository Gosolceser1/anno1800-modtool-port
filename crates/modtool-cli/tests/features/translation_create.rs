use super::*;

#[test]
fn translation_create_and_rows_roundtrip() {
    let temp = tempdir().unwrap();
    let app = temp.path().join("app");
    let seed_path = app.join("res/trans_ger.xml");
    write_file(
        &seed_path,
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<Translations>\n\t<Item>\n\t\t<gui>File</gui>\n\t\t<trans>Datei</trans>\n\t</Item>\n\t<Item>\n\t\t<gui>Close</gui>\n\t\t<trans>Schließen</trans>\n\t</Item>\n</Translations>\n",
    );
    let out = temp.path().join("out/trans_eng.xml");

    let output = run_ok(&[
        "features",
        "translation-create",
        "--app-dir",
        s(&app),
        "--out",
        s(&out),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["created"], true);
    assert_eq!(report["added"], 2);
    assert_eq!(report["already_present"], 0);
    assert_eq!(report["seed_gui_entries"], 2);
    let text = fs::read_to_string(&out).unwrap();
    assert!(text.contains("<gui>File</gui>"), "{text}");
    assert!(text.contains("<gui>Close</gui>"), "{text}");
    assert!(text.contains("<trans>File</trans>"), "{text}");
    assert!(app.join("res/trans_ger.xml").is_file(), "seed untouched");

    // Rows of the freshly generated file: untranslated GUIs map to themselves.
    let output = run_ok(&["features", "translation-rows", s(&out), "--json"]);
    let rows = json_stdout(&output);
    assert_eq!(rows["count"], 2);
    assert_eq!(rows["rows"][0]["gui"], "File");
    assert_eq!(rows["rows"][0]["trans"], "File");
    assert_eq!(rows["rows"][1]["gui"], "Close");
    assert_eq!(rows["rows"][1]["trans"], "Close");

    // Text output.
    let output = run_ok(&["features", "translation-rows", s(&out)]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("translation-rows: 2 row(s)"), "{stdout}");
    assert!(stdout.contains("File\tFile"), "{stdout}");
    let output = run_ok(&[
        "features",
        "translation-create",
        "--app-dir",
        s(&app),
        "--out",
        s(&temp.path().join("out/trans_fra.xml")),
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("translation-create: created"), "{stdout}");

    // Existing target requires --overwrite; completing it adds nothing.
    let stderr = run_err(&[
        "features",
        "translation-create",
        "--app-dir",
        s(&app),
        "--out",
        s(&out),
    ]);
    assert!(stderr.contains("output file already exists"), "{stderr}");
    let output = run_ok(&[
        "features",
        "translation-create",
        "--app-dir",
        s(&app),
        "--out",
        s(&out),
        "--overwrite",
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["created"], false);
    assert_eq!(report["added"], 0);
    assert_eq!(report["already_present"], 2);

    // Partial existing target: only the missing GUI is appended and the
    // existing translation is preserved.
    let partial = temp.path().join("partial.xml");
    write_file(
        &partial,
        "<?xml version=\"1.0\"?>\n<Translations>\n\t<Item>\n\t\t<gui>File</gui>\n\t\t<trans>Fichier</trans>\n\t</Item>\n</Translations>\n",
    );
    let output = run_ok(&[
        "features",
        "translation-create",
        "--seed",
        s(&seed_path),
        "--out",
        s(&partial),
        "--overwrite",
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["created"], false);
    assert_eq!(report["added"], 1);
    assert_eq!(report["already_present"], 1);
    let rows = json_stdout(&run_ok(&[
        "features",
        "translation-rows",
        s(&partial),
        "--json",
    ]));
    assert_eq!(rows["rows"][0]["gui"], "File");
    assert_eq!(rows["rows"][0]["trans"], "Fichier");
    assert_eq!(rows["rows"][1]["gui"], "Close");
    assert_eq!(rows["rows"][1]["trans"], "Close");

    // Output guards: never write into the seed/app tree.
    let stderr = run_err(&[
        "features",
        "translation-create",
        "--app-dir",
        s(&app),
        "--out",
        s(&seed_path),
        "--overwrite",
    ]);
    assert!(
        stderr.contains("refusing to write into the input tree"),
        "{stderr}"
    );
    let stderr = run_err(&[
        "features",
        "translation-create",
        "--app-dir",
        s(&app),
        "--out",
        s(&app.join("trans_new.xml")),
    ]);
    assert!(
        stderr.contains("refusing to write into the input app tree"),
        "{stderr}"
    );
    assert!(!app.join("trans_new.xml").exists());

    // Error paths.
    let stderr = run_err(&[
        "features",
        "translation-create",
        "--out",
        s(&temp.path().join("out/x.xml")),
    ]);
    assert!(stderr.contains("--seed"), "{stderr}");
    let stderr = run_err(&[
        "features",
        "translation-create",
        "--seed",
        s(&temp.path().join("missing.xml")),
        "--out",
        s(&temp.path().join("out/y.xml")),
    ]);
    assert!(
        stderr.contains("seed translation file not found"),
        "{stderr}"
    );
    let empty_seed = temp.path().join("empty_seed.xml");
    write_file(&empty_seed, "<Translations></Translations>");
    let stderr = run_err(&[
        "features",
        "translation-create",
        "--seed",
        s(&empty_seed),
        "--out",
        s(&temp.path().join("out/z.xml")),
    ]);
    assert!(
        stderr.contains("cannot create translation file"),
        "{stderr}"
    );
    let stderr = run_err(&[
        "features",
        "translation-rows",
        s(&temp.path().join("missing.xml")),
    ]);
    assert!(stderr.contains("translation file not found"), "{stderr}");
    let bad = temp.path().join("bad.xml");
    write_file(&bad, "<!DOCTYPE Translations><Translations></Translations>");
    let stderr = run_err(&["features", "translation-rows", s(&bad)]);
    assert!(stderr.contains("cannot load GUI translations"), "{stderr}");
}

#[test]
fn translation_reset_uses_legacy_seed_and_guards_outputs() {
    let temp = tempdir().unwrap();
    let app = temp.path().join("app");
    let seed_path = app.join("res").join("trans_ger.xml");
    let seed_xml = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<Translations>\n\t<Item>\n\t\t<gui>File</gui>\n\t\t<trans>Datei</trans>\n\t</Item>\n\t<Item>\n\t\t<gui>Close</gui>\n\t\t<trans>Schließen</trans>\n\t</Item>\n</Translations>\n";
    write_file(&seed_path, seed_xml);

    // German reset copies the legacy seed bytes byte-for-byte.
    let out_ger = temp.path().join("out/trans_ger.xml");
    let report = json_stdout(&run_ok(&[
        "features",
        "translation-reset",
        "--app-dir",
        s(&app),
        "--out",
        s(&out_ger),
        "--json",
    ]));
    assert_eq!(report["out"].as_str().unwrap(), s(&out_ger));
    assert_eq!(report["seed"].as_str().unwrap(), s(&seed_path));
    assert_eq!(report["language"], "ger");
    assert_eq!(report["language_name"], "German");
    assert_eq!(report["replaced_existing"], false);
    assert_eq!(report["copied_legacy_seed"], true);
    assert_eq!(report["added"], 0);
    assert_eq!(fs::read(&out_ger).unwrap(), seed_xml.as_bytes());

    // Non-German reset discards edits and rebuilds a fresh skeleton.
    let out_eng = temp.path().join("out/trans_eng.xml");
    write_file(
        &out_eng,
        "<Translations><Item><gui>File</gui><trans>Fichier</trans></Item><Item><gui>Custom</gui><trans>X</trans></Item></Translations>",
    );
    let stderr = run_err(&[
        "features",
        "translation-reset",
        "--seed",
        s(&seed_path),
        "--out",
        s(&out_eng),
    ]);
    assert!(stderr.contains("output file already exists"), "{stderr}");
    let report = json_stdout(&run_ok(&[
        "features",
        "translation-reset",
        "--seed",
        s(&seed_path),
        "--out",
        s(&out_eng),
        "--overwrite",
        "--json",
    ]));
    assert_eq!(report["language"], "eng");
    assert_eq!(report["language_name"], "English");
    assert_eq!(report["replaced_existing"], true);
    assert_eq!(report["copied_legacy_seed"], false);
    assert_eq!(report["added"], 2);
    let text = fs::read_to_string(&out_eng).unwrap();
    assert!(text.contains("<gui>File</gui>"), "{text}");
    assert!(text.contains("<trans>File</trans>"), "{text}");
    assert!(text.contains("<gui>Close</gui>"), "{text}");
    assert!(!text.contains("Fichier"), "{text}");
    assert!(!text.contains("Custom"), "{text}");

    // Explicit --lang works when the output name has no trans_<suffix>.xml form.
    let custom_out = temp.path().join("out/custom.xml");
    let report = json_stdout(&run_ok(&[
        "features",
        "translation-reset",
        "--seed",
        s(&seed_path),
        "--out",
        s(&custom_out),
        "--lang",
        "eng",
        "--json",
    ]));
    assert_eq!(report["language"], "eng");
    assert_eq!(report["copied_legacy_seed"], false);
    assert_eq!(report["added"], 2);

    // Text output.
    let output = run_ok(&[
        "features",
        "translation-reset",
        "--app-dir",
        s(&app),
        "--out",
        s(&out_ger),
        "--overwrite",
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("translation-reset: replaced"), "{stdout}");
    assert!(stdout.contains("legacy German seed copy"), "{stdout}");
    let output = run_ok(&[
        "features",
        "translation-reset",
        "--seed",
        s(&seed_path),
        "--out",
        s(&out_eng),
        "--overwrite",
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("translation-reset: reset"), "{stdout}");
    assert!(stdout.contains("eng, 2 seeded GUI entries"), "{stdout}");

    // Guards: never write into the seed/app-dir tree.
    let stderr = run_err(&[
        "features",
        "translation-reset",
        "--seed",
        s(&seed_path),
        "--out",
        s(&seed_path),
        "--overwrite",
    ]);
    assert!(
        stderr.contains("refusing to write into the input tree"),
        "{stderr}"
    );
    let app_out = app.join("trans_eng.xml");
    let stderr = run_err(&[
        "features",
        "translation-reset",
        "--app-dir",
        s(&app),
        "--out",
        s(&app_out),
    ]);
    assert!(
        stderr.contains("refusing to write into the input app tree"),
        "{stderr}"
    );
    assert!(!app_out.exists());
    assert_eq!(fs::read(&seed_path).unwrap(), seed_xml.as_bytes());

    // Errors and validation.
    let stderr = run_err(&[
        "features",
        "translation-reset",
        "--out",
        s(&temp.path().join("out/trans_eng.xml")),
    ]);
    assert!(
        stderr.contains("--seed <trans_ger.xml> or --app-dir"),
        "{stderr}"
    );
    let stderr = run_err(&[
        "features",
        "translation-reset",
        "--seed",
        s(&temp.path().join("missing/trans_ger.xml")),
        "--out",
        s(&temp.path().join("out/trans_eng.xml")),
    ]);
    assert!(
        stderr.contains("seed translation file not found"),
        "{stderr}"
    );
    let wrong_name = temp.path().join("seed/other.xml");
    write_file(&wrong_name, seed_xml);
    let stderr = run_err(&[
        "features",
        "translation-reset",
        "--seed",
        s(&wrong_name),
        "--out",
        s(&temp.path().join("out/trans_eng.xml")),
    ]);
    assert!(
        stderr.contains("legacy German seed file name trans_ger.xml"),
        "{stderr}"
    );
    let stderr = run_err(&[
        "features",
        "translation-reset",
        "--seed",
        s(&seed_path),
        "--out",
        s(&temp.path().join("out/lang.xml")),
    ]);
    assert!(stderr.contains("cannot infer target language"), "{stderr}");
    let stderr = run_err(&[
        "features",
        "translation-reset",
        "--seed",
        s(&seed_path),
        "--out",
        s(&temp.path().join("out/trans_eng.xml")),
        "--lang",
        "bogus",
    ]);
    assert!(stderr.contains("invalid --lang"), "{stderr}");
    let dir_out = temp.path().join("dir-out/trans_eng.xml");
    fs::create_dir_all(&dir_out).unwrap();
    let stderr = run_err(&[
        "features",
        "translation-reset",
        "--seed",
        s(&seed_path),
        "--out",
        s(&dir_out),
    ]);
    assert!(stderr.contains("output path is a directory"), "{stderr}");
    let empty_seed_dir = temp.path().join("empty-seed");
    let empty_seed = empty_seed_dir.join("trans_ger.xml");
    write_file(&empty_seed, "<Translations></Translations>");
    let stderr = run_err(&[
        "features",
        "translation-reset",
        "--seed",
        s(&empty_seed),
        "--out",
        s(&temp.path().join("out2/trans_eng.xml")),
    ]);
    assert!(stderr.contains("cannot reset translation file"), "{stderr}");
}
