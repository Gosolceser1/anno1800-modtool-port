use super::*;

// ---------------------------------------------------------------------------
// LOADTRADEROUTE / SAVETRADEROUTE / 0Global mod
// ---------------------------------------------------------------------------

#[test]
fn trade_route_settings_roundtrip_and_validation() {
    let defaults = TradeRouteSettings::default();
    assert_eq!(defaults.to_data_string(), "50;8;400;1;40;28;5000;5000;1");
    assert!(defaults.auto_adjust_ship_cargo);
    assert_eq!(
        TradeRouteSettings::from_data_string("50;8;400;1;40;28;5000;5000;1").unwrap(),
        defaults
    );
    let settings = route_settings();
    assert_eq!(settings.to_data_string(), "77;9;450;2;55;30;5100;5200;0");
    assert_eq!(
        TradeRouteSettings::from_data_string(" 77 ; 9 ; 450 ; 2 ; 55 ; 30 ; 5100 ; 5200 ; 0 ")
            .unwrap(),
        settings
    );
    assert!(
        TradeRouteSettings::from_data_string("77;9;450;2;55;30;5100;5200;1")
            .unwrap()
            .auto_adjust_ship_cargo
    );

    for bad in [
        "",
        "50;8;400;1;40;28;5000;5000",
        "50;8;400;1;40;28;5000;5000;1;9",
        "50;8;400;1;40;28;5000;5000;2",
        "50;8;400;1;40;28;5000;5000;yes",
        "50;8;400;1;40;28;5000;5000;",
        "50;8;400;1;40;28;5000;abc;1",
        "50;8;-400;1;40;28;5000;5000;1",
        "50;8;400;1;40;28;5000;5000;1;",
    ] {
        assert!(
            matches!(
                TradeRouteSettings::from_data_string(bad),
                Err(DocklandsError::InvalidTradeRouteData { .. })
            ),
            "data {bad:?} must be rejected"
        );
    }
}

#[test]
fn traderoute_document_has_the_legacy_operations_and_fixed_field_names() {
    let settings = route_settings();
    let doc = build_traderoute_document(&settings).unwrap();
    let ops = modop_summaries(&doc);
    let prefix = "/Values/TradeRouteFeature/TransportationTypes/";
    let data = settings.to_data_string();
    assert_eq!(
        ops.len(),
        13,
        "auto_adjust_ship_cargo=false emits 13 ModOps"
    );
    let expected: Vec<ModOpSummary> = vec![
        (
            "replace".to_owned(),
            "140011".to_owned(),
            format!("{prefix}Normal/MaxGoodTransferAmount"),
            vec![
                ("MaxGoodTransferAmount".to_owned(), "77".to_owned()),
                ("ModTool".to_owned(), data.clone()),
            ],
        ),
        (
            "replace".to_owned(),
            "140011".to_owned(),
            format!("{prefix}Normal/MaxTradeActionsPerStation"),
            vec![("MaxTradeActionsPerStation".to_owned(), "9".to_owned())],
        ),
        (
            "replace".to_owned(),
            "140011".to_owned(),
            format!("{prefix}Normal/DefaultGoodTransferAmount"),
            vec![("DefaultGoodTransferAmount".to_owned(), "77".to_owned())],
        ),
        (
            "replace".to_owned(),
            "140011".to_owned(),
            format!("{prefix}Mail/MaxGoodTransferAmount"),
            vec![("MaxGoodTransferAmount".to_owned(), "77".to_owned())],
        ),
        (
            "replace".to_owned(),
            "140011".to_owned(),
            format!("{prefix}Mail/DefaultGoodTransferAmount"),
            vec![("DefaultGoodTransferAmount".to_owned(), "77".to_owned())],
        ),
        (
            "replace".to_owned(),
            "140011".to_owned(),
            format!("{prefix}Mail/MaxTradeActionsPerStation"),
            vec![("MaxTradeActionsPerStation".to_owned(), "9".to_owned())],
        ),
        (
            "replace".to_owned(),
            "140011".to_owned(),
            format!("{prefix}Oil/MaxGoodTransferAmount"),
            vec![("MaxGoodTransferAmount".to_owned(), "450".to_owned())],
        ),
        (
            "replace".to_owned(),
            "140011".to_owned(),
            format!("{prefix}Oil/DefaultGoodTransferAmount"),
            vec![("DefaultGoodTransferAmount".to_owned(), "450".to_owned())],
        ),
        (
            "replace".to_owned(),
            "140011".to_owned(),
            format!("{prefix}Oil/MaxTradeActionsPerStation"),
            vec![("MaxTradeActionsPerStation".to_owned(), "2".to_owned())],
        ),
        (
            "replace".to_owned(),
            "140011".to_owned(),
            format!("{prefix}Charter/MaxGoodTransferAmount"),
            vec![("MaxGoodTransferAmount".to_owned(), "55".to_owned())],
        ),
        (
            "replace".to_owned(),
            "100660".to_owned(),
            "/Values/ItemContainer/StackLimit".to_owned(),
            vec![("StackLimit".to_owned(), "55".to_owned())],
        ),
        (
            "replace".to_owned(),
            "2001241".to_owned(),
            "/Values/BuildingBaseTiles/HarbourConstructionAreaRadius".to_owned(),
            vec![("HarbourConstructionAreaRadius".to_owned(), "30".to_owned())],
        ),
        (
            "add".to_owned(),
            String::new(),
            "//Asset[./Template='Profile_3rdParty']/Values/Trader".to_owned(),
            vec![
                ("TraderItemRerollCosts".to_owned(), "5100".to_owned()),
                ("TraderItemRerollCostIncrease".to_owned(), "5200".to_owned()),
            ],
        ),
    ];
    assert_eq!(ops, expected);
    // Regression: the original wrote TraderItemRerollCostIncrease twice.
    let profile_children: Vec<&str> = doc
        .descendants_named(doc.root_element().unwrap(), "ModOp")
        .filter(|op| {
            doc.attr(*op, "Path")
                .is_some_and(|path| path.contains("Profile_3rdParty"))
        })
        .flat_map(|op| {
            doc.children_named(op, "TraderItemRerollCostIncrease")
                .collect::<Vec<_>>()
        })
        .map(|_| "TraderItemRerollCostIncrease")
        .collect();
    assert_eq!(profile_children.len(), 1);
    let profile = doc
        .descendants_named(doc.root_element().unwrap(), "ModOp")
        .find(|op| {
            doc.attr(*op, "Path")
                .is_some_and(|path| path.contains("Profile_3rdParty"))
        })
        .unwrap();
    assert!(doc.child(profile, "TraderItemRerollCosts").is_some());
    assert_eq!(
        doc.children_named(profile, "TraderItemRerollCostIncrease")
            .count(),
        1
    );
    // `ModOpsDocument` requires a GUID attribute on every ModOp, while the
    // original `SAVETRADEROUTE` writes the Profile/Trader and ship operations
    // with only Type + Path. The port preserves that legacy shape, so the only
    // validation findings are the expected MissingGuid errors on those ops.
    let parsed = modtool_mods::ModOpsDocument::parse(&doc.to_string()).unwrap();
    let errors: Vec<_> = parsed.errors().collect();
    assert_eq!(errors.len(), 1, "errors: {errors:?}");
    assert!(
        errors
            .iter()
            .all(|issue| issue.code == modtool_mods::IssueCode::MissingGuid)
    );

    // auto_adjust_ship_cargo=true appends the six StackLimit operations.
    let auto_settings = TradeRouteSettings {
        auto_adjust_ship_cargo: true,
        ..route_settings()
    };
    let doc = build_traderoute_document(&auto_settings).unwrap();
    let ops = modop_summaries(&doc);
    assert_eq!(ops.len(), 19);
    let ship = "//Asset[./Template[contains(., 'Ship')]]/Values/ItemContainer";
    let fixed = "//Asset[./Template[contains(., 'Ship')] and (../Values/ItemContainer[FixedSlotContent>'0'])]/Values/ItemContainer";
    let appended: Vec<ModOpSummary> = vec![
        (
            "add".to_owned(),
            String::new(),
            ship.to_owned(),
            vec![("StackLimit".to_owned(), "999".to_owned())],
        ),
        (
            "remove".to_owned(),
            String::new(),
            format!("{ship}/StackLimit"),
            vec![],
        ),
        (
            "add".to_owned(),
            String::new(),
            ship.to_owned(),
            vec![("StackLimit".to_owned(), "77".to_owned())],
        ),
        (
            "add".to_owned(),
            String::new(),
            fixed.to_owned(),
            vec![("StackLimit".to_owned(), "999".to_owned())],
        ),
        (
            "remove".to_owned(),
            String::new(),
            format!("{fixed}/StackLimit"),
            vec![],
        ),
        (
            "add".to_owned(),
            String::new(),
            fixed.to_owned(),
            vec![("StackLimit".to_owned(), "450".to_owned())],
        ),
    ];
    assert_eq!(&ops[13..], &appended[..]);
    assert_eq!(
        ops[0].3[1],
        (
            "ModTool".to_owned(),
            "77;9;450;2;55;30;5100;5200;1".to_owned()
        )
    );
    // The original used Type="Remove"; the port writes canonical "remove".
    assert!(ops.iter().any(|op| op.0 == "remove"));
    assert!(!ops.iter().any(|op| op.0 == "Remove"));
    let parsed = modtool_mods::ModOpsDocument::parse(&doc.to_string()).unwrap();
    let errors: Vec<_> = parsed.errors().collect();
    assert_eq!(errors.len(), 7, "errors: {errors:?}");
    assert!(
        errors
            .iter()
            .all(|issue| issue.code == modtool_mods::IssueCode::MissingGuid)
    );
}

#[test]
fn load_and_save_traderoute_files_and_0global_mod() {
    let temp = scratch_dir();
    let root = temp.path().join("app");
    let path = trade_route_path(&root.join("new_mods"), true);
    assert_eq!(
        path,
        root.join("new_mods")
            .join("_0Global")
            .join("data")
            .join("config")
            .join("export")
            .join("main")
            .join("asset")
            .join("assets.xml")
    );
    assert_eq!(
        trade_route_path(&root.join("new_mods"), false),
        root.join("new_mods")
            .join("0Global")
            .join("data")
            .join("config")
            .join("export")
            .join("main")
            .join("asset")
            .join("assets.xml")
    );

    // Missing file → no saved settings.
    assert_eq!(load_traderoute(&path).unwrap(), None);

    // Save with auto=false, then with auto=true; both round-trip.
    let mut settings = route_settings();
    save_traderoute(&path, &settings).unwrap();
    assert_eq!(load_traderoute(&path).unwrap(), Some(settings.clone()));
    let raw = read_text(&path);
    assert!(raw.contains(&format!("<data>{}</data>", settings.to_data_string())));
    assert!(raw.contains(
        "<ModOp Type=\"replace\" GUID=\"100660\" Path=\"/Values/ItemContainer/StackLimit\">"
    ));
    assert!(!raw.contains("Type=\"Remove\""));
    settings.auto_adjust_ship_cargo = true;
    save_traderoute(&path, &settings).unwrap();
    assert_eq!(load_traderoute(&path).unwrap(), Some(settings.clone()));
    assert!(read_text(&path).contains("77;9;450;2;55;30;5100;5200;1"));
    assert!(read_text(&path).contains("<StackLimit>999</StackLimit>"));
    let parsed = parse_file(&path);
    assert_eq!(
        parsed
            .descendants_named(parsed.root_element().unwrap(), "ModOp")
            .count(),
        19
    );

    // No ModTool/data or empty data → None (no saved settings).
    write_text(
        &path,
        "<ModOps><ModOp Type=\"add\" Path=\"/\"><Other/></ModOp></ModOps>",
    );
    assert_eq!(load_traderoute(&path).unwrap(), None);
    write_text(
        &path,
        "<ModOps><ModOp Type=\"add\" Path=\"/\"><ModTool><data>   </data></ModTool></ModOp></ModOps>",
    );
    assert_eq!(load_traderoute(&path).unwrap(), None);

    // Malformed data strings are errors (legacy silently said "no settings").
    write_text(
        &path,
        "<ModOps><ModOp Type=\"add\" Path=\"/\"><ModTool><data>1;2;3</data></ModTool></ModOp></ModOps>",
    );
    assert!(matches!(
        load_traderoute(&path),
        Err(DocklandsError::InvalidTradeRouteData { .. })
    ));
    write_text(
        &path,
        "<ModOps><ModOp Type=\"add\" Path=\"/\"><ModTool><data>50;8;400;1;40;28;5000;5000;9</data></ModTool></ModOp></ModOps>",
    );
    assert!(matches!(
        load_traderoute(&path),
        Err(DocklandsError::InvalidTradeRouteData { .. })
    ));
    write_text(&path, "<ModOps><broken>");
    assert!(matches!(
        load_traderoute(&path),
        Err(DocklandsError::MalformedXml { .. })
    ));

    // BTSAVETRADE's 0Global mod folder with tag and assets.
    let mods_root = temp.path().join("mods");
    let outcome = save_traderoute_mod(&mods_root, true, &settings, false).unwrap();
    assert_eq!(outcome.package_dir, mods_root.join("_0Global"));
    assert_eq!(outcome.assets_path, trade_route_path(&mods_root, true));
    assert_eq!(
        outcome.tag_path,
        mods_root.join("_0Global").join("modtool.tag")
    );
    assert_eq!(
        read_text(&outcome.tag_path),
        "[ModTool]\r\nGlobal Settings\r\n"
    );
    assert_eq!(
        load_traderoute(&outcome.assets_path).unwrap(),
        Some(settings.clone())
    );
    assert!(matches!(
        save_traderoute_mod(&mods_root, true, &settings, false),
        Err(DocklandsError::ModExists(_))
    ));
    let outcome = save_traderoute_mod(&mods_root, true, &settings, true).unwrap();
    assert_eq!(outcome.package_dir, mods_root.join("_0Global"));
    // modtool_first=false uses the 0Global folder without underscore.
    let outcome = save_traderoute_mod(&mods_root, false, &settings, false).unwrap();
    assert_eq!(outcome.package_dir, mods_root.join("0Global"));
}
