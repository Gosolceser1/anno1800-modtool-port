use super::*;

// ---------------------------------------------------------------------------
// Menu preview composition, editor state and the standalone pager
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// ModOp builders for new menus and chains
// ---------------------------------------------------------------------------

#[test]
fn append_new_menu_xml_part_builds_legacy_structure() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    let mut doc = parse_text("<ModOps></ModOps>");
    let items: Vec<String> = ["10", "20", ""].into_iter().map(String::from).collect();
    let icon_raw = layout
        .modgraphics_dir()
        .join("data/icons/icon.png")
        .to_string_lossy()
        .into_owned();
    let part = NewMenuPart {
        id: "1400000001",
        name: "Test Menu 1.0",
        icon_raw: Some(&icon_raw),
        insert_menu: Some("112790"),
        position_id: "500",
        fallback_position: 4,
        insert_mode: InsertMode::After,
        items: &items,
    };
    let language_files = append_new_menu_xml_part(&layout, &mut doc, &part).unwrap();
    assert_eq!(language_files, 11);
    let ops = modops(&doc);
    assert_eq!(ops.len(), 2);
    let asset_op = ops[0];
    assert_eq!(
        doc.attr(asset_op, "Type").as_deref(),
        Some("addnextsibling")
    );
    assert_eq!(doc.attr(asset_op, "GUID").as_deref(), Some("112790"));
    assert_eq!(
        text_of(&doc, asset_op, &["Asset", "Template"]).as_deref(),
        Some("ConstructionCategory")
    );
    assert_eq!(
        text_of(&doc, asset_op, &["Asset", "Values", "Standard", "GUID"]).as_deref(),
        Some("1400000001")
    );
    assert_eq!(
        text_of(&doc, asset_op, &["Asset", "Values", "Standard", "Name"]).as_deref(),
        Some("test_menu_1_0")
    );
    assert_eq!(
        text_of(
            &doc,
            asset_op,
            &["Asset", "Values", "Standard", "IconFilename"]
        )
        .as_deref(),
        Some("data/icons/icon.png")
    );
    assert_eq!(
        text_of(
            &doc,
            asset_op,
            &["Asset", "Values", "Text", "LocaText", "English", "Text"]
        )
        .as_deref(),
        Some("test_menu_1_0")
    );
    assert_eq!(
        text_of(&doc, asset_op, &["Asset", "Values", "Text", "LineID"]).as_deref(),
        Some("45755")
    );
    assert_eq!(menu_items(&doc, "1400000001"), ["10", "20"]);

    let insert_op = ops[1];
    assert_eq!(
        doc.attr(insert_op, "Type").as_deref(),
        Some("addNextSibling")
    );
    assert_eq!(doc.attr(insert_op, "GUID").as_deref(), Some("112790"));
    let expected_path = r#"/Values/ConstructionCategory/BuildingList/Item[Building=500 or (position()=4 and (not(../Item[Building='500'])))]"#;
    assert_eq!(doc.attr(insert_op, "Path").as_deref(), Some(expected_path));
    assert_eq!(
        text_of(&doc, insert_op, &["Item", "Building"]).as_deref(),
        Some("1400000001")
    );

    // Base-game GUID: Replace "/" form, no insertion ModOp, no language files.
    let base_part = NewMenuPart {
        id: "112790",
        name: "Base Menu",
        icon_raw: None,
        insert_menu: None,
        position_id: "0",
        fallback_position: 0,
        insert_mode: InsertMode::After,
        items: &[],
    };
    let before = modops(&doc).len();
    let touched = append_new_menu_xml_part(&layout, &mut doc, &base_part).unwrap();
    assert_eq!(touched, 0);
    let base_op = modops(&doc)[before];
    assert_eq!(doc.attr(base_op, "Type").as_deref(), Some("replace"));
    assert_eq!(doc.attr(base_op, "GUID").as_deref(), Some("112790"));
    assert_eq!(doc.attr(base_op, "Path").as_deref(), Some("/"));
    assert!(menu_items(&doc, "112790").is_empty());

    // The mod-GUID call created every language file with the add/TextExport op.
    let english = layout
        .custom_text_dir(CustomAssetKind::Menu)
        .join("texts_english.xml");
    let text_doc = parse_file(&english);
    let text_ops = modops(&text_doc);
    assert_eq!(text_ops.len(), 1);
    assert_eq!(text_doc.attr(text_ops[0], "Type").as_deref(), Some("add"));
    assert_eq!(
        text_doc.attr(text_ops[0], "Path").as_deref(),
        Some("/TextExport/Texts")
    );
    assert_eq!(
        text_of(&text_doc, text_ops[0], &["Text", "GUID"]).as_deref(),
        Some("1400000001")
    );
    assert_eq!(
        text_of(&text_doc, text_ops[0], &["Text", "Text"]).as_deref(),
        Some("Test Menu 1.0")
    );
}

#[test]
fn append_new_prodchain_xml_part_maps_binary_and_ternary_slots() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    let mut slots = TierSlots::new(ChainMode::Binary);
    slots.tier0 = "500".to_owned();
    slots.tier1[0] = "10".to_owned();
    slots.tier1[1] = "11".to_owned();
    slots.tier2[0] = "20".to_owned();
    slots.tier2[1] = "21".to_owned();
    slots.tier2[2] = "22".to_owned();
    slots.tier3[0] = "30".to_owned();
    slots.tier3[1] = "31".to_owned();
    slots.tier3[2] = "32".to_owned();
    slots.tier3[4] = "34".to_owned();
    let mut doc = parse_text("<ModOps></ModOps>");
    let icon = layout
        .modgraphics_dir()
        .join("x.png")
        .to_string_lossy()
        .into_owned();
    let part = NewProdChainPart {
        id: "1400000010",
        name: "Tier Chain",
        icon_raw: Some(&icon),
        insert_menu: Some("112790"),
        position_id: "777",
        fallback_position: 2,
        insert_mode: InsertMode::Replace,
        slots: &slots,
    };
    let language_files = append_new_prodchain_xml_part(&layout, &mut doc, &part).unwrap();
    assert_eq!(language_files, 11);
    let ops = modops(&doc);
    assert_eq!(ops.len(), 2);
    let op = ops[0];
    assert_eq!(doc.attr(op, "Type").as_deref(), Some("addnextsibling"));
    assert_eq!(doc.attr(op, "GUID").as_deref(), Some("112790"));
    assert_eq!(
        text_of(&doc, op, &["Asset", "Template"]).as_deref(),
        Some("ProductionChain")
    );
    assert_eq!(
        text_of(&doc, op, &["Asset", "Values", "Standard", "Name"]).as_deref(),
        Some("tier_chain")
    );
    assert_eq!(
        text_of(&doc, op, &["Asset", "Values", "Standard", "IconFilename"]).as_deref(),
        Some("x.png")
    );
    let chain = doc
        .find_path(op, &["Asset", "Values", "ProductionChain"])
        .unwrap();
    let child_names: Vec<String> = doc
        .children(chain)
        .filter(|child| doc.name(*child).is_some())
        .map(|child| doc.name(child).unwrap().to_owned())
        .collect();
    assert_eq!(child_names, ["Tier1", "Building"]);
    assert_eq!(text_of(&doc, chain, &["Building"]).as_deref(), Some("500"));
    let tier1 = doc.find_path(chain, &["Tier1"]).unwrap();
    let t1_items = child_elements(&doc, tier1, "Item");
    assert_eq!(t1_items.len(), 2);
    assert_eq!(
        text_of(&doc, t1_items[0], &["Building"]).as_deref(),
        Some("10")
    );
    assert_eq!(
        text_of(&doc, t1_items[1], &["Building"]).as_deref(),
        Some("11")
    );
    let t2_first = child_elements(&doc, t1_items[0], "Tier2");
    assert_eq!(t2_first.len(), 1);
    let t2_items = child_elements(&doc, t2_first[0], "Item");
    assert_eq!(t2_items.len(), 2);
    assert_eq!(
        text_of(&doc, t2_items[0], &["Building"]).as_deref(),
        Some("20")
    );
    assert_eq!(
        text_of(&doc, t2_items[1], &["Building"]).as_deref(),
        Some("21")
    );
    let t3_first = child_elements(&doc, t2_items[0], "Tier3");
    assert_eq!(t3_first.len(), 1);
    let t3_items = child_elements(&doc, t3_first[0], "Item");
    assert_eq!(t3_items.len(), 2);
    assert_eq!(
        text_of(&doc, t3_items[0], &["Building"]).as_deref(),
        Some("30")
    );
    assert_eq!(
        text_of(&doc, t3_items[1], &["Building"]).as_deref(),
        Some("31")
    );
    let t3_second = child_elements(&doc, t2_items[1], "Tier3");
    assert_eq!(t3_second.len(), 1);
    assert_eq!(
        text_of(&doc, t3_second[0], &["Item", "Building"]).as_deref(),
        Some("32")
    );
    let t2_second = child_elements(&doc, t1_items[1], "Tier2");
    assert_eq!(t2_second.len(), 1);
    let t2_second_items = child_elements(&doc, t2_second[0], "Item");
    assert_eq!(t2_second_items.len(), 1);
    assert_eq!(
        text_of(&doc, t2_second_items[0], &["Building"]).as_deref(),
        Some("22")
    );
    let t3_second_branch = child_elements(&doc, t2_second_items[0], "Tier3");
    assert_eq!(t3_second_branch.len(), 1);
    assert_eq!(
        text_of(&doc, t3_second_branch[0], &["Item", "Building"]).as_deref(),
        Some("34")
    );
    assert_eq!(
        text_of(
            &doc,
            op,
            &["Asset", "Values", "Text", "LocaText", "English", "Text"]
        )
        .as_deref(),
        Some("tier_chain")
    );
    assert_eq!(
        text_of(&doc, op, &["Asset", "Values", "Text", "LineID"]).as_deref(),
        Some("14911")
    );
    let insert_op = ops[1];
    assert_eq!(doc.attr(insert_op, "Type").as_deref(), Some("Replace"));
    assert_eq!(doc.attr(insert_op, "GUID").as_deref(), Some("112790"));
    let expected_path = r#"/Values/ConstructionCategory/BuildingList/Item[Building=777 or (position()=2 and (not(../Item[Building='777'])))]"#;
    assert_eq!(doc.attr(insert_op, "Path").as_deref(), Some(expected_path));
    assert_eq!(
        text_of(&doc, insert_op, &["Item", "Building"]).as_deref(),
        Some("1400000010")
    );

    // Ternary chain: three Tier1 items, no Tier3, no insertion ModOp.
    let mut ternary = TierSlots::new(ChainMode::Ternary);
    ternary.tier0 = "600".to_owned();
    ternary.tier1[0] = "1".to_owned();
    ternary.tier1[1] = "2".to_owned();
    ternary.tier1[2] = "3".to_owned();
    ternary.tier2[3] = "202".to_owned();
    let mut doc = parse_text("<ModOps></ModOps>");
    let part = NewProdChainPart {
        id: "1400000011",
        name: "Ternary Chain",
        icon_raw: None,
        insert_menu: None,
        position_id: "0",
        fallback_position: 0,
        insert_mode: InsertMode::After,
        slots: &ternary,
    };
    append_new_prodchain_xml_part(&layout, &mut doc, &part).unwrap();
    let ops = modops(&doc);
    assert_eq!(ops.len(), 1);
    let chain = doc
        .find_path(ops[0], &["Asset", "Values", "ProductionChain"])
        .unwrap();
    let tier1 = doc.find_path(chain, &["Tier1"]).unwrap();
    let t1_items = child_elements(&doc, tier1, "Item");
    assert_eq!(t1_items.len(), 3);
    assert_eq!(
        text_of(&doc, t1_items[2], &["Building"]).as_deref(),
        Some("3")
    );
    // "202" is in to the second Tier1 item's second Tier2 slot.
    let second = child_elements(&doc, t1_items[1], "Tier2");
    assert_eq!(second.len(), 1);
    assert_eq!(
        text_of(&doc, second[0], &["Item", "Building"]).as_deref(),
        Some("202")
    );
    assert!(child_elements(&doc, t1_items[2], "Tier2").is_empty());
    assert!(doc.descendants_named(chain, "Tier3").next().is_none());
    assert_eq!(
        text_of(&doc, ops[0], &["Asset", "Values", "Text", "LineID"]).as_deref(),
        Some("14911")
    );
    // Language files were already created by the first call.
    let updated = modtool_features::buildmenu::add_gui_text(
        &layout,
        CustomAssetKind::Chain,
        "1400000011",
        "Ternary Chain",
    )
    .unwrap();
    assert_eq!(updated, 11);
}

#[test]
fn a_text_file_the_game_cannot_show_is_kept_in_step_where_it_exists() {
    // The custom menus of an earlier build hold `texts_brazilian.xml`. No new
    // one is made; an existing one gets and loses its entries with the others.
    let temp = tempfile::tempdir().unwrap();
    let layout = temp_layout(&temp);
    let kind = CustomAssetKind::Menu;
    let add = modtool_features::buildmenu::add_gui_text;
    let remove = modtool_features::buildmenu::remove_gui_text;

    assert_eq!(add(&layout, kind, "1400000021", "One").unwrap(), 11);
    let dir = layout.custom_text_dir(kind);
    assert!(!dir.join("texts_brazilian.xml").exists());
    fs::copy(
        dir.join("texts_english.xml"),
        dir.join("texts_brazilian.xml"),
    )
    .unwrap();

    assert_eq!(add(&layout, kind, "1400000022", "Two").unwrap(), 12);
    let old = read_file(&dir.join("texts_brazilian.xml"));
    assert!(old.contains("<GUID>1400000021</GUID>") && old.contains("<GUID>1400000022</GUID>"));
    assert!(!dir.join("texts_portuguese.xml").exists());

    assert_eq!(remove(&layout, kind, "1400000021").unwrap(), 12);
    let old = read_file(&dir.join("texts_brazilian.xml"));
    assert!(!old.contains("1400000021") && old.contains("<GUID>1400000022</GUID>"));
}
