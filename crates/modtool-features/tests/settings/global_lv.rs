use super::*;

// ---------------------------------------------------------------------------
// UPDATEGLOBALLV cargo editor and list rows
// ---------------------------------------------------------------------------

#[test]
fn cargo_editor_and_update_global_lv_filter_invalid_entries_and_format_pairs() {
    let mut editor = CargoEditor::empty();
    assert!(editor.to_cargo().is_empty());
    assert_eq!(editor.to_cargo_string(), "");
    assert!(editor.set_slot(0, Some(CargoEntry::new("1010196", 50))));
    assert!(editor.set_slot(2, Some(CargoEntry::new("1010218", 10))));
    assert!(editor.set_slot(7, Some(CargoEntry::new("1010221", 7))));
    // Invalid product GUIDs and zero amounts are not stored.
    assert!(editor.set_slot(1, Some(CargoEntry::new("abc", 10))));
    assert_eq!(editor.slot(1), None);
    assert!(editor.set_slot(3, Some(CargoEntry::new("1010221", 0))));
    assert_eq!(editor.slot(3), None);
    assert!(!editor.set_slot(8, None));
    assert!(!editor.clear_slot(99));
    assert_eq!(editor.to_cargo_string(), "1010196;50;1010218;10;1010221;7");
    assert_eq!(update_global_lv(&editor), "1010196;50;1010218;10;1010221;7");
    assert!(editor.clear_slot(2));
    assert_eq!(editor.to_cargo_string(), "1010196;50;1010221;7");
    editor.clear();
    assert_eq!(editor, CargoEditor::default());
    assert_eq!(editor.to_cargo_string(), "");

    // At most eight entries fit the slot array (the original overran it when
    // a row carried more cargo pairs).
    let many: Vec<CargoEntry> = (0..12)
        .map(|index| CargoEntry::new((1_000 + index).to_string(), 10))
        .collect();
    let loaded = CargoEditor::from_cargo(&many);
    assert_eq!(loaded.to_cargo().len(), 8);
    assert_eq!(loaded.slot(0), Some(&CargoEntry::new("1000", 10)));
    assert_eq!(loaded.slot(7), Some(&CargoEntry::new("1007", 10)));

    // Row round-trip.
    let row = FleetRow::with_cargo("101121", cargo(&[("1010196", 50), ("1010218", 10)]));
    let row_editor = CargoEditor::from_row(&row);
    assert_eq!(row_editor.to_cargo_string(), "1010196;50;1010218;10");
    assert_eq!(row.cargo_string(), "1010196;50;1010218;10");

    // parse_cargo_string skips invalid pairs and keeps order and duplicates.
    assert_eq!(
        parse_cargo_string("1010196;50;bad;10;1010218;0;1010221;5;1010196;2;junk"),
        cargo(&[("1010196", 50), ("1010221", 5), ("1010196", 2)])
    );
    assert!(parse_cargo_string("").is_empty());
    assert!(parse_cargo_string("1010196;").is_empty());
    assert_eq!(
        format_cargo_entries(&[
            CargoEntry::new("", 5),
            CargoEntry::new("0", 5),
            CargoEntry::new("1010196", 3),
            CargoEntry::new("1010196", 0),
        ]),
        "1010196;3"
    );
    assert!(!CargoEntry::new("0", 5).is_valid());
    assert!(!CargoEntry::new("1010196", 0).is_valid());
    assert_eq!(
        CargoEntry::new(" 1010196 ", 5).sanitized(),
        Some(("1010196".to_owned(), 5))
    );
}

#[test]
fn update_global_lv_targets_the_selected_list_row_and_empty_editor_clears_it() {
    let mut state = reset_global();
    let mut editor =
        CargoEditor::from_cargo(&cargo(&[("1010196", 50), ("1010218", 10), ("1010221", 10)]));
    assert!(state.update_list_cargo(FleetKind::TradeFleet, 0, &editor));
    assert_eq!(
        state.trade_fleet.cargo_string(0).as_deref(),
        Some("1010196;50;1010218;10;1010221;10")
    );

    editor.set_slot(1, Some(CargoEntry::new("1010300", 20)));
    editor.clear_slot(2);
    assert!(state.update_list_cargo(FleetKind::TradeFleet, 0, &editor));
    assert_eq!(
        state.trade_fleet.cargo_string(0).as_deref(),
        Some("1010196;50;1010300;20")
    );

    // Editing another fleet/row does not disturb the first row.
    assert!(state.update_list_cargo(
        FleetKind::WarFleet,
        1,
        &CargoEditor::from_cargo(&cargo(&[("1010218", 5)]))
    ));
    assert_eq!(
        state.war_fleet.cargo_string(1).as_deref(),
        Some("1010218;5")
    );
    assert_eq!(
        state.trade_fleet.cargo_string(0).as_deref(),
        Some("1010196;50;1010300;20")
    );

    // An empty editor clears the selected row's cargo.
    assert!(state.update_list_cargo(FleetKind::TradeFleet, 0, &CargoEditor::empty()));
    assert_eq!(state.trade_fleet.cargo_string(0).as_deref(), Some(""));

    // Out-of-range rows are rejected without changes.
    assert!(!state.update_list_cargo(FleetKind::TradeFleet, 99, &editor));
    assert_eq!(state.cargo_editor_for(FleetKind::OneShip, 9), None);

    // Selecting a row offers its cargo in the editor.
    let selected = state
        .cargo_editor_for(FleetKind::WarFleet, 1)
        .expect("row 1");
    assert_eq!(selected.to_cargo_string(), "1010218;5");
    assert_eq!(
        state
            .cargo_editor_for(FleetKind::OneShip, 0)
            .expect("flagship")
            .to_cargo_string(),
        "1010196;50;1010218;10;1010221;10"
    );
}
