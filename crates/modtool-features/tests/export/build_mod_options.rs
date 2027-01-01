use super::*;

#[test]
fn build_mod_public_writes_default_modinfo_and_vehicle_skips_build_blocker() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    let model_dir = app.join("modgraphics/data/graphics/test");
    write_file(&model_dir.join("model.cfg"), b"<Model/>\n");
    write_file(&model_dir.join("model.ifo"), b"<Info>\n  <Foo/>\n</Info>\n");
    let icon = temp.path().join("icon.png");
    write_file(&icon, ICON_BYTES);

    // --- Public: MAKEJSON runs by default, BuildBlocker is inserted --------
    let save = save_with_asset(
        "1400001100",
        &asset_body("1400001100", "PublicBuilding", "Test Public", "1400001101"),
    );
    let request = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Public,
        "Test Public",
        "1400001100",
    )
    .with_description("A public building", "1400001101")
    .with_region("Moderate")
    .with_save_xml(save)
    .with_icon(&icon)
    .with_model(ModelRequest::new("data/graphics/test/model.cfg"))
    .with_languages(LanguagesRequest::new(dictionary(&[
        ("1400001100", "Test Public"),
        ("1400001101", "A public building"),
    ])));
    let result = build_mod(&request).unwrap();
    assert_eq!(result.folder_name, "_test_public_aw");
    assert_eq!(result.mod_dir, layout.new_mods_dir.join("_test_public_aw"));
    let modinfo = result.modinfo.as_ref().expect("Public must write MAKEJSON");
    assert_eq!(modinfo.info.mod_id, "modtool_test_public_aw_1400001100");
    assert_eq!(
        modinfo.info.description.english.as_deref(),
        Some("Test Public")
    );
    assert_eq!(
        modinfo.info.category.english.as_deref(),
        Some("PublicBuilding")
    );
    assert_eq!(modinfo.info.mod_name.english, "test_public_aw");
    assert_eq!(modinfo.info.creator_name, "Test Author");
    let model = result.model.as_ref().unwrap();
    assert!(model.build_blocker_added);
    let ifo = read_text(model.ifo_destination.as_ref().unwrap());
    assert!(ifo.contains("      <xf>1.5</xf>\n      <zf>1.5</zf>"));
    assert!(ifo.contains("      <xf>-1.5</xf>\n      <zf>-1.5</zf>"));
    assert!(result.mod_dir.join("modtool.tag").is_file());
    assert_eq!(result.tag_contents, "[ModTool]\r\nPublic\r\n");
    let assets = parse_file(&result.assets_xml_path());
    let ops = modops_of(&assets);
    assert_eq!(ops.len(), 1);
    assert_eq!(
        path_text_of(&assets, ops[0], &["Asset", "ModTool", "ModToolTrigger"]).as_deref(),
        Some("3;;;;;;;;")
    );
    // No build menu / pools / triggers were requested: no ModToolMenu/EffectList.
    let modtool = assets
        .child(assets.find_path(ops[0], &["Asset"]).unwrap(), "ModTool")
        .unwrap();
    assert!(assets.child(modtool, "ModToolMenu").is_none());
    assert!(assets.child(modtool, "ModToolEffectList").is_none());
    // SAFELANGUAGES wrote the object name and description entries.
    let english = parse_file(&result.mod_dir.join("data/config/gui/texts_english.xml"));
    assert_eq!(
        text_entries(&english),
        vec![
            ("1400001100".to_owned(), "Test Public".to_owned()),
            ("1400001101".to_owned(), "A public building".to_owned()),
        ]
    );

    // --- Vehicle: no region suffix, no BuildBlocker, no modinfo ------------
    let save = save_with_asset(
        "1400001200",
        &asset_body("1400001200", "Ship", "Test Ship", "0"),
    );
    let mut request = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Vehicle,
        "Test Ship",
        "1400001200",
    )
    .with_region("Moderate")
    .with_save_xml(save)
    .with_model(ModelRequest::new("data/graphics/test/model.cfg"));
    request.languages = Some(LanguagesRequest::new(dictionary(&[(
        "1400001200",
        "Test Ship",
    )])));
    let result = build_mod(&request).unwrap();
    assert_eq!(result.folder_name, "_test_ship");
    assert_eq!(result.tag_contents, "[ModTool]\r\nVehicle\r\n");
    assert!(result.modinfo.is_none());
    assert!(!result.mod_dir.join("modinfo.json").exists());
    assert!(!result.files.iter().any(|file| file.contains("modinfo")));
    let model = result.model.as_ref().unwrap();
    assert!(!model.build_blocker_added);
    assert!(!read_text(model.ifo_destination.as_ref().unwrap()).contains("BuildBlocker"));
    assert_eq!(
        text_entries(&parse_file(
            &result.mod_dir.join("data/config/gui/texts_english.xml")
        )),
        vec![("1400001200".to_owned(), "Test Ship".to_owned())]
    );
}

#[test]
fn build_mod_never_writes_invalid_version_override() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    let save = save_with_asset(
        "1400001300",
        &asset_body("1400001300", "PublicBuilding", "Test Public", "0"),
    );
    fs::create_dir_all(&layout.new_mods_dir).unwrap();
    let request = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Public,
        "Test Public",
        "1400001300",
    )
    .with_save_xml(save)
    .with_modinfo(ModInfoRequest {
        version: Some("1".to_owned()),
        ..ModInfoRequest::default()
    });
    let error = build_mod(&request).expect_err("Version 1 must not be written");
    let target = layout.new_mods_dir.join("_test_public_aw");
    assert!(!target.exists(), "{error}");
    assert!(!target.join("modinfo.json").exists());
    assert_eq!(fs::read_dir(&layout.new_mods_dir).unwrap().count(), 0);
}

#[test]
fn build_mod_overwrite_policy_atomicity_and_self_save() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    let target = layout.new_mods_dir.join("_test_factory_aw");
    write_file(&target.join("old-marker.txt"), "old mod content");
    write_file(
        &target.join("data/config/export/main/asset/assets.xml"),
        save_with_asset(
            "1400001000",
            &asset_body("1400001000", "FactoryBuilding7", "Old Factory", "0"),
        ),
    );
    let request = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Factory,
        "Test Factory",
        "1400001000",
    )
    .with_region("Moderate")
    .with_save_xml(factory_save());

    // Preflight sees the folder; the default policy refuses and keeps it.
    let plan = plan_export(&request).unwrap();
    assert!(plan.exists);
    let error = build_mod(&request).unwrap_err();
    assert!(matches!(error, ExportError::ModExists(_)), "{error}");
    assert!(target.join("old-marker.txt").is_file());
    assert_eq!(
        fs::read_dir(&layout.new_mods_dir).unwrap().count(),
        1,
        "no staging folder may be left behind"
    );

    // A failure during rendering (missing production-chain template) must not
    // touch the existing mod folder either (the original DirRemove'd it first).
    fs::remove_file(app.join("res/chain_add.xml")).unwrap();
    fs::remove_file(app.join("res/chain_replace.xml")).unwrap();
    let mut failing = request.clone();
    failing.overwrite = OverwritePolicy::Replace;
    failing.outputs.chain = Some(ChainOutputRequest {
        icon: "data/modgraphics/icons/icon_test.png".to_owned(),
        chain_guid: "1400001001".to_owned(),
        tiers: FactoryTierData::default(),
    });
    let error = build_mod(&failing).unwrap_err();
    assert!(matches!(error, ExportError::BuildMenu(_)), "{error}");
    assert!(
        target.join("old-marker.txt").is_file(),
        "old mod must survive a failed export"
    );
    assert_eq!(fs::read_dir(&layout.new_mods_dir).unwrap().count(), 1);

    // Saving from *inside* the replaced folder: the save file is read before
    // the old folder is swapped out, so the input cannot be lost.
    write_file(
        &target.join("data/config/export/main/asset/assets.xml"),
        factory_save().replace("<ModOps>\n", "<ModOps>\n<!-- original save marker -->\n"),
    );
    let mut self_save = request.clone();
    self_save.overwrite = OverwritePolicy::Replace;
    self_save.save = SaveXml::File(target.join("data/config/export/main/asset/assets.xml"));
    let result = build_mod(&self_save).unwrap();
    assert!(result.replaced_existing);
    assert!(!target.join("old-marker.txt").exists());
    let assets = read_text(&result.assets_xml_path());
    assert!(assets.contains("<!-- original save marker -->"));
    assert!(assets.contains("<ModTool>"));
    assert!(assets.contains("<Name>Test Factory</Name>"));

    // Duplicate GUIDs in another mod are reported; the export's own target
    // folder (here the old _test_factory_aw) is not a duplicate.
    let other = layout
        .new_mods_dir
        .join("_other_mod/data/config/export/main/asset/assets.xml");
    write_file(
        &other,
        save_with_asset(
            "1400001000",
            &asset_body("1400001000", "FactoryBuilding7", "Other Factory", "0"),
        ),
    );
    let mut duplicate_check = request.clone();
    duplicate_check.save = SaveXml::Inline(factory_save());
    duplicate_check.outputs = ExportOutputs::default();
    let plan = plan_export(&duplicate_check).unwrap();
    assert_eq!(plan.duplicate_guids, vec!["_other_mod"]);
    duplicate_check.overwrite = OverwritePolicy::Replace;
    let result = build_mod(&duplicate_check).unwrap();
    assert_eq!(result.duplicate_guids, vec!["_other_mod"]);
    assert!(
        result
            .warnings
            .iter()
            .any(|warning| warning.contains("double GUIDs found in: _other_mod")),
        "{:?}",
        result.warnings
    );
}

#[test]
fn build_mod_install_backup_dry_run_and_failure_reporting() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    let game_mods = temp.path().join("game/mods");
    write_file(&game_mods.join("_simple_mod/old.txt"), "old installed mod");
    let save = save_with_asset(
        "1400001300",
        &asset_body("1400001300", "GuildhouseItem", "Simple Mod", "0"),
    );

    // Backup policy: the old installed mod is moved to -<name>.0001.
    let request = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Item,
        "Simple Mod",
        "1400001300",
    )
    .with_save_xml(save.clone())
    .with_install(InstallOptions {
        target: Some(game_mods.clone()),
        backup_existing: true,
        dry_run: false,
    });
    let result = build_mod(&request).unwrap();
    assert_eq!(result.folder_name, "_simple_mod");
    let install = result.install.as_ref().expect("install outcome");
    assert_eq!(install.action, InstallAction::Backup);
    let backup = install.backup_path.as_ref().expect("backup path");
    assert_eq!(backup, &game_mods.join("-_simple_mod.0001"));
    assert_eq!(read_text(&backup.join("old.txt")), "old installed mod");
    assert!(
        game_mods
            .join("_simple_mod/data/config/export/main/asset/assets.xml")
            .is_file()
    );
    assert!(game_mods.join("_simple_mod/modtool.tag").is_file());
    // The installed files match the new_mods folder.
    assert_eq!(
        fs::read(game_mods.join("_simple_mod/data/config/export/main/asset/assets.xml")).unwrap(),
        fs::read(result.assets_xml_path()).unwrap()
    );

    // Dry-run install: plan only, nothing is copied to the game directory.
    let dry_target = temp.path().join("game/mods-dry");
    let dry = ExportRequest::new(layout.clone(), LegacyEditor::Item, "Dry Run", "1400001310")
        .with_save_xml(save_with_asset(
            "1400001310",
            &asset_body("1400001310", "GuildhouseItem", "Dry Run", "0"),
        ))
        .with_install(InstallOptions {
            target: Some(dry_target.clone()),
            backup_existing: false,
            dry_run: true,
        });
    let result = build_mod(&dry).unwrap();
    assert_eq!(result.folder_name, "_dry_run");
    let install = result.install.as_ref().expect("dry-run outcome");
    assert!(install.dry_run);
    assert_eq!(install.action, InstallAction::Install);
    assert!(!dry_target.join("_dry_run").exists());
    assert!(!layout.new_mods_dir.join("_dry_run/assets.xml").is_file());
    assert!(
        layout
            .new_mods_dir
            .join("_dry_run/data/config/export/main/asset/assets.xml")
            .is_file()
    );

    // Install failure: the mod folder is still created and the failure is
    // reported in install_error + warnings (AUTOINSTALL's "Error installing MOD!").
    let broken_root = temp.path().join("game/mods-broken");
    write_file(
        &broken_root,
        "a file where the mod root should be a directory",
    );
    let failing = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Item,
        "Failing Mod",
        "1400001320",
    )
    .with_save_xml(save_with_asset(
        "1400001320",
        &asset_body("1400001320", "GuildhouseItem", "Failing Mod", "0"),
    ))
    .with_install(InstallOptions {
        target: Some(broken_root.clone()),
        backup_existing: false,
        dry_run: false,
    });
    let result = build_mod(&failing).unwrap();
    assert_eq!(result.folder_name, "_failing_mod");
    assert!(result.install.is_none());
    let message = result.install_error.expect("install error message");
    assert!(message.contains("MOD NOT installed"), "{message}");
    assert!(
        result
            .warnings
            .iter()
            .any(|warning| warning.contains("MOD NOT installed"))
    );
    assert!(
        result
            .mod_dir
            .join("data/config/export/main/asset/assets.xml")
            .is_file()
    );
}

/// ICONCOPY (74713-74723): a picture that is only there as `.dds` goes into
/// the mod as a PNG.
#[test]
fn a_dds_icon_is_saved_as_png() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    // One blue pixel, 32 bits, not compressed.
    let mut dds = b"DDS ".to_vec();
    let numbers: [u32; 31] = [
        124,
        0x100F,
        1,
        1,
        4,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        32,
        0x41,
        0,
        32,
        0x00FF_0000,
        0x0000_FF00,
        0x0000_00FF,
        0xFF00_0000,
        0x1000,
        0,
        0,
        0,
        0,
    ];
    for number in numbers {
        dds.extend(number.to_le_bytes());
    }
    dds.extend([255, 0, 0, 255]);
    let icon = temp.path().join("icon_0.dds");
    write_file(&icon, &dds);
    let mut request = ExportRequest::new(layout, LegacyEditor::Item, "Blue", "1400001500")
        .with_save_xml(save_with_asset(
            "1400001500",
            &asset_body("1400001500", "GuildhouseItem", "Blue", "0"),
        ))
        .with_icon(&icon);
    request.mirror_icon_to_app = false;
    let result = build_mod(&request).unwrap();
    let written = result.icon.as_ref().unwrap();
    assert!(written.copied);
    let file = written.destination.as_ref().unwrap();
    assert_eq!(file.extension().unwrap(), "png");
    let bytes = fs::read(file).unwrap();
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
}
