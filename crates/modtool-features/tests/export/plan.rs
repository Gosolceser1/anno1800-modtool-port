use super::*;

// ---------------------------------------------------------------------------
// Duplicate-GUID scan / plan_export
// ---------------------------------------------------------------------------

#[test]
fn scan_duplicate_guids_reports_other_mods_and_normalizes() {
    let temp = tempfile::TempDir::new().unwrap();
    let mods = temp.path().join("new_mods");
    let write_mod = |folder: &str, guids: &[&str]| {
        let asset = asset_body(guids[0], "Product", "X", "0");
        write_file(
            &mods
                .join(folder)
                .join("data/config/export/main/asset/assets.xml"),
            save_with_asset(guids[0], &asset),
        );
    };
    write_mod("_mod_a", &["1400002000"]);
    write_mod("_mod_b", &["1400002001"]);
    write_mod("_mod_c", &["1400002000"]);
    fs::create_dir_all(mods.join("_no_assets")).unwrap();
    write_file(
        &mods.join(".hidden/data/config/export/main/asset/assets.xml"),
        save_with_asset("1400002000", &asset_body("1400002000", "Product", "X", "0")),
    );
    // Malformed assets.xml is skipped, not fatal.
    write_file(
        &mods.join("_broken/data/config/export/main/asset/assets.xml"),
        "<ModOps><ModOp>",
    );

    let affected = scan_duplicate_guids(
        &mods,
        &["1400002000".to_owned(), "01400002000".to_owned()],
        None,
    )
    .unwrap();
    assert_eq!(affected, vec!["_mod_a", "_mod_c"]);
    // Excluding the export's own target folder avoids the self-report.
    let affected = scan_duplicate_guids(&mods, &["1400002000".to_owned()], Some("_mod_c")).unwrap();
    assert_eq!(affected, vec!["_mod_a"]);
    // Missing new_mods directory -> empty result; empty GUID list -> empty.
    assert!(
        scan_duplicate_guids(
            &temp.path().join("missing"),
            &["1400002000".to_owned()],
            None
        )
        .unwrap()
        .is_empty()
    );
    assert!(scan_duplicate_guids(&mods, &[], None).unwrap().is_empty());
}

#[test]
fn plan_export_reports_names_paths_and_duplicates() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    // Another mod already uses GUID 1400001000.
    let other = layout
        .new_mods_dir
        .join("_other_mod/data/config/export/main/asset/assets.xml");
    write_file(
        &other,
        save_with_asset(
            "1400001000",
            &asset_body("1400001000", "FactoryBuilding7", "Other", "0"),
        ),
    );
    let icon = temp.path().join("icon.png");
    write_file(&icon, ICON_BYTES);
    let mut request = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Factory,
        "Test Factory",
        "1400001000",
    )
    .with_description("A test factory", "1400001002")
    .with_region("Moderate")
    .with_icon(&icon)
    .with_model(ModelRequest::new("data/graphics/test/model.cfg"));
    request.save = SaveXml::Inline(factory_save());
    request.modinfo = Some(ModInfoRequest::default());
    let plan: ExportPlan = plan_export(&request).unwrap();
    assert_eq!(plan.editor, LegacyEditor::Factory);
    assert_eq!(plan.icon_name, "test_factory");
    assert_eq!(plan.mod_name, "test_factory_aw");
    assert_eq!(plan.folder_name, "_test_factory_aw");
    assert_eq!(plan.mod_dir, layout.new_mods_dir.join("_test_factory_aw"));
    assert!(!plan.exists);
    assert_eq!(plan.tag_type, "Factory");
    assert_eq!(
        plan.assets_xml_path,
        plan.mod_dir
            .join("data/config/export/main/asset/assets.xml")
    );
    assert_eq!(
        plan.icon_destination,
        Some(
            plan.mod_dir
                .join("data/modgraphics/icons/icon_test_factory.png")
        )
    );
    assert_eq!(
        plan.mirror_icon_destination,
        Some(app.join("modgraphics/data/modgraphics/icons/icon_test_factory.png"))
    );
    assert_eq!(
        plan.model_cfg_destination,
        Some(plan.mod_dir.join("data/graphics/test/model.cfg"))
    );
    assert_eq!(
        plan.model_ifo_destination,
        Some(plan.mod_dir.join("data/graphics/test/model.ifo"))
    );
    assert_eq!(plan.language_dir, plan.mod_dir.join(MOD_GUI_DIR));
    assert_eq!(plan.modinfo_path, Some(plan.mod_dir.join("modinfo.Json")));
    assert_eq!(plan.install_path, None);
    // Duplicate scan covers the asset GUID and description GUID; the plan uses
    // the GUIDs already present in the save document.
    assert_eq!(plan.duplicate_guids, vec!["_other_mod"]);
    assert!(plan.collector_guids.contains(&"1400001000".to_owned()));
    assert!(plan.collector_guids.contains(&"1400001002".to_owned()));

    // Public writes modinfo by default; non-Public only on request.
    let public = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Public,
        "Test Public",
        "1400001100",
    );
    assert!(plan_export(&public).unwrap().modinfo_path.is_some());
    let product = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Product,
        "Test Product",
        "1400001200",
    );
    assert!(plan_export(&product).unwrap().modinfo_path.is_none());
    // Sorter prefix affects folder and install path, not the mod name.
    let no_prefix = layout.clone().with_modtool_first(false);
    let mut request = ExportRequest::new(
        no_prefix,
        LegacyEditor::Factory,
        "Test Factory",
        "1400001000",
    )
    .with_region("Moderate");
    request.save = SaveXml::Inline(factory_save());
    request.install.target = Some(temp.path().join("game/mods"));
    let plan = plan_export(&request).unwrap();
    assert_eq!(plan.folder_name, "test_factory_aw");
    assert_eq!(
        plan.install_path,
        Some(temp.path().join("game/mods/test_factory_aw"))
    );

    // Existing folder is reported for the overwrite prompt.
    let mut existing = request.clone();
    existing.mod_name = Some("other_mod".to_owned());
    existing.layout = layout.clone();
    existing.install.target = None;
    let plan = plan_export(&existing).unwrap();
    assert!(plan.exists);
}
