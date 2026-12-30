//! Native Item window tests: real Win32 controls, 7 tab pages, 8 ListViews,
//! 76 Updowns, 2 context menus, initial visibility and Updown buddy mapping
//! (no screenshots).
//!
//! Counts and classes are derived from the generated source table
//! (`ITEM_CONTROLS`, 552 child specs) and verified against the live HWND tree.

use std::collections::BTreeMap;

use modtool_gui::form::{Kind, Lang};
use modtool_gui::form_data_item::{ITEM_CONTROLS, ITEM_INVENTORY_TOTAL, ITEM_MENUS, ITEM_WINDOW};
use modtool_gui::native::{CreateOptions, NativeForm, inspect};
use modtool_gui::resources::Resources;
use windows_sys::Win32::UI::Controls::UDM_GETBUDDY;
use windows_sys::Win32::UI::WindowsAndMessaging::{GWL_EXSTYLE, GWL_STYLE, GetWindowLongPtrW};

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
fn item_inventory_matches_source_counts() {
    // 571 inventory instances = 552 child specs + 2 context menus + 17 items.
    let menu_items: usize = ITEM_MENUS.iter().map(|menu| menu.items.len()).sum();
    assert_eq!(ITEM_INVENTORY_TOTAL, 571);
    assert_eq!(ITEM_CONTROLS.len() + ITEM_MENUS.len() + menu_items, 571);
    let count = |kind: Kind| {
        ITEM_CONTROLS
            .iter()
            .filter(|spec| spec.kind == kind)
            .count()
    };
    assert_eq!(count(Kind::Label), 183);
    assert_eq!(count(Kind::Button), 98);
    assert_eq!(count(Kind::Input), 119);
    assert_eq!(count(Kind::Edit), 1);
    assert_eq!(count(Kind::Updown), 76);
    assert_eq!(count(Kind::Combo), 6);
    assert_eq!(count(Kind::Checkbox), 25);
    assert_eq!(count(Kind::Radio), 4);
    assert_eq!(count(Kind::ListView), 8);
    assert_eq!(count(Kind::Pic), 21);
    assert_eq!(count(Kind::Tab), 1);
    assert_eq!(count(Kind::TabItem), 9);
    assert_eq!(count(Kind::Dummy), 1);
    // 2 context menus: history (2 items) and tools (15 items incl. separators).
    assert_eq!(ITEM_MENUS.len(), 2);
    assert_eq!(ITEM_MENUS[0].items.len(), 2);
    assert_eq!(ITEM_MENUS[1].items.len(), 15);
}

#[test]
fn item_form_creates_real_win32_controls() {
    let form = NativeForm::create(
        &ITEM_WINDOW,
        ITEM_CONTROLS,
        ITEM_MENUS,
        &resources(),
        Lang::English,
        CreateOptions::default(),
    )
    .expect("native Item form is created");
    let (by_class, total) = class_counts(&form);
    // 552 specs - 9 TabItem - 1 Dummy - 1 inactive $IGUID Input = 541
    // native controls + 8 SysHeader32 windows owned by the ListViews.
    assert_eq!(total, 549, "{by_class:?}");
    assert_eq!(
        by_class.get("Static").copied(),
        Some(204),
        "183 labels + 21 pics"
    );
    assert_eq!(
        by_class.get("Button").copied(),
        Some(127),
        "98 buttons + 25 checkboxes + 4 radios"
    );
    assert_eq!(
        by_class.get("Edit").copied(),
        Some(119),
        "119 inputs + 1 edit - inactive $IGUID input"
    );
    assert_eq!(by_class.get("ComboBox").copied(), Some(6));
    assert_eq!(by_class.get("SysListView32").copied(), Some(8));
    assert_eq!(by_class.get("SysHeader32").copied(), Some(8));
    assert_eq!(by_class.get("msctls_updown32").copied(), Some(76));
    assert_eq!(by_class.get("SysTabControl32").copied(), Some(1));

    // Window: layered 1600x692 popup, title "ModTool".
    let style = unsafe { GetWindowLongPtrW(form.hwnd, GWL_STYLE) as u32 };
    let exstyle = unsafe { GetWindowLongPtrW(form.hwnd, GWL_EXSTYLE) as u32 };
    assert_eq!(style & 0x8000_0000, 0x8000_0000, "WS_POPUP");
    assert_eq!(exstyle & 0x0008_0000, 0x0008_0000, "WS_EX_LAYERED");
    let mut rect = windows_sys::Win32::Foundation::RECT::default();
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(form.hwnd, &mut rect) };
    assert_eq!(
        (rect.right - rect.left, rect.bottom - rect.top),
        (1600, 692)
    );

    assert_eq!(form.text("$LBTOP"), "Item Editor");
    assert_eq!(form.text("$BTTEMPLATE"), "");
    assert_eq!(form.text("$INAME"), "");
    assert_eq!(form.text("$IPRICE"), "150000", "CREATEITEMGUI input text");

    // Tab control $TAB1: 7 pages, page 0 selected, only page 0 visible.
    assert_eq!(form.tab_item_count("$TAB1"), 7);
    assert_eq!(form.tab_page_count("$TAB1"), 7);
    assert_eq!(form.tab_selected("$TAB1"), Some(0));
    assert!(form.tab_page_visible("$TAB1", 0));
    for page in 1..7 {
        assert!(
            !form.tab_page_visible("$TAB1", page),
            "page {page} hidden initially"
        );
    }
    // Controls outside the tab structure are visible.
    assert!(form.is_visible_var("$IPRICE"));
    assert!(form.is_visible_var("$IMAXSTACK"));
    assert!(form.is_visible_var("$CBALLOCATION"));
    assert!(form.is_visible_var("$LTARGETLIST"));
    assert!(form.is_visible_var("$LORIGINSLIST"));
    // Production page control visible, Harbour/Residents/... page controls not.
    assert!(form.is_visible_var("$IPRODUCTIVITY"));
    assert!(!form.is_visible_var("$CNATETRELAWNEY"));
    assert!(!form.is_visible_var("$ISUPPLYAMOUNT"));
    assert!(!form.is_visible_var("$IATTACKRANGE"));
    assert!(!form.is_visible_var("$ISCRAPAMOUNTLEVELUPGRADE"));
    assert!(!form.is_visible_var("$BTACTIONBUFF"));
    // Source-hidden controls stay hidden.
    assert!(!form.is_visible_var("$BTSHOWMYITEMS"));
    assert!(!form.is_visible_var("$IACTIONBUFF"));
    assert!(!form.is_visible_var("$BTCALC"));
    assert!(!form.is_visible_var("$IBASE"));

    // Context menus: history + tools.
    assert!(form.menu_for_var("$MHISTORYCONTEXT").is_some());
    assert!(form.menu_for_var("$MTOOLSCONTEXT").is_some());
    assert!(form.menu_for_owner("$BTFINDERCUR").is_some());
    assert!(form.menu_for_owner("$DEFTOOLS").is_some());

    // Updown buddy mapping: 76 updowns exist; 73 attach to an Input buddy,
    // the 3 Item Action Updowns target Checkboxes and stay without buddy.
    let children = inspect::children(form.hwnd);
    let hwnd_for_id = |id: i32| -> isize {
        children
            .iter()
            .find(|child| child.id == id)
            .map(|child| child.hwnd)
            .expect("child hwnd")
    };
    let mut attached = 0usize;
    let mut unattached: Vec<&str> = Vec::new();
    for (index, spec) in ITEM_CONTROLS.iter().enumerate() {
        if spec.kind != Kind::Updown {
            continue;
        }
        let updown = hwnd_for_id(1000 + index as i32);
        let buddy = unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW(
                updown as _,
                UDM_GETBUDDY,
                0,
                0,
            )
        };
        if buddy != 0 {
            attached += 1;
            let expected = form.hwnd_by_var(spec.parent).expect("buddy control");
            assert_eq!(buddy, expected as isize, "{} buddy", spec.instance);
        } else {
            unattached.push(spec.parent);
        }
    }
    assert_eq!(attached, 73);
    unattached.sort_unstable();
    assert_eq!(
        unattached,
        vec![
            "$IACTIONCANENDITEMACTION",
            "$IACTIONISDESTROYEDAFTERCOOLDOWN",
            "$IACTIONSTOPMOVEMENTONINTERACTION",
        ]
    );
    drop(form);
}

#[test]
fn item_form_german_and_manual_guid_branches() {
    let form = NativeForm::create(
        &ITEM_WINDOW,
        ITEM_CONTROLS,
        ITEM_MENUS,
        &resources(),
        Lang::German,
        CreateOptions {
            manual_guid: true,
            ..CreateOptions::default()
        },
    )
    .expect("German / manual-GUID Item form is created");
    let (by_class, total) = class_counts(&form);
    assert_eq!(total, 549, "{by_class:?}");
    assert_eq!(
        by_class.get("Edit").copied(),
        Some(120),
        "manual GUID: Input $IGUID active (118 inputs + $IGUID + $IDESC) and the Button inactive"
    );
    assert_eq!(by_class.get("Button").copied(), Some(126));
    assert_eq!(form.text("$LBTOP"), "Items");
    assert_eq!(form.text("$DEFITEM"), "Items");
    assert_eq!(form.text("$IPRODUCTIVITY"), "");
    assert_eq!(form.text("$IMAXSTACK"), "50");
    let guid_id = form.control_id_for_var("$IGUID").expect("$IGUID id");
    assert_eq!(form.kind_by_control_id(guid_id), Some(Kind::Input));
    assert_eq!(form.text("$IGUID_D"), "");
    drop(form);
}
