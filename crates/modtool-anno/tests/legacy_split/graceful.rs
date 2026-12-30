use super::*;

// ---------------------------------------------------------------------------
// Graceful handling of incomplete inputs
// ---------------------------------------------------------------------------

#[test]
fn incomplete_template_and_values_are_handled_without_panics() {
    // Asset in the fixlist whose template no longer exists in templates.xml:
    // the C# code crashed on a missing //Template[Name=...]/Properties; the
    // port rebuilds from defaults + asset values and records a warning.
    let fixture = Fixture::new();
    fs::write(&fixture.templates, "<Templates></Templates>").unwrap();
    let summary = run_legacy_split(&fixture.options(&["Guildhouse"])).unwrap();
    assert!(
        summary
            .warnings
            .iter()
            .any(|warning| warning.contains("not found in templates.xml")),
        "{:?}",
        summary.warnings
    );
    assert_eq!(summary.merged_template_assets, 7);
    let doc = parse_path(&fixture.out().join("1001 [guild_origin].xml"));
    let (_, values) = asset_values(&doc);
    assert_eq!(
        text_at(&doc, values, &["Standard", "GUID"]).as_deref(),
        Some("1001")
    );
    assert_eq!(
        text_at(&doc, values, &["Foo", "Bar"]).as_deref(),
        Some("original-bar")
    );
    assert!(!has_descendant_named(&doc, "VectorElement"));

    // -g on an asset with no Template: merge and -t skip with warnings.
    let fixture = Fixture::new();
    let mut options = fixture.options(&["Guildhouse"]);
    options.guid_only = Some("7007".to_owned());
    options.template_folders = true;
    let summary = run_legacy_split(&options).unwrap();
    assert!(
        summary
            .warnings
            .iter()
            .any(|warning| warning.contains("template merge skipped")),
        "{:?}",
        summary.warnings
    );
    assert!(fixture.out().join("7007 [template_less].xml").is_file());
}

#[test]
fn legacy_help_and_empty_asset_documents_do_not_panic() {
    let fixture = Fixture::new();
    fs::write(&fixture.assets, "<AssetList></AssetList>").unwrap();
    let summary = run_legacy_split(&fixture.options(&["Guildhouse"])).unwrap();
    assert_eq!(summary.assets_scanned, 0);
    assert_eq!(summary.extracted_top_level, 0);
    assert!(fixture.out().join("BaseAssetGUID").is_dir());

    // A document without a root element fails cleanly (C# dereferenced null).
    let fixture = Fixture::new();
    fs::write(&fixture.assets, "not xml at all").unwrap();
    let error = run_legacy_split(&fixture.options(&["Guildhouse"])).unwrap_err();
    assert!(
        matches!(error, LegacySplitError::MissingRoot(_)),
        "{error:?}"
    );

    // A DTD is refused by the core parser and reported with the file path.
    let fixture = Fixture::new();
    fs::write(
        &fixture.assets,
        "<!DOCTYPE x [<!ENTITY e 'v'>]><AssetList/>",
    )
    .unwrap();
    let error = run_legacy_split(&fixture.options(&["Guildhouse"])).unwrap_err();
    assert!(
        matches!(error, LegacySplitError::XmlFile { .. }),
        "{error:?}"
    );
    let text = error_text(&error);
    assert!(text.contains("assets.xml"), "{text}");
}
