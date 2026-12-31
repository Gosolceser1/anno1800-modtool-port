use super::*;

// ---------------------------------------------------------------------------
// Global start options: reset, metadata, save XML
// ---------------------------------------------------------------------------

#[test]
fn reset_global_matches_resetglobal_and_exposes_gui_metadata() {
    let state = reset_global();
    assert_eq!(state, GlobalSwitchState::default());
    assert_eq!(
        state.funds,
        GlobalFunds {
            easy: 75_000,
            medium: 50_000,
            hard: 25_000
        }
    );
    for toggle in GLOBAL_REGION_TOGGLES {
        assert!(!toggle.get(&state), "{toggle:?} must reset to unchecked");
    }
    assert_eq!(
        state.trade_fleet,
        FleetList {
            kind: FleetKind::TradeFleet,
            rows: vec![
                FleetRow::with_cargo(
                    "101121",
                    cargo(&[("1010196", 50), ("1010218", 10), ("1010221", 10)])
                ),
                FleetRow::new("100438"),
                FleetRow::new("100438"),
            ],
        }
    );
    assert_eq!(
        state.war_fleet,
        FleetList {
            kind: FleetKind::WarFleet,
            rows: vec![
                FleetRow::with_cargo(
                    "101121",
                    cargo(&[("1010196", 50), ("1010218", 10), ("1010221", 10)])
                ),
                FleetRow::new("100437"),
                FleetRow::new("100437"),
            ],
        }
    );
    assert_eq!(
        state.one_ship,
        FleetList {
            kind: FleetKind::OneShip,
            rows: vec![FleetRow::with_cargo(
                "101121",
                cargo(&[("1010196", 50), ("1010218", 10), ("1010221", 10)])
            )],
        }
    );
    assert_eq!(
        state.trade_fleet.cargo_string(0).as_deref(),
        Some("1010196;50;1010218;10;1010221;10")
    );
    assert_eq!(state.trade_fleet.cargo_string(1).as_deref(), Some(""));
    assert_eq!(state.trade_fleet.cargo_string(99), None);
    assert_eq!(
        state.cargo_editor_for(FleetKind::TradeFleet, 0),
        Some(CargoEditor::from_cargo(&cargo(&[
            ("1010196", 50),
            ("1010218", 10),
            ("1010221", 10)
        ])))
    );

    assert_eq!(
        GLOBAL_REGION_TOGGLES
            .iter()
            .map(|toggle| (toggle.label(), toggle.group_label()))
            .collect::<Vec<_>>(),
        vec![
            ("Old World", "Remove rivers"),
            ("New World", "Remove rivers"),
            ("New World", "Enable regions"),
            ("Trelawney", "Enable regions"),
            ("Arctic", "Enable regions"),
            ("Enbesa", "Enable regions"),
        ]
    );
    assert_eq!(
        FleetKind::ALL,
        [
            FleetKind::TradeFleet,
            FleetKind::WarFleet,
            FleetKind::OneShip
        ]
    );
    assert_eq!(
        FleetKind::ALL
            .iter()
            .map(|kind| (kind.index(), kind.asset_name(), kind.label()))
            .collect::<Vec<_>>(),
        vec![
            (0, "TradeFleet", "Trade fleet"),
            (1, "WarFleet", "War fleet"),
            (2, "OneShip", "Flagship"),
        ]
    );

    // Region toggle get/set helpers.
    let mut state = reset_global();
    for toggle in GLOBAL_REGION_TOGGLES {
        toggle.set(&mut state, true);
    }
    assert!(state.remove_northern);
    assert!(state.remove_southern);
    assert!(state.enable_new_world);
    assert!(state.enable_trelawney);
    assert!(state.enable_arctic);
    assert!(state.enable_africa);
    for toggle in GLOBAL_REGION_TOGGLES {
        assert!(toggle.get(&state));
        toggle.set(&mut state, false);
        assert!(!toggle.get(&state));
    }
    state.funds = GlobalFunds {
        easy: 1,
        medium: 2,
        hard: 3,
    };
    state.reset();
    assert_eq!(state, reset_global());
}

/// Expected `BEAUTIFYXML` bytes for [`reset_global`] (probed against .NET
/// Framework `XmlDocument.Load`/`Save`: no declaration, CRLF, two
/// spaces, no BOM, `<Ships />`-style empty tags, no trailing newline).
fn expected_default_global_xml() -> String {
    crlf(
        r#"
<ModOps>
  <ModOp Type="replace" GUID="2002450" Path="/Values/DifficultySettings/StartCredits/Plenty/StartProducts/Item">
    <Item>
      <MetaProduct>1010017</MetaProduct>
      <amount>75000</amount>
    </Item>
  </ModOp>
  <ModOp Type="replace" GUID="2002450" Path="/Values/DifficultySettings/StartCredits/Medium/StartProducts/Item">
    <Item>
      <MetaProduct>1010017</MetaProduct>
      <amount>50000</amount>
    </Item>
  </ModOp>
  <ModOp Type="replace" GUID="2002450" Path="/Values/DifficultySettings/StartCredits/Spare/StartProducts/Item">
    <Item>
      <MetaProduct>1010017</MetaProduct>
      <amount>25000</amount>
    </Item>
  </ModOp>
  <ModOp Type="replace" GUID="2002450" Path="/Values/DifficultySettings/StartShips/TradeFleet/Ships">
    <Ships>
      <Item>
        <Ship>101121</Ship>
        <ShipLoad>
          <Item>
            <Product>1010196</Product>
            <Amount>50</Amount>
          </Item>
          <Item>
            <Product>1010218</Product>
            <Amount>10</Amount>
          </Item>
          <Item>
            <Product>1010221</Product>
            <Amount>10</Amount>
          </Item>
        </ShipLoad>
      </Item>
      <Item>
        <Ship>100438</Ship>
      </Item>
      <Item>
        <Ship>100438</Ship>
      </Item>
    </Ships>
  </ModOp>
  <ModOp Type="replace" GUID="2002450" Path="/Values/DifficultySettings/StartShips/WarFleet/Ships">
    <Ships>
      <Item>
        <Ship>101121</Ship>
        <ShipLoad>
          <Item>
            <Product>1010196</Product>
            <Amount>50</Amount>
          </Item>
          <Item>
            <Product>1010218</Product>
            <Amount>10</Amount>
          </Item>
          <Item>
            <Product>1010221</Product>
            <Amount>10</Amount>
          </Item>
        </ShipLoad>
      </Item>
      <Item>
        <Ship>100437</Ship>
      </Item>
      <Item>
        <Ship>100437</Ship>
      </Item>
    </Ships>
  </ModOp>
  <ModOp Type="replace" GUID="2002450" Path="/Values/DifficultySettings/StartShips/OneShip/Ships">
    <Ships>
      <Item>
        <Ship>101121</Ship>
        <ShipLoad>
          <Item>
            <Product>1010196</Product>
            <Amount>50</Amount>
          </Item>
          <Item>
            <Product>1010218</Product>
            <Amount>10</Amount>
          </Item>
          <Item>
            <Product>1010221</Product>
            <Amount>10</Amount>
          </Item>
        </ShipLoad>
      </Item>
    </Ships>
  </ModOp>
</ModOps>"#,
    )
}

#[test]
fn global_save_writes_beautified_xml_tag_and_default_round_trip() {
    let temp = scratch();
    let game = game_dir(temp.path());
    let state = reset_global();
    let expected = expected_default_global_xml();
    assert_eq!(state.to_modops_xml(), expected);
    assert!(!expected.ends_with('\n'));
    assert!(expected.starts_with("<ModOps>\r\n"));
    assert!(!expected.starts_with('\u{feff}'));

    let outcome = state.write_mod(&game, true).expect("write start mod");
    assert_eq!(outcome.dir, game.join("mods").join("_0GlobalStart"));
    assert_eq!(outcome.tag_path, outcome.dir.join("modtool.tag"));
    assert_eq!(
        outcome.assets_path,
        outcome.dir.join("data/config/export/main/asset/assets.xml")
    );
    assert_eq!(outcome.xml_bytes, expected.len());
    assert_eq!(
        fs::read(&outcome.tag_path).unwrap(),
        GLOBAL_START_TAG.as_bytes()
    );
    assert_eq!(GLOBAL_START_TAG, "[ModTool]\r\nStartOptions\r\n");
    assert_eq!(fs::read(&outcome.assets_path).unwrap(), expected.as_bytes());

    // The generated document is valid input for the tolerant DOM.
    let bytes = fs::read(&outcome.assets_path).unwrap();
    let document = Document::parse_bytes(&bytes).expect("parse generated XML");
    assert!(document.is_well_formed());

    // No temporary files left next to the tag/assets.
    let leftovers: Vec<_> = fs::read_dir(&outcome.dir)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().ends_with(".tmp"))
        .collect();
    assert!(leftovers.is_empty());

    // Reload with the same sorter prefix reproduces the state.
    let load = load_global_start(&game, true);
    assert!(load.loaded);
    assert_eq!(load.max_slot, 50);
    assert!(load.warnings.is_empty(), "{:?}", load.warnings);
    assert_eq!(load.state, state);
    assert_eq!(load.path, outcome.assets_path);

    // SORTER(): without modtool_first the folder has no underscore.
    let outcome = state.write_mod(&game, false).expect("write unprefixed");
    assert_eq!(outcome.dir, game.join("mods").join("0GlobalStart"));
    let load = load_global_start(&game, false);
    assert!(load.loaded);
    assert_eq!(load.state, state);
}

#[test]
fn global_save_encodes_toggles_islands_fleets_and_merges_duplicate_cargo() {
    let temp = scratch();
    let game = game_dir(temp.path());
    let mut state = reset_global();
    state.funds = GlobalFunds {
        easy: 0,
        medium: 123_456,
        hard: 7_890,
    };
    for toggle in GLOBAL_REGION_TOGGLES {
        toggle.set(&mut state, true);
    }
    state.trade_fleet.rows = vec![
        FleetRow::with_cargo(
            "101121",
            cargo(&[
                ("1010196", 10),
                ("1010218", 5),
                ("1010196", 3),
                ("bad", 9),
                ("1010221", 0),
            ]),
        ),
        FleetRow::new("100438"),
    ];
    state.war_fleet.rows = vec![FleetRow::new("100437")];
    state.one_ship.rows = Vec::new();

    let xml = state.to_modops_xml();
    // Creation order of CREATEGLOBALGUI: funds, Africa/NewWorld/Trelawney/
    // Arctic, remove north/south, southern island adds, fleets.
    let order = [
        "StartCredits/Plenty/StartProducts/Item",
        "StartCredits/Medium/StartProducts/Item",
        "StartCredits/Spare/StartProducts/Item",
        "GUID=\"112132\"",
        "GUID=\"180025\"",
        "GUID=\"110934\"",
        "GUID=\"180045\"",
        "GUID=\"141652,141643",
        "GUID=\"142078,142000",
        "GUID=\"140393\"",
        "GUID=\"140401\"",
        "GUID=\"8489\"",
        "GUID=\"8495\"",
        "GUID=\"140394\"",
        "GUID=\"141000\"",
        "StartShips/TradeFleet/Ships",
        "StartShips/WarFleet/Ships",
        "StartShips/OneShip/Ships",
    ];
    let mut last = 0usize;
    for needle in order {
        let position = xml
            .find(needle)
            .unwrap_or_else(|| panic!("missing {needle} in generated XML"));
        assert!(position >= last, "{needle} is out of order");
        last = position;
    }
    assert!(xml.contains("<amount>0</amount>"));
    assert!(xml.contains("<amount>123456</amount>"));
    assert!(xml.contains("<amount>7890</amount>"));

    // Replace-lock toggles target the paths from 65375–65394.
    assert!(xml.contains(
        "<ModOp Type=\"add\" GUID=\"112132\" Path=\"/Values/Locked\">\r\n    <DefaultLockedState>0</DefaultLockedState>\r\n  </ModOp>\r\n"
    ));
    assert!(xml.contains(
        "<ModOp Type=\"add\" GUID=\"180025\" Path=\"/Values/Locked\">\r\n    <DefaultLockedState>0</DefaultLockedState>\r\n  </ModOp>\r\n"
    ));
    assert!(xml.contains(
        "<ModOp Type=\"replace\" GUID=\"110934\" Path=\"/Values/Locked/DefaultLockedState\">\r\n    <DefaultLockedState>0</DefaultLockedState>\r\n  </ModOp>\r\n"
    ));
    assert!(xml.contains(
        "<ModOp Type=\"replace\" GUID=\"180045\" Path=\"/Values/Locked/DefaultLockedState\">\r\n    <DefaultLockedState>0</DefaultLockedState>\r\n  </ModOp>\r\n"
    ));

    // Remove-rivers ModOps are empty, self-closing, with the exact GUID list
    // and multi-path string.
    assert!(xml.contains(
        "<ModOp Type=\"remove\" GUID=\"141652,141643,141651,141619,141620,141621,141626,141622,141645,141644,141616,141646,141654,141617,141804,141618,142520,141653,141649,141805,141648,141650,141679,141623\" Path=\"/Values/RandomIsland/IslandRegion | /Values/RandomIsland/IslandDifficulty | /Values/RandomIsland/IslandType\" />\r\n"
    ));
    assert!(xml.contains(
        "<ModOp Type=\"remove\" GUID=\"142078,142000,142001,142002,142003,142004,142005,142006,142007,142158,142130,6070,6071,6072,6073,6077,6078,6079\" Path=\"/Values/RandomIsland/IslandRegion | /Values/RandomIsland/IslandDifficulty | /Values/RandomIsland/IslandType\" />\r\n"
    ));

    // Southern island add ModOps: 16 normal + 2 with AllowedGameType.
    assert!(xml.contains(
        "<ModOp Type=\"add\" GUID=\"140393\" Path=\"/Values/RandomIsland\">\r\n    <IslandRegion>Colony01</IslandRegion>\r\n    <IslandDifficulty>Normal;Hard</IslandDifficulty>\r\n    <IslandType>Normal;Starter</IslandType>\r\n  </ModOp>\r\n"
    ));
    assert!(xml.contains(
        "<ModOp Type=\"add\" GUID=\"140394\" Path=\"/Values/RandomIsland\">\r\n    <IslandRegion>Colony01</IslandRegion>\r\n    <IslandDifficulty>Normal;Hard</IslandDifficulty>\r\n    <IslandType>Normal;Starter</IslandType>\r\n    <AllowedGameType>SandboxSingleplayer;SandboxMultilayer</AllowedGameType>\r\n  </ModOp>\r\n"
    ));
    assert!(xml.contains(
        "<ModOp Type=\"add\" GUID=\"141000\" Path=\"/Values/RandomIsland\">\r\n    <IslandRegion>Colony01</IslandRegion>\r\n    <IslandDifficulty>Normal;Hard</IslandDifficulty>\r\n    <IslandType>Normal;Starter</IslandType>\r\n    <AllowedGameType>SandboxSingleplayer;SandboxMultilayer</AllowedGameType>\r\n  </ModOp>\r\n"
    ));

    // Duplicate cargo is merged (first-seen order, summed amount); invalid
    // product and zero amount are dropped.
    let trade_start = xml.find("StartShips/TradeFleet/Ships").unwrap();
    let trade_end = xml.find("StartShips/WarFleet/Ships").unwrap();
    let trade = &xml[trade_start..trade_end];
    assert!(trade.contains("<Product>1010196</Product>\r\n            <Amount>13</Amount>"));
    assert!(trade.contains("<Product>1010218</Product>\r\n            <Amount>5</Amount>"));
    assert!(!trade.contains("<Product>bad</Product>"));
    assert!(!trade.contains("<Product>1010221</Product>"));
    assert_eq!(trade.matches("<Product>1010196</Product>").count(), 1);

    // A cleared fleet saves as `<Ships />` and reloads empty (the original
    // restored the defaults because `_XMLGETVALUE` returned -1).
    let flagship = &xml[xml.find("StartShips/OneShip/Ships").unwrap()..];
    assert!(flagship.contains("<Ships />"));
    assert!(!flagship.contains("<Item>"));

    let outcome = state
        .write_mod(&game, true)
        .expect("write custom start mod");
    let load = load_global_start(&game, true);
    assert!(load.loaded);
    assert_eq!(load.path, outcome.assets_path);
    assert!(load.warnings.is_empty(), "{:?}", load.warnings);
    assert_eq!(load.state.funds, state.funds);
    for toggle in GLOBAL_REGION_TOGGLES {
        assert!(toggle.get(&load.state), "{toggle:?} did not reload");
    }
    assert_eq!(
        load.state.trade_fleet.rows,
        vec![
            FleetRow::with_cargo("101121", cargo(&[("1010196", 13), ("1010218", 5)])),
            FleetRow::new("100438"),
        ]
    );
    assert_eq!(load.state.war_fleet.rows, vec![FleetRow::new("100437")]);
    assert!(
        load.state.one_ship.rows.is_empty(),
        "an explicitly empty fleet must stay empty"
    );
}
