use super::*;

// ---------------------------------------------------------------------------
// SAVEDOCKLANDS / save_all
// ---------------------------------------------------------------------------

#[test]
fn save_docklands_writes_costs_modules_upgrades_and_trigger() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    let main_path = fixture.workspace_file(DOCKLAND_MAIN_FILE);
    let trade_path = fixture.workspace_file(TRADE_CONTRACT_FILE);
    let trigger_path = fixture.workspace_file(DOCKLANDS_TRIGGER_FILE);
    let real_source_main = fixture.source().join(DOCKLAND_MAIN_FILE);
    let source_main_before = fs::read(&real_source_main).unwrap();

    {
        let state = controller.state_mut();
        // Costs: change an amount, drop one to zero (Ingredient only), add one
        // amount, add a new ingredient, and put an amount on an empty row
        // (which XML_SAVECOSTS ignores because Ingredient is 0).
        state.costs.ingredients[0].amount = "30000".to_owned();
        state.costs.ingredients[1].amount = "0".to_owned();
        state.costs.ingredients[2].amount = "5".to_owned();
        state.costs.ingredients[3] = modtool_features::costs::CostSlot {
            ingredient: "1010017".to_owned(),
            amount: String::new(),
        };
        state.costs.ingredients[4] = modtool_features::costs::CostSlot {
            ingredient: String::new(),
            amount: "9".to_owned(),
        };
        // Modules: update existing, create two absent Uncommon branches, set a
        // base limit to zero and an existing AdditionalAmount to zero.
        state.modules.set_additional(0, 1, 7); // Export/Epic
        state.modules.set_additional(5, 3, 3); // Item/Uncommon (branch absent)
        state.modules.set_additional(4, 3, 2); // Repair/Uncommon (branch absent)
        state.modules.set_additional(5, 1, 0); // Item/Epic -> 0
        state.modules.set_base_limit(2, 4); // Pier base
        state.modules.set_base_limit(5, 0); // Item base -> 0
        // Trade upgrades: decimal comma normalised, empty removes, negative
        // MaximumAllowedGoods allowed and preserved.
        let legendary = state.trade_upgrades.get_mut(TradeRarity::Legendary);
        legendary.factor = Some("2,5".to_owned());
        legendary.needed_amount = Some("8000".to_owned());
        let common = state.trade_upgrades.get_mut(TradeRarity::Common);
        common.factor = None;
        let uncommon = state.trade_upgrades.get_mut(TradeRarity::Uncommon);
        uncommon.needed_amount = Some("1200".to_owned());
    }

    let outcome = controller.save_docklands().expect("save docklands");
    assert_eq!(outcome.cost_rows, 4);
    assert_eq!(outcome.module_nodes_written, 6);
    assert_eq!(outcome.upgrade_nodes_written, 4);
    assert_eq!(
        outcome.trigger_guids,
        vec![first_trader(1400000023), first_trader(1400000024)],
        "existing DocklandsTrigger.xml GUIDs are reused, not re-allocated"
    );
    assert_eq!(
        outcome.trigger_cache_path,
        fixture
            .app
            .join("EditorFiles")
            .join("_tTriggers")
            .join("601470.xml")
    );
    assert!(outcome.trigger_cache_path.is_file());
    assert_eq!(
        read_text(&outcome.trigger_cache_path),
        "1\r\n5\r\n1\r\n15000002\r\n1\r\n4\r\n250\r\n15000002\r\n\r\n\r\n\r\n\r\n"
    );

    // ---- 601470: costs and modules -----------------------------------------
    let main_doc = parse_file(&main_path);
    assert_eq!(
        costs_of(&main_doc),
        vec![
            ("1010017".to_owned(), Some("30000".to_owned())),
            ("1010196".to_owned(), None),
            ("1010202".to_owned(), Some("5".to_owned())),
            ("1010017".to_owned(), None),
        ]
    );
    assert_eq!(
        module_path_text(
            &main_doc,
            &[
                "AdditionalModuleLimitsPerExportLevel",
                "Legendary",
                "ModuleType",
                "DocklandModuleStorage",
                "AdditionalAmount"
            ]
        )
        .as_deref(),
        Some("2")
    );
    assert_eq!(
        module_path_text(
            &main_doc,
            &[
                "AdditionalModuleLimitsPerExportLevel",
                "Epic",
                "ModuleType",
                "DocklandModuleExport",
                "AdditionalAmount"
            ]
        )
        .as_deref(),
        Some("7")
    );
    assert_eq!(
        module_path_text(
            &main_doc,
            &[
                "AdditionalModuleLimitsPerExportLevel",
                "Epic",
                "ModuleType",
                "DocklandModuleItem",
                "AdditionalAmount"
            ]
        )
        .as_deref(),
        Some("0")
    );
    assert_eq!(
        module_path_text(
            &main_doc,
            &[
                "AdditionalModuleLimitsPerExportLevel",
                "Uncommon",
                "ModuleType",
                "DocklandModuleItem",
                "AdditionalAmount"
            ]
        )
        .as_deref(),
        Some("3"),
        "absent Uncommon/Item branch is created when set"
    );
    assert_eq!(
        module_path_text(
            &main_doc,
            &[
                "AdditionalModuleLimitsPerExportLevel",
                "Uncommon",
                "ModuleType",
                "DocklandModuleRepair",
                "AdditionalAmount"
            ]
        )
        .as_deref(),
        Some("2")
    );
    // Unchanged absent branches stay absent (no zero-inflation).
    assert_eq!(
        module_path_text(
            &main_doc,
            &[
                "AdditionalModuleLimitsPerExportLevel",
                "Uncommon",
                "ModuleType",
                "DocklandModuleStorage",
                "AdditionalAmount"
            ]
        )
        .as_deref(),
        Some("2")
    );
    let root = main_doc.root_element().unwrap();
    let dockland = main_doc.descendants_named(root, "Dockland").next().unwrap();
    assert!(
        main_doc
            .find_path(
                dockland,
                &[
                    "AdditionalModuleLimitsPerExportLevel",
                    "Common",
                    "ModuleType",
                    "DocklandModuleItem"
                ]
            )
            .is_none(),
        "no Common branch is invented"
    );
    assert_eq!(
        base_limit_text(&main_doc, "DocklandModulePier").as_deref(),
        Some("4")
    );
    assert_eq!(
        base_limit_text(&main_doc, "DocklandModuleItem").as_deref(),
        Some("0")
    );
    assert_eq!(
        base_limit_text(&main_doc, "DocklandModuleStorage").as_deref(),
        Some("5")
    );
    // Untouched sections survive.
    let xml_main = read_text(&main_path);
    assert!(
        xml_main
            .contains("<TradeContractSlotsForMainBuilding>1</TradeContractSlotsForMainBuilding>")
    );
    assert!(xml_main.contains("<LoadingSpeedBoostPerModule>0.5</LoadingSpeedBoostPerModule>"));
    assert!(xml_main.contains("<SocketCount>4</SocketCount>"));
    assert_eq!(fs::read(&real_source_main).unwrap(), source_main_before);

    // ---- TradeContractFeature: trade upgrades -------------------------------
    let trade_doc = parse_file(&trade_path);
    let feature = trade_doc
        .descendants_named(trade_doc.root_element().unwrap(), "TradeContractFeature")
        .next()
        .unwrap();
    let upgrades = trade_doc.child(feature, "TradeUpgrades").unwrap();
    let rarity_fields = |rarity: &str| -> Vec<(String, String)> {
        let node = trade_doc.child(upgrades, rarity).unwrap();
        trade_doc
            .child_elements(node)
            .map(|child| {
                (
                    trade_doc.name(child).unwrap().to_owned(),
                    trade_doc.text_content(child).unwrap().trim().to_owned(),
                )
            })
            .collect()
    };
    assert_eq!(
        rarity_fields("Legendary"),
        vec![
            ("NeededAmount".to_owned(), "8000".to_owned()),
            ("Factor".to_owned(), "2.5".to_owned()),
            ("MaximumAllowedGoods".to_owned(), "1".to_owned()),
        ]
    );
    assert_eq!(
        rarity_fields("Common"),
        vec![("MaximumAllowedGoods".to_owned(), "-1".to_owned())],
        "empty Factor is removed; MaximumAllowedGoods stays"
    );
    assert_eq!(
        rarity_fields("Uncommon"),
        vec![
            ("NeededAmount".to_owned(), "1200".to_owned()),
            ("Factor".to_owned(), "1.2".to_owned()),
            ("MaximumAllowedGoods".to_owned(), "4".to_owned()),
        ]
    );
    assert_eq!(
        rarity_fields("Rare"),
        vec![
            ("NeededAmount".to_owned(), "2500".to_owned()),
            ("Factor".to_owned(), "1.4".to_owned()),
            ("MaximumAllowedGoods".to_owned(), "3".to_owned()),
        ]
    );
    // SAVEDOCKLANDS does not touch trader records or the waiting time.
    assert_eq!(
        trade_doc
            .child_text(feature, "TraderTransferTime")
            .unwrap()
            .trim(),
        "1200000"
    );
    assert_eq!(
        trade_doc
            .descendants_named(trade_doc.root_element().unwrap(), "TraderName")
            .count(),
        3
    );

    // ---- DocklandsTrigger.xml: regenerated, same GUIDs, population 1/250 ----
    let trigger_xml = read_text(&trigger_path);
    let trigger_doc = parse_file(&trigger_path);
    let trigger_read = modtool_features::triggers::read_trigger_state_file(&trigger_path).unwrap();
    assert_eq!(
        trigger_read.trigger_guids,
        vec![first_trader(1400000023), first_trader(1400000024)]
    );
    let mut written_state = TriggerState::default();
    trigger_read.apply_to(&mut written_state);
    assert_eq!(written_state, default_docklands_trigger_state());
    assert!(trigger_xml.contains("<PlayerCounter>PopulationByLevel</PlayerCounter>"));
    assert!(trigger_xml.contains("<Context>15000002</Context>"));
    assert!(trigger_xml.contains("<CounterAmount>1</CounterAmount>"));
    assert!(trigger_xml.contains("<CounterAmount>250</CounterAmount>"));
    assert!(trigger_xml.contains("<UnhideAssets>"));
    assert!(trigger_xml.contains("<UnlockAssets>"));
    assert!(trigger_xml.contains("<Asset>601470</Asset>"));
    assert!(
        trigger_xml.contains("<!-- Docklands Main Wharf -->"),
        "TEXTFORID name for the asset comment: {trigger_xml}"
    );
    assert_eq!(
        trigger_doc
            .descendants_named(trigger_doc.root_element().unwrap(), "Trigger")
            .count(),
        2
    );

    // ---- refresh sees the saved state; a second save is stable -------------
    controller.refresh().unwrap();
    assert_eq!(controller.state().costs.ingredients[0].amount, "30000");
    assert_eq!(
        controller.state().costs.ingredients[1].amount,
        "",
        "an amount of 0 is not written; XML_SAVECOSTS emitted Ingredient only"
    );
    assert_eq!(controller.state().modules.additional(0, 1), 7);
    assert_eq!(controller.state().modules.additional(5, 3), 3);
    assert_eq!(controller.state().modules.base_limit(5), 0);
    assert_eq!(
        controller
            .state()
            .trade_upgrades
            .get(TradeRarity::Legendary)
            .factor
            .as_deref(),
        Some("2.5")
    );
    assert_eq!(
        controller
            .state()
            .trade_upgrades
            .get(TradeRarity::Common)
            .factor,
        None
    );
    assert_eq!(
        controller
            .state()
            .trade_upgrades
            .get(TradeRarity::Common)
            .maximum_allowed_goods
            .as_deref(),
        Some("-1")
    );
    // Re-run save after refresh: no module/upgrade changes, GUIDs still stable.
    let second = controller.save_docklands().unwrap();
    assert_eq!(second.module_nodes_written, 0);
    assert_eq!(second.upgrade_nodes_written, 0);
    assert_eq!(second.cost_rows, 4);
    assert_eq!(
        second.trigger_guids,
        vec![first_trader(1400000023), first_trader(1400000024)]
    );
    // The costs were recreated without removing anything else from Cost.
    let main_doc = parse_file(&main_path);
    assert_eq!(costs_of(&main_doc).len(), 4);
}

#[test]
fn save_docklands_keeps_minimal_file_when_nothing_changed_and_rejects_bad_values() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    let main_path = fixture.workspace_file(DOCKLAND_MAIN_FILE);
    let trade_path = fixture.workspace_file(TRADE_CONTRACT_FILE);
    let trigger_path = fixture.workspace_file(DOCKLANDS_TRIGGER_FILE);

    // Saving unchanged state must not create the absent Uncommon/Item and
    // Uncommon/Repair branches.
    let outcome = controller.save_docklands().unwrap();
    assert_eq!(outcome.module_nodes_written, 0);
    assert_eq!(outcome.upgrade_nodes_written, 0);
    let doc = parse_file(&main_path);
    let root = doc.root_element().unwrap();
    let dockland = doc.descendants_named(root, "Dockland").next().unwrap();
    for module in ["DocklandModuleItem", "DocklandModuleRepair"] {
        assert!(
            doc.find_path(
                dockland,
                &[
                    "AdditionalModuleLimitsPerExportLevel",
                    "Uncommon",
                    "ModuleType",
                    module
                ]
            )
            .is_none(),
            "{module} must stay absent"
        );
    }
    // Comparison: the missing branches get filled only when non-zero.
    controller.state_mut().modules.set_additional(5, 3, 1);
    let outcome = controller.save_docklands().unwrap();
    assert_eq!(outcome.module_nodes_written, 1);
    assert_eq!(
        module_path_text(
            &parse_file(&main_path),
            &[
                "AdditionalModuleLimitsPerExportLevel",
                "Uncommon",
                "ModuleType",
                "DocklandModuleItem",
                "AdditionalAmount"
            ]
        )
        .as_deref(),
        Some("1")
    );

    // Invalid values abort before any of the three files is written.
    let snapshot = |path: &Path| fs::read(path).unwrap();
    let main_before = snapshot(&main_path);
    let trade_before = snapshot(&trade_path);
    let trigger_before = snapshot(&trigger_path);

    for (field, value) in [
        ("Factor", "1,2,3"),
        ("Factor", "abc"),
        ("Factor", "1."),
        ("Factor", "-1.5"),
        ("NeededAmount", "abc"),
        ("NeededAmount", "-5"),
        ("NeededAmount", "1.5"),
        ("MaximumAllowedGoods", "many"),
    ] {
        {
            let legendary = controller
                .state_mut()
                .trade_upgrades
                .get_mut(TradeRarity::Legendary);
            match field {
                "Factor" => legendary.factor = Some(value.to_owned()),
                "NeededAmount" => legendary.needed_amount = Some(value.to_owned()),
                _ => legendary.maximum_allowed_goods = Some(value.to_owned()),
            }
        }
        let error = controller.save_docklands().unwrap_err();
        assert!(
            matches!(error, DocklandsError::InvalidTradeUpgrade { .. }),
            "{field}={value:?} produced {error:?}"
        );
        assert_eq!(snapshot(&main_path), main_before);
        assert_eq!(snapshot(&trade_path), trade_before);
        assert_eq!(snapshot(&trigger_path), trigger_before);
        // Reset the field for the next iteration.
        let legendary = controller
            .state_mut()
            .trade_upgrades
            .get_mut(TradeRarity::Legendary);
        legendary.factor = Some("2".to_owned());
        legendary.needed_amount = Some("7000".to_owned());
        legendary.maximum_allowed_goods = Some("1".to_owned());
    }
    // A negative MaximumAllowedGoods is valid and restores cleanly.
    controller
        .state_mut()
        .trade_upgrades
        .get_mut(TradeRarity::Common)
        .maximum_allowed_goods = Some("-2".to_owned());
    controller.save_docklands().unwrap();
    let doc = parse_file(&trade_path);
    let feature = doc
        .descendants_named(doc.root_element().unwrap(), "TradeContractFeature")
        .next()
        .unwrap();
    let common = doc
        .child(doc.child(feature, "TradeUpgrades").unwrap(), "Common")
        .unwrap();
    assert_eq!(
        doc.child_text(common, "MaximumAllowedGoods")
            .unwrap()
            .trim(),
        "-2"
    );

    // Missing <Cost> / missing 601470 / malformed XML are structured errors.
    let original_main = read_text(&source_normal_main(&fixture));
    let without_cost = {
        let start = original_main.find("<Cost>").unwrap();
        let end = original_main.find("</Cost>").unwrap() + "</Cost>".len();
        format!("{}{}", &original_main[..start], &original_main[end..])
    };
    assert_ne!(without_cost, original_main);
    write_text(&main_path, &without_cost);
    assert!(matches!(
        controller.save_docklands(),
        Err(DocklandsError::Costs(_))
    ));
    write_text(&main_path, "<ModOps><broken>");
    assert!(matches!(
        controller.save_docklands(),
        Err(DocklandsError::MalformedXml { .. })
    ));
    fs::remove_file(&main_path).unwrap();
    assert!(matches!(
        controller.save_docklands(),
        Err(DocklandsError::MissingFile(_))
    ));
}

#[test]
fn save_docklands_allocates_fresh_guids_when_existing_trigger_guids_are_duplicated() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    let trigger_path = fixture.workspace_file(DOCKLANDS_TRIGGER_FILE);
    // Corrupt the existing trigger file so both trigger assets claim 1400000023.
    let broken =
        DOCKLANDS_TRIGGER_XML.replace("<GUID>1400000024</GUID>", "<GUID>1400000023</GUID>");
    assert_ne!(broken, DOCKLANDS_TRIGGER_XML);
    write_text(&trigger_path, &broken);
    let outcome = controller.save_docklands().unwrap();
    assert!(
        outcome
            .warnings
            .iter()
            .any(|warning| warning.contains("repeats or omits trigger GUIDs")),
        "warnings: {:?}",
        outcome.warnings
    );
    assert_eq!(outcome.trigger_guids.len(), 2);
    let unique: std::collections::BTreeSet<Guid> = outcome.trigger_guids.iter().copied().collect();
    assert_eq!(unique.len(), 2, "generated trigger GUIDs must be unique");
    assert!(!outcome.trigger_guids.contains(&first_trader(1400000023)));
    let read = modtool_features::triggers::read_trigger_state_file(&trigger_path).unwrap();
    assert_eq!(read.trigger_guids, outcome.trigger_guids);
    assert_eq!(read.trigger_guids.len(), 2);
    let doc = parse_file(&trigger_path);
    let guids: Vec<String> = doc
        .descendants_named(doc.root_element().unwrap(), "Standard")
        .filter_map(|standard| doc.child_text(standard, "GUID"))
        .map(|text| text.trim().to_owned())
        .collect();
    assert_eq!(guids.len(), 2);
    assert_ne!(guids[0], guids[1]);
}

#[test]
fn save_all_writes_both_files_and_skips_trader_save_without_selection() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    controller.select_trader(first_trader(131819)).unwrap();
    controller.state_mut().transfer_time_text = "7:05".to_owned();
    controller.state_mut().costs.ingredients[0].amount = "31000".to_owned();
    controller
        .state_mut()
        .trade_upgrades
        .get_mut(TradeRarity::Rare)
        .factor = Some("1,5".to_owned());

    let saved = controller.save_all().expect("save all");
    let trader = saved.trader.expect("trader saved");
    assert_eq!(trader.transfer_time_ms, 425_000);
    assert_eq!(trader.transfer_time_text, "7:05");
    assert_eq!(saved.docklands.cost_rows, 3);
    assert_eq!(saved.docklands.upgrade_nodes_written, 1);
    let trade_doc = parse_file(&fixture.workspace_file(TRADE_CONTRACT_FILE));
    let feature = trade_doc
        .descendants_named(trade_doc.root_element().unwrap(), "TradeContractFeature")
        .next()
        .unwrap();
    assert_eq!(
        trade_doc
            .child_text(feature, "TraderTransferTime")
            .unwrap()
            .trim(),
        "425000"
    );
    let rare = trade_doc
        .child(trade_doc.child(feature, "TradeUpgrades").unwrap(), "Rare")
        .unwrap();
    assert_eq!(trade_doc.child_text(rare, "Factor").unwrap().trim(), "1.5");
    let main_doc = parse_file(&fixture.workspace_file(DOCKLAND_MAIN_FILE));
    assert_eq!(costs_of(&main_doc)[0].1.as_deref(), Some("31000"));

    // No trader selected: save_all still saves SAVEDOCKLANDS and skips
    // SAVETRADETRADER() like the legacy `Int($TRADERGUID) = 0` return.
    controller.state_mut().selected_trader = None;
    controller.state_mut().current_trader = None;
    controller.state_mut().goods = GoodsGrid::new();
    controller.state_mut().costs.ingredients[0].amount = "32000".to_owned();
    let saved = controller.save_all().expect("save all without trader");
    assert!(saved.trader.is_none());
    assert_eq!(saved.docklands.cost_rows, 3);
    let main_doc = parse_file(&fixture.workspace_file(DOCKLAND_MAIN_FILE));
    assert_eq!(costs_of(&main_doc)[0].1.as_deref(), Some("32000"));
    // Explicit save_trade_trader still errors when nothing is selected.
    assert!(matches!(
        controller.save_trade_trader(),
        Err(DocklandsError::NoTraderSelected)
    ));
}
