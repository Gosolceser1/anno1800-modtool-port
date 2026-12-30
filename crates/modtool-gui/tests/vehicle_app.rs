//! End-to-end tests for the native Vehicle (ship) editor application
//! (`VehicleApp`): real Win32 form, real 289 MB retail catalog binding,
//! 1:1 model -> form sync, live edits, clone and ModOps XML export.
//!
//! Each test loads the retail catalog once (debug load ≈ 15 s).

use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use modtool_core::Document;
use modtool_core::asset_xml::NodeId;
use modtool_features::editors_objects::CostItem;
use modtool_gui::app::{EditorKind, LaunchOptions};
use modtool_gui::product::TriggerMode;
use modtool_gui::vehicle_app::VehicleApp;

/// Serialize the catalog-heavy tests: one 96,102-asset DOM at a time keeps
/// the peak memory at a single loaded catalog instead of one per test thread.
static HEAVY: Mutex<()> = Mutex::new(());

fn heavy_lock() -> MutexGuard<'static, ()> {
    HEAVY
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Start the Vehicle editor on `guid`, wait for the async bind and return the
/// still open app (`exit_after_bind` quits `run_loop` right after binding).
fn load_vehicle(guid: &str, dump_report: Option<&Path>, auto_save: Option<&Path>) -> VehicleApp {
    let opts = LaunchOptions {
        editor: EditorKind::Vehicle,
        guid: Some(guid.to_owned()),
        exit_after_bind: true,
        dump_report: dump_report.map(Path::to_path_buf),
        auto_save: auto_save.map(Path::to_path_buf),
        auto_close_ms: Some(180_000),
        ..Default::default()
    };
    let mut app = VehicleApp::new(opts).expect("VehicleApp is created");
    assert_eq!(
        app.run_loop(),
        None,
        "binding never requests another editor"
    );
    assert!(
        app.test_state().is_some(),
        "catalog + vehicle were bound (report: {:?})",
        dump_report.map(|p| std::fs::read_to_string(p)
            .unwrap_or_default()
            .chars()
            .take(600)
            .collect::<String>())
    );
    app
}

/// Value of one `key: value` report line (first match).
fn report_line<'a>(report: &'a str, key: &str) -> &'a str {
    let prefix = format!("{key}: ");
    report
        .lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .unwrap_or_else(|| panic!("report has no line `{key}: ...`"))
}

fn text_of(doc: &Document, node: NodeId, path: &[&str]) -> Option<String> {
    let target = if path.is_empty() {
        node
    } else {
        doc.find_path(node, path)?
    };
    doc.text_content(target).map(|text| text.into_owned())
}

struct ExportDoc {
    doc: Document,
    root: NodeId,
    modop: NodeId,
    asset: NodeId,
}

fn parse_export(path: &Path) -> ExportDoc {
    let xml = std::fs::read_to_string(path).expect("export file exists");
    assert!(
        xml.contains("<!-- Author: Pogobuckel -->"),
        "export header missing: {}",
        &xml[..xml.len().min(300)]
    );
    let doc = Document::parse(&xml).expect("export is well-formed XML");
    let root = doc.root_element().expect("ModOps root");
    assert_eq!(doc.name(root), Some("ModOps"));
    let modop = doc.child(root, "ModOp").expect("first ModOp");
    let asset = doc.child(modop, "Asset").expect("Asset inside ModOp");
    ExportDoc {
        doc,
        root,
        modop,
        asset,
    }
}

#[test]
fn vehicle_binds_schooner_and_dumps_report() {
    let _heavy = heavy_lock();
    let tmp = tempfile::tempdir().expect("tempdir");
    let report_path = tmp.path().join("vehicle-report.txt");
    let app = load_vehicle("100438", Some(&report_path), None);
    let form = app.test_form();
    // Bound GUI state (real Win32 controls).
    assert_eq!(form.text("$IGUID"), "100438");
    assert_eq!(form.text("$INAME"), "Schooner");
    assert_eq!(form.text("$IGUID_D"), "1083");
    assert_eq!(form.text("$LBAPPTITLE"), "");
    assert_eq!(
        form.text("$IDESC"),
        "A small and agile trade ship, with a small cargo capacity."
    );
    assert_eq!(form.text("$BTTEMPLATE"), "TradeShip");
    assert_eq!(form.text("$INUMITEMSLOTS"), "1");
    assert_eq!(form.text("$INUMCARGOSLOTS"), "2");
    assert_eq!(form.text("$ICARGOSTACK"), "50");
    assert_eq!(form.text("$IMAINTENANCE"), "15");
    assert_eq!(form.text("$IINFLUENCE"), "2");
    assert_eq!(form.text("$ICRAFTINGTIME"), "180");
    assert_eq!(form.text("$IFIXEDCARGOGUID"), "");
    assert_eq!(form.text("$BTFIXEDCARGO"), "All");
    assert_eq!(form.text("$VEHICLEPROPERTIES[0]"), "4.4");
    assert_eq!(form.text("$VEHICLEPROPERTIES[1]"), "2");
    assert_eq!(form.text("$VEHICLEPROPERTIES[4]"), "75");
    assert_eq!(form.text("$VEHICLEPROPERTIES[6]"), "-35");
    assert_eq!(form.text("$VEHICLEPROPERTIES[7]"), "0.5");
    assert_eq!(form.text("$VEHICLEPROPERTIES[8]"), "1.8");
    assert_eq!(form.text("$VEHICLEPROPERTIES[3]"), "4");
    assert_eq!(form.text("$VEHICLEPROPERTIES[2]"), "4");
    assert_eq!(form.text("$VEHICLEPROPERTIES[5]"), "");
    assert_eq!(form.text("$ATTACKABLEPROPERTIES[0]"), "1000");
    assert_eq!(form.text("$ATTACKABLEPROPERTIES[1]"), "0.833");
    assert_eq!(form.text("$ATTACKABLEPROPERTIES[2]"), "");
    assert_eq!(form.text("$ATTACKABLEPROPERTIES[3]"), "150");
    assert_eq!(form.text("$ATTACKABLEPROPERTIES[4]"), "60");
    assert_eq!(form.text("$ATTACKABLEPROPERTIES[5]"), "");
    for index in 0..8 {
        assert_eq!(form.text(&format!("$ATTACKERPROPERTIES[{index}]")), "");
    }
    assert_eq!(form.text("$IAMOUNT1"), "20");
    assert_eq!(form.text("$IAMOUNT2"), "10");
    assert_eq!(form.text("$IAMOUNT3"), "");
    assert_eq!(form.text("$IAMOUNT4"), "");
    assert_eq!(form.text("$IINGREDIENTGUID1"), "1010196");
    assert_eq!(form.text("$IINGREDIENTGUID2"), "1010210");
    assert_eq!(form.text("$IINGREDIENTGUID3"), "");
    assert_eq!(form.text("$IINGREDIENTGUID4"), "");
    assert_eq!(form.text("$IINGREDIENTGUID5"), "");
    assert_eq!(form.text("$IINGREDIENTGUID6"), "");
    assert_eq!(form.text("$IEXPBASEMORALE"), "10");
    assert_eq!(form.text("$BTEXP1"), "Naval Power");
    assert_eq!(form.text("$IEXP1"), "");
    assert_eq!(form.text("$IEXPGUID1"), "Might");
    assert_eq!(form.text("$BTEXP2"), "Navigation");
    assert_eq!(form.text("$IEXP2"), "20");
    assert_eq!(form.text("$IEXPGUID2"), "Navigation");
    assert_eq!(form.text("$BTEXP4"), "Sailing Ship");
    assert_eq!(form.text("$IEXP4"), "1");
    assert_eq!(form.text("$IEXPGUID4"), "PerkSailingShip");
    assert_eq!(form.text("$BTEXP5"), "");
    assert_eq!(form.text("$IEXP5"), "");
    assert_eq!(form.text("$IEXPGUID5"), "");
    // Skins ListView rows [text, guid].
    assert_eq!(form.listview_count("$LSKINS"), 2);
    assert_eq!(form.listview_cell("$LSKINS", 0, 1), "133393");
    assert_eq!(form.listview_cell("$LSKINS", 1, 1), "133404");
    assert_eq!(form.listview_cell("$LSKINS", 0, 0), "133393");
    // Checkboxes / combos / projectile / trade defaults / auto cargo.
    assert!(!form.is_checked("$CSHIPSELECTABLE"));
    assert!(form.is_checked("$CSHIPMULTISELECTABLE"));
    assert!(!form.is_checked("$CSPECIALMOVEMENTTYPE"));
    assert_eq!(form.combo_selected("$CMESHPLACEMENT"), Some(1));
    assert_eq!(form.combo_selected("$CPATHPLANNERLAYER"), Some(1));
    assert_eq!(form.comboex_count("$CPROJECTILE"), 17);
    assert_eq!(form.comboex_selected("$CPROJECTILE"), None);
    assert_eq!(form.text("$TRADEROUTEPROPERTIES[0]"), "50");
    assert_eq!(form.text("$TRADEROUTEPROPERTIES[1]"), "8");
    assert_eq!(form.text("$TRADEROUTEPROPERTIES[2]"), "400");
    assert_eq!(form.text("$TRADEROUTEPROPERTIES[3]"), "1");
    assert_eq!(form.text("$TRADEROUTEPROPERTIES[4]"), "40");
    assert_eq!(form.text("$IHARBOURRANGE"), "28");
    assert_eq!(form.text("$TRADERREROLLCOSTBASE"), "5000");
    assert_eq!(form.text("$TRADERREROLLCOSTINCREASE"), "5000");
    assert!(form.is_checked("$AUTOSHIPCARGO"));
    assert!(form.is_checked("$CTRIGGERTRUE"));
    assert!(!form.is_checked("$CTRIGGERPOPULATION"));
    assert!(!form.is_checked("$CTRIGGEROBJECT"));
    assert!(!form.is_checked("$CTRIGGERUNLOCK"));
    assert!(!form.is_enabled_var("$ITRIGGERUNHIDEPOPULATION"));
    assert!(!form.is_enabled_var("$ITRIGGERUNHIDEOBJECT"));

    // --dump-report evidence.
    let report = std::fs::read_to_string(&report_path).expect("report written");
    assert_eq!(report_line(&report, "editor"), "Vehicle (Vehicle)");
    assert_eq!(report_line(&report, "language"), "English");
    assert_eq!(report_line(&report, "assets_loaded"), "true");
    assert_eq!(report_line(&report, "catalog_assets"), "96102");
    assert_eq!(report_line(&report, "guid"), "100438");
    assert_eq!(report_line(&report, "name"), "Schooner");
    assert_eq!(
        report_line(&report, "description"),
        "A small and agile trade ship, with a small cargo capacity."
    );
    assert_eq!(report_line(&report, "description_guid"), "1083");
    assert_eq!(report_line(&report, "template"), "TradeShip");
    assert_eq!(
        report_line(&report, "model_filename"),
        "Some(\"data/graphics/vehicle/schooner/schooner.cfg\")"
    );
    // GETMODELID: the first ship with this model file.
    assert_eq!(report_line(&report, "model_guid"), "100438");
    assert_eq!(report_line(&report, "model_label"), "Schooner");
    assert_eq!(report_line(&report, "fixed_cargo_label"), "All");
    assert_eq!(
        report_line(&report, "projectile"),
        "asset=None selected=None"
    );
    assert_eq!(report_line(&report, "selectable"), "None checkbox=false");
    assert_eq!(
        report_line(&report, "multi_selectable"),
        "Some(true) checkbox=true"
    );
    assert_eq!(report_line(&report, "air_constant_height"), "false");
    assert_eq!(
        report_line(&report, "mesh_placement"),
        "Some(\"OnWaterSlope\")"
    );
    assert_eq!(
        report_line(&report, "path_planner_layer"),
        "Some(\"Water\")"
    );
    assert_eq!(report_line(&report, "socket_count"), "Some(\"1\")");
    assert_eq!(report_line(&report, "slot_count"), "Some(\"2\")");
    assert_eq!(report_line(&report, "stack_limit"), "Some(\"50\")");
    assert_eq!(report_line(&report, "fixed_slot_content"), "None");
    assert_eq!(report_line(&report, "ship_maintenance"), "Some(\"15\")");
    assert_eq!(report_line(&report, "influence_cost_points"), "Some(\"2\")");
    assert_eq!(
        report_line(&report, "influence_cost_type"),
        "Some(\"TradeShip\")"
    );
    assert_eq!(
        report_line(&report, "crafting_time_seconds"),
        "Some(\"180\")"
    );
    assert_eq!(
        report_line(&report, "walking.forward_speed"),
        "Some(\"4.4\")"
    );
    assert_eq!(report_line(&report, "walking.acceleration"), "Some(\"2\")");
    assert_eq!(report_line(&report, "walking.deceleration"), "Some(\"4\")");
    assert_eq!(report_line(&report, "walking.turn_radius"), "Some(\"4\")");
    assert_eq!(report_line(&report, "walking.turn_speed"), "Some(\"75\")");
    assert_eq!(report_line(&report, "walking.turn_speed_in_place"), "None");
    assert_eq!(
        report_line(&report, "walking.leaning_max_angle"),
        "Some(\"-35\")"
    );
    assert_eq!(
        report_line(&report, "walking.wind_min_slowdown_factor"),
        "Some(\"0.5\")"
    );
    assert_eq!(
        report_line(&report, "walking.wind_max_speedup_factor"),
        "Some(\"1.8\")"
    );
    for (name, expected) in [
        ("attack_range", "None"),
        ("line_of_sight_range", "None"),
        ("reload_time", "None"),
        ("base_damage", "None"),
        ("accuracy_base", "None"),
        ("accuracy_increase_over_distance", "None"),
        ("accuracy_speed_decay", "None"),
        ("projectile_count", "None"),
    ] {
        assert_eq!(
            report_line(&report, &format!("attacker.{name}")),
            expected,
            "attacker.{name}"
        );
    }
    assert_eq!(
        report_line(&report, "attackable.maximum_hit_points"),
        "Some(\"1000\")"
    );
    assert_eq!(
        report_line(&report, "attackable.self_heal_per_heal_tick"),
        "Some(\"0.833\")"
    );
    assert_eq!(report_line(&report, "attackable.accuracy_width"), "None");
    assert_eq!(
        report_line(&report, "attackable.alert_range"),
        "Some(\"150\")"
    );
    assert_eq!(
        report_line(&report, "attackable.self_heal_paused_time_if_attacked"),
        "Some(\"60\")"
    );
    assert_eq!(
        report_line(&report, "attackable.can_be_attacked_by_player"),
        "None"
    );
    assert_eq!(
        report_line(&report, "costs"),
        "[\"1010196+20\", \"1010210+10\"]"
    );
    assert_eq!(report_line(&report, "maintenances"), "[]");
    assert_eq!(report_line(&report, "skins"), "[\"133393\", \"133404\"]");
    assert_eq!(
        report_line(&report, "expedition.base_morale"),
        "Some(\"10\")"
    );
    assert_eq!(
        report_line(&report, "expedition_row.0"),
        "label=\"Naval Power\" amount=\"\" guid=\"Might\""
    );
    assert_eq!(
        report_line(&report, "expedition_row.1"),
        "label=\"Navigation\" amount=\"20\" guid=\"Navigation\""
    );
    assert_eq!(
        report_line(&report, "expedition_row.2"),
        "label=\"Trade Ship\" amount=\"1\" guid=\"PerkTradeShip\""
    );
    assert_eq!(
        report_line(&report, "expedition_row.3"),
        "label=\"Sailing Ship\" amount=\"1\" guid=\"PerkSailingShip\""
    );
    assert_eq!(
        report_line(&report, "expedition_row.4"),
        "label=\"\" amount=\"\" guid=\"\""
    );
    assert_eq!(
        report_line(&report, "expedition_row.5"),
        "label=\"\" amount=\"\" guid=\"\""
    );
    assert_eq!(
        report_line(&report, "trade.max_good_transfer_amount_normal"),
        "50"
    );
    assert_eq!(
        report_line(&report, "trade.max_trade_actions_per_station_normal"),
        "8"
    );
    assert_eq!(
        report_line(&report, "trade.max_good_transfer_amount_oil"),
        "400"
    );
    assert_eq!(
        report_line(&report, "trade.max_trade_actions_per_station_oil"),
        "1"
    );
    assert_eq!(
        report_line(&report, "trade.max_good_transfer_amount_charter"),
        "40"
    );
    assert_eq!(report_line(&report, "trade.harbour_range"), "28");
    assert_eq!(
        report_line(&report, "trade.trader_reroll_interval"),
        "300000"
    );
    assert_eq!(
        report_line(&report, "trade.trader_reroll_cost_base"),
        "5000"
    );
    assert_eq!(
        report_line(&report, "trade.trader_reroll_cost_increase"),
        "5000"
    );
    assert_eq!(report_line(&report, "auto_cargo"), "true");
    assert_eq!(report_line(&report, "trigger_mode"), "Always");
    assert_eq!(report_line(&report, "trigger.bind"), "false");
    assert_eq!(
        report_line(&report, "trigger.unhide_population"),
        "label=\"\" amount=\"\" guid=\"\""
    );
    assert_eq!(report_line(&report, "cloned"), "false");
    assert_eq!(report_line(&report, "form.$IGUID"), "100438");
    assert_eq!(report_line(&report, "form.$INAME"), "Schooner");
    assert_eq!(report_line(&report, "form.$CMESHPLACEMENT"), "Some(1)");
    assert_eq!(report_line(&report, "form.$CPATHPLANNERLAYER"), "Some(1)");
    assert_eq!(report_line(&report, "form.$CPROJECTILE"), "None");
    assert_eq!(
        report_line(&report, "form.$LSKINS"),
        "[[\"133393\", \"133393\"], [\"133404\", \"133404\"]]"
    );
    assert!(
        report.contains("main_child_windows: 252"),
        "main_child_windows line"
    );
    assert!(report.contains("main_classes: {"), "main_classes line");
}

fn cost_items(doc: &Document, asset: NodeId) -> Vec<NodeId> {
    match doc.find_path(asset, &["Values", "Cost", "Costs"]) {
        Some(costs) => doc.children_named(costs, "Item").collect(),
        None => Vec::new(),
    }
}

#[test]
fn vehicle_edit_export_roundtrip_preserves_structure() {
    let _heavy = heavy_lock();
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut app = load_vehicle("100438", None, None);

    // (a) Unchanged export: Replace ModOp for the original GUID, XML intact.
    let unchanged_path = tmp.path().join("unchanged.xml");
    app.test_export_to(&unchanged_path)
        .expect("unchanged export");
    let status = app.test_export_status().expect("status").to_owned();
    assert!(status.contains("export_ok: true"), "{status}");
    assert!(status.contains("export_is_new: false"), "{status}");
    assert!(status.contains("export_notes:"), "{status}");
    let unchanged_xml = std::fs::read_to_string(&unchanged_path).expect("unchanged export");
    // 59572 SAVEMODTOOLDATA: <ModTool> block inside the first <Asset>.
    assert!(
        unchanged_xml.contains("<ModToolVersion>24.10.2022</ModToolVersion>"),
        "{unchanged_xml}"
    );
    assert!(unchanged_xml.contains("<ModToolAuthor>"), "{unchanged_xml}");
    assert!(
        unchanged_xml.contains("<ModToolTrigger>"),
        "{unchanged_xml}"
    );
    let out = parse_export(&unchanged_path);
    assert_eq!(out.doc.attr(out.modop, "GUID").as_deref(), Some("100438"));
    assert_eq!(out.doc.attr(out.modop, "Type").as_deref(), Some("Replace"));
    assert_eq!(out.doc.attr(out.modop, "Path").as_deref(), Some("/"));
    // The ship, its place in the shipyard (XMLSAVESHIPYARDS) and its skins.
    let attr = |modop, name| out.doc.attr(modop, name).unwrap_or_default().into_owned();
    let operations: Vec<(String, String)> = out
        .doc
        .children_named(out.root, "ModOp")
        .map(|modop| (attr(modop, "Type"), attr(modop, "GUID")))
        .collect();
    let expected = [
        ("Replace", "100438"),
        ("add", "1010520"),
        ("remove", "1010520"),
        ("addprevsibling", "1010520"),
        ("Replace", "133393"),
        ("Replace", "133404"),
    ]
    .map(|(kind, guid)| (kind.to_owned(), guid.to_owned()));
    assert_eq!(operations, expected);
    assert!(
        unchanged_xml.contains("<ModToolMenu>1010520;100438;0;"),
        "{unchanged_xml}"
    );
    assert_eq!(
        text_of(&out.doc, out.asset, &["Template"]).as_deref(),
        Some("TradeShip")
    );
    assert_eq!(
        text_of(&out.doc, out.asset, &["Values", "Standard", "GUID"]).as_deref(),
        Some("100438")
    );
    assert_eq!(
        text_of(&out.doc, out.asset, &["Values", "Standard", "Name"]).as_deref(),
        Some("Schooner (Trade)")
    );
    assert_eq!(
        text_of(
            &out.doc,
            out.asset,
            &["Values", "Standard", "InfoDescription"]
        )
        .as_deref(),
        Some("1083")
    );
    let items = cost_items(&out.doc, out.asset);
    assert_eq!(items.len(), 2);
    assert_eq!(
        text_of(&out.doc, items[0], &["Amount"]).as_deref(),
        Some("20")
    );
    assert_eq!(
        text_of(
            &out.doc,
            out.asset,
            &["Values", "ItemContainer", "StackLimit"]
        ),
        None,
        "unchanged auto-cargo value equal to the default is not materialised"
    );
    assert_eq!(app.test_form().text("$IGUID_D"), "1083");

    // (b) Live edits: cost amount, walking speed, MultiSelectable.
    app.test_edit_text("$IAMOUNT1", "30");
    app.test_edit_text("$VEHICLEPROPERTIES[0]", "5.5");
    app.test_set_checked("$CSHIPMULTISELECTABLE", false);
    {
        let state = app.test_state().expect("state");
        assert_eq!(state.editor.model.costs[0].amount.as_deref(), Some("30"));
        assert_eq!(
            state.editor.model.walking.forward_speed.as_deref(),
            Some("5.5")
        );
        assert_eq!(state.editor.model.multi_selectable, Some(false));
        assert_eq!(
            state.editor.model.selectable, None,
            "unrelated Selectable stays absent"
        );
    }
    let edited_path = tmp.path().join("edited.xml");
    app.test_export_to(&edited_path).expect("edited export");
    let out = parse_export(&edited_path);
    let items = cost_items(&out.doc, out.asset);
    assert_eq!(items.len(), 2);
    assert_eq!(
        text_of(&out.doc, items[0], &["Ingredient"]).as_deref(),
        Some("1010196")
    );
    assert_eq!(
        text_of(&out.doc, items[0], &["Amount"]).as_deref(),
        Some("30")
    );
    assert_eq!(
        text_of(&out.doc, items[1], &["Ingredient"]).as_deref(),
        Some("1010210")
    );
    assert_eq!(
        text_of(&out.doc, items[1], &["Amount"]).as_deref(),
        Some("10")
    );
    assert_eq!(
        text_of(&out.doc, out.asset, &["Values", "Walking", "ForwardSpeed"]).as_deref(),
        Some("5.5")
    );
    assert_eq!(
        text_of(
            &out.doc,
            out.asset,
            &["Values", "Selection", "MultiSelectable"]
        )
        .as_deref(),
        Some("0")
    );
    assert!(
        out.doc
            .find_path(out.asset, &["Values", "Selection", "Selectable"])
            .is_none(),
        "Selectable was not toggled and stays absent"
    );
    // Untouched structures survive the positional patch.
    assert_eq!(
        text_of(
            &out.doc,
            out.asset,
            &["Values", "Walking", "ReservationLength"]
        )
        .as_deref(),
        Some("9")
    );
    assert_eq!(
        text_of(
            &out.doc,
            out.asset,
            &["Values", "Walking", "TurnDeceleration"]
        )
        .as_deref(),
        Some("0")
    );
    assert!(
        out.doc
            .find_path(out.asset, &["Values", "TradeRouteVehicle"])
            .is_some()
    );
    assert!(
        out.doc
            .find_path(out.asset, &["Values", "MetaPersistent"])
            .is_some()
    );
    assert_eq!(
        text_of(
            &out.doc,
            out.asset,
            &["Values", "Cost", "InfluenceCostType"]
        )
        .as_deref(),
        Some("TradeShip")
    );
    assert_eq!(
        text_of(
            &out.doc,
            out.asset,
            &["Values", "Cost", "InfluenceCostPoints"]
        )
        .as_deref(),
        Some("2")
    );
    assert_eq!(
        text_of(
            &out.doc,
            out.asset,
            &["Values", "Object", "Variations", "Item", "Filename"]
        )
        .as_deref(),
        Some("data/graphics/vehicle/schooner/schooner.cfg")
    );
    let skins = out
        .doc
        .find_path(out.asset, &["Values", "Object", "Skins", "SkinList"])
        .expect("SkinList");
    let skin_guids: Vec<String> = out
        .doc
        .children_named(skins, "Item")
        .filter_map(|item| text_of(&out.doc, item, &["SkinAssetGuid"]))
        .collect();
    assert_eq!(skin_guids, vec!["133393".to_string(), "133404".to_string()]);
    assert_eq!(
        text_of(
            &out.doc,
            out.asset,
            &["Values", "ExpeditionAttribute", "ItemDifficulties"]
        )
        .as_deref(),
        Some("Hard")
    );

    // (c) Description edit: fresh description GUID, InfoDescription patched.
    app.test_edit_text("$IDESC", "A custom schooner.");
    assert_eq!(app.test_form().text("$IGUID_D"), "1083");
    let desc_path = tmp.path().join("desc.xml");
    app.test_export_to(&desc_path).expect("description export");
    let new_desc = app.test_form().text("$IGUID_D");
    assert_ne!(new_desc, "1083");
    assert!(
        new_desc.parse::<u64>().expect("numeric GUID") >= 1_400_000_000,
        "new description GUID is in the mod range: {new_desc}"
    );
    {
        let state = app.test_state().expect("state");
        assert_eq!(state.description_guid, new_desc);
        assert_eq!(
            state.editor.model.standard.info_description.as_deref(),
            Some(new_desc.as_str())
        );
        assert_eq!(state.baseline_description, "A custom schooner.");
    }
    let out = parse_export(&desc_path);
    assert_eq!(
        text_of(
            &out.doc,
            out.asset,
            &["Values", "Standard", "InfoDescription"]
        )
        .as_deref(),
        Some(new_desc.as_str())
    );
    assert_eq!(
        text_of(&out.doc, out.asset, &["Values", "Standard", "Name"]).as_deref(),
        Some("Schooner (Trade)")
    );
    let status = app.test_export_status().expect("status").to_owned();
    assert!(
        status.contains(&format!("export_description_guid: {new_desc}")),
        "{status}"
    );
    // Exporting again without a further description edit keeps the same GUID.
    let desc_path2 = tmp.path().join("desc2.xml");
    app.test_export_to(&desc_path2)
        .expect("second description export");
    assert_eq!(app.test_form().text("$IGUID_D"), new_desc);
    let out2 = parse_export(&desc_path2);
    assert_eq!(
        text_of(
            &out2.doc,
            out2.asset,
            &["Values", "Standard", "InfoDescription"]
        )
        .as_deref(),
        Some(new_desc.as_str())
    );

    // F14 CREATEMOD request built from the current Vehicle model (no modal):
    // name/GUID/XML/icon are carried; Vehicle names carry no region suffix.
    let icon_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/tmp/wave7b-f14-vehicle");
    std::fs::create_dir_all(&icon_dir).expect("icon scratch dir");
    let icon = icon_dir.join("icon_vehicle.png");
    std::fs::write(&icon, b"\x89PNG\r\n\x1a\n").expect("write icon");
    app.test_set_current_icon(&icon.to_string_lossy());
    let request = app.build_create_mod_request().expect("vehicle F14 request");
    assert!(app.test_last_create_request().is_some());
    assert_eq!(
        request.export.editor,
        modtool_mods::compiler::LegacyEditor::Vehicle
    );
    assert_eq!(request.export.object_name, app.test_form().text("$INAME"));
    assert_eq!(request.export.object_guid, "100438");
    assert_eq!(request.export.region, "");
    match &request.export.save {
        modtool_features::export::SaveXml::Inline(xml) => {
            assert!(xml.contains("<ModTool>"), "{xml}");
            assert!(xml.contains("<GUID>100438</GUID>"), "{xml}");
        }
        other => panic!("expected inline save XML, got {other:?}"),
    }
    assert_eq!(request.export.icon_source.as_deref(), Some(icon.as_path()));
    let _ = std::fs::remove_dir_all(&icon_dir);
    let plan = modtool_features::export::plan_export(&request.export).expect("preflight");
    assert!(plan.folder_name.starts_with("_"), "{}", plan.folder_name);
    assert!(!plan.folder_name.ends_with("_aw"), "{}", plan.folder_name);
}

#[test]
fn vehicle_airship_export_preserves_vector_elements_and_auto_cargo() {
    let _heavy = heavy_lock();
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut app = load_vehicle("114166", None, None);
    {
        let form = app.test_form();
        assert_eq!(form.text("$BTTEMPLATE"), "AirShip");
        assert_eq!(form.text("$INUMITEMSLOTS"), "2", "SocketCount default");
        assert_eq!(form.text("$INUMCARGOSLOTS"), "4");
        assert_eq!(form.text("$IMAINTENANCE"), "1200");
        assert_eq!(form.text("$IINFLUENCE"), "6");
        assert_eq!(form.text("$IAMOUNT1"), "25");
        assert_eq!(form.text("$IAMOUNT2"), "50");
        assert_eq!(form.text("$IAMOUNT3"), "25");
        assert_eq!(form.text("$IAMOUNT4"), "");
        assert_eq!(form.text("$IINGREDIENTGUID1"), "");
        assert_eq!(form.text("$IINGREDIENTGUID2"), "");
        assert_eq!(form.text("$IINGREDIENTGUID3"), "1010224");
        assert_eq!(form.text("$IINGREDIENTGUID4"), "");
        assert_eq!(form.text("$BTINGREDIENT1"), "");
        assert_eq!(form.listview_count("$LSKINS"), 5);
    }
    {
        let state = app.test_state().expect("state");
        assert_eq!(state.editor.model.costs.len(), 4);
        assert_eq!(state.editor.model.costs[0].ingredient, None);
        assert_eq!(state.editor.model.costs[0].amount.as_deref(), Some("25"));
        assert_eq!(
            state.editor.model.costs[2].ingredient.as_deref(),
            Some("1010224")
        );
        assert_eq!(state.editor.model.costs[3], CostItem::default());
        assert!(!state.model_guid.is_empty());
        assert_eq!(
            state.editor.model.model_filename.as_deref(),
            Some("data/dlc03/graphics/vehicles/airships/airships.cfg")
        );
    }

    // Edit the first cost amount; the inherited VectorElement structures and
    // the placeholder 4th item must survive the positional cost patch.
    app.test_edit_text("$IAMOUNT1", "30");
    let path = tmp.path().join("airship.xml");
    app.test_export_to(&path).expect("airship export");
    let out = parse_export(&path);
    assert_eq!(out.doc.attr(out.modop, "GUID").as_deref(), Some("114166"));
    assert_eq!(out.doc.attr(out.modop, "Type").as_deref(), Some("Replace"));
    let items = cost_items(&out.doc, out.asset);
    assert_eq!(items.len(), 4, "placeholder cost item kept");
    for (index, item) in items.iter().enumerate() {
        assert!(
            out.doc
                .find_path(*item, &["VectorElement", "InheritedIndex"])
                .is_some(),
            "item {index} keeps VectorElement/InheritedIndex"
        );
        assert!(
            out.doc
                .find_path(
                    *item,
                    &["VectorElement", "InheritanceMapV2", "Entry", "TemplateName"]
                )
                .is_some(),
            "item {index} keeps InheritanceMapV2"
        );
    }
    assert_eq!(
        text_of(&out.doc, items[0], &["Amount"]).as_deref(),
        Some("30")
    );
    assert_eq!(text_of(&out.doc, items[0], &["Ingredient"]), None);
    assert_eq!(
        text_of(&out.doc, items[0], &["VectorElement", "InheritedIndex"]).as_deref(),
        Some("0")
    );
    assert_eq!(
        text_of(&out.doc, items[1], &["Amount"]).as_deref(),
        Some("50")
    );
    assert_eq!(
        text_of(&out.doc, items[1], &["VectorElement", "InheritedIndex"]).as_deref(),
        Some("1")
    );
    assert_eq!(
        text_of(&out.doc, items[2], &["Ingredient"]).as_deref(),
        Some("1010224")
    );
    assert_eq!(
        text_of(&out.doc, items[2], &["Amount"]).as_deref(),
        Some("25")
    );
    assert_eq!(text_of(&out.doc, items[3], &["Amount"]), None);
    assert_eq!(text_of(&out.doc, items[3], &["Ingredient"]), None);
    assert_eq!(
        text_of(&out.doc, items[3], &["VectorElement", "InheritedIndex"]).as_deref(),
        Some("3")
    );
    assert_eq!(
        text_of(&out.doc, out.asset, &["Values", "Cost", "ItemsPerCost"]).as_deref(),
        Some("3")
    );
    assert_eq!(
        text_of(
            &out.doc,
            out.asset,
            &["Values", "ItemContainer", "SlotCount"]
        )
        .as_deref(),
        Some("4")
    );
    assert!(
        out.doc
            .find_path(out.asset, &["Values", "ItemContainer", "SocketCount"])
            .is_none(),
        "default SocketCount stays absent"
    );
    assert!(
        out.doc
            .find_path(out.asset, &["Values", "Cost", "InfluenceCostType"])
            .is_none(),
        "absent InfluenceCostType stays absent"
    );

    // Auto cargo: the normal transfer amount drives `$ICARGOSTACK`.
    app.test_edit_text("$TRADEROUTEPROPERTIES[0]", "60");
    assert_eq!(app.test_form().text("$ICARGOSTACK"), "60");
    assert_eq!(
        app.test_state()
            .unwrap()
            .editor
            .model
            .stack_limit
            .as_deref(),
        Some("60")
    );
    // Auto-adjust off: a changed amount still goes to this ship (73636), but
    // the slot size may be different.
    app.test_set_checked("$AUTOSHIPCARGO", false);
    app.test_edit_text("$TRADEROUTEPROPERTIES[0]", "70");
    assert_eq!(app.test_form().text("$ICARGOSTACK"), "70");
    app.test_edit_text("$ICARGOSTACK", "65");
    assert_eq!(
        app.test_state()
            .unwrap()
            .editor
            .model
            .stack_limit
            .as_deref(),
        Some("65")
    );
    // Auto-adjust on again: picks up the normal transfer amount.
    app.test_set_checked("$AUTOSHIPCARGO", true);
    assert_eq!(app.test_form().text("$ICARGOSTACK"), "70");
    assert_eq!(
        app.test_state()
            .unwrap()
            .editor
            .model
            .stack_limit
            .as_deref(),
        Some("70")
    );
    // Fixed cargo switches UPDATEAUTOCARGO to the Oil transfer amount.
    app.test_edit_text("$IFIXEDCARGOGUID", "1010196");
    app.test_edit_text("$TRADEROUTEPROPERTIES[2]", "450");
    assert_eq!(app.test_form().text("$ICARGOSTACK"), "450");
    {
        let state = app.test_state().expect("state");
        assert_eq!(state.editor.model.stack_limit.as_deref(), Some("450"));
        assert_eq!(
            state.editor.model.fixed_slot_content.as_deref(),
            Some("1010196")
        );
    }
    let cargo_path = tmp.path().join("airship-cargo.xml");
    app.test_export_to(&cargo_path).expect("cargo export");
    let out = parse_export(&cargo_path);
    assert_eq!(
        text_of(
            &out.doc,
            out.asset,
            &["Values", "ItemContainer", "StackLimit"]
        )
        .as_deref(),
        Some("450")
    );
    assert_eq!(
        text_of(
            &out.doc,
            out.asset,
            &["Values", "ItemContainer", "FixedSlotContent"]
        )
        .as_deref(),
        Some("1010196")
    );
    // The earlier edits are still part of the working DOM and the export.
    let items = cost_items(&out.doc, out.asset);
    assert_eq!(
        text_of(&out.doc, items[0], &["Amount"]).as_deref(),
        Some("30")
    );
    assert!(
        out.doc
            .find_path(items[3], &["VectorElement", "InheritedIndex"])
            .is_some()
    );
}

#[test]
fn vehicle_clone_uses_registered_creator_guid_range() {
    let _heavy = heavy_lock();
    // Option validation happens before any form is created.
    let missing_registry = VehicleApp::new(LaunchOptions {
        editor: EditorKind::Vehicle,
        creator: Some("Vadim".to_owned()),
        no_load: true,
        ..Default::default()
    });
    assert!(
        missing_registry.is_err(),
        "--creator without --guid-registry must be rejected"
    );
    let registry = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../_research/guid-ranges/1800-guids.md");
    if !registry.is_file() {
        eprintln!("SKIP: GUID range snapshot missing");
        return;
    }
    let tmp = tempfile::tempdir().expect("tempdir");
    let opts = LaunchOptions {
        editor: EditorKind::Vehicle,
        guid: Some("100438".to_owned()),
        creator: Some("Vadim".to_owned()),
        guid_registry: Some(registry),
        exit_after_bind: true,
        auto_close_ms: Some(180_000),
        ..Default::default()
    };
    let mut app = VehicleApp::new(opts).expect("VehicleApp with registered creator range");
    assert_eq!(app.run_loop(), None);
    app.test_clone("Vadim Clipper");
    {
        let state = app.test_state().expect("state");
        assert_eq!(
            state.guid(),
            "2000100000",
            "first free GUID in Vadim's range"
        );
        assert_eq!(
            state.description_guid, "2000100001",
            "companion description GUID skips the freshly allocated object GUID"
        );
        assert!(state.cloned);
    }
    assert_eq!(app.test_form().text("$IGUID"), "2000100000");
    assert_eq!(app.test_form().text("$IGUID_D"), "2000100001");
    let clone_path = tmp.path().join("vadim-clone.xml");
    app.test_export_to(&clone_path).expect("clone export");
    let xml = std::fs::read_to_string(&clone_path).expect("clone file");
    assert!(
        xml.contains("<ModOp GUID='114341' Type=\"addNextSibling\">"),
        "{}",
        &xml[..xml.len().min(400)]
    );
    let out = parse_export(&clone_path);
    assert_eq!(
        text_of(&out.doc, out.asset, &["Values", "Standard", "GUID"]).as_deref(),
        Some("2000100000")
    );
    assert_eq!(
        text_of(
            &out.doc,
            out.asset,
            &["Values", "Standard", "InfoDescription"]
        )
        .as_deref(),
        Some("2000100001")
    );
    assert_eq!(
        text_of(&out.doc, out.asset, &["Values", "Standard", "Name"]).as_deref(),
        Some("Vadim Clipper")
    );
    assert_eq!(
        text_of(&out.doc, out.asset, &["Template"]).as_deref(),
        Some("TradeShip")
    );
    assert_eq!(
        text_of(&out.doc, out.asset, &["Values", "Walking", "ForwardSpeed"]).as_deref(),
        Some("4.4")
    );
    // The packaging self-check ran and its notes are part of the export status.
    let status = app.test_export_status().expect("status").to_owned();
    assert!(status.contains("export_ok: true"), "{status}");
    assert!(status.contains("export_is_new: true"), "{status}");
    assert!(status.contains("export_notes:"), "{status}");

    // A description edit on the loaded original ship allocates its fresh text
    // GUID from the registered range as well.
    app.test_click("$BTRELOAD");
    assert_eq!(app.test_form().text("$IGUID"), "100438");
    app.test_edit_text("$IDESC", "A registered-range description.");
    let desc_path = tmp.path().join("vadim-desc.xml");
    app.test_export_to(&desc_path).expect("description export");
    let new_desc = app.test_form().text("$IGUID_D");
    let parsed: u32 = new_desc.parse().expect("numeric description GUID");
    assert!(
        (2_000_100_000..=2_000_100_999).contains(&parsed),
        "description GUID stays in Vadim's registered range: {new_desc}"
    );
    let out = parse_export(&desc_path);
    assert_eq!(
        text_of(
            &out.doc,
            out.asset,
            &["Values", "Standard", "InfoDescription"]
        )
        .as_deref(),
        Some(new_desc.as_str())
    );
    assert_eq!(
        text_of(&out.doc, out.asset, &["Values", "Standard", "GUID"]).as_deref(),
        Some("100438")
    );
}

#[test]
fn vehicle_clone_language_reset_buttons_and_clicks() {
    let _heavy = heavy_lock();
    let tmp = tempfile::tempdir().expect("tempdir");
    let auto_path = tmp.path().join("auto-save.xml");
    let mut app = load_vehicle("100438", None, Some(&auto_path));

    // --- Fixed trade reset buttons: each restores its own field.  The legacy
    // dispatch (73766–73776) wrote all five defaults into index 0.
    app.test_edit_text("$TRADEROUTEPROPERTIES[0]", "77");
    app.test_edit_text("$TRADEROUTEPROPERTIES[1]", "9");
    assert_eq!(app.test_form().text("$ICARGOSTACK"), "77");
    app.test_click("$TRADEROUTEPROPERTIESRESET[1]");
    assert_eq!(app.test_form().text("$TRADEROUTEPROPERTIES[1]"), "8");
    assert_eq!(
        app.test_form().text("$TRADEROUTEPROPERTIES[0]"),
        "77",
        "reset[1] must not overwrite field 0"
    );
    assert_eq!(app.test_form().text("$ICARGOSTACK"), "77");
    app.test_click("$TRADEROUTEPROPERTIESRESET[0]");
    assert_eq!(app.test_form().text("$TRADEROUTEPROPERTIES[0]"), "50");
    assert_eq!(app.test_form().text("$ICARGOSTACK"), "50");
    app.test_edit_text("$TRADEROUTEPROPERTIES[2]", "1");
    app.test_click("$TRADEROUTEPROPERTIESRESET[2]");
    assert_eq!(app.test_form().text("$TRADEROUTEPROPERTIES[2]"), "400");
    assert_eq!(app.test_form().text("$TRADEROUTEPROPERTIES[0]"), "50");
    app.test_edit_text("$TRADEROUTEPROPERTIES[3]", "5");
    app.test_click("$TRADEROUTEPROPERTIESRESET[3]");
    assert_eq!(app.test_form().text("$TRADEROUTEPROPERTIES[3]"), "1");
    app.test_edit_text("$TRADEROUTEPROPERTIES[4]", "2");
    app.test_click("$TRADEROUTEPROPERTIESRESET[4]");
    assert_eq!(app.test_form().text("$TRADEROUTEPROPERTIES[4]"), "40");
    assert_eq!(app.test_form().text("$TRADEROUTEPROPERTIES[0]"), "50");
    app.test_edit_text("$IHARBOURRANGE", "99");
    app.test_click("$BTHARBOURRANGERESET");
    assert_eq!(app.test_form().text("$IHARBOURRANGE"), "28");
    app.test_edit_text("$TRADERREROLLCOSTBASE", "1");
    app.test_click("$BTRESTORECOST");
    assert_eq!(app.test_form().text("$TRADERREROLLCOSTBASE"), "5000");
    app.test_edit_text("$TRADERREROLLCOSTINCREASE", "2");
    app.test_click("$BTRESTOREINCREASE");
    assert_eq!(app.test_form().text("$TRADERREROLLCOSTINCREASE"), "5000");
    app.test_edit_text("$TRADEROUTEPROPERTIES[0]", "99");
    app.test_edit_text("$TRADEROUTEPROPERTIES[4]", "3");
    app.test_edit_text("$IHARBOURRANGE", "7");
    app.test_edit_text("$TRADERREROLLCOSTBASE", "8");
    app.test_edit_text("$TRADERREROLLCOSTINCREASE", "9");
    app.test_click("$BTRESTORETRADE");
    assert_eq!(app.test_form().text("$TRADEROUTEPROPERTIES[0]"), "50");
    assert_eq!(app.test_form().text("$TRADEROUTEPROPERTIES[4]"), "40");
    assert_eq!(app.test_form().text("$IHARBOURRANGE"), "28");
    assert_eq!(app.test_form().text("$TRADERREROLLCOSTBASE"), "5000");
    assert_eq!(app.test_form().text("$TRADERREROLLCOSTINCREASE"), "5000");
    assert_eq!(app.test_form().text("$ICARGOSTACK"), "50");

    // --- Airship checkbox drives mesh placement + path planner layer.
    app.test_set_checked("$CSPECIALMOVEMENTTYPE", true);
    assert_eq!(app.test_form().combo_selected("$CMESHPLACEMENT"), Some(0));
    assert_eq!(
        app.test_form().combo_selected("$CPATHPLANNERLAYER"),
        Some(0)
    );
    {
        let state = app.test_state().expect("state");
        assert!(state.editor.model.air_constant_height);
        assert_eq!(state.editor.model.mesh_placement, None);
        assert_eq!(
            state.editor.model.path_planner_layer.as_deref(),
            Some("Air")
        );
    }
    app.test_set_checked("$CSPECIALMOVEMENTTYPE", false);
    assert_eq!(app.test_form().combo_selected("$CMESHPLACEMENT"), Some(1));
    assert_eq!(
        app.test_form().combo_selected("$CPATHPLANNERLAYER"),
        Some(1)
    );
    {
        let state = app.test_state().expect("state");
        assert!(!state.editor.model.air_constant_height);
        assert_eq!(
            state.editor.model.mesh_placement.as_deref(),
            Some("OnWaterSlope")
        );
        assert_eq!(
            state.editor.model.path_planner_layer.as_deref(),
            Some("Water")
        );
    }
    app.test_select_combo("$CMESHPLACEMENT", 3);
    assert_eq!(
        app.test_state()
            .unwrap()
            .editor
            .model
            .mesh_placement
            .as_deref(),
        Some("OnTerrain")
    );
    app.test_select_combo("$CMESHPLACEMENT", 0);
    assert_eq!(app.test_state().unwrap().editor.model.mesh_placement, None);
    app.test_select_combo("$CMESHPLACEMENT", 1);
    assert_eq!(
        app.test_state()
            .unwrap()
            .editor
            .model
            .mesh_placement
            .as_deref(),
        Some("OnWaterSlope")
    );
    app.test_select_combo("$CPATHPLANNERLAYER", 0);
    assert_eq!(
        app.test_state()
            .unwrap()
            .editor
            .model
            .path_planner_layer
            .as_deref(),
        Some("Air")
    );
    app.test_select_combo("$CPATHPLANNERLAYER", 1);

    // --- CanBeAttackedByPlayer push button toggles ("" -> "0" -> "1" -> "0").
    app.test_click("$ATTACKABLEPROPERTIES[5]");
    assert_eq!(app.test_form().text("$ATTACKABLEPROPERTIES[5]"), "0");
    assert_eq!(
        app.test_state()
            .unwrap()
            .editor
            .model
            .attackable
            .can_be_attacked_by_player
            .as_deref(),
        Some("0")
    );
    app.test_click("$ATTACKABLEPROPERTIES[5]");
    assert_eq!(app.test_form().text("$ATTACKABLEPROPERTIES[5]"), "1");
    assert_eq!(
        app.test_state()
            .unwrap()
            .editor
            .model
            .attackable
            .can_be_attacked_by_player
            .as_deref(),
        Some("1")
    );

    // --- Selectable writes its own field (the MultiSelectable fix).
    app.test_set_checked("$CSHIPSELECTABLE", true);
    assert_eq!(
        app.test_state().unwrap().editor.model.selectable,
        Some(true)
    );
    assert_eq!(
        app.test_state().unwrap().editor.model.multi_selectable,
        Some(true)
    );
    app.test_set_checked("$CSHIPMULTISELECTABLE", false);
    assert_eq!(
        app.test_state().unwrap().editor.model.selectable,
        Some(true)
    );
    assert_eq!(
        app.test_state().unwrap().editor.model.multi_selectable,
        Some(false)
    );

    // --- Field edits: empty clears (None); SocketCount requires Int > 0.
    app.test_edit_text("$INUMITEMSLOTS", "0");
    assert_eq!(app.test_state().unwrap().editor.model.socket_count, None);
    app.test_edit_text("$INUMITEMSLOTS", "3");
    assert_eq!(
        app.test_state()
            .unwrap()
            .editor
            .model
            .socket_count
            .as_deref(),
        Some("3")
    );
    app.test_edit_text("$INUMCARGOSLOTS", "");
    assert_eq!(app.test_state().unwrap().editor.model.slot_count, None);
    app.test_edit_text("$IINFLUENCE", "");
    assert_eq!(
        app.test_state().unwrap().editor.model.influence_cost_points,
        None
    );
    app.test_edit_text("$IMAINTENANCE", "20");
    assert_eq!(
        app.test_state()
            .unwrap()
            .editor
            .model
            .ship_maintenance
            .as_deref(),
        Some("20")
    );
    app.test_edit_text("$ICRAFTINGTIME", "240");
    assert_eq!(
        app.test_state()
            .unwrap()
            .editor
            .model
            .crafting_time_seconds
            .as_deref(),
        Some("240")
    );
    app.test_edit_text("$ICARGOSTACK", "33");
    assert_eq!(
        app.test_state()
            .unwrap()
            .editor
            .model
            .stack_limit
            .as_deref(),
        Some("33")
    );
    app.test_edit_text("$IEXPBASEMORALE", "12");
    assert_eq!(
        app.test_state()
            .unwrap()
            .editor
            .model
            .expedition
            .base_morale
            .as_deref(),
        Some("12")
    );
    app.test_edit_text("$ATTACKERPROPERTIES[3]", "175"); // BaseDamage
    assert_eq!(
        app.test_state()
            .unwrap()
            .editor
            .model
            .attacker
            .base_damage
            .as_deref(),
        Some("175")
    );
    app.test_edit_text("$ATTACKERPROPERTIES[3]", " ");
    assert_eq!(
        app.test_state().unwrap().editor.model.attacker.base_damage,
        None
    );
    app.test_edit_text("$VEHICLEPROPERTIES[2]", "3.5");
    assert_eq!(
        app.test_state()
            .unwrap()
            .editor
            .model
            .walking
            .deceleration
            .as_deref(),
        Some("3.5")
    );
    app.test_edit_text("$ATTACKABLEPROPERTIES[2]", "1.5");
    assert_eq!(
        app.test_state()
            .unwrap()
            .editor
            .model
            .attackable
            .accuracy_width
            .as_deref(),
        Some("1.5")
    );
    // Cost/maintenance hidden inputs extend the positional lists only for
    // non-empty values.
    app.test_edit_text("$IINGREDIENTGUID5", "1010196");
    assert_eq!(app.test_state().unwrap().editor.model.costs.len(), 5);
    assert_eq!(
        app.test_state().unwrap().editor.model.costs[4]
            .ingredient
            .as_deref(),
        Some("1010196")
    );
    app.test_edit_text("$IAMOUNT5", "");
    assert_eq!(app.test_state().unwrap().editor.model.costs.len(), 5);
    app.test_edit_text("$IINGREDIENTGUID5", "");
    assert_eq!(
        app.test_state().unwrap().editor.model.costs[4].ingredient,
        None
    );
    app.test_edit_text("$IMAINTENANCEGUID1", "1010017");
    assert_eq!(app.test_state().unwrap().editor.model.maintenances.len(), 1);
    assert_eq!(
        app.test_state().unwrap().editor.model.maintenances[0]
            .product
            .as_deref(),
        Some("1010017")
    );
    // Expedition edit rebuilds the six slots from the form (the amountless
    // "Might" row is dropped, matching SAVEVEHICLE 59529–59550).
    app.test_edit_text("$IEXP2", "25");
    {
        let state = app.test_state().expect("state");
        let attributes = &state.editor.model.expedition.attributes;
        assert!(
            attributes
                .iter()
                .all(|entry| entry.attribute.as_deref() != Some("Might")),
            "{attributes:?}"
        );
        assert!(
            attributes.iter().any(|entry| {
                entry.attribute.as_deref() == Some("Navigation")
                    && entry.amount.as_deref() == Some("25")
            }),
            "{attributes:?}"
        );
        assert!(
            attributes.iter().any(|entry| {
                entry.attribute.as_deref() == Some("PerkTradeShip")
                    && entry.amount.as_deref() == Some("1")
            }),
            "{attributes:?}"
        );
        assert!(
            attributes.iter().any(|entry| {
                entry.attribute.as_deref() == Some("PerkSailingShip")
                    && entry.amount.as_deref() == Some("1")
            }),
            "{attributes:?}"
        );
    }

    // --- Trigger target inputs + radio mode.
    app.test_edit_text("$ITRIGGERUNHIDEPOPULATION", "5");
    app.test_edit_text("$ITRIGGERUNHIDEPOPULATIONGUID", "123");
    {
        let trigger = app.test_state().unwrap().trigger.clone();
        assert_eq!(trigger.unhide_population.amount, "5");
        assert_eq!(trigger.unhide_population.guid, "123");
        assert_eq!(trigger.unhide_population.label, "");
        assert_eq!(trigger.mode, TriggerMode::Always);
    }
    app.test_set_checked("$CTRIGGERPOPULATION", true);
    assert_eq!(
        app.test_state().unwrap().trigger.mode,
        TriggerMode::Population
    );
    assert!(app.test_form().is_enabled_var("$ITRIGGERUNHIDEPOPULATION"));
    assert!(app.test_form().is_visible_var("$BTTRIGGERUNHIDEPOPULATION"));
    assert!(!app.test_form().is_visible_var("$ITRIGGERUNHIDEOBJECT"));
    assert!(!app.test_form().is_visible_var("$BTTRIGGERUNLOCKOBJECT"));
    app.test_set_checked("$CTRIGGEROBJECT", true);
    assert_eq!(app.test_state().unwrap().trigger.mode, TriggerMode::Objects);
    assert!(app.test_form().is_visible_var("$ITRIGGERUNHIDEOBJECT"));
    assert!(!app.test_form().is_visible_var("$ITRIGGERUNHIDEPOPULATION"));
    app.test_set_checked("$CTRIGGERUNLOCK", true);
    assert_eq!(app.test_state().unwrap().trigger.mode, TriggerMode::Unlock);
    assert!(app.test_form().is_visible_var("$BTTRIGGERUNLOCKOBJECT"));
    assert!(!app.test_form().is_visible_var("$ITRIGGERUNLOCKOBJECT"));
    assert!(app.test_form().is_enabled_var("$ITRIGGERUNHIDEOBJECT"));
    app.test_set_checked("$CTRIGGERTRUE", true);
    assert_eq!(app.test_state().unwrap().trigger.mode, TriggerMode::Always);
    assert!(!app.test_form().is_enabled_var("$ITRIGGERUNHIDEPOPULATION"));

    // --- Projectile ComboBoxEx selection (index 0 = "---", index 1 = first).
    app.test_select_projectile(Some(1));
    let projectile = app
        .test_state()
        .unwrap()
        .editor
        .model
        .projectile_asset
        .clone();
    assert!(projectile.is_some(), "a projectile GUID is selected");
    assert_eq!(
        app.test_state().unwrap().projectile_guid,
        projectile,
        "state.projectile_guid mirrors model.projectile_asset"
    );
    assert_eq!(app.test_form().comboex_selected("$CPROJECTILE"), Some(1));
    app.test_select_projectile(Some(0));
    assert_eq!(
        app.test_state().unwrap().editor.model.projectile_asset,
        None
    );
    assert_eq!(app.test_state().unwrap().projectile_guid, None);
    assert_eq!(app.test_form().comboex_selected("$CPROJECTILE"), Some(0));

    // --- Model defaults + skins list.
    app.test_click("$BTMODELDEF");
    assert_eq!(
        app.test_state().unwrap().editor.model.model_guid.as_deref(),
        Some("100438")
    );
    assert_eq!(app.test_state().unwrap().model_guid, "100438");
    assert_eq!(app.test_form().text("$IMODELGUID"), "100438");
    assert_eq!(app.test_form().text("$BTMODEL"), "Schooner");
    app.test_form().listview_select("$LSKINS", 0);
    app.test_click("$BTDELSKIN");
    assert_eq!(app.test_form().listview_count("$LSKINS"), 1);
    assert_eq!(
        app.test_state().unwrap().editor.model.skins,
        vec!["133404".to_string()]
    );
    assert_eq!(app.test_form().listview_cell("$LSKINS", 0, 1), "133404");
    app.test_click("$BTCLEARSKIN");
    assert_eq!(app.test_form().listview_count("$LSKINS"), 0);
    assert!(app.test_state().unwrap().editor.model.skins.is_empty());

    // --- Language switch rebuilds the form and preserves model edits.
    app.test_edit_text("$INAME", "Mein Schiff");
    app.test_click("$BTSWITCHLANG");
    assert_eq!(app.test_form().text("$LBTOP"), "Schiffe");
    assert_eq!(app.test_form().text("$INAME"), "Mein Schiff");
    assert_eq!(app.test_form().text("$IGUID"), "100438");
    assert_eq!(app.test_form().text("$IEXPBASEMORALE"), "12");
    assert_eq!(app.test_form().text("$ATTACKABLEPROPERTIES[5]"), "1");
    assert_eq!(app.test_form().text("$INUMITEMSLOTS"), "3");
    assert_eq!(app.test_form().combo_selected("$CMESHPLACEMENT"), Some(1));
    assert_eq!(app.test_form().comboex_count("$CPROJECTILE"), 17);
    assert_eq!(app.test_form().text("$TRADEROUTEPROPERTIES[0]"), "50");
    assert!(app.test_form().is_checked("$AUTOSHIPCARGO"));
    assert_eq!(
        app.test_state()
            .unwrap()
            .editor
            .model
            .walking
            .deceleration
            .as_deref(),
        Some("3.5")
    );
    assert_eq!(app.test_state().unwrap().name, "Mein Schiff");
    // The flag switches back to English.
    app.test_click("$BTSWITCHLANG");
    assert_eq!(app.test_form().text("$LBTOP"), "Vehicle Editor");
    assert_eq!(app.test_form().text("$INAME"), "Mein Schiff");
    assert_eq!(app.test_state().unwrap().editor.model.skins.len(), 0);

    // --- Reload discards unsaved edits and restores the catalog asset.
    app.test_click("$BTRELOAD");
    assert_eq!(app.test_form().text("$INAME"), "Schooner");
    assert_eq!(app.test_form().text("$IGUID"), "100438");
    assert_eq!(app.test_form().text("$IGUID_D"), "1083");
    assert_eq!(app.test_form().text("$ICARGOSTACK"), "50");
    assert_eq!(app.test_form().text("$INUMITEMSLOTS"), "1");
    assert_eq!(app.test_form().listview_count("$LSKINS"), 2);
    {
        let state = app.test_state().expect("state");
        assert!(!state.cloned);
        assert_eq!(state.editor.model.attacker.base_damage, None);
    }

    // --- Clone: new mod-range object GUID + distinct description GUID.
    app.test_clone("My Clone");
    {
        let state = app.test_state().expect("state");
        assert!(state.cloned);
        assert_eq!(state.guid(), "1400000000");
        assert_eq!(state.description_guid, "1400000001");
        assert_eq!(state.name, "My Clone");
        assert_eq!(state.description, state.baseline_description);
        assert!(state.description.starts_with("A small and agile"));
        assert_eq!(state.editor.model.guid, "1400000000");
        assert_eq!(
            state.editor.model.standard.name.as_deref(),
            Some("My Clone")
        );
    }
    assert_eq!(app.test_form().text("$IGUID"), "1400000000");
    assert_eq!(app.test_form().text("$IGUID_D"), "1400000001");
    assert_eq!(app.test_form().text("$INAME"), "My Clone");
    // Only the name and the GUIDs change (73821).
    assert!(
        app.test_form()
            .text("$IDESC")
            .starts_with("A small and agile")
    );
    let clone_path = tmp.path().join("clone.xml");
    app.test_export_to(&clone_path).expect("clone export");
    let xml = std::fs::read_to_string(&clone_path).expect("clone file");
    assert!(
        xml.contains("<ModOp GUID='114341' Type=\"addNextSibling\">"),
        "{}",
        &xml[..xml.len().min(400)]
    );
    let out = parse_export(&clone_path);
    assert_eq!(out.doc.attr(out.modop, "GUID").as_deref(), Some("114341"));
    assert_eq!(
        out.doc.attr(out.modop, "Type").as_deref(),
        Some("addNextSibling")
    );
    assert_eq!(out.doc.attr(out.modop, "Path"), None);
    assert_eq!(
        text_of(&out.doc, out.asset, &["Template"]).as_deref(),
        Some("TradeShip")
    );
    assert_eq!(
        text_of(&out.doc, out.asset, &["Values", "Standard", "GUID"]).as_deref(),
        Some("1400000000")
    );
    assert_eq!(
        text_of(&out.doc, out.asset, &["Values", "Standard", "Name"]).as_deref(),
        Some("My Clone")
    );
    assert_eq!(
        text_of(&out.doc, out.asset, &["Values", "Standard", "IconFilename"]).as_deref(),
        // There is no PNG to pack, so the ship keeps its icon.
        Some("data/ui/2kimages/main/3dicons/ships/icon_ship_schooner.png")
    );
    assert_eq!(
        text_of(
            &out.doc,
            out.asset,
            &["Values", "Standard", "InfoDescription"]
        )
        .as_deref(),
        Some("1400000001")
    );
    // A complete ship asset, not just a Standard shell.
    assert_eq!(
        text_of(&out.doc, out.asset, &["Values", "Walking", "ForwardSpeed"]).as_deref(),
        Some("4.4")
    );
    assert_eq!(
        text_of(
            &out.doc,
            out.asset,
            &["Values", "Walking", "PathPlannerLayer"]
        )
        .as_deref(),
        Some("Water")
    );
    assert_eq!(
        text_of(&out.doc, out.asset, &["Values", "Mesh", "MeshPlacement"]).as_deref(),
        Some("OnWaterSlope")
    );
    assert_eq!(
        text_of(
            &out.doc,
            out.asset,
            &["Values", "Selection", "MultiSelectable"]
        )
        .as_deref(),
        Some("1")
    );
    assert!(
        out.doc
            .find_path(out.asset, &["Values", "Selection", "Selectable"])
            .is_none()
    );
    assert_eq!(
        text_of(
            &out.doc,
            out.asset,
            &["Values", "ItemContainer", "SocketCount"]
        )
        .as_deref(),
        Some("1")
    );
    assert_eq!(
        text_of(
            &out.doc,
            out.asset,
            &["Values", "ItemContainer", "SlotCount"]
        )
        .as_deref(),
        Some("2")
    );
    let items = cost_items(&out.doc, out.asset);
    assert_eq!(items.len(), 2);
    assert_eq!(
        text_of(&out.doc, items[0], &["Ingredient"]).as_deref(),
        Some("1010196")
    );
    assert_eq!(
        text_of(&out.doc, items[0], &["Amount"]).as_deref(),
        Some("20")
    );
    assert_eq!(
        text_of(&out.doc, items[1], &["Ingredient"]).as_deref(),
        Some("1010210")
    );
    assert_eq!(
        text_of(&out.doc, items[1], &["Amount"]).as_deref(),
        Some("10")
    );
    assert_eq!(
        text_of(
            &out.doc,
            out.asset,
            &["Values", "Cost", "InfluenceCostType"]
        )
        .as_deref(),
        Some("TradeShip")
    );
    assert_eq!(
        text_of(
            &out.doc,
            out.asset,
            &["Values", "Cost", "InfluenceCostPoints"]
        )
        .as_deref(),
        Some("2")
    );
    assert_eq!(
        text_of(
            &out.doc,
            out.asset,
            &["Values", "ShipMaintenance", "Maintenance"]
        )
        .as_deref(),
        Some("15")
    );
    assert_eq!(
        text_of(
            &out.doc,
            out.asset,
            &["Values", "Craftable", "CraftingTime"]
        )
        .as_deref(),
        Some("180000")
    );
    assert_eq!(
        text_of(
            &out.doc,
            out.asset,
            &["Values", "ExpeditionAttribute", "BaseMorale"]
        )
        .as_deref(),
        Some("10")
    );
    assert_eq!(
        text_of(
            &out.doc,
            out.asset,
            &["Values", "ExpeditionAttribute", "ItemDifficulties"]
        )
        .as_deref(),
        Some("Hard")
    );
    assert_eq!(
        text_of(
            &out.doc,
            out.asset,
            &["Values", "ExpeditionAttribute", "FluffText"]
        )
        .as_deref(),
        Some("1400000001")
    );
    assert_eq!(
        text_of(
            &out.doc,
            out.asset,
            &["Values", "Object", "Variations", "Item", "Filename"]
        )
        .as_deref(),
        Some("data/graphics/vehicle/schooner/schooner.cfg")
    );
    let skins = out
        .doc
        .find_path(out.asset, &["Values", "Object", "Skins", "SkinList"])
        .expect("clone keeps the skins");
    let skin_guids: Vec<String> = out
        .doc
        .children_named(skins, "Item")
        .filter_map(|item| text_of(&out.doc, item, &["SkinAssetGuid"]))
        .collect();
    assert_eq!(skin_guids, vec!["133393".to_string(), "133404".to_string()]);
    let status = app.test_export_status().expect("status").to_owned();
    assert!(status.contains("export_ok: true"), "{status}");
    assert!(status.contains("export_is_new: true"), "{status}");
    // Reload after the clone goes back to the source catalog record.
    app.test_click("$BTRELOAD");
    assert_eq!(app.test_form().text("$IGUID"), "100438");
    assert_eq!(app.test_form().text("$INAME"), "Schooner");
    assert!(!app.test_state().unwrap().cloned);

    // --- F10 / Ctrl+S export uses `--auto-save` without dialog or message box.
    app.test_edit_text("$INAME", "Auto Saved");
    app.test_key(0x79, false); // F10
    let status = app.test_export_status().expect("status").to_owned();
    assert!(status.contains("export_ok: true"), "{status}");
    assert!(
        status.contains(&auto_path.display().to_string()),
        "{status}"
    );
    let out = parse_export(&auto_path);
    assert_eq!(out.doc.attr(out.modop, "GUID").as_deref(), Some("100438"));
    assert_eq!(
        text_of(&out.doc, out.asset, &["Values", "Standard", "Name"]).as_deref(),
        Some("Auto Saved")
    );
    assert_eq!(
        text_of(&out.doc, out.asset, &["Values", "Standard", "IconFilename"]).as_deref(),
        // There is no PNG to pack, so the ship keeps its icon.
        Some("data/ui/2kimages/main/3dicons/ships/icon_ship_schooner.png")
    );
    assert_eq!(
        text_of(
            &out.doc,
            out.asset,
            &["Values", "Standard", "InfoDescription"]
        )
        .as_deref(),
        Some("1083")
    );

    // --- Wave 7a picker arms (picker seam; no modal dialogs).
    // $BTMODEL (73726–73732): #_lModels chooser updates $BTMODEL/$IMODELGUID.
    app.test_edit_text("$IMODELGUID", "999999");
    assert_eq!(app.test_state().unwrap().model_guid, "999999");
    app.test_set_picker_result("100438");
    app.test_click("$BTMODEL");
    assert_eq!(app.test_form().text("$BTMODEL"), "Schooner");
    assert_eq!(app.test_form().text("$IMODELGUID"), "100438");
    assert_eq!(app.test_state().unwrap().model_guid, "100438");
    assert_eq!(app.test_state().unwrap().model_label, "Schooner");
    assert_eq!(
        app.test_state().unwrap().editor.model.model_guid.as_deref(),
        Some("100438")
    );

    // $BTMODELVIEW (73733–73734): toggle opens and closes the in-process viewer.
    app.test_click("$BTMODELVIEW");
    assert!(
        app.test_model_viewer()
            .is_some_and(|viewer| !viewer.is_closed()),
        "model viewer opens for $IMODELGUID"
    );
    app.test_click("$BTMODELVIEW");
    assert!(
        app.test_model_viewer().is_none(),
        "second $BTMODELVIEW click closes and drops the viewer"
    );

    // $BTFIXEDCARGO (73707–73717): #_pProducts sets label + fixed slot content.
    app.test_set_picker_result("1010196");
    app.test_click("$BTFIXEDCARGO");
    assert_eq!(app.test_form().text("$BTFIXEDCARGO"), "Timber");
    assert_eq!(app.test_form().text("$IFIXEDCARGOGUID"), "1010196");
    assert_eq!(app.test_state().unwrap().fixed_cargo_label, "Timber");
    assert_eq!(
        app.test_state()
            .unwrap()
            .editor
            .model
            .fixed_slot_content
            .as_deref(),
        Some("1010196")
    );

    // $BTINGREDIENT1..4 (CHECKINGREDIENTS, $MAX_ING = 4): slot 1 keeps the
    // loaded amount 20; empty slot 3 defaults to amount 10.
    app.test_set_picker_result("1010017");
    app.test_click("$BTINGREDIENT1");
    assert_eq!(app.test_form().text("$IINGREDIENTGUID1"), "1010017");
    assert_eq!(app.test_form().text("$IAMOUNT1"), "20");
    app.test_set_picker_result("1010192");
    app.test_click("$BTINGREDIENT3");
    assert_eq!(app.test_form().text("$IINGREDIENTGUID3"), "1010192");
    assert_eq!(app.test_form().text("$IAMOUNT3"), "10");
    {
        let state = app.test_state().expect("state");
        assert_eq!(state.editor.model.costs.len(), 3);
        assert_eq!(
            state.editor.model.costs[0].ingredient.as_deref(),
            Some("1010017")
        );
        assert_eq!(state.editor.model.costs[0].amount.as_deref(), Some("20"));
        assert_eq!(
            state.editor.model.costs[2].ingredient.as_deref(),
            Some("1010192")
        );
        assert_eq!(state.editor.model.costs[2].amount.as_deref(), Some("10"));
    }

    // $BTEXP5 / $BTEXP6 (SETEXPEDITION 49320–49334): #_lExpedition, attribute
    // mapping from $ODICTEXP, Perk* amount 1 vs ability amount 15.
    app.test_set_picker_result("12260");
    app.test_click("$BTEXP6");
    assert_eq!(app.test_form().text("$BTEXP6"), "Jack of all Traits");
    assert_eq!(app.test_form().text("$IEXPGUID6"), "PerkJackOfAllTraits");
    assert_eq!(app.test_form().text("$IEXP6"), "1");
    app.test_set_picker_result("3924");
    app.test_click("$BTEXP5");
    assert_eq!(app.test_form().text("$BTEXP5"), "Medicine");
    assert_eq!(app.test_form().text("$IEXPGUID5"), "Medicine");
    assert_eq!(app.test_form().text("$IEXP5"), "15");
    {
        let state = app.test_state().expect("state");
        let attributes = &state.editor.model.expedition.attributes;
        assert!(
            attributes.iter().any(|entry| {
                entry.attribute.as_deref() == Some("PerkJackOfAllTraits")
                    && entry.amount.as_deref() == Some("1")
            }),
            "{attributes:?}"
        );
        assert!(
            attributes.iter().any(|entry| {
                entry.attribute.as_deref() == Some("Medicine")
                    && entry.amount.as_deref() == Some("15")
            }),
            "{attributes:?}"
        );
    }

    // Trigger target pick (CHECKTRIGGERRADIO): object target gets GUID, amount
    // 1 and label; an empty paired row receives the same target.
    app.test_set_checked("$CTRIGGEROBJECT", true);
    app.test_click("$CTRIGGEROBJECT");
    assert_eq!(app.test_state().unwrap().trigger.mode, TriggerMode::Objects);
    let unlock_object_was_empty = app
        .test_state()
        .unwrap()
        .trigger
        .unlock_object
        .guid
        .trim()
        .is_empty();
    app.test_set_picker_result("15000001");
    app.test_click("$BTTRIGGERUNHIDEOBJECT");
    assert_eq!(app.test_form().text("$BTTRIGGERUNHIDEOBJECT"), "Workers");
    assert_eq!(app.test_form().text("$ITRIGGERUNHIDEOBJECT"), "1");
    assert_eq!(
        app.test_form().text("$ITRIGGERUNHIDEOBJECTGUID"),
        "15000001"
    );
    {
        let trigger = app.test_state().unwrap().trigger.clone();
        assert_eq!(trigger.unhide_object.guid, "15000001");
        assert_eq!(trigger.unhide_object.amount, "1");
        assert_eq!(trigger.unhide_object.label, "Workers");
        if unlock_object_was_empty {
            assert_eq!(trigger.unlock_object.guid, "15000001");
            assert_eq!(trigger.unlock_object.amount, "1");
        }
    }

    // --- Wave 7b: IMPORTOBJECT (F9) → LOADOBJECT (114166, back to Schooner).
    app.test_set_import_result(Some("Ship->114166"));
    app.test_key(0x78, false);
    assert_eq!(app.test_form().text("$IGUID"), "114166");
    assert_eq!(app.test_state().unwrap().editor.model.guid, "114166");
    app.test_load_finder_result("100438");
    assert_eq!(app.test_form().text("$IGUID"), "100438");
    assert_eq!(app.test_state().unwrap().guid(), "100438");

    // Quick-save DEFSAVE + DEFLOAD into a temp sandbox workspace.
    let quick_root = tmp.path().join("quicksave");
    app.test_set_quick_root(&quick_root);
    app.test_form().set_text("$INAME", "Quick Saved Ship");
    app.test_quick_save();
    let quick_file = quick_root.join("Temp").join("vehicles.quick");
    assert!(quick_file.is_file(), "DEFSAVE writes vehicles.quick");
    app.test_form().set_text("$INAME", "Changed");
    app.test_quick_load();
    assert_eq!(app.test_form().text("$INAME"), "Quick Saved Ship");
    assert!(!quick_file.exists(), "DEFLOAD consumes vehicles.quick");

    // --- Keyboard: F5 (current editor) is a no-op; F1 requests Product.
    app.test_key(0x74, false);
    assert_eq!(app.run_loop(), None, "F5 keeps the Vehicle editor");
    assert!(app.test_state().is_some(), "F5 did not quit the session");
    app.test_key(0x70, false);
    assert_eq!(
        app.run_loop(),
        Some(EditorKind::Product),
        "F1 requests the Product editor"
    );
    assert!(
        quick_file.is_file(),
        "request_editor saves vehicles.quick before switching"
    );

    // Cross-editor handoff: Farm GUID queues Farm + pending GUID.
    app.test_load_finder_result("1010262");
    assert_eq!(app.test_next_editor(), Some(EditorKind::Farm));
    assert_eq!(
        modtool_gui::app::take_pending_load_guid().as_deref(),
        Some("1010262")
    );
}
