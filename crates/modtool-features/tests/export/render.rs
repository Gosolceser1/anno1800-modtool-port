use super::*;

#[test]
fn render_export_outputs_is_side_effect_free_without_chain() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    let request = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Item,
        "Render Only",
        "1400001500",
    )
    .with_save_xml(save_with_asset(
        "1400001500",
        &asset_body("1400001500", "GuildhouseItem", "Render Only", "0"),
    ));
    let rendered = render_export_outputs(&request).unwrap();
    let document = parse_text(&rendered.assets_xml);
    let ops = modops_of(&document);
    assert_eq!(ops.len(), 1);
    assert!(path_text_of(&document, ops[0], &["Asset", "ModTool", "ModToolAuthor"]).is_some());
    assert_eq!(rendered.allocated_guids, Vec::<Guid>::new());
    assert!(rendered.build_menu.is_none());
    assert!(rendered.chain.is_none());
    assert!(rendered.trigger_generation.is_none());
    assert!(rendered.reset_trigger.is_none());
    assert!(rendered.duplicate_guids.is_empty());
    // No mod folder and no audio/trigger files were created by rendering.
    assert!(!layout.new_mods_dir.exists());
    assert!(!layout.new_mods_dir.join("_render_only").exists());

    // The default ModToolTrigger is the always-true radio (3).
    assert_eq!(
        path_text_of(&document, ops[0], &["Asset", "ModTool", "ModToolTrigger"]).as_deref(),
        Some("3;;;;;;;;")
    );
}

#[test]
fn vehicle_skin_language_entries_reads_skin_wrappers() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    let t_all = app.join("EditorFiles/_tAll");
    write_file(
        &t_all.join("5000 [Skin_MOD].xml"),
        r#"<ModOps><ModOp GUID='5000' Type="Replace" Path="/"><Asset><Template>Skin</Template><Values>
<Standard><GUID>5000</GUID><Name>Skin</Name></Standard>
<Skin><SkinName>5001</SkinName><SkinDescription>5002</SkinDescription></Skin>
</Values></Asset></ModOp></ModOps>"#,
    );
    write_file(
        &t_all.join("5010 [Skin no desc].xml"),
        r#"<ModOps><ModOp GUID='5010' Type="Replace" Path="/"><Asset><Values>
<Skin><SkinName>5011</SkinName></Skin>
</Values></Asset></ModOp></ModOps>"#,
    );
    let dictionary = dictionary(&[
        ("5000", "Red Skin"),
        ("5001", "Bright Red"),
        ("5002", "A red paint job"),
        ("5010", "No Description Skin"),
        ("5011", "No Description Skin"),
    ]);
    let entries = vehicle_skin_language_entries(
        &layout,
        &["5000".to_owned(), "5010".to_owned(), "9999".to_owned()],
        &dictionary,
    )
    .unwrap();
    assert_eq!(
        entries,
        vec![
            ("5001".to_owned(), "Red Skin".to_owned()),
            ("5002".to_owned(), "A red paint job".to_owned()),
            ("5011".to_owned(), "No Description Skin".to_owned()),
        ]
    );
}
