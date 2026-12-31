use super::*;

// ---------------------------------------------------------------------------
// Synthetic: raw assets/templates/properties pipeline (AssetSplit -m -f)
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Synthetic: FixFile / findAllNodes / completeAsset / NodeToFile / helpers
// ---------------------------------------------------------------------------

#[test]
fn remove_invalid_chars_matches_windows_invalid_filename_chars() {
    assert_eq!(
        remove_invalid_chars("a<b>c:d\"e|f?g*h/i\\j\u{1}k.xml"),
        "abcdefghijk.xml"
    );
    assert_eq!(
        remove_invalid_chars("100 [Name_MOD].xml"),
        "100 [Name_MOD].xml"
    );
    assert_eq!(remove_invalid_chars("a\tb\nc"), "abc");
}

#[test]
fn copy_tree_matches_copy_all_overwrite_rules() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("source");
    let target = temp.path().join("target");
    fs::create_dir_all(source.join("nested")).unwrap();
    write_str(&source, "top.txt", "top v1");
    write_str(&source, "nested/inner.txt", "inner v1");

    let mut diagnostics = Vec::new();
    let first = copy_tree(&source, &target, false, |_| {}, &mut diagnostics);
    assert_eq!(first.files_copied, 2);
    assert_eq!(first.files_skipped_existing, 0);
    assert_eq!(
        fs::read_to_string(target.join("top.txt")).unwrap(),
        "top v1"
    );
    assert_eq!(
        fs::read_to_string(target.join("nested/inner.txt")).unwrap(),
        "inner v1"
    );

    // Modify the source and copy again without force: nothing is overwritten.
    write_str(&source, "top.txt", "top v2");
    write_str(&source, "nested/inner.txt", "inner v2");
    let second = copy_tree(&source, &target, false, |_| {}, &mut diagnostics);
    assert_eq!(second.files_copied, 0);
    assert_eq!(second.files_skipped_existing, 2);
    assert_eq!(
        fs::read_to_string(target.join("top.txt")).unwrap(),
        "top v1"
    );
    assert_eq!(
        fs::read_to_string(target.join("nested/inner.txt")).unwrap(),
        "inner v1"
    );

    // With -f (force_model_copy) every level is overwritten, including
    // top-level files (the C# passed force_model_copy only to recursion).
    write_str(&source, "top.txt", "top v3");
    write_str(&source, "nested/inner.txt", "inner v3");
    let third = copy_tree(&source, &target, true, |_| {}, &mut diagnostics);
    assert_eq!(third.files_copied, 2);
    assert_eq!(third.files_skipped_existing, 0);
    assert_eq!(
        fs::read_to_string(target.join("top.txt")).unwrap(),
        "top v3"
    );
    assert_eq!(
        fs::read_to_string(target.join("nested/inner.txt")).unwrap(),
        "inner v3"
    );
}

#[test]
fn editor_cache_type_can_be_used_directly() {
    // The ported functions are public and usable without CacheBuilder: verify
    // init_templates + integrate_anno_lang + translate + clean_language.
    let fixture = setup_base_fixture();
    let root = fixture.path();
    let mut cache = EditorCache::new("english");
    let mut log = Default::default();
    let report = cache.init_templates(&root.join("res")).unwrap();
    assert_eq!(report.unsupported, 2);
    assert_eq!(report.product, 1);

    let texts = root.join("source_xml/texts_english.xml");
    let count = cache.integrate_anno_lang(&texts, &mut log).unwrap();
    assert_eq!(count, 13);
    assert_eq!(cache.translate("1"), "Timber Planks!");
    assert_eq!(cache.translate("2"), "Coal & Coke");
    assert_eq!(cache.translate("missing"), "");
    assert_eq!(cache.text_original_cache.len(), 13);

    // The whitelist filter keeps only whitelisted GUIDs and appends them to
    // textCache in original order.
    let collection = Document::parse(
        r#"<ModOps><ModOp><Asset><Template>Product</Template><Values><Standard><GUID>100</GUID><InfoDescription>10</InfoDescription></Standard><Product><ProductCategory>30</ProductCategory></Product></Values></Asset></ModOp></ModOps>"#,
    )
    .unwrap();
    let clean = cache.clean_language(&collection, &["11".to_owned()], &mut log);
    assert_eq!(clean.kept_texts, 5);
    assert_eq!(clean.dropped_texts, 8);
    assert_eq!(
        cache.text_original_cache,
        [
            "10->Description Ten",
            "11->Included Text",
            "30->Product B",
            "100->Factory One",
            "110934->Hardcoded Keep",
        ]
    );
    assert_eq!(cache.text_cache.len(), 5);
    assert_eq!(CLEAN_LANGUAGE_HARDCODED_IDS.len(), 47);
}
