use super::*;

// ---------------------------------------------------------------------------
// Synthetic: -c / -m modes and append behaviour
// ---------------------------------------------------------------------------

#[test]
fn collection_only_mode_needs_no_resources_and_writes_only_modops() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    create_app_tree(root);
    // No res/ files and no source_xml/texts_english.xml: -c exits before
    // initTemplates() and never reads the language.
    fs::remove_dir(root.join("res")).unwrap();
    write_asset(
        root,
        "900 [Menu].xml",
        "900",
        r#"<Asset><Template>ConstructionCategory</Template><Values><Standard><GUID>900</GUID><Name>Menu</Name></Standard></Values></Asset>"#,
    );
    write_asset(
        root,
        "901 [Product].xml",
        "901",
        r#"<Asset><Template>Product</Template><Values><Standard><GUID>901</GUID><Name>Product</Name></Standard></Values></Asset>"#,
    );
    // One file with two ModOps: both must be merged, and the menu
    // classification is per ModOp (the C# imported only the first one).
    write_str(
        root,
        "EditorFiles/_tAll/902 [Double].xml",
        r#"<ModOps>
  <ModOp GUID="902" Type="Replace" Path="/"><Asset><Template>Product</Template><Values><Standard><GUID>902</GUID><Name>Second Product</Name></Standard></Values></Asset></ModOp>
  <ModOp GUID="903" Type="Replace" Path="/"><Asset><Template>ConstructionCategory</Template><Values><Standard><GUID>903</GUID><Name>Second Menu</Name></Standard></Values></Asset></ModOp>
</ModOps>"#,
    );
    let layout = CacheLayout::from_app_root(root);
    let build = CacheBuilder::new(layout)
        .mode(CacheMode::CollectionOnly)
        .build()
        .expect("collection-only build");
    assert_eq!(build.mode, CacheMode::CollectionOnly);
    assert_eq!(build.collection.as_ref().unwrap().modop_count, 4);
    assert_eq!(build.collection.as_ref().unwrap().menu_modop_count, 2);
    assert!(build.cache.guids_cache.is_empty());
    assert!(build.clean.is_none());
    assert!(
        build.log.status.is_empty(),
        "-c uses CreateCollection(verbose=false)"
    );

    // write() for collection-only writes collection.xml + the menu only.
    let report = build.write().expect("write collection only");
    assert!(report.cache_files.is_empty());
    assert!(root.join("bin/collection.xml").is_file());
    assert!(
        root.join("EditorFiles/_lGlobalBuildMenu/org/000000 BuildMenus.xml")
            .is_file()
    );
    assert!(!root.join("Temp/inputs.cache").exists());
    let menu_doc = Document::parse(
        &fs::read_to_string(root.join("EditorFiles/_lGlobalBuildMenu/org/000000 BuildMenus.xml"))
            .unwrap(),
    )
    .unwrap();
    let menu_root = menu_doc.root_element().unwrap();
    assert_eq!(menu_doc.children_named(menu_root, "ModOp").count(), 2);
    let collection_doc =
        Document::parse(&fs::read_to_string(root.join("bin/collection.xml")).unwrap()).unwrap();
    let collection_root = collection_doc.root_element().unwrap();
    assert_eq!(
        collection_doc
            .children_named(collection_root, "ModOp")
            .count(),
        4
    );
}

#[test]
fn invalid_language_and_missing_required_inputs_are_structured_errors() {
    let fixture = setup_base_fixture();
    let root = fixture.path();
    let layout = CacheLayout::from_app_root(root);
    let error = CacheBuilder::new(layout.clone())
        .language("../evil")
        .build()
        .unwrap_err();
    assert!(matches!(
        error,
        modtool_anno::cache::CacheError::UnsafePath(_)
    ));

    // Missing _tAll is a structured error for the _tAll-based modes.
    fs::rename(
        root.join("EditorFiles/_tAll"),
        root.join("EditorFiles/_tAll_moved"),
    )
    .unwrap();
    let error = CacheBuilder::new(layout.clone()).build().unwrap_err();
    assert!(matches!(
        error,
        modtool_anno::cache::CacheError::MissingInput(_)
    ));
    let error = CacheBuilder::new(layout.clone())
        .mode(CacheMode::CollectionOnly)
        .build()
        .unwrap_err();
    assert!(matches!(
        error,
        modtool_anno::cache::CacheError::MissingInput(_)
    ));
}
