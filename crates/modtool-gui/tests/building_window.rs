//! Native Farm/Factory window tests: real Win32 controls, shared Extras window,
//! tab pages, menus and visibility (no screenshots).
//!
//! Counts and classes are derived from the generated source tables; the
//! inventory parity test (`building_parity.rs`) checks those tables against
//! `_research/ui-forms/forms_expanded.json`.

use std::collections::BTreeMap;

use modtool_gui::form::Lang;
use modtool_gui::form_data_buildings::{
    FACTORY_CONTROLS, FACTORY_EXTRAS_CONTROLS, FACTORY_EXTRAS_WINDOW, FACTORY_MENUS,
    FACTORY_WINDOW, FARM_CONTROLS, FARM_EXTRAS_CONTROLS, FARM_EXTRAS_WINDOW, FARM_MENUS,
    FARM_WINDOW,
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

fn window_origin(form: &NativeForm) -> (i32, i32) {
    let mut rect = windows_sys::Win32::Foundation::RECT::default();
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(form.hwnd, &mut rect);
    }
    (rect.left, rect.top)
}

#[test]
fn farm_form_creates_real_win32_controls() {
    let form = NativeForm::create(
        &FARM_WINDOW,
        FARM_CONTROLS,
        FARM_MENUS,
        &resources(),
        Lang::English,
        CreateOptions::default(),
    )
    .expect("native Farm form is created");
    let (by_class, total) = class_counts(&form);
    // 271 main-window specs - 1 inactive $IGUID input = 270 child windows
    // + 2 SysHeader32 windows owned by the two ListViews.
    assert_eq!(total, 272, "{by_class:?}");
    assert_eq!(by_class.get("Static").copied(), Some(90));
    assert_eq!(by_class.get("Button").copied(), Some(125));
    assert_eq!(
        by_class.get("Edit").copied(),
        Some(49),
        "50 Input/Edit - inactive $IGUID input"
    );
    assert_eq!(by_class.get("ComboBox").copied(), Some(4));
    assert_eq!(by_class.get("SysListView32").copied(), Some(2));
    assert_eq!(by_class.get("SysHeader32").copied(), Some(2));

    assert_eq!(form.text("$LBTOP"), "Farm Editor");
    assert_eq!(form.text("$BTTIER0"), "");
    // Source states: $MAINFACTORYCHECK ends enabled ($G_HANDLEMAINFAC = 0);
    // $BTEDITFIELDS is hidden; $BTEXTRAS is hidden only outside Farm/Factory
    // (`If $APPMODE <> $APPMODE_FACTORY And $APPMODE <> $APPMODE_FARM`, 66226).
    assert!(form.is_enabled_var("$MAINFACTORYCHECK"));
    assert!(!form.is_visible_var("$BTEDITFIELDS"));
    assert!(form.is_visible_var("$BTEXTRAS"));
    assert!(form.is_visible_var("$DEFFARM"));
    assert_eq!(form.text("$DEFFARM"), "Farm Editor");
    assert_eq!(form.text("$DEFPRODUCT"), "Product Editor");
    // The Farm-only production-type panel and output panel are present.
    assert!(form.hwnd_by_var("$CBFERTILITY").is_some());
    assert!(form.hwnd_by_var("$IOUTPUTAMOUNT").is_some());
    assert!(form.hwnd_by_var("$BTTIER1_1").is_none());
    // Menu set: 3 native popups, including the implicit-owner build menu.
    assert!(form.menu_for_var("$MBUILDMENUCONTEXT").is_some());
    assert!(form.menu_for_var("$MHISTORYCONTEXT").is_some());
    assert!(form.menu_for_var("$MTOOLSCONTEXT").is_some());
    assert!(form.menu_for_owner("$BTFINDERCUR").is_some());
    assert!(form.menu_for_owner("$HLASTBUTTON").is_some());
    // Creation order: $BTEXTRAS is I0114 and its window rect follows source.
    let origin = window_origin(&form);
    let index = FARM_CONTROLS
        .iter()
        .position(|spec| spec.instance == "I0114")
        .unwrap();
    let child = inspect::children(form.hwnd)
        .into_iter()
        .find(|child| child.id == 1000 + index as i32)
        .expect("$BTEXTRAS window");
    assert_eq!(
        (
            child.rect.0 - origin.0,
            child.rect.1 - origin.1,
            child.rect.2,
            child.rect.3
        ),
        (192, 476, 48, 48)
    );
    drop(form);
}

#[test]
fn factory_form_creates_real_win32_controls() {
    let form = NativeForm::create(
        &FACTORY_WINDOW,
        FACTORY_CONTROLS,
        FACTORY_MENUS,
        &resources(),
        Lang::English,
        CreateOptions::default(),
    )
    .expect("native Factory form is created");
    let (by_class, total) = class_counts(&form);
    // 270 main-window specs - 1 inactive $IGUID input = 269 + 2 headers.
    assert_eq!(total, 271, "{by_class:?}");
    assert_eq!(by_class.get("Static").copied(), Some(84));
    assert_eq!(by_class.get("Button").copied(), Some(134));
    assert_eq!(
        by_class.get("Edit").copied(),
        Some(44),
        "45 Input/Edit - inactive $IGUID input"
    );
    assert_eq!(by_class.get("ComboBox").copied(), Some(5));
    assert_eq!(by_class.get("SysListView32").copied(), Some(2));
    assert_eq!(by_class.get("SysHeader32").copied(), Some(2));

    assert_eq!(form.text("$LBTOP"), "Factory Editor");
    assert_eq!(form.text("$BTTIER1_1"), "");
    // Factory-only controls.
    assert!(form.hwnd_by_var("$BTTIER1_1").is_some());
    assert!(form.hwnd_by_var("$BTTIER3_2_2_2").is_some());
    assert!(form.hwnd_by_var("$BTTIER0").is_some());
    assert!(form.hwnd_by_var("$CBWORKAREAS").is_some());
    assert!(form.hwnd_by_var("$BTFRESHPRODCHAIN").is_some());
    assert!(form.hwnd_by_var("$IINPUTAMOUNT1").is_some());
    // Source states.
    assert!(!form.is_enabled_var("$BMPBACK"));
    assert!(!form.is_enabled_var("$CIRRIGATION"));
    assert!(!form.is_enabled_var("$CIRRIGATIONPROFIT"));
    assert!(form.is_visible_var("$BTTIER0"));
    // The Factory editor has no Farm production-type panel, but keeps the
    // shared output / fertility controls.
    assert!(form.hwnd_by_var("$BTTIER1_1").is_some());
    assert_eq!(form.text("$DEFFACTORY"), "Factory Editor");
    assert!(form.menu_for_var("$MBUILDMENUCONTEXT").is_some());
    assert!(form.menu_for_owner("$LBAPPTITLE").is_some());
    drop(form);
}

#[test]
fn extras_window_tabs_and_visibility() {
    let resources = resources();
    let main = NativeForm::create(
        &FARM_WINDOW,
        FARM_CONTROLS,
        FARM_MENUS,
        &resources,
        Lang::English,
        CreateOptions::default(),
    )
    .expect("native Farm form is created");
    let extras = NativeForm::create(
        &FARM_EXTRAS_WINDOW,
        FARM_EXTRAS_CONTROLS,
        &[],
        &resources,
        Lang::English,
        CreateOptions {
            owner: Some(main.hwnd),
            owner_offset: Some((619, 160)),
            hidden: true,
            ..CreateOptions::default()
        },
    )
    .expect("native $FACTORYEXGUI window is created");

    assert_eq!(FARM_EXTRAS_CONTROLS.len(), 60);
    assert!(FARM_EXTRAS_WINDOW.title.is_empty());
    assert_eq!(
        (FARM_EXTRAS_WINDOW.width, FARM_EXTRAS_WINDOW.height),
        (362, 372)
    );
    assert_eq!(FARM_EXTRAS_WINDOW.style, 0x8000_0000, "WS_POPUP");
    assert_eq!(FARM_EXTRAS_WINDOW.exstyle, 0x0008_0000, "WS_EX_LAYERED");
    assert!(!extras.is_visible(), "Extras starts hidden");
    assert!(main.is_visible());
    extras.show();
    assert!(extras.is_visible());

    let (by_class, total) = class_counts(&extras);
    assert_eq!(total, 55, "{by_class:?}");
    assert_eq!(by_class.get("Static").copied(), Some(34));
    assert_eq!(by_class.get("Button").copied(), Some(1));
    assert_eq!(by_class.get("Edit").copied(), Some(19));
    assert_eq!(by_class.get("SysTabControl32").copied(), Some(1));
    assert_eq!(extras.text("$TABFACTORYEXTRA"), "");
    assert_eq!(extras.text("$BTCLOSEEX"), "Close");
    // Tab control geometry and forced AutoIt style.
    let tab_index = FARM_EXTRAS_CONTROLS
        .iter()
        .position(|spec| spec.var == "$TABFACTORYEXTRA")
        .unwrap();
    let tab_child = inspect::children(extras.hwnd)
        .into_iter()
        .find(|child| child.id == 1000 + tab_index as i32)
        .expect("SysTabControl32");
    assert_eq!(tab_child.class, "SysTabControl32");
    assert_eq!(
        tab_child.style & 0x0201_4000,
        0x0201_4000,
        "TCS_TOOLTIPS|WS_TABSTOP|WS_CLIPSIBLINGS"
    );
    let origin = window_origin(&extras);
    assert_eq!(
        (
            tab_child.rect.0 - origin.0,
            tab_child.rect.1 - origin.1,
            tab_child.rect.2,
            tab_child.rect.3
        ),
        (16, 56, 329, 265)
    );

    // AutoIt tab semantics: four real items, the trailing empty TabItem is the
    // closing marker and creates no item/window.
    assert_eq!(extras.tab_item_count("$TABFACTORYEXTRA"), 4);
    assert_eq!(extras.tab_page_count("$TABFACTORYEXTRA"), 4);
    assert_eq!(extras.tab_selected("$TABFACTORYEXTRA"), Some(0));
    assert!(extras.tab_page_visible("$TABFACTORYEXTRA", 0));
    for page in 1..4 {
        assert!(
            !extras.tab_page_visible("$TABFACTORYEXTRA", page),
            "page {page} hidden initially"
        );
    }
    assert_eq!(extras.text("$IFIREBASECHANCE"), "");
    assert!(
        extras.is_visible_var("$IFIREBASECHANCE"),
        "visible page 0 control"
    );
    assert!(
        !extras.is_visible_var("$IRIOTBASECHANCE"),
        "hidden page 1 control"
    );

    // _GUICtrlTab_SetBkColor: positioned from the tab display rectangle.
    let (bk_index, bk) = FARM_EXTRAS_CONTROLS
        .iter()
        .enumerate()
        .find(|(_, spec)| spec.condition == modtool_gui::form::Condition::TabBkColor)
        .expect("tab background label");
    assert_eq!(bk.kind, modtool_gui::form::Kind::Label);
    assert!(!bk.enabled);
    let bk_child = inspect::children(extras.hwnd)
        .into_iter()
        .find(|child| child.id == 1000 + bk_index as i32)
        .expect("tab background label window");
    let (bx, by, bw, bh) = (
        bk_child.rect.0 - origin.0,
        bk_child.rect.1 - origin.1,
        bk_child.rect.2,
        bk_child.rect.3,
    );
    // Source formula: $ATABPOS[0]+2, [1]+bottom+4, [2]-6, [3]-bottom-7 with the
    // tab display rectangle bottom (TCM_GETITEMRECT -1). The label bottom is
    // therefore always tab.y + tab.h - 3 = 318.
    assert_eq!(bx, 18);
    assert_eq!(bw, 323);
    assert_eq!(by + bh, 318, "label bottom follows the tab rectangle");
    assert!(
        (60..=100).contains(&by),
        "label sits below the tab header: y={by}"
    );

    // User-visible Extras toggling.
    extras.show();
    assert!(extras.is_visible());
    extras.hide();
    assert!(!extras.is_visible());
    extras.show();

    // Page switching through TCM_SETCURSEL + the TCN_SELCHANGE handler path.
    let tab_id = extras.control_id_for_var("$TABFACTORYEXTRA").unwrap();
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW(
            tab_child.hwnd as _,
            0x130C, // TCM_SETCURSEL
            1,
            0,
        );
    }
    assert!(extras.sync_tab_from_control(tab_id));
    assert_eq!(extras.tab_selected("$TABFACTORYEXTRA"), Some(1));
    assert!(extras.tab_page_visible("$TABFACTORYEXTRA", 1));
    assert!(!extras.tab_page_visible("$TABFACTORYEXTRA", 0));
    assert!(extras.is_visible_var("$IRIOTBASECHANCE"));
    assert!(!extras.is_visible_var("$IFIREBASECHANCE"));
    // Clicking page 3 (Illness) and back to 0 via the test helper.
    assert!(extras.select_tab("$TABFACTORYEXTRA", 3));
    assert_eq!(extras.tab_selected("$TABFACTORYEXTRA"), Some(3));
    assert!(extras.tab_page_visible("$TABFACTORYEXTRA", 3));
    assert!(!extras.tab_page_visible("$TABFACTORYEXTRA", 1));
    assert!(extras.is_visible_var("$IILLNESSHAPPINESSMAX"));
    assert!(extras.select_tab("$TABFACTORYEXTRA", 0));
    assert!(extras.tab_page_visible("$TABFACTORYEXTRA", 0));
    assert!(!extras.tab_page_visible("$TABFACTORYEXTRA", 3));
    drop(extras);
    drop(main);
}

#[test]
fn factory_extras_uses_the_same_shared_window_spec() {
    let resources = resources();
    let main = NativeForm::create(
        &FACTORY_WINDOW,
        FACTORY_CONTROLS,
        FACTORY_MENUS,
        &resources,
        Lang::English,
        CreateOptions::default(),
    )
    .expect("native Factory form is created");
    let extras = NativeForm::create(
        &FACTORY_EXTRAS_WINDOW,
        FACTORY_EXTRAS_CONTROLS,
        &[],
        &resources,
        Lang::English,
        CreateOptions {
            owner: Some(main.hwnd),
            owner_offset: Some((619, 160)),
            hidden: true,
            ..CreateOptions::default()
        },
    )
    .expect("Factory Extras window is created");
    assert_eq!(FACTORY_EXTRAS_CONTROLS.len(), 60);
    assert_eq!(extras.tab_page_count("$TABFACTORYEXTRA"), 4);
    assert_eq!(extras.tab_item_count("$TABFACTORYEXTRA"), 4);
    extras.show();
    assert!(extras.is_visible_var("$IFIREBASECHANCE"));
    assert!(!extras.is_visible_var("$IILLNESSHAPPINESSMAX"));
    assert_eq!(class_counts(&extras).1, 55);
    drop(extras);
    drop(main);
}
