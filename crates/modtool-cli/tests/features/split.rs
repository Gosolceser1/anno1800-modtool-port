use super::*;

#[test]
fn split_assets_runs_asset_split_and_guards_outputs() {
    let temp = tempdir().unwrap();
    let source = temp.path().join("source");
    let (assets, templates, properties, texts) = write_split_sources(&source);
    let app = temp.path().join("app");
    write_file(&app.join("bin/assetsplit.txt"), "Guildhouse\n");
    let out = temp.path().join("out");

    let output = run_ok(&[
        "features",
        "split-assets",
        "--assets",
        s(&assets),
        "--templates",
        s(&templates),
        "--properties",
        s(&properties),
        "--texts",
        s(&texts),
        "--out",
        s(&out),
        "--app-dir",
        s(&app),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["dry_run"], false);
    assert_eq!(report["template_count"], 1);
    assert_eq!(report["template_list"]["kind"], "default");
    assert!(
        report["template_list_file"]
            .as_str()
            .unwrap()
            .ends_with("assetsplit.txt"),
        "{report}"
    );
    assert!(report["assets_dir"].as_str().unwrap().ends_with("Assets"));
    assert_eq!(report["summary"]["assets_scanned"], 2);
    assert_eq!(report["summary"]["assets_matched"], 1);
    assert_eq!(report["summary"]["extracted_top_level"], 1);
    assert_eq!(report["base_asset_folder_removed"], true);

    let gamehouse_dir = out.join("Assets/Guildhouse");
    let files: Vec<PathBuf> = fs::read_dir(&gamehouse_dir)
        .expect("Guildhouse output folder")
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(files.len(), 1, "{files:?}");
    assert!(files[0].to_string_lossy().contains("1001"), "{files:?}");
    let wrapper = fs::read_to_string(&files[0]).unwrap();
    assert!(wrapper.contains("<Template>Guildhouse</Template>"));
    assert!(!out.join("Assets/BaseAssetGUID").exists());

    // A non-empty output folder aborts without --overwrite.
    let stderr = run_err(&[
        "features",
        "split-assets",
        "--assets",
        s(&assets),
        "--templates",
        s(&templates),
        "--properties",
        s(&properties),
        "--out",
        s(&out),
        "--app-dir",
        s(&app),
    ]);
    assert!(stderr.contains("not empty"), "{stderr}");
    assert!(stderr.contains("--overwrite"), "{stderr}");

    // Explicit template list + option switches + --overwrite replaces <out>/Assets.
    let filter = temp.path().join("filter.txt");
    write_file(&filter, "Product\n");
    let output = run_ok(&[
        "features",
        "split-assets",
        "--assets",
        s(&assets),
        "--templates",
        s(&templates),
        "--properties",
        s(&properties),
        "--texts",
        s(&texts),
        "--out",
        s(&out),
        "--template-list",
        s(&filter),
        "--no-subfolders",
        "--no-fixes",
        "--no-comments",
        "--overwrite",
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["template_count"], 1);
    assert_eq!(report["template_list"]["kind"], "file");
    assert_eq!(report["summary"]["assets_matched"], 1);
    assert_eq!(report["summary"]["extracted_top_level"], 1);
    assert_eq!(report["base_asset_folder_removed"], true);
    assert!(!out.join("Assets/Guildhouse").exists());
    let flat: Vec<PathBuf> = fs::read_dir(out.join("Assets"))
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .collect();
    assert!(
        flat.iter()
            .any(|path| path.to_string_lossy().contains("1003")),
        "{flat:?}"
    );
    assert!(!out.join("Assets/BaseAssetGUID").exists());

    // Dry run writes nothing and validates paths.
    let dry_out = temp.path().join("dry-out");
    let output = run_ok(&[
        "features",
        "split-assets",
        "--assets",
        s(&assets),
        "--templates",
        s(&templates),
        "--properties",
        s(&properties),
        "--out",
        s(&dry_out),
        "--app-dir",
        s(&app),
        "--dry-run",
        "--json",
    ]);
    let planned = json_stdout(&output);
    assert_eq!(planned["dry_run"], true);
    assert_eq!(planned["written"], false);
    assert_eq!(planned["subfolders"], true);
    assert!(planned["assets_dir"].as_str().unwrap().ends_with("Assets"));
    assert!(!dry_out.exists());

    let output = run_ok(&[
        "features",
        "split-assets",
        "--assets",
        s(&assets),
        "--templates",
        s(&templates),
        "--properties",
        s(&properties),
        "--out",
        s(&dry_out),
        "--app-dir",
        s(&app),
        "--dry-run",
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("dry run: nothing written"), "{stdout}");
    assert!(!dry_out.exists());

    // Missing input.
    let stderr = run_err(&[
        "features",
        "split-assets",
        "--assets",
        s(&temp.path().join("missing.xml")),
        "--templates",
        s(&templates),
        "--properties",
        s(&properties),
        "--out",
        s(&out),
        "--app-dir",
        s(&app),
    ]);
    assert!(stderr.contains("assets file not found"), "{stderr}");

    // Output inside the explicit --app-dir input tree is refused.
    let stderr = run_err(&[
        "features",
        "split-assets",
        "--assets",
        s(&assets),
        "--templates",
        s(&templates),
        "--properties",
        s(&properties),
        "--out",
        s(&app),
        "--app-dir",
        s(&app),
        "--overwrite",
    ]);
    assert!(
        stderr.contains("refusing to write into the input app tree"),
        "{stderr}"
    );
    assert!(!app.join("Assets").exists());
    assert!(assets.is_file(), "input files stay untouched");

    // Template list selection is required when --app-dir is omitted.
    let stderr = run_err(&[
        "features",
        "split-assets",
        "--assets",
        s(&assets),
        "--templates",
        s(&templates),
        "--properties",
        s(&properties),
        "--out",
        s(&temp.path().join("out2")),
    ]);
    assert!(stderr.contains("--app-dir"), "{stderr}");
    assert!(stderr.contains("--template-list"), "{stderr}");
}

#[test]
fn export_templates_writes_comment_annotated_templates() {
    let temp = tempdir().unwrap();
    let templates = temp.path().join("templates.xml");
    write_file(&templates, SPLIT_TEMPLATES);
    let texts = temp.path().join("texts_english.xml");
    write_file(&texts, TEMPLATE_COMMENT_TEXTS);
    let out = temp.path().join("out");

    let output = run_ok(&[
        "features",
        "export-templates",
        s(&templates),
        "--out",
        s(&out),
        "--texts",
        s(&texts),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["dry_run"], false);
    assert_eq!(report["templates_written"], 2);
    // Guildhouse, Product and `<InfoDescription>0</InfoDescription>` (TEXTFORID("0")
    // is empty, which differs from the raw "0" and inserts an empty comment).
    assert_eq!(report["comments_inserted"], 3);
    let templates_dir = out.join("Templates");
    assert_eq!(report["templates_dir"].as_str().unwrap(), s(&templates_dir));
    let guildhouse = fs::read_to_string(templates_dir.join("Guildhouse.xml")).unwrap();
    assert!(guildhouse.contains("<Name>Guildhouse</Name>"));
    assert!(guildhouse.contains("<!-- Guildhouse Name -->"));
    let product = fs::read_to_string(templates_dir.join("Product.xml")).unwrap();
    assert!(product.contains("<!-- Product Name -->"));
    assert!(product.contains("<Name/>") || product.contains("<Name />"));

    // Existing output requires --overwrite.
    let stderr = run_err(&[
        "features",
        "export-templates",
        s(&templates),
        "--out",
        s(&out),
    ]);
    assert!(stderr.contains("not empty"), "{stderr}");
    run_ok(&[
        "features",
        "export-templates",
        s(&templates),
        "--out",
        s(&out),
        "--overwrite",
    ]);

    // Dry run writes nothing.
    let dry_out = temp.path().join("dry-out");
    let output = run_ok(&[
        "features",
        "export-templates",
        s(&templates),
        "--out",
        s(&dry_out),
        "--dry-run",
        "--json",
    ]);
    let planned = json_stdout(&output);
    assert_eq!(planned["dry_run"], true);
    assert_eq!(planned["written"], false);
    assert!(!dry_out.exists());

    // Missing templates file.
    let stderr = run_err(&[
        "features",
        "export-templates",
        s(&temp.path().join("missing.xml")),
        "--out",
        s(&temp.path().join("out2")),
    ]);
    assert!(stderr.contains("templates file not found"), "{stderr}");

    // A DTD is refused by the tolerant parser -> export error.
    let dtd = temp.path().join("dtd.xml");
    write_file(
        &dtd,
        "<!DOCTYPE Templates [<!ENTITY x \"boom\">]><Templates></Templates>",
    );
    let stderr = run_err(&[
        "features",
        "export-templates",
        s(&dtd),
        "--out",
        s(&temp.path().join("out-dtd")),
    ]);
    assert!(stderr.contains("cannot export templates"), "{stderr}");

    // An output folder that contains the input file is refused.
    let contained_out = temp.path().join("contained");
    let contained_input = contained_out.join("Templates/templates.xml");
    write_file(&contained_input, SPLIT_TEMPLATES);
    let stderr = run_err(&[
        "features",
        "export-templates",
        s(&contained_input),
        "--out",
        s(&contained_out),
        "--overwrite",
    ]);
    assert!(
        stderr.contains("refusing to write into the input tree"),
        "{stderr}"
    );
    assert!(stderr.contains("contains input"), "{stderr}");
    assert!(contained_input.is_file(), "input file stays untouched");
}
