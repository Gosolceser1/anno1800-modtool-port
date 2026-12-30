use super::*;

// ---------------------------------------------------------------------------
// 36-tile menu editor model and menu asset loading
// ---------------------------------------------------------------------------

#[test]
fn new_menu_button_slot_operations() {
    let mut slots: Vec<String> = ["a", "b", "c", "d", "e"]
        .into_iter()
        .map(String::from)
        .collect();
    assert!(new_menu_btn_delete(&mut slots, 2));
    assert_eq!(slots, ["a", "c", "d", "e", ""]);
    assert!(!new_menu_btn_delete(&mut slots, 0));
    assert!(!new_menu_btn_delete(&mut slots, 9));

    let mut s = vec![String::new(); 5];
    assert!(new_menu_btn_insert(&mut s, 5, "x"));
    assert_eq!(s, ["x", "", "", "", ""]);
    assert!(new_menu_btn_insert(&mut s, 5, "y"));
    assert_eq!(s, ["x", "y", "", "", ""]);
    assert!(new_menu_btn_insert(&mut s, 1, "w"));
    assert_eq!(s, ["w", "x", "y", "", ""]);
    // Occupied target: insert at the target, pushing the old tile right.
    assert!(new_menu_btn_insert(&mut s, 2, "n"));
    assert_eq!(s, ["w", "n", "x", "y", ""]);
    // Empty target beyond the list: append at the first free tile.
    assert!(new_menu_btn_insert(&mut s, 5, "z"));
    assert_eq!(s, ["w", "n", "x", "y", "z"]);
    // Full list: the last tile is replaced/shifted out.
    assert!(new_menu_btn_insert(&mut s, 5, "q"));
    assert_eq!(s, ["w", "n", "x", "y", "q"]);
    assert!(!new_menu_btn_insert(&mut s, 5, ""));

    let mut m: Vec<String> = ["a", "b", "c", "d", "e", ""]
        .into_iter()
        .map(String::from)
        .collect();
    assert!(new_menu_btn_move(&mut m, 4, 2));
    assert_eq!(m, ["a", "d", "b", "c", "e", ""]);
    let mut m2: Vec<String> = ["a", "b", "c", "d", "e", ""]
        .into_iter()
        .map(String::from)
        .collect();
    assert!(new_menu_btn_move(&mut m2, 1, 3));
    assert_eq!(m2, ["b", "a", "c", "d", "e", ""]);
    assert!(!new_menu_btn_move(&mut m2, 1, 0));
    let empty = vec![String::new(); 4];
    assert!(!new_menu_btn_move(&mut empty.clone(), 1, 2));
}

#[test]
fn new_menu_button_load_fills_slots_and_checks_icon() {
    let temp = tempfile::TempDir::new().unwrap();
    let dir = temp.path().join("_tAll");
    write_file(
        &dir.join("1400000001 [Test].xml"),
        r#"<ModOps><ModOp Type="addnextsibling" GUID="112790"><Asset>
          <Template>ConstructionCategory</Template>
          <Values><Standard><GUID>1400000001</GUID><Name>Test</Name><IconFilename>data/icons/test.png</IconFilename></Standard>
          <ConstructionCategory><BuildingList>
            <Item><Building>10</Building></Item>
            <Item><Building>20</Building></Item>
            <Item><Building>30</Building></Item>
          </BuildingList></ConstructionCategory></Values>
        </Asset></ModOp></ModOps>"#,
    );
    write_file(
        &dir.join("1400000002 [NoList].xml"),
        r#"<ModOps><ModOp Type="addnextsibling" GUID="112790"><Asset>
          <Template>Product</Template>
          <Values><Standard><GUID>1400000002</GUID><Name>Not a menu</Name><IconFilename>data/icons/p.png</IconFilename></Standard></Values>
        </Asset></ModOp></ModOps>"#,
    );
    write_file(
        &dir.join("1400000003 [NoIcon].xml"),
        r#"<ModOps><ModOp Type="addnextsibling" GUID="112790"><Asset>
          <Template>ConstructionCategory</Template>
          <Values><Standard><GUID>1400000003</GUID><Name>No Icon</Name></Standard>
          <ConstructionCategory><BuildingList><Item><Building>40</Building></Item></BuildingList></ConstructionCategory></Values>
        </Asset></ModOp></ModOps>"#,
    );
    let long_items: String = (1..=7)
        .map(|index| format!("<Item><Building>{}00</Building></Item>", index))
        .collect();
    write_file(
        &dir.join("1400000004 [Long].xml"),
        &format!(
            r#"<ModOps><ModOp Type="addnextsibling" GUID="112790"><Asset>
          <Template>ConstructionCategory</Template>
          <Values><Standard><GUID>1400000004</GUID><Name>Long</Name><IconFilename>i.png</IconFilename></Standard>
          <ConstructionCategory><BuildingList>{long_items}</BuildingList></ConstructionCategory></Values>
        </Asset></ModOp></ModOps>"#
        ),
    );
    let assets = AssetFiles::single(&dir);

    let mut slots = vec!["old".to_owned(); 5];
    let loaded = new_menu_btn_load(&assets, "1400000001", &mut slots).unwrap();
    assert_eq!(loaded.loaded_guid.as_deref(), Some("1400000001"));
    assert!(loaded.has_building_list);
    assert_eq!(loaded.icon_filename.as_deref(), Some("data/icons/test.png"));
    assert!(!loaded.missing_icon_filename);
    assert_eq!(loaded.truncated_items, 0);
    assert_eq!(slots, ["10", "20", "30", "", ""]);

    // File present but no matching asset: all slots cleared; GUID returned.
    let mut slots = vec!["old".to_owned(); 5];
    let loaded = new_menu_btn_load(&assets, "1400000002", &mut slots).unwrap();
    assert_eq!(loaded.loaded_guid.as_deref(), Some("1400000002"));
    assert!(!loaded.has_building_list);
    assert_eq!(slots, ["", "", "", "", ""]);

    // Building list present but no IconFilename: slots are filled, GUID is not
    // returned (the AutoIt `SHOWINFOMSG("Error", "IconFilename")` path).
    let mut slots = vec!["old".to_owned(); 5];
    let loaded = new_menu_btn_load(&assets, "1400000003", &mut slots).unwrap();
    assert!(loaded.missing_icon_filename);
    assert!(loaded.loaded_guid.is_none());
    assert_eq!(slots, ["40", "", "", "", ""]);

    // Missing file: no slot change, no GUID.
    let mut slots = vec!["keep".to_owned(); 5];
    let loaded = new_menu_btn_load(&assets, "555555555", &mut slots).unwrap();
    assert!(loaded.loaded_guid.is_none());
    assert_eq!(slots, ["keep", "keep", "keep", "keep", "keep"]);

    // Overflow: only the first five items fit; truncation is reported.
    let mut slots = vec![String::new(); 5];
    let loaded = new_menu_btn_load(&assets, "1400000004", &mut slots).unwrap();
    assert_eq!(loaded.truncated_items, 2);
    assert_eq!(loaded.loaded_guid.as_deref(), Some("1400000004"));
    assert_eq!(slots, ["100", "200", "300", "400", "500"]);
}
