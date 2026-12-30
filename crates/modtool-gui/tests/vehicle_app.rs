//! The ship editor with the ships of the game: what it shows, what the buttons
//! do and what is exported. Every test loads the whole catalog once.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use modtool_core::Document;
use modtool_features::export::{SaveXml, plan_export};
use modtool_features::ship::Ship;
use modtool_gui::editors::trigger_state::TriggerMode;
use modtool_gui::editors::vehicle::VehicleApp;
use modtool_gui::program::app::{EditorKind, LaunchOptions};
use modtool_mods::compiler::LegacyEditor;
use windows_sys::Win32::UI::WindowsAndMessaging::{SendMessageW, WM_LBUTTONDOWN, WM_LBUTTONUP};

/// One catalog at a time: it needs much memory.
static HEAVY: Mutex<()> = Mutex::new(());

fn heavy_lock() -> MutexGuard<'static, ()> {
    HEAVY
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn options(guid: &str) -> LaunchOptions {
    LaunchOptions {
        editor: EditorKind::Vehicle,
        guid: Some(guid.to_owned()),
        exit_after_bind: true,
        auto_close_ms: Some(180_000),
        ..Default::default()
    }
}

/// The editor after it has loaded its ship.
fn open(options: LaunchOptions) -> VehicleApp {
    let mut app = VehicleApp::new(options).expect("the editor opens");
    assert_eq!(app.run_loop(), None);
    assert!(app.test_ship().is_some(), "the ship is loaded");
    app
}

fn ship(app: &VehicleApp) -> Ship {
    app.test_ship().unwrap()
}

#[track_caller]
fn assert_fields(app: &VehicleApp, fields: &[(&str, &str)]) {
    for (var, expected) in fields {
        assert_eq!(app.test_form().text(var), *expected, "{var}");
    }
}

/// The file that the editor writes.
struct Export(Document);

impl Export {
    fn write(app: &mut VehicleApp, path: &Path) -> Self {
        let xml = app.test_export_to(path).expect("the file is written");
        assert!(xml.contains("<!-- Author: Pogobuckel -->"), "{xml}");
        let status = app.test_export_status().unwrap();
        assert!(status.contains("export_ok: true"), "{status}");
        Self(Document::parse(&xml).expect("the file is XML"))
    }

    /// Values below `<Values>` of the ship.
    fn all(&self, path: &str) -> Vec<String> {
        self.0
            .select(&format!("/ModOps/ModOp[1]/Asset/Values/{path}"))
            .into_iter()
            .map(|node| self.0.text_content(node).unwrap_or_default().into_owned())
            .collect()
    }

    #[track_caller]
    fn assert_values(&self, values: &[(&str, &str)]) {
        for (path, expected) in values {
            assert_eq!(self.all(path), [*expected], "{path}");
        }
    }

    /// Type and GUID of every `<ModOp>`.
    fn operations(&self) -> Vec<(String, String)> {
        let attr = |node, name| self.0.attr(node, name).unwrap_or_default().into_owned();
        self.0
            .select("/ModOps/ModOp")
            .into_iter()
            .map(|node| (attr(node, "Type"), attr(node, "GUID")))
            .collect()
    }
}

#[test]
fn the_schooner_fills_every_field() {
    let _heavy = heavy_lock();
    let folder = tempfile::tempdir().unwrap();
    let report = folder.path().join("report.txt");
    let app = open(LaunchOptions {
        dump_report: Some(report.clone()),
        ..options("100438")
    });
    assert_fields(
        &app,
        &[
            ("$IGUID", "100438"),
            ("$INAME", "Schooner"),
            ("$IGUID_D", "1083"),
            ("$LBAPPTITLE", ""),
            (
                "$IDESC",
                "A small and agile trade ship, with a small cargo capacity.",
            ),
            ("$BTTEMPLATE", "TradeShip"),
            // GETMODELID: the first ship with this model file.
            ("$IMODELGUID", "100438"),
            ("$BTMODEL", "Schooner"),
            ("$INUMITEMSLOTS", "1"),
            ("$INUMCARGOSLOTS", "2"),
            ("$ICARGOSTACK", "50"),
            ("$IMAINTENANCE", "15"),
            ("$IINFLUENCE", "2"),
            ("$ICRAFTINGTIME", "180"),
            ("$IFIXEDCARGOGUID", ""),
            ("$BTFIXEDCARGO", "All"),
            ("$VEHICLEPROPERTIES[0]", "4.4"),
            ("$VEHICLEPROPERTIES[1]", "2"),
            ("$VEHICLEPROPERTIES[2]", "4"),
            ("$VEHICLEPROPERTIES[3]", "4"),
            ("$VEHICLEPROPERTIES[4]", "75"),
            ("$VEHICLEPROPERTIES[5]", ""),
            ("$VEHICLEPROPERTIES[6]", "-35"),
            ("$VEHICLEPROPERTIES[7]", "0.5"),
            ("$VEHICLEPROPERTIES[8]", "1.8"),
            ("$ATTACKERPROPERTIES[0]", ""),
            ("$ATTACKERPROPERTIES[7]", ""),
            ("$ATTACKABLEPROPERTIES[0]", "1000"),
            ("$ATTACKABLEPROPERTIES[1]", "0.833"),
            ("$ATTACKABLEPROPERTIES[2]", ""),
            ("$ATTACKABLEPROPERTIES[3]", "150"),
            ("$ATTACKABLEPROPERTIES[4]", "60"),
            ("$ATTACKABLEPROPERTIES[5]", ""),
            ("$IINGREDIENTGUID1", "1010196"),
            ("$IAMOUNT1", "20"),
            ("$IINGREDIENTGUID2", "1010210"),
            ("$IAMOUNT2", "10"),
            ("$IINGREDIENTGUID3", ""),
            ("$IAMOUNT3", ""),
            ("$IEXPBASEMORALE", "10"),
            ("$BTEXP1", "Naval Power"),
            ("$IEXP1", ""),
            ("$IEXPGUID1", "Might"),
            ("$BTEXP2", "Navigation"),
            ("$IEXP2", "20"),
            ("$BTEXP3", "Trade Ship"),
            ("$IEXPGUID3", "PerkTradeShip"),
            ("$BTEXP4", "Sailing Ship"),
            ("$IEXP4", "1"),
            ("$BTEXP5", ""),
            ("$IEXPGUID5", ""),
            ("$TRADEROUTEPROPERTIES[0]", "50"),
            ("$TRADEROUTEPROPERTIES[1]", "8"),
            ("$TRADEROUTEPROPERTIES[2]", "400"),
            ("$TRADEROUTEPROPERTIES[3]", "1"),
            ("$TRADEROUTEPROPERTIES[4]", "40"),
            ("$IHARBOURRANGE", "28"),
            ("$TRADERREROLLCOSTBASE", "5000"),
            ("$TRADERREROLLCOSTINCREASE", "5000"),
        ],
    );
    let form = app.test_form();
    assert_eq!(ship(&app).skins, ["133393", "133404"]);
    // The upper arrow: no "1,000", this text goes into the mod (59529).
    form.set_text("$IEXPBASEMORALE", "999");
    let arrows = form.updown().unwrap();
    unsafe {
        SendMessageW(arrows, WM_LBUTTONDOWN, 1, 4 << 16 | 8);
        SendMessageW(arrows, WM_LBUTTONUP, 0, 4 << 16 | 8);
    }
    assert_eq!(form.text("$IEXPBASEMORALE"), "1000");
    assert!(form.is_checked("$CSHIPSELECTABLE"));
    assert!(form.is_checked("$CSHIPMULTISELECTABLE"));
    assert!(!form.is_checked("$CSPECIALMOVEMENTTYPE"));
    assert_eq!(form.combo_selected("$CMESHPLACEMENT"), Some(1));
    assert_eq!(form.combo_selected("$CPATHPLANNERLAYER"), Some(1));
    assert_eq!(form.comboex_count("$CPROJECTILE"), 17);
    assert_eq!(form.comboex_selected("$CPROJECTILE"), Some(0));
    assert!(form.is_checked("$AUTOSHIPCARGO"));
    assert!(form.is_checked("$CTRIGGERTRUE"));
    assert!(!form.is_enabled_var("$ITRIGGERUNHIDEPOPULATION"));
    assert!(!form.is_enabled_var("$ITRIGGERUNHIDEOBJECT"));

    let report = std::fs::read_to_string(report).unwrap();
    assert!(report.contains("assets_loaded: true"), "{report}");
    assert!(report.contains("main_child_windows: 252"), "{report}");
}

#[test]
fn a_changed_ship_of_the_game_is_replaced() {
    let _heavy = heavy_lock();
    let folder = tempfile::tempdir().unwrap();
    let path = |name: &str| folder.path().join(name);
    let mut app = open(options("100438"));

    let file = Export::write(&mut app, &path("unchanged.xml"));
    // The ship, its place in the shipyard and its skins.
    let expected = [
        ("Replace", "100438"),
        ("add", "1010520"),
        ("remove", "1010520"),
        ("addprevsibling", "1010520"),
        ("Replace", "133393"),
        ("Replace", "133404"),
    ]
    .map(|(kind, guid)| (kind.to_owned(), guid.to_owned()));
    assert_eq!(file.operations(), expected);
    let first = file.0.select("/ModOps/ModOp")[0];
    assert_eq!(file.0.attr(first, "Path").as_deref(), Some("/"));
    let xml = file.0.to_string();
    for part in [
        "<Template>TradeShip</Template>",
        "<ModToolVersion>24.10.2022</ModToolVersion>",
        "<ModToolAuthor>",
        "<ModToolTrigger>",
        "<ModToolMenu>1010520;1004380;",
    ] {
        assert!(xml.contains(part), "{part} is missing in {xml}");
    }
    file.assert_values(&[
        ("Standard/GUID", "100438"),
        ("Standard/Name", "Schooner"),
        ("Standard/InfoDescription", "1083"),
        (
            "Standard/IconFilename",
            // There is no PNG to pack, so the ship keeps its icon.
            "data/ui/2kimages/main/3dicons/ships/icon_ship_schooner.png",
        ),
        ("ItemContainer/StackLimit", "50"),
    ]);
    assert_eq!(app.test_form().text("$IGUID_D"), "1083");

    app.test_edit_text("$IAMOUNT1", "30");
    app.test_edit_text("$VEHICLEPROPERTIES[0]", "5.5");
    app.test_set_checked("$CSHIPMULTISELECTABLE", false);
    let file = Export::write(&mut app, &path("edited.xml"));
    assert_eq!(
        file.all("Cost/Costs/Item/Ingredient"),
        ["1010196", "1010210", "", ""]
    );
    assert_eq!(file.all("Cost/Costs/Item/Amount"), ["30", "10", "", ""]);
    file.assert_values(&[
        ("Walking/ForwardSpeed", "5.5"),
        ("Selection/Selectable", "1"),
        ("Selection/MultiSelectable", "0"),
        // Without a field in the editor
        ("Walking/ReservationLength", "9"),
        ("Walking/TurnDeceleration", "0"),
        ("Cost/InfluenceCostPoints", "2"),
        (
            "Object/Variations/Item/Filename",
            "data/graphics/vehicle/schooner/schooner.cfg",
        ),
        ("ExpeditionAttribute/ItemDifficulties", "Hard"),
    ]);
    assert_eq!(file.all("TradeRouteVehicle").len(), 1);
    assert_eq!(file.all("MetaPersistent").len(), 1);
    assert_eq!(
        file.all("Object/Skins/SkinList/Item/SkinAssetGuid"),
        ["133393", "133404"]
    );

    // A changed description gets a text GUID of its own, once.
    app.test_edit_text("$IDESC", "A custom schooner.");
    assert_eq!(app.test_form().text("$IGUID_D"), "1083");
    let file = Export::write(&mut app, &path("description.xml"));
    let text = app.test_form().text("$IGUID_D");
    assert!(text.parse::<u64>().unwrap() >= 1_400_000_000, "{text}");
    file.assert_values(&[("Standard/InfoDescription", &text)]);
    let file = Export::write(&mut app, &path("again.xml"));
    file.assert_values(&[("Standard/InfoDescription", &text)]);

    // The save window gets the same object and the icon.
    let icon = path("icon_vehicle.png");
    std::fs::write(&icon, b"\x89PNG\r\n\x1a\n").unwrap();
    app.test_set_current_icon(&icon.to_string_lossy());
    let request = app.build_create_mod_request().unwrap().export;
    assert_eq!(request.editor, LegacyEditor::Vehicle);
    assert_eq!(request.object_name, "Schooner");
    assert_eq!(request.object_guid, "100438");
    assert_eq!(request.region, "");
    assert_eq!(request.icon_source.as_deref(), Some(icon.as_path()));
    let SaveXml::Inline(xml) = &request.save else {
        panic!("the request has its XML");
    };
    assert!(xml.contains("<ModTool>") && xml.contains("<GUID>100438</GUID>"));
    let name = plan_export(&request).unwrap().folder_name;
    assert!(name.starts_with('_') && !name.ends_with("_aw"), "{name}");
}

#[test]
fn an_airship_keeps_its_costs_and_the_cargo_follows_the_settings() {
    let _heavy = heavy_lock();
    let folder = tempfile::tempdir().unwrap();
    let mut app = open(options("114166"));
    assert_fields(
        &app,
        &[
            ("$BTTEMPLATE", "AirShip"),
            ("$INUMITEMSLOTS", "2"),
            ("$INUMCARGOSLOTS", "4"),
            ("$IMAINTENANCE", "1200"),
            ("$IINFLUENCE", "6"),
            // Amounts without a material show the default one (51218).
            ("$IINGREDIENTGUID1", "1010017"),
            ("$IAMOUNT1", "25"),
            ("$IINGREDIENTGUID2", "1010196"),
            ("$IAMOUNT2", "50"),
            ("$IINGREDIENTGUID3", "1010224"),
            ("$IAMOUNT3", "25"),
            ("$IINGREDIENTGUID4", ""),
            ("$IAMOUNT4", ""),
        ],
    );
    assert_eq!(ship(&app).skins.len(), 5);
    assert_eq!(
        ship(&app).model_file,
        "data/dlc03/graphics/vehicles/airships/airships.cfg"
    );
    assert_ne!(app.test_form().text("$IMODELGUID"), "");

    // Auto cargo: the normal transfer amount is the cargo of this ship.
    app.test_edit_text("$TRADEROUTEPROPERTIES[0]", "60");
    assert_fields(&app, &[("$ICARGOSTACK", "60")]);
    // Without it a changed amount still goes to this ship (73636), but the
    // slot size may be different.
    app.test_set_checked("$AUTOSHIPCARGO", false);
    app.test_edit_text("$TRADEROUTEPROPERTIES[0]", "70");
    assert_fields(&app, &[("$ICARGOSTACK", "70")]);
    app.test_edit_text("$ICARGOSTACK", "65");
    assert_eq!(ship(&app).stack_limit, "65");
    app.test_set_checked("$AUTOSHIPCARGO", true);
    assert_eq!(ship(&app).stack_limit, "70");
    // A ship for one good follows the amount for oil.
    app.test_edit_text("$IFIXEDCARGOGUID", "1010196");
    app.test_edit_text("$TRADEROUTEPROPERTIES[2]", "450");
    assert_fields(&app, &[("$ICARGOSTACK", "450")]);

    app.test_edit_text("$IAMOUNT1", "30");
    let file = Export::write(&mut app, &folder.path().join("airship.xml"));
    assert_eq!(
        file.operations()[0],
        ("Replace".to_owned(), "114166".to_owned())
    );
    assert_eq!(file.all("Cost/Costs/Item/Amount"), ["30", "50", "25", ""]);
    file.assert_values(&[
        ("ItemContainer/SlotCount", "4"),
        ("ItemContainer/SocketCount", "2"),
        ("ItemContainer/StackLimit", "450"),
        ("ItemContainer/FixedSlotContent", "1010196"),
    ]);
}

#[test]
fn a_clone_uses_the_guids_of_its_creator() {
    let _heavy = heavy_lock();
    let creator = LaunchOptions {
        creator: Some("Vadim".to_owned()),
        ..options("100438")
    };
    assert!(
        VehicleApp::new(LaunchOptions {
            no_load: true,
            ..creator.clone()
        })
        .is_err(),
        "--creator needs --guid-registry"
    );
    let registry =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_research/guid-ranges/1800-guids.md");
    if !registry.is_file() {
        eprintln!("SKIP: GUID range snapshot missing");
        return;
    }
    let folder = tempfile::tempdir().unwrap();
    let mut app = open(LaunchOptions {
        guid_registry: Some(registry),
        ..creator
    });
    app.test_clone("Vadim Clipper");
    let file = Export::write(&mut app, &folder.path().join("clone.xml"));
    assert_eq!(
        file.operations()[0],
        ("addNextSibling".to_owned(), "114341".to_owned())
    );
    file.assert_values(&[
        ("Standard/GUID", "2000100000"),
        ("Standard/InfoDescription", "2000100001"),
        ("Standard/Name", "Vadim Clipper"),
        ("Walking/ForwardSpeed", "4.4"),
    ]);

    // So does the new text of a ship of the game.
    app.test_load_finder_result("100438");
    app.test_edit_text("$IDESC", "A description of my own.");
    let file = Export::write(&mut app, &folder.path().join("text.xml"));
    let text = app.test_form().text("$IGUID_D");
    let number: u32 = text.parse().unwrap();
    assert!((2_000_100_000..=2_000_100_999).contains(&number), "{text}");
    file.assert_values(&[
        ("Standard/GUID", "100438"),
        ("Standard/InfoDescription", &text),
    ]);
}

#[test]
fn buttons_and_fields_change_the_ship() {
    let _heavy = heavy_lock();
    let mut app = open(options("100438"));

    // Every reset button restores its own field. The original wrote all
    // defaults into the first one (73766).
    app.test_edit_text("$TRADEROUTEPROPERTIES[0]", "77");
    for (field, button, default) in [
        (
            "$TRADEROUTEPROPERTIES[1]",
            "$TRADEROUTEPROPERTIESRESET[1]",
            "8",
        ),
        (
            "$TRADEROUTEPROPERTIES[2]",
            "$TRADEROUTEPROPERTIESRESET[2]",
            "400",
        ),
        (
            "$TRADEROUTEPROPERTIES[3]",
            "$TRADEROUTEPROPERTIESRESET[3]",
            "1",
        ),
        (
            "$TRADEROUTEPROPERTIES[4]",
            "$TRADEROUTEPROPERTIESRESET[4]",
            "40",
        ),
        ("$IHARBOURRANGE", "$BTHARBOURRANGERESET", "28"),
        ("$TRADERREROLLCOSTBASE", "$BTRESTORECOST", "5000"),
        ("$TRADERREROLLCOSTINCREASE", "$BTRESTOREINCREASE", "5000"),
    ] {
        for click in [button, "$BTRESTORETRADE"] {
            app.test_edit_text(field, "9");
            app.test_edit_text("$TRADEROUTEPROPERTIES[0]", "77");
            app.test_click(click);
            let first = if click == button { "77" } else { "50" };
            assert_fields(
                &app,
                &[
                    (field, default),
                    ("$TRADEROUTEPROPERTIES[0]", first),
                    ("$ICARGOSTACK", first),
                ],
            );
        }
    }
    app.test_edit_text("$TRADEROUTEPROPERTIES[0]", "77");
    app.test_click("$TRADEROUTEPROPERTIESRESET[0]");
    assert_fields(&app, &[("$ICARGOSTACK", "50")]);

    // The airship box chooses the other two values.
    for (on, mesh, planner) in [(true, "", "Air"), (false, "OnWaterSlope", "Water")] {
        app.test_set_checked("$CSPECIALMOVEMENTTYPE", on);
        let ship = ship(&app);
        assert_eq!(ship.airship, on);
        assert_eq!(ship.mesh_placement, mesh);
        assert_eq!(ship.path_planner_layer, planner);
    }
    app.test_form().combo_select("$CMESHPLACEMENT", 3);
    assert_eq!(ship(&app).mesh_placement, "OnTerrain");

    // Empty at first, which counts as 0 (73700)
    for expected in ["1", "0", "1"] {
        app.test_click("$ATTACKABLEPROPERTIES[5]");
        assert_fields(&app, &[("$ATTACKABLEPROPERTIES[5]", expected)]);
    }

    app.test_form().comboex_select("$CPROJECTILE", 1);
    assert_ne!(ship(&app).projectile, "");
    app.test_form().comboex_select("$CPROJECTILE", 0);
    assert_eq!(ship(&app).projectile, "");

    app.test_edit_text("$IMODELGUID", "1");
    app.test_click("$BTMODELDEF");
    assert_fields(&app, &[("$IMODELGUID", "100438"), ("$BTMODEL", "Schooner")]);
    app.test_form().listview_select("$LSKINS", 0);
    app.test_click("$BTDELSKIN");
    assert_eq!(ship(&app).skins, ["133404"]);
    app.test_click("$BTCLEARSKIN");
    assert!(ship(&app).skins.is_empty());

    // Trigger targets
    app.test_set_picker_result("15000002");
    app.test_click("$BTTRIGGERUNHIDEPOPULATION");
    app.test_edit_text("$ITRIGGERUNHIDEPOPULATION", "5");
    assert_eq!(app.test_trigger().unhide_population.amount, "5");
    assert_eq!(app.test_trigger().unhide_population.guid, "15000002");
    for (radio, mode, population, object) in [
        ("$CTRIGGERPOPULATION", TriggerMode::Population, true, false),
        ("$CTRIGGEROBJECT", TriggerMode::Objects, false, true),
    ] {
        app.test_set_checked(radio, true);
        assert_eq!(app.test_trigger().mode, mode);
        let form = app.test_form();
        assert!(form.is_enabled_var("$ITRIGGERUNHIDEPOPULATION"));
        assert_eq!(form.is_visible_var("$ITRIGGERUNHIDEPOPULATION"), population);
        assert_eq!(form.is_visible_var("$ITRIGGERUNHIDEOBJECT"), object);
    }
    app.test_set_picker_result("15000001");
    app.test_click("$BTTRIGGERUNHIDEOBJECT");
    assert_fields(
        &app,
        &[
            ("$BTTRIGGERUNHIDEOBJECT", "Workers"),
            ("$ITRIGGERUNHIDEOBJECT", "1"),
            ("$ITRIGGERUNHIDEOBJECTGUID", "15000001"),
        ],
    );
    // The empty row beside it gets the same object.
    for target in [
        &app.test_trigger().unhide_object,
        &app.test_trigger().unlock_object,
    ] {
        assert_eq!(target.guid, "15000001");
        assert_eq!(target.amount, "1");
    }
    app.test_set_checked("$CTRIGGERTRUE", true);
    assert_eq!(app.test_trigger().mode, TriggerMode::Always);
    assert!(!app.test_form().is_enabled_var("$ITRIGGERUNHIDEPOPULATION"));

    // Buttons that choose an object
    app.test_set_picker_result("100438");
    app.test_click("$BTMODEL");
    assert_fields(&app, &[("$IMODELGUID", "100438"), ("$BTMODEL", "Schooner")]);
    app.test_click("$BTMODELVIEW");
    assert!(modtool_gui::windows::model_viewer::is_open());
    app.test_click("$BTMODELVIEW");
    assert!(!modtool_gui::windows::model_viewer::is_open());
    app.test_set_picker_result("1010196");
    app.test_click("$BTFIXEDCARGO");
    app.test_set_picker_result("1010017");
    app.test_click("$BTINGREDIENT1");
    app.test_set_picker_result("1010192");
    app.test_click("$BTINGREDIENT3");
    // SETEXPEDITION (49320): 1 for a perk, 15 for an ability
    app.test_set_picker_result("12260");
    app.test_click("$BTEXP6");
    app.test_set_picker_result("3924");
    app.test_click("$BTEXP5");
    assert_fields(
        &app,
        &[
            ("$BTFIXEDCARGO", "Timber"),
            ("$IFIXEDCARGOGUID", "1010196"),
            ("$IINGREDIENTGUID1", "1010017"),
            ("$IAMOUNT1", "20"),
            ("$IINGREDIENTGUID3", "1010192"),
            ("$IAMOUNT3", "10"),
            ("$BTEXP6", "Jack of all Traits"),
            ("$IEXPGUID6", "PerkJackOfAllTraits"),
            ("$IEXP6", "1"),
            ("$BTEXP5", "Medicine"),
            ("$IEXPGUID5", "Medicine"),
            ("$IEXP5", "15"),
        ],
    );
}

#[test]
fn clone_import_save_and_change_of_editor() {
    let _heavy = heavy_lock();
    let folder = tempfile::tempdir().unwrap();
    let auto_save = folder.path().join("auto-save.xml");
    let mut app = open(LaunchOptions {
        auto_save: Some(auto_save.clone()),
        ..options("100438")
    });

    // F10 saves without a question.
    app.test_edit_text("$INAME", "Auto Saved");
    app.test_key(0x79, false);
    let xml = std::fs::read_to_string(&auto_save).unwrap();
    assert!(xml.contains("<Name>Auto Saved</Name>"), "{xml}");

    // F9 and the search load another ship.
    app.test_set_picker_result("114166");
    app.test_key(0x78, false);
    assert_fields(&app, &[("$IGUID", "114166")]);
    app.test_load_finder_result("100438");
    assert_fields(&app, &[("$IGUID", "100438"), ("$INAME", "Schooner")]);

    // Only the name and the GUIDs change (73821).
    let before = app.test_form().text("$IDESC");
    app.test_clone("My Clone");
    assert_fields(
        &app,
        &[
            ("$IGUID", "1400000000"),
            ("$IGUID_D", "1400000001"),
            ("$INAME", "My Clone"),
            ("$IDESC", &before),
        ],
    );
    let file = Export::write(&mut app, &folder.path().join("clone.xml"));
    let first = file.0.select("/ModOps/ModOp")[0];
    assert_eq!(file.0.attr(first, "Path"), None);
    file.assert_values(&[
        ("Standard/GUID", "1400000000"),
        ("Standard/Name", "My Clone"),
        ("Standard/InfoDescription", "1400000001"),
        ("Walking/ForwardSpeed", "4.4"),
        ("Walking/PathPlannerLayer", "Water"),
        ("Mesh/MeshPlacement", "OnWaterSlope"),
        ("Selection/MultiSelectable", "1"),
        ("ItemContainer/SocketCount", "1"),
        ("ItemContainer/SlotCount", "2"),
        ("ShipMaintenance/Maintenance", "15"),
        ("Craftable/CraftingTime", "180000"),
        ("ExpeditionAttribute/BaseMorale", "10"),
        ("ExpeditionAttribute/FluffText", "1400000001"),
    ]);
    assert_eq!(file.all("Cost/Costs/Item/Amount"), ["20", "10", "", ""]);

    // The quick file
    app.test_load_finder_result("100438");
    app.test_set_quick_root(folder.path());
    app.test_edit_text("$INAME", "Quick Saved Ship");
    app.test_quick_save();
    let quick_file = folder.path().join("Temp/vehicles.quick");
    assert!(quick_file.is_file());
    app.test_edit_text("$INAME", "Changed");
    app.test_quick_load();
    assert_fields(&app, &[("$INAME", "Quick Saved Ship")]);
    assert!(!quick_file.exists());

    // F5 is this editor, F1 the one for goods.
    app.test_key(0x74, false);
    assert_eq!(app.test_next_editor(), None);
    app.test_key(0x70, false);
    assert_eq!(app.run_loop(), Some(EditorKind::Product));
    assert!(quick_file.is_file(), "the input is kept for the next start");
    // An object of another editor opens that one.
    app.test_load_finder_result("1010262");
    assert_eq!(app.test_next_editor(), Some(EditorKind::Farm));
}
