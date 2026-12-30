//! Native Public buildings editor window tests: real Win32 controls, classes,
//! creation state and menus (no screenshots).
//!
//! Counts and classes are derived from the generated source table
//! (`PUBLIC_CONTROLS` / inventory `forms_expanded.json` "Public").

use std::collections::BTreeMap;

use modtool_gui::form::Lang;
use modtool_gui::form_data_public::{
    PUBLIC_CONTROLS, PUBLIC_INVENTORY_TOTAL, PUBLIC_MENUS, PUBLIC_WINDOW,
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
fn public_form_creates_real_win32_controls() {
    let form = NativeForm::create(
        &PUBLIC_WINDOW,
        PUBLIC_CONTROLS,
        PUBLIC_MENUS,
        &resources(),
        Lang::English,
        CreateOptions::default(),
    )
    .expect("native Public form is created");
    let (by_class, total) = class_counts(&form);
    // Inventory: 319 instances = 290 child specs + 3 context menus + 26 items.
    assert_eq!(PUBLIC_INVENTORY_TOTAL, 319);
    assert_eq!(PUBLIC_CONTROLS.len(), 290);
    assert_eq!(PUBLIC_MENUS.len(), 3);
    // 290 child specs - 1 inactive $IGUID Input = 289 child windows;
    // the two ListViews add a SysHeader32 child each → 291 descendants.
    assert_eq!(total, 291, "{by_class:?}");
    // Static = 45 Label + 53 Pic.
    assert_eq!(by_class.get("Static").copied(), Some(98));
    // Button = 112 Button + 11 Checkbox + 8 Radio.
    assert_eq!(by_class.get("Button").copied(), Some(131));
    // Edit = 56 Input + 1 Edit - inactive $IGUID Input.
    assert_eq!(by_class.get("Edit").copied(), Some(56));
    assert_eq!(by_class.get("ComboBox").copied(), Some(2));
    assert_eq!(by_class.get("SysListView32").copied(), Some(2));
    assert_eq!(by_class.get("SysHeader32").copied(), Some(2));

    // Texts from the source (`CREATEPUBLICGUI` 61092 / `CREATEDEFBUTTONS`):
    // the header is "Public Editor"; the sidebar tab is "Public buildings".
    assert_eq!(form.text("$LBTOP"), "Public Editor");
    assert_eq!(form.text("$DEFPUBLIC"), "Public buildings");
    assert_eq!(form.text("$DEFPRODUCT"), "Product Editor");
    // English source key of the export button is "MOD Creator" (65870).
    assert_eq!(form.text("$DEFEXPORT"), "MOD Creator");
    assert_eq!(form.text("$DEFCANCEL"), "Exit");
    assert_eq!(form.text("$BTGETFRESHGUID"), "Clone");

    // Context menus: build-menu, history and tools popups; the build-menu
    // context menu is attached to $LTARGETLIST (`GUICtrlCreateContextMenu()`
    // after `FARMCREATEEFFECTSLIST`).
    assert!(form.menu_for_var("$MBUILDMENUCONTEXT").is_some());
    assert!(form.menu_for_var("$MHISTORYCONTEXT").is_some());
    assert!(form.menu_for_var("$MTOOLSCONTEXT").is_some());
    assert!(form.menu_for_owner("$LTARGETLIST").is_some());
    assert!(form.menu_for_owner("$BTFINDERCUR").is_some());
    assert!(form.menu_for_owner("$DEFTOOLS").is_some());

    // Creation-time hidden state (`$GUI_HIDE` calls in CREATEPUBLICGUI /
    // CREATESTANDARDOBJECTGUI / FARMCREATECOSTS / FARMCREATETERRAIN).
    assert!(!form.is_visible_var("$BTOUTPUT"));
    assert!(!form.is_visible_var("$BTINPUT1"));
    assert!(!form.is_visible_var("$BTSTORAGE1"));
    assert!(!form.is_visible_var("$PCULTURE"));
    assert!(!form.is_visible_var("$BTOUTPUTPOWER"));
    assert!(!form.is_visible_var("$LBLSERVICE1"));
    assert!(!form.is_visible_var("$MAINFACTORYCHECK"));
    assert!(!form.is_visible_var("$BTEXTRAS"));
    assert!(!form.is_visible_var("$CMENUPOSITION"));
    // $IBUILDMENUGUID is created visible off-screen (x = -500, line 66444).
    assert!(form.is_visible_var("$IBUILDMENUGUID"));
    // Created visible, hidden later by UPDATEPUBLICGUI (not at creation):
    // the assembly grid, range labels and warehouse controls.
    assert!(form.is_visible_var("$SHIPYARD[0]"));
    assert!(form.is_visible_var("$LBYARD"));
    assert!(form.is_visible_var("$IWAREHOUSE1"));
    assert!(form.is_visible_var("$LBLDISTANCE"));
    assert!(form.is_visible_var("$EFFLABEL"));
    assert!(form.is_visible_var("$LTARGETLIST"));

    // Two ListViews with the original column titles.
    assert_eq!(form.listview_count("$LTARGETLIST"), 0);
    assert_eq!(form.listview_count("$LBUILDMENULIST"), 0);
    drop(form);
}
