//! Real Win32 tests for the shared runtime extras in `form.rs` / `native/mod.rs`:
//!
//! * explicit checkbox/radio button styles (`BS_AUTO3STATE` etc.) are
//!   preserved by `form::native_style` (only `style & 0xF == 0` gets the
//!   default `BS_AUTOCHECKBOX`/`BS_AUTORADIOBUTTON`);
//! * `NativeForm::set_check_state` / `check_state` expose the 0/1/2
//!   `BM_SETCHECK`/`BM_GETCHECK` states and a real `BS_AUTO3STATE` cycles
//!   0 → 1 → 2 → 0 on `BM_CLICK`;
//! * ListView per-row background colours (RGB API, `NM_CUSTOMDRAW` answered
//!   by the parent form's window proc, row maintenance, cleanup);
//! * the `set_topmost` / `is_topmost` `WinSetOnTop` helper.

#![allow(clippy::field_reassign_with_default)]

use modtool_gui::program::resources::Resources;
use modtool_gui::tables;
use modtool_gui::tables::public::PUBLIC_CONTROLS;
use modtool_gui::ui::form::{
    Condition, ControlSpec, FontSpec, Kind, Lang, Rect, WS_CHILD, WS_TABSTOP, WS_VISIBLE,
    WindowSpec, forced_style, native_style,
};
use modtool_gui::ui::native::{CreateOptions, NativeForm, UiEvent, drain_events, inspect};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::Controls::{
    CDDS_ITEMPREPAINT, CDDS_PREPAINT, CDRF_DODEFAULT, CDRF_NEWFONT, CDRF_NOTIFYITEMDRAW,
    NM_CUSTOMDRAW, NMHDR, NMLVCUSTOMDRAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BM_CLICK, BM_GETCHECK, DestroyWindow, GWL_EXSTYLE, GWL_STYLE, GetWindowLongPtrW, GetWindowRect,
    IsWindow, SendMessageW, WM_NOTIFY, WS_EX_TOPMOST,
};

const TEST_WINDOW: WindowSpec = WindowSpec {
    title: "Runtime Extras",
    width: 520,
    height: 360,
    style: 0x8000_0000, // WS_POPUP
    exstyle: 0,
    color_key: 0,
    background: 0x00DA_CFA7,
    function: "TEST_RUNTIME_EXTRAS",
    source_line: 1,
};

fn resources() -> Resources {
    Resources::discover(None, None, None, None, None)
}

fn control(
    instance: &'static str,
    kind: Kind,
    var: &'static str,
    style_value: i32,
    rect: Rect,
) -> ControlSpec {
    ControlSpec {
        instance,
        line: 1,
        function: "TEST_RUNTIME_EXTRAS",
        kind,
        var,
        text_key: "",
        text_en: "",
        text_de: "",
        rect,
        style_value,
        style_expr: "",
        exstyle_value: -1,
        exstyle_expr: "",
        parent: "",
        image: "",
        images: &[],
        dynamic_image: false,
        tooltip_key: "",
        tooltip_en: "",
        tooltip_de: "",
        font: FontSpec::new(10.0, 400, "Bookman Old Style"),
        fg: -1,
        bg: -3,
        visible: true,
        enabled: true,
        checked: false,
        condition: Condition::None,
        init_kinds: &[],
        init_lines: &[],
    }
}

fn create_form(items: Vec<ControlSpec>) -> NativeForm {
    let resources = resources();
    let specs: &'static [ControlSpec] = Box::leak(items.into_boxed_slice());
    NativeForm::create(
        &TEST_WINDOW,
        specs,
        &[],
        &resources,
        Lang::English,
        CreateOptions {
            hidden: true,
            ..CreateOptions::default()
        },
    )
    .expect("test form is created")
}

fn style_of(hwnd: HWND) -> u32 {
    unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 }
}

fn exstyle_of(hwnd: HWND) -> u32 {
    unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 }
}

fn custom_draw(
    lv_hwnd: HWND,
    lv_id: u32,
    stage: u32,
    item: usize,
    clr_text_bk: u32,
) -> NMLVCUSTOMDRAW {
    let mut draw: NMLVCUSTOMDRAW = unsafe { std::mem::zeroed() };
    draw.nmcd.hdr.hwndFrom = lv_hwnd;
    draw.nmcd.hdr.idFrom = lv_id as usize;
    draw.nmcd.hdr.code = NM_CUSTOMDRAW;
    draw.nmcd.dwDrawStage = stage;
    draw.nmcd.dwItemSpec = item;
    draw.clrTextBk = clr_text_bk;
    draw
}

/// Deliver a synthetic `WM_NOTIFY` / `NM_CUSTOMDRAW` to the form window (the
/// same synchronous call the ListView makes while painting) and return the
/// `LRESULT` (`CDRF_*`).
fn send_custom_draw(form_hwnd: HWND, draw: &mut NMLVCUSTOMDRAW) -> isize {
    let id = draw.nmcd.hdr.idFrom as u32;
    unsafe {
        SendMessageW(
            form_hwnd,
            WM_NOTIFY,
            id as usize,
            draw as *mut NMLVCUSTOMDRAW as isize,
        ) as isize
    }
}

// ---------------------------------------------------------------------------
// 1. form::native_style button-type preservation
// ---------------------------------------------------------------------------

#[test]
fn native_style_preserves_explicit_button_styles() {
    let visible = WS_CHILD | WS_VISIBLE;
    let hidden = WS_CHILD;
    let style = |kind: Kind, style_value: i32, is_visible: bool| {
        let mut spec = control("I0001", kind, "$C", style_value, Rect::new(0, 0, 100, 24));
        spec.visible = is_visible;
        native_style(&spec)
    };

    // Explicit button-type bits are preserved verbatim.
    assert_eq!(style(Kind::Checkbox, 6, true), 6 | WS_TABSTOP | visible);
    assert_eq!(style(Kind::Checkbox, 3, true), 3 | WS_TABSTOP | visible);
    assert_eq!(style(Kind::Checkbox, 2, true), 2 | WS_TABSTOP | visible);
    assert_eq!(style(Kind::Checkbox, 5, true), 5 | WS_TABSTOP | visible);
    assert_eq!(style(Kind::Radio, 9, true), 9 | WS_TABSTOP | visible);
    assert_eq!(style(Kind::Radio, 4, true), 4 | WS_TABSTOP | visible);
    // BS_AUTO3STATE must never be OR-ed into BS_GROUPBOX (0x7).
    assert_eq!(style(Kind::Checkbox, 6, true) & 0xF, 6);
    // BS_PUSHLIKE | BS_AUTO3STATE (0x1006, $CMENUPOSITION).
    assert_eq!(
        style(Kind::Checkbox, 0x1006, true),
        0x1006 | WS_TABSTOP | visible
    );
    assert_eq!(style(Kind::Checkbox, 0x1006, true) & 0xF, 6);

    // No button-type bits: the default BS_AUTOCHECKBOX / BS_AUTORADIOBUTTON
    // is supplied, exactly like before.
    assert_eq!(style(Kind::Checkbox, 0, true), 3 | WS_TABSTOP | visible);
    assert_eq!(style(Kind::Radio, 0, true), 9 | WS_TABSTOP | visible);
    assert_eq!(style(Kind::Checkbox, -1, true), 3 | WS_TABSTOP | visible);
    assert_eq!(style(Kind::Radio, -1, true), 9 | WS_TABSTOP | visible);
    // Non-type style bits still get the default type added.
    assert_eq!(
        style(Kind::Checkbox, 0x20, true),
        0x23 | WS_TABSTOP | visible
    );
    assert_eq!(
        style(Kind::Checkbox, 0x2000, true),
        0x2003 | WS_TABSTOP | visible
    );
    assert_eq!(
        style(Kind::Radio, 0x0C00, true),
        0x0C09 | WS_TABSTOP | visible
    );
    // Visibility state bits combine with the preserved style.
    assert_eq!(style(Kind::Checkbox, 6, false), 6 | WS_TABSTOP | hidden);

    // forced_style itself no longer forces button-type bits.
    assert_eq!(forced_style(Kind::Checkbox), WS_TABSTOP);
    assert_eq!(forced_style(Kind::Radio), WS_TABSTOP);
    assert_eq!(forced_style(Kind::Checkbox) & 0xF, 0);
    assert_eq!(forced_style(Kind::Radio) & 0xF, 0);

    // Generated regression: $CMENUPOSITION in the Public editor is a
    // BS_AUTO3STATE | BS_PUSHLIKE checkbox (style_value 4102 = 0x1006) that
    // used to become BS_GROUPBOX (0x1007).
    let position = PUBLIC_CONTROLS
        .iter()
        .find(|spec| spec.var == "$CMENUPOSITION")
        .expect("$CMENUPOSITION spec in PUBLIC_CONTROLS");
    assert_eq!(position.kind, Kind::Checkbox);
    assert_eq!(position.style_value, 4102);
    let native = native_style(position);
    assert_eq!(native & 0xF, 6, "BS_AUTO3STATE preserved");
    assert_ne!(native & 0x1000, 0, "BS_PUSHLIKE preserved");
    assert_ne!(native & WS_TABSTOP, 0, "WS_TABSTOP forced");
    assert_eq!(
        native & WS_VISIBLE,
        if position.visible { WS_VISIBLE } else { 0 },
        "visibility follows the spec"
    );

    // Generated F29 fertility Africa boxes are plain Checkboxes with
    // $BS_AUTO3STATE (style_value 6), now created as tri-state buttons.
    let fertility = tables::form("F29").expect("F29 extras spec");
    let africa = fertility
        .controls
        .iter()
        .find(|spec| spec.var.contains("$CFERTILITIES[4]"))
        .expect("Africa tri-state checkbox spec");
    assert_eq!(africa.kind, Kind::Checkbox);
    assert_eq!(africa.style_value, 6);
    assert_eq!(native_style(africa) & 0xF, 6);
}

// ---------------------------------------------------------------------------
// 2. Real BS_AUTO3STATE checkbox + set_check_state / check_state
// ---------------------------------------------------------------------------

#[test]
fn checkbox_tristate_state_and_click_cycle() {
    let mut tri = control(
        "I0001",
        Kind::Checkbox,
        "$C3STATE",
        6,
        Rect::new(10, 10, 200, 24),
    );
    tri.text_en = "Enbesa";
    let auto = control(
        "I0002",
        Kind::Checkbox,
        "$CAUTO",
        -1,
        Rect::new(10, 40, 200, 24),
    );
    let radio = control(
        "I0003",
        Kind::Radio,
        "$CRADIO",
        9,
        Rect::new(10, 70, 200, 24),
    );
    let form = create_form(vec![tri, auto, radio]);

    // Real Win32 styles.
    let tri_hwnd = form.hwnd_by_var("$C3STATE").expect("$C3STATE exists");
    let tri_style = style_of(tri_hwnd);
    assert_eq!(tri_style & 0xF, 6, "BS_AUTO3STATE");
    assert_eq!(tri_style & WS_TABSTOP, WS_TABSTOP, "WS_TABSTOP forced");
    assert_eq!(tri_style & 0xF000_0000, WS_CHILD | WS_VISIBLE);
    assert_eq!(form.text("$C3STATE"), "Enbesa");
    assert_eq!(style_of(form.hwnd_by_var("$CAUTO").unwrap()) & 0xF, 3);
    assert_eq!(style_of(form.hwnd_by_var("$CRADIO").unwrap()) & 0xF, 9);

    // Initial states are unchecked.
    assert_eq!(form.check_state("$C3STATE"), 0);
    assert!(!form.is_checked("$C3STATE"));
    assert_eq!(form.check_state("$CAUTO"), 0);
    assert_eq!(form.check_state("$CRADIO"), 0);
    // Missing variables are neutral and never panic.
    assert_eq!(form.check_state("$MISSING"), 0);
    form.set_check_state("$MISSING", 2);
    form.set_checked("$MISSING", true);

    // BM_SETCHECK / BM_GETCHECK round trip: 0 / 1 / 2.
    form.set_check_state("$C3STATE", 2);
    assert_eq!(form.check_state("$C3STATE"), 2);
    assert_eq!(unsafe { SendMessageW(tri_hwnd, BM_GETCHECK, 0, 0) }, 2);
    assert!(
        form.is_checked("$C3STATE"),
        "indeterminate keeps the previous non-zero semantics"
    );
    form.set_check_state("$C3STATE", 1);
    assert_eq!(form.check_state("$C3STATE"), 1);
    form.set_check_state("$C3STATE", 0);
    assert_eq!(form.check_state("$C3STATE"), 0);
    assert!(!form.is_checked("$C3STATE"));

    // set_checked maps to state 1/0.
    form.set_checked("$C3STATE", true);
    assert_eq!(form.check_state("$C3STATE"), 1);
    assert!(form.is_checked("$C3STATE"));
    form.set_checked("$C3STATE", false);
    assert_eq!(form.check_state("$C3STATE"), 0);
    assert!(!form.is_checked("$C3STATE"));

    // Real BS_AUTO3STATE click cycle: 0 → 1 → 2 → 0 → 1 (BM_CLICK drives the
    // native button proc; no application handler is involved).
    let _ = drain_events();
    for expected in [1u8, 2, 0, 1] {
        unsafe {
            SendMessageW(tri_hwnd, BM_CLICK, 0, 0);
        }
        assert_eq!(
            form.check_state("$C3STATE"),
            expected,
            "BS_AUTO3STATE click cycle"
        );
    }
    // Each click also notifies the parent with BN_CLICKED for this control.
    let tri_id = form.control_id_for_var("$C3STATE").unwrap();
    let events = drain_events();
    assert_eq!(events.len(), 4, "four BN_CLICKED events: {events:?}");
    assert!(events.iter().all(|event| matches!(
        event,
        UiEvent::Command { window, id, code }
            if *window == form.hwnd as isize && *id == tri_id && *code == 0
    )));

    // Two-state auto checkbox toggles 0 ↔ 1 on clicks (state 2 is not part of
    // its click cycle), and a radio button accepts BM_SETCHECK normally.
    let auto_hwnd = form.hwnd_by_var("$CAUTO").unwrap();
    form.set_checked("$CAUTO", false);
    unsafe {
        SendMessageW(auto_hwnd, BM_CLICK, 0, 0);
    }
    assert_eq!(form.check_state("$CAUTO"), 1);
    unsafe {
        SendMessageW(auto_hwnd, BM_CLICK, 0, 0);
    }
    assert_eq!(form.check_state("$CAUTO"), 0);
    form.set_checked("$CRADIO", true);
    assert_eq!(form.check_state("$CRADIO"), 1);
    assert!(form.is_checked("$CRADIO"));
    let _ = drain_events();
}

// ---------------------------------------------------------------------------
// 3. ListView per-row background colours
// ---------------------------------------------------------------------------

#[test]
fn listview_row_colors_api_and_custom_draw() {
    let mut colored = control(
        "I0001",
        Kind::ListView,
        "$LV",
        -1,
        Rect::new(10, 10, 300, 180),
    );
    colored.text_en = "Name|Value";
    let mut plain = control(
        "I0002",
        Kind::ListView,
        "$LVPLAIN",
        -1,
        Rect::new(10, 200, 300, 100),
    );
    plain.text_en = "A|B";
    let form = create_form(vec![colored, plain]);
    let lv = form.hwnd_by_var("$LV").unwrap();
    let lv_id = form.control_id_for_var("$LV").unwrap();
    let plain_lv = form.hwnd_by_var("$LVPLAIN").unwrap();
    let plain_id = form.control_id_for_var("$LVPLAIN").unwrap();
    for row in 0..3 {
        form.listview_add_row("$LV", &[format!("Row {row}"), row.to_string()]);
    }
    form.listview_add_row("$LVPLAIN", &["P0".to_owned(), "0".to_owned()]);
    form.listview_add_row("$LVPLAIN", &["P1".to_owned(), "1".to_owned()]);
    assert_eq!(form.listview_count("$LV"), 3);
    let _ = drain_events();

    // No colours stored: API returns None and custom draw stays on the
    // default path (CDRF_DODEFAULT = 0, clrTextBk untouched).
    assert_eq!(form.listview_row_color("$LV", 0), None);
    assert_eq!(form.listview_row_color("$LV", 1), None);
    assert_eq!(inspect::colored_listview_count(), 0);
    let mut draw = custom_draw(lv, lv_id, CDDS_PREPAINT, 0, 0x0012_3456);
    assert_eq!(
        send_custom_draw(form.hwnd, &mut draw),
        CDRF_DODEFAULT as isize
    );
    assert_eq!(draw.clrTextBk, 0x0012_3456);
    let mut draw = custom_draw(lv, lv_id, CDDS_ITEMPREPAINT, 0, 0x0012_3456);
    assert_eq!(
        send_custom_draw(form.hwnd, &mut draw),
        CDRF_DODEFAULT as isize
    );
    assert_eq!(draw.clrTextBk, 0x0012_3456);
    assert!(
        drain_events().is_empty(),
        "NM_CUSTOMDRAW is answered inline, never queued as an app event"
    );

    // RGB row colour (red 0x00FF0000): stored as RGB, painted as COLORREF.
    form.listview_set_row_color("$LV", 1, 0x00FF_0000);
    assert_eq!(form.listview_row_color("$LV", 0), None);
    assert_eq!(form.listview_row_color("$LV", 1), Some(0x00FF_0000));
    assert_eq!(form.listview_row_color("$LV", 2), None);
    assert_eq!(form.listview_row_color("$LVPLAIN", 1), None);
    assert_eq!(inspect::colored_listview_count(), 1);

    // CDDS_PREPAINT asks for item notifications once colours exist.
    let mut draw = custom_draw(lv, lv_id, CDDS_PREPAINT, 0, 0);
    assert_eq!(
        send_custom_draw(form.hwnd, &mut draw),
        CDRF_NOTIFYITEMDRAW as isize
    );
    // CDDS_ITEMPREPAINT on the coloured row: clrTextBk = COLORREF(red) =
    // 0x000000FF (BGR), return CDRF_NEWFONT.
    let mut draw = custom_draw(lv, lv_id, CDDS_ITEMPREPAINT, 1, 0x0012_3456);
    assert_eq!(
        send_custom_draw(form.hwnd, &mut draw),
        CDRF_NEWFONT as isize
    );
    assert_eq!(draw.clrTextBk, 0x0000_00FF);
    // Uncoloured rows keep the default colour and CDRF_DODEFAULT.
    for row in [0usize, 2] {
        let mut draw = custom_draw(lv, lv_id, CDDS_ITEMPREPAINT, row, 0x0012_3456);
        assert_eq!(
            send_custom_draw(form.hwnd, &mut draw),
            CDRF_DODEFAULT as isize
        );
        assert_eq!(draw.clrTextBk, 0x0012_3456);
    }
    // The uncoloured ListView is unaffected even while $LV has colours.
    let mut draw = custom_draw(plain_lv, plain_id, CDDS_PREPAINT, 0, 0);
    assert_eq!(
        send_custom_draw(form.hwnd, &mut draw),
        CDRF_DODEFAULT as isize
    );
    let mut draw = custom_draw(plain_lv, plain_id, CDDS_ITEMPREPAINT, 0, 0x0012_3456);
    assert_eq!(
        send_custom_draw(form.hwnd, &mut draw),
        CDRF_DODEFAULT as isize
    );
    assert_eq!(draw.clrTextBk, 0x0012_3456);
    // Other stages (e.g. a sub-item prepaint) return CDRF_DODEFAULT.
    let mut draw = custom_draw(
        lv,
        lv_id,
        CDDS_ITEMPREPAINT | 0x0002_0000, /* CDDS_SUBITEM */
        1,
        0x0012_3456,
    );
    assert_eq!(
        send_custom_draw(form.hwnd, &mut draw),
        CDRF_DODEFAULT as isize
    );
    assert!(drain_events().is_empty());

    // Upper RGB bits are ignored and blue converts to COLORREF 0x00FF0000.
    form.listview_set_row_color("$LV", 0, 0xFF00_00FF);
    assert_eq!(form.listview_row_color("$LV", 0), Some(0x0000_00FF));
    let mut draw = custom_draw(lv, lv_id, CDDS_ITEMPREPAINT, 0, 0);
    assert_eq!(
        send_custom_draw(form.hwnd, &mut draw),
        CDRF_NEWFONT as isize
    );
    assert_eq!(draw.clrTextBk, 0x00FF_0000);

    // u32::MAX clears a single row; per-row clear and clear-all.
    form.listview_set_row_color("$LV", 1, u32::MAX);
    assert_eq!(form.listview_row_color("$LV", 1), None);
    assert_eq!(form.listview_row_color("$LV", 0), Some(0x0000_00FF));
    let mut draw = custom_draw(lv, lv_id, CDDS_ITEMPREPAINT, 1, 0x0012_3456);
    assert_eq!(
        send_custom_draw(form.hwnd, &mut draw),
        CDRF_DODEFAULT as isize
    );
    assert_eq!(draw.clrTextBk, 0x0012_3456);
    form.listview_clear_row_color("$LV", 0);
    assert_eq!(form.listview_row_color("$LV", 0), None);
    assert_eq!(inspect::colored_listview_count(), 0);
    let mut draw = custom_draw(lv, lv_id, CDDS_PREPAINT, 0, 0);
    assert_eq!(
        send_custom_draw(form.hwnd, &mut draw),
        CDRF_DODEFAULT as isize
    );

    // Colours follow their rows when the selected middle row is deleted.
    form.listview_set_row_color("$LV", 0, 0x0011_1111);
    form.listview_set_row_color("$LV", 1, 0x0022_2222);
    form.listview_set_row_color("$LV", 2, 0x0033_3333);
    form.listview_select("$LV", 1);
    form.listview_delete_selected("$LV");
    assert_eq!(form.listview_count("$LV"), 2);
    assert_eq!(form.listview_row_color("$LV", 0), Some(0x0011_1111));
    assert_eq!(form.listview_row_color("$LV", 1), Some(0x0033_3333));
    assert_eq!(form.listview_row_color("$LV", 2), None);
    assert_eq!(inspect::colored_listview_count(), 1);

    // clear_row_colors, listview_clear and listview_set_columns drop state.
    form.listview_clear_row_colors("$LV");
    assert_eq!(form.listview_row_color("$LV", 0), None);
    assert_eq!(inspect::colored_listview_count(), 0);
    form.listview_set_row_color("$LV", 0, 0x0011_1111);
    form.listview_clear("$LV");
    assert_eq!(form.listview_count("$LV"), 0);
    assert_eq!(inspect::colored_listview_count(), 0);
    form.listview_add_row("$LV", &["Again".to_owned(), "2".to_owned()]);
    form.listview_set_row_color("$LV", 0, 0x0044_4444);
    assert_eq!(inspect::colored_listview_count(), 1);
    form.listview_set_columns("$LV", &[("Name", 120), ("Value", 80)]);
    assert_eq!(inspect::colored_listview_count(), 0);
    assert_eq!(form.listview_row_color("$LV", 0), None);

    // Normal notifications (LVN_ITEMCHANGED) are still queued for the app.
    let mut header: NMHDR = unsafe { std::mem::zeroed() };
    header.hwndFrom = lv;
    header.idFrom = lv_id as usize;
    header.code = (-101i32) as u32; // LVN_ITEMCHANGED
    let result = unsafe {
        SendMessageW(
            form.hwnd,
            WM_NOTIFY,
            lv_id as usize,
            &header as *const NMHDR as isize,
        )
    };
    assert_eq!(result, 0);
    let events = drain_events();
    assert!(
        events.contains(&UiEvent::Notify {
            window: form.hwnd as isize,
            id: lv_id,
            code: (-101i32) as u32,
        }),
        "ordinary WM_NOTIFY is still queued for the app: {events:?}"
    );
    assert!(
        events.iter().all(|event| !matches!(
            event,
            UiEvent::Notify { code, .. } if *code == NM_CUSTOMDRAW
        )),
        "NM_CUSTOMDRAW is answered inline and never queued: {events:?}"
    );
}

#[test]
fn listview_row_colors_cleanup_on_destroy() {
    // Dropping the form releases its stored row-colour state.
    let mut lv = control(
        "I0001",
        Kind::ListView,
        "$LV",
        -1,
        Rect::new(10, 10, 200, 100),
    );
    lv.text_en = "Name";
    let form = create_form(vec![lv]);
    form.listview_add_row("$LV", &["A".to_owned()]);
    form.listview_set_row_color("$LV", 0, 0x00AA_0000);
    assert_eq!(form.listview_row_color("$LV", 0), Some(0x00AA_0000));
    assert_eq!(inspect::colored_listview_count(), 1);
    drop(form);
    assert_eq!(
        inspect::colored_listview_count(),
        0,
        "form drop clears ListView colours"
    );

    // The ListView subclass releases its state when the control itself is
    // destroyed (WM_NCDESTROY), while the form is still alive.
    let mut lv = control(
        "I0001",
        Kind::ListView,
        "$LV",
        -1,
        Rect::new(10, 10, 200, 100),
    );
    lv.text_en = "Name";
    let form = create_form(vec![lv]);
    let lv_hwnd = form.hwnd_by_var("$LV").unwrap();
    form.listview_add_row("$LV", &["A".to_owned()]);
    form.listview_set_row_color("$LV", 0, 0x00AA_0000);
    assert_eq!(inspect::colored_listview_count(), 1);
    assert_ne!(unsafe { DestroyWindow(lv_hwnd) }, 0);
    assert_eq!(
        inspect::colored_listview_count(),
        0,
        "ListView subclass WM_NCDESTROY cleanup"
    );
    assert_ne!(
        unsafe { IsWindow(form.hwnd) },
        0,
        "the form survives destroying one child"
    );
    drop(form);
    assert_eq!(inspect::colored_listview_count(), 0);
}

// ---------------------------------------------------------------------------
// 4. Topmost helper (WinSetOnTop approximation)
// ---------------------------------------------------------------------------

#[test]
fn topmost_helper_toggles_ws_ex_topmost() {
    let label = control("I0001", Kind::Label, "$L", -1, Rect::new(10, 10, 100, 20));
    let form = create_form(vec![label]);
    assert!(!form.is_topmost());
    assert_eq!(exstyle_of(form.hwnd) & WS_EX_TOPMOST, 0);

    let mut before: RECT = unsafe { std::mem::zeroed() };
    unsafe {
        GetWindowRect(form.hwnd, &mut before);
    }
    let style_before = style_of(form.hwnd);

    // Works immediately on a hidden form (SWP_NOOWNERZORDER makes
    // WS_EX_TOPMOST stick even before the window is first shown).
    form.set_topmost(true);
    assert!(form.is_topmost());
    assert_ne!(exstyle_of(form.hwnd) & WS_EX_TOPMOST, 0);
    // Idempotent.
    form.set_topmost(true);
    assert!(form.is_topmost());
    // No move, resize or window-style side effects.
    let mut after: RECT = unsafe { std::mem::zeroed() };
    unsafe {
        GetWindowRect(form.hwnd, &mut after);
    }
    assert_eq!(
        (before.left, before.top, before.right, before.bottom),
        (after.left, after.top, after.right, after.bottom),
        "set_topmost does not move or resize the window"
    );
    assert_eq!(style_of(form.hwnd), style_before);

    form.set_topmost(false);
    assert!(!form.is_topmost());
    assert_eq!(exstyle_of(form.hwnd) & WS_EX_TOPMOST, 0);
    form.set_topmost(true);
    assert!(form.is_topmost());
    // Still topmost after showing.
    form.show();
    assert!(form.is_topmost());
    assert_ne!(exstyle_of(form.hwnd) & WS_EX_TOPMOST, 0);
    form.set_topmost(false);
    assert!(!form.is_topmost());
    drop(form);
}

/// Measured with `GUICtrlCreateListViewItem` of the original's AutoIt.
#[test]
fn a_new_row_widens_the_columns_after_the_first() {
    let rect = Rect::new(10, 10, 300, 180);
    let mut list = control("I0001", Kind::ListView, "$LV", -1, rect);
    list.text_en = "Name|Region|Kind";
    let form = create_form(vec![list]);
    for column in 0..3 {
        form.listview_set_column_width("$LV", column, 100);
    }
    let long = "A text that is much wider than the column of the list";
    form.listview_add_row("$LV", &[long, long, "Item"].map(str::to_owned));
    let list = form.hwnd_by_var("$LV").unwrap();
    let widths = [0, 1, 2].map(|column| unsafe {
        SendMessageW(list, 0x101D /* LVM_GETCOLUMNWIDTH */, column, 0)
    });
    assert_eq!(widths, [100, 150, 100]);
}
