use super::*;

// ---------------------------------------------------------------------------
// SELECTTRADER / SELECTTRIGGER / UPDATESELECTOR / UPDATETRIGGERBUTTONS
// ---------------------------------------------------------------------------

#[test]
fn select_trader_populates_goods_and_header_without_stale_state() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();

    // Select the second trader (missing icon, 3 goods over 2 triggers).
    let selection = controller.select_trader(first_trader(131820)).unwrap();
    assert_eq!(selection.index, 1);
    assert_eq!(selection.goods_count, 3);
    assert_eq!(selection.display.name, "FEEDL");
    assert_eq!(selection.display.desc, "131831");
    assert_eq!(selection.display.desc_text, "FEEDL description");
    assert!(!selection.display.icon_exists);
    assert_eq!(
        selection.display.icon_path.as_deref(),
        Some(
            fixture
                .app
                .join("modgraphics")
                .join("data")
                .join("ui")
                .join("2kimages")
                .join("main")
                .join("3dicons")
                .join("trader_docklands")
                .join("icon_missing.png")
                .as_path()
        )
    );
    let state = controller.state();
    assert_eq!(state.selected_trader, Some(1));
    assert_eq!(
        state.trader_display.as_ref().unwrap().guid,
        first_trader(131820)
    );
    assert_eq!(state.goods.len(), 3);
    assert_eq!(info(&state.goods, 0, GoodsField::Good), "1010200");
    assert_eq!(info(&state.goods, 2, GoodsField::Level), "Uncommon");
    assert_eq!(info(&state.goods, 2, GoodsField::Unlock), "131830");
    // Missing icon produces a warning, but stale header data is cleared.
    assert!(
        state
            .warnings
            .iter()
            .any(|warning| warning.contains("icon not found")),
        "warnings: {:?}",
        state.warnings
    );
    assert_eq!(
        state.current_trader.as_ref().unwrap().guid,
        first_trader(131820)
    );
    assert_eq!(state.current_trader.as_ref().unwrap().levels.len(), 2);

    // Selecting a trader resets the goods selector.
    controller.update_selector(Some(2), true);
    assert!(controller.state().selector[2]);
    controller.select_trader(first_trader(131821)).unwrap();
    assert!(controller.state().selector.iter().all(|flag| !flag));
    assert_eq!(controller.state().selected_trader, Some(2));
    assert_eq!(
        controller.state().trader_display.as_ref().unwrap().name,
        "Chanteuse"
    );
    assert_eq!(controller.state().goods.len(), 0);
    assert_eq!(controller.state().goods.slots.len(), GOODS_SLOTS);
    assert!(
        controller
            .state()
            .current_trader
            .as_ref()
            .unwrap()
            .levels
            .is_empty()
    );

    // Unknown GUID is an error, not a silent stale selection.
    assert!(matches!(
        controller.select_trader(first_trader(999_999)),
        Err(DocklandsError::TraderNotFound { .. })
    ));
    assert_eq!(controller.state().selected_trader, Some(2));
}

#[test]
fn select_trigger_fills_editor_flags_and_highlights_goods_slots() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    controller.select_trader(first_trader(131819)).unwrap();

    // ImportedGoodAmount with context: all fields enabled and slots 0..3 lit.
    let selection = controller
        .select_trigger(first_trader(131849), true)
        .unwrap();
    assert_eq!(selection.info.type_name, "ImportedGoodAmount");
    assert_eq!(selection.info.amount, "2000");
    assert_eq!(selection.info.context, "120008");
    assert_eq!(selection.highlighted_slots, vec![0, 1, 2, 3]);
    let state = controller.state();
    assert_eq!(
        state.selected_trigger,
        Some(3),
        "fourth trigger file in sorted order"
    );
    assert_eq!(state.trigger_editor.type_name, "ImportedGoodAmount");
    assert_eq!(state.trigger_editor.amount, "2000");
    assert_eq!(state.trigger_editor.context, "120008");
    assert_eq!(state.trigger_editor.context_text, "Hop");
    assert!(state.trigger_editor.amount_enabled);
    assert!(state.trigger_editor.context_enabled);
    assert!(state.trigger_editor.good_label_enabled);
    let expected_flags: Vec<bool> = (0..GOODS_SLOTS).map(|slot| slot < 4).collect();
    assert_eq!(state.selector, expected_flags);

    // ActiveTradeContracts: amount enabled, context disabled, no highlights.
    controller.update_selector(Some(7), true);
    let selection = controller
        .select_trigger(first_trader(131850), false)
        .unwrap();
    assert_eq!(selection.info.type_name, "ActiveTradeContracts");
    assert_eq!(selection.info.amount, "35");
    assert_eq!(selection.info.context, "");
    assert!(selection.highlighted_slots.is_empty());
    let editor = &controller.state().trigger_editor;
    assert_eq!(editor.type_name, "ActiveTradeContracts");
    assert_eq!(editor.amount, "35");
    assert_eq!(editor.context, "");
    assert_eq!(editor.context_text, "");
    assert!(editor.amount_enabled);
    assert!(!editor.context_enabled);
    assert!(!editor.good_label_enabled);
    assert!(
        controller.state().selector[7],
        "UPDATE=0 leaves the previous selection untouched"
    );

    // ExportedGoodAmount.
    controller
        .select_trigger(first_trader(131851), true)
        .unwrap();
    let editor = &controller.state().trigger_editor;
    assert_eq!(editor.type_name, "ExportedGoodAmount");
    assert_eq!(editor.amount, "500");
    assert!(editor.amount_enabled);
    assert!(!editor.context_enabled);
    assert_eq!(editor.context_text, "");
    assert_eq!(
        controller.state().selector,
        vec![
            false, false, false, false, false, false, false, false, false, true, true, false,
            false, false, false, false, false, false, false, false
        ],
        "fresh selection highlights only the goods unlocked by 131851 (slots 9,10)"
    );

    // AlwaysTrue disables every field and clears any leftover context label.
    controller.state_mut().trigger_editor.context_text = "stale".to_owned();
    let selection = controller
        .select_trigger(first_trader(131852), true)
        .unwrap();
    assert_eq!(selection.info.type_name, "AlwaysTrue");
    assert_eq!(selection.info.amount, "");
    assert_eq!(selection.info.context, "");
    assert_eq!(selection.highlighted_slots, vec![11, 12, 13]);
    let editor = &controller.state().trigger_editor;
    assert!(!editor.amount_enabled);
    assert!(!editor.context_enabled);
    assert!(!editor.good_label_enabled);
    assert_eq!(editor.context_text, "");
    assert_eq!(selection.index, 6);

    // Trigger info helper agrees with the editor.
    assert_eq!(
        controller.trigger_info(first_trader(131852)).unwrap(),
        selection.info
    );
    assert!(matches!(
        controller.select_trigger(first_trader(999_999), false),
        Err(DocklandsError::TriggerNotFound { .. })
    ));

    // UPDATESELECTOR semantics (no off-by-one over slot 20).
    controller.update_selector(Some(19), true);
    assert!(controller.state().selector[19]);
    assert_eq!(
        controller
            .state()
            .selector
            .iter()
            .filter(|flag| **flag)
            .count(),
        1
    );
    controller.update_selector(None, false);
    assert!(
        controller.state().selector[19],
        "fresh=0, sel=-1 is a no-op"
    );
    controller.update_selector(Some(100), false);
    assert_eq!(
        controller
            .state()
            .selector
            .iter()
            .filter(|flag| **flag)
            .count(),
        1
    );
    controller.update_selector(None, true);
    assert!(controller.state().selector.iter().all(|flag| !flag));
}

#[test]
fn trigger_button_states_and_goods_button_clicks() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    controller.select_trader(first_trader(131819)).unwrap();

    // Default editor: AlwaysTrue, everything disabled.
    let editor = &controller.state().trigger_editor;
    assert_eq!(editor.type_name, "AlwaysTrue");
    assert!(!editor.amount_enabled && !editor.context_enabled && !editor.good_label_enabled);

    controller.set_trade_trigger_type("ImportedGoodAmount");
    let editor = &controller.state().trigger_editor;
    assert!(editor.amount_enabled && editor.context_enabled && editor.good_label_enabled);
    assert_eq!(editor.context_text, "");
    controller.state_mut().trigger_editor.context = "120008".to_owned();
    controller.update_trigger_buttons();
    assert_eq!(controller.state().trigger_editor.context_text, "Hop");
    controller.set_trade_trigger_type("ExportedGoodAmount");
    let editor = &controller.state().trigger_editor;
    assert!(editor.amount_enabled && !editor.context_enabled);
    assert_eq!(editor.context_text, "");
    controller.set_trade_trigger_type("MysteryType");
    let editor = &controller.state().trigger_editor;
    assert_eq!(editor.type_name, "MysteryType");
    assert!(editor.amount_enabled && !editor.context_enabled && !editor.good_label_enabled);

    // CHECKGOODSBUTTONS: clicking slot 5 selects trigger 131850 and highlights
    // only that slot (UPDATESELECTOR default FRESH=1); it does not save.
    controller
        .select_trigger(first_trader(131849), true)
        .unwrap();
    let path_before = fixture.workspace_file(TRADE_CONTRACT_FILE);
    let bytes_before = fs::read(&path_before).unwrap();
    let selection = controller
        .check_goods_buttons(5)
        .unwrap()
        .expect("trigger selected");
    assert_eq!(selection.info.type_name, "ActiveTradeContracts");
    assert_eq!(selection.info.amount, "35");
    assert_eq!(controller.state().selected_trigger, Some(4));
    let flags: Vec<usize> = controller
        .state()
        .selector
        .iter()
        .enumerate()
        .filter_map(|(slot, selected)| selected.then_some(slot))
        .collect();
    assert_eq!(flags, vec![5]);
    assert_eq!(
        fs::read(&path_before).unwrap(),
        bytes_before,
        "clicking a goods button does not modify XML"
    );

    // Empty slot: no-op. Out-of-range slot: error.
    controller.select_trader(first_trader(131820)).unwrap();
    controller.update_selector(Some(0), true);
    assert!(controller.check_goods_buttons(5).unwrap().is_none());
    assert!(controller.state().selector[0]);
    assert!(matches!(
        controller.check_goods_buttons(GOODS_SLOTS),
        Err(DocklandsError::InvalidSlot { slot: 20, len: 20 })
    ));
    // A good without a trigger file: marked, but no trigger is selected.
    controller.state_mut().goods.slots[1]
        .as_mut()
        .unwrap()
        .unlock = first_trader(140_000_999);
    assert!(controller.check_goods_buttons(1).unwrap().is_none());
    assert_eq!(controller.state().selected_trigger, None);
    assert!(controller.state().selector[1]);
}

#[test]
fn goods_menu_changes_the_grid_and_the_file() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    controller.select_trader(first_trader(131820)).unwrap();
    let start = [
        "1010200|Common|131829",
        "1010216|Common|131829",
        "1010213|Uncommon|131830",
    ];
    assert_eq!(slots(&controller), start);

    assert!(controller.set_goods_level(1, TradeLevel::Epic).unwrap());
    assert!(!controller.set_goods_level(5, TradeLevel::Rare).unwrap());
    assert!(matches!(
        controller.set_goods_level(GOODS_SLOTS, TradeLevel::Rare),
        Err(DocklandsError::InvalidSlot { .. })
    ));
    // Only places with a good are exchanged.
    assert!(!controller.move_goods_right(2).unwrap());
    assert!(!controller.move_goods_left(0).unwrap());
    assert!(controller.move_goods_right(0).unwrap());
    assert_eq!(
        slots(&controller)[..2],
        ["1010216|Epic|131829", "1010200|Common|131829"]
    );

    // "Add..." takes level and trigger of the good before it.
    assert!(controller.choose_goods(3, Guid::new(1_010_236)).unwrap());
    assert_eq!(slots(&controller)[3], "1010236|Uncommon|131830");
    assert!(controller.insert_goods(0, Guid::new(114_369)).unwrap());
    assert_eq!(slots(&controller).len(), 5);
    assert!(slots(&controller)[0].starts_with("114369|"));
    assert!(controller.remove_goods(0).unwrap());
    assert!(controller.set_goods_trigger(3, Guid::new(131_829)).unwrap());

    let shown = slots(&controller);
    controller.refresh().unwrap();
    controller.select_trader(first_trader(131820)).unwrap();
    assert_eq!(slots(&controller), shown, "everything is in the file");
}
