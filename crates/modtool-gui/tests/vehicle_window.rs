//! Native Vehicle (ship) editor window tests: real Win32 controls, classes,
//! ComboBoxEx, triggers and menu wiring. The table itself is checked against
//! the AutoIt inventory in `building_parity.rs`.

use std::collections::BTreeMap;

use modtool_gui::form::Lang;
use modtool_gui::form_data_vehicle::{
    VEHICLE_CONTROLS, VEHICLE_INVENTORY_TOTAL, VEHICLE_MENUS, VEHICLE_WINDOW,
};
use modtool_gui::native::{CreateOptions, NativeForm, inspect};
use modtool_gui::resources::Resources;

fn resources() -> Resources {
    Resources::discover(None, None, None, None, None)
}

fn class_counts(form: &NativeForm) -> (BTreeMap<String, usize>, usize) {
    let children = inspect::children(form.hwnd);
    let mut by_class: BTreeMap<String, usize> = BTreeMap::new();
    for child in &children {
        *by_class.entry(child.class.clone()).or_default() += 1;
    }
    (by_class, children.len())
}

#[test]
fn vehicle_form_creates_real_win32_controls() {
    let form = NativeForm::create(
        &VEHICLE_WINDOW,
        VEHICLE_CONTROLS,
        VEHICLE_MENUS,
        &resources(),
        Lang::English,
        CreateOptions::default(),
    )
    .expect("native Vehicle form is created");
    let (by_class, total) = class_counts(&form);
    assert_eq!(VEHICLE_INVENTORY_TOTAL, 271);
    // 252 child specs - 1 inactive $IGUID input - 1 Dummy ($BTOBJID) = 250
    // child windows; ComboBoxEx32 adds its inner ComboBox child (+1) and the
    // ListView its SysHeader32 child (+1) = 252 enumerated descendants.
    assert_eq!(total, 252, "{by_class:?}");
    assert_eq!(by_class.get("Static").copied(), Some(85));
    assert_eq!(by_class.get("Button").copied(), Some(86));
    assert_eq!(by_class.get("Edit").copied(), Some(74));
    assert_eq!(by_class.get("ComboBox").copied(), Some(3));
    assert_eq!(by_class.get("ComboBoxEx32").copied(), Some(1));
    assert_eq!(by_class.get("SysListView32").copied(), Some(1));
    assert_eq!(by_class.get("SysHeader32").copied(), Some(1));
    assert_eq!(by_class.get("msctls_updown32").copied(), Some(1));
    assert_eq!(form.text("$LBTOP"), "Vehicle Editor");
    assert!(form.comboex_selected("$CPROJECTILE").is_none());
    assert_eq!(form.comboex_count("$CPROJECTILE"), 0);
}

#[test]
fn vehicle_app_initialises_controls_without_loading() {
    use modtool_gui::app::{EditorKind, LaunchOptions};
    use modtool_gui::vehicle_app::VehicleApp;

    let opts = LaunchOptions {
        editor: EditorKind::Vehicle,
        no_load: true,
        ..Default::default()
    };
    let app = VehicleApp::new(opts).expect("VehicleApp starts without catalog");
    let form = app.test_form();
    // `VEHICLE_EDITOR` 73566–73598 / `CREATEVEHICLEGUI`.
    assert_eq!(form.text("$LBTOP"), "Vehicle Editor");
    assert_eq!(form.text("$LBAPPTITLE"), "");
    assert_eq!(form.combo_selected("$CPATHPLANNERLAYER"), Some(0));
    assert_eq!(form.combo_selected("$CMESHPLACEMENT"), Some(0));
    assert_eq!(
        form.comboex_count("$CPROJECTILE"),
        17,
        "\"---\" + 16 shipped projectiles"
    );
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
    assert!(!form.is_enabled_var("$ITRIGGERUNHIDEPOPULATION"));
    assert!(form.is_visible_var("$ITRIGGERUNHIDEPOPULATION"));
    // Vehicle fields, skins list, projectile combo.
    for var in [
        "$CPROJECTILE",
        "$LSKINS",
        "$ATTACKABLEPROPERTIES[5]",
        "$ICARGOSTACK",
    ] {
        assert!(form.hwnd_by_var(var).is_some(), "{var} exists");
        assert!(form.is_visible_var(var), "{var} is visible");
    }
    // Source quirk kept 1:1: the MeshPlacement/PathPlannerLayer combos and the
    // `$CUNLOADALL` checkbox are created hidden (61647–61655, 61688) and the
    // shipyard grid / `$BTSHIPYARDUP`/`$BTRESTOREYARD` are hidden.
    for var in [
        "$CMESHPLACEMENT",
        "$CPATHPLANNERLAYER",
        "$CUNLOADALL",
        "$SHIPYARD[0]",
        "$BTSHIPYARDUP",
        "$BTRESTOREYARD",
    ] {
        assert!(form.hwnd_by_var(var).is_some(), "{var} exists");
        assert!(
            !form.is_visible_var(var),
            "{var} stays hidden like the source"
        );
    }
    assert!(app.test_state().is_none());
}

#[test]
fn comboex_set_items_uses_comboex_messages_and_destroys_cleanly() {
    let form = NativeForm::create(
        &VEHICLE_WINDOW,
        VEHICLE_CONTROLS,
        VEHICLE_MENUS,
        &resources(),
        Lang::English,
        CreateOptions::default(),
    )
    .expect("native Vehicle form is created");
    let items: Vec<String> = vec!["---".to_owned(), "100501".to_owned(), "101973".to_owned()];
    form.comboex_set_items("$CPROJECTILE", &items, Some(1));
    assert_eq!(form.comboex_count("$CPROJECTILE"), 3);
    assert_eq!(form.comboex_selected("$CPROJECTILE"), Some(1));
    form.comboex_add_string("$CPROJECTILE", "102032");
    assert_eq!(form.comboex_count("$CPROJECTILE"), 4);
    form.comboex_set_items("$CPROJECTILE", &items[..2], None);
    assert_eq!(form.comboex_count("$CPROJECTILE"), 2);
    assert_eq!(form.comboex_selected("$CPROJECTILE"), None);
    form.comboex_select("$CPROJECTILE", 1);
    assert_eq!(form.comboex_selected("$CPROJECTILE"), Some(1));
    drop(form); // CBEM items must destroy cleanly (no heap corruption)
}
