use super::*;

// ---------------------------------------------------------------------------
// NEWMENUWRITEFILE / NEWPRODCHAINWRITEFILE round-trips
// ---------------------------------------------------------------------------

#[test]
fn new_menu_write_file_and_insert_roundtrip() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    let icon_path = layout
        .modgraphics_dir()
        .join("data/modgraphics/icons/icon_test.png");
    write_file(&icon_path, "png-bytes");
    let mut icons = IconTable::new();
    icons.insert("1400000001", icon_path.to_string_lossy().into_owned());
    let items: Vec<String> = ["1", "2"].into_iter().map(String::from).collect();
    let write = NewMenuWrite {
        id: "1400000001",
        name: "My Menu 1.0",
        insert_menu: Some("112790"),
        position_id: "500",
        fallback_position: 3,
        insert_mode: InsertMode::After,
        items: &items,
    };
    let report = new_menu_write_file(&layout, &write, &icons).unwrap();
    assert_eq!(report.clean_name, "my_menu_1_0");
    assert!(report.per_asset_file.exists());
    assert!(report.aggregate_file.exists());
    assert!(report.t_all_file.exists());
    assert!(report.icon_copied);
    assert!(report.t_all_written);
    assert_eq!(report.language_files, 13);
    assert_eq!(report.stale_modops_removed, 0);
    assert_modops_valid(&report.per_asset_file);
    assert_modops_valid(&report.aggregate_file);
    assert_modops_valid(&report.t_all_file);
    assert_eq!(
        report.per_asset_file.file_name().unwrap().to_string_lossy(),
        "1400000001 [my_menu_1_0_MOD].xml"
    );
    let per_doc = parse_file(&report.per_asset_file);
    assert_eq!(modops(&per_doc).len(), 2);
    let agg_doc = parse_file(&report.aggregate_file);
    assert_eq!(modops(&agg_doc).len(), 2);
    assert_eq!(menu_items(&agg_doc, "1400000001"), ["1", "2"]);
    assert!(is_custom_menu(&layout, "1400000001").unwrap());
    let listing = custom_assets(&layout, CustomAssetKind::Menu).unwrap();
    assert_eq!(listing.len(), 1);
    assert!(listing[0].used);
    let icon_dest = layout
        .custom_mod_dir(CustomAssetKind::Menu)
        .join("data/modgraphics/icons/icon_test.png");
    assert!(icon_dest.exists());

    // The wrapper copied to _tAll can be loaded back through NEWMENUBTN_LOAD.
    let assets = AssetFiles::single(layout.t_all_dir());
    let mut slots = vec![String::new(); 4];
    let loaded = new_menu_btn_load(&assets, "1400000001", &mut slots).unwrap();
    assert!(loaded.loaded_guid.is_some());
    assert_eq!(slots, ["1", "2", "", ""]);
    assert_eq!(
        loaded.icon_filename.as_deref(),
        Some("data/modgraphics/icons/icon_test.png")
    );

    // Save without insertion: old asset definition replaced, old insertion
    // remains (the original leaves cleanup to BTINSERT/UNHOOKMENU).
    let write2 = NewMenuWrite {
        insert_menu: None,
        items: &items[..1],
        ..write.clone()
    };
    let report2 = new_menu_write_file(&layout, &write2, &icons).unwrap();
    assert_eq!(report2.stale_modops_removed, 1);
    let agg_doc = parse_file(&report2.aggregate_file);
    assert_eq!(modops(&agg_doc).len(), 2);
    assert!(
        !host_menus(&report2.aggregate_file, "1400000001")
            .unwrap()
            .is_empty()
    );

    // BTINSERT flow: unhook old insertion, then write a new insertion.
    let write3 = NewMenuWrite {
        insert_mode: InsertMode::Before,
        ..write.clone()
    };
    unhook_menu(
        &layout.custom_assets_path(CustomAssetKind::Menu),
        "1400000001",
        None,
    )
    .unwrap();
    let report3 = new_menu_write_file(&layout, &write3, &icons).unwrap();
    let agg_doc = parse_file(&report3.aggregate_file);
    assert_eq!(modops(&agg_doc).len(), 2);
    let insertion: Vec<_> = modops(&agg_doc)
        .into_iter()
        .filter(|modop| agg_doc.attr(*modop, "Type").as_deref() == Some("addPrevSibling"))
        .collect();
    assert_eq!(insertion.len(), 1);
    assert_eq!(
        text_of(&agg_doc, insertion[0], &["Item", "Building"]).as_deref(),
        Some("1400000001")
    );
    // Exactly one language entry per language file after repeated writes.
    let english = layout
        .custom_text_dir(CustomAssetKind::Menu)
        .join("texts_english.xml");
    let text_doc = parse_file(&english);
    let text_entries = text_doc
        .descendants_named(text_doc.root(), "Text")
        .filter(|node| text_of(&text_doc, *node, &["GUID"]).as_deref() == Some("1400000001"))
        .count();
    assert_eq!(text_entries, 1);
    let _ = read_file;
}

#[test]
fn new_prodchain_write_file_merges_triggers_and_replaces_old_entries() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    let icon_path = layout
        .modgraphics_dir()
        .join("data/modgraphics/icons/icon_chain.png");
    write_file(&icon_path, "png");
    let mut icons = IconTable::new();
    icons.insert("1400000010", icon_path.to_string_lossy().into_owned());
    let mut slots = TierSlots::new(ChainMode::Binary);
    slots.tier0 = "500".to_owned();
    slots.tier1[0] = "10".to_owned();
    slots.tier2[0] = "20".to_owned();
    slots.tier3[0] = "30".to_owned();

    let aggregate = layout.custom_assets_path(CustomAssetKind::Chain);
    write_file(
        &aggregate,
        r#"<ModOps>
  <ModOp Type="addnextsibling" GUID="112790"><Asset><Template>ProductionChain</Template><Values><Standard><GUID>1400000010</GUID><Name>Old Chain</Name></Standard><ProductionChain><Building>400</Building></ProductionChain></Values></Asset></ModOp>
  <ModOp Type="addnextsibling" GUID="130248"><Asset><Template>Trigger</Template><Values><Standard><GUID>1400000099</GUID></Standard><Trigger><TriggerActions><Item><TriggerAction><Values><ActionUnlockAsset><UnhideAssets><Item><Asset>1400000010</Asset></Item></UnhideAssets></ActionUnlockAsset></Values></TriggerAction></Item></TriggerActions></Trigger></Values></Asset></ModOp>
  <ModOp Type="addnextsibling" GUID="112790"><Asset><Template>ProductionChain</Template><Values><Standard><GUID>1400000011</GUID><Name>Other Chain</Name></Standard><ProductionChain><Building>700</Building></ProductionChain></Values></Asset></ModOp>
</ModOps>"#,
    );
    let triggers = r#"<ModOps><ModOp Type="addnextsibling" GUID="130248"><Asset><Template>ConditionEvent</Template><Values><Standard><GUID>1400000098</GUID></Standard></Values></Asset></ModOp></ModOps>"#;
    let write = NewProdChainWrite {
        id: "1400000010",
        name: "My Chain 1.0",
        insert_menu: Some("112790"),
        position_id: "777",
        fallback_position: 2,
        insert_mode: InsertMode::Before,
        slots: &slots,
        triggers_xml: Some(triggers),
    };
    let report = new_prodchain_write_file(&layout, &write, &icons).unwrap();
    assert_eq!(report.clean_name, "my_chain_1_0");
    assert_eq!(report.asset_modops_removed, 1);
    assert_eq!(report.trigger_modops_removed, 1);
    assert_eq!(report.trigger_modops_merged, 1);
    assert_eq!(report.language_files, 13);
    assert!(report.icon_copied);
    assert!(report.t_all_written);
    assert_modops_valid(&report.per_asset_file);
    assert_modops_valid(&report.aggregate_file);
    assert_modops_valid(&report.t_all_file);
    assert_eq!(
        report.aggregate_file.file_name().unwrap().to_string_lossy(),
        "assets.xml"
    );

    // Per-asset wrapper: asset + insertion, no trigger ModOps.
    let per_doc = parse_file(&report.per_asset_file);
    assert_eq!(modops(&per_doc).len(), 2);
    assert_eq!(std_guids(&per_doc), vec!["1400000010"]);
    assert!(
        per_doc
            .descendants_named(per_doc.root(), "Template")
            .all(|template| per_doc.text_content(template).as_deref() != Some("ConditionEvent"))
    );

    // Aggregate: new chain asset + insertion + untouched chain + merged trigger.
    let agg_doc = parse_file(&report.aggregate_file);
    assert_eq!(modops(&agg_doc).len(), 4);
    let guids = std_guids(&agg_doc);
    assert!(guids.contains(&"1400000010".to_owned()));
    assert!(guids.contains(&"1400000011".to_owned()));
    assert!(guids.contains(&"1400000098".to_owned()));
    assert!(!guids.contains(&"1400000099".to_owned()));
    let new_op = modops(&agg_doc)
        .into_iter()
        .find(|modop| {
            text_of(&agg_doc, *modop, &["Asset", "Values", "Standard", "GUID"]).as_deref()
                == Some("1400000010")
        })
        .unwrap();
    assert_eq!(
        text_of(
            &agg_doc,
            new_op,
            &["Asset", "Values", "ProductionChain", "Building"]
        )
        .as_deref(),
        Some("500")
    );
    assert_eq!(
        text_of(&agg_doc, new_op, &["Asset", "Values", "Standard", "Name"]).as_deref(),
        Some("my_chain_1_0")
    );
    assert_eq!(
        text_of(
            &agg_doc,
            new_op,
            &["Asset", "Values", "Text", "LocaText", "English", "Text"]
        )
        .as_deref(),
        Some("my_chain_1_0")
    );
    let listing = custom_assets(&layout, CustomAssetKind::Chain).unwrap();
    assert_eq!(listing.len(), 2);
    let mine = listing
        .iter()
        .find(|entry| entry.guid == "1400000010")
        .unwrap();
    assert!(mine.used);
    let other = listing
        .iter()
        .find(|entry| entry.guid == "1400000011")
        .unwrap();
    assert!(!other.used);

    // BTINSERT for chains: unhook the old insertion, then write addNextSibling.
    let write2 = NewProdChainWrite {
        insert_mode: InsertMode::After,
        triggers_xml: None,
        ..write.clone()
    };
    unhook_menu(
        &layout.custom_assets_path(CustomAssetKind::Chain),
        "1400000010",
        None,
    )
    .unwrap();
    let report2 = new_prodchain_write_file(&layout, &write2, &icons).unwrap();
    assert_eq!(report2.asset_modops_removed, 1);
    let agg_doc = parse_file(&report2.aggregate_file);
    let insertions: Vec<_> = modops(&agg_doc)
        .into_iter()
        .filter(|modop| agg_doc.attr(*modop, "Path").is_some())
        .collect();
    assert_eq!(insertions.len(), 1);
    assert_eq!(
        agg_doc.attr(insertions[0], "Type").as_deref(),
        Some("addNextSibling")
    );
    assert_eq!(
        text_of(&agg_doc, insertions[0], &["Item", "Building"]).as_deref(),
        Some("1400000010")
    );
    assert_modops_valid(&report2.aggregate_file);
}
