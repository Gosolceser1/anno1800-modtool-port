use super::*;

// ---------------------------------------------------------------------------
// -t, -y and path safety
// ---------------------------------------------------------------------------

#[test]
fn template_folders_move_formatted_files_but_not_base_asset_guid_files() {
    let fixture = Fixture::new();
    let mut options = fixture.options(&["Guildhouse"]);
    options.template_folders = true;
    // Also enable -f: the fixed derived asset is a top-level file and is
    // moved into its inherited template folder, while the raw derived file in
    // BaseAssetGUID/ keeps its location.
    options.fix = true;
    let summary = run_legacy_split(&options).unwrap();
    assert_eq!(summary.formatted_files, 8);
    assert_eq!(summary.template_folder_moves, 8);
    assert_eq!(summary.fixed_dependencies, 1);
    assert_eq!(summary.ingredients_added, 15);
    let out = fixture.out();
    assert!(xml_files_in(&out).is_empty());
    assert_eq!(
        xml_files_in(&out.join("Guildhouse")),
        sorted(vec![
            "1001 [guild_origin].xml".to_owned(),
            "1002 [Bad_Name_Test_].xml".to_owned(),
            "1003 [1003].xml".to_owned(),
            "1004 [Localized Building].xml".to_owned(),
            "1010 [africa].xml".to_owned(),
            "1020 [default_cost].xml".to_owned(),
            "2002 [derived].xml".to_owned(),
        ])
    );
    assert_eq!(
        xml_files_in(&out.join("GuildhouseItem")),
        vec!["4004 [guild_item].xml".to_owned()]
    );
    // BaseAssetGUID files keep their location (C# FileList(out) is not recursive).
    assert_eq!(
        xml_files_in(&out.join("BaseAssetGUID")),
        vec!["2002 [derived].xml".to_owned()]
    );
    // The moved file is the formatted one (no VectorElements, Ingredients added).
    let moved = parse_path(&out.join("Guildhouse").join("1001 [guild_origin].xml"));
    assert!(!has_descendant_named(&moved, "VectorElement"));
    assert_eq!(
        text_at(
            &moved,
            asset_values(&moved).1,
            &["Building", "Cost", "Costs", "Item", "Ingredient"]
        )
        .as_deref(),
        Some("1010017")
    );
}

#[test]
fn template_folder_names_cannot_escape_or_use_reserved_names() {
    // Template "../../escape" (containing the list entry "Evil") would let the
    // legacy File.Move escape <out>; the port returns an error and writes
    // nothing outside.
    let fixture = Fixture::new();
    let mut options = fixture.options(&["Evil"]);
    options.template_folders = true;
    let error = run_legacy_split(&options).unwrap_err();
    assert!(
        matches!(error, LegacySplitError::UnsafeTemplateFolder(ref name) if name == "Evil/../../escape"),
        "{error:?}"
    );
    let out = fixture.out();
    // formatXML saved the file before -t failed; nothing exists outside <out>.
    let mut found_outside = Vec::new();
    for entry in fs::read_dir(fixture._temp.path()).unwrap() {
        let path = entry.unwrap().path();
        if path != out && path != fixture.root {
            found_outside.push(path);
        }
    }
    assert!(
        found_outside.is_empty(),
        "files escaped <out>: {found_outside:?}"
    );
    assert!(!fixture._temp.path().join("escape").exists());
    assert!(!fixture._temp.path().join("Evil").exists());

    // Windows reserved device names are rejected as template folders too.
    let fixture = Fixture::new();
    let mut options = fixture.options(&["CON"]);
    options.template_folders = true;
    let error = run_legacy_split(&options).unwrap_err();
    assert!(
        matches!(error, LegacySplitError::UnsafeTemplateFolder(ref name) if name == "CON"),
        "{error:?}"
    );
    assert!(!fixture.out().join("CON").exists());

    // A template-less asset (-g) is left in place with a warning, not a panic.
    let fixture = Fixture::new();
    let mut options = fixture.options(&["Guildhouse"]);
    options.guid_only = Some("7007".to_owned());
    options.template_folders = true;
    let summary = run_legacy_split(&options).unwrap();
    assert_eq!(summary.template_folder_moves, 0);
    assert!(
        summary
            .warnings
            .iter()
            .any(|w| w.contains("//Asset/Template is missing")),
        "{:?}",
        summary.warnings
    );
    assert!(fixture.out().join("7007 [template_less].xml").is_file());
    assert!(!has_descendant_named(
        &parse_path(&fixture.out().join("7007 [template_less].xml")),
        "Template"
    ));
}

#[test]
fn overwrite_policy_replaces_only_when_requested_and_output_root_is_validated() {
    let fixture = Fixture::new();
    let out = fixture.out();
    fs::create_dir_all(&out).unwrap();
    fs::write(out.join("stale.txt"), "keep me").unwrap();

    // Default policy: non-empty output is an error and nothing is touched.
    let error = run_legacy_split(&fixture.options(&["Guildhouse"])).unwrap_err();
    assert!(
        matches!(error, LegacySplitError::OutputNotEmpty(_)),
        "{error:?}"
    );
    assert!(out.join("stale.txt").is_file());
    assert!(xml_files_in(&out).is_empty());

    // -y / ReplaceOutputRoot deletes the old folder and extracts normally.
    let mut options = fixture.options(&["Guildhouse"]);
    options.overwrite = OverwritePolicy::ReplaceOutputRoot;
    let summary = run_legacy_split(&options).unwrap();
    assert!(summary.output_root_replaced);
    assert!(!out.join("stale.txt").exists());
    assert_eq!(summary.extracted_top_level, 7);

    // An output root that contains the source files is refused before delete.
    let fixture = Fixture::new();
    let assets_before = fs::read(&fixture.assets).unwrap();
    let mut options = LegacySplitOptions::new(fixture.source(), fixture._temp.path().to_path_buf());
    options.overwrite = OverwritePolicy::ReplaceOutputRoot;
    let error = run_legacy_split(&options).unwrap_err();
    assert!(
        matches!(error, LegacySplitError::UnsafeOutputRoot(_)),
        "{error:?}"
    );
    assert!(fixture.assets.is_file());
    assert!(fixture.templates.is_file());
    assert_eq!(fs::read(&fixture.assets).unwrap(), assets_before);
    assert!(!fixture._temp.path().join("out").exists());

    // Output inside the source folder is allowed as long as it does not
    // contain any source file (it is a child, not an ancestor).
    let inside = fixture.root.join("out");
    let validated = validate_output_root(&inside, &fixture.source()).unwrap();
    assert!(validated.ends_with("out"));

    // Filesystem roots, the working directory and its ancestors are refused.
    for bad in [Path::new("/"), Path::new(".")] {
        let error = validate_output_root(bad, &fixture.source()).unwrap_err();
        assert!(
            matches!(error, LegacySplitError::UnsafeOutputRoot(_)),
            "{bad:?}: {error:?}"
        );
    }
    // An output path that exists as a regular file is refused.
    let file_as_out = fixture._temp.path().join("not-a-folder");
    fs::write(&file_as_out, "x").unwrap();
    assert!(matches!(
        validate_output_root(&file_as_out, &fixture.source()),
        Err(LegacySplitError::UnsafeOutputRoot(_))
    ));

    // Missing/custom template lists produce explicit errors before deletion.
    let fixture = Fixture::new();
    let mut options = fixture.options(&["Guildhouse"]);
    options.templates = TemplateList::File(fixture._temp.path().join("missing.txt"));
    let error = run_legacy_split(&options).unwrap_err();
    assert!(
        matches!(error, LegacySplitError::MissingTemplateList(_)),
        "{error:?}"
    );
    assert!(!fixture.out().exists());

    let mut options = fixture.options(&["Guildhouse"]);
    options.source.assets = fixture._temp.path().join("missing_assets.xml");
    let error = run_legacy_split(&options).unwrap_err();
    assert!(
        matches!(error, LegacySplitError::MissingSource(_)),
        "{error:?}"
    );
}
