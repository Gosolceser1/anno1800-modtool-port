use super::*;

// ---------------------------------------------------------------------------
// Public re-exports and further defect coverage
// ---------------------------------------------------------------------------

#[test]
fn export_module_reexports_buildmenu_output_builders() {
    // The three OUTPUT* builders already ported in `buildmenu` are available
    // through the export module for GUI/CLI callers.
    let pool = modtool_features::export::output_pool_lists(
        &[PoolListRow {
            name: "112790".to_owned(),
            guid: "112790".to_owned(),
        }],
        "1400000001",
    )
    .unwrap();
    assert!(pool.contains("<ModOp Type=\"add\" GUID='112790'"));
    assert!(pool.contains("<!-- Pool Lists -->"));
    assert!(pool.contains("<GUID>1400000001</GUID>"));

    let layout = modtool_features::buildmenu::BuildMenuLayout::new("C:/modtool", "C:/mods");
    let menu = modtool_features::export::output_build_menu(
        &BuildMenuList {
            rows: vec![BuildMenuRow {
                menu_name: "Harbour".to_owned(),
                position_label: "before".to_owned(),
                object_name: "Test".to_owned(),
                menu_id: "112790".to_owned(),
                position_id: "1010207".to_owned(),
                mode: InsertMode::Before,
                emergency_position: 1,
            }],
        },
        "1400000001",
        None,
        &layout,
    )
    .unwrap();
    assert!(menu.xml.contains("addPrevSibling"));
    assert_eq!(menu.menu_string, "prev;112790;1010207;1");
    assert!(
        modtool_features::buildmenu::output_pool_lists(
            &[PoolListRow {
                name: "112790".to_owned(),
                guid: "112790".to_owned()
            }],
            "1400000001"
        )
        .is_some()
    );
}

#[test]
fn make_json_deduplicates_guids_and_keeps_template_duplicates() {
    let assets = r#"<ModOps>
  <ModOp GUID='1' Type="Replace" Path="/"><Asset><Template>Product</Template><Values><Standard><GUID>1400000601</GUID></Standard><Nested><Standard><GUID>1400000601</GUID></Standard></Nested></Values></Asset></ModOp>
  <ModOp GUID='2' Type="Replace" Path="/"><Asset><Template>Product</Template><Values><Standard><GUID>1400000602</GUID></Standard></Values></Asset></ModOp>
</ModOps>"#;
    let info = make_json(
        assets,
        "Dedupe",
        "Author",
        &dictionary(&[("1400000601", "Name One"), ("1400000602", "Name Two")]),
    )
    .unwrap();
    // The repeated Standard/GUID contributes one ID suffix and one text.
    assert_eq!(info.mod_id, "modtool_dedupe_1400000601_1400000602");
    assert_eq!(
        info.description.english.as_deref(),
        Some("Name One,Name Two")
    );
    // Template duplicates are kept, matching the shipped zzzTrigger format.
    assert_eq!(info.category.english.as_deref(), Some("Product,Product"));
}

#[test]
fn render_export_outputs_reallocates_chain_guid_when_equal_to_object() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    let mut request = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Factory,
        "Test Factory",
        "1400001000",
    )
    .with_region("Moderate")
    .with_save_xml(factory_save())
    .with_names(NameTable::from_pairs([("1400001000", "Test Factory")]))
    .with_guid_registry(factory_registry());
    request.outputs.chain = Some(ChainOutputRequest {
        icon: "data/modgraphics/icons/icon_test_factory.png".to_owned(),
        // The original allocated a fresh GUID only after selecting the
        // template (defect fixed in buildmenu); the port pre-allocates first.
        chain_guid: "1400001000".to_owned(),
        tiers: FactoryTierData::default(),
    });
    let rendered = render_export_outputs(&request).unwrap();
    let chain = rendered.chain.as_ref().expect("chain outcome");
    assert_eq!(chain.chain_guid, "1400000000");
    assert_eq!(chain.template, "chain_add.xml");
    assert_eq!(
        rendered
            .allocated_guids
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
        vec!["1400000000"]
    );
    assert!(
        rendered
            .registry
            .contains(Guid::parse("1400000000").unwrap())
    );
    let document = parse_text(&rendered.assets_xml);
    let ops = modops_of(&document);
    assert_eq!(ops.len(), 2);
    assert_eq!(document.attr(ops[1], "GUID").as_deref(), Some("500029"));
    assert_eq!(
        path_text_of(&document, ops[1], &["Asset", "Values", "Standard", "GUID"]).as_deref(),
        Some("1400000000")
    );
    assert_eq!(
        chain.t_all_file.file_name().unwrap().to_string_lossy(),
        "1400000000 [ PC Test Factory_MOD].xml"
    );
    assert!(chain.t_all_file.is_file());
    assert!(
        !layout.new_mods_dir.exists(),
        "rendering must not create the mod folder"
    );
}

#[test]
fn build_mod_vehicle_skin_languages_follow_savelanguage() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    write_file(
        &app.join("EditorFiles/_tAll/5000 [Skin_MOD].xml"),
        r#"<ModOps><ModOp GUID='5000' Type="Replace" Path="/"><Asset><Template>Skin</Template><Values>
<Standard><GUID>5000</GUID><Name>Skin</Name></Standard>
<Skin><SkinName>5001</SkinName><SkinDescription>5002</SkinDescription></Skin>
</Values></Asset></ModOp></ModOps>"#,
    );
    let save = save_with_asset(
        "1400001200",
        &asset_body("1400001200", "Ship", "Test Ship", "0"),
    );
    let request = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Vehicle,
        "Test Ship",
        "1400001200",
    )
    .with_region("Moderate")
    .with_save_xml(save)
    .with_languages(LanguagesRequest {
        dictionary: dictionary(&[
            ("1400001200", "Test Ship"),
            ("5000", "Red Skin"),
            ("5002", "A red paint job"),
        ]),
        skin_guids: vec!["5000".to_owned()],
        ..LanguagesRequest::default()
    });
    // Vehicle: no region suffix in the folder name.
    let result = build_mod(&request).unwrap();
    assert_eq!(result.folder_name, "_test_ship");
    let english = parse_file(&result.mod_dir.join("data/config/gui/texts_english.xml"));
    assert_eq!(
        text_entries(&english),
        vec![
            ("1400001200".to_owned(), "Test Ship".to_owned()),
            ("5001".to_owned(), "Red Skin".to_owned()),
            ("5002".to_owned(), "A red paint job".to_owned()),
        ]
    );
    // All eleven languages carry the skin rows too (SAVELANGUAGE loops).
    for file in &result.languages.files {
        assert_eq!(
            fs::read(file).unwrap(),
            fs::read(result.mod_dir.join("data/config/gui/texts_english.xml")).unwrap()
        );
    }
}

#[test]
fn build_mod_normalizes_legacy_encoding_to_utf8() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    // A legacy save declared as ISO-8859-1 with a Latin-1 umlaut.
    let mut save_bytes =
        b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?>\n<!-- Author: Test Author -->\n<ModOps>\n<ModOp GUID='114341' Type=\"addNextSibling\">\n<Asset>\n<Template>GuildhouseItem</Template>\n<Values>\n<Standard>\n<GUID>1400001600</GUID>\n<Name>B".to_vec();
    save_bytes.push(0xE4);
    save_bytes.extend_from_slice(
        b"ckerei</Name>\n</Standard>\n</Values>\n</Asset>\n</ModOp>\n</ModOps>\n",
    );
    let save = temp.path().join("save.xml");
    fs::write(&save, &save_bytes).unwrap();

    let request = ExportRequest::new(layout.clone(), LegacyEditor::Item, "Bäckerei", "1400001600")
        .with_save_file(&save);
    let result = build_mod(&request).unwrap();
    assert_eq!(result.folder_name, "_baeckerei");
    let output = fs::read(result.assets_xml_path()).unwrap();
    let text = String::from_utf8(output).expect("generated assets.xml must be UTF-8");
    // BEAUTIFYXML drops the declaration, so the file is read as UTF-8.
    assert!(text.starts_with("<ModOps>\r\n  <ModOp "), "{text}");
    assert!(text.contains("<Name>B\u{e4}ckerei</Name>"), "{text}");
    let document = parse_file(&result.assets_xml_path());
    let ops = modops_of(&document);
    assert_eq!(
        path_text_of(&document, ops[0], &["Asset", "Values", "Standard", "Name"]).as_deref(),
        Some("Bäckerei")
    );
    let english = parse_file(&result.mod_dir.join("data/config/gui/texts_english.xml"));
    assert_eq!(
        text_entries(&english),
        vec![("1400001600".to_owned(), "Bäckerei".to_owned())]
    );
}

#[test]
fn build_mod_modinfo_overrides() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    let save = save_with_asset(
        "1400001700",
        &asset_body("1400001700", "PublicBuilding", "Object Name", "1400001701"),
    );
    let mut request = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Public,
        "Object Name",
        "1400001700",
    )
    .with_description("Description Text", "1400001701")
    .with_save_xml(save)
    .with_languages(LanguagesRequest::new(dictionary(&[
        ("1400001700", "Object Name"),
        ("1400001701", "Description Text"),
    ])))
    .with_modinfo(ModInfoRequest {
        mod_name: Some("Custom Name".to_owned()),
        author: Some("Custom Author".to_owned()),
        version: Some("2.0.0".to_owned()),
        file_name: Some("modinfo.json".to_owned()),
        dictionary: Some(dictionary(&[("1400001700", "Custom Object")])),
        extra_texts: vec![("1400001700".to_owned(), "Overridden Name".to_owned())],
        ..ModInfoRequest::default()
    });
    request.mirror_icon_to_app = false;
    let result = build_mod(&request).unwrap();
    let report = result.modinfo.as_ref().expect("modinfo report");
    assert_eq!(report.path, result.mod_dir.join("modinfo.json"));
    assert!(report.path.is_file());
    // On Windows `modinfo.json` and `modinfo.json` are the same file; the
    // report path and the file list keep the requested spelling.
    assert!(result.files.contains(&"modinfo.json".to_owned()));
    assert_eq!(report.info.version, "2.0.0");
    assert_eq!(report.info.mod_id, "modtool_custom_name_1400001700");
    assert_eq!(report.info.mod_name.english, "Custom Name");
    assert_eq!(report.info.creator_name, "Custom Author");
    // extra_texts are applied after OBJTOLANGDICT and win over the language
    // dictionary (used e.g. for ADDGUITEXT texts added before MAKEJSON).
    assert_eq!(
        report.info.description.english.as_deref(),
        Some("Overridden Name")
    );
}

#[test]
fn build_mod_copies_extra_resources_and_validates_them() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    let extra_file = temp.path().join("extra/script.txt");
    write_file(&extra_file, "script body");
    let extra_dir = temp.path().join("extra/skin");
    write_file(&extra_dir.join("skin.dds"), b"skin texture");
    write_file(&extra_dir.join("nested/info.xml"), "<Skin/>");
    let save = save_with_asset(
        "1400001800",
        &asset_body("1400001800", "Ship", "Extra Ship", "0"),
    );
    let mut request = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Vehicle,
        "Extra Ship",
        "1400001800",
    )
    .with_save_xml(save)
    .with_extra_resources([
        ExtraResource::file(&extra_file, "data/scripts/extra.txt"),
        ExtraResource::directory(&extra_dir, "data/graphics/skins/extra"),
    ]);
    request.install.target = Some(temp.path().join("game/mods"));
    let result = build_mod(&request).unwrap();
    assert_eq!(
        read_text(&result.mod_dir.join("data/scripts/extra.txt")),
        "script body"
    );
    assert_eq!(
        fs::read(result.mod_dir.join("data/graphics/skins/extra/skin.dds")).unwrap(),
        b"skin texture"
    );
    assert!(
        result
            .mod_dir
            .join("data/graphics/skins/extra/nested/info.xml")
            .is_file()
    );
    assert_eq!(
        result.extra_resources,
        vec![
            "data/graphics/skins/extra/nested/info.xml".to_owned(),
            "data/graphics/skins/extra/skin.dds".to_owned(),
            "data/scripts/extra.txt".to_owned(),
        ]
    );
    for expected in [
        "data/scripts/extra.txt",
        "data/graphics/skins/extra/skin.dds",
        "data/graphics/skins/extra/nested/info.xml",
    ] {
        assert!(
            result.files.contains(&expected.to_owned()),
            "{:?}",
            result.files
        );
    }
    let install = result.install.as_ref().expect("install outcome");
    assert!(install.target.join("data/scripts/extra.txt").is_file());
    assert!(
        install
            .target
            .join("data/graphics/skins/extra/skin.dds")
            .is_file()
    );

    // Unsafe, missing and empty-root resources are rejected in the preflight.
    let bad_relative = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Vehicle,
        "Bad Extra",
        "1400001801",
    )
    .with_extra_resources([ExtraResource::file(&extra_file, "../escape.txt")]);
    assert!(matches!(
        plan_export(&bad_relative),
        Err(ExportError::UnsafePath { .. })
    ));
    let missing = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Vehicle,
        "Missing Extra",
        "1400001802",
    )
    .with_extra_resources([ExtraResource::file(
        temp.path().join("nope.txt"),
        "data/nope.txt",
    )]);
    assert!(matches!(
        plan_export(&missing),
        Err(ExportError::MissingInput(_))
    ));
    let empty_root = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Vehicle,
        "Empty Extra",
        "1400001803",
    )
    .with_extra_resources([ExtraResource::directory(&extra_dir, "")]);
    assert!(matches!(
        plan_export(&empty_root),
        Err(ExportError::InvalidInput(_))
    ));
}
