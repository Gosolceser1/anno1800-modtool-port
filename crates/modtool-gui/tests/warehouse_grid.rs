//! Tests for the Product editor warehouse icon grid core (`product.rs`):
//! `FARMCREATEWAREHOUSE` (66351), `CHECKWAREHOUSE` (57552),
//! `UPDATEWAREHOUSE` (57565) and `GUICTRLSETPNG` (49200) product metadata.

use std::fs;
use std::path::{Path, PathBuf};

use modtool_gui::loader::load_assets_file;
use modtool_gui::product::{
    CheckWarehouseOutcome, WAREHOUSE_DEFAULT_BACKDROP, WAREHOUSE_EMPTY_IMAGE,
    WAREHOUSE_GRID_COLUMNS, WAREHOUSE_GRID_ICON_SIZE, WAREHOUSE_GRID_ROWS, WAREHOUSE_GRID_SLOTS,
    WAREHOUSE_MISSING_LIST_NOTICE, WarehouseGrid, WarehouseGridUpdate, WarehouseListPayload,
    WarehouseProductLookup, WarehouseRow, catalog_region_raw, check_warehouse_click,
    load_warehouse_grid_payload, update_warehouse_grid, warehouse_grid_payload,
    warehouse_list_products_from_catalog, warehouse_region_backdrop, warehouse_region_label,
};

const LIST_XML: &str = r#"<ModOps><ModOp GUID="112790" Type="Replace" Path="/"><Asset><Template>ProductList</Template><Values><Standard><GUID>501954</GUID></Standard><ProductList><List>
<Item><Product>1010253</Product></Item>
<Item><Product>1010254</Product></Item>
</List></ProductList></Values></Asset></ModOp></ModOps>"#;

const ASSETS: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<AssetList>
  <Assets>
    <Asset>
      <Template>Product</Template>
      <Values>
        <Standard><GUID>1010253</GUID><Name>cotton</Name></Standard>
        <Product><AssociatedRegion>Colony01;Africa</AssociatedRegion></Product>
      </Values>
    </Asset>
    <Asset>
      <Template>ProductList</Template>
      <Values>
        <Standard><GUID>501954</GUID><Name>AllGoods</Name></Standard>
        <ProductList><List>
          <Item><Product>1010253</Product></Item>
          <Item><Product>1010254</Product></Item>
        </List></ProductList>
      </Values>
    </Asset>
    <Asset>
      <Template>ProductList</Template>
      <Values>
        <Standard><GUID>501955</GUID><Name>EmptyList</Name></Standard>
        <ProductList><List/></ProductList>
      </Values>
    </Asset>
  </Assets>
</AssetList>
"#;

fn default_lookup(_: &str) -> WarehouseProductLookup {
    WarehouseProductLookup::default()
}

#[test]
fn warehouse_payload_catalog_and_region_helpers() {
    // Constants mirror FARMCREATEWAREHOUSE($DX, $DY, 4, 5) (57625/66351).
    assert_eq!(WAREHOUSE_GRID_SLOTS, 20);
    assert_eq!(WAREHOUSE_GRID_ROWS, 4);
    assert_eq!(WAREHOUSE_GRID_COLUMNS, 5);
    assert_eq!(
        WAREHOUSE_GRID_ROWS * WAREHOUSE_GRID_COLUMNS,
        WAREHOUSE_GRID_SLOTS
    );
    assert_eq!(WAREHOUSE_GRID_ICON_SIZE, 48);
    assert_eq!(WAREHOUSE_EMPTY_IMAGE, "bt_empty_default.bmp");
    assert_eq!(WAREHOUSE_DEFAULT_BACKDROP, "back_factory.bmp");
    assert_eq!(WAREHOUSE_MISSING_LIST_NOTICE, "error: missing list file");

    // XML //Product extraction (57576): document order, trimmed.
    assert_eq!(
        warehouse_grid_payload(LIST_XML),
        Ok(Some(vec!["1010253".to_owned(), "1010254".to_owned()]))
    );
    assert_eq!(
        warehouse_grid_payload("<ModOps><ModOp GUID=\"1\"/></ModOps>"),
        Ok(None)
    );

    // File-level payload: products / no <Product> / missing file.
    let temp = tempfile::tempdir().expect("tempdir");
    let list_path = temp.path().join("501954 [AllGoods].xml");
    fs::write(&list_path, LIST_XML).unwrap();
    assert_eq!(
        load_warehouse_grid_payload(&list_path),
        WarehouseListPayload::Products(vec!["1010253".to_owned(), "1010254".to_owned()])
    );
    let empty_path = temp.path().join("501955 [Empty].xml");
    fs::write(&empty_path, "<ModOps><ModOp/></ModOps>").unwrap();
    assert_eq!(
        load_warehouse_grid_payload(&empty_path),
        WarehouseListPayload::NoProducts
    );
    let missing_path = temp.path().join("501958 [Missing].xml");
    assert_eq!(
        load_warehouse_grid_payload(&missing_path),
        WarehouseListPayload::MissingFile(missing_path.display().to_string())
    );

    // Catalog helper returns the same payload as the wrapper XML file.
    let assets_path = temp.path().join("assets.xml");
    fs::write(&assets_path, ASSETS).unwrap();
    let loaded = load_assets_file(&assets_path, &mut |_| {}).expect("fixture catalog loads");
    assert_eq!(
        warehouse_list_products_from_catalog(&loaded, "501954"),
        WarehouseListPayload::Products(vec!["1010253".to_owned(), "1010254".to_owned()])
    );
    assert_eq!(
        warehouse_list_products_from_catalog(&loaded, "501955"),
        WarehouseListPayload::NoProducts
    );
    assert_eq!(
        warehouse_list_products_from_catalog(&loaded, "999999"),
        WarehouseListPayload::MissingFile("999999.xml".to_owned())
    );
    // MODGETREGION($ID, 0) / GETREGION_INTERNAL($ID, 0): associated region.
    assert_eq!(catalog_region_raw(&loaded, "1010253"), "Colony01;Africa");
    assert_eq!(catalog_region_raw(&loaded, "999999"), "");

    // GETREGION_INTERNAL($ID, 1): tokens translated and joined with ", ".
    let translate = |token: &str| match token {
        "Moderate" => "Old World".to_owned(),
        "Colony01" => "New World".to_owned(),
        "Arctic" => "The Arctic".to_owned(),
        "Africa" => "Enbesa".to_owned(),
        other => other.to_owned(),
    };
    assert_eq!(
        warehouse_region_label("Moderate;Colony01", &translate),
        "Old World, New World"
    );
    assert_eq!(warehouse_region_label("Africa", &translate), "Enbesa");
    assert_eq!(warehouse_region_label("", &translate), "");

    // GUICTRLSETPNG region backdrop selection (49211-49221): StringInStr
    // priority Moderate > Colony01 > Arctic > Africa, else back_factory.bmp.
    assert_eq!(warehouse_region_backdrop("Moderate"), "back_moderate.bmp");
    assert_eq!(warehouse_region_backdrop("Colony01"), "back_colony01.bmp");
    assert_eq!(warehouse_region_backdrop("Arctic"), "back_arctic.bmp");
    assert_eq!(warehouse_region_backdrop("Africa"), "back_africa.bmp");
    assert_eq!(
        warehouse_region_backdrop("Moderate;Colony01"),
        "back_moderate.bmp"
    );
    assert_eq!(
        warehouse_region_backdrop("Colony01;Arctic"),
        "back_colony01.bmp"
    );
    assert_eq!(
        warehouse_region_backdrop("Arctic;Africa"),
        "back_arctic.bmp"
    );
    assert_eq!(warehouse_region_backdrop(""), WAREHOUSE_DEFAULT_BACKDROP);
    assert_eq!(
        warehouse_region_backdrop("Unknown"),
        WAREHOUSE_DEFAULT_BACKDROP
    );
}

#[test]
fn update_warehouse_grid_renders_products_tooltips_icons_and_appends_current() {
    let text_for_id = |guid: &str| match guid {
        "1010253" => "Cotton".to_owned(),
        "1010254" => "Wool".to_owned(),
        other => other.to_owned(),
    };
    let icon_lookup = |guid: &str| match guid {
        "1010253" => WarehouseProductLookup {
            region_raw: "Moderate;Colony01".to_owned(),
            region_label: "Old World, New World".to_owned(),
            icon_path: Some(PathBuf::from("C:/res/cotton.png")),
            current_icon: Some(PathBuf::from("C:/res/current.png")),
            backdrop_exists: Some(true),
            empty_tip: None,
        },
        "1010254" => WarehouseProductLookup {
            region_raw: "Colony01".to_owned(),
            region_label: "New World".to_owned(),
            icon_path: None,
            current_icon: Some(PathBuf::from("C:/res/current.png")),
            backdrop_exists: Some(true),
            empty_tip: None,
        },
        "1010255" => WarehouseProductLookup {
            region_raw: "Moderate".to_owned(),
            // Empty region_label falls back to region_raw.
            region_label: String::new(),
            icon_path: None,
            current_icon: None,
            backdrop_exists: Some(false),
            empty_tip: None,
        },
        _ => WarehouseProductLookup {
            icon_path: None,
            current_icon: None,
            backdrop_exists: Some(false),
            empty_tip: Some("leer".to_owned()),
            ..WarehouseProductLookup::default()
        },
    };

    let mut grid = WarehouseGrid::new();
    assert_eq!(grid.slots.len(), WAREHOUSE_GRID_SLOTS);
    assert!(grid.slots.iter().all(Option::is_none));
    let update = update_warehouse_grid(
        &mut grid,
        "501954",
        WarehouseListPayload::Products(vec![
            "1010253".to_owned(),
            "1010254".to_owned(),
            "1010255".to_owned(),
        ]),
        // Current product already present in the XML list: source's
        // $DEL_ME search is dead and _ARRAYADD (57581-57582) appends anyway.
        "1010253",
        "",
        0,
        &text_for_id,
        &icon_lookup,
    );
    assert!(update.reloaded);
    assert_eq!(update.offset, 0);
    assert_eq!(update.return_count, 4);
    assert_eq!(update.notice, None);
    assert_eq!(grid.list_guid, "501954");
    assert_eq!(
        grid.products,
        vec!["1010253", "1010254", "1010255", "1010253"]
    );

    // Slot 0: tooltip = TEXTFORID + translated region + GUID; data = GUID.
    let slot0 = grid.slot(0).expect("slot 0");
    assert_eq!(slot0.product_guid, "1010253");
    assert_eq!(slot0.button_data, "1010253");
    assert_eq!(slot0.display_name, "Cotton");
    assert_eq!(
        slot0.tooltip,
        "Cotton\r\nOld World, New World\r\nGUID: 1010253"
    );
    assert_eq!(
        slot0.icon_path.as_deref(),
        Some(Path::new("C:/res/cotton.png"))
    );
    assert_eq!(
        slot0.fallback_icon_path.as_deref(),
        Some(Path::new("C:/res/current.png"))
    );
    assert_eq!(slot0.backdrop_file, "back_moderate.bmp");
    assert!(!slot0.current_product);

    // Slot 1: no ICONFORID file -> $CURRENTICON fallback stays available;
    // Colony01 backdrop.
    let slot1 = grid.slot(1).expect("slot 1");
    assert_eq!(slot1.display_name, "Wool");
    assert_eq!(slot1.tooltip, "Wool\r\nNew World\r\nGUID: 1010254");
    assert_eq!(slot1.button_data, "1010254");
    assert_eq!(slot1.icon_path, None);
    assert_eq!(
        slot1.fallback_icon_path.as_deref(),
        Some(Path::new("C:/res/current.png"))
    );
    assert_eq!(slot1.backdrop_file, "back_colony01.bmp");
    assert!(!slot1.current_product);

    // Slot 2: missing region backdrop falls back to back_factory.bmp; empty
    // translated label falls back to raw region.
    let slot2 = grid.slot(2).expect("slot 2");
    assert_eq!(slot2.tooltip, "1010255\r\nModerate\r\nGUID: 1010255");
    assert_eq!(slot2.backdrop_file, WAREHOUSE_DEFAULT_BACKDROP);

    // Slot 3: the unconditionally appended current GUID is rendered as a
    // plain list entry (not the 57589 insertion); tail slots cleared.
    let slot3 = grid.slot(3).expect("slot 3");
    assert_eq!(slot3.product_guid, "1010253");
    assert_eq!(slot3.button_data, "1010253");
    assert_eq!(
        slot3.tooltip,
        "Cotton\r\nOld World, New World\r\nGUID: 1010253"
    );
    assert!(!slot3.current_product);
    assert!(grid.slot(4).is_none());
    assert!(grid.slot(19).is_none());
    assert_eq!(grid.slot_button_data(0), Some("1010253"));
    assert_eq!(grid.slot_button_data(4), Some(""));
    assert_eq!(grid.slot_button_data(20), None);

    // Int($ID) <= 0: tooltip is GUI_TRANSLATE("empty") (49226-49227) while
    // GUICtrlSetData still stores the ID (49229).
    let mut grid = WarehouseGrid::new();
    let update = update_warehouse_grid(
        &mut grid,
        "501955",
        WarehouseListPayload::Products(vec!["0".to_owned()]),
        "0",
        "",
        -1,
        &text_for_id,
        &icon_lookup,
    );
    assert_eq!(update.return_count, 2);
    assert_eq!(grid.products, vec!["0", "0"]);
    let slot0 = grid.slot(0).unwrap();
    assert_eq!(slot0.display_name, "0");
    assert_eq!(slot0.tooltip, "leer");
    assert_eq!(slot0.button_data, "0");
    assert_eq!(slot0.backdrop_file, WAREHOUSE_DEFAULT_BACKDROP);
    assert_eq!(slot0.icon_path, None);
    assert_eq!(slot0.fallback_icon_path, None);
    let slot1 = grid.slot(1).unwrap();
    assert_eq!(slot1.button_data, "0");
    assert_eq!(slot1.tooltip, "leer");
}

#[test]
fn update_warehouse_grid_inserts_before_pos_and_shifts_slots() {
    let names = |guid: &str| format!("Name {guid}");

    // First load with Pos = 1010102: current 2000100000 is inserted before
    // 1010102 (57588-57591) and shifts later products right. The source clear
    // loop starts at the final $T without adding $Z (57595-57601), so the
    // appended current product rendered at slot 4 is wiped when T ends at 5.
    let mut grid = WarehouseGrid::new();
    let update = update_warehouse_grid(
        &mut grid,
        "501954",
        WarehouseListPayload::Products(vec!["1010101".into(), "1010102".into(), "1010103".into()]),
        "2000100000",
        "1010102",
        -1,
        &names,
        &default_lookup,
    );
    assert!(update.reloaded);
    assert_eq!(update.offset, 0);
    assert_eq!(update.return_count, 4);
    assert_eq!(
        grid.products,
        vec!["1010101", "1010102", "1010103", "2000100000"]
    );
    let slot_guids: Vec<Option<&str>> = (0..6)
        .map(|index| grid.slot(index).map(|slot| slot.product_guid.as_str()))
        .collect();
    assert_eq!(
        slot_guids,
        vec![
            Some("1010101"),
            Some("2000100000"),
            Some("1010102"),
            Some("1010103"),
            None,
            None
        ]
    );
    assert!(!grid.slot(0).unwrap().current_product);
    assert!(grid.slot(1).unwrap().current_product);
    assert_eq!(
        grid.slot(1).unwrap().tooltip,
        "Name 2000100000\r\nGUID: 2000100000"
    );
    assert!(!grid.slot(2).unwrap().current_product);
    assert!(!grid.slot(3).unwrap().current_product);

    // Offset 0 with a loaded cache does not reload: the payload and current
    // product arguments are ignored, and Pos = "" renders the cached slice
    // starting at the first product (appended current now visible at slot 3).
    let update = update_warehouse_grid(
        &mut grid,
        "DIFFERENT",
        WarehouseListPayload::MissingFile("ignored.xml".into()),
        "OTHER",
        "",
        0,
        &names,
        &default_lookup,
    );
    assert!(!update.reloaded);
    assert_eq!(update.offset, 0);
    assert_eq!(update.return_count, 4);
    assert_eq!(update.notice, None);
    assert_eq!(grid.list_guid, "501954");
    let slot_guids: Vec<Option<&str>> = (0..5)
        .map(|index| grid.slot(index).map(|slot| slot.product_guid.as_str()))
        .collect();
    assert_eq!(
        slot_guids,
        vec![
            Some("1010101"),
            Some("1010102"),
            Some("1010103"),
            Some("2000100000"),
            None
        ]
    );

    // Pos = 1010103: insert before 1010103 -> 1010101, 1010102, current,
    // 1010103 (tail appended current wiped).
    let update = update_warehouse_grid(
        &mut grid,
        "501954",
        WarehouseListPayload::NoProducts,
        "2000100000",
        "1010103",
        0,
        &names,
        &default_lookup,
    );
    assert_eq!(update.return_count, 4);
    let slot_guids: Vec<Option<&str>> = (0..5)
        .map(|index| grid.slot(index).map(|slot| slot.product_guid.as_str()))
        .collect();
    assert_eq!(
        slot_guids,
        vec![
            Some("1010101"),
            Some("1010102"),
            Some("2000100000"),
            Some("1010103"),
            None
        ]
    );
    assert!(grid.slot(2).unwrap().current_product);

    // Duplicate Pos matches increment $Z twice: both insertions render and the
    // source clear loop wipes the tail from final T - 1.
    let mut duplicate = WarehouseGrid::new();
    let update = update_warehouse_grid(
        &mut duplicate,
        "501954",
        WarehouseListPayload::Products(vec![
            "1010101".into(),
            "1010102".into(),
            "1010102".into(),
            "1010103".into(),
        ]),
        "2000100000",
        "1010102",
        -1,
        &names,
        &default_lookup,
    );
    assert_eq!(update.return_count, 5);
    let slot_guids: Vec<Option<&str>> = (0..7)
        .map(|index| duplicate.slot(index).map(|slot| slot.product_guid.as_str()))
        .collect();
    assert_eq!(
        slot_guids,
        vec![
            Some("1010101"),
            Some("2000100000"),
            Some("1010102"),
            Some("2000100000"),
            Some("1010102"),
            None,
            None
        ]
    );
    assert!(duplicate.slot(1).unwrap().current_product);
    assert!(duplicate.slot(3).unwrap().current_product);
}

#[test]
fn update_warehouse_grid_offsets_reload_and_early_paths() {
    let text = |guid: &str| guid.to_owned();
    let mut grid = WarehouseGrid::new();

    // Empty cache ($PRODUCT_WAREHOUSEARR = 0) with a positive offset still
    // reloads and resets OFFSET to 0 (57568-57569).
    let update = update_warehouse_grid(
        &mut grid,
        "501954",
        WarehouseListPayload::Products(vec!["A".into(), "B".into(), "C".into(), "D".into()]),
        "CUR",
        "",
        5,
        &text,
        &default_lookup,
    );
    assert!(update.reloaded);
    assert_eq!(update.offset, 0);
    assert_eq!(update.return_count, 5);
    assert_eq!(grid.slot(0).unwrap().product_guid, "A");
    assert_eq!(grid.slot(4).unwrap().product_guid, "CUR");

    // Positive offset shifts the cached slice without reloading.
    let update = update_warehouse_grid(
        &mut grid,
        "501954",
        WarehouseListPayload::MissingFile("ignored.xml".into()),
        "CUR",
        "",
        2,
        &text,
        &default_lookup,
    );
    assert!(!update.reloaded);
    assert_eq!(update.offset, 2);
    assert_eq!(update.return_count, 5);
    assert_eq!(update.notice, None);
    // T = 1..=5-2 = 3 renders arr[3..=5] = C, D, CUR in slots 0..2; final
    // T = 4 clears slots 3..19.
    let slot_guids: Vec<Option<&str>> = (0..5)
        .map(|index| grid.slot(index).map(|slot| slot.product_guid.as_str()))
        .collect();
    assert_eq!(
        slot_guids,
        vec![Some("C"), Some("D"), Some("CUR"), None, None]
    );

    // Offset past the visible slice: loop body never runs ($T stays 1), so
    // all slots are cleared but the cached count is still returned.
    let update = update_warehouse_grid(
        &mut grid,
        "501954",
        WarehouseListPayload::NoProducts,
        "CUR",
        "",
        9,
        &text,
        &default_lookup,
    );
    assert_eq!(update.offset, 9);
    assert_eq!(update.return_count, 5);
    assert!(grid.slots.iter().all(Option::is_none));

    // Negative offset other than -1 is clamped to 0 without reloading
    // (defensive port guard; AutoIt only special-cases -1).
    let update = update_warehouse_grid(
        &mut grid,
        "501954",
        WarehouseListPayload::NoProducts,
        "CUR",
        "",
        -5,
        &text,
        &default_lookup,
    );
    assert!(!update.reloaded);
    assert_eq!(update.offset, 0);
    assert_eq!(grid.slot(0).unwrap().product_guid, "A");

    // offset == -1 reloads even with a loaded cache; a new list replaces the
    // cached products and list_guid.
    let update = update_warehouse_grid(
        &mut grid,
        "501955",
        WarehouseListPayload::Products(vec!["X".into(), "Y".into()]),
        "CUR2",
        "",
        -1,
        &text,
        &default_lookup,
    );
    assert!(update.reloaded);
    assert_eq!(update.offset, 0);
    assert_eq!(update.return_count, 3);
    assert_eq!(grid.list_guid, "501955");
    assert_eq!(grid.products, vec!["X", "Y", "CUR2"]);
    assert_eq!(grid.slot(2).unwrap().product_guid, "CUR2");

    // No selected list ($LIST = 0, 57570-57571): early Return, cached
    // products and slots preserved even with offset == -1.
    let before_products = grid.products.clone();
    let before_slots = grid.slots.clone();
    let update = update_warehouse_grid(
        &mut grid,
        "",
        WarehouseListPayload::MissingFile("ignored.xml".into()),
        "CUR2",
        "",
        -1,
        &text,
        &default_lookup,
    );
    assert_eq!(update.return_count, 0);
    assert_eq!(update.notice, None);
    assert_eq!(grid.products, before_products);
    assert_eq!(grid.slots, before_slots);

    // Missing list file on reload: notice, cache cleared, slots preserved
    // (57573-57575 + _XMLGETVALUE -1 path).
    let update = update_warehouse_grid(
        &mut grid,
        "501956",
        WarehouseListPayload::MissingFile("EditorFiles/_tAll/501956 [Raw].xml".into()),
        "CUR2",
        "",
        -1,
        &text,
        &default_lookup,
    );
    assert!(!update.reloaded);
    assert_eq!(update.return_count, 0);
    assert_eq!(update.offset, 0);
    assert_eq!(
        update.notice.as_deref(),
        Some("error: missing list file\r\nEditorFiles/_tAll/501956 [Raw].xml")
    );
    assert!(grid.products.is_empty());
    assert_eq!(grid.list_guid, "501955");
    assert_eq!(grid.slots, before_slots);

    // No <Product> node (_XMLGETVALUE = -1, 57577-57579): cache cleared,
    // early Return 0, no notice, slots preserved.
    let update = update_warehouse_grid(
        &mut grid,
        "501957",
        WarehouseListPayload::NoProducts,
        "CUR2",
        "",
        0,
        &text,
        &default_lookup,
    );
    assert_eq!(update.return_count, 0);
    assert_eq!(update.notice, None);
    assert_eq!(grid.slots, before_slots);

    // "0" list GUID also matches AutoIt's `If $LIST = 0 Then Return`.
    let update = update_warehouse_grid(
        &mut grid,
        "0",
        WarehouseListPayload::MissingFile("ignored.xml".into()),
        "CUR2",
        "",
        0,
        &text,
        &default_lookup,
    );
    assert_eq!(update.return_count, 0);
    assert_eq!(update.notice, None);
}

#[test]
fn update_warehouse_grid_stops_at_twenty_slots() {
    let text = |guid: &str| guid.to_owned();

    // 25 list products + appended CUR = 26 cached; loop stops after T = 20
    // (`$MENUARR[20] = 0`, 57593), filling slots 0..19 with the first 20
    // visible entries and returning the full count 26.
    let products: Vec<String> = (1..=25).map(|index| format!("P{index:02}")).collect();
    let mut grid = WarehouseGrid::new();
    let update = update_warehouse_grid(
        &mut grid,
        "501954",
        WarehouseListPayload::Products(products),
        "CUR",
        "",
        0,
        &text,
        &default_lookup,
    );
    assert_eq!(update.return_count, 26);
    assert_eq!(grid.products.len(), 26);
    let slot_guids: Vec<&str> = grid
        .slots
        .iter()
        .map(|slot| slot.as_ref().unwrap().product_guid.as_str())
        .collect();
    let expected: Vec<String> = (1..=20).map(|index| format!("P{index:02}")).collect();
    assert_eq!(slot_guids, expected);

    // Insertion pushes later entries right and bounds writes at slot 19:
    // 19 list products + CUR = 20 cached, Pos = P05, T = 20 body targets
    // slot 20 (ignored like GUICtrlSetPNG on the null control) then exits.
    let products: Vec<String> = (1..=19).map(|index| format!("P{index:02}")).collect();
    let mut grid = WarehouseGrid::new();
    let update = update_warehouse_grid(
        &mut grid,
        "501954",
        WarehouseListPayload::Products(products),
        "CUR",
        "P05",
        -1,
        &text,
        &default_lookup,
    );
    assert_eq!(update.return_count, 20);
    let mut expected: Vec<String> = (1..=4).map(|index| format!("P{index:02}")).collect();
    expected.push("CUR".to_owned());
    expected.extend((5..=19).map(|index| format!("P{index:02}")));
    assert_eq!(expected.len(), 20);
    let slot_guids: Vec<&str> = grid
        .slots
        .iter()
        .map(|slot| slot.as_ref().unwrap().product_guid.as_str())
        .collect();
    assert_eq!(slot_guids, expected);
    assert!(grid.slot(4).unwrap().current_product);

    // Pos matches the T = 20 entry P20: the insertion writes slot 19, the
    // P20 render targets slot 20 (ignored), then the loop exits.
    let products: Vec<String> = (1..=20).map(|index| format!("P{index:02}")).collect();
    let mut grid = WarehouseGrid::new();
    let update = update_warehouse_grid(
        &mut grid,
        "501954",
        WarehouseListPayload::Products(products),
        "CUR",
        "P20",
        -1,
        &text,
        &default_lookup,
    );
    assert_eq!(update.return_count, 21);
    assert_eq!(grid.slot(18).unwrap().product_guid, "P19");
    assert_eq!(grid.slot(19).unwrap().product_guid, "CUR");
    assert!(grid.slot(19).unwrap().current_product);
}

#[test]
fn check_warehouse_click_sets_row_pos_and_reupdates() {
    let text = |guid: &str| match guid {
        "1010101" => "One".to_owned(),
        "1010102" => "Two".to_owned(),
        "1010103" => "Three".to_owned(),
        other => other.to_owned(),
    };
    let payload = || {
        WarehouseListPayload::Products(vec!["1010101".into(), "1010102".into(), "1010103".into()])
    };
    let mut grid = WarehouseGrid::new();
    let mut rows = vec![WarehouseRow {
        list: "All Goods".to_owned(),
        id: "501954".to_owned(),
        pos: String::new(),
    }];
    let update = update_warehouse_grid(
        &mut grid,
        "501954",
        payload(),
        "2000100000",
        "",
        0,
        &text,
        &default_lookup,
    );
    assert_eq!(update.return_count, 4);
    assert_eq!(grid.slot_button_data(0), Some("1010101"));
    assert_eq!(grid.slot_button_data(1), Some("1010102"));
    assert_eq!(grid.slot_button_data(3), Some("2000100000"));

    // Click slot index 1 (1010102): CHECKWAREHOUSE reads the button data,
    // writes it into the selected row's column 2 (Pos), and re-runs
    // UPDATEWAREHOUSE with the current offset.
    let outcome = check_warehouse_click(
        &mut grid,
        1,
        Some(0),
        &mut rows,
        "501954",
        payload(),
        "2000100000",
        0,
        &text,
        &default_lookup,
    )
    .expect("slot 1 matches");
    assert_eq!(
        outcome,
        CheckWarehouseOutcome {
            value: "1010102".to_owned(),
            slot_index: 1,
            row_updated: true,
            update: WarehouseGridUpdate {
                return_count: 4,
                offset: 0,
                reloaded: false,
                notice: None,
            },
        }
    );
    assert_eq!(rows[0].pos, "1010102");
    // Re-updated grid: current product inserted before 1010102, tail wiped.
    let slot_guids: Vec<Option<&str>> = (0..5)
        .map(|index| grid.slot(index).map(|slot| slot.product_guid.as_str()))
        .collect();
    assert_eq!(
        slot_guids,
        vec![
            Some("1010101"),
            Some("2000100000"),
            Some("1010102"),
            Some("1010103"),
            None
        ]
    );
    assert!(grid.slot(1).unwrap().current_product);
    assert_eq!(grid.slot(1).unwrap().button_data, "2000100000");

    // Clicking the inserted current-product slot reads its GUID as $RET and
    // sets Pos to it; UPDATE inserts the current product before itself.
    let outcome = check_warehouse_click(
        &mut grid,
        1,
        Some(0),
        &mut rows,
        "501954",
        payload(),
        "2000100000",
        0,
        &text,
        &default_lookup,
    )
    .expect("slot 1 matches");
    assert_eq!(outcome.value, "2000100000");
    assert_eq!(rows[0].pos, "2000100000");
    let slot_guids: Vec<Option<&str>> = (0..5)
        .map(|index| grid.slot(index).map(|slot| slot.product_guid.as_str()))
        .collect();
    assert_eq!(
        slot_guids,
        vec![
            Some("1010101"),
            Some("1010102"),
            Some("1010103"),
            Some("2000100000"),
            None
        ]
    );
    assert!(grid.slot(3).unwrap().current_product);

    // Clicking a cleared slot reads "" and clears the row's Pos column, then
    // re-updates (no insertion).
    let outcome = check_warehouse_click(
        &mut grid,
        10,
        Some(0),
        &mut rows,
        "501954",
        payload(),
        "2000100000",
        0,
        &text,
        &default_lookup,
    )
    .expect("cleared slot still matches MENUARR[10]");
    assert_eq!(outcome.value, "");
    assert!(outcome.row_updated);
    assert_eq!(rows[0].pos, "");
    let slot_guids: Vec<Option<&str>> = (0..5)
        .map(|index| grid.slot(index).map(|slot| slot.product_guid.as_str()))
        .collect();
    assert_eq!(
        slot_guids,
        vec![
            Some("1010101"),
            Some("1010102"),
            Some("1010103"),
            Some("2000100000"),
            None
        ]
    );

    // Out-of-range slot index does not match any $MENUARR[$Z] (None).
    rows[0].pos = "unchanged".to_owned();
    assert!(
        check_warehouse_click(
            &mut grid,
            20,
            Some(0),
            &mut rows,
            "501954",
            payload(),
            "2000100000",
            0,
            &text,
            &default_lookup,
        )
        .is_none()
    );
    assert_eq!(rows[0].pos, "unchanged");

    // No selected row: rows stay untouched, UPDATE still runs with empty Pos.
    let outcome = check_warehouse_click(
        &mut grid,
        0,
        None,
        &mut rows,
        "501954",
        payload(),
        "2000100000",
        0,
        &text,
        &default_lookup,
    )
    .expect("slot 0 matches");
    assert_eq!(outcome.value, "1010101");
    assert!(!outcome.row_updated);
    assert_eq!(rows[0].pos, "unchanged");

    // Missing list file notice is propagated through the update outcome.
    let mut fresh = WarehouseGrid::new();
    let mut fresh_rows = vec![WarehouseRow {
        list: "Raw".to_owned(),
        id: "501958".to_owned(),
        pos: String::new(),
    }];
    let outcome = check_warehouse_click(
        &mut fresh,
        0,
        Some(0),
        &mut fresh_rows,
        "501958",
        WarehouseListPayload::MissingFile("501958 [Raw].xml".into()),
        "CUR",
        0,
        &text,
        &default_lookup,
    )
    .expect("slot 0 matches even on an unpainted grid");
    assert_eq!(outcome.value, "");
    assert_eq!(
        outcome.update.notice.as_deref(),
        Some("error: missing list file\r\n501958 [Raw].xml")
    );
    assert_eq!(fresh_rows[0].pos, "");
}
