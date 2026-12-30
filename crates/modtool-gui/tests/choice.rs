//! Native `QUICKCHOICE` dialog tests (real Win32 window + ListView).

use modtool_gui::choice::{QuickChoice, QuickChoiceParams};
use modtool_gui::form::Lang;
use modtool_gui::native::UiEvent;
use modtool_gui::resources::Resources;
use modtool_gui::texts::GameTexts;

fn resources() -> Resources {
    Resources::discover(None, None, None, None, None)
}

fn entries(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

#[test]
fn selection_mode_returns_selected_guid_column() {
    let texts = GameTexts::default();
    let items = entries(&["None", "AirShip", "Guildhouse", "Townhall"]);
    let mut choice = QuickChoice::open(
        QuickChoiceParams {
            parent: std::ptr::null_mut(),
            lang: Lang::English,
            title0: "Influence Cost Type",
            title1: "",
            choices: &items,
            numsel: 1,
            checkboxes: 0,
            width: 200,
            height: 500,
            sort: false,
            single: 1,
            show_regions: false,
            region_of: None,
            texts: &texts,
        },
        &resources(),
    )
    .expect("QUICKCHOICE window is created");
    assert_eq!(choice.form.text("$QTITLE0"), "Influence Cost Type");
    assert_eq!(choice.form.text("$QTITLE1"), "");
    assert_eq!(choice.form.text("$OK"), "OK");
    assert_eq!(choice.form.text("$CANCEL"), "Cancel");
    assert_eq!(choice.form.listview_count("$QPICKLIST2"), 4);
    assert_eq!(choice.form.listview_cell("$QPICKLIST2", 1, 0), "AirShip");
    assert_eq!(choice.form.listview_cell("$QPICKLIST2", 1, 1), "AirShip");
    // $OK starts disabled; selection mode enables it on a primary click/notify.
    assert!(!choice.ok_enabled());
    assert!(!choice.form.is_enabled_var("$OK"));
    // `listview_select` replaces the previous selection (regression: selecting
    // a second row left the first row selected and `listview_selected` kept
    // returning the old row).
    choice.form.listview_select("$QPICKLIST2", 1);
    assert_eq!(choice.form.listview_selected("$QPICKLIST2"), Some(1));
    choice.form.listview_select("$QPICKLIST2", 3);
    assert_eq!(choice.form.listview_selected("$QPICKLIST2"), Some(3));
    let hwnd = choice.form.hwnd as isize;
    let lv_id = choice.form.control_id_for_var("$QPICKLIST2").unwrap();
    assert!(!choice.handle_event(UiEvent::Notify {
        window: hwnd,
        id: lv_id,
        code: (-101i32) as u32, // LVN_ITEMCHANGED
    }));
    assert!(choice.ok_enabled());
    let ok_id = choice.form.control_id_for_var("$OK").unwrap();
    assert!(choice.handle_event(UiEvent::Command {
        window: hwnd,
        id: ok_id,
        code: 0,
    }));
    assert!(choice.done && choice.accepted);
    assert_eq!(choice.result.as_deref(), Some("Townhall"));

    // Cancel via $CANCEL click.
    let items = entries(&["A", "B"]);
    let mut cancelled = QuickChoice::open(
        QuickChoiceParams {
            parent: std::ptr::null_mut(),
            lang: Lang::English,
            title0: "Pick",
            title1: "",
            choices: &items,
            numsel: 1,
            checkboxes: 0,
            width: 300,
            height: 300,
            sort: true,
            single: 0,
            show_regions: false,
            region_of: None,
            texts: &texts,
        },
        &resources(),
    )
    .unwrap();
    let hwnd = cancelled.form.hwnd as isize;
    let cancel_id = cancelled.form.control_id_for_var("$CANCEL").unwrap();
    assert!(cancelled.handle_event(UiEvent::Command {
        window: hwnd,
        id: cancel_id,
        code: 0,
    }));
    assert!(cancelled.done && !cancelled.accepted);
    assert_eq!(cancelled.result, None);
}

#[test]
fn checkbox_mode_requires_exact_checked_count() {
    let texts = GameTexts::default();
    let items = entries(&["101", "102", "103"]);
    let mut choice = QuickChoice::open(
        QuickChoiceParams {
            parent: std::ptr::null_mut(),
            lang: Lang::English,
            title0: "Choose two",
            title1: "subtitle",
            choices: &items,
            numsel: 2,
            checkboxes: 1,
            width: 400,
            height: 300,
            sort: false,
            single: 0,
            show_regions: false,
            region_of: None,
            texts: &texts,
        },
        &resources(),
    )
    .expect("checkbox QUICKCHOICE window is created");
    let hwnd = choice.form.hwnd as isize;
    let lv_id = choice.form.control_id_for_var("$QPICKLIST2").unwrap();
    assert!(!choice.ok_enabled());
    choice.form.listview_set_checked("$QPICKLIST2", 0, true);
    choice.form.listview_set_checked("$QPICKLIST2", 2, true);
    assert!(choice.form.listview_is_checked("$QPICKLIST2", 0));
    assert!(!choice.form.listview_is_checked("$QPICKLIST2", 1));
    assert!(choice.form.listview_is_checked("$QPICKLIST2", 2));
    assert!(!choice.handle_event(UiEvent::Notify {
        window: hwnd,
        id: lv_id,
        code: (-101i32) as u32,
    }));
    assert!(choice.ok_enabled());
    // Enter accepts the checked rows in ListView order.
    assert!(choice.handle_event(UiEvent::Key {
        vk: 0x0D,
        ctrl: false,
        window: hwnd,
    }));
    assert!(choice.accepted);
    assert_eq!(choice.result.as_deref(), Some("101|103"));

    // With only one checked row Enter does not accept.
    let mut choice = QuickChoice::open(
        QuickChoiceParams {
            parent: std::ptr::null_mut(),
            lang: Lang::English,
            title0: "Choose two",
            title1: "",
            choices: &items,
            numsel: 2,
            checkboxes: 1,
            width: 400,
            height: 300,
            sort: false,
            single: 0,
            show_regions: false,
            region_of: None,
            texts: &texts,
        },
        &resources(),
    )
    .unwrap();
    choice.form.listview_set_checked("$QPICKLIST2", 1, true);
    let hwnd = choice.form.hwnd as isize;
    let lv_id = choice.form.control_id_for_var("$QPICKLIST2").unwrap();
    choice.handle_event(UiEvent::Notify {
        window: hwnd,
        id: lv_id,
        code: (-101i32) as u32,
    });
    assert!(!choice.ok_enabled());
    assert!(!choice.handle_event(UiEvent::Key {
        vk: 0x0D,
        ctrl: false,
        window: hwnd,
    }));
    assert!(!choice.done);
    // Escape cancels.
    assert!(choice.handle_event(UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window: hwnd,
    }));
    assert!(choice.done && !choice.accepted && choice.result.is_none());
}

#[test]
fn sort_and_show_regions_follow_the_original_list_population() {
    let texts = GameTexts::default();
    let items = entries(&["300", "100", "200", "100"]);
    let region = |guid: &str| match guid {
        "100" => "Old World".to_owned(),
        "200" => "New World".to_owned(),
        _ => "Arctic".to_owned(),
    };
    let choice = QuickChoice::open(
        QuickChoiceParams {
            parent: std::ptr::null_mut(),
            lang: Lang::English,
            title0: "Regions",
            title1: "",
            choices: &items,
            numsel: 1,
            checkboxes: 1,
            width: 400,
            height: 300,
            sort: true,
            single: 2,
            show_regions: true,
            region_of: Some(&region),
            texts: &texts,
        },
        &resources(),
    )
    .expect("sorted QUICKCHOICE window is created");
    let form = &choice.form;
    // Duplicate display text "100 (Old World)" is skipped -> 3 rows, sorted
    // ascending by the Name column (LVS_SORTASCENDING).
    assert_eq!(form.listview_count("$QPICKLIST2"), 3);
    let rows: Vec<(String, String)> = (0..3)
        .map(|row| {
            (
                form.listview_cell("$QPICKLIST2", row, 0),
                form.listview_cell("$QPICKLIST2", row, 1),
            )
        })
        .collect();
    assert_eq!(
        rows,
        vec![
            ("100 (Old World)".to_owned(), "100".to_owned()),
            ("200 (New World)".to_owned(), "200".to_owned()),
            ("300 (Arctic)".to_owned(), "300".to_owned()),
        ]
    );
    // Read-only mode ($NUMSEL <= 0): visible "OK" button is $CANCEL (source
    // variable naming) and clicking it returns "" (cancel).
    let mut read_only = QuickChoice::open(
        QuickChoiceParams {
            parent: std::ptr::null_mut(),
            lang: Lang::English,
            title0: "Contents",
            title1: "",
            choices: &items,
            numsel: 0,
            checkboxes: 0,
            width: 300,
            height: 300,
            sort: false,
            single: 0,
            show_regions: false,
            region_of: None,
            texts: &texts,
        },
        &resources(),
    )
    .unwrap();
    assert!(read_only.ok_enabled());
    assert_eq!(read_only.form.text("$OK"), "Close");
    assert_eq!(read_only.form.text("$CANCEL"), "OK");
    let hwnd = read_only.form.hwnd as isize;
    let cancel_id = read_only.form.control_id_for_var("$CANCEL").unwrap();
    assert!(read_only.handle_event(UiEvent::Command {
        window: hwnd,
        id: cancel_id,
        code: 0,
    }));
    assert!(read_only.done && !read_only.accepted && read_only.result.is_none());
}

#[test]
fn mod_range_guid_rows_get_background_color() {
    let texts = GameTexts::default();
    let items = entries(&["101145", "1400000007", "SomeLabel"]);
    let choice = QuickChoice::open(
        QuickChoiceParams {
            parent: std::ptr::null_mut(),
            lang: Lang::English,
            title0: "Mod rows",
            title1: "",
            choices: &items,
            numsel: 1,
            checkboxes: 0,
            width: 400,
            height: 300,
            sort: false,
            single: 0,
            show_regions: false,
            region_of: None,
            texts: &texts,
        },
        &resources(),
    )
    .expect("QUICKCHOICE window is created");
    // Int(GUID) >= 1400000000 → $COL_MODCOLOR (13_693_136) row background;
    // original-range GUIDs and plain captions stay uncoloured.
    assert_eq!(choice.row_background(0), None);
    assert_eq!(choice.row_background(1), Some(13_693_136));
    assert_eq!(choice.row_background(2), None);
    assert_eq!(choice.form.listview_row_color("$QPICKLIST2", 0), None);
    assert_eq!(
        choice.form.listview_row_color("$QPICKLIST2", 1),
        Some(13_693_136)
    );
    assert_eq!(choice.form.listview_row_color("$QPICKLIST2", 2), None);
    drop(choice);

    // Sorted list: colours are resolved from the GUID column after the ListView
    // re-sorted the rows (insertion order differs from display order).
    let items = entries(&["1400000002", "101145", "SomeLabel", "1400000001"]);
    let sorted = QuickChoice::open(
        QuickChoiceParams {
            parent: std::ptr::null_mut(),
            lang: Lang::English,
            title0: "Sorted mod rows",
            title1: "",
            choices: &items,
            numsel: 1,
            checkboxes: 0,
            width: 400,
            height: 300,
            sort: true,
            single: 0,
            show_regions: false,
            region_of: None,
            texts: &texts,
        },
        &resources(),
    )
    .expect("sorted QUICKCHOICE window is created");
    let display: Vec<String> = (0..4)
        .map(|row| sorted.form.listview_cell("$QPICKLIST2", row, 1))
        .collect();
    assert_eq!(
        display,
        vec![
            "101145".to_owned(),
            "1400000001".to_owned(),
            "1400000002".to_owned(),
            "SomeLabel".to_owned()
        ]
    );
    let colours: Vec<Option<u32>> = (0..4)
        .map(|row| sorted.form.listview_row_color("$QPICKLIST2", row))
        .collect();
    assert_eq!(
        colours,
        vec![None, Some(13_693_136), Some(13_693_136), None]
    );
    let backgrounds: Vec<Option<u32>> = (0..4).map(|row| sorted.row_background(row)).collect();
    assert_eq!(backgrounds, colours);
}

// ---------------------------------------------------------------------------
// Fidelity pass vs live dump r63-quickchoice-storage (600×450 @150% = 400×300
// logical): geometry, default list font, translated button captions/tooltips.
// ---------------------------------------------------------------------------

const LVM_GETCOLUMNWIDTH: u32 = 0x101D;

fn control_rect(choice: &QuickChoice, var: &str) -> (i32, i32, i32, i32) {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect;
    let hwnd = choice
        .form
        .hwnd_by_var(var)
        .unwrap_or_else(|| panic!("control {var} exists"));
    let mut rect = RECT::default();
    unsafe {
        GetWindowRect(hwnd, &mut rect);
    }
    let mut window = RECT::default();
    unsafe {
        GetWindowRect(choice.form.hwnd, &mut window);
    }
    (
        rect.left - window.left,
        rect.top - window.top,
        rect.right - rect.left,
        rect.bottom - rect.top,
    )
}

fn list_column_width(choice: &QuickChoice, var: &str, column: usize) -> i32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW;
    let hwnd = choice.form.hwnd_by_var(var).expect("listview exists");
    unsafe { SendMessageW(hwnd, LVM_GETCOLUMNWIDTH, column, 0) as i32 }
}

/// Requested `LOGFONTW` face + weight of a control's `WM_GETFONT` (works even
/// when GDI substitutes a missing typeface on this machine, unlike
/// `GetTextFaceW`).
fn requested_font(choice: &QuickChoice, var: &str) -> (String, i32) {
    use windows_sys::Win32::Graphics::Gdi::{GetObjectW, HGDIOBJ, LOGFONTW};
    use windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW;
    let hwnd = choice
        .form
        .hwnd_by_var(var)
        .unwrap_or_else(|| panic!("control {var} exists"));
    let font = unsafe {
        SendMessageW(hwnd, 0x0031 /* WM_GETFONT */, 0, 0)
    } as HGDIOBJ;
    let mut logfont: LOGFONTW = unsafe { std::mem::zeroed() };
    let got = unsafe {
        GetObjectW(
            font,
            std::mem::size_of::<LOGFONTW>() as i32,
            &mut logfont as *mut _ as *mut _,
        )
    };
    assert!(got > 0, "GetObjectW(WM_GETFONT) for {var}");
    let face = String::from_utf16_lossy(&logfont.lfFaceName);
    (face.trim_end_matches('\0').to_owned(), logfont.lfWeight)
}

#[test]
fn choice_matches_live_dump_geometry_fonts_and_tooltips() {
    let texts = GameTexts::default();
    let items = entries(&["Building", "Area"]);
    let mut choice = QuickChoice::open(
        QuickChoiceParams {
            parent: std::ptr::null_mut(),
            lang: Lang::English,
            title0: "Set",
            title1: "Lager",
            choices: &items,
            numsel: 1,
            checkboxes: 0,
            width: 400,
            height: 300,
            sort: true,
            single: 0,
            show_regions: false,
            region_of: None,
            texts: &texts,
        },
        &resources(),
    )
    .expect("QUICKCHOICE window is created");
    // Window 400×300 logical (r63 physical 600×450 / 1.5).
    {
        use windows_sys::Win32::Foundation::RECT;
        use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect;
        let mut rect = RECT::default();
        unsafe {
            GetWindowRect(choice.form.hwnd, &mut rect);
        }
        assert_eq!((rect.right - rect.left, rect.bottom - rect.top), (400, 300));
    }
    // Source geometry 45691-45726 == r63 dump / 1.5.
    assert_eq!(control_rect(&choice, "$QTITLE0"), (16, 8, 368, 24));
    assert_eq!(control_rect(&choice, "$QTITLE1"), (16, 28, 368, 16));
    assert_eq!(control_rect(&choice, "$QPICKLIST2"), (16, 56, 368, 192));
    assert_eq!(control_rect(&choice, "$OK"), (120, 260, 64, 24));
    assert_eq!(control_rect(&choice, "$CANCEL"), (216, 260, 64, 24));
    // Captions/tooltips from _GUICTRLCREATELABELTIP / _GUICTRLCREATEBUTTONTIP.
    assert_eq!(choice.form.text("$QTITLE0"), "Set");
    assert_eq!(choice.form.text("$QTITLE1"), "Lager");
    assert_eq!(choice.form.text("$OK"), "OK");
    assert_eq!(choice.form.text("$CANCEL"), "Cancel");
    assert_eq!(choice.form.tip_text("$QTITLE0").as_deref(), Some("Set"));
    assert_eq!(choice.form.tip_text("$QTITLE1").as_deref(), Some("Lager"));
    assert_eq!(choice.form.tip_text("$OK").as_deref(), Some("OK"));
    assert_eq!(choice.form.tip_text("$CANCEL").as_deref(), Some("Cancel"));
    // Fonts: titles (12/10 pt w800) and buttons (10 pt w200) Bookman Old
    // Style; the ListView keeps AutoIt's default GUI font (Segoe UI 9 pt in
    // r63, never GUICtrlSetFont'd in the source).
    let font = |var: &str| requested_font(&choice, var);
    assert_eq!(font("$QTITLE0"), ("Bookman Old Style".to_owned(), 800));
    assert_eq!(font("$QTITLE1"), ("Bookman Old Style".to_owned(), 800));
    assert_eq!(font("$QPICKLIST2"), ("Segoe UI".to_owned(), 400));
    assert_eq!(font("$OK"), ("Bookman Old Style".to_owned(), 200));
    assert_eq!(font("$CANCEL"), ("Bookman Old Style".to_owned(), 200));
    // $OK starts disabled; Abbruch/Cancel enabled (r63 styles 0x58010001 vs 0x50010000).
    assert!(!choice.form.is_enabled_var("$OK"));
    assert!(choice.form.is_enabled_var("$CANCEL"));
    // LVS_SORTASCENDING + column widths (width-32-80 = 288, 80).
    assert_eq!(
        choice.form.listview_cells("$QPICKLIST2", 0, 2),
        vec!["Area".to_owned(), "Area".to_owned()]
    );
    assert_eq!(
        choice.form.listview_cells("$QPICKLIST2", 1, 2),
        vec!["Building".to_owned(), "Building".to_owned()]
    );
    assert_eq!(list_column_width(&choice, "$QPICKLIST2", 0), 288);
    assert_eq!(list_column_width(&choice, "$QPICKLIST2", 1), 80);
    // Selection mode: a primary-click notification enables OK.
    let hwnd = choice.form.hwnd as isize;
    let lv_id = choice.form.control_id_for_var("$QPICKLIST2").unwrap();
    assert!(!choice.handle_event(UiEvent::Notify {
        window: hwnd,
        id: lv_id,
        code: (-101i32) as u32,
    }));
    assert!(choice.ok_enabled());
    assert!(choice.form.is_enabled_var("$OK"));
    drop(choice);

    // German UI: captions/tooltips translated like _GUICTRLCREATEBUTTONTIP
    // (r63 shows "Abbruch").
    let german = QuickChoice::open(
        QuickChoiceParams {
            parent: std::ptr::null_mut(),
            lang: Lang::German,
            title0: "Set",
            title1: "Lager",
            choices: &items,
            numsel: 1,
            checkboxes: 0,
            width: 400,
            height: 300,
            sort: true,
            single: 0,
            show_regions: false,
            region_of: None,
            texts: &texts,
        },
        &resources(),
    )
    .expect("German QUICKCHOICE window is created");
    assert_eq!(german.form.text("$OK"), "OK");
    assert_eq!(german.form.text("$CANCEL"), "Abbruch");
    assert_eq!(german.form.tip_text("$CANCEL").as_deref(), Some("Abbruch"));
    let german_read_only = QuickChoice::open(
        QuickChoiceParams {
            parent: std::ptr::null_mut(),
            lang: Lang::German,
            title0: "Inhalt",
            title1: "",
            choices: &items,
            numsel: 0,
            checkboxes: 0,
            width: 300,
            height: 300,
            sort: false,
            single: 0,
            show_regions: false,
            region_of: None,
            texts: &texts,
        },
        &resources(),
    )
    .expect("German read-only QUICKCHOICE window is created");
    assert_eq!(german_read_only.form.text("$OK"), "Schließen");
    assert_eq!(
        german_read_only.form.tip_text("$OK").as_deref(),
        Some("Schließen")
    );
    assert_eq!(german_read_only.form.text("$CANCEL"), "OK");
    assert_eq!(
        german_read_only.form.tip_text("$CANCEL").as_deref(),
        Some("OK")
    );
}
