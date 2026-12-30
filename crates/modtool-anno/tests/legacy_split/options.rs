use super::*;

// ---------------------------------------------------------------------------
// Option parsing and source planning
// ---------------------------------------------------------------------------

#[test]
fn legacy_arguments_parse_flags_and_help() {
    // C# Main lines 227-274: first three args are positional, flags follow.
    let args: Vec<String> = [
        "C:/Games/Anno 1800",
        "out",
        "english",
        "-c",
        "-f",
        "-t",
        "-y",
        "-u:custom_templates.txt",
        "-g:101260",
        "ignored-unknown-flag",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    let parsed = parse_legacy_args(&args).unwrap();
    assert_eq!(parsed.source_root, PathBuf::from("C:/Games/Anno 1800"));
    assert_eq!(parsed.out_dir, PathBuf::from("out"));
    assert_eq!(
        parsed.language,
        modtool_anno::legacy_split::Language::Named("english".to_owned())
    );
    assert!(
        parsed.comments
            && parsed.fix
            && parsed.template_folders
            && parsed.overwrite
            && !parsed.modtool
    );
    assert_eq!(
        parsed.templates,
        TemplateList::File(PathBuf::from("custom_templates.txt"))
    );
    assert_eq!(parsed.guid_only.as_deref(), Some("101260"));

    // Fixed C# defect: C# Main lines 253-269 made modtool mode ignore
    // `-u:file` and always read `..\res\used_templates.txt`. The port honors
    // an explicit custom list in both modes.
    let modtool_args: Vec<String> = ["src", "out", "english", "-m", "-u:custom_templates.txt"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    let parsed = parse_legacy_args(&modtool_args).unwrap();
    assert!(parsed.modtool);
    assert_eq!(
        parsed.templates,
        TemplateList::File(PathBuf::from("custom_templates.txt"))
    );

    // AutoIt passes a bare `-u`; that means the default list (C# searched for "-u:").
    let bare_u: Vec<String> = ["src", "out", "german", "-u", "-t", "-f", "-c"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    let parsed = parse_legacy_args(&bare_u).unwrap();
    assert_eq!(parsed.templates, TemplateList::Bundled);
    assert_eq!(
        parsed.language,
        modtool_anno::legacy_split::Language::Named("german".to_owned())
    );
    assert!(
        parsed.comments
            && parsed.fix
            && parsed.template_folders
            && !parsed.overwrite
            && !parsed.modtool
    );
    assert_eq!(parsed.guid_only, None);

    // `-g:` with nothing after it behaves like no -g (C# checks Length > 0).
    let empty_g: Vec<String> = ["src", "out", "english", "-g:"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    assert_eq!(parse_legacy_args(&empty_g).unwrap().guid_only, None);

    // `-none` disables localization in this port (intentional fix of the C#
    // `texts_none.xml` bug); `none` is the legacy token.
    let none_args: Vec<String> = ["src", "out", "none", "-c"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    let parsed = parse_legacy_args(&none_args).unwrap();
    assert_eq!(parsed.language, modtool_anno::legacy_split::Language::None);
    assert_eq!(parsed.language.texts_path(Path::new("root")), None);

    // C# -h / fewer than three args exit 1 after printing help.
    let help: Vec<String> = ["-h"].iter().map(|s| (*s).to_owned()).collect();
    assert!(matches!(
        parse_legacy_args(&help),
        Err(LegacySplitError::Help(_))
    ));
    let short: Vec<String> = ["src", "out"].iter().map(|s| (*s).to_owned()).collect();
    assert!(matches!(
        parse_legacy_args(&short),
        Err(LegacySplitError::Help(_))
    ));
}

#[test]
fn source_planning_distinguishes_local_files_from_rda_install() {
    let fixture = Fixture::new();
    let language = modtool_anno::legacy_split::Language::Named("english".to_owned());
    let plan = plan_local_source(&fixture.root, &language);
    match plan {
        SourcePlan::Ready(source) => {
            assert_eq!(source.assets, fixture.assets);
            assert_eq!(source.templates, fixture.templates);
            assert_eq!(source.properties, fixture.properties);
            assert_eq!(source.texts.as_deref(), Some(fixture.texts.as_path()));
        }
        other => panic!("expected Ready, got {other:?}"),
    }

    // `Language::None` does not require (or load) a texts file.
    let none_plan = plan_local_source(&fixture.root, &modtool_anno::legacy_split::Language::None);
    match none_plan {
        SourcePlan::Ready(source) => assert!(source.texts.is_none()),
        other => panic!("expected Ready with no texts, got {other:?}"),
    }

    // Missing XML files in an existing folder -> the caller should run the
    // RDA extraction with the legacy filter first.
    fs::remove_file(&fixture.templates).unwrap();
    fs::remove_file(&fixture.texts).unwrap();
    match plan_local_source(&fixture.root, &language) {
        SourcePlan::NeedsRdaExtract {
            root,
            missing,
            filter,
        } => {
            assert_eq!(root, fixture.root);
            assert!(missing.contains(&"templates.xml".to_owned()), "{missing:?}");
            assert!(
                missing.contains(&"texts_english.xml".to_owned()),
                "{missing:?}"
            );
            assert!(filter.contains("data/config/export/main/asset/assets.xml"));
            assert!(filter.ends_with("data/config/gui/texts_"));
        }
        other => panic!("expected NeedsRdaExtract, got {other:?}"),
    }

    // A non-folder source produces Ready and fails later with MissingSource.
    let missing_root = fixture.root.join("does-not-exist");
    assert!(matches!(
        plan_local_source(&missing_root, &language),
        SourcePlan::Ready(_)
    ));

    // from_legacy_args reports the RDA step instead of guessing file names.
    let args: Vec<String> = [
        fixture.root.to_string_lossy().into_owned(),
        fixture
            ._temp
            .path()
            .join("out2")
            .to_string_lossy()
            .into_owned(),
        "english".to_owned(),
    ]
    .to_vec();
    match LegacySplitOptions::from_legacy_args(&args, None) {
        Err(LegacySplitError::RdaExtractionRequired { missing, .. }) => {
            assert!(missing.contains(&"templates.xml".to_owned()));
        }
        other => panic!("expected RdaExtractionRequired, got {other:?}"),
    }
}

#[test]
fn modtool_mode_requires_explicit_targets() {
    let fixture = Fixture::new();
    let args: Vec<String> = [
        fixture.root.to_string_lossy().into_owned(),
        fixture.out().to_string_lossy().into_owned(),
        "english".to_owned(),
        "-m".to_owned(),
    ]
    .to_vec();
    match LegacySplitOptions::from_legacy_args(&args, None) {
        Err(LegacySplitError::ModToolTargetsRequired) => {}
        other => panic!("expected ModToolTargetsRequired, got {other:?}"),
    }
    let targets = ModToolTargets {
        sibling_root: fixture._temp.path().join("EditorFiles"),
        collection_path: Some(fixture._temp.path().join("bin/collection.xml")),
    };
    let options = LegacySplitOptions::from_legacy_args(&args, Some(targets.clone())).unwrap();
    assert_eq!(options.modtool, Some(targets));
    assert!(options.templates == TemplateList::Bundled);
    // Local source resolution found the four fixture files.
    assert_eq!(
        options.source.texts.as_deref(),
        Some(fixture.texts.as_path())
    );
}
