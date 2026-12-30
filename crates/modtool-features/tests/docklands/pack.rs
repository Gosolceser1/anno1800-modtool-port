use super::*;

// ---------------------------------------------------------------------------
// 5.55 move up/down + SORTTRADERS
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Export / import (BTEXPORT, LOADDOCKLANDS, PACKMOD, UNPACKMOD, CREATEMODTAG)
// ---------------------------------------------------------------------------

#[test]
fn exported_mod_can_be_imported_again() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    controller.select_trader(first_trader(131819)).unwrap();
    controller.state_mut().transfer_time_text = "10:00".to_owned();
    let name = export_mod_name("My Docklands", "dock_").unwrap();
    assert_eq!(name, "dock_my_docklands");
    let mods = fixture.app.join("new_mods");
    let package = mods.join(&name);
    controller.export_mod(&package).unwrap();
    assert_eq!(list_mods(&mods, "dock_"), [name]);
    let assets = package.join("data/config/export/main/asset/assets.xml");
    let combined = parse_file(&assets);
    let root = combined.root_element().unwrap();
    assert_eq!(
        combined.descendants_named(root, "ModOp").count(),
        15,
        "1 trade contract, 1 building, 2 triggers, 11 trigger definitions"
    );

    controller.restore_all_settings().unwrap();
    let saved = controller.state().transfer_time_text.clone();
    assert_ne!(saved, "10:00");
    controller.import_mod(&package).unwrap();
    assert_eq!(controller.state().transfer_time_text, "10:00");
    assert_eq!(controller.state().triggers.len(), 11);

    // A broken mod leaves the work alone.
    write_text(&assets, "<ModOps></ModOps>");
    assert!(controller.import_mod(&package).is_err());
    controller.refresh().unwrap();
    assert_eq!(controller.state().transfer_time_text, "10:00");
}

// ---------------------------------------------------------------------------
// PACKMOD / UNPACKMOD / CREATEMODTAG low-level defect tests
// ---------------------------------------------------------------------------

#[test]
fn split_packed_assets_validates_markers_and_extracted_files() {
    // Valid package, including CRLF and indented markers.
    let crlf = combined_two_files().replace('\n', "\r\n");
    let indented = crlf
        .replace("<!-- START", "  <!-- START")
        .replace("<!-- END", "  <!-- END");
    let files = split_packed_assets(&indented).unwrap();
    assert_eq!(files.len(), 2);
    assert_eq!(files[0].name, "100 [A].xml");
    assert_eq!(files[1].name, "200 [B].xml");
    for file in &files {
        let doc = Document::parse(&file.xml).unwrap();
        assert!(doc.is_well_formed());
        assert_eq!(
            doc.root_element().map(|root| doc.name(root)),
            Some(Some("ModOps"))
        );
        assert!(file.xml.starts_with("<ModOps>\r\n  <ModOp GUID=\""));
    }
    assert!(files[0].xml.contains("&lt;ModOps&gt; text"));
    assert!(files[0].xml.contains("<GUID>100</GUID>"));

    // Unsafe names.
    for bad in [
        "../evil.xml",
        "..\\evil.xml",
        "C:\\evil.xml",
        "sub/dir.xml",
        "no-extension",
        "evil.txt",
    ] {
        let xml = format!(
            "<ModOps>\n<!-- START {bad} -->\n{SAMPLE_MODOP_A}\n<!-- END {bad} -->\n</ModOps>\n"
        );
        assert!(
            matches!(
                split_packed_assets(&xml),
                Err(DocklandsError::UnsafeFileName(_))
            ),
            "name {bad:?} must be rejected"
        );
    }
    // Duplicate START marker.
    let duplicate = format!(
        "<ModOps>\n<!-- START 100 [A].xml -->\n{SAMPLE_MODOP_A}\n<!-- START 100 [A].xml -->\n{SAMPLE_MODOP_A}\n<!-- END 100 [A].xml -->\n</ModOps>\n"
    );
    assert!(matches!(
        split_packed_assets(&duplicate),
        Err(DocklandsError::InvalidData { .. })
    ));
    // END without START.
    assert!(matches!(
        split_packed_assets("<ModOps>\n<!-- END 100 [A].xml -->\n</ModOps>"),
        Err(DocklandsError::InvalidData { .. })
    ));
    // Mismatched END.
    let mismatched = format!(
        "<ModOps>\n<!-- START 100 [A].xml -->\n{SAMPLE_MODOP_A}\n<!-- END 200 [B].xml -->\n</ModOps>\n"
    );
    assert!(matches!(
        split_packed_assets(&mismatched),
        Err(DocklandsError::InvalidData { .. })
    ));
    // Nested START.
    let nested = format!(
        "<ModOps>\n<!-- START 100 [A].xml -->\n<!-- START 200 [B].xml -->\n{SAMPLE_MODOP_A}\n<!-- END 200 [B].xml -->\n<!-- END 100 [A].xml -->\n</ModOps>\n"
    );
    assert!(matches!(
        split_packed_assets(&nested),
        Err(DocklandsError::InvalidData { .. })
    ));
    // Missing END.
    let unclosed = format!("<ModOps>\n<!-- START 100 [A].xml -->\n{SAMPLE_MODOP_A}\n</ModOps>\n");
    assert!(matches!(
        split_packed_assets(&unclosed),
        Err(DocklandsError::InvalidData { .. })
    ));
    // No markers at all.
    assert!(matches!(
        split_packed_assets("<ModOps></ModOps>"),
        Err(DocklandsError::EmptyPackage(_))
    ));
    // Body that does not parse as XML.
    let broken = "<ModOps>\n<!-- START 100 [A].xml -->\n<ModOp><broken>\n<!-- END 100 [A].xml -->\n</ModOps>\n";
    assert!(matches!(
        split_packed_assets(broken),
        Err(DocklandsError::InvalidPackageFile { .. })
    ));
    // Arbitrary well-formed inner content is wrapped in <ModOps>; only
    // well-formedness is required (the legacy unpacker accepted any body).
    let other_root = "<ModOps>\n<!-- START 100 [A].xml -->\n<Other></Other>\n<!-- END 100 [A].xml -->\n</ModOps>\n";
    let files = split_packed_assets(other_root).unwrap();
    assert_eq!(files.len(), 1);
    assert!(files[0].xml.contains("<Other />"));
}

#[test]
fn pack_workspace_and_unpack_mod_into_are_staged_and_safe() {
    let temp = scratch_dir();
    let workspace = temp.path().join("work");
    write_text(
        &workspace.join("a.xml"),
        &format!("<ModOps>\n  {SAMPLE_MODOP_A}\n</ModOps>\n"),
    );
    write_text(
        &workspace.join("b.xml"),
        &format!("<?xml version=\"1.0\"?>\n<ModOps>\n  {SAMPLE_MODOP_B}\n</ModOps>\n"),
    );
    write_text(&workspace.join("notes.txt"), "not packed");
    write_text(
        &workspace
            .join("data")
            .join("config")
            .join("export")
            .join("main")
            .join("asset")
            .join("assets.xml"),
        "<ModOps><stale/></ModOps>",
    );
    write_text(
        &workspace
            .join("data")
            .join("config")
            .join("gui")
            .join("texts_german.xml"),
        WORKSPACE_TEXTS_XML,
    );
    write_file(
        &workspace
            .join("data")
            .join("modgraphics")
            .join("icons")
            .join("x.png"),
        b"icon",
    );

    let package = temp.path().join("package");
    let packed = pack_workspace(&workspace, &package).unwrap();
    assert_eq!(packed.files, vec!["a.xml".to_owned(), "b.xml".to_owned()]);
    assert_eq!(
        packed.data_files, 2,
        "texts + icon copied; stale combined assets.xml is skipped"
    );
    let combined_text = read_text(&packed.assets_path);
    let combined = parse_file(&packed.assets_path);
    assert_eq!(
        combined
            .descendants_named(combined.root_element().unwrap(), "ModOp")
            .count(),
        2
    );
    assert!(combined_text.contains("<!-- START a.xml -->"));
    assert!(combined_text.contains("<!-- START b.xml -->"));
    assert!(combined_text.contains("&lt;ModOps&gt; text"));
    assert_eq!(combined_text.matches("<ModOps>").count(), 1);
    let start =
        "<?xml version=\"1.0\"?>\r\n<ModOps>\r\n<!-- START a.xml -->\r\n  <ModOp GUID=\"100\"";
    assert!(combined_text.starts_with(start), "{combined_text}");
    assert!(combined_text.ends_with("</ModOp>\r\n<!-- END b.xml -->\r\n</ModOps>\r\n"));
    assert!(
        package
            .join("data")
            .join("config")
            .join("gui")
            .join("texts_german.xml")
            .is_file()
    );
    assert!(
        package
            .join("data")
            .join("modgraphics")
            .join("icons")
            .join("x.png")
            .is_file()
    );
    // The packed combined assets.xml is written to the standard data path and
    // replaces the stale workspace copy.
    assert_eq!(
        package
            .join("data")
            .join("config")
            .join("export")
            .join("main")
            .join("asset")
            .join("assets.xml"),
        packed.assets_path
    );
    assert!(read_text(&packed.assets_path).contains("<!-- START a.xml -->"));
    assert!(!package.join("notes.txt").exists());
    // Original workspace untouched by packing.
    assert!(workspace.join("a.xml").is_file());
    assert!(
        workspace
            .join("data")
            .join("config")
            .join("export")
            .join("main")
            .join("asset")
            .join("assets.xml")
            .is_file()
    );

    // CREATEMODTAG.
    let tag = write_modtool_tag(&package, "Test Type").unwrap();
    assert_eq!(tag.guids, vec!["100".to_owned(), "200".to_owned()]);
    assert_eq!(
        read_text(&tag.path),
        "[ModTool]\r\nTest Type\r\n\r\nGUIDs used:\r\n100\r\n200\r\n"
    );
    assert!(matches!(
        write_modtool_tag(&package.join("missing"), "Test"),
        Err(DocklandsError::MissingFile(_))
    ));

    // pack errors: empty folder and malformed source.
    let empty = temp.path().join("empty");
    fs::create_dir_all(&empty).unwrap();
    assert!(matches!(
        pack_workspace(&empty, &temp.path().join("out-empty")),
        Err(DocklandsError::EmptyPackage(_))
    ));
    write_text(&empty.join("bad.xml"), "<ModOps><broken>");
    assert!(matches!(
        pack_workspace(&empty, &temp.path().join("out-bad")),
        Err(DocklandsError::MalformedXml { .. })
    ));
    assert!(!temp.path().join("out-bad").exists());

    // UNPACKMOD: non-empty workspace guard, then successful swap.
    let unpacked_workspace = temp.path().join("unpacked");
    write_text(&unpacked_workspace.join("old.xml"), "<ModOps></ModOps>");
    write_text(&unpacked_workspace.join("data").join("old.txt"), "old");
    let outcome = unpack_mod_into(&package, &unpacked_workspace, &[]).unwrap();
    assert_eq!(outcome.files, vec!["a.xml".to_owned(), "b.xml".to_owned()]);
    assert_eq!(outcome.data_files, 2);
    assert!(!unpacked_workspace.join("old.xml").exists());
    assert!(!unpacked_workspace.join("data").join("old.txt").exists());
    assert!(unpacked_workspace.join("a.xml").is_file());
    assert!(unpacked_workspace.join("b.xml").is_file());
    assert!(
        unpacked_workspace
            .join("data")
            .join("config")
            .join("gui")
            .join("texts_german.xml")
            .is_file()
    );
    assert!(
        !unpacked_workspace
            .join("data")
            .join("config")
            .join("export")
            .join("main")
            .join("asset")
            .join("assets.xml")
            .exists()
    );
    let a_doc = parse_file(&unpacked_workspace.join("a.xml"));
    assert_eq!(
        a_doc
            .descendants_named(a_doc.root_element().unwrap(), "Name")
            .next()
            .and_then(|node| a_doc.text_content(node))
            .as_deref(),
        Some("A & B")
    );

    // A broken package must not destroy the current workspace.
    let bad_mod = temp.path().join("bad-mod");
    write_text(
        &bad_mod
            .join("data")
            .join("config")
            .join("export")
            .join("main")
            .join("asset")
            .join("assets.xml"),
        "<ModOps>\n<!-- START ../evil.xml -->\n<ModOp/>\n<!-- END ../evil.xml -->\n</ModOps>\n",
    );
    write_text(
        &bad_mod
            .join("data")
            .join("config")
            .join("gui")
            .join("texts_german.xml"),
        "new",
    );
    let before_a = fs::read(unpacked_workspace.join("a.xml")).unwrap();
    assert!(matches!(
        unpack_mod_into(&bad_mod, &unpacked_workspace, &[]),
        Err(DocklandsError::UnsafeFileName(_))
    ));
    assert_eq!(
        fs::read(unpacked_workspace.join("a.xml")).unwrap(),
        before_a
    );
    assert_eq!(
        read_text(
            &unpacked_workspace
                .join("data")
                .join("config")
                .join("gui")
                .join("texts_german.xml")
        ),
        WORKSPACE_TEXTS_XML,
        "data was not overwritten by the rejected package"
    );
    // Missing combined assets.xml.
    assert!(matches!(
        unpack_mod_into(&temp.path().join("no-such-mod"), &unpacked_workspace, &[]),
        Err(DocklandsError::MissingFile(_))
    ));
}
