use super::*;

// ---------------------------------------------------------------------------
// UPDATEGLOBAL / MAXSLOT / defaults and malformed data
// ---------------------------------------------------------------------------

fn write_global_mod(game: &Path, mod_name: &str, xml: &str) {
    write_file(&global_mod_assets_path(game, true, mod_name), xml);
}

fn max_slot_mod(amount: u32) -> String {
    format!(
        "<ModOps><ModOp Type=\"replace\" GUID=\"2002450\" Path=\"/Values/Normal/MaxGoodTransferAmount\"><MaxGoodTransferAmount>{amount}</MaxGoodTransferAmount></ModOp></ModOps>"
    )
}

#[test]
fn update_global_loads_funds_toggles_and_fleets_and_splits_cargo_by_max_slot() {
    let temp = scratch();
    let game = game_dir(temp.path());
    write_global_mod(&game, GLOBAL_SETTINGS_MOD_NAME, &max_slot_mod(80));
    let xml = r#"<?xml version="1.0"?>
<ModOps>
  <ModOp Type="replace" GUID="2002450" Path="/Values/DifficultySettings/StartCredits/Plenty/StartProducts/Item"><Item><MetaProduct>1010017</MetaProduct><amount>100000</amount></Item></ModOp>
  <ModOp Type="replace" GUID="2002450" Path="/Values/DifficultySettings/StartCredits/Medium/StartProducts/Item"><Item><amount>60000</amount></Item></ModOp>
  <ModOp Type="replace" GUID="2002450" Path="/Values/DifficultySettings/StartCredits/Spare/StartProducts/Item"><Item><amount>30000</amount></Item></ModOp>
  <ModOp Type="add" GUID="112132" Path="/Values/Locked"><DefaultLockedState>0</DefaultLockedState></ModOp>
  <ModOp Type="add" GUID="180025" Path="/Values/Locked"><DefaultLockedState>0</DefaultLockedState></ModOp>
  <ModOp Type="replace" GUID="110934" Path="/Values/Locked/DefaultLockedState"><DefaultLockedState>0</DefaultLockedState></ModOp>
  <ModOp Type="replace" GUID="180045" Path="/Values/Locked/DefaultLockedState"><DefaultLockedState>0</DefaultLockedState></ModOp>
  <ModOp Type="remove" GUID="141652,141643" Path="/Values/RandomIsland/IslandRegion | /Values/RandomIsland/IslandDifficulty | /Values/RandomIsland/IslandType" />
  <ModOp Type="replace" GUID="2002450" Path="/Values/DifficultySettings/StartShips/TradeFleet/Ships">
    <Ships>
      <Item>
        <Ship>101121</Ship>
        <ShipLoad>
          <Item><Product>1010196</Product><Amount>170</Amount></Item>
          <Item><Product>1010218</Product><Amount>5</Amount></Item>
        </ShipLoad>
      </Item>
      <Item><Ship>100438</Ship></Item>
    </Ships>
  </ModOp>
  <ModOp Type="replace" GUID="2002450" Path="/Values/DifficultySettings/StartShips/WarFleet/Ships"><Ships /></ModOp>
</ModOps>"#;
    write_global_mod(&game, GLOBAL_START_MOD_NAME, xml);

    assert_eq!(max_good_transfer_amount(&game, true), 80);
    let load = load_global_start(&game, true);
    assert!(load.loaded);
    assert_eq!(load.max_slot, 80);
    assert!(load.warnings.is_empty(), "{:?}", load.warnings);
    assert_eq!(
        load.path,
        global_mod_assets_path(&game, true, GLOBAL_START_MOD_NAME)
    );
    assert_eq!(
        load.state.funds,
        GlobalFunds {
            easy: 100_000,
            medium: 60_000,
            hard: 30_000
        }
    );
    assert!(load.state.remove_northern);
    assert!(!load.state.remove_southern, "no 142078 ModOp");
    assert!(load.state.enable_new_world);
    assert!(load.state.enable_trelawney);
    assert!(load.state.enable_arctic);
    assert!(load.state.enable_africa);
    // 170 with MAXSLOT 80 becomes 80 + 80 + 10 (65013–65017).
    assert_eq!(
        load.state.trade_fleet.rows,
        vec![
            FleetRow::with_cargo(
                "101121",
                cargo(&[
                    ("1010196", 80),
                    ("1010196", 80),
                    ("1010196", 10),
                    ("1010218", 5),
                ])
            ),
            FleetRow::new("100438"),
        ]
    );
    // An explicitly empty `<Ships />` clears the war fleet, while the absent
    // flagship ModOp keeps the RESETGLOBAL default rows.
    assert!(load.state.war_fleet.rows.is_empty());
    assert_eq!(
        load.state.one_ship,
        FleetList::default_for(FleetKind::OneShip)
    );
}

#[test]
fn max_good_transfer_amount_defaults_to_50_for_missing_zero_or_malformed_mods() {
    let temp = scratch();
    let game = game_dir(temp.path());
    assert_eq!(max_good_transfer_amount(&game, true), 50);
    write_global_mod(&game, GLOBAL_SETTINGS_MOD_NAME, &max_slot_mod(0));
    assert_eq!(max_good_transfer_amount(&game, true), 50);
    write_global_mod(&game, GLOBAL_SETTINGS_MOD_NAME, &max_slot_mod(999));
    assert_eq!(max_good_transfer_amount(&game, true), 999);
    write_global_mod(&game, GLOBAL_SETTINGS_MOD_NAME, "<ModOps><ModOp");
    assert_eq!(max_good_transfer_amount(&game, true), 50);
    // A ModOp with the right path but no value falls back to 50.
    write_global_mod(
        &game,
        GLOBAL_SETTINGS_MOD_NAME,
        "<ModOps><ModOp Type=\"replace\" GUID=\"2002450\" Path=\"/Values/Normal/MaxGoodTransferAmount\" /></ModOps>",
    );
    assert_eq!(max_good_transfer_amount(&game, true), 50);
}

#[test]
fn global_load_tolerates_missing_malformed_and_bad_values() {
    let temp = scratch();
    let missing_game = game_dir(&temp.path().join("missing"));
    let load = load_global_start(&missing_game, true);
    assert!(!load.loaded);
    assert_eq!(load.state, reset_global());
    assert!(load.warnings.is_empty());
    assert_eq!(load.max_slot, 50);
    assert_eq!(
        load.path,
        global_mod_assets_path(&missing_game, true, GLOBAL_START_MOD_NAME)
    );

    let broken_game = game_dir(&temp.path().join("broken"));
    write_global_mod(&broken_game, GLOBAL_START_MOD_NAME, "<ModOps><ModOp");
    let load = load_global_start(&broken_game, true);
    assert!(!load.loaded);
    assert_eq!(load.state, reset_global());
    assert_eq!(load.warnings.len(), 1);
    assert!(
        load.warnings[0].contains("not well-formed"),
        "{:?}",
        load.warnings
    );

    let bad_game = game_dir(&temp.path().join("bad"));
    let xml = r#"<ModOps>
  <ModOp Type="replace" GUID="2002450" Path="/Values/DifficultySettings/StartCredits/Plenty/StartProducts/Item"><Item><amount>not-a-number</amount></Item></ModOp>
  <ModOp Type="replace" GUID="2002450" Path="/Values/DifficultySettings/StartCredits/Medium/StartProducts/Item"><Item><amount>-5</amount></Item></ModOp>
  <ModOp Type="add" GUID="180025" Path="/Values/Locked"><DefaultLockedState>0</DefaultLockedState></ModOp>
  <ModOp Type="replace" GUID="2002450" Path="/Values/DifficultySettings/StartShips/TradeFleet/Ships">
    <Ships>
      <Item><Ship /></Item>
      <Item>
        <Ship>101121</Ship>
        <ShipLoad>
          <Item><Product>1010196</Product><Amount>bad</Amount></Item>
          <Item><Product>bad</Product><Amount>10</Amount></Item>
          <Item><Product>1010218</Product><Amount>0</Amount></Item>
          <Item><Product>1010221</Product><Amount>30</Amount></Item>
          <Item><Product>1010300</Product><Amount>999999</Amount></Item>
        </ShipLoad>
      </Item>
    </Ships>
  </ModOp>
  <ModOp Type="replace" GUID="2002450" Path="/Values/DifficultySettings/StartShips/WarFleet/Ships" />
</ModOps>"#;
    write_global_mod(&bad_game, GLOBAL_START_MOD_NAME, xml);
    let load = load_global_start(&bad_game, true);
    assert!(load.loaded);
    assert_eq!(load.state.funds, GlobalFunds::default());
    assert!(load.state.enable_new_world);
    assert!(!load.state.enable_africa);
    assert_eq!(
        load.state.trade_fleet.rows,
        vec![FleetRow::with_cargo("101121", cargo(&[("1010221", 30)]))]
    );
    assert_eq!(
        load.state.war_fleet,
        FleetList::default_for(FleetKind::WarFleet),
        "a fleet ModOp without <Ships> keeps defaults"
    );
    assert_eq!(
        load.state.one_ship,
        FleetList::default_for(FleetKind::OneShip),
        "an absent fleet ModOp keeps defaults"
    );
    assert!(load.warnings.len() >= 8, "{:?}", load.warnings);
    for needle in [
        "invalid starting-funds amount \"not-a-number\"",
        "invalid starting-funds amount \"-5\"",
        "Ships/Item without a Ship GUID",
        "invalid cargo amount \"bad\"",
        "invalid cargo product \"bad\"",
        "invalid cargo product \"1010218\"",
        "exceeds 1024 MAXSLOT chunks",
        "has no <Ships> element",
    ] {
        assert!(
            load.warnings.iter().any(|warning| warning.contains(needle)),
            "missing warning {needle:?} in {:?}",
            load.warnings
        );
    }
}

#[test]
fn update_global_concatenates_multiple_matching_fleet_modops_in_document_order() {
    let temp = scratch();
    let game = game_dir(temp.path());
    let xml = r#"<ModOps>
  <ModOp Type="replace" GUID="2002450" Path="/Values/DifficultySettings/StartShips/TradeFleet/Ships">
    <Ships><Item><Ship>101121</Ship></Item></Ships>
  </ModOp>
  <ModOp Type="replace" GUID="2002450" Path="/Values/DifficultySettings/StartShips/TradeFleet/Ships">
    <Ships><Item><Ship>100438</Ship></Item></Ships>
  </ModOp>
  <ModOp GUID="141652" Path="/Values/RandomIsland" />
</ModOps>"#;
    write_global_mod(&game, GLOBAL_START_MOD_NAME, xml);
    let load = load_global_start(&game, true);
    assert!(load.loaded);
    assert!(load.warnings.is_empty(), "{:?}", load.warnings);
    assert_eq!(
        load.state.trade_fleet.rows,
        vec![FleetRow::new("101121"), FleetRow::new("100438")]
    );
    assert_eq!(
        load.state.war_fleet,
        FleetList::default_for(FleetKind::WarFleet)
    );
    assert_eq!(
        load.state.one_ship,
        FleetList::default_for(FleetKind::OneShip)
    );
    // `//ModOp[contains(@GUID,'141652')]/@Type` needs @Type; a GUID-only
    // ModOp must not tick the "remove Old World" checkbox.
    assert!(!load.state.remove_northern);

    // `update_global` can be applied directly to an already modified state.
    let document = Document::parse(xml).expect("parse fixture");
    let mut state = reset_global();
    state.funds.easy = 1;
    state.enable_africa = true;
    let warnings = update_global(&mut state, &document, 0);
    assert!(warnings.is_empty(), "{warnings:?}");
    // No funds ModOp in this fixture: the custom 1 is left untouched.
    assert_eq!(state.funds.easy, 1);
    // No Africa ModOp: the pre-set flag is not cleared by UPDATEGLOBAL.
    assert!(state.enable_africa);
    assert!(!state.remove_northern);
    assert_eq!(
        state.trade_fleet.rows,
        vec![FleetRow::new("101121"), FleetRow::new("100438")]
    );
}
