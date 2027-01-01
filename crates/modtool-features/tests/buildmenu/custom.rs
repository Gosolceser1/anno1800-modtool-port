use super::*;

// ---------------------------------------------------------------------------
// Custom-menu store operations
// ---------------------------------------------------------------------------

fn menu_aggregate_fixture() -> String {
    r#"<ModOps>
  <ModOp Type="addnextsibling" GUID="112790">
    <Asset>
      <Template>ConstructionCategory</Template>
      <Values><Standard><GUID>1400000001</GUID><Name>Custom Menu</Name></Standard>
        <ConstructionCategory><BuildingList><Item><Building>10</Building></Item></BuildingList></ConstructionCategory>
      </Values>
    </Asset>
  </ModOp>
  <ModOp Type="addPrevSibling" GUID="112790" Path="/Values/ConstructionCategory/BuildingList/Item[Building=2 or (position()=2 and (not(../Item[Building='2'])))]">
    <Item><Building>1400000001</Building></Item>
  </ModOp>
  <ModOp Type="addNextSibling" GUID="112790" Path="/Values/ConstructionCategory/BuildingList/Item[Building=2 or (position()=2 and (not(../Item[Building='2'])))]">
    <Item><Building>1400000001</Building></Item>
  </ModOp>
  <ModOp Type="addPrevSibling" GUID="112791" Path="/Values/ConstructionCategory/BuildingList/Item[Building=2 or (position()=2 and (not(../Item[Building='2'])))]">
    <Item><Building>1400000001</Building></Item>
  </ModOp>
</ModOps>
"#
    .to_owned()
}

#[test]
fn custom_menu_usage_unhook_and_delete() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    let menu_path = layout.custom_assets_path(CustomAssetKind::Menu);
    let chain_path = layout.custom_assets_path(CustomAssetKind::Chain);
    write_file(&menu_path, &menu_aggregate_fixture());
    write_file(&chain_path, base_menu_xml());

    assert!(is_custom_menu(&layout, "1400000001").unwrap());
    assert!(!is_custom_menu(&layout, "1400000099").unwrap());
    assert!(!host_menus(&menu_path, "1400000001").unwrap().is_empty());
    assert!(host_menus(&menu_path, "1400000099").unwrap().is_empty());

    // Host-scoped unhook removes both insertion rows for 112790, not 112791.
    let report = unhook_menu(&menu_path, "1400000001", Some("112790")).unwrap();
    assert_eq!(report.removed, 2);
    assert!(report.changed);
    assert!(!host_menus(&menu_path, "1400000001").unwrap().is_empty());
    let doc = parse_file(&menu_path);
    assert_eq!(modops(&doc).len(), 2);
    // Global unhook removes the remaining insertion; the asset definition stays.
    let report = unhook_menu(&menu_path, "1400000001", None).unwrap();
    assert_eq!(report.removed, 1);
    assert!(host_menus(&menu_path, "1400000001").unwrap().is_empty());
    assert!(is_custom_menu(&layout, "1400000001").unwrap());
    assert_eq!(std_guids(&parse_file(&menu_path)), vec!["1400000001"]);
    let again = unhook_menu(&menu_path, "1400000001", None).unwrap();
    assert_eq!(again.removed, 0);
    assert!(!again.changed);

    // DELCUSTOMMENU: removes host items from both aggregates and cleans empty
    // ModOps; the asset definition of the custom menu/chain stays.
    let chain_fixture = r#"<ModOps>
  <ModOp Type="addnextsibling" GUID="112790">
    <Asset>
      <Template>ProductionChain</Template>
      <Values><Standard><GUID>1400000002</GUID><Name>Custom Chain</Name></Standard>
        <ProductionChain><Building>500</Building></ProductionChain>
      </Values>
    </Asset>
  </ModOp>
  <ModOp Type="addPrevSibling" GUID="112790" Path="/Values/ConstructionCategory/BuildingList/Item[Building=2 or (position()=2 and (not(../Item[Building='2'])))]">
    <Item><Building>1400000002</Building></Item>
  </ModOp>
  <ModOp Type="remove" GUID="112790" Path="/Values/ConstructionCategory/BuildingList/Item[Building='9']"/>
  <ModOp Type="addPrevSibling" GUID="112791" Path="/Values/ConstructionCategory/BuildingList/Item[Building=2 or (position()=2 and (not(../Item[Building='2'])))]">
    <Item><Building>1400000009</Building></Item>
  </ModOp>
</ModOps>
"#;
    write_file(&chain_path, chain_fixture);
    write_file(&menu_path, &menu_aggregate_fixture());
    let report = delete_custom_menu(&layout, "112790", "1400000002").unwrap();
    assert!(report.chains_updated);
    assert!(report.menus_updated);
    assert_eq!(report.items_removed, 1);
    // The insertion ModOp became empty after its only item was removed, in
    // addition to the already empty remove ModOp.
    assert_eq!(report.empty_modops_removed, 2);
    let chain_doc = parse_file(&chain_path);
    assert!(
        !chain_doc
            .descendants_named(chain_doc.root(), "Item")
            .any(|item| text_of(&chain_doc, item, &["Building"]).as_deref() == Some("1400000002"))
    );
    assert!(!modops(&chain_doc).iter().any(|modop| {
        chain_doc
            .attr(*modop, "Path")
            .is_some_and(|path| path.contains("Item[Building='9']"))
    }));
    assert!(is_custom_menu(&layout, "1400000002").unwrap());
    // Menu aggregate untouched (no item for 1400000002), still reports updated.
    let menu_doc = parse_file(&menu_path);
    assert_eq!(modops(&menu_doc).len(), 4);
}

#[test]
fn delete_custom_asset_removes_modops_and_gui_text() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    let touched = modtool_features::buildmenu::add_gui_text(
        &layout,
        CustomAssetKind::Menu,
        "1400000001",
        "Custom Menu",
    )
    .unwrap();
    assert_eq!(touched, 13);
    let english = layout
        .custom_text_dir(CustomAssetKind::Menu)
        .join("texts_english.xml");
    // The layout MSXML gives the file in the original.
    assert_eq!(
        std::fs::read_to_string(&english).unwrap(),
        "<?xml version=\"1.0\"?><ModOps>\r\n\
         <ModOp Type=\"add\" Path=\"/TextExport/Texts\">\r\n\
         <Text>\r\n<GUID>1400000001</GUID>\r\n<Text>Custom Menu</Text>\r\n</Text>\r\n\
         </ModOp>\r\n</ModOps>"
    );
    let doc = parse_file(&english);
    assert_eq!(std_guids(&doc), Vec::<String>::new());
    assert_eq!(
        text_of(
            &doc,
            doc.root_element().unwrap(),
            &["ModOp", "Text", "GUID"]
        )
        .as_deref(),
        Some("1400000001")
    );

    let aggregate = layout.custom_assets_path(CustomAssetKind::Menu);
    write_file(
        &aggregate,
        r#"<ModOps>
  <ModOp Type="addnextsibling" GUID="112790">
    <Asset><Template>ConstructionCategory</Template><Values><Standard><GUID>1400000001</GUID><Name>Custom Menu</Name></Standard>
      <ConstructionCategory><BuildingList><Item><Building>10</Building></Item></BuildingList></ConstructionCategory></Values></Asset>
  </ModOp>
  <ModOp Type="addPrevSibling" GUID="112790" Path="/Values/ConstructionCategory/BuildingList/Item[Building=2 or (position()=2 and (not(../Item[Building='2'])))]">
    <Item><Building>1400000001</Building></Item>
  </ModOp>
  <ModOp Type="addPrevSibling" GUID="112790" Path="/x"><Item><Asset>1400000001</Asset></Item></ModOp>
  <ModOp Type="addnextsibling" GUID="130248">
    <Asset><Template>Trigger</Template><Values><Standard><GUID>1400000099</GUID></Standard>
      <Trigger><TriggerActions><Item><TriggerAction><Values><ActionUnlockAsset><UnhideAssets>
        <Item><Asset>1400000001</Asset></Item>
      </UnhideAssets></ActionUnlockAsset></Values></TriggerAction></Item></TriggerActions></Trigger>
    </Values></Asset>
  </ModOp>
  <ModOp Type="addnextsibling" GUID="130248">
    <Asset><Template>Trigger</Template><Values><Standard><GUID>1400000098</GUID></Standard></Values></Asset>
  </ModOp>
</ModOps>"#,
    );
    let report = delete_custom_asset(&layout, CustomAssetKind::Menu, "1400000001").unwrap();
    assert_eq!(report.modops_removed, 4);
    assert_eq!(report.text_files_updated, 13);
    assert!(report.changed);
    let doc = parse_file(&aggregate);
    assert_eq!(modops(&doc).len(), 1);
    assert_eq!(
        text_of(
            &doc,
            doc.root_element().unwrap(),
            &["ModOp", "Asset", "Values", "Standard", "GUID"]
        )
        .as_deref(),
        Some("1400000098")
    );
    let english_doc = parse_file(&english);
    assert!(
        english_doc
            .descendants_named(english_doc.root(), "GUID")
            .all(|node| english_doc.text_content(node).as_deref() != Some("1400000001"))
    );

    // Empty ModOp cleanup works on its own as well.
    let mut doc = parse_text(
        "<ModOps><ModOp Type=\"remove\" GUID=\"1\" Path=\"/x\"/><ModOp Type=\"add\" Path=\"/y\"><Item/></ModOp></ModOps>",
    );
    assert_eq!(remove_empty_modops(&mut doc), 1);
    assert_eq!(modops(&doc).len(), 1);
}

#[test]
fn custom_mods_listing_pairs_assets_and_marks_usage() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    let menus = layout.custom_assets_path(CustomAssetKind::Menu);
    write_file(
        &menus,
        r#"<ModOps>
  <ModOp Type="addnextsibling" GUID="112790"><Asset><Template>ConstructionCategory</Template><Values><Standard><GUID>1400000001</GUID><Name>Alpha</Name></Standard></Values></Asset></ModOp>
  <ModOp Type="addnextsibling" GUID="112790"><Asset><Values><Standard><GUID>1400000002</GUID><Name>NoTemplate</Name></Standard></Values></Asset></ModOp>
  <ModOp Type="addnextsibling" GUID="112790"><Asset><Template>ProductionChain</Template><Values><Standard><GUID>1400000003</GUID><Name>Chain</Name></Standard></Values></Asset></ModOp>
  <ModOp Type="addPrevSibling" GUID="112790" Path="/x"><Item><Building>1400000001</Building></Item></ModOp>
</ModOps>"#,
    );
    let entry = |guid: &str, used| CustomAssetEntry {
        guid: guid.to_owned(),
        used,
    };
    let menus = custom_assets(&layout, CustomAssetKind::Menu).unwrap();
    assert_eq!(menus, [entry("1400000001", true)]);
    let chains = custom_assets(&layout, CustomAssetKind::Chain).unwrap();
    assert!(chains.is_empty(), "no file");

    let chains = layout.custom_assets_path(CustomAssetKind::Chain);
    write_file(
        &chains,
        r#"<ModOps>
  <ModOp Type="addnextsibling" GUID="112790"><Asset><Template>ProductionChain</Template><Values><Standard><GUID>1400000003</GUID><Name>Chain</Name></Standard></Values></Asset></ModOp>
  <ModOp Type="addPrevSibling" GUID="112790" Path="/x"><Item><Building>1400000003</Building></Item></ModOp>
</ModOps>"#,
    );
    let chains = custom_assets(&layout, CustomAssetKind::Chain).unwrap();
    assert_eq!(chains, [entry("1400000003", true)]);
}

#[test]
fn host_menus_splits_comma_separated_host_guids() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    let menu_path = layout.custom_assets_path(CustomAssetKind::Menu);
    write_file(
        &menu_path,
        r#"<ModOps>
  <ModOp Type="addPrevSibling" GUID="10,20" Path="/Values/ConstructionCategory/BuildingList">
    <Item><Building>999</Building></Item>
  </ModOp>
  <ModOp Type="addPrevSibling" GUID="20,30" Path="/Values/ConstructionCategory/BuildingList">
    <Item><Building>999</Building></Item>
  </ModOp>
</ModOps>"#,
    );
    assert_eq!(
        host_menus(&menu_path, "999").unwrap(),
        vec!["10".to_owned(), "20".to_owned(), "30".to_owned()]
    );
}

#[test]
fn unhook_menu_matches_host_guid_from_comma_list() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    let menu_path = layout.custom_assets_path(CustomAssetKind::Menu);
    write_file(
        &menu_path,
        r#"<ModOps>
  <ModOp Type="addPrevSibling" GUID="10,20" Path="/Values/ConstructionCategory/BuildingList">
    <Item><Building>999</Building></Item>
  </ModOp>
  <ModOp Type="addPrevSibling" GUID="30" Path="/Values/ConstructionCategory/BuildingList">
    <Item><Building>999</Building></Item>
  </ModOp>
</ModOps>"#,
    );
    let report = unhook_menu(&menu_path, "999", Some("20")).unwrap();
    assert_eq!(report.removed, 0);
    assert!(report.changed);
    let doc = parse_file(&menu_path);
    assert_eq!(modops(&doc).len(), 2);
    assert_eq!(doc.attr(modops(&doc)[0], "GUID").as_deref(), Some("10"));
    assert_eq!(doc.attr(modops(&doc)[1], "GUID").as_deref(), Some("30"));
    assert_eq!(
        host_menus(&menu_path, "999").unwrap(),
        vec!["10".to_owned(), "30".to_owned()]
    );
}

#[test]
fn unhook_menu_keeps_other_hosts_byte_for_byte_first_middle_last() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    let menu_path = layout.custom_assets_path(CustomAssetKind::Menu);
    let xml = "<ModOps>\r\n  <ModOp Type=\"addPrevSibling\" GUID=\"20,10\" Path=\"/Values/ConstructionCategory/BuildingList\">\r\n    <Item><Building>999</Building></Item>\r\n  </ModOp>\r\n  <ModOp Type=\"addPrevSibling\" GUID=\"10,20,30\" Path=\"/Values/ConstructionCategory/BuildingList\">\r\n    <Item><Building>999</Building></Item>\r\n  </ModOp>\r\n  <ModOp Type='addPrevSibling' GUID='10,30,20' Path='/Values/ConstructionCategory/BuildingList'>\r\n    <Item><Building>999</Building></Item>\r\n  </ModOp>\r\n  <ModOp Type=\"addPrevSibling\" GUID=\"10,30\" Path=\"/Values/ConstructionCategory/BuildingList\">\r\n    <Item><Building>999</Building></Item>\r\n  </ModOp>\r\n</ModOps>\r\n";
    write_file(&menu_path, xml);
    let report = unhook_menu(&menu_path, "999", Some("20")).unwrap();
    assert_eq!(report.removed, 0);
    assert!(report.changed);
    let expected = xml
        .replace("GUID=\"20,10\"", "GUID=\"10\"")
        .replace("GUID=\"10,20,30\"", "GUID=\"10,30\"")
        .replace("GUID='10,30,20'", "GUID='10,30'");
    let after = std::fs::read_to_string(&menu_path).unwrap();
    assert_eq!(after, expected, "only the host token may leave the file");
    let doc = parse_file(&menu_path);
    assert_eq!(modops(&doc).len(), 4);
    assert_eq!(
        host_menus(&menu_path, "999").unwrap(),
        vec!["10".to_owned(), "30".to_owned()]
    );
}

#[test]
fn unhook_menu_removes_only_token_operation_and_keeps_the_rest() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    let menu_path = layout.custom_assets_path(CustomAssetKind::Menu);
    let xml = "<ModOps>\r\n  <ModOp Type=\"addPrevSibling\" GUID=\"20\" Path=\"/Values/ConstructionCategory/BuildingList\">\r\n    <Item><Building>999</Building></Item>\r\n  </ModOp>\r\n  <ModOp Type=\"addPrevSibling\" GUID=\"10,20\" Path=\"/Values/ConstructionCategory/BuildingList\">\r\n    <Item><Building>999</Building></Item>\r\n  </ModOp>\r\n</ModOps>\r\n";
    write_file(&menu_path, xml);
    let report = unhook_menu(&menu_path, "999", Some("20")).unwrap();
    assert_eq!(report.removed, 1);
    assert!(report.changed);
    let doc = parse_file(&menu_path);
    assert_eq!(modops(&doc).len(), 1);
    assert_eq!(doc.attr(modops(&doc)[0], "GUID").as_deref(), Some("10"));
    let after = std::fs::read_to_string(&menu_path).unwrap();
    assert!(
        after.contains("<Item><Building>999</Building></Item>"),
        "{after}"
    );
    assert_eq!(
        host_menus(&menu_path, "999").unwrap(),
        vec!["10".to_owned()]
    );
}

#[test]
fn unhook_menu_absent_host_leaves_file_byte_for_byte() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    let menu_path = layout.custom_assets_path(CustomAssetKind::Menu);
    let xml = "<ModOps>\r\n  <ModOp Type=\"addPrevSibling\" GUID=\"10,30\" Path=\"/Values/ConstructionCategory/BuildingList\">\r\n    <Item><Building>999</Building></Item>\r\n  </ModOp>\r\n  <ModOp Type=\"addPrevSibling\" GUID=\"20,50\" Path=\"/Values/ConstructionCategory/BuildingList\">\r\n    <Item><Building>888</Building></Item>\r\n  </ModOp>\r\n</ModOps>\r\n";
    write_file(&menu_path, xml);
    let report = unhook_menu(&menu_path, "999", Some("20")).unwrap();
    assert_eq!(report.removed, 0);
    assert!(!report.changed);
    assert_eq!(std::fs::read_to_string(&menu_path).unwrap(), xml);
    assert_eq!(
        host_menus(&menu_path, "999").unwrap(),
        vec!["10".to_owned(), "30".to_owned()]
    );
}
