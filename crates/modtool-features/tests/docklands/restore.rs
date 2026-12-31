use super::*;

// ---------------------------------------------------------------------------
// RESTORETRADERS / RESTOREDOCKLANDS / bonus mode
// ---------------------------------------------------------------------------

#[test]
fn restore_traders_and_bonus_mode_follow_the_source_flag() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    let workspace_trade = fixture.workspace_file(TRADE_CONTRACT_FILE);
    let normal_bytes = fs::read(fixture.source().join(TRADE_CONTRACT_FILE)).unwrap();
    let bonus_bytes = fs::read(fixture.source().join(TRADE_CONTRACT_BONUS_FILE)).unwrap();

    // Source_files: _GETDOCKLANDSSOURCEFILE.
    assert_eq!(
        source_file_path(controller.config()),
        fixture.source().join(TRADE_CONTRACT_FILE)
    );

    // Corrupt the workspace then restore the normal traders.
    write_text(&workspace_trade, "corrupted");
    controller.restore_traders().unwrap();
    assert_eq!(fs::read(&workspace_trade).unwrap(), normal_bytes);
    controller.refresh().unwrap();
    assert_eq!(controller.state().traders.len(), 3);

    // Bonus mode copies TradeContractFeatureBonus.xml and refreshes.
    let outcome = controller.set_bonus_mode(true).unwrap();
    assert_eq!(outcome.files, vec![workspace_trade.clone()]);
    assert!(controller.config().bonus_mod_docklands);
    assert_eq!(
        source_file_path(controller.config()),
        fixture.source().join(TRADE_CONTRACT_BONUS_FILE)
    );
    assert_eq!(fs::read(&workspace_trade).unwrap(), bonus_bytes);
    let rows: Vec<(String, String, String)> = controller
        .state()
        .traders
        .iter()
        .map(|row| (row.name.clone(), row.guid.to_string(), row.desc.clone()))
        .collect();
    assert_eq!(
        rows,
        vec![
            (
                "Tattershire Farms".to_owned(),
                "131819".to_owned(),
                "131825".to_owned()
            ),
            (
                "Pogobuckels Kramladen".to_owned(),
                "1610000000".to_owned(),
                "1610000001".to_owned()
            ),
        ]
    );
    assert_eq!(controller.state().transfer_time_text, "15:00");
    assert_eq!(controller.state().goods.len(), 1);
    assert_eq!(
        controller.state().traders[1].desc_text,
        "Alles für den modernen Großstadtmenschen."
    );
    assert_eq!(
        controller.state().trader_display.as_ref().unwrap().name,
        "Tattershire Farms"
    );

    // Switching back restores the normal trader set.
    controller.set_bonus_mode(false).unwrap();
    assert!(!controller.config().bonus_mod_docklands);
    assert_eq!(fs::read(&workspace_trade).unwrap(), normal_bytes);
    assert_eq!(controller.state().traders.len(), 3);
    assert_eq!(controller.state().transfer_time_text, "20:00");

    // RESTORETRADERS honors the flag too.
    controller.config_mut().bonus_mod_docklands = true;
    write_text(&workspace_trade, "corrupted again");
    controller.restore_traders().unwrap();
    assert_eq!(fs::read(&workspace_trade).unwrap(), bonus_bytes);

    // Optional source config/modgraphics folders are copied when present.
    write_text(
        &fixture.source().join("config").join("extra.txt"),
        "extra config",
    );
    write_text(
        &fixture.source().join("modgraphics").join("extra.txt"),
        "extra graphics",
    );
    controller.restore_traders().unwrap();
    assert_eq!(
        read_text(&fixture.workspace().join("config").join("extra.txt")),
        "extra config"
    );
    assert_eq!(
        read_text(&fixture.workspace().join("modgraphics").join("extra.txt")),
        "extra graphics"
    );

    // Missing bonus source: explicit error and no overwrite.
    fs::remove_file(fixture.source().join(TRADE_CONTRACT_BONUS_FILE)).unwrap();
    let before = fs::read(&workspace_trade).unwrap();
    assert!(matches!(
        controller.set_bonus_mode(true),
        Err(DocklandsError::MissingFile(_))
    ));
    assert_eq!(fs::read(&workspace_trade).unwrap(), before);
}

#[test]
fn restore_docklands_takes_the_main_building_of_the_installed_game() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    let all = fixture.config().editor_files_dir.join("_tAll");
    write_text(&all.join("601470 [Speicherstadt].xml"), "<Installed/>");
    controller.restore_docklands().unwrap();
    let main = fixture.workspace_file(DOCKLAND_MAIN_FILE);
    assert_eq!(read_text(&main), "<Installed/>");
}

#[test]
fn restore_docklands_and_restore_all_settings_copy_source_files() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    let main_path = fixture.workspace_file(DOCKLAND_MAIN_FILE);
    let trigger_path = fixture.workspace_file(DOCKLANDS_TRIGGER_FILE);
    let text_path = fixture
        .workspace()
        .join("data")
        .join("config")
        .join("gui")
        .join("texts_german.xml");
    let main_source = fs::read(fixture.source().join(DOCKLAND_MAIN_FILE)).unwrap();
    let trigger_source = fs::read(fixture.source().join(DOCKLANDS_TRIGGER_FILE)).unwrap();
    let text_source = fs::read(
        fixture
            .source()
            .join("data")
            .join("config")
            .join("gui")
            .join("texts_german.xml"),
    )
    .unwrap();

    // A custom trigger definition must survive RESTOREDOCKLANDS.
    let custom = controller.new_trade_trigger("Keep Me").unwrap();
    fs::write(&main_path, b"broken").unwrap();
    fs::write(&trigger_path, b"broken").unwrap();
    fs::write(&text_path, b"broken").unwrap();
    controller.state_mut().trigger_state.mode = TriggerMode::AlwaysTrue;
    let outcome = controller.restore_docklands().unwrap();
    assert!(outcome.note.contains("restored 601470"));
    assert_eq!(fs::read(&main_path).unwrap(), main_source);
    assert_eq!(fs::read(&trigger_path).unwrap(), trigger_source);
    assert_eq!(fs::read(&text_path).unwrap(), text_source);
    assert!(
        custom.path.is_file(),
        "RESTOREDOCKLANDS does not touch trigger definitions"
    );
    assert_eq!(
        controller.state().trigger_state,
        default_docklands_trigger_state()
    );

    // Reload returns to the shipped values.
    controller.refresh().unwrap();
    assert_eq!(controller.state().costs.ingredients[0].amount, "25000");
    assert_eq!(controller.state().modules.base_limit(0), 2);
    assert_eq!(
        controller.state().trigger_state.unlock_population.amount,
        Some(250)
    );
    // The custom trigger is still listed after refresh.
    assert!(
        controller
            .state()
            .triggers
            .iter()
            .any(|row| row.guid == custom.guid)
    );

    // BTTRADERRESTORE: restore traders + docklands + refresh, without touching
    // trigger definitions.
    controller.select_trader(first_trader(131819)).unwrap();
    controller.state_mut().transfer_time_text = "1:00".to_owned();
    controller.save_trade_trader().unwrap();
    write_text(&main_path, "corrupted");
    write_text(&trigger_path, "corrupted");
    let trade_path = fixture.workspace_file(TRADE_CONTRACT_FILE);
    write_text(&trade_path, "corrupted");
    let restored = controller.restore_all_settings().unwrap();
    assert_eq!(
        fs::read(&trade_path).unwrap(),
        fs::read(fixture.source().join(TRADE_CONTRACT_FILE)).unwrap()
    );
    assert_eq!(fs::read(&main_path).unwrap(), main_source);
    assert_eq!(fs::read(&trigger_path).unwrap(), trigger_source);
    assert!(custom.path.is_file());
    assert_eq!(controller.state().traders.len(), 3);
    assert_eq!(controller.state().transfer_time_text, "20:00");
    assert_eq!(controller.state().goods.len(), 14);
    assert_eq!(
        controller.state().trigger_state,
        default_docklands_trigger_state()
    );
    assert!(restored.note.contains("refreshed 3 trader(s)"));
}
