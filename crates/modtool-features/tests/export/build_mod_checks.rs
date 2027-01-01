use super::*;

#[test]
fn build_mod_validation_and_non_fatal_warnings() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));

    // Empty cleaned object name.
    let empty_name = ExportRequest::new(layout.clone(), LegacyEditor::Item, "", "1400001400");
    assert!(matches!(
        plan_export(&empty_name),
        Err(ExportError::InvalidInput(_))
    ));
    assert!(matches!(
        build_mod(&empty_name),
        Err(ExportError::InvalidInput(_))
    ));

    // Invalid tag content type (line break / comment delimiter).
    let mut bad_tag =
        ExportRequest::new(layout.clone(), LegacyEditor::Item, "Bad Tag", "1400001400")
            .with_tag_type("Bad--Tag");
    bad_tag.save = SaveXml::Inline(save_with_asset(
        "1400001400",
        &asset_body("1400001400", "GuildhouseItem", "Bad Tag", "0"),
    ));
    assert!(matches!(
        plan_export(&bad_tag),
        Err(ExportError::Metadata(_))
    ));

    // Missing save file.
    let missing_save = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Item,
        "Missing Save",
        "1400001400",
    )
    .with_save_file(temp.path().join("does-not-exist.xml"));
    assert!(matches!(
        plan_export(&missing_save),
        Err(ExportError::MissingInput(_))
    ));
    assert!(matches!(
        build_mod(&missing_save),
        Err(ExportError::MissingInput(_))
    ));

    // Save document without ModOp/Asset: render fails before anything is written.
    let empty_save = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Item,
        "Empty Save",
        "1400001400",
    )
    .with_save_xml("<ModOps/>\n");
    let error = build_mod(&empty_save).unwrap_err();
    assert!(matches!(error, ExportError::InvalidInput(_)), "{error}");
    assert!(!layout.new_mods_dir.join("_empty_save").exists());
    assert!(
        !layout.new_mods_dir.exists(),
        "nothing may be created for a failed export"
    );

    // Wrong root element is reported as a ModOps validation problem.
    let wrong_root = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Item,
        "Wrong Root",
        "1400001400",
    )
    .with_save_xml("<Asset><Values/></Asset>");
    let error = plan_export(&wrong_root).unwrap_err();
    assert!(
        matches!(
            error,
            ExportError::InvalidSaveXml(_) | ExportError::ModOps(_)
        ),
        "{error}"
    );

    // Unsafe modinfo name / model path are rejected in the preflight.
    let mut bad_modinfo =
        ExportRequest::new(layout.clone(), LegacyEditor::Item, "Bad Info", "1400001400")
            .with_save_xml(save_with_asset(
                "1400001400",
                &asset_body("1400001400", "GuildhouseItem", "Bad Info", "0"),
            ));
    bad_modinfo.modinfo = Some(ModInfoRequest {
        file_name: Some("../modinfo.json".to_owned()),
        ..ModInfoRequest::default()
    });
    assert!(matches!(
        plan_export(&bad_modinfo),
        Err(ExportError::UnsafePath { .. })
    ));
    let bad_model = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Item,
        "Bad Model",
        "1400001400",
    )
    .with_save_xml(save_with_asset(
        "1400001400",
        &asset_body("1400001400", "GuildhouseItem", "Bad Model", "0"),
    ))
    .with_model(ModelRequest::new("../evil.cfg"));
    assert!(matches!(
        plan_export(&bad_model),
        Err(ExportError::UnsafePath { .. })
    ));

    // Missing icon and missing model are non-fatal warnings; the export still
    // produces a usable mod folder.
    let mut warnings_request =
        ExportRequest::new(layout.clone(), LegacyEditor::Item, "Warn Me", "1400001400")
            .with_save_xml(save_with_asset(
                "1400001400",
                &asset_body("1400001400", "GuildhouseItem", "Warn Me", "0"),
            ))
            .with_icon(temp.path().join("missing-icon.png"))
            .with_model(ModelRequest::new("data/graphics/missing/model.cfg"));
    warnings_request.mirror_icon_to_app = false;
    let result = build_mod(&warnings_request).unwrap();
    assert_eq!(result.folder_name, "_warn_me");
    let icon = result.icon.as_ref().unwrap();
    assert!(!icon.copied && !icon.mirrored);
    assert!(
        result
            .warnings
            .iter()
            .any(|warning| warning.contains("icon source is missing"))
    );
    assert!(
        result
            .warnings
            .iter()
            .any(|warning| warning.contains("model source file is missing"))
    );
    assert!(
        !result
            .mod_dir
            .join("data/modgraphics/icons/icon_warn_me.png")
            .exists()
    );
    assert!(
        !result
            .mod_dir
            .join("data/graphics/missing/model.cfg")
            .exists()
    );
    assert!(result.assets_xml_path().is_file());
}

/// What only the loader of Anno 117 reads is never written: Anno 1800 would
/// leave such an operation undone without a word.
#[test]
fn a_mod_with_what_only_anno_117_reads_is_not_written() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    let good = save_with_asset(
        "1400001400",
        &asset_body("1400001400", "GuildhouseItem", "For 117", "0"),
    );
    let request = |save: String| {
        ExportRequest::new(layout.clone(), LegacyEditor::Item, "For 117", "1400001400")
            .with_save_xml(save)
    };
    for extra in [
        "<ModOp Type=\"add\" GUID=\"1010017\" Path=\"/Values/Cost\" MaxRepeat=\"2\"><A>1</A></ModOp>",
        "<ModOp Type=\"merge\" GUID=\"1010017\" Property=\"/Values/Cost\"><A>1</A></ModOp>",
        "<ModOp Type=\"merge\" GUID=\"1010017\" Path=\"/Values/Cost\"><A><ModValue Add=\"1\"/></A></ModOp>",
    ] {
        let save = good.replace("</ModOps>", &format!("{extra}</ModOps>"));
        assert_ne!(save, good);
        let error = build_mod(&request(save)).unwrap_err();
        assert!(
            matches!(&error, ExportError::InvalidSaveXml(text) if text.contains("Anno 117")),
            "{extra}: {error}"
        );
        assert!(!layout.new_mods_dir.exists(), "{extra}");
    }
    // The same mod without it is written.
    build_mod(&request(good)).unwrap();
}

/// `add_effect_lists` appends the item's effect list ModOps after the render
/// validation; the finished `assets.xml` is checked again before anything is
/// written.
#[test]
fn build_mod_rejects_invalid_assets_xml_after_effect_lists() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    write_file(
        &app.join("EditorFiles/_lEffectsMODs/1400000077 [my_list_MOD].xml"),
        "<ModOps><ModOp GUID=\"6000018, 6000019\" Type=\"AddNextSibling\"><Asset><Template>ItemEffectTargetPool</Template><Values><Standard><GUID>1400000077</GUID></Standard></Values></Asset></ModOp></ModOps>",
    );
    let save = "<ModOps><ModOp GUID='191388' Type=\"addNextSibling\"><Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>1400001600</GUID><Name>Item</Name></Standard><ItemEffect><EffectTargets><Item><GUID>1400000077</GUID></Item></EffectTargets></ItemEffect></Values></Asset></ModOp></ModOps>";
    let request = ExportRequest::new(layout.clone(), LegacyEditor::Item, "Item", "1400001600")
        .with_save_xml(save);
    let error = build_mod(&request).unwrap_err();
    assert!(matches!(error, ExportError::InvalidSaveXml(_)), "{error}");
    assert!(
        !layout.new_mods_dir.exists(),
        "nothing may be created for a failed export"
    );
}

/// The Anno 117 guard is the last word on the final text: an effect list that
/// enters after the render validation with `MaxRepeat`, `Property`,
/// `SkipParent` or `ModValue` is not written.
#[test]
fn build_mod_rejects_anno_117_only_syntax_from_effect_lists() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    let save = "<ModOps><ModOp GUID='191388' Type=\"addNextSibling\"><Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>1400001600</GUID><Name>Item</Name></Standard><ItemEffect><EffectTargets><Item><GUID>1400000077</GUID></Item></EffectTargets></ItemEffect></Values></Asset></ModOp></ModOps>";
    let request = ExportRequest::new(layout.clone(), LegacyEditor::Item, "Item", "1400001600")
        .with_save_xml(save);
    for (attribute, body) in [
        ("MaxRepeat=\"2\" ", ""),
        ("Property=\"/Values/Cost\" ", ""),
        ("SkipParent=\"1\" ", ""),
        ("", "<A><ModValue Add=\"1\"/></A>"),
    ] {
        write_file(
            &app.join("EditorFiles/_lEffectsMODs/1400000077 [my_list_MOD].xml"),
            format!(
                "<ModOps><ModOp GUID=\"6000018\" {attribute}Type=\"AddNextSibling\"><Asset><Template>ItemEffectTargetPool</Template><Values><Standard><GUID>1400000077</GUID></Standard></Values></Asset>{body}</ModOp></ModOps>"
            ),
        );
        let error = build_mod(&request).unwrap_err();
        assert!(
            matches!(&error, ExportError::InvalidSaveXml(text) if text.contains("Anno 117")),
            "{attribute}{body}: {error}"
        );
        assert!(!layout.new_mods_dir.exists(), "{attribute}{body}");
    }
}

/// Joining turns two alike operations into one comma-separated operation and
/// the written file stays a valid ModOps document.
#[test]
fn a_joined_item_export_writes_valid_assets_xml() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    let save = "<ModOps>\n<ModOp GUID='191388' Type=\"addNextSibling\"><Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>1400001600</GUID><Name>Item</Name></Standard></Values></Asset></ModOp>\n<ModOp GUID='101' Type=\"replace\" Path=\"/Values/Standard/Name\"><Name>Changed</Name></ModOp>\n<ModOp GUID='102' Type=\"replace\" Path=\"/Values/Standard/Name\"><Name>Changed</Name></ModOp>\n</ModOps>";
    let request = ExportRequest::new(layout.clone(), LegacyEditor::Item, "Item", "1400001600")
        .with_save_xml(save);
    let result = build_mod(&request).unwrap();
    let bytes = fs::read(result.assets_xml_path()).unwrap();
    let text = String::from_utf8(bytes.clone()).unwrap();
    assert!(text.contains("GUID=\"101,102\""), "{text}");
    let document = modtool_mods::ModOpsDocument::parse_bytes(&bytes).unwrap();
    assert!(document.is_valid(), "{:?}", document.issues());
}
