use super::*;

const SHIP: &str = "<Asset><Template>TradeShip</Template><Values><Standard><GUID>100438</GUID><Name>Schooner</Name><IconFilename>data/ui/ship.png</IconFilename><InfoDescription>1083</InfoDescription></Standard><Object><Skins><SkinList /></Skins></Object><Mesh /><Walking><ForwardSpeed>5</ForwardSpeed></Walking><Selection><Selectable>1</Selectable><GUIType>Ship</GUIType></Selection><BuildPermit /><Unknown><Kept>yes</Kept></Unknown></Values></Asset>";
const SKIN: &str = "<Asset><Template>Skin</Template><Values><Standard><GUID>133344</GUID><ID>red</ID><Name>Red</Name></Standard><Skin><SkinName>5001</SkinName><SkinDescription>5002</SkinDescription></Skin><Locked /></Values></Asset>";
const YARD: &str = "<Asset><Template>Shipyard</Template><Values><Standard><GUID>1010520</GUID><Name>Yard</Name></Standard><Shipyard><AssemblyOptions><Item><Vehicle>118718</Vehicle></Item><Item><Vehicle>100438</Vehicle></Item></AssemblyOptions></Shipyard></Values></Asset>";

/// The editor with the ship above, in a program folder of its own.
fn open(root: &Path) -> VehicleApp {
    let assets = root.join("bin").join("collection.xml");
    fs::create_dir_all(assets.parent().unwrap()).unwrap();
    fs::create_dir_all(root.join("EditorFiles/_tAll")).unwrap();
    let mut xml = "<ModOps>".to_owned();
    for (guid, asset) in [("100438", SHIP), ("133344", SKIN), ("1010520", YARD)] {
        xml.push_str(&format!(
            "<ModOp GUID=\"{guid}\" Type=\"Replace\" Path=\"/\">{asset}</ModOp>"
        ));
    }
    xml.push_str("</ModOps>");
    fs::write(&assets, xml).unwrap();
    let mut app = VehicleApp::new(LaunchOptions {
        editor: EditorKind::Vehicle,
        assets: Some(assets),
        editor_files: Some(root.join("EditorFiles")),
        guid: Some("100438".to_owned()),
        exit_after_bind: true,
        auto_close_ms: Some(30_000),
        ..Default::default()
    })
    .unwrap();
    app.run_loop();
    app.quit = false;
    app.test_set_export_root(root);
    app
}

fn exported(app: &mut VehicleApp) -> (String, String) {
    let request = app.build_create_mod_request().unwrap();
    let built = modtool_features::export::build_mod(&request.export).unwrap();
    let read = |path: &str| fs::read_to_string(built.mod_dir.join(path)).unwrap();
    let files = (
        read("data/config/export/main/asset/assets.xml"),
        read("data/config/gui/texts_english.xml"),
    );
    fs::remove_dir_all(&built.mod_dir).unwrap();
    files
}

#[test]
fn trade_settings_and_cloned_skins_reach_their_mods() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("app");
    let mut app = open(&root);

    // Trade settings: save, reset, load.
    app.test_edit_text("$TRADEROUTEPROPERTIES[0]", "60");
    assert_eq!(app.form.text("$ICARGOSTACK"), "60");
    app.test_edit_text("$TRADEROUTEPROPERTIES[2]", "444");
    assert_eq!(app.form.text("$ICARGOSTACK"), "60");
    app.test_edit_text("$IHARBOURRANGE", "31");
    let folder = app.save_trade().unwrap();
    assert!(folder.ends_with("new_mods/_0Global"), "{folder:?}");
    assert!(folder.join("modtool.tag").is_file());
    app.test_click("$BTRESTORETRADE");
    assert_eq!(app.form.text("$IHARBOURRANGE"), "28");
    app.test_click("$BTLOADTRADE");
    assert_eq!(app.form.text("$TRADEROUTEPROPERTIES[2]"), "444");
    assert_eq!(app.form.text("$IHARBOURRANGE"), "31");
    app.test_click("$TRADEROUTEPROPERTIESRESET[2]");
    assert_eq!(app.form.text("$TRADEROUTEPROPERTIES[2]"), "400");
    assert_eq!(app.form.text("$TRADEROUTEPROPERTIES[0]"), "60");
    app.test_edit_text("$IHARBOURRANGE", "far");
    assert!(app.save_trade().unwrap_err().contains("far"));

    // Skins: add one of the game, clone it into a mod, use both.
    app.test_set_picker_result("133344");
    app.test_click("$BTADDSKIN");
    app.clone_skin("133344", "Blue & White", "A new look")
        .unwrap();
    assert_eq!(app.form.listview_count("$LSKINS"), 2);
    assert_eq!(app.form.listview_cell("$LSKINS", 1, 0), "Blue & White");
    let clone = app.form.listview_cell("$LSKINS", 1, 1);
    let skin_mod = root.join("new_mods/_skin_blue___white");
    let tag = fs::read_to_string(skin_mod.join("modtool.tag")).unwrap();
    assert_eq!(
        tag,
        format!("[ModTool]\r\nSkin\r\n\r\nGUIDs used:\r\n{clone}\r\n")
    );
    let asset = "data/config/export/main/asset/assets.xml";
    let xml = fs::read_to_string(skin_mod.join(asset)).unwrap();
    assert!(xml.contains(&format!("<GUID>{clone}</GUID>")), "{xml}");
    let (xml, texts) = exported(&mut app);
    assert!(xml.contains(&format!("<SkinAssetGuid>{clone}</SkinAssetGuid>")));
    assert!(xml.contains("<SkinAssetGuid>133344</SkinAssetGuid>"));
    assert!(xml.contains(&format!("<GUID>{clone}</GUID>")));
    assert_eq!(xml.matches("<Template>Skin</Template>").count(), 2);
    assert!(!xml.contains("<ID>red</ID>"));
    assert!(texts.contains("Blue &amp; White") && texts.contains("A new look"));
}

/// 59173: the shipyard list is written when it was changed, not with every
/// save of a ship of the game.
#[test]
fn a_changed_shipyard_list_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = open(&dir.path().join("app"));
    app.load_ship("100438");
    let (xml, _) = exported(&mut app);
    assert!(!xml.contains("AssemblyOptions"), "{xml}");
    // The ship is moved to the first place of the list.
    app.yard.as_mut().unwrap().ships.swap(0, 1);
    let (xml, _) = exported(&mut app);
    assert!(
        xml.contains("AssemblyOptions/Item[Vehicle='100438']"),
        "{xml}"
    );
    assert!(xml.contains("addPrevSibling"), "{xml}");
}

#[test]
fn a_clone_keeps_everything_of_its_source() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = open(&dir.path().join("app"));
    app.texts.insert("1083", "A small ship.");
    app.load_ship("100438");
    app.test_edit_text("$VEHICLEPROPERTIES[0]", "7");
    app.test_clone("Fast Ship");
    assert_eq!(app.form.text("$IDESC"), "A small ship.");
    let guid = app.form.text("$IGUID");
    let (xml, texts) = exported(&mut app);
    for part in [
        "<ModOp GUID=\"114341\" Type=\"addNextSibling\">".to_owned(),
        format!("<GUID>{guid}</GUID>"),
        "<Kept>yes</Kept>".to_owned(),
        "<ForwardSpeed>7</ForwardSpeed>".to_owned(),
        "<IconFilename>data/ui/ship.png</IconFilename>".to_owned(),
    ] {
        assert!(xml.contains(&part), "{part} is missing in {xml}");
    }
    for part in ["BuildPermit", "GUIType"] {
        assert!(!xml.contains(part), "{part} is left in {xml}");
    }
    assert!(texts.contains("Fast Ship") && texts.contains("A small ship."));
    // A clone is in no shipyard yet; "Add loaded" puts it there.
    assert!(!xml.contains("addnextsibling"));
    app.edit_yard(true);
    let (xml, _) = exported(&mut app);
    assert!(
        xml.contains("AssemblyOptions/Item[Vehicle='100438']"),
        "{xml}"
    );

    // The catalog still has the untouched ship.
    app.test_load_finder_result("100438");
    assert_eq!(app.form.text("$IGUID"), "100438");
    assert_eq!(app.form.text("$VEHICLEPROPERTIES[0]"), "5");

    // 72197: the editor is opened again.
    app.test_click("$BTRELOAD");
    assert!(app.quit);
    assert_eq!(app.next_editor, Some(EditorKind::Vehicle));
}

/// 38281: Ctrl+Shift+T is the button of the translation panel.
#[test]
fn ctrl_shift_t_presses_the_translation_button() {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardState, SetKeyboardState};
    let dir = tempfile::tempdir().unwrap();
    let mut app = open(&dir.path().join("app"));
    let shift = |down: bool| {
        // The keys of this thread only, not of the keyboard.
        let mut keys = [0u8; 256];
        unsafe {
            GetKeyboardState(keys.as_mut_ptr());
            keys[0x10] = if down { 0x80 } else { 0 };
            SetKeyboardState(keys.as_ptr());
        }
    };
    let button = app.form.control_id_for_var("$BTTRANS").unwrap();
    let mut pressed = |down: bool| {
        shift(down);
        crate::ui::native::drain_events();
        app.dispatch(UiEvent::Key {
            window: app.form.hwnd as isize,
            vk: u32::from(b'T'),
            ctrl: true,
        });
        crate::ui::native::pump_messages(5);
        crate::ui::native::drain_events()
            .iter()
            .any(|event| matches!(event, UiEvent::Command { id, .. } if *id == button))
    };
    assert!(!pressed(false));
    assert!(pressed(true));
    shift(false);
}

#[test]
fn unsaved_input_survives_an_editor_change() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("app");
    let mut app = open(&root);
    app.test_set_quick_root(&root);
    app.test_clone("Later");
    app.test_edit_text("$IDESC", "Not saved yet");
    app.test_set_checked("$CSPECIALMOVEMENTTYPE", true);
    app.test_set_picker_result("133344");
    app.test_click("$BTADDSKIN");
    let guid = app.form.text("$IGUID");
    app.test_quick_save();
    app.load_ship("100438");
    assert_eq!(app.form.text("$INAME"), "Schooner");
    app.test_quick_load();
    assert_eq!(app.form.text("$IDESC"), "Not saved yet");
    let ship = app.test_ship().unwrap();
    assert_eq!((&ship.guid, ship.name.as_str()), (&guid, "Later"));
    assert!(ship.airship);
    assert_eq!(ship.skins, ["133344"]);
    assert_eq!(ship.path_planner_layer, "Air");
    let text = app.form.text("$IGUID_D");
    let (xml, _) = exported(&mut app);
    assert!(xml.contains(&format!("<GUID>{guid}</GUID>")));
    assert!(xml.contains(&format!("<InfoDescription>{text}</InfoDescription>")));
    assert!(xml.contains("<Kept>yes</Kept>"));
}

#[test]
fn war_airship_opens_and_finds_like_airship() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("app");
    let assets = root.join("bin").join("collection.xml");
    fs::create_dir_all(assets.parent().unwrap()).unwrap();
    fs::create_dir_all(root.join("EditorFiles/_tAll")).unwrap();
    for folder in ["_lAssets", "_lAssets_Items"] {
        fs::create_dir_all(root.join("EditorFiles").join(folder)).unwrap();
        fs::write(root.join("EditorFiles").join(folder).join("xml.list"), "").unwrap();
    }
    let war_airship = "<Asset><Template>WarAirShip</Template><Values><Standard><GUID>1054</GUID><Name>AirshipAgileArmed_Small_SA(Military)</Name></Standard><Walking><ForwardSpeed>15</ForwardSpeed><SpecialMovementType>AirConstantHeight</SpecialMovementType><PathPlannerLayer>Air</PathPlannerLayer></Walking></Values></Asset>";
    let xml = format!(
        "<ModOps><ModOp GUID=\"100438\" Type=\"Replace\" Path=\"/\">{SHIP}</ModOp><ModOp GUID=\"133344\" Type=\"Replace\" Path=\"/\">{SKIN}</ModOp><ModOp GUID=\"1010520\" Type=\"Replace\" Path=\"/\">{YARD}</ModOp><ModOp GUID=\"1054\" Type=\"Replace\" Path=\"/\">{war_airship}</ModOp></ModOps>"
    );
    fs::write(&assets, xml).unwrap();
    let mut app = VehicleApp::new(LaunchOptions {
        editor: EditorKind::Vehicle,
        assets: Some(assets),
        editor_files: Some(root.join("EditorFiles")),
        guid: Some("100438".to_owned()),
        exit_after_bind: true,
        auto_close_ms: Some(30_000),
        ..Default::default()
    })
    .unwrap();
    app.run_loop();
    assert_eq!(app.form.text("$IGUID"), "100438");
    app.test_load_finder_result("1054");
    assert_eq!(app.form.text("$IGUID"), "1054");
    assert_eq!(app.form.text("$BTTEMPLATE"), "WarAirShip");
    let ship = app.test_ship().expect("ship is loaded");
    assert!(ship.airship);
    assert_eq!(ship.path_planner_layer, "Air");
    assert!(app.form.is_checked("$CSPECIALMOVEMENTTYPE"));
    assert_eq!(
        app.form.combo_selected("$CPATHPLANNERLAYER"),
        Some(0),
        "Air"
    );
    assert_eq!(app.form.combo_selected("$CMESHPLACEMENT"), Some(0), "---");
    assert_eq!(
        crate::windows::quickload::editor_of_template("WarAirShip"),
        Some(5)
    );
    app.test_set_export_root(&root);
    let request = app.build_create_mod_request().unwrap();
    assert_eq!(
        request.export.editor,
        modtool_mods::compiler::LegacyEditor::Vehicle
    );
    let built = modtool_features::export::build_mod(&request.export).unwrap();
    let pickup_root = dir.path().join("pickup");
    let layout = modtool_features::modmanager::PickupLayout::new(&pickup_root)
        .with_new_mods_dir(built.mod_dir.parent().unwrap());
    let mut names = modtool_features::translation::GameTextDictionary::new();
    names.add_text("1054", "Airship");
    let report =
        modtool_features::modmanager::pickup_mods(&layout, &names, &built.folder_name).unwrap();
    assert_eq!(report.picked.len(), 1);
    assert_eq!(
        report.picked[0].destination_folder.as_deref(),
        Some("_sShipsMODs")
    );
}

#[test]
fn projectile_choices_and_names_come_from_the_game() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("app");
    let assets = root.join("bin").join("collection.xml");
    fs::create_dir_all(assets.parent().unwrap()).unwrap();
    fs::create_dir_all(root.join("EditorFiles/_tAll")).unwrap();
    fs::create_dir_all(root.join("EditorFiles/Projectile")).unwrap();
    fs::write(
        root.join("EditorFiles/Projectile/xml.list"),
        "102033 [Large_Single_Shot].xml\r\n102267 [Modern_Gun_Small_Shot].xml\r\n102405 [Flamethrower_Small_Shot].xml\r\n111134 [Flamethrower_Small_Shot].xml\r\n",
    )
    .unwrap();
    let ship = |guid: &str, projectile: &str| {
        SHIP.replace("<GUID>100438</GUID>", &format!("<GUID>{guid}</GUID>"))
            .replace(
                "<Mesh />",
                &format!(
                    "<Attacker><ProjectileAsset>{projectile}</ProjectileAsset></Attacker><Mesh />"
                ),
            )
    };
    let projectile = |guid: &str, name: &str, template: &str| {
        format!(
            "<Asset><Template>{template}</Template><Values><Standard><GUID>{guid}</GUID><Name>{name}</Name></Standard></Values></Asset>"
        )
    };
    let mut xml = "<ModOps>".to_owned();
    for (guid, asset) in [
        ("100438", ship("100438", "102033")),
        ("7080", ship("7080", "1518")),
        ("133344", SKIN.to_owned()),
        ("1010520", YARD.to_owned()),
        (
            "102033",
            projectile("102033", "Large_Single_Shot_BattleCruiser", "Projectile"),
        ),
        (
            "102267",
            projectile("102267", "Modern_Gun_Small_Shot_Monitor", "Projectile"),
        ),
        (
            "102405",
            projectile("102405", "Flamethrower_Small_Shot_Py", "Projectile"),
        ),
        (
            "111134",
            projectile("111134", "Flamethrower_Small_Shot", "Projectile"),
        ),
        (
            "1518",
            projectile("1518", "RocketProjectile", "ExplodingProjectile"),
        ),
        (
            "101955",
            projectile("101955", "Big_Bertha_Shell", "ExplodingProjectile"),
        ),
    ] {
        xml.push_str(&format!(
            "<ModOp GUID=\"{guid}\" Type=\"Replace\" Path=\"/\">{asset}</ModOp>"
        ));
    }
    xml.push_str("</ModOps>");
    fs::write(&assets, xml).unwrap();
    let mut app = VehicleApp::new(LaunchOptions {
        editor: EditorKind::Vehicle,
        assets: Some(assets),
        editor_files: Some(root.join("EditorFiles")),
        guid: Some("100438".to_owned()),
        exit_after_bind: true,
        auto_close_ms: Some(30_000),
        ..Default::default()
    })
    .unwrap();
    app.run_loop();
    app.quit = false;
    let projectiles = app.test_projectiles();
    assert_eq!(projectiles.len(), 6, "{projectiles:?}");
    assert_eq!(
        projectiles[3],
        (
            "102033".to_owned(),
            "Large_Single_Shot_BattleCruiser".to_owned()
        ),
        "{projectiles:?}"
    );
    for (guid, name) in [
        ("102267", "Modern_Gun_Small_Shot_Monitor"),
        ("102405", "Flamethrower_Small_Shot_Py"),
        ("111134", "Flamethrower_Small_Shot"),
        ("1518", "RocketProjectile"),
        ("101955", "Big_Bertha_Shell"),
    ] {
        assert!(
            projectiles
                .iter()
                .any(|(known, shown)| known == guid && shown == name),
            "{guid} {name}: {projectiles:?}"
        );
    }
    assert_eq!(app.form.comboex_count("$CPROJECTILE"), 7);
    assert_eq!(app.form.comboex_selected("$CPROJECTILE"), Some(4));
    assert_eq!(app.test_ship().unwrap().projectile, "102033");
    app.test_load_finder_result("7080");
    assert_eq!(app.form.text("$IGUID"), "7080");
    assert_eq!(app.test_ship().unwrap().projectile, "1518");
    assert_eq!(app.form.comboex_selected("$CPROJECTILE"), Some(6));
    app.form.comboex_select("$CPROJECTILE", 5);
    assert_eq!(app.test_ship().unwrap().projectile, "102267");
}

#[test]
fn a_right_click_empties_the_field() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = open(&dir.path().join("app"));
    app.test_set_picker_result("1010196");
    app.test_click("$BTINGREDIENT1");
    assert_eq!(app.form.text("$IINGREDIENTGUID1"), "1010196");
    assert_eq!(app.form.text("$IAMOUNT1"), "10");
    app.test_right_click("$BTINGREDIENT1");
    assert_eq!(app.form.text("$IINGREDIENTGUID1"), "");
    assert_eq!(app.form.text("$IAMOUNT1"), "");
    assert!(app.test_ship().unwrap().costs[0].is_empty());
}
