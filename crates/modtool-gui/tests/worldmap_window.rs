//! Native Win32 creation test for the World Map / Session editor form (F60,
//! `WORLDMAPPER`): real `NativeForm::create` from the generated
//! `form_data_extra` table, descendant counts/classes, popup menu and the
//! creation defaults.

use std::collections::BTreeMap;

use modtool_gui::form::Lang;
use modtool_gui::form_data_extra::form;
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
fn worldmap_form_creates_real_win32_controls() {
    let spec = form("F60").expect("F60 form spec");
    assert_eq!(spec.id, "F60");
    assert_eq!(spec.function, "WORLDMAPPER");
    assert_eq!(spec.kind, "editor_extra");
    assert_eq!(spec.inventory_total, 64);
    assert_eq!(spec.controls.len(), 47);
    assert_eq!(spec.skipped.len(), 10);
    assert!(spec.skipped.iter().all(|skip| skip.kind == "ListViewItem"));
    assert_eq!(spec.window.title, "World Map");
    assert_eq!((spec.window.width, spec.window.height), (1594, 858));
    assert_eq!(spec.window.style, 0x8000_0000, "WS_POPUP");
    assert_eq!(spec.window.exstyle, 0x0008_0000, "WS_EX_LAYERED");
    assert_eq!(spec.window.color_key, 0x00FF_00FF);
    assert_eq!(spec.window.function, "WORLDMAPPER");
    assert_eq!(spec.window.source_line, 76877);

    // One popup context menu with six items; only $M_BM_ADDAFRICA is disabled.
    assert_eq!(spec.menus.len(), 1);
    let menu = &spec.menus[0];
    assert_eq!(menu.var, "$MSESSIONCONTEXT");
    assert_eq!(menu.owner, "$WMEXPEDITIONLABELS[0]");
    assert_eq!(menu.line, 76772);
    assert_eq!(menu.items.len(), 6);
    let vars: Vec<&str> = menu.items.iter().map(|item| item.var).collect();
    assert_eq!(
        vars,
        vec![
            "$M_BM_ADDMODERATE",
            "$M_BM_ADDCOLONY",
            "$M_BM_ADDARCTIC",
            "$M_BM_ADDAFRICA",
            "$M_BM_DELETE",
            "$M_BM_RENAME"
        ]
    );
    let disabled: Vec<bool> = menu.items.iter().map(|item| item.disabled).collect();
    assert_eq!(disabled, vec![false, false, false, true, false, false]);
    assert_eq!(menu.items[0].text_en, "Add Old World session here...");
    assert_eq!(menu.items[0].text_de, "Erstelle 'Alte Welt'-Session...");
    assert_eq!(menu.items[3].text_en, "Add Enbesian session here...");
    assert_eq!(menu.items[4].text_en, "Delete");
    assert_eq!(menu.items[4].text_de, "Löschen");
    assert_eq!(menu.items[5].text_en, "Rename");
    assert_eq!(menu.items[5].text_de, "Umbenennen");

    let form = NativeForm::create(
        &spec.window,
        spec.controls,
        spec.menus,
        &resources(),
        Lang::English,
        CreateOptions::default(),
    )
    .expect("native World Map form is created");

    // 47 control specs - 1 Dummy ($BTSAVEQUIET) = 46 child windows, plus one
    // SysHeader32 per ListView ($WMLIST, $CONNECTS, $WMFLAGS1, $WMFLAGS2) = 50.
    let (by_class, total) = class_counts(&form);
    assert_eq!(total, 50, "{by_class:?}");
    assert_eq!(by_class.get("Static").copied(), Some(21));
    assert_eq!(by_class.get("Button").copied(), Some(21));
    assert_eq!(by_class.get("SysListView32").copied(), Some(4));
    assert_eq!(by_class.get("SysHeader32").copied(), Some(4));

    assert_eq!(form.text("$LBTOP"), "Session Editor");
    assert_eq!(form.text("$BTCLOSE"), "Close");
    assert_eq!(form.text("$BTSAVECLOSE"), "Save and Close");
    assert_eq!(form.text("$BTCLEAR"), "Clear route");
    assert_eq!(form.text("$WMSHOWALL"), "Show all");
    // Creation defaults are recorded on the spec (`GUICtrlSetState($GUI_CHECKED)`
    // at 76903/76905); the app applies them in `initialise_controls` (the
    // generic runtime does not auto-apply `checked`).
    let spec_checked = |var: &str| {
        spec.controls
            .iter()
            .find(|control| control.var == var)
            .unwrap_or_else(|| panic!("{var} missing from F60"))
            .checked
    };
    assert!(spec_checked("$WMAUTOBACK"));
    assert!(spec_checked("$AUTOSAVE"));
    assert!(!spec_checked("$WMSHOWALL"));
    assert!(!spec_checked("$BTFLAGSTOGGLE"));
    assert!(form.is_visible_var("$WMFLAGS1"));
    assert!(!form.is_visible_var("$WMFLAGS2"));
    assert!(!form.is_visible_var("$DETECTEMPTY"));
    assert!(!form.is_visible_var("$LMX"));
    assert!(!form.is_enabled_var("$BTCLEAR"));
    assert!(form.hwnd_by_var("$WMPIC").is_some());
    assert!(form.hwnd_by_var("$WMLIST").is_some());
    assert!(form.hwnd_by_var("$CONNECTS").is_some());
    assert!(form.hwnd_by_var("$WMFLAGS1").is_some());
    assert!(form.hwnd_by_var("$WMFLAGS2").is_some());
    assert!(
        form.hwnd_by_var("$BTSAVEQUIET").is_none(),
        "Dummy has no Win32 window"
    );
    assert!(form.menu_for_var("$MSESSIONCONTEXT").is_some());
    assert!(form.menu_for_owner("$WMEXPEDITIONLABELS[0]").is_some());
    assert!(form.menu_for_owner("$WMPIC").is_none());
    drop(form);
}
