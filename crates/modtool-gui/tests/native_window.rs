//! Native window smoke/parity checks (real Win32 controls, no screenshots).
//!
//! Creates the Product form through the same `NativeForm` runtime used by the
//! application and inspects real HWNDs (class, control id, style, rectangle,
//! text, font face). Also verifies the conditional `$IGUID` branches.

use std::collections::BTreeMap;

use modtool_gui::program::resources::Resources;
use modtool_gui::tables::product::{PRODUCT_CONTROLS, PRODUCT_MENUS, PRODUCT_WINDOW};
use modtool_gui::ui::form::Lang;
use modtool_gui::ui::native::{CreateOptions, NativeForm, inspect};

fn english_resources() -> Resources {
    Resources::discover(None, None, None, None, None)
}

#[test]
fn product_form_creates_real_win32_controls() {
    let resources = english_resources();
    let form = NativeForm::create(
        &PRODUCT_WINDOW,
        PRODUCT_CONTROLS,
        PRODUCT_MENUS,
        &resources,
        Lang::English,
        CreateOptions::default(),
    )
    .expect("native Product form is created");

    // 208 active child controls (209 inventory windows minus the inactive
    // $IGUID branch) + two SysHeader32 windows owned by the ListViews.
    let children = inspect::children(form.hwnd);
    let mut by_class: BTreeMap<String, usize> = BTreeMap::new();
    for child in &children {
        *by_class.entry(child.class.clone()).or_default() += 1;
    }
    assert_eq!(
        by_class.get("Static").copied(),
        Some(77),
        "46 Pic + 31 Label"
    );
    assert_eq!(
        by_class.get("Button").copied(),
        Some(91),
        "75 Button + 12 Checkbox + 4 Radio"
    );
    assert_eq!(
        by_class.get("Edit").copied(),
        Some(35),
        "35 Inputs (+0 inactive) + 1 Edit - 1 inactive"
    );
    assert_eq!(by_class.get("ComboBox").copied(), Some(2));
    assert_eq!(by_class.get("SysListView32").copied(), Some(2));
    assert_eq!(by_class.get("SysHeader32").copied(), Some(2));
    assert_eq!(by_class.get("msctls_updown32").copied(), Some(1));
    assert_eq!(children.len(), 210);

    // Conditional branch: default $G_MANUAL_GUID = 0 creates the Button, not
    // the Input, for $IGUID (66603/66605).
    let by_id: BTreeMap<i32, &inspect::ChildInfo> =
        children.iter().map(|child| (child.id, child)).collect();
    let guid_hwnd = form.hwnd_by_var("$IGUID").expect("$IGUID active branch");
    let guid_spec_index = PRODUCT_CONTROLS
        .iter()
        .position(|spec| spec.instance == "I0169")
        .unwrap();
    assert_eq!(
        guid_hwnd as isize,
        by_id[&(1000 + guid_spec_index as i32)].hwnd
    );
    let inactive = PRODUCT_CONTROLS
        .iter()
        .position(|spec| spec.instance == "I0168")
        .unwrap();
    assert_eq!(form.controls[inactive], None);
    assert_eq!(by_class.get("Edit").copied(), Some(35));

    // Exact geometry / style of representative controls relative to the
    // 1600x692 client origin.
    let window_origin = {
        let mut rect = windows_sys::Win32::Foundation::RECT::default();
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(form.hwnd, &mut rect);
        }
        (rect.left, rect.top)
    };
    let rel = |instance: &str| -> (i32, i32, i32, i32, u32, String) {
        let index = PRODUCT_CONTROLS
            .iter()
            .position(|candidate| candidate.instance == instance)
            .unwrap();
        let child = by_id[&(1000 + index as i32)];
        (
            child.rect.0 - window_origin.0,
            child.rect.1 - window_origin.1,
            child.rect.2,
            child.rect.3,
            child.style,
            child.class.clone(),
        )
    };
    let (x, y, w, h, style, class) = rel("I0016");
    assert_eq!((x, y, w, h), (16, 4, 1492, 36), "LBTOP geometry");
    assert_eq!(class, "Static");
    assert_eq!(
        style & 0x5000_0100,
        0x5000_0100,
        "WS_CHILD|WS_VISIBLE|SS_NOTIFY"
    );
    let (x, y, w, h, style, _) = rel("I0203");
    // Windows sets a ComboBox's closed height after its font (10 pt).
    assert_eq!((x, y, w), (192, 254, 290), "category combo x/y/w");
    assert_eq!(h, 24, "category combo height");
    assert_eq!(style & 0x10000, 0x10000, "WS_TABSTOP forced on combos");
    assert_eq!(
        style & 0x43,
        0x43,
        "CBS_DROPDOWNLIST | CBS_AUTOHSCROLL from source"
    );
    let (x, y, w, h, style, _) = rel("I0176");
    assert_eq!((x, y, w, h), (500, 450, 24, 24), "rate-down pic geometry");
    // Measured on the running original: 0x5000010E.
    assert_eq!(style & 0x30E, 0x10E, "SS_NOTIFY|SS_BITMAP");
    let (x, y, w, h, style, _) = rel("I0051");
    assert_eq!(
        (x, y, w, h),
        (800, 124, 321, 226),
        "warehouse ListView geometry"
    );
    assert_eq!(style & 0x1, 0x1, "LVS_REPORT forced");
    let (_, _, _, _, style, _) = rel("I0163");
    assert_eq!(
        style & 0x1000_0000,
        0,
        "BTSHOWMYITEMS hidden in Product mode"
    );
    let (_, _, _, _, style, _) = rel("I0226");
    assert_eq!(style & 0x1000_0000, 0, "CLOGSTREET hidden at creation");
    let (_, _, _, _, style, _) = rel("I0006");
    assert_eq!(style & 0x4000_0000, 0x4000_0000, "top_clear is WS_CHILD");

    // Window: real WS_POPUP + WS_EX_LAYERED 1600x692.
    let mut client = windows_sys::Win32::Foundation::RECT::default();
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect(form.hwnd, &mut client);
    }
    assert_eq!((client.right, client.bottom), (1600, 692));
    let exstyle = unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(
            form.hwnd,
            windows_sys::Win32::UI::WindowsAndMessaging::GWL_EXSTYLE,
        ) as u32
    };
    assert_eq!(exstyle & 0x0008_0000, 0x0008_0000, "WS_EX_LAYERED");

    // Values written through the form API are read back from the real controls.
    form.set_text("$INAME", "Probe Name");
    assert_eq!(form.text("$INAME"), "Probe Name");
    form.set_text("$IDESC", "Probe description");
    assert_eq!(form.text("$IDESC"), "Probe description");
    form.set_text("$IPRICE", "77");
    assert_eq!(form.text("$IPRICE"), "77");
    form.combo_set_items(
        "$CBCATEGORYPRODUCT",
        &["Resource".to_owned(), "Luxury".to_owned()],
        Some(1),
    );
    assert_eq!(form.combo_selected("$CBCATEGORYPRODUCT"), Some(1));
    assert_eq!(form.text("$CBCATEGORYPRODUCT"), "Luxury");
    form.listview_add_row(
        "$LPRODUCTLISTS",
        &[
            "ConsumerGoods".to_owned(),
            "501954".to_owned(),
            "501960".to_owned(),
        ],
    );
    assert_eq!(form.listview_count("$LPRODUCTLISTS"), 1);
    assert_eq!(form.listview_cell("$LPRODUCTLISTS", 0, 1), "501954");
    assert_eq!(form.listview_cell("$LPRODUCTLISTS", 0, 2), "501960");
    form.set_checked("$CMODERATE", true);
    assert!(form.is_checked("$CMODERATE"));
    assert!(!form.is_checked("$CCOLONY01"));

    // Bookman Old Style loaded from the bundled BOOKOS.TTF via GDI.
    let name_hwnd = form.hwnd_by_var("$INAME").unwrap();
    let (face, height) = inspect::font_face(name_hwnd).expect("control has a GDI font");
    assert_eq!(face, "Bookman Old Style", "bundled font resolved by GDI");
    assert_eq!(height, -13, "10pt at 96 DPI");
    let title_hwnd = form.hwnd_by_var("$LBTOP").unwrap();
    let (face, height) = inspect::font_face(title_hwnd).unwrap();
    assert_eq!(face, "Bookman Old Style");
    assert_eq!(height, -26, "20pt at 96 DPI");

    // Menu handles / item map created from the two GUICtrlCreateContextMenu calls.
    assert_eq!(form.menu_handles.len(), 2);
    assert_eq!(
        form.menu_items.len(),
        13,
        "17 menu items minus 4 separators"
    );
    let menu = form.menu_for_owner("$BTFINDERCUR").expect("history menu");
    assert_eq!(
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetMenuItemCount(menu) },
        2
    );
    let tools = form.menu_for_owner("$DEFTOOLS").expect("tools menu");
    assert_eq!(
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetMenuItemCount(tools) },
        15
    );

    drop(form);
}

#[test]
fn manual_guid_branch_creates_input_instead_of_button() {
    let resources = english_resources();
    let form = NativeForm::create(
        &PRODUCT_WINDOW,
        PRODUCT_CONTROLS,
        PRODUCT_MENUS,
        &resources,
        Lang::English,
        CreateOptions {
            manual_guid: true,
            ..CreateOptions::default()
        },
    )
    .expect("manual-GUID Product form is created");
    let children = inspect::children(form.hwnd);
    let by_id: BTreeMap<i32, &inspect::ChildInfo> =
        children.iter().map(|child| (child.id, child)).collect();
    let input_index = PRODUCT_CONTROLS
        .iter()
        .position(|spec| spec.instance == "I0168")
        .unwrap();
    let button_index = PRODUCT_CONTROLS
        .iter()
        .position(|spec| spec.instance == "I0169")
        .unwrap();
    assert!(form.controls[input_index].is_some(), "$IGUID input created");
    assert!(
        form.controls[button_index].is_none(),
        "$IGUID button not created"
    );
    assert_eq!(by_id[&(1000 + input_index as i32)].class, "Edit");
    assert_eq!(
        form.hwnd_by_var("$IGUID").map(|h| h as isize),
        Some(by_id[&(1000 + input_index as i32)].hwnd)
    );
    assert_eq!(
        children.len(),
        210,
        "same total: one branch replaces the other"
    );
    drop(form);
}

#[test]
fn german_language_uses_original_translations() {
    let resources = english_resources();
    let form = NativeForm::create(
        &PRODUCT_WINDOW,
        PRODUCT_CONTROLS,
        PRODUCT_MENUS,
        &resources,
        Lang::German,
        CreateOptions {
            hidden: true,
            ..CreateOptions::default()
        },
    )
    .expect("German Product form is created");
    assert_eq!(form.text("$LBTOP"), "Produkte");
    assert_eq!(form.text("$DEFPRODUCT"), "Produkte");
    assert_eq!(form.text("$CMODERATE"), "Alte Welt");
    assert!(!form.is_visible(), "hidden option keeps the form hidden");
    drop(form);
}

/// The names of a list from top to bottom, as Windows shows them.
fn shown_names(list: windows_sys::Win32::Foundation::HWND) -> Vec<String> {
    use windows_sys::Win32::UI::Controls::{LVITEMW, LVM_GETITEMCOUNT, LVM_GETITEMTEXTW};
    use windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW;
    let count = unsafe { SendMessageW(list, LVM_GETITEMCOUNT, 0, 0) } as usize;
    (0..count)
        .map(|row| unsafe {
            let mut buffer = [0u16; 64];
            let mut item: LVITEMW = std::mem::zeroed();
            item.pszText = buffer.as_mut_ptr();
            item.cchTextMax = buffer.len() as i32;
            let length = SendMessageW(list, LVM_GETITEMTEXTW, row, (&raw mut item) as isize);
            String::from_utf16_lossy(&buffer[..length as usize])
        })
        .collect()
}

/// A real mouse click on the header, `x` pixels from the left.
fn click_header(list: windows_sys::Win32::Foundation::HWND, x: i32) {
    use windows_sys::Win32::UI::Controls::LVM_GETHEADER;
    use windows_sys::Win32::UI::WindowsAndMessaging::{SendMessageW, WM_LBUTTONDOWN, WM_LBUTTONUP};
    let at = ((8 << 16) | x) as isize;
    unsafe {
        let header =
            SendMessageW(list, LVM_GETHEADER, 0, 0) as windows_sys::Win32::Foundation::HWND;
        SendMessageW(header, WM_LBUTTONDOWN, 1, at);
        SendMessageW(header, WM_LBUTTONUP, 0, at);
    }
}

#[test]
fn a_click_on_a_column_header_sorts_the_list() {
    let form = NativeForm::create(
        &PRODUCT_WINDOW,
        PRODUCT_CONTROLS,
        PRODUCT_MENUS,
        &english_resources(),
        Lang::English,
        CreateOptions::default(),
    )
    .expect("Product form");
    let var = "$LPRODUCTLISTS";
    let list = form.hwnd_by_var(var).unwrap();
    form.listview_clear(var);
    for (name, guid) in [("Soap", "30"), ("beer", "4"), ("Bread", "100")] {
        form.listview_add_row(var, &[name.to_owned(), guid.to_owned()]);
    }
    // Windows keeps this list in alphabetical order (`LVS_SORTASCENDING`).
    assert_eq!(shown_names(list), ["beer", "Bread", "Soap"]);
    form.listview_set_row_color(var, 2, 0x00_FF_00);
    form.listview_select(var, 1);

    click_header(list, 20);
    assert_eq!(shown_names(list), ["beer", "Bread", "Soap"]);

    // The next click turns the order around, also in another column; numbers
    // are compared by value.
    unsafe {
        use windows_sys::Win32::UI::{Controls::LVM_SETCOLUMNWIDTH, WindowsAndMessaging};
        WindowsAndMessaging::SendMessageW(list, LVM_SETCOLUMNWIDTH, 0, 100);
    }
    click_header(list, 120);
    assert_eq!(shown_names(list), ["Bread", "Soap", "beer"]);
    // The editor still finds every row under its number.
    assert_eq!(form.listview_cell(var, 0, 0), "beer");
    assert_eq!(form.listview_cell(var, 1, 0), "Bread");
    assert_eq!(form.listview_selected(var), Some(1));
    assert_eq!(form.listview_row_color(var, 2), Some(0x00_FF_00));

    form.listview_delete_selected(var);
    form.listview_add_row(var, &["Fish".to_owned(), "7".to_owned()]);
    let names: Vec<_> = (0..3).map(|row| form.listview_cell(var, row, 0)).collect();
    assert_eq!(names, ["beer", "Soap", "Fish"]);
    assert_eq!(form.listview_cell(var, 2, 1), "7");
    assert_eq!(form.listview_row_color(var, 1), Some(0x00_FF_00));

    // The residents list keeps its order (44917).
    let var = "$PRODPOP_LRESIDENTSLIST";
    form.listview_clear(var);
    for name in ["b", "c", "a"] {
        form.listview_add_row(var, &[name.to_owned()]);
    }
    let list = form.hwnd_by_var(var).unwrap();
    click_header(list, 5);
    assert_eq!(shown_names(list), ["b", "c", "a"]);
}

/// Windows shows its own copy of a picture with an alpha channel; ModTool has
/// to free it, or every editor switch loses graphics memory.
#[test]
fn closing_an_editor_frees_its_pictures() {
    use windows_sys::Win32::System::Threading::{
        GR_GDIOBJECTS, GetCurrentProcess, GetGuiResources,
    };
    let resources = english_resources();
    let open_and_close = || {
        let form = NativeForm::create(
            &PRODUCT_WINDOW,
            PRODUCT_CONTROLS,
            PRODUCT_MENUS,
            &resources,
            Lang::English,
            CreateOptions::default(),
        )
        .expect("Product form");
        for _ in 0..10 {
            assert!(form.set_image_path("$BTICON", &resources.res_file("p_raw.bmp").unwrap()));
        }
        drop(form);
        unsafe { GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS) }
    };
    let first = open_and_close();
    let counts: Vec<u32> = (0..12).map(|_| open_and_close()).collect();
    // Windows itself keeps a few objects; a leak would grow with every window.
    assert!(
        counts[11] <= counts[5] + 2,
        "{first} GDI objects grew: {counts:?}"
    );
}

/// `GUIStartGroup()`: a click on a radio button leaves the other groups alone.
#[test]
fn radio_buttons_belong_to_their_group() {
    use modtool_gui::tables::{buildings, public};
    use windows_sys::Win32::UI::WindowsAndMessaging::{BM_CLICK, SendMessageW};

    let resources = english_resources();
    for (window, controls, menus, others) in [
        (
            &buildings::FARM_WINDOW,
            buildings::FARM_CONTROLS,
            buildings::FARM_MENUS,
            ["$CHASMODULES", "$CHASRANGE"],
        ),
        (
            &public::PUBLIC_WINDOW,
            public::PUBLIC_CONTROLS,
            public::PUBLIC_MENUS,
            ["$CHOSPITAL", "$CPOLICE"],
        ),
    ] {
        let options = CreateOptions::default();
        let form = NativeForm::create(window, controls, menus, &resources, Lang::English, options)
            .expect("window");
        let click = |var: &str| {
            let button = form.hwnd_by_var(var).expect("radio button");
            unsafe { SendMessageW(button, BM_CLICK, 0, 0) };
        };
        click(others[0]);
        click("$CTRIGGERPOPULATION");
        assert!(form.is_checked(others[0]), "{}", others[0]);
        click(others[1]);
        assert!(!form.is_checked(others[0]) && form.is_checked(others[1]));
        assert!(form.is_checked("$CTRIGGERPOPULATION"));
        click("$CTRIGGEROBJECT");
        assert!(!form.is_checked("$CTRIGGERPOPULATION") && form.is_checked(others[1]));
    }
}
