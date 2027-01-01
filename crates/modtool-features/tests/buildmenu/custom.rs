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

#[derive(Clone, Copy, Debug)]
enum TestEncoding {
    Cp1252,
    Utf8Bom,
    Utf16LeBom,
}

impl TestEncoding {
    fn expected(self) -> modtool_core::asset_xml::Encoding {
        match self {
            Self::Cp1252 => modtool_core::asset_xml::Encoding::Windows1252,
            Self::Utf8Bom => modtool_core::asset_xml::Encoding::Utf8 { bom: true },
            Self::Utf16LeBom => modtool_core::asset_xml::Encoding::Utf16Le { bom: true },
        }
    }
}

fn encode_test(text: &str, encoding: TestEncoding) -> Vec<u8> {
    match encoding {
        TestEncoding::Cp1252 => text
            .chars()
            .map(|ch| match ch {
                'ö' => 0xF6,
                ch if ch.is_ascii() => ch as u8,
                other => panic!("not in fixture: {other:?}"),
            })
            .collect(),
        TestEncoding::Utf8Bom => {
            let mut bytes = vec![0xEF, 0xBB, 0xBF];
            bytes.extend_from_slice(text.as_bytes());
            bytes
        }
        TestEncoding::Utf16LeBom => {
            let mut bytes = vec![0xFF, 0xFE];
            for unit in text.encode_utf16() {
                bytes.extend_from_slice(&unit.to_le_bytes());
            }
            bytes
        }
    }
}

fn line_template(line_end: &str) -> String {
    format!(
        "<ModOps>{line_end}  <!-- ö comment -->{line_end}  <ModOp Type=\"addPrevSibling\" GUID=\"{{guid}}\" Path=\"/Values/ConstructionCategory/BuildingList\">{line_end}    <Item><Building>999</Building><Value>ö</Value></Item>{line_end}  </ModOp>{line_end}</ModOps>{line_end}"
    )
}

fn run_encoded_unhook(only_token: bool, encoding: TestEncoding, line_end: &str) {
    let template = line_template(line_end);
    let (original_text, expected_text, guid, removed) = if only_token {
        let original = template.replace("{guid}", "20");
        let expected =
            format!("<ModOps>{line_end}  <!-- ö comment -->{line_end}</ModOps>{line_end}");
        (original, expected, "20", 1)
    } else {
        let original = template.replace("{guid}", "10,20");
        let expected = original.replace("GUID=\"10,20\"", "GUID=\"10\"");
        (original, expected, "20", 0)
    };
    let temp = tempfile::TempDir::new().unwrap();
    let menu_path = temp.path().join("menu.xml");
    let original_bytes = encode_test(&original_text, encoding);
    std::fs::write(&menu_path, &original_bytes).unwrap();
    let report = unhook_menu(&menu_path, "999", Some(guid)).unwrap();
    assert_eq!(report.removed, removed);
    assert!(report.changed);
    let after_bytes = std::fs::read(&menu_path).unwrap();
    assert_eq!(
        after_bytes,
        encode_test(&expected_text, encoding),
        "bytes for only_token={only_token} {encoding:?} line_end={line_end:?}"
    );
    let doc = modtool_core::asset_xml::Document::parse_bytes(&after_bytes).unwrap();
    assert_eq!(doc.encoding(), encoding.expected());
    assert_eq!(doc.source(), expected_text);
    match encoding {
        TestEncoding::Utf8Bom => assert!(after_bytes.starts_with(&[0xEF, 0xBB, 0xBF])),
        TestEncoding::Utf16LeBom => assert!(after_bytes.starts_with(&[0xFF, 0xFE])),
        TestEncoding::Cp1252 => {
            assert!(after_bytes.contains(&0xF6), "ö stays one 0xF6 byte");
            assert!(!after_bytes.windows(2).any(|pair| pair == [0xC3, 0xB6]));
            assert!(!after_bytes.windows(3).any(|w| w == [0xEF, 0xBF, 0xBD]));
        }
    }
}

#[test]
fn unhook_menu_rewriting_a_list_keeps_encoding_bom_and_bytes() {
    for line_end in ["\r\n", "\n"] {
        for encoding in [
            TestEncoding::Cp1252,
            TestEncoding::Utf8Bom,
            TestEncoding::Utf16LeBom,
        ] {
            run_encoded_unhook(false, encoding, line_end);
        }
    }
}

#[test]
fn unhook_menu_removing_the_only_token_keeps_encoding_bom_and_bytes() {
    for line_end in ["\r\n", "\n"] {
        for encoding in [
            TestEncoding::Cp1252,
            TestEncoding::Utf8Bom,
            TestEncoding::Utf16LeBom,
        ] {
            run_encoded_unhook(true, encoding, line_end);
        }
    }
}

#[test]
fn unhook_menu_removes_the_whole_line_and_ten_unhooks_restore_the_start() {
    let empty = "<ModOps>\r\n</ModOps>\r\n";
    let mut with_hooks = String::from("<ModOps>\r\n");
    for index in 1..=10 {
        with_hooks.push_str(&format!(
            "  <ModOp Type=\"addPrevSibling\" GUID=\"{}\" Path=\"/Values/ConstructionCategory/BuildingList\">\r\n    <Item><Building>999</Building></Item>\r\n  </ModOp>\r\n",
            100 + index
        ));
    }
    with_hooks.push_str("</ModOps>\r\n");
    let temp = tempfile::TempDir::new().unwrap();
    let menu_path = temp.path().join("menu.xml");
    std::fs::write(&menu_path, &with_hooks).unwrap();
    // A middle operation leaves no blank line where it stood.
    let guid = 105.to_string();
    let report = unhook_menu(&menu_path, "999", Some(&guid)).unwrap();
    assert_eq!(report.removed, 1);
    assert!(report.changed);
    let after_one = std::fs::read_to_string(&menu_path).unwrap();
    let without_105 = with_hooks.replace(
        "  <ModOp Type=\"addPrevSibling\" GUID=\"105\" Path=\"/Values/ConstructionCategory/BuildingList\">\r\n    <Item><Building>999</Building></Item>\r\n  </ModOp>\r\n",
        "",
    );
    assert_eq!(after_one, without_105);
    assert!(!after_one.contains("\r\n  \r\n"));
    for index in 101..=110 {
        if index == 105 {
            continue;
        }
        let guid = index.to_string();
        let report = unhook_menu(&menu_path, "999", Some(&guid)).unwrap();
        assert_eq!(report.removed, 1);
    }
    assert_eq!(std::fs::read_to_string(&menu_path).unwrap(), empty);
}

type ModOpFact = (Option<String>, Option<String>, Option<String>, String);

fn modop_facts(xml: &str) -> Vec<ModOpFact> {
    let doc = Document::parse(xml).expect("parse XML");
    doc.descendants_named(doc.root(), "ModOp")
        .map(|modop| {
            let guid = doc.attr(modop, "GUID").map(|value| value.into_owned());
            let op_type = doc.attr(modop, "Type").map(|value| value.into_owned());
            let path = doc.attr(modop, "Path").map(|value| value.into_owned());
            let inner: String = doc
                .children(modop)
                .map(|child| doc.subtree_to_string(child))
                .collect();
            (guid, op_type, path, inner)
        })
        .collect()
}

#[test]
fn unhook_menu_ignores_modop_text_in_comment_cdata_and_attribute() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    let menu_path = layout.custom_assets_path(CustomAssetKind::Menu);
    let xml = "<ModOps>\n  <!-- <ModOp GUID=\"10\" Type=\"add\" Path=\"/fake1\"/> -->\n  <![CDATA[<ModOp GUID=\"10\" Type=\"add\" Path=\"/fake2\"/>]]>\n  <Other Note=\"<ModOp GUID='10' Type='add' Path='/fake3'>\" />\n  <ModOp GUID=\"10\" Type=\"add\" Path=\"/Values\"><Item><Building>999</Building></Item></ModOp>\n  <ModOp GUID=\"20\" Type=\"add\" Path=\"/Values\"><Item><Building>999</Building></Item></ModOp>\n</ModOps>\n";
    write_file(&menu_path, xml);
    let report = unhook_menu(&menu_path, "999", Some("10")).unwrap();
    assert_eq!(report.removed, 1);
    assert!(report.changed);
    let after = std::fs::read_to_string(&menu_path).unwrap();
    let expected = xml.replace(
        "  <ModOp GUID=\"10\" Type=\"add\" Path=\"/Values\"><Item><Building>999</Building></Item></ModOp>\n",
        "",
    );
    assert_eq!(modop_facts(&after), modop_facts(&expected));
    assert_eq!(after, expected);
    assert!(after.contains("<!-- <ModOp GUID=\"10\" Type=\"add\" Path=\"/fake1\"/> -->"));
    assert!(after.contains("<![CDATA[<ModOp GUID=\"10\" Type=\"add\" Path=\"/fake2\"/>]]>"));
    assert!(after.contains("<Other Note=\"<ModOp GUID='10' Type='add' Path='/fake3'>\" />"));
}

#[test]
fn unhook_menu_unclosed_element_before_modop_still_removes_the_right_one() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    let menu_path = layout.custom_assets_path(CustomAssetKind::Menu);
    let xml = "<ModOps><Broken><ModOp GUID=\"10\" Type=\"add\" Path=\"/Values\"><Item><Building>999</Building></Item></ModOp><ModOp GUID=\"20\" Type=\"add\" Path=\"/Values\"><Item><Building>999</Building></Item></ModOp></ModOps>";
    write_file(&menu_path, xml);
    let report = unhook_menu(&menu_path, "999", Some("10")).unwrap();
    assert_eq!(report.removed, 1);
    let after = std::fs::read_to_string(&menu_path).unwrap();
    let expected = xml.replace(
        "<ModOp GUID=\"10\" Type=\"add\" Path=\"/Values\"><Item><Building>999</Building></Item></ModOp>",
        "",
    );
    assert_eq!(modop_facts(&after), modop_facts(&expected));
    assert_eq!(after, expected);
}

#[test]
fn unhook_menu_nested_modop_removes_only_the_decided_operation() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    let menu_path = layout.custom_assets_path(CustomAssetKind::Menu);
    let xml = "<ModOps>\n  <ModOp GUID=\"10\" Type=\"add\" Path=\"/Outer\">\n    <Item><Building>999</Building></Item>\n    <ModOp GUID=\"11\" Type=\"add\" Path=\"/Inner\"><Item><Building>888</Building></Item></ModOp>\n  </ModOp>\n  <ModOp GUID=\"20\" Type=\"add\" Path=\"/Values\"><Item><Building>999</Building></Item></ModOp>\n</ModOps>\n";
    write_file(&menu_path, xml);
    let report = unhook_menu(&menu_path, "999", Some("10")).unwrap();
    assert_eq!(report.removed, 1);
    let after = std::fs::read_to_string(&menu_path).unwrap();
    let expected = "<ModOps>\n  <ModOp GUID=\"20\" Type=\"add\" Path=\"/Values\"><Item><Building>999</Building></Item></ModOp>\n</ModOps>\n";
    assert_eq!(modop_facts(&after), modop_facts(expected));
    assert_eq!(after, expected);
}

#[test]
fn unhook_menu_uses_document_route_when_the_operation_has_no_whole_span() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    let menu_path = layout.custom_assets_path(CustomAssetKind::Menu);
    let xml = "<ModOps><ModOp GUID=\"10\" Type=\"add\" Path=\"/Values\"><Item><Building>999</Building></Item></><ModOp GUID=\"20\" Type=\"add\" Path=\"/Values\"/></ModOps>";
    write_file(&menu_path, xml);
    let report = unhook_menu(&menu_path, "999", Some("10")).unwrap();
    assert_eq!(report.removed, 1);
    assert!(report.changed);
    let after = std::fs::read_to_string(&menu_path).unwrap();
    let facts = modop_facts(&after);
    assert_eq!(facts.len(), 1, "{after}");
    assert_eq!(facts[0].0.as_deref(), Some("20"));
    assert_eq!(facts[0].1.as_deref(), Some("add"));
    assert_eq!(facts[0].2.as_deref(), Some("/Values"));
}
