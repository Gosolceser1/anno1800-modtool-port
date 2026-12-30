use super::*;

// ---------------------------------------------------------------------------
// ADDTRADER / DELETETRADER
// ---------------------------------------------------------------------------

#[test]
fn add_trader_writes_guids_texts_icons_and_xml() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    let source_bytes = fs::read(fixture.source().join(TRADE_CONTRACT_FILE)).unwrap();
    let text_path = fixture
        .workspace()
        .join("data")
        .join("config")
        .join("gui")
        .join("texts_german.xml");

    let added = controller
        .add_trader("Ye olde Shoppe", "A & B <shop>")
        .expect("add trader");
    assert_eq!(added.name, "Ye olde Shoppe");
    assert_eq!(added.description, "A & B <shop>");
    assert_ne!(added.guid, added.desc_guid);
    assert!(added.guid.value() >= 1_400_000_000);
    assert!(added.desc_guid.value() >= 1_400_000_000);
    // Allocated GUIDs must not collide with existing workspace GUIDs.
    for reserved in [131_819u32, 131_849, 140_000_023, 140_000_024, 1_620_000_105] {
        assert_ne!(added.guid.value(), reserved);
        assert_ne!(added.desc_guid.value(), reserved);
    }
    assert_eq!(
        added.icon_relative,
        "data/modgraphics/icons/icon_trader_ye_olde_shoppe.png"
    );
    assert_eq!(
        added.mood_relative,
        "data/modgraphics/icons/bgr_trader_ye_olde_shoppe.png"
    );
    assert_eq!(added.selected_index, 3);

    // Icon copies: template bytes, in the workspace and under @ScriptDir/modgraphics.
    let template = fs::read(
        fixture
            .workspace()
            .join("data")
            .join("modgraphics")
            .join("icons")
            .join("icon_trader_00.png"),
    )
    .unwrap();
    for destination in [
        fixture.workspace().join(&added.icon_relative),
        fixture.workspace().join(&added.mood_relative),
        fixture.app.join("modgraphics").join(&added.icon_relative),
        fixture.app.join("modgraphics").join(&added.mood_relative),
    ] {
        assert!(
            destination.is_file(),
            "missing icon {}",
            destination.display()
        );
    }
    assert_eq!(
        fs::read(fixture.workspace().join(&added.icon_relative)).unwrap(),
        template
    );

    // Language file: old entries kept, new GUIDs escaped correctly.
    let text_xml = read_text(&text_path);
    let text_doc = parse_file(&text_path);
    assert!(text_xml.contains("<GUID>1610000000</GUID>"));
    assert!(text_xml.contains("Pogobuckels Kramladen"));
    let entries: Vec<(String, String)> = text_doc
        .descendants_named(text_doc.root_element().unwrap(), "Text")
        .filter_map(|node| {
            Some((
                text_doc.child_text(node, "GUID")?.trim().to_owned(),
                text_doc.child_text(node, "Text")?.trim().to_owned(),
            ))
        })
        .collect();
    let desc_guid_text = added.desc_guid.to_string();
    assert_eq!(
        entries
            .last()
            .map(|(guid, text)| (guid.as_str(), text.as_str())),
        Some((desc_guid_text.as_str(), "A & B <shop>"))
    );
    assert!(entries.contains(&(added.guid.to_string(), "Ye olde Shoppe".to_owned())));
    assert!(
        text_xml.contains("A &amp; B &lt;shop&gt;"),
        "text is XML-escaped, not concatenated raw: {text_xml}"
    );
    // The same GUIDs are not duplicated in the file.
    assert_eq!(
        entries
            .iter()
            .filter(|(guid, _)| *guid == added.guid.to_string())
            .count(),
        1
    );

    // Trader XML: appended with the legacy field order and two slashes path.
    let trade_path = fixture.workspace_file(TRADE_CONTRACT_FILE);
    let trade_doc = parse_file(&trade_path);
    let trader = trader_item_number(&trade_doc, &added.guid.to_string());
    let children: Vec<&str> = trade_doc
        .child_elements(trader)
        .filter_map(|node| trade_doc.name(node))
        .collect();
    assert_eq!(
        children,
        vec![
            "TraderName",
            "TraderDesc",
            "TraderIcon",
            "TraderMoodImage",
            "TradeLevels"
        ]
    );
    assert_eq!(
        trade_doc.child_text(trader, "TraderDesc").unwrap().trim(),
        added.desc_guid.to_string()
    );
    assert_eq!(
        trade_doc.child_text(trader, "TraderIcon").unwrap().trim(),
        added.icon_relative
    );
    assert!(trade_doc.child(trader, "TradeLevels").is_some());
    // Existing traders keep their bytes apart from the inserted block.
    let trade_xml = read_text(&trade_path);
    assert!(trade_xml.contains("<TraderName>131819</TraderName>"));
    assert!(trade_xml.contains("<TraderName>131820</TraderName>"));
    assert!(trade_xml.contains("<TraderName>131821</TraderName>"));
    assert_eq!(
        fs::read(fixture.source().join(TRADE_CONTRACT_FILE)).unwrap(),
        source_bytes,
        "the source file must never be modified"
    );

    // Dictionary and state were updated; the new trader is selected and empty.
    assert_eq!(
        controller.names().text_for_id(&added.guid.to_string()),
        "Ye olde Shoppe"
    );
    assert_eq!(
        controller.names().text_for_id(&added.desc_guid.to_string()),
        "A & B <shop>"
    );
    let state = controller.state();
    assert_eq!(state.traders.len(), 4);
    assert_eq!(state.selected_trader, Some(3));
    let row = &state.traders[3];
    assert_eq!(row.guid, added.guid);
    assert_eq!(row.name, "Ye olde Shoppe");
    assert_eq!(row.desc, added.desc_guid.to_string());
    assert_eq!(row.desc_text, "A & B <shop>");
    assert_eq!(state.goods.len(), 0);
    let display = state.trader_display.as_ref().unwrap();
    assert_eq!(display.guid, added.guid);
    assert_eq!(display.name, "Ye olde Shoppe");
    assert!(display.icon_exists);
    assert!(state.warnings.is_empty(), "warnings: {:?}", state.warnings);

    // A second controller opening the existing workspace sees the new trader
    // and its names via the overlaid language file.
    let mut other = DocklandsController::new(fixture.config());
    let open = other.open().expect("second open");
    assert!(!open.restored_workspace);
    assert_eq!(other.state().traders.len(), 4);
    assert_eq!(other.state().traders[3].name, "Ye olde Shoppe");
    assert_eq!(other.state().traders[3].desc_text, "A & B <shop>");
    let selection = other.select_trader(added.guid).unwrap();
    assert_eq!(selection.goods_count, 0);
    assert!(selection.display.icon_exists);

    // A second add with the same display name gets fresh GUIDs and overwrites
    // the icon files (the original `FNAME = CLEANSTRING(name)` behaviour).
    let second = controller
        .add_trader("Ye olde Shoppe", "Second shop")
        .unwrap();
    assert_ne!(second.guid, added.guid);
    assert_ne!(second.desc_guid, added.desc_guid);
    assert_ne!(second.guid, added.desc_guid);
    assert_eq!(controller.state().traders.len(), 5);
    let names: Vec<&str> = controller
        .state()
        .traders
        .iter()
        .map(|row| row.name.as_str())
        .collect();
    assert_eq!(
        names,
        vec![
            "Tattershire Farms",
            "FEEDL",
            "Chanteuse",
            "Ye olde Shoppe",
            "Ye olde Shoppe"
        ]
    );
}

#[test]
fn add_trader_rejects_bad_input_without_partial_writes() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    let trade_path = fixture.workspace_file(TRADE_CONTRACT_FILE);
    let text_path = fixture
        .workspace()
        .join("data")
        .join("config")
        .join("gui")
        .join("texts_german.xml");
    let trade_before = fs::read(&trade_path).unwrap();
    let text_before = fs::read(&text_path).unwrap();

    for name in ["", "   ", "|||", "??"] {
        let error = controller.add_trader(name, "desc").unwrap_err();
        assert!(
            matches!(error, DocklandsError::InvalidName { .. }),
            "name {name:?} produced {error:?}"
        );
    }
    assert_eq!(fs::read(&trade_path).unwrap(), trade_before);
    assert_eq!(fs::read(&text_path).unwrap(), text_before);
    assert_eq!(controller.state().traders.len(), 3);

    // Missing icon template: no XML/dictionary mutation.
    fs::remove_file(
        fixture
            .workspace()
            .join("data")
            .join("modgraphics")
            .join("icons")
            .join("icon_trader_00.png"),
    )
    .unwrap();
    assert!(matches!(
        controller.add_trader("Template Missing", "desc"),
        Err(DocklandsError::MissingFile(_))
    ));
    assert_eq!(fs::read(&trade_path).unwrap(), trade_before);
    assert_eq!(fs::read(&text_path).unwrap(), text_before);
    assert_eq!(controller.state().traders.len(), 3);
}

#[test]
fn delete_trader_cleans_xml_and_text_entries_then_refreshes() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    let text_path = fixture
        .workspace()
        .join("data")
        .join("config")
        .join("gui")
        .join("texts_german.xml");
    let added = controller
        .add_trader("Temporary Trader", "Temporary description")
        .unwrap();
    // New trader texts are present before the deletion.
    let text_before = read_text(&text_path);
    assert!(text_before.contains(&added.guid.to_string()));
    assert!(text_before.contains(&added.desc_guid.to_string()));

    let deleted = controller.delete_trader(added.guid).unwrap();
    assert_eq!(deleted.guid, added.guid);
    assert_eq!(deleted.removed_traders, 1);
    assert!(deleted.removed_text_guids.contains(&added.guid.to_string()));
    assert!(
        deleted
            .removed_text_guids
            .contains(&added.desc_guid.to_string())
    );

    let trade_path = fixture.workspace_file(TRADE_CONTRACT_FILE);
    let trade_doc = parse_file(&trade_path);
    let trade_xml = read_text(&trade_path);
    assert!(!trade_xml.contains(&added.guid.to_string()));
    assert!(!trade_xml.contains(&added.desc_guid.to_string()));
    // The original three traders remain.
    for guid in ["131819", "131820", "131821"] {
        trader_item_number(&trade_doc, guid);
    }
    // Text entries removed, original mod texts kept.
    let text_after = read_text(&text_path);
    assert!(!text_after.contains(&added.guid.to_string()));
    assert!(!text_after.contains(&added.desc_guid.to_string()));
    assert!(text_after.contains("1610000000"));
    assert!(text_after.contains("Pogobuckels Kramladen"));
    // Icons intentionally remain (legacy behaviour; may be shared).
    assert!(fixture.workspace().join(&added.icon_relative).is_file());
    // State refreshed and the first trader selected again.
    assert_eq!(controller.state().traders.len(), 3);
    assert_eq!(controller.state().selected_trader, Some(0));
    assert_eq!(
        controller.state().trader_display.as_ref().unwrap().guid,
        first_trader(131819)
    );
    assert_eq!(controller.state().goods.len(), 14);

    // Delete a shipped trader: description GUID comes from the XML, not from
    // a caller-supplied/selected column.
    let deleted = controller.delete_trader(first_trader(131820)).unwrap();
    assert_eq!(deleted.removed_traders, 1);
    assert!(
        deleted.removed_text_guids.is_empty(),
        "131820/131831 have no entries in the shipped-style mod text file, so nothing was removed: {:?}",
        deleted.removed_text_guids
    );
    assert_eq!(controller.state().traders.len(), 2);
    assert!(matches!(
        controller.select_trader(first_trader(131820)),
        Err(DocklandsError::TraderNotFound { .. })
    ));
    // The language file only had 1610000011/2; the two removed GUIDs were
    // absent, so it stays well-formed and unchanged.
    let text_doc = parse_file(&text_path);
    assert_eq!(
        text_doc
            .descendants_named(text_doc.root_element().unwrap(), "Text")
            .filter_map(|node| text_doc.child_text(node, "GUID"))
            .count(),
        2
    );

    // Missing trader: explicit error and no file change.
    let before = fs::read(&trade_path).unwrap();
    assert!(matches!(
        controller.delete_trader(first_trader(999_999)),
        Err(DocklandsError::TraderNotFound { .. })
    ));
    assert_eq!(fs::read(&trade_path).unwrap(), before);
}
