//! Native Research (GODLIKE) window tests (`F52`, `CREATERESEARCHGUI`):
//! real Win32 controls, classes, ComboBox-free inventory, ListView, skipped
//! inventory rows and creation through `ResearchApp` without loading files.

use std::collections::BTreeMap;

use modtool_gui::app::{EditorKind, LaunchOptions};
use modtool_gui::form::{ControlSpec, Kind, Lang};
use modtool_gui::form_data_extra::form;
use modtool_gui::native::{CreateOptions, NativeForm, inspect};
use modtool_gui::research_app::ResearchApp;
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
fn research_f52_form_creates_real_win32_controls() {
    let spec = form("F52").expect("F52 spec is registered");
    assert_eq!(spec.id, "F52");
    assert_eq!(spec.function, "CREATERESEARCHGUI");
    assert_eq!(spec.inventory_total, 105);
    assert_eq!(spec.controls.len(), 93);
    assert_eq!(spec.skipped.len(), 12);
    assert_eq!(spec.menus.len(), 0);
    assert_eq!(spec.secondary_windows.len(), 1);
    assert_eq!(spec.secondary_windows[0].function, "SHOWINFOMSG");
    // 105 = 93 controls (incl. the 2 native BS_GROUPBOX groups) + 12 runtime
    // ListViewItem rows.
    assert_eq!(
        spec.controls.len() + spec.skipped.len(),
        spec.inventory_total
    );
    let group_controls: Vec<&ControlSpec> = spec
        .controls
        .iter()
        .filter(|row| row.kind == Kind::Group)
        .collect();
    assert_eq!(group_controls.len(), 2);
    assert_eq!(group_controls[0].instance, "F52-I0035");
    assert_eq!(group_controls[0].text_en, "Costs");
    assert_eq!(group_controls[0].text_de, "Baukosten");
    assert_eq!(
        (
            group_controls[0].rect.x,
            group_controls[0].rect.y,
            group_controls[0].rect.w,
            group_controls[0].rect.h
        ),
        (16, 336, 212, 164)
    );
    assert_eq!(group_controls[1].instance, "F52-I0070");
    assert_eq!(group_controls[1].text_en, "Crafting cost config");
    assert_eq!(group_controls[1].text_de, "Herstellungskosten");
    assert_eq!(
        (
            group_controls[1].rect.x,
            group_controls[1].rect.y,
            group_controls[1].rect.w,
            group_controls[1].rect.h
        ),
        (600, 56, 300, 446)
    );
    assert!(spec.skipped.iter().all(|row| row.kind != "Group"));
    let list_rows = spec
        .skipped
        .iter()
        .filter(|row| row.kind == "ListViewItem")
        .count();
    assert_eq!(list_rows, 12);
    assert_eq!(spec.window.width, 1600);
    assert_eq!(spec.window.height, 692);

    let mut window = spec.window;
    window.title = modtool_gui::APP_TITLE;
    let form = NativeForm::create(
        &window,
        spec.controls,
        spec.menus,
        &resources(),
        Lang::English,
        CreateOptions::default(),
    )
    .expect("native F52 form is created");
    let (by_class, total) = class_counts(&form);
    // 93 controls + 1 SysHeader32 owned by $LGODLIKELIST.
    assert_eq!(total, 94, "{by_class:?}");
    assert_eq!(by_class.get("Static").copied(), Some(24)); // 16 labels + 8 pics
    assert_eq!(by_class.get("Button").copied(), Some(41)); // 28 buttons + 7 checkboxes + 4 radios + 2 groups
    assert_eq!(by_class.get("Edit").copied(), Some(27));
    assert_eq!(by_class.get("SysListView32").copied(), Some(1));
    assert_eq!(by_class.get("SysHeader32").copied(), Some(1));
    assert_eq!(by_class.get("ComboBox").copied(), None);
    assert_eq!(by_class.get("ComboBoxEx32").copied(), None);
    // Key captions and defaults from CREATERESEARCHGUI.
    assert_eq!(form.text("$BTSAVEGODLIKE"), "Save to selected");
    assert_eq!(form.text("$BTSAVEGODLIKEAUTO"), "Auto");
    assert_eq!(form.text("$CBBONUSMODS"), "Bonus Mods");
    assert_eq!(form.text("$CBAUTOSAVE"), "Autosave");
    assert_eq!(form.text("$BTLOADRESEARCH"), "Import MOD");
    assert_eq!(form.text("$BTSAVERESEARCH"), "Save Research");
    assert_eq!(form.text("$BTCLOSERESEARCH"), "Close Research");
    assert_eq!(form.text("$BTRESTORERESEARCH"), "Restore Research");
    assert_eq!(form.text("$BTEXPORTRESEARCH"), "Export MOD");
    assert_eq!(form.text("$SELGODLIKE"), "Common");
    assert_eq!(form.text("$CTRIGGERPOPULATION"), "Population reaches level");
    // Creation-time checked flags come from the spec; `NativeForm::create`
    // leaves check state to the app (`ResearchApp::initialise_controls`).
    let spec_checked = |var: &str| {
        spec.controls
            .iter()
            .find(|control| control.var == var)
            .map(|control| control.checked)
            .unwrap_or(false)
    };
    assert!(spec_checked("$CBBONUSMODS"), "Bonus Mods spec default");
    assert!(!spec_checked("$CBAUTOSAVE"));
    for index in 0..5 {
        assert!(spec_checked(&format!("$CBCRAFT[{index}]")));
    }
    assert!(form.is_visible_var("$LGODLIKELIST"));
    assert!(form.hwnd_by_var("$PICICON").is_some());
    assert!(form.hwnd_by_var("$IGUID_TR").is_some());
    assert_eq!(form.listview_count("$LGODLIKELIST"), 0);
    // F52 is a standalone window: no sidebar / tools / language buttons.
    for var in [
        "$DEFPRODUCT",
        "$DEFRESEARCH",
        "$DEFTOOLS",
        "$BTFINDERCUR",
        "$BTSWITCHLANG",
        "$BTHELP",
    ] {
        assert!(form.hwnd_by_var(var).is_none(), "{var} is not part of F52");
    }
    drop(form);
}

#[test]
fn research_app_no_load_initialises_controls() {
    let opts = LaunchOptions {
        editor: EditorKind::Research,
        no_load: true,
        auto_close_ms: Some(50),
        ..Default::default()
    };
    let mut app = ResearchApp::new(opts).expect("ResearchApp starts without loading");
    assert_eq!(app.run_loop(), None);
    assert!(app.test_editor().is_none());
    assert!(app.test_rows().is_empty());
    let form = app.test_form();
    // `RESTORERESEARCH` trigger defaults (69935–69941): population radio,
    // GUID 114330, unhide 200, unlock 300.
    assert!(!form.is_checked("$CTRIGGERTRUE"));
    assert!(form.is_checked("$CTRIGGERPOPULATION"));
    assert!(!form.is_checked("$CTRIGGEROBJECT"));
    assert!(!form.is_checked("$CTRIGGERUNLOCK"));
    assert_eq!(form.text("$ITRIGGERUNHIDEPOPULATIONGUID"), "114330");
    assert_eq!(form.text("$ITRIGGERUNLOCKPOPULATIONGUID"), "114330");
    assert_eq!(form.text("$ITRIGGERUNHIDEPOPULATION"), "200");
    assert_eq!(form.text("$ITRIGGERUNLOCKPOPULATION"), "300");
    assert_eq!(form.text("$BTTRIGGERUNHIDEPOPULATION"), "Elders");
    assert_eq!(form.text("$BTTRIGGERUNLOCKPOPULATION"), "Elders");
    // `HANDLETRIGGERRADIO($CTRIGGERPOPULATION)` layout: population controls
    // enabled/visible, object controls hidden.
    assert!(form.is_enabled_var("$ITRIGGERUNHIDEPOPULATION"));
    assert!(form.is_visible_var("$BTTRIGGERUNHIDEPOPULATION"));
    assert!(!form.is_visible_var("$BTTRIGGERUNHIDEOBJECT"));
    assert!(!form.is_visible_var("$ITRIGGERUNLOCKOBJECT"));
    // Auto button state and checkbox defaults.
    assert!(form.is_enabled_var("$BTSAVEGODLIKE"));
    assert!(form.is_checked("$CBBONUSMODS"));
    assert!(!form.is_checked("$CBAUTOSAVE"));
    for index in 0..5 {
        assert!(
            form.is_checked(&format!("$CBCRAFT[{index}]")),
            "CBCRAFT[{index}] starts ticked"
        );
    }
    assert_eq!(form.text("$SELGODLIKE"), "Common");
    assert_eq!(form.text("$IMINWORKFORCE"), "");
    assert_eq!(form.text("$COST_AMOUNTS[0]"), "");
    assert_eq!(form.listview_count("$LGODLIKELIST"), 0);
    // Keyboard F1 requests the Product editor (CHECKKEYBOARD).
    app.test_key(0x70, false);
    assert_eq!(app.run_loop(), Some(EditorKind::Product));
}
