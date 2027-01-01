use super::*;

// ---------------------------------------------------------------------------
// Time conversions
// ---------------------------------------------------------------------------

#[test]
fn waiting_times_are_minutes_and_seconds() {
    for (text, seconds) in [
        ("20:00", 1200),
        ("1:30", 90),
        ("0:45", 45),
        ("5", 300),
        ("", 0),
    ] {
        assert_eq!(min_to_sec(text), seconds, "{text}");
    }
    assert_eq!(ms_to_min_text(1_200_999), "20:00");
    assert_eq!(ms_to_min_text(90_000), "1:30");
}

// ---------------------------------------------------------------------------
// Open / refresh (CREATEDOCKLANDSGUI bootstrap + UPDATEDOCKLANDS)
// ---------------------------------------------------------------------------

#[test]
fn open_restores_workspace_and_loads_every_editor_field() {
    let fixture = Fixture::new();
    let mut controller = fixture.controller();
    let outcome = controller.open().expect("open workspace");
    assert!(outcome.restored_workspace);
    assert!(outcome.restored_traders);
    assert!(outcome.restored_triggers);
    assert!(!outcome.restored_trigger_file);
    assert!(!outcome.trigger_cache_applied);

    // Files seeded from the source folder.
    for name in [
        TRADE_CONTRACT_FILE,
        DOCKLAND_MAIN_FILE,
        DOCKLANDS_TRIGGER_FILE,
        "131849 [ImportTrader_Tattershire_Farms_Unlock0].xml",
        "1620000105 [ImportTrader_Trigger_Unlock0].xml",
    ] {
        assert!(
            fixture.workspace_file(name).is_file(),
            "workspace is missing {name}"
        );
    }
    assert!(
        fixture
            .workspace()
            .join("data")
            .join("modgraphics")
            .join("icons")
            .join("icon_trader_00.png")
            .is_file(),
        "data tree is copied by RESTOREDOCKLANDS"
    );
    assert_eq!(
        read_text(
            &fixture
                .workspace()
                .join("data")
                .join("config")
                .join("gui")
                .join("texts_german.xml")
        ),
        WORKSPACE_TEXTS_XML
    );
    // The custom trader texts were overlaid into the dictionary.
    assert_eq!(
        controller.names().text_for_id("1610000000"),
        "Pogobuckels Kramladen"
    );

    let state = controller.state();
    // Traders are listed in XML order: TEXTFORID(name) | GUID | raw TraderDesc.
    let rows: Vec<(String, String, String)> = state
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
            ("FEEDL".to_owned(), "131820".to_owned(), "131831".to_owned()),
            (
                "Chanteuse".to_owned(),
                "131821".to_owned(),
                "131832".to_owned()
            ),
        ]
    );
    assert_eq!(state.traders[0].desc_text, "Tattershire Farms description");
    assert_eq!(state.traders[1].desc_text, "FEEDL description");

    // Trigger list: sorted by file name, display name from the file name.
    let trigger_rows: Vec<(String, String)> = state
        .triggers
        .iter()
        .map(|row| (row.name.clone(), row.guid.to_string()))
        .collect();
    assert_eq!(trigger_rows.len(), 11);
    assert_eq!(
        trigger_rows
            .first()
            .map(|(name, guid)| (name.as_str(), guid.as_str())),
        Some(("Chanteuse_Unlock0", "131769"))
    );
    assert_eq!(
        trigger_rows
            .last()
            .map(|(name, guid)| (name.as_str(), guid.as_str())),
        Some(("Gamma_Unlock0", "1620000107"))
    );
    assert!(trigger_rows.contains(&("Tattershire_Farms_Unlock0".to_owned(), "131849".to_owned())));
    assert!(trigger_rows.contains(&("Trigger_Unlock0".to_owned(), "1620000105".to_owned())));

    // First trader selected and loaded.
    assert_eq!(state.selected_trader, Some(0));
    let display = state.trader_display.as_ref().expect("trader display");
    assert_eq!(display.guid, first_trader(131819));
    assert_eq!(display.name, "Tattershire Farms");
    assert_eq!(display.desc, "131825");
    assert_eq!(display.desc_text, "Tattershire Farms description");
    assert_eq!(
        display.icon.as_deref(),
        Some("data/modgraphics/icons/icon_trader_00.png")
    );
    assert!(
        display.icon_exists,
        "icon is resolved under @ScriptDir/modgraphics"
    );
    assert_eq!(
        display.icon_path.as_deref(),
        Some(
            fixture
                .app
                .join("modgraphics")
                .join("data")
                .join("modgraphics")
                .join("icons")
                .join("icon_trader_00.png")
                .as_path()
        )
    );
    assert_eq!(
        display.mood_image.as_deref(),
        Some("data/modgraphics/icons/bgr_trader_00.png")
    );

    // Goods grid: 14 goods in XML order, default Common when <Level> is absent.
    assert_eq!(state.goods.len(), 14);
    let expected = [
        (1010195, "Common", 131849u32),
        (1010199, "Uncommon", 131849),
        (1010192, "Common", 131849),
        (120008, "Common", 131849),
        (114370, "Common", 131850),
        (120034, "Common", 131850),
        (1010198, "Common", 131850),
        (114357, "Common", 131850),
        (1010193, "Common", 131850),
        (112694, "Common", 131851),
        (1010194, "Uncommon", 131851),
        (1010236, "Rare", 131852),
        (112697, "Rare", 131852),
        (114369, "Rare", 131852),
    ];
    for (slot, (good, level, unlock)) in expected.iter().enumerate() {
        assert_eq!(
            info(&state.goods, slot, GoodsField::Good),
            good.to_string(),
            "slot {slot} good"
        );
        assert_eq!(
            info(&state.goods, slot, GoodsField::Level),
            *level,
            "slot {slot} level"
        );
        assert_eq!(
            info(&state.goods, slot, GoodsField::Unlock),
            unlock.to_string(),
            "slot {slot} unlock"
        );
    }
    for slot in 14..GOODS_SLOTS {
        assert!(state.goods.get(slot).is_none());
    }

    // Waiting time: SECTOMIN(1200000 / 1000) = 20:00.
    assert_eq!(state.transfer_time_text, "20:00");

    // Module grid: rows Legendary, Epic, Rare, Uncommon, Base.
    assert_eq!(
        state.modules.values,
        [
            [2, 1, 1, 1, 2], // Export
            [2, 2, 2, 2, 5], // Storage
            [2, 1, 1, 1, 3], // Pier
            [2, 2, 1, 1, 2], // Speed
            [2, 1, 1, 0, 3], // Repair
            [2, 1, 1, 0, 2], // Item
        ]
    );
    assert_eq!(state.modules.additional(5, 0), 2);
    assert_eq!(state.modules.additional(5, 3), 0);
    assert_eq!(state.modules.base_limit(1), 5);

    // Trade upgrades: UI rows Legendary, Epic, Rare, Uncommon, Common.
    type UpgradeRow<'a> = (
        TradeRarity,
        Option<&'a str>,
        Option<&'a str>,
        Option<&'a str>,
    );
    let rows: Vec<UpgradeRow<'_>> = state
        .trade_upgrades
        .rows
        .iter()
        .map(|row| {
            (
                row.rarity,
                row.factor.as_deref(),
                row.needed_amount.as_deref(),
                row.maximum_allowed_goods.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        vec![
            (TradeRarity::Legendary, Some("2"), Some("7000"), Some("1")),
            (TradeRarity::Epic, Some("1.6"), Some("4000"), Some("2")),
            (TradeRarity::Rare, Some("1.4"), Some("2500"), Some("3")),
            (TradeRarity::Uncommon, Some("1.2"), Some("1000"), Some("4")),
            (TradeRarity::Common, Some("1"), None, Some("-1")),
        ]
    );

    // Costs: six slots, missing amount stays None, malformed/missing cleared.
    assert_eq!(state.costs.ingredients.len(), 6);
    assert_eq!(state.costs.ingredients[0].ingredient, "1010017");
    assert_eq!(state.costs.ingredients[0].amount, "25000");
    assert_eq!(state.costs.ingredients[1].ingredient, "1010196");
    assert_eq!(state.costs.ingredients[1].amount, "20");
    assert_eq!(state.costs.ingredients[2].ingredient, "1010202");
    assert_eq!(state.costs.ingredients[2].amount, "");
    for slot in state.costs.ingredients.iter().skip(3) {
        assert_eq!(slot.ingredient, "");
        assert_eq!(slot.amount, "");
    }

    // Dock trigger state from DocklandsTrigger.xml (population 15000002, 1/250).
    assert_eq!(state.trigger_state.mode, TriggerMode::Population);
    assert_eq!(
        state.trigger_state.unhide_population.guid,
        Some(first_trader(15000002))
    );
    assert_eq!(state.trigger_state.unhide_population.amount, Some(1));
    assert_eq!(
        state.trigger_state.unlock_population.guid,
        Some(first_trader(15000002))
    );
    assert_eq!(state.trigger_state.unlock_population.amount, Some(250));
    assert_eq!(state.trigger_state.unhide_object, TriggerTarget::EMPTY);
    assert_eq!(state.trigger_state.unlock_object, TriggerTarget::EMPTY);

    // Trigger editor starts reset and the selector is clear.
    assert_eq!(state.selected_trigger, None);
    assert_eq!(state.trigger_editor, TradeTriggerEditor::default());
    assert_eq!(state.selector, vec![false; GOODS_SLOTS]);
    assert!(state.warnings.is_empty(), "warnings: {:?}", state.warnings);
    assert_eq!(outcome.refresh.trader_count, 3);
    assert_eq!(outcome.refresh.trigger_count, 11);
    assert_eq!(outcome.refresh.goods_count, 14);
    assert_eq!(outcome.refresh.selected_trader, Some(first_trader(131819)));

    // Opening again is stable and does not re-copy the workspace.
    let second = controller.open().expect("re-open workspace");
    assert!(!second.restored_workspace);
    assert!(!second.restored_traders);
    assert!(!second.restored_triggers);
    assert!(!second.restored_trigger_file);
    assert_eq!(controller.state().traders.len(), 3);
}

#[test]
fn open_applies_the_601470_trigger_cache_like_findtriggers() {
    let fixture = Fixture::new();
    // FINDTRIGGERS("601470") prefers the _tTriggers cache over
    // DocklandsTrigger.xml when the cache exists.
    write_text(
        &fixture
            .app
            .join("EditorFiles")
            .join("_tTriggers")
            .join("601470.xml"),
        "1\n5\n3\n15000002\n1\n4\n777\n15000002\n\n\n\n\n",
    );
    let mut controller = fixture.controller();
    let outcome = controller.open().expect("open workspace with cache");
    assert!(outcome.trigger_cache_applied);
    assert_eq!(
        controller.state().trigger_state.mode,
        TriggerMode::Population
    );
    assert_eq!(
        controller.state().trigger_state.unhide_population.amount,
        Some(3)
    );
    assert_eq!(
        controller.state().trigger_state.unlock_population.amount,
        Some(777)
    );
    // The trader state is unaffected by the trigger cache.
    assert_eq!(controller.state().selected_trader, Some(0));
    assert_eq!(controller.state().goods.len(), 14);
}

#[test]
fn collect_workspace_guids_registers_every_guid_of_a_list() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    assert!(
        !controller.registry().contains(Guid::new(1_400_000_001)),
        "first listed GUID starts unregistered"
    );
    assert!(
        !controller.registry().contains(Guid::new(1_400_000_002)),
        "second listed GUID starts unregistered"
    );
    write_text(
        &fixture.workspace_file("joined_guid_list.xml"),
        "<ModOps>\n  <ModOp Type=\"add\" GUID=\"1400000001,1400000002\" Path=\"/Values\"><Item><ItemLink>1400000000</ItemLink></Item></ModOp>\n</ModOps>\n",
    );
    controller.collect_workspace_guids();
    assert!(
        controller.registry().contains(Guid::new(1_400_000_001)),
        "first listed GUID must be registered"
    );
    assert!(
        controller.registry().contains(Guid::new(1_400_000_002)),
        "second listed GUID must be registered"
    );
}
