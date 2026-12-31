use super::*;

#[test]
fn regions_show_cli_reports_raw_translated_and_region_numbers() {
    let scratch = cli_scratch_dir();
    let app = scratch.path().join("app");
    let cache = app.join("Temp").join("regions.cache");
    let gui_file = app.join("local").join("trans_ger.xml");
    write_file(
        &cache,
        "1010017->Moderate;Colony01\n\
         1010343->Arctic;Africa\n\
         102->Moderate\n\
         0->Moderate\n\
         bad line without arrow\n",
    );
    let editor_files = app.join("EditorFiles");
    let t_all = editor_files.join("_tAll");
    let wrapper = t_all.join("1010017 [Kartoffel].xml");
    let mod_wrapper = t_all.join("1010017 [Kartoffel_MOD].xml");
    write_file(&wrapper, "<ModOps/>");
    write_file(&mod_wrapper, "<ModOps/>");
    write_file(
        &gui_file,
        "<Translations>\
         <Item><gui>Moderate</gui><trans>Alte Welt</trans></Item>\
         <Item><gui>Colony01</gui><trans>Neue Welt</trans></Item>\
         <Item><gui>Arctic</gui><trans>Arktis</trans></Item>\
         <Item><gui>Africa</gui><trans>Enbesa</trans></Item>\
         </Translations>",
    );

    let output = run_ok(&[
        "features",
        "regions-show",
        "1010017",
        "1010343",
        "102",
        "missing",
        "--app-dir",
        s(&app),
        "--lang",
        "ger",
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["cache"].as_str().unwrap(), s(&cache));
    assert_eq!(report["entries"], 4);
    assert_eq!(report["editor_files"], Value::Null);
    assert_eq!(report["t_all"].as_str().unwrap(), s(&t_all));
    assert_eq!(report["gui_trans"].as_str().unwrap(), s(&gui_file));
    assert_eq!(report["translations_loaded"], true);
    assert_eq!(report["prefer_mods"], false);
    assert_eq!(report["count"], 4);
    let results = report["results"].as_array().unwrap();

    assert_eq!(results[0]["query"], "1010017");
    assert_eq!(results[0]["found"], true);
    assert_eq!(results[0]["raw"], "Moderate;Colony01");
    assert_eq!(results[0]["translated"], "Alte Welt, Neue Welt");
    assert_eq!(
        results[0]["regions"],
        serde_json::json!(["Moderate", "Colony01"])
    );
    assert_eq!(results[0]["region_number"], 2);

    assert_eq!(results[1]["query"], "1010343");
    assert_eq!(results[1]["raw"], "Arctic;Africa");
    assert_eq!(results[1]["translated"], "Arktis, Enbesa");
    assert_eq!(
        results[1]["regions"],
        serde_json::json!(["Arctic", "Africa"])
    );
    assert_eq!(results[1]["region_number"], 4);

    assert_eq!(results[2]["query"], "102");
    assert_eq!(results[2]["raw"], "Moderate");
    assert_eq!(results[2]["translated"], "Alte Welt");
    assert_eq!(results[2]["region_number"], 1);

    assert_eq!(results[3]["query"], "missing");
    assert_eq!(results[3]["found"], false);
    assert_eq!(results[3]["raw"], "");
    assert_eq!(results[3]["translated"], "");
    assert_eq!(results[3]["regions"], serde_json::json!([]));
    assert_eq!(results[3]["region_number"], 0);

    // Without --lang/--gui-trans the translated form is the raw names joined
    // with ", ".
    let output = run_ok(&[
        "features",
        "regions-show",
        "1010017",
        "--app-dir",
        s(&app),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["translations_loaded"], false);
    assert_eq!(report["gui_trans"], Value::Null);
    assert_eq!(report["results"][0]["raw"], "Moderate;Colony01");
    assert_eq!(report["results"][0]["translated"], "Moderate, Colony01");
    assert_eq!(report["results"][0]["region_number"], 2);

    // Explicit --gui-trans works without --app-dir when --cache is given.
    let output = run_ok(&[
        "features",
        "regions-show",
        "1010343",
        "--cache",
        s(&cache),
        "--gui-trans",
        s(&gui_file),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["t_all"], Value::Null);
    assert_eq!(report["editor_files"], Value::Null);
    assert_eq!(report["translations_loaded"], true);
    assert_eq!(report["results"][0]["raw"], "Arctic;Africa");
    assert_eq!(report["results"][0]["translated"], "Arktis, Enbesa");
    assert_eq!(report["results"][0]["region_number"], 4);

    // Path-keyed cache: get_region resolves _tAll wrappers and prefer_mods
    // switches to the *_MOD].xml wrapper.
    let path_cache = scratch.path().join("path_regions.cache");
    write_file(
        &path_cache,
        format!(
            "{}->Moderate\n{}->Arctic\n",
            wrapper.display(),
            mod_wrapper.display()
        ),
    );
    let output = run_ok(&[
        "features",
        "regions-show",
        "1010017",
        "--cache",
        s(&path_cache),
        "--editor-files",
        s(&editor_files),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["editor_files"].as_str().unwrap(), s(&editor_files));
    assert_eq!(report["t_all"].as_str().unwrap(), s(&t_all));
    assert_eq!(report["results"][0]["raw"], "Moderate");
    assert_eq!(report["results"][0]["region_number"], 1);
    let output = run_ok(&[
        "features",
        "regions-show",
        "1010017",
        "--cache",
        s(&path_cache),
        "--editor-files",
        s(&editor_files),
        "--prefer-mods",
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["prefer_mods"], true);
    assert_eq!(report["results"][0]["raw"], "Arctic");
    assert_eq!(report["results"][0]["region_number"], 3);

    // Text output.
    let output = run_ok(&[
        "features",
        "regions-show",
        "1010017",
        "--app-dir",
        s(&app),
        "--lang",
        "ger",
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("regions-show: 4 entries in"), "{stdout}");
    assert!(stdout.contains("raw=\"Moderate;Colony01\""), "{stdout}");
    assert!(
        stdout.contains("translated=\"Alte Welt, Neue Welt\""),
        "{stdout}"
    );
    assert!(stdout.contains("region_number=2"), "{stdout}");

    // Edge/error inputs.
    assert!(
        run_err(&["features", "regions-show", "--app-dir", s(&app)])
            .contains("at least one GUID or name is required")
    );
    assert!(
        run_err(&["features", "regions-show", "   ", "--app-dir", s(&app)])
            .contains("at least one GUID or name is required")
    );
    let empty_app = scratch.path().join("empty_app");
    fs::create_dir_all(&empty_app).unwrap();
    assert!(
        run_err(&[
            "features",
            "regions-show",
            "1010017",
            "--app-dir",
            s(&empty_app),
        ])
        .contains("regions cache not found")
    );
    assert!(
        run_err(&["features", "regions-show", "1010017"])
            .contains("regions cache not found: provide --app-dir")
    );
    assert!(
        run_err(&[
            "features",
            "regions-show",
            "1010017",
            "--app-dir",
            s(&scratch.path().join("missing_app")),
        ])
        .contains("app folder not found")
    );
    assert!(
        run_err(&[
            "features",
            "regions-show",
            "1010017",
            "--cache",
            s(&cache),
            "--editor-files",
            s(&scratch.path().join("missing_editor_files")),
        ])
        .contains("EditorFiles folder not found")
    );
    assert!(
        run_err(&[
            "features",
            "regions-show",
            "1010017",
            "--cache",
            s(&cache),
            "--gui-trans",
            s(&scratch.path().join("missing_trans.xml")),
        ])
        .contains("GUI translations file not found")
    );
    assert!(
        run_err(&[
            "features",
            "regions-show",
            "1010017",
            "--cache",
            s(&cache),
            "--lang",
            "ger",
        ])
        .contains("--lang requires --app-dir")
    );
    assert!(
        run_err(&[
            "features",
            "regions-show",
            "1010017",
            "--app-dir",
            s(&app),
            "--lang",
            "bogus",
        ])
        .contains("invalid --lang")
    );
}

#[test]
fn pop_max_res_cli_handles_names_files_and_invalid_xml() {
    let scratch = cli_scratch_dir();
    let pop_dir = scratch.path().join("Population");
    let farmer_xml = "<ModOps><ModOp Type=\"merge\" GUID=\"1010343\"><ResidentMax>40</ResidentMax></ModOp></ModOps>";
    write_file(&pop_dir.join("1010343 [Bauernhaus].xml"), farmer_xml);
    write_file(
        &pop_dir.join("114436 [Hirtenhaus].xml"),
        "<ModOps><ModOp><ResidentMax>15</ResidentMax></ModOp></ModOps>",
    );
    write_file(&pop_dir.join("bad.xml"), "<ModOps><ModOp><ResidentMax>oops");
    write_file(
        &pop_dir.join("text.xml"),
        "<ModOps><ModOp><ResidentMax>abc</ResidentMax></ModOp></ModOps>",
    );
    write_file(
        &scratch.path().join("outside.xml"),
        "<ModOps><ModOp><ResidentMax>99</ResidentMax></ModOp></ModOps>",
    );

    let run_pop = |args: &[&str]| -> Value {
        let mut full = vec!["features", "pop-max-res", "--json"];
        full.extend_from_slice(args);
        json_stdout(&run_ok(&full))
    };

    // Tier name alias and numeric index use get_max_res_for_population.
    let report = run_pop(&["--population-dir", s(&pop_dir), "--population", "farmer"]);
    assert_eq!(report["source"], "population_dir");
    assert_eq!(report["population_dir"].as_str().unwrap(), s(&pop_dir));
    assert_eq!(report["population"], "farmer");
    assert_eq!(report["method"], "name");
    assert_eq!(report["index"], 0);
    assert_eq!(report["file"], "1010343 [Bauernhaus].xml");
    assert_eq!(
        report["path"].as_str().unwrap(),
        s(&pop_dir.join("1010343 [Bauernhaus].xml"))
    );
    assert_eq!(report["exists"], true);
    assert_eq!(report["resident_max"], 40);
    assert_eq!(report["resident_files"], 14);

    let report = run_pop(&["--population-dir", s(&pop_dir), "--population", "0"]);
    assert_eq!(report["method"], "index");
    assert_eq!(report["index"], 0);
    assert_eq!(report["file"], "1010343 [Bauernhaus].xml");
    assert_eq!(report["resident_max"], 40);

    // Resident file name matches case-insensitively and canonicalizes.
    let report = run_pop(&[
        "--population-dir",
        s(&pop_dir),
        "--population",
        "1010343 [bauernhaus].xml",
    ]);
    assert_eq!(report["method"], "name");
    assert_eq!(report["index"], 0);
    assert_eq!(report["file"], "1010343 [Bauernhaus].xml");
    assert_eq!(report["resident_max"], 40);

    let report = run_pop(&["--population-dir", s(&pop_dir), "--population", "herder"]);
    assert_eq!(report["index"], 10);
    assert_eq!(report["file"], "114436 [Hirtenhaus].xml");
    assert_eq!(report["resident_max"], 15);

    // Missing file for a known tier -> 0 (as backend returns).
    let report = run_pop(&[
        "--population-dir",
        s(&pop_dir),
        "--population",
        "Grand Hotel",
    ]);
    assert_eq!(report["index"], 12);
    assert_eq!(report["file"], "601445 [Grand Hotel].xml");
    assert_eq!(report["exists"], false);
    assert_eq!(report["resident_max"], 0);

    // Literal file names: invalid XML / non-numeric text / missing -> 0.
    for (name, exists) in [
        ("bad.xml", true),
        ("text.xml", true),
        ("missing.xml", false),
        ("../outside.xml", false),
        ("outside.xml", false),
    ] {
        let report = run_pop(&["--population-dir", s(&pop_dir), "--population", name]);
        assert_eq!(report["method"], "file", "{name}");
        assert_eq!(report["index"], Value::Null, "{name}");
        assert_eq!(report["file"], name, "{name}");
        assert_eq!(report["exists"], exists, "{name}");
        assert_eq!(report["resident_max"], 0, "{name}");
    }

    // Out-of-range index returns 0 with no resolved file.
    let report = run_pop(&["--population-dir", s(&pop_dir), "--population", "14"]);
    assert_eq!(report["method"], "index");
    assert_eq!(report["index"], 14);
    assert_eq!(report["file"], Value::Null);
    assert_eq!(report["path"], Value::Null);
    assert_eq!(report["exists"], false);
    assert_eq!(report["resident_max"], 0);

    // Missing population directory still returns 0 (backend read failure).
    let report = run_pop(&[
        "--population-dir",
        s(&scratch.path().join("missing_population")),
        "--population",
        "farmer",
    ]);
    assert_eq!(report["resident_max"], 0);
    assert_eq!(report["exists"], false);
    assert_eq!(report["index"], 0);

    // --xml evaluates an arbitrary file through get_max_res_xml.
    let farmer_path = pop_dir.join("1010343 [Bauernhaus].xml");
    let report = run_pop(&["--xml", s(&farmer_path)]);
    assert_eq!(report["source"], "xml_file");
    assert_eq!(report["method"], "xml");
    assert_eq!(report["xml_file"].as_str().unwrap(), s(&farmer_path));
    assert_eq!(report["exists"], true);
    assert_eq!(report["resident_max"], 40);
    assert_eq!(report["file"], Value::Null);
    assert_eq!(report["index"], Value::Null);
    let report = run_pop(&["--xml", s(&pop_dir.join("text.xml"))]);
    assert_eq!(report["resident_max"], 0);

    // Text output.
    let stdout = String::from_utf8_lossy(
        &run_ok(&[
            "features",
            "pop-max-res",
            "--population-dir",
            s(&pop_dir),
            "--population",
            "farmer",
        ])
        .stdout,
    )
    .into_owned();
    assert!(
        stdout.contains("pop-max-res: 40  (1010343 [Bauernhaus].xml, index 0)"),
        "{stdout}"
    );
    assert!(stdout.contains("(present)"), "{stdout}");
    let stdout = String::from_utf8_lossy(
        &run_ok(&[
            "features",
            "pop-max-res",
            "--population-dir",
            s(&pop_dir),
            "--population",
            "missing.xml",
        ])
        .stdout,
    )
    .into_owned();
    assert!(stdout.contains("pop-max-res: 0  (missing.xml)"), "{stdout}");
    assert!(stdout.contains("(missing or invalid)"), "{stdout}");
    let stdout = String::from_utf8_lossy(
        &run_ok(&["features", "pop-max-res", "--xml", s(&farmer_path)]).stdout,
    )
    .into_owned();
    assert!(
        stdout.contains(&format!(
            "pop-max-res: 40  (XML file {})",
            farmer_path.display()
        )),
        "{stdout}"
    );

    // Edge/error inputs.
    assert!(run_err(&["features", "pop-max-res"]).contains("--population-dir <dir> is required"));
    assert!(
        run_err(&["features", "pop-max-res", "--population-dir", s(&pop_dir)])
            .contains("--population <file-or-name> is required")
    );
    assert!(
        run_err(&[
            "features",
            "pop-max-res",
            "--xml",
            s(&farmer_path),
            "--population",
            "farmer",
        ])
        .contains("--xml cannot be combined")
    );
    assert!(
        run_err(&[
            "features",
            "pop-max-res",
            "--xml",
            s(&scratch.path().join("missing.xml")),
        ])
        .contains("population XML file not found")
    );
    assert!(
        run_err(&[
            "features",
            "pop-max-res",
            "--population-dir",
            s(&pop_dir),
            "--population",
            "   ",
        ])
        .contains("--population must not be empty")
    );
}
