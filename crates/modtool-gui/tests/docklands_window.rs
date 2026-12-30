//! Native Docklands window tests (form `F51`, `CREATEDOCKLANDSGUI`): real
//! Win32 controls, 228-instance inventory parity, window geometry, initial
//! visibility, English/German texts and the 30 Updown controls (no
//! screenshots).

use std::collections::BTreeMap;

use modtool_gui::app::APP_TITLE;
use modtool_gui::form::{ControlSpec, Kind, Lang};
use modtool_gui::form_data_extra::{
    EXTRA_F51_CONTROLS, EXTRA_F51_MENUS, EXTRA_F51_SECONDARY_WINDOWS, EXTRA_F51_SKIPPED,
    EXTRA_F51_WINDOW, form,
};
use modtool_gui::native::{CreateOptions, NativeForm, inspect};
use modtool_gui::resources::Resources;
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GWL_STYLE, GetWindowLongPtrW, GetWindowRect, GetWindowTextW, IsWindow,
};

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

fn create_f51(lang: Lang, manual_guid: bool) -> NativeForm {
    let spec = form("F51").expect("F51 spec");
    let mut window = spec.window;
    window.title = APP_TITLE;
    NativeForm::create(
        &window,
        spec.controls,
        spec.menus,
        &resources(),
        lang,
        CreateOptions {
            manual_guid,
            hidden: true,
            ..CreateOptions::default()
        },
    )
    .expect("native Docklands form is created")
}

fn window_title(form: &NativeForm) -> String {
    let mut buffer = [0u16; 256];
    let len = unsafe { GetWindowTextW(form.hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..len.max(0) as usize])
}

#[test]
fn docklands_inventory_matches_source_counts() {
    // 228 inventory instances = 216 native controls (incl. the "Costs" group
    // box) + 12 skipped ListViewItem rows, 0 menus.
    let spec = form("F51").expect("F51 spec exists");
    assert_eq!(spec.id, "F51");
    assert_eq!(spec.function, "CREATEDOCKLANDSGUI");
    assert_eq!(spec.kind, "editor_extra");
    assert_eq!(spec.inventory_total, 228);
    assert_eq!(spec.controls.len(), 216);
    assert_eq!(spec.skipped.len(), 12);
    assert!(spec.menus.is_empty(), "F51 has no static menu specs");
    assert_eq!(
        spec.controls.len() + spec.skipped.len() + spec.menus.len(),
        spec.inventory_total
    );
    assert_eq!(EXTRA_F51_CONTROLS.len(), 216);
    assert!(EXTRA_F51_MENUS.is_empty());
    assert_eq!(EXTRA_F51_SKIPPED.len(), 12);
    // The goods context menu is created at runtime by the original
    // (_GUICtrlMenu_CreatePopup), so there is no static HMENU in the spec.
    assert_eq!(EXTRA_F51_WINDOW.width, 1600);
    assert_eq!(EXTRA_F51_WINDOW.height, 692);
    assert_eq!(EXTRA_F51_WINDOW.function, "CREATEDOCKLANDSGUI");
    assert_eq!(EXTRA_F51_SECONDARY_WINDOWS.len(), 1);
    assert_eq!(EXTRA_F51_SECONDARY_WINDOWS[0].function, "SHOWINFOMSG");

    let count = |kind: Kind| {
        spec.controls
            .iter()
            .filter(|control| control.kind == kind)
            .count()
    };
    assert_eq!(count(Kind::Input), 63);
    assert_eq!(count(Kind::Button), 53);
    assert_eq!(count(Kind::Group), 1);
    assert_eq!(count(Kind::Pic), 30);
    assert_eq!(count(Kind::Label), 30);
    assert_eq!(count(Kind::Updown), 30);
    assert_eq!(count(Kind::Radio), 4);
    assert_eq!(count(Kind::Checkbox), 2);
    assert_eq!(count(Kind::ListView), 2);
    assert_eq!(count(Kind::Combo), 1);
    let kinds = count(Kind::Input)
        + count(Kind::Button)
        + count(Kind::Pic)
        + count(Kind::Label)
        + count(Kind::Updown)
        + count(Kind::Radio)
        + count(Kind::Checkbox)
        + count(Kind::ListView)
        + count(Kind::Combo)
        + count(Kind::Group);
    assert_eq!(kinds, 216);

    // The "Costs" group frame is a real native Kind::Group control
    // (F51-I0012, BS_GROUPBOX); the only skipped rows are the 12 simulated
    // runtime ListViewItem rows.
    let group: Vec<&ControlSpec> = spec
        .controls
        .iter()
        .filter(|entry| entry.kind == Kind::Group)
        .collect();
    assert_eq!(group.len(), 1);
    assert_eq!(group[0].instance, "F51-I0012");
    assert_eq!(group[0].line, 68802);
    assert_eq!(group[0].function, "CREATECOSTGUI");
    assert_eq!(group[0].var, "");
    assert_eq!(group[0].text_en, "Costs");
    assert_eq!(group[0].text_de, "Baukosten");
    assert_eq!(
        (
            group[0].rect.x,
            group[0].rect.y,
            group[0].rect.w,
            group[0].rect.h
        ),
        (16, 330, 212, 164)
    );
    assert_eq!(group[0].style_value, -1);
    assert!(spec.skipped.iter().all(|entry| entry.kind != "Group"));
    assert_eq!(
        spec.skipped
            .iter()
            .filter(|entry| entry.kind == "ListViewItem")
            .count(),
        12
    );

    // Every F51 Updown spec has no parent (AutoIt passed the buddy handle
    // directly, the generated table lost it); the app attaches the buddies.
    assert!(
        spec.controls
            .iter()
            .filter(|control| control.kind == Kind::Updown)
            .all(|control| control.parent.is_empty())
    );
}

#[test]
fn docklands_form_creates_real_win32_controls() {
    let form = create_f51(Lang::English, false);
    assert!(unsafe { IsWindow(form.hwnd) } != 0, "real HWND");
    assert_eq!(window_title(&form), "ModTool");

    let (by_class, total) = class_counts(&form);
    // 216 native specs + 2 SysHeader32 windows owned by the two ListViews
    // + 1 internal Edit child of the CBS_DROPDOWN combo $IPLAYERCOUNTER = 219.
    assert_eq!(total, 219, "{by_class:?}");
    assert_eq!(
        by_class.get("Static").copied(),
        Some(60),
        "30 Labels + 30 Pics"
    );
    assert_eq!(
        by_class.get("Button").copied(),
        Some(60),
        "53 Buttons + 2 Checkboxes + 4 Radios + 1 Group (BS_GROUPBOX)"
    );
    assert_eq!(
        by_class.get("Edit").copied(),
        Some(64),
        "63 Inputs + the combo's edit child"
    );
    assert_eq!(by_class.get("ComboBox").copied(), Some(1));
    assert_eq!(by_class.get("SysListView32").copied(), Some(2));
    assert_eq!(by_class.get("SysHeader32").copied(), Some(2));
    assert_eq!(by_class.get("msctls_updown32").copied(), Some(30));

    // Window: layered 1600x692 popup.
    let style = unsafe { GetWindowLongPtrW(form.hwnd, GWL_STYLE) as u32 };
    let exstyle = unsafe { GetWindowLongPtrW(form.hwnd, GWL_EXSTYLE) as u32 };
    assert_eq!(style & 0x8000_0000, 0x8000_0000, "WS_POPUP");
    assert_eq!(exstyle & 0x0008_0000, 0x0008_0000, "WS_EX_LAYERED");
    let mut rect = RECT::default();
    unsafe { GetWindowRect(form.hwnd, &mut rect) };
    assert_eq!(
        (rect.right - rect.left, rect.bottom - rect.top),
        (1600, 692)
    );

    // No static menus in F51.
    assert!(form.menu_for_var("$DEFTOOLS").is_none());
    assert!(form.menu_for_var("$MHISTORYCONTEXT").is_none());

    // Initial texts / checked states from the creation source.
    assert_eq!(form.text("$LBTRADER"), "");
    assert_eq!(form.text("$IWAITTIME"), "");
    assert_eq!(form.text("$ADDMODULES[0][0]"), "");
    assert_eq!(form.text("$ADDMODULES[5][4]"), "");
    assert_eq!(form.text("$TRADELEVELS[0][0]"), "");
    assert_eq!(form.text("$TRADELEVELS[4][1]"), "");
    assert_eq!(form.text("$COST_AMOUNTS[0]"), "");
    assert_eq!(form.text("$ICONTEXT"), "");
    assert_eq!(form.text("$ICOUNTERAMOUNT"), "");
    assert_eq!(form.text("$IPLAYERCOUNTER"), "");
    assert_eq!(form.text("$LABEL21"), "Traders");
    assert_eq!(form.text("$LABEL22"), "Unlocks");
    assert_eq!(form.text("$CBBONUSMODS"), "Bonus Mods");
    assert_eq!(form.text("$BTADDNEWTRADER"), "Add new trader");
    assert_eq!(form.text("$BTTRADERSAVE"), "Save Docklands");
    assert_eq!(form.text("$BTCLOSE"), "Close Docklands");
    // Checkbox/radio states and combo items are applied by DocklandsApp
    // (CREATEDOCKLANDSGUI setup); the raw NativeForm only creates controls.
    assert!(form.is_enabled_var("$CBBONUSMODS"));
    assert!(form.is_enabled_var("$CBAUTOSAVE"));

    // Visibility: the trade shader overlay starts hidden, everything else
    // has WS_VISIBLE once the form is shown.
    form.show();
    assert!(!form.is_visible_var("$SHADERTRADE"));
    assert!(form.is_visible_var("$BTDOCKLANDTRADERGOODS[0]"));
    assert!(form.is_visible_var("$BTDOCKLANDTRADERGOODS[19]"));
    assert!(form.is_visible_var("$BTDOCKLANDTRADERGOODSSELECTED[19]"));
    assert!(form.is_visible_var("$COST_INGREDIENTS[5]"));
    assert!(form.is_visible_var("$LTRADERLIST"));
    assert!(form.is_visible_var("$LTRIGGERLIST"));
    // The hidden update triggers exist off-screen (-10,-10,1,1).
    assert!(form.hwnd_by_var("$BTTRADEUPDATE").is_some());
    assert!(form.hwnd_by_var("$BTTRIGGERUPDATE").is_some());

    // Named controls resolve to real child windows of the right class.
    let children = inspect::children(form.hwnd);
    let class_of = |var: &str| -> String {
        let hwnd = form
            .hwnd_by_var(var)
            .unwrap_or_else(|| panic!("{var} hwnd"));
        children
            .iter()
            .find(|child| child.hwnd == hwnd as isize)
            .map(|child| child.class.clone())
            .unwrap_or_default()
    };
    assert_eq!(class_of("$LTRADERLIST"), "SysListView32");
    assert_eq!(class_of("$LTRIGGERLIST"), "SysListView32");
    assert_eq!(class_of("$IPLAYERCOUNTER"), "ComboBox");
    assert_eq!(class_of("$ADDMODULES[0][0]"), "Edit");
    assert_eq!(class_of("$BTADDMODULES_INC[0][0]"), "msctls_updown32");
    assert_eq!(class_of("$BTDOCKLANDTRADERGOODS[0]"), "Button");
    assert_eq!(class_of("$BTDOCKLANDTRADERGOODSSELECTED[0]"), "Static");
    assert_eq!(class_of("$CTRIGGERTRUE"), "Button");
    assert_eq!(class_of("$CBBONUSMODS"), "Button");
    assert_eq!(class_of("$COST_AMOUNTS[0]"), "Edit");
    assert_eq!(class_of("$COST_INGREDIENTSGUID[0]"), "Edit");
    drop(form);
}

#[test]
fn docklands_form_german_and_manual_guid_branches() {
    let form = create_f51(Lang::German, true);
    let (by_class, total) = class_counts(&form);
    // No control is conditional on manual_guid in F51 (all 216 are created).
    assert_eq!(total, 219, "{by_class:?}");
    assert_eq!(by_class.get("Edit").copied(), Some(64));
    assert_eq!(window_title(&form), "ModTool");

    assert_eq!(form.text("$LABEL21"), "Händler");
    assert_eq!(form.text("$LABEL22"), "Freischaltungen");
    assert_eq!(form.text("$BTADDNEWTRADER"), "Neuer Händler");
    assert_eq!(form.text("$BTTRADERSAVE"), "Speichern");
    assert_eq!(form.text("$BTCLOSE"), "Schließen");
    assert_eq!(form.text("$BTEXPORT"), "MOD exportieren");
    assert_eq!(form.text("$CTRIGGERTRUE"), "Immer aktiv, keine Bedingungen");
    assert_eq!(
        form.text("$CTRIGGERPOPULATION"),
        "Population erreicht Level"
    );
    assert_eq!(form.text("$CBBONUSMODS"), "Bonus Mods");
    drop(form);
}
