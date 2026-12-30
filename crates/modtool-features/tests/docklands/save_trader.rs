use super::*;

// ---------------------------------------------------------------------------
// SAVETRADETRADER
// ---------------------------------------------------------------------------

#[test]
fn save_trade_trader_writes_groups_comments_and_roundtrips() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    controller.select_trader(first_trader(131819)).unwrap();
    {
        let state = controller.state_mut();
        state.transfer_time_text = "15:30".to_owned();
        // Change a level, move one good to another trigger, switch a level back
        // to Common and append a new good in an empty slot.
        state.goods.get_mut(1).unwrap().level = TradeLevel::Epic;
        state.goods.slots[8].as_mut().unwrap().unlock = first_trader(131851);
        state.goods.get_mut(13).unwrap().level = TradeLevel::Common;
        state.goods.slots[14] = Some(GoodsEntry {
            good: first_trader(1_010_300),
            level: TradeLevel::Epic,
            unlock: first_trader(131851),
        });
    }
    let save = controller.save_trade_trader().expect("save trader");
    assert_eq!(save.trader, first_trader(131819));
    assert_eq!(save.transfer_time_ms, 930_000);
    assert_eq!(save.transfer_time_text, "15:30");
    assert_eq!(save.groups, 4);
    assert_eq!(save.goods, 15);
    assert!(save.warnings.is_empty(), "warnings: {:?}", save.warnings);
    assert_eq!(controller.state().transfer_time_text, "15:30");

    let path = fixture.workspace_file(TRADE_CONTRACT_FILE);
    let xml = read_text(&path);
    let doc = parse_file(&path);
    let feature = doc
        .descendants_named(doc.root_element().unwrap(), "TradeContractFeature")
        .next()
        .expect("TradeContractFeature");
    assert_eq!(
        doc.child_text(feature, "TraderTransferTime")
            .unwrap()
            .trim(),
        "930000"
    );
    // TraderTransferTime was updated in place, not moved to the end.
    let feature_children: Vec<&str> = doc
        .child_elements(feature)
        .filter_map(|node| doc.name(node))
        .collect();
    assert_eq!(feature_children[0], "TraderParticipant");
    assert_eq!(feature_children[1], "TraderShip");
    assert_eq!(feature_children[2], "TraderTransferTime");
    assert_eq!(feature_children[3], "Traders");
    assert!(feature_children.contains(&"DefaultTradeAmount"));
    assert!(feature_children.contains(&"TradeHistoryMaxLength"));

    let trader = trader_item_number(&doc, "131819");
    let trader_children: Vec<&str> = doc
        .child_elements(trader)
        .filter_map(|node| doc.name(node))
        .collect();
    assert_eq!(
        trader_children,
        vec![
            "TraderName",
            "TraderDesc",
            "TradeLevels",
            "TraderIcon",
            "TraderMoodImage"
        ],
        "TradeLevels is rebuilt in place, before the icon nodes"
    );
    let levels = doc.child(trader, "TradeLevels").unwrap();
    let level_items: Vec<NodeId> = doc.children_named(levels, "Item").collect();
    assert_eq!(level_items.len(), 4);
    let unlocks: Vec<String> = level_items
        .iter()
        .map(|item| doc.child_text(*item, "Unlock").unwrap().trim().to_owned())
        .collect();
    assert_eq!(unlocks, vec!["131849", "131850", "131851", "131852"]);

    // Level comments: Context, Amount, condition type in order; good names on
    // each trade. The missing Context for ActiveTradeContracts/ExportedGoodAmount
    // is omitted, and AlwaysTrue has neither Context nor Amount.
    let comments: Vec<Vec<String>> = level_items
        .iter()
        .map(|item| comments_of(&doc, *item))
        .collect();
    assert_eq!(
        comments[0],
        vec!["Context: Hop", "Amount: 2000", "ImportedGoodAmount"]
    );
    assert_eq!(comments[1], vec!["Amount: 35", "ActiveTradeContracts"]);
    assert_eq!(comments[2], vec!["Amount: 500", "ExportedGoodAmount"]);
    assert_eq!(comments[3], vec!["AlwaysTrue"]);

    // Group 131850 lost good 1010193 to 131851; group 131851 gained it and the
    // new 1010300 in grid order.
    let goods_of = |item: NodeId| -> Vec<(String, Option<String>)> {
        let trades = doc.child(item, "Trades").unwrap();
        doc.children_named(trades, "Item")
            .map(|trade| {
                (
                    doc.child_text(trade, "Good").unwrap().trim().to_owned(),
                    doc.child_text(trade, "Level")
                        .map(|level| level.trim().to_owned()),
                )
            })
            .collect()
    };
    assert_eq!(
        goods_of(level_items[0]),
        vec![
            ("1010195".to_owned(), None),
            ("1010199".to_owned(), Some("Epic".to_owned())),
            ("1010192".to_owned(), None),
            ("120008".to_owned(), None),
        ]
    );
    assert_eq!(
        goods_of(level_items[1]),
        vec![
            ("114370".to_owned(), None),
            ("120034".to_owned(), None),
            ("1010198".to_owned(), None),
            ("114357".to_owned(), None),
        ]
    );
    assert_eq!(
        goods_of(level_items[2]),
        vec![
            ("1010193".to_owned(), None),
            ("112694".to_owned(), None),
            ("1010194".to_owned(), Some("Uncommon".to_owned())),
            ("1010300".to_owned(), Some("Epic".to_owned())),
        ]
    );
    assert_eq!(
        goods_of(level_items[3]),
        vec![
            ("1010236".to_owned(), Some("Rare".to_owned())),
            ("112697".to_owned(), Some("Rare".to_owned())),
            ("114369".to_owned(), None),
        ],
        "Common omits <Level>"
    );
    // Comments use the shipped file's no-padding style: `<!--Text-->`.
    assert!(xml.contains("<!--Context: Hop-->"), "{xml}");
    assert!(xml.contains("<!--Amount: 2000-->"));
    assert!(xml.contains("<!--ImportedGoodAmount-->"));
    assert!(xml.contains("<!--Potatoes-->"));
    assert!(
        xml.contains("<!--1010300-->"),
        "unknown good name falls back to the GUID"
    );

    // Untouched trader records are still present and semantically intact.
    let second = trader_item_number(&doc, "131820");
    let second_levels = doc.child(second, "TradeLevels").unwrap();
    assert_eq!(doc.children_named(second_levels, "Item").count(), 2);
    assert!(xml.contains("<TraderName>131820</TraderName>"));
    assert!(xml.contains("<TraderName>131821</TraderName>"));
    assert!(xml.contains(
        "<TraderIcon>data/ui/2kimages/main/3dicons/trader_docklands/icon_missing.png</TraderIcon>"
    ));

    // Round-trip: reload and compare the persisted grid. Grouping by trigger
    // moves good 1010193 after the 131849/131850 groups; the reloaded order is
    // therefore A(4), B(4), C(4), D(3).
    controller.refresh().expect("refresh after save");
    controller.select_trader(first_trader(131819)).unwrap();
    let state = controller.state();
    assert_eq!(state.transfer_time_text, "15:30");
    assert_eq!(state.goods.len(), 15);
    let reloaded: Vec<(String, String, String)> = (0..15)
        .map(|slot| {
            (
                info(&state.goods, slot, GoodsField::Good),
                info(&state.goods, slot, GoodsField::Level),
                info(&state.goods, slot, GoodsField::Unlock),
            )
        })
        .collect();
    let expected: Vec<(&str, &str, &str)> = vec![
        ("1010195", "Common", "131849"),
        ("1010199", "Epic", "131849"),
        ("1010192", "Common", "131849"),
        ("120008", "Common", "131849"),
        ("114370", "Common", "131850"),
        ("120034", "Common", "131850"),
        ("1010198", "Common", "131850"),
        ("114357", "Common", "131850"),
        ("1010193", "Common", "131851"),
        ("112694", "Common", "131851"),
        ("1010194", "Uncommon", "131851"),
        ("1010300", "Epic", "131851"),
        ("1010236", "Rare", "131852"),
        ("112697", "Rare", "131852"),
        ("114369", "Common", "131852"),
    ];
    assert_eq!(
        reloaded,
        expected
            .into_iter()
            .map(|(good, level, unlock)| (good.to_owned(), level.to_owned(), unlock.to_owned()))
            .collect::<Vec<_>>()
    );
    // Saving the reloaded grid again is stable (same group order, no duplicates).
    let second_save = controller.save_trade_trader().unwrap();
    assert_eq!(second_save.groups, 4);
    assert_eq!(second_save.goods, 15);
    let after = parse_file(&path);
    let trader = trader_item_number(&after, "131819");
    assert_eq!(
        after
            .children_named(after.child(trader, "TradeLevels").unwrap(), "Item")
            .count(),
        4
    );
}

#[test]
fn save_trade_trader_deduplicates_repeated_triggers_and_uses_default_for_missing_trigger() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    controller.select_trader(first_trader(131820)).unwrap();
    {
        let state = controller.state_mut();
        // Three goods: 131829, 131830, 131829 (interleaved repeated trigger),
        // plus an unknown trigger in a fourth slot.
        state.transfer_time_text = "2:00".to_owned();
        state.goods.slots[1].as_mut().unwrap().unlock = first_trader(131829);
        state.goods.slots[2].as_mut().unwrap().unlock = first_trader(131829);
        state.goods.slots[3] = Some(GoodsEntry {
            good: first_trader(1_010_400),
            level: TradeLevel::Uncommon,
            unlock: first_trader(140_000_999),
        });
    }
    let save = controller.save_trade_trader().expect("save");
    assert_eq!(save.groups, 2, "repeated 131829 collapses to one group");
    assert_eq!(save.goods, 4);
    assert_eq!(save.warnings.len(), 1, "warnings: {:?}", save.warnings);
    assert!(save.warnings[0].contains("140000999"));

    let path = fixture.workspace_file(TRADE_CONTRACT_FILE);
    let doc = parse_file(&path);
    let trader = trader_item_number(&doc, "131820");
    let levels = doc.child(trader, "TradeLevels").unwrap();
    let items: Vec<NodeId> = doc.children_named(levels, "Item").collect();
    assert_eq!(items.len(), 2);
    assert_eq!(doc.child_text(items[0], "Unlock").unwrap().trim(), "131829");
    assert_eq!(
        doc.child_text(items[1], "Unlock").unwrap().trim(),
        "140000999"
    );
    assert_eq!(
        comments_of(&doc, items[1]),
        vec!["AlwaysTrue"],
        "missing trigger file falls back to AlwaysTrue comments"
    );
    let first_trades = doc.child(items[0], "Trades").unwrap();
    let goods: Vec<String> = doc
        .children_named(first_trades, "Item")
        .map(|trade| doc.child_text(trade, "Good").unwrap().trim().to_owned())
        .collect();
    assert_eq!(goods, vec!["1010200", "1010216", "1010213"]);
    // The saved data flag: wait time 2:00 = 120000 ms.
    let feature = doc
        .descendants_named(doc.root_element().unwrap(), "TradeContractFeature")
        .next()
        .unwrap();
    assert_eq!(
        doc.child_text(feature, "TraderTransferTime")
            .unwrap()
            .trim(),
        "120000"
    );
}

#[test]
fn save_trade_trader_rejects_defects_before_writing() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    controller.select_trader(first_trader(131819)).unwrap();
    let path = fixture.workspace_file(TRADE_CONTRACT_FILE);
    let before = fs::read(&path).unwrap();

    // Good without an unlock trigger (legacy dropped it silently).
    controller.select_trader(first_trader(131819)).unwrap();
    controller.state_mut().goods.slots[5]
        .as_mut()
        .unwrap()
        .unlock = Guid::new(0);
    assert!(matches!(
        controller.save_trade_trader(),
        Err(DocklandsError::UnassignedGood { slot: 5, .. })
    ));
    assert_eq!(fs::read(&path).unwrap(), before);

    // Valid explicit GUID equal to the current trader succeeds.
    controller.select_trader(first_trader(131819)).unwrap();
    let saved = controller
        .save_trade_trader()
        .expect("explicit current GUID");
    assert_eq!(saved.trader, first_trader(131819));
    assert!(fs::read(&path).unwrap() != before);
}

#[test]
fn select_trader_reports_duplicate_goods_overflow_and_malformed_levels() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    let path = fixture.workspace_file(TRADE_CONTRACT_FILE);
    let original = read_text(&path);
    let empty_third = "<TradeLevels />";
    assert!(original.contains(empty_third));

    // The same good may appear twice, for example at two levels.
    let duplicate = r#"<TradeLevels>
                <Item>
                  <Unlock>131849</Unlock>
                  <Trades>
                    <Item><Good>1010195</Good></Item>
                    <Item><Good>1010195</Good></Item>
                  </Trades>
                </Item>
              </TradeLevels>"#;
    write_text(&path, &original.replace(empty_third, duplicate));
    controller.refresh().unwrap();
    controller.select_trader(first_trader(131821)).unwrap();
    assert_eq!(controller.state().goods.len(), 2);

    // 21 goods overflow the fixed 20-slot grid; legacy silently dropped #21.
    let mut overflow = String::from("<TradeLevels><Item><Unlock>131849</Unlock><Trades>");
    for index in 0..21 {
        overflow.push_str(&format!("<Item><Good>{}</Good></Item>", 2_000_000 + index));
    }
    overflow.push_str("</Trades></Item></TradeLevels>");
    write_text(&path, &original.replace(empty_third, &overflow));
    controller.refresh().unwrap();
    assert!(matches!(
        controller.select_trader(first_trader(131821)),
        Err(DocklandsError::GoodsOverflow {
            count: 21,
            max: 20,
            ..
        })
    ));

    // Missing Unlock used to reuse the previous trigger GUID.
    let missing_unlock = r#"<TradeLevels>
                <Item>
                  <Trades>
                    <Item><Good>1010195</Good></Item>
                  </Trades>
                </Item>
              </TradeLevels>"#;
    write_text(&path, &original.replace(empty_third, missing_unlock));
    controller.refresh().unwrap();
    assert!(matches!(
        controller.select_trader(first_trader(131821)),
        Err(DocklandsError::InvalidData { .. })
    ));

    // Restore and confirm the healthy trader still loads.
    write_text(&path, &original);
    controller.refresh().unwrap();
    let selection = controller.select_trader(first_trader(131821)).unwrap();
    assert_eq!(selection.goods_count, 0);
}

#[test]
fn refresh_does_not_truncate_trader_list_on_missing_desc_or_bad_row() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    let path = fixture.workspace_file(TRADE_CONTRACT_FILE);
    let original = read_text(&path);
    // Remove the second trader's <TraderDesc> and give the third trader a
    // non-numeric TraderName: legacy `ExitLoop` would hide everything from the
    // second trader onward.
    let changed = original
        .replace("<TraderDesc>131831</TraderDesc>", "")
        .replace(
            "<TraderName>131821</TraderName>",
            "<TraderName>bogus</TraderName>",
        );
    assert_ne!(changed, original);
    write_text(&path, &changed);
    let summary = controller.refresh().unwrap();
    assert_eq!(summary.trader_count, 2, "valid traders are not hidden");
    let state = controller.state();
    assert_eq!(state.traders[1].guid, first_trader(131820));
    assert_eq!(state.traders[1].desc, "");
    assert!(
        state
            .warnings
            .iter()
            .any(|warning| warning.contains("TraderDesc"))
    );
    assert!(
        state
            .warnings
            .iter()
            .any(|warning| warning.contains("bogus"))
    );
    assert_eq!(
        controller
            .select_trader(first_trader(131820))
            .unwrap()
            .goods_count,
        3
    );
    // Restore the original file.
    write_text(&path, &original);
}
