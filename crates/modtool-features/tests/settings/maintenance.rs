use super::*;

// ---------------------------------------------------------------------------
// UPDATEMAINTENANCE and the EditorFiles\_tAll asset lookup
// ---------------------------------------------------------------------------

#[test]
fn tall_assets_lookup_is_deterministic_and_reads_maintenance_stack_and_slots() {
    let temp = scratch();
    let app = temp.path().join("app");
    let dir = app.join("EditorFiles").join("_tAll");
    write_file(
        &dir.join("101121 [Trade Ship].xml"),
        "<Asset><Template>Ship</Template><Values><ItemContainer><SlotCount>4</SlotCount></ItemContainer><ShipMaintenance><Maintenance>250</Maintenance></ShipMaintenance></Values></Asset>",
    );
    write_file(
        &dir.join("101121 [Trade Ship _MOD].xml"),
        "<Asset><Template>Ship</Template><Values><ItemContainer><SlotCount>6</SlotCount></ItemContainer><ShipMaintenance><Maintenance>999</Maintenance></ShipMaintenance></Values></Asset>",
    );
    write_file(
        &dir.join("100438 [Ship].xml"),
        "<Asset><Template>Ship</Template><Values><ShipMaintenance><Maintenance>125</Maintenance></ShipMaintenance></Values></Asset>",
    );
    write_file(
        &dir.join("100437 [Ship].xml"),
        "<Asset><Template>Ship</Template><Values><ShipMaintenance><Maintenance>50</Maintenance></ShipMaintenance></Values></Asset>",
    );
    write_file(
        &dir.join("1010196 [Product].xml"),
        "<Asset><Template>Product</Template><Values><Item><MaxStackSize>50</MaxStackSize></Item></Values></Asset>",
    );
    write_file(
        &dir.join("1010196 [Product _MOD].xml"),
        "<Asset><Template>Product</Template><Values><Item><MaxStackSize>25</MaxStackSize></Item></Values></Asset>",
    );
    write_file(
        &dir.join("1200001 [ZeroStack].xml"),
        "<Asset><Values><Item><MaxStackSize>0</MaxStackSize></Item></Values></Asset>",
    );
    write_file(
        &dir.join("555 [NoMaintenance].xml"),
        "<Asset><Values /></Asset>",
    );
    write_file(&dir.join("999 [Broken].xml"), b"\x00\x01\x02not xml");
    write_file(
        &dir.join("1011210 [Other].xml"),
        "<Asset><Values><ShipMaintenance><Maintenance>7</Maintenance></ShipMaintenance></Values></Asset>",
    );

    let assets = TAllAssets::new(&app);
    assert_eq!(assets.dir, dir);
    assert!(!assets.prefer_mods);
    let modified_assets = assets.clone().with_prefer_mods(true);

    // FILENAMEFROMID: plain file wins by default, `_MOD].xml` when preferred.
    let plain = assets.find_asset_file("101121").expect("plain ship file");
    assert_eq!(plain.file_name().unwrap(), "101121 [Trade Ship].xml");
    let modified = modified_assets
        .find_asset_file("101121")
        .expect("modified ship file");
    assert_eq!(
        modified.file_name().unwrap(),
        "101121 [Trade Ship _MOD].xml"
    );
    // GUIDs are normalized like `String(Int($ID))`, so leading zeros work.
    assert_eq!(
        assets
            .find_asset_file("00101121")
            .unwrap()
            .file_name()
            .unwrap(),
        "101121 [Trade Ship].xml"
    );
    // Prefix boundary: `1011210` is a different asset.
    assert_eq!(
        assets
            .find_asset_file("1011210")
            .unwrap()
            .file_name()
            .unwrap(),
        "1011210 [Other].xml"
    );
    assert_eq!(
        assets.find_asset_file("1011210").unwrap(),
        modified_assets.find_asset_file("1011210").unwrap()
    );
    assert!(assets.find_asset_file("10112").is_none());
    assert!(assets.find_asset_file("").is_none());
    assert!(assets.find_asset_file("   ").is_none());
    assert!(assets.find_asset_file("424242").is_none());

    // UPDATEMAINTENANCE reads //ShipMaintenance/Maintenance.
    assert_eq!(assets.ship_maintenance("101121"), Some(250));
    assert_eq!(modified_assets.ship_maintenance("101121"), Some(999));
    assert_eq!(assets.ship_maintenance("100438"), Some(125));
    assert_eq!(assets.ship_maintenance("100437"), Some(50));
    assert_eq!(assets.ship_maintenance("555"), None);
    assert_eq!(assets.ship_maintenance("999"), None);
    assert_eq!(assets.ship_maintenance("424242"), None);

    // Cargo slot lookups used by the cargo editor.
    assert_eq!(assets.item_max_stack_size("1010196"), 50);
    assert_eq!(modified_assets.item_max_stack_size("1010196"), 25);
    assert_eq!(assets.item_max_stack_size("1200001"), 1, "zero means 1");
    assert_eq!(assets.item_max_stack_size("101121"), 1, "missing means 1");
    assert_eq!(assets.item_max_stack_size("999"), 1);
    assert_eq!(assets.item_max_stack_size("424242"), 1);

    assert_eq!(assets.ship_slot_count("101121"), Some(4));
    assert_eq!(modified_assets.ship_slot_count("101121"), Some(6));
    assert_eq!(assets.ship_slot_count("100438"), None);
    assert_eq!(assets.ship_slot_count("999"), None);
    assert_eq!(assets.ship_slot_count("424242"), None);

    // Default fleet rows: 101121 + 100438 + 100438 and 101121 + 100437 x2.
    let state = reset_global();
    assert_eq!(
        state.maintenance(FleetKind::TradeFleet, &assets),
        250 + 125 + 125
    );
    assert_eq!(
        state.maintenance(FleetKind::WarFleet, &assets),
        250 + 50 + 50
    );
    assert_eq!(state.maintenance(FleetKind::OneShip, &assets), 250);
    assert_eq!(
        state.maintenance(FleetKind::TradeFleet, &modified_assets),
        999 + 125 + 125
    );
    assert_eq!(
        state.maintenance(FleetKind::WarFleet, &modified_assets),
        999 + 50 + 50
    );
    assert_eq!(state.maintenance(FleetKind::OneShip, &modified_assets), 999);

    // Direct UPDATEMAINTENANCE: missing lookups contribute 0, GUIDs are
    // trimmed, and the sum saturates instead of overflowing.
    let fleet = FleetList {
        kind: FleetKind::TradeFleet,
        rows: vec![FleetRow::new(" A "), FleetRow::new("B"), FleetRow::new("C")],
    };
    assert_eq!(
        update_maintenance(&fleet, |guid| match guid {
            "A" => Some(10),
            "B" => None,
            "C" => Some(5),
            _ => None,
        }),
        15
    );
    let huge = FleetList {
        kind: FleetKind::OneShip,
        rows: vec![FleetRow::new("A"), FleetRow::new("B")],
    };
    assert_eq!(
        update_maintenance(&huge, |_| Some(u32::MAX)),
        u32::MAX,
        "saturating sum"
    );
    assert_eq!(
        update_maintenance(&FleetList::default_for(FleetKind::OneShip), |_| None),
        0
    );
    let custom_fleet = FleetList {
        kind: FleetKind::OneShip,
        rows: vec![FleetRow::new("101121")],
    };
    let mut state = reset_global();
    state.one_ship = custom_fleet;
    assert_eq!(
        state.maintenance_with(FleetKind::OneShip, |guid| (guid == "101121").then_some(77)),
        77
    );
}
