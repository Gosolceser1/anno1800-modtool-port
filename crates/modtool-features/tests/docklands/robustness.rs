use super::*;

// ---------------------------------------------------------------------------
// Robustness and XML-safety details
// ---------------------------------------------------------------------------

#[test]
fn open_heals_a_deleted_trade_contract_or_trigger_file() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    // Delete the two companion files but keep 601470: open() re-copies them
    // instead of failing like the legacy UPDATEDOCKLANDS ERR path.
    fs::remove_file(fixture.workspace_file(TRADE_CONTRACT_FILE)).unwrap();
    fs::remove_file(fixture.workspace_file(DOCKLANDS_TRIGGER_FILE)).unwrap();
    // Add a custom trigger that should survive a companion-only repair.
    let custom = controller.new_trade_trigger("Survivor").unwrap();
    let outcome = controller.open().unwrap();
    assert!(!outcome.restored_workspace);
    assert!(outcome.restored_traders);
    assert!(outcome.restored_trigger_file);
    assert!(!outcome.restored_triggers);
    assert!(fixture.workspace_file(TRADE_CONTRACT_FILE).is_file());
    assert!(fixture.workspace_file(DOCKLANDS_TRIGGER_FILE).is_file());
    assert!(
        custom.path.is_file(),
        "trigger definitions are not re-copied"
    );
    assert_eq!(controller.state().traders.len(), 3);
    assert_eq!(controller.state().goods.len(), 14);
    assert_eq!(controller.state().transfer_time_text, "20:00");
    assert_eq!(
        controller.state().trigger_state,
        default_docklands_trigger_state()
    );

    // Missing 601470: the legacy bootstrap path restores everything, including
    // the trigger definitions (so the custom trigger is replaced).
    fs::remove_file(fixture.workspace_file(DOCKLAND_MAIN_FILE)).unwrap();
    let outcome = controller.open().unwrap();
    assert!(outcome.restored_workspace);
    assert!(outcome.restored_traders);
    assert!(outcome.restored_triggers);
    assert!(!custom.path.exists());
    assert_eq!(controller.state().traders.len(), 3);
    assert_eq!(controller.state().triggers.len(), 11);
}

#[test]
fn trade_comments_are_sanitized_so_the_saved_xml_stays_well_formed() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    controller
        .names_mut()
        .add_text("1010195", "Potatoes--Prime-");
    controller
        .names_mut()
        .add_text("120034", "Fur -- Special -");
    controller.select_trader(first_trader(131819)).unwrap();
    controller.save_trade_trader().unwrap();
    let path = fixture.workspace_file(TRADE_CONTRACT_FILE);
    let doc = parse_file(&path);
    let trader = trader_item_number(&doc, "131819");
    let levels = doc.child(trader, "TradeLevels").unwrap();
    let first_level = doc.children_named(levels, "Item").next().unwrap();
    let trades = doc.child(first_level, "Trades").unwrap();
    let first_trade = doc.children_named(trades, "Item").next().unwrap();
    let comment = comments_of(&doc, first_trade);
    assert_eq!(comment, vec!["Potatoes- -Prime".to_owned()]);
    assert!(!comment[0].contains("--") && !comment[0].ends_with('-'));
    let xml = read_text(&path);
    // No raw "--" is introduced inside any comment body.
    for (index, part) in xml.split("<!--").enumerate().skip(1) {
        let body = part.split("-->").next().unwrap_or("");
        assert!(
            !body.contains("--"),
            "comment #{index} contains '--': {body:?}"
        );
    }
    assert!(xml.contains("<!--Fur - - Special-->"), "{xml}");
}

// ---------------------------------------------------------------------------
// Real shipped data (read-only) — skipped when the distribution is absent
// ---------------------------------------------------------------------------

#[test]
fn real_shipped_docklands_data_roundtrips_without_touching_originals() {
    let Some(root) = workspace_root() else {
        return;
    };
    let app = root.join("ModTool_5.5").join("ModTool");
    let source = app.join("EditorFiles").join("TradeContractFeature");
    if !source.join(TRADE_CONTRACT_FILE).is_file() {
        return;
    }
    let temp = scratch_dir();
    let workspace = temp.path().join("Docklands");
    let editor_files = temp.path().join("EditorFiles");
    let config = DocklandsConfig::new(&app)
        .with_source_dir(&source)
        .with_workspace_dir(&workspace)
        .with_editor_files_dir(&editor_files)
        .with_bonus_mod_docklands(false);
    let mut names = GameTextDictionary::new();
    for (guid, text) in [
        ("601470", "Docklands Main Wharf"),
        ("120008", "Hop"),
        ("1010195", "Potatoes"),
        ("131819", "Tattershire Farms"),
    ] {
        names.add_text(guid, text);
    }
    let mut controller = DocklandsController::with_names(config, names);
    let source_trade_before = fs::read(source.join(TRADE_CONTRACT_FILE)).unwrap();
    let source_main_before = fs::read(source.join(DOCKLAND_MAIN_FILE)).unwrap();
    let source_trigger_before = fs::read(source.join(DOCKLANDS_TRIGGER_FILE)).unwrap();

    let outcome = controller.open().expect("open real Docklands corpus");
    assert!(outcome.restored_workspace);
    assert!(outcome.restored_traders);
    assert!(outcome.restored_triggers);
    // Shipped normal source: 8 traders, 31 trade levels (74 goods), 37
    // ImportTrader trigger definitions.
    assert_eq!(controller.state().traders.len(), 8);
    assert_eq!(controller.state().triggers.len(), 37);
    assert_eq!(controller.state().selected_trader, Some(0));
    assert_eq!(controller.state().traders[0].guid, first_trader(131819));
    assert_eq!(controller.state().traders[0].name, "Tattershire Farms");
    assert_eq!(controller.state().goods.len(), 14);
    assert_eq!(controller.state().transfer_time_text, "20:00");
    assert_eq!(controller.state().costs.ingredients.len(), 6);
    assert_eq!(
        controller.state().costs.ingredients[0].ingredient,
        "1010017"
    );
    assert_eq!(controller.state().costs.ingredients[0].amount, "25000");
    assert_eq!(controller.state().costs.ingredients[1].amount, "20");
    assert_eq!(controller.state().costs.ingredients[2].amount, "60");
    assert_eq!(controller.state().costs.ingredients[3].amount, "50");
    assert_eq!(controller.state().costs.ingredients[4].amount, "30");
    assert_eq!(
        controller.state().costs.ingredients[5].ingredient,
        "1010202"
    );
    assert_eq!(controller.state().costs.ingredients[5].amount, "");
    assert_eq!(controller.state().modules.base_limit(1), 5); // Storage
    assert_eq!(controller.state().modules.base_limit(5), 2); // Item
    assert_eq!(controller.state().modules.additional(5, 3), 0); // no Uncommon/Item
    assert_eq!(controller.state().modules.additional(4, 3), 0); // no Uncommon/Repair
    assert_eq!(
        controller
            .state()
            .trade_upgrades
            .get(TradeRarity::Common)
            .maximum_allowed_goods
            .as_deref(),
        Some("-1")
    );
    assert_eq!(
        controller
            .state()
            .trade_upgrades
            .get(TradeRarity::Legendary)
            .needed_amount
            .as_deref(),
        Some("7000")
    );
    // The only expected warnings are missing game icons under @ScriptDir/modgraphics.
    assert!(
        controller
            .state()
            .warnings
            .iter()
            .all(|warning| warning.contains("icon not found")),
        "unexpected warnings: {:?}",
        controller.state().warnings
    );

    // Every shipped trigger definition parses through TRIGGERINFO.
    let trigger_guids: Vec<Guid> = controller
        .state()
        .triggers
        .iter()
        .map(|row| row.guid)
        .collect();
    for guid in &trigger_guids {
        let info = controller
            .trigger_info(*guid)
            .unwrap_or_else(|error| panic!("trigger {guid} failed: {error}"));
        assert!(!info.type_name.is_empty());
    }

    // Capture each trader's goods grid, then save every trader unchanged.
    let trader_guids: Vec<Guid> = controller
        .state()
        .traders
        .iter()
        .map(|row| row.guid)
        .collect();
    let mut original_grids = Vec::new();
    let mut total_goods = 0usize;
    let mut total_levels = 0usize;
    for guid in &trader_guids {
        let selection = controller.select_trader(*guid).unwrap();
        total_goods += selection.goods_count;
        total_levels += controller
            .state()
            .current_trader
            .as_ref()
            .unwrap()
            .levels
            .len();
        original_grids.push((*guid, controller.state().goods.clone()));
    }
    assert_eq!(total_goods, 74);
    assert_eq!(total_levels, 31);
    for (guid, grid) in &original_grids {
        controller.select_trader(*guid).unwrap();
        let expected_groups = grid
            .slots
            .iter()
            .flatten()
            .map(|entry| entry.unlock)
            .collect::<std::collections::BTreeSet<_>>()
            .len();
        let saved = controller.save_trade_trader().unwrap();
        assert_eq!(saved.groups, expected_groups, "trader {guid}");
        assert_eq!(saved.goods, grid.len(), "trader {guid}");
    }
    // SAVEDOCKLANDS on unchanged state preserves the module/trade values and
    // the 1400000023/1400000024 trigger GUIDs.
    let trigger_before = fs::read(workspace.join(DOCKLANDS_TRIGGER_FILE)).unwrap();
    let dock_save = controller.save_docklands().unwrap();
    assert_eq!(
        dock_save.trigger_guids,
        vec![first_trader(1400000023), first_trader(1400000024)]
    );
    assert_eq!(dock_save.module_nodes_written, 0);
    assert_eq!(dock_save.upgrade_nodes_written, 0);
    assert_eq!(dock_save.cost_rows, 6);
    assert_eq!(
        dock_save.trigger_cache_path,
        editor_files.join("_tTriggers").join("601470.xml")
    );
    assert!(dock_save.trigger_cache_path.is_file());
    assert_ne!(
        fs::read(workspace.join(DOCKLANDS_TRIGGER_FILE)).unwrap(),
        trigger_before
    );

    // Reload and compare every trader's grid.
    controller.refresh().unwrap();
    assert_eq!(controller.state().traders.len(), 8);
    assert_eq!(controller.state().triggers.len(), 37);
    assert_eq!(controller.state().transfer_time_text, "20:00");
    for (guid, expected) in &original_grids {
        let selection = controller.select_trader(*guid).unwrap();
        assert_eq!(selection.goods_count, expected.len());
        assert_eq!(
            &controller.state().goods,
            expected,
            "trader {guid} grid changed across save/reload"
        );
    }
    // Comments from the saved file: the shipped 131849 trigger is AlwaysTrue,
    // 131850 is ExportedGoodAmount 180; known good names come from TEXTFORID.
    let saved_trade_xml = read_text(&workspace.join(TRADE_CONTRACT_FILE));
    assert!(saved_trade_xml.contains("<!--AlwaysTrue-->"));
    assert!(saved_trade_xml.contains("<!--ExportedGoodAmount-->"));
    assert!(saved_trade_xml.contains("<!--Amount: 180-->"));
    assert!(saved_trade_xml.contains("<!--Potatoes-->"));
    // All files stay well-formed.
    parse_file(&workspace.join(TRADE_CONTRACT_FILE));
    parse_file(&workspace.join(DOCKLAND_MAIN_FILE));
    parse_file(&workspace.join(DOCKLANDS_TRIGGER_FILE));

    // Bonus mode: 9 traders, 80 goods, custom texts overlaid from the data tree.
    controller.set_bonus_mode(true).unwrap();
    assert_eq!(controller.state().traders.len(), 9);
    let bonus_guids: Vec<Guid> = controller
        .state()
        .traders
        .iter()
        .map(|row| row.guid)
        .collect();
    let mut bonus_goods = 0usize;
    for guid in &bonus_guids {
        bonus_goods += controller.select_trader(*guid).unwrap().goods_count;
    }
    assert_eq!(bonus_goods, 80);
    let bonus_row = controller
        .state()
        .traders
        .iter()
        .find(|row| row.guid == first_trader(1_610_000_000))
        .expect("bonus trader 1610000000");
    assert_eq!(bonus_row.name, "Pogobuckels Kramladen");
    assert_eq!(
        bonus_row.desc_text,
        "Alles für den modernen Großstadtmenschen."
    );

    // Originals are read-only inputs and are byte-identical afterwards.
    assert_eq!(
        fs::read(source.join(TRADE_CONTRACT_FILE)).unwrap(),
        source_trade_before
    );
    assert_eq!(
        fs::read(source.join(DOCKLAND_MAIN_FILE)).unwrap(),
        source_main_before
    );
    assert_eq!(
        fs::read(source.join(DOCKLANDS_TRIGGER_FILE)).unwrap(),
        source_trigger_before
    );
    assert!(
        !app.join("Temp").join("Docklands").exists(),
        "real Temp must not be written"
    );
}
