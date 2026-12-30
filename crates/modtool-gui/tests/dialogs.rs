//! Native Win32 tests for the five common helper dialogs
//! (`GET2VAL`, `YESNO`, `GETUSERVALUES`, `GETUSERVALUE`, `GETUSERGUID`).
//!
//! Every dialog is created as real Win32 windows through the public
//! `dialogs::*` API; geometry, texts, styles, fonts and tooltips are asserted
//! against the recovered AutoIt source (`AssetEditor.decoded.au3` 54408–54441,
//! 55523–55645, 55786–55844, 55898–55943, 70586–70668) and the dialogs are
//! driven with synthetic `UiEvent`s and, for the blocking helpers, with real
//! posted window messages from a helper thread.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use modtool_gui::dialogs::{
    Get2Val, Get2ValOptions, GetUserGuid, GetUserGuidOptions, GetUserValue, GetUserValueOptions,
    GetUserValueResult, GetUserValues, GetUserValuesOptions, INVALID_MESSAGE_MS, LEGACY_GUID_BASE,
    MIN_USERVALUE_WIDTH, YesNo, YesNoOptions, YesNoResult, format_user_values, get_user_guid,
    get_user_value, get_user_values, get2val, last_user_input, set_last_user_input, set_used_guids,
    strings_size_height, used_guids, yes_no,
};
use modtool_gui::form::{Kind, Lang, WindowSpec};
use modtool_gui::native::{CreateOptions, NativeForm, UiEvent, inspect, offscreen_ui_enabled};
use modtool_gui::resources::Resources;
use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::MapWindowPoints;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetFocus, IsWindowEnabled};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRectEx, EnumChildWindows, EnumWindows, GW_OWNER, GWL_EXSTYLE, GWL_STYLE,
    GetClassNameW, GetClientRect, GetDlgCtrlID, GetLayeredWindowAttributes, GetSystemMetrics,
    GetWindow, GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW, IsWindow,
    IsWindowVisible, LWA_COLORKEY, PostMessageW, SendMessageW, WM_CHAR, WM_CLOSE, WM_GETTEXT,
    WM_KEYDOWN, WM_SETTEXT,
};

const BOOKMAN: &str = "Bookman Old Style";
const WS_POPUP: u32 = 0x8000_0000;
const WS_SIZEBOX: u32 = 0x0004_0000;
const WS_EX_LAYERED: u32 = 0x0008_0000;
const WS_TABSTOP: u32 = 0x0001_0000;
const WS_EX_PARENTDRAG: u32 = 0x0010_0000;
const DRAG_BACKCOLOR: i32 = 14_340_007;
const YELLOW: i32 = 15_843_084;
const GREEN: i32 = 10_547_360;
const RED: i32 = 15_769_760;

fn resources() -> Resources {
    Resources::discover(None, None, None, None, None)
}

/// Real visible parent window (owned dialogs are positioned/disabled relative
/// to it).
fn make_parent(title: &'static str) -> NativeForm {
    let window = WindowSpec {
        title,
        width: 400,
        height: 300,
        style: WS_POPUP,
        exstyle: 0,
        color_key: 0,
        background: DRAG_BACKCOLOR as u32,
        function: "DIALOG_TEST_PARENT",
        source_line: 0,
    };
    NativeForm::create(
        &window,
        &[],
        &[],
        &resources(),
        Lang::English,
        CreateOptions {
            position: Some((40, 40)),
            owner: None,
            manual_guid: false,
            hidden: false,
            initial_text: &[],
            owner_offset: None,
        },
    )
    .expect("parent window is created")
}

fn window_rect(hwnd: HWND) -> (i32, i32, i32, i32) {
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    unsafe { GetWindowRect(hwnd, &mut rect) };
    (
        rect.left,
        rect.top,
        rect.right - rect.left,
        rect.bottom - rect.top,
    )
}

/// `(x, y, w, h)` of `child` relative to the client area of `dialog`.
fn client_rect(dialog: HWND, child: HWND) -> (i32, i32, i32, i32) {
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    unsafe { GetWindowRect(child, &mut rect) };
    let mut points = [
        POINT {
            x: rect.left,
            y: rect.top,
        },
        POINT {
            x: rect.right,
            y: rect.bottom,
        },
    ];
    unsafe {
        MapWindowPoints(std::ptr::null_mut(), dialog, points.as_mut_ptr(), 2);
    }
    (
        points[0].x,
        points[0].y,
        points[1].x - points[0].x,
        points[1].y - points[0].y,
    )
}

fn style_of(hwnd: HWND) -> u32 {
    unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 }
}

fn exstyle_of(hwnd: HWND) -> u32 {
    unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 }
}

fn window_text(hwnd: HWND) -> String {
    let len = unsafe { GetWindowTextLengthW(hwnd) };
    let mut buffer = vec![0u16; len.max(0) as usize + 1];
    let copied = unsafe { GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..copied.max(0) as usize])
}

/// Cross-thread-safe text read used by the blocking-loop helper thread.
fn control_text(hwnd: HWND) -> String {
    let mut buffer = [0u16; 512];
    let len = unsafe { SendMessageW(hwnd, WM_GETTEXT, buffer.len(), buffer.as_mut_ptr() as isize) };
    String::from_utf16_lossy(&buffer[..len.max(0) as usize])
}

fn set_control_text(hwnd: HWND, text: &str) {
    let units: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        SendMessageW(hwnd, WM_SETTEXT, 0, units.as_ptr() as isize);
    }
}

fn child_rects(form: &NativeForm) -> BTreeMap<&'static str, (i32, i32, i32, i32)> {
    form.specs
        .iter()
        .filter_map(|spec| {
            let hwnd = form.hwnd_by_instance(spec.instance)?;
            Some((spec.instance, client_rect(form.hwnd, hwnd)))
        })
        .collect()
}

/// Every child control of a dialog, bucketed by Win32 class name.
fn class_counts(form: &NativeForm) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for child in inspect::children(form.hwnd) {
        *counts.entry(child.class).or_insert(0) += 1;
    }
    counts
}

fn assert_state(form: &NativeForm) {
    assert!(form.is_visible(), "dialog window is visible");
}

fn layered_key(hwnd: HWND) -> Option<(u32, u32)> {
    let mut key: u32 = 0;
    let mut alpha: u8 = 0;
    let mut flags: u32 = 0;
    let ok = unsafe { GetLayeredWindowAttributes(hwnd, &mut key, &mut alpha, &mut flags) };
    (ok != 0).then_some((key, flags))
}

fn combo_item(hwnd: HWND, index: usize) -> String {
    let mut buffer = [0u16; 256];
    let len = unsafe {
        SendMessageW(
            hwnd,
            0x0148, /* CB_GETLBTEXT */
            index,
            buffer.as_mut_ptr() as isize,
        )
    };
    String::from_utf16_lossy(&buffer[..len.max(0) as usize])
}

fn combo_count(hwnd: HWND) -> isize {
    unsafe {
        SendMessageW(hwnd, 0x0146 /* CB_GETCOUNT */, 0, 0)
    }
}

// ===========================================================================
// GET2VAL (54408–54441)
// ===========================================================================

#[test]
fn get2val_defaults_geometry_fonts_and_accept() {
    let resources = resources();
    let parent = make_parent("dialogs-get2val");
    let mut dialog = Get2Val::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &Get2ValOptions::default(),
    )
    .expect("GET2VAL window is created");
    assert_state(&dialog.form);
    let form = &dialog.form;

    // Initial texts: $VAL1/$VAL2 default to the numbers 3, 3 (54408).
    assert_eq!(form.text("$IMODELWIDTH"), "3");
    assert_eq!(form.text("$IMODELHEIGHT"), "3");
    assert!(
        form.is_enabled_var("$BTOK"),
        "OK starts enabled (no validation)"
    );

    // Window: 220x200 layered popup at $G_GUI_X + (1600-220)/2,
    // $G_GUI_Y + (692-200)/2 = owner + (690, 246) (54409–54411).
    let (px, py, _, _) = window_rect(parent.hwnd);
    let (dx, dy, dw, dh) = window_rect(form.hwnd);
    assert_eq!((dx - px, dy - py), (690, 246));
    assert_eq!((dw, dh), (220, 200));
    assert_eq!(style_of(form.hwnd) & WS_POPUP, WS_POPUP);
    assert_ne!(exstyle_of(form.hwnd) & WS_EX_LAYERED, 0);

    // 16 controls: 8 chrome pics + 5 labels (Static = 13), 2 edits, 1 button.
    let counts = class_counts(form);
    assert_eq!(counts.get("Static").copied(), Some(13));
    assert_eq!(counts.get("Edit").copied(), Some(2));
    assert_eq!(counts.get("Button").copied(), Some(1));
    assert_eq!(inspect::children(form.hwnd).len(), 16);

    // Exact geometry in AutoIt creation order (CREATEWINDOW 67712–67720,
    // GET2VAL 54413–54426).
    let rects = child_rects(form);
    for (instance, expected) in [
        ("G2V-01", (0, 0, 220, 40)),   // top_clear.bmp
        ("G2V-02", (0, 40, 4, 160)),   // back_w.bmp
        ("G2V-03", (216, 40, 4, 160)), // back_e.bmp
        ("G2V-04", (0, 196, 220, 4)),  // back_s.bmp
        ("G2V-05", (0, 184, 16, 16)),  // back_sw.bmp
        ("G2V-06", (204, 184, 16, 16)),
        ("G2V-07", (0, 0, 16, 16)),
        ("G2V-08", (204, 0, 16, 16)),
        ("G2V-09", (16, 4, 112, 36)), // Model 16, 4, $GUIW-108, 36
        ("G2V-10", (16, 48, 186, 24)),
        ("G2V-11", (16, 72, 186, 24)),
        ("G2V-12", (16, 100, 60, 21)),  // Width
        ("G2V-13", (16, 118, 60, 21)),  // $IMODELWIDTH
        ("G2V-14", (126, 100, 60, 21)), // Height
        ("G2V-15", (126, 118, 60, 21)), // $IMODELHEIGHT
        ("G2V-16", (72, 160, 80, 24)),  // $BTOK: $GUIW/2-38, $GUIH-40
    ] {
        assert_eq!(rects.get(instance), Some(&expected), "{instance}");
    }

    // Texts of the labels and button.
    let ctl = |instance: &str| form.hwnd_by_instance(instance).unwrap();
    assert_eq!(window_text(ctl("G2V-09")), "Model");
    assert_eq!(window_text(ctl("G2V-10")), "Unknown model size");
    assert_eq!(window_text(ctl("G2V-11")), "Please enter:");
    assert_eq!(window_text(ctl("G2V-12")), "Width");
    assert_eq!(window_text(ctl("G2V-14")), "Height");
    assert_eq!(window_text(ctl("G2V-16")), "OK");

    // Styles.
    assert_eq!(style_of(ctl("G2V-12")) & 0x3, 0x1, "SS_CENTER");
    assert_ne!(style_of(ctl("G2V-12")) & 0x200, 0, "SS_CENTERIMAGE");
    assert_eq!(style_of(ctl("G2V-13")) & 0x1, 0x1, "$ES_CENTER");
    assert_ne!(style_of(ctl("G2V-13")) & WS_TABSTOP, 0);
    assert_ne!(exstyle_of(ctl("G2V-13")) & 0x200, 0, "WS_EX_CLIENTEDGE");
    assert_eq!(style_of(ctl("G2V-16")) & 0xF, 0x1, "$BS_DEFPUSHBUTTON");
    assert_ne!(style_of(ctl("G2V-16")) & WS_TABSTOP, 0);
    assert_eq!(
        style_of(ctl("G2V-01")) & 0xF00,
        0x300,
        "SS_NOTIFY|SS_BITMAP|SS_CENTERIMAGE pic chrome"
    );
    assert_ne!(
        exstyle_of(ctl("G2V-01")) & WS_EX_PARENTDRAG,
        0,
        "$GUI_WS_EX_PARENTDRAG chrome"
    );

    // Fonts: Bookman Old Style 20 pt heading (-27), 12 pt notice (-16),
    // 10 pt default (-13) (54416–54417).
    let (face, height) = inspect::font_face(ctl("G2V-09")).unwrap();
    assert_eq!((face.as_str(), height), (BOOKMAN, -27));
    let (face, height) = inspect::font_face(ctl("G2V-10")).unwrap();
    assert_eq!((face.as_str(), height), (BOOKMAN, -16));
    let (face, height) = inspect::font_face(ctl("G2V-13")).unwrap();
    assert_eq!((face.as_str(), height), (BOOKMAN, -13));
    let (face, height) = inspect::font_face(ctl("G2V-16")).unwrap();
    assert_eq!((face.as_str(), height), (BOOKMAN, -13));

    // Specs: colours and tooltips (`_GUICTRLCREATELABELTIP`/`BUTTONTIP`).
    let spec = |instance: &str| {
        form.specs
            .iter()
            .find(|candidate| candidate.instance == instance)
            .unwrap()
    };
    assert_eq!((spec("G2V-09").fg, spec("G2V-09").bg), (YELLOW, -2));
    assert_eq!(spec("G2V-09").tooltip_en, "", "plain GUICtrlCreateLabel");
    assert_eq!((spec("G2V-10").fg, spec("G2V-10").bg), (128, -3));
    assert_eq!(spec("G2V-10").tooltip_en, "Unknown model size");
    assert_eq!(spec("G2V-10").tooltip_de, "Unbekannte Größe");
    assert_eq!(spec("G2V-12").tooltip_en, "Width");
    assert_eq!(spec("G2V-16").tooltip_en, "OK");

    // Accept through Enter with edited raw text (no numeric validation: the
    // source returns GUICtrlRead verbatim, 54434–54438).
    form.set_text("$IMODELWIDTH", "6");
    form.set_text("$IMODELHEIGHT", "4");
    let hwnd = form.hwnd as isize;
    assert!(dialog.handle_event(UiEvent::Key {
        vk: 0x0D,
        ctrl: false,
        window: hwnd,
    }));
    assert!(dialog.done && dialog.accepted);
    assert_eq!(dialog.result, Some(("6".to_owned(), "4".to_owned())));

    // OK button click (BN_CLICKED = 0) on a fresh dialog with custom defaults;
    // non-numeric text is returned as-is.
    let mut custom = Get2Val::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &Get2ValOptions {
            val1: "10",
            val2: "abc",
        },
    )
    .unwrap();
    assert_eq!(custom.form.text("$IMODELWIDTH"), "10");
    assert_eq!(custom.form.text("$IMODELHEIGHT"), "abc");
    let hwnd = custom.form.hwnd as isize;
    let ok_id = custom.form.control_id_for_var("$BTOK").unwrap();
    // Wrong window / non-click notifications are ignored.
    assert!(!custom.handle_event(UiEvent::Command {
        window: 0,
        id: ok_id,
        code: 0,
    }));
    assert!(!custom.handle_event(UiEvent::Command {
        window: hwnd,
        id: ok_id,
        code: 6, // BN_SETFOCUS
    }));
    let edit_id = custom.form.control_id_for_var("$IMODELWIDTH").unwrap();
    assert!(!custom.handle_event(UiEvent::Command {
        window: hwnd,
        id: edit_id,
        code: 0x0300, // EN_CHANGE
    }));
    assert!(custom.handle_event(UiEvent::Command {
        window: hwnd,
        id: ok_id,
        code: 0,
    }));
    assert_eq!(custom.result, Some(("10".to_owned(), "abc".to_owned())));

    // Escape cancels (added; the source only ends on OK).
    let mut escaped = Get2Val::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &Get2ValOptions::default(),
    )
    .unwrap();
    let hwnd = escaped.form.hwnd as isize;
    assert!(escaped.handle_event(UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window: hwnd,
    }));
    assert!(escaped.done && !escaped.accepted);
    assert_eq!(escaped.result, None);

    // Window close cancels (fixed: the source loop would spin).
    let mut closed = Get2Val::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &Get2ValOptions::default(),
    )
    .unwrap();
    let hwnd = closed.form.hwnd as isize;
    assert!(closed.handle_event(UiEvent::Close { window: hwnd }));
    assert!(closed.done && !closed.accepted && closed.result.is_none());

    // German captions from the original translation table.
    let german = Get2Val::open(
        parent.hwnd,
        Lang::German,
        &resources,
        &Get2ValOptions::default(),
    )
    .unwrap();
    assert_eq!(german.form.text("$IMODELWIDTH"), "3");
    let text_of = |instance: &str| window_text(german.form.hwnd_by_instance(instance).unwrap());
    assert_eq!(text_of("G2V-09"), "Modell");
    assert_eq!(text_of("G2V-10"), "Unbekannte Größe");
    assert_eq!(text_of("G2V-11"), "Bitte eingeben:");
    assert_eq!(text_of("G2V-12"), "Breite");
    assert_eq!(text_of("G2V-14"), "Höhe");
    assert_eq!(text_of("G2V-16"), "OK");
    drop(german);
    drop(closed);
    drop(escaped);
    drop(custom);
    drop(dialog);
}

// ===========================================================================
// YESNO (55523–55645)
// ===========================================================================

#[test]
fn yesno_header_layout_geometry_and_fonts() {
    let resources = resources();
    let parent = make_parent("dialogs-yesno");
    let text = "Unsaved changes. Close anyway?";
    let options = YesNoOptions {
        header: "Warning",
        text,
        ..Default::default()
    };
    let dialog = YesNo::open(parent.hwnd, Lang::English, &resources, &options).unwrap();
    assert_state(&dialog.form);
    let form = &dialog.form;

    // Height from _STRINGSIZE: box_h + 80 + 60 with the 12 pt font (text is
    // 30 characters >= 24; $FONT_WEIGHT 200 is only used for measuring).
    let box_h = strings_size_height(text, 12.0, 200, BOOKMAN, 384);
    assert!(box_h > 0);
    let full_h = box_h + 140;
    let (px, py, _, _) = window_rect(parent.hwnd);
    let (dx, dy, dw, dh) = window_rect(form.hwnd);
    assert_eq!((dw, dh), (400, full_h));
    assert_eq!(
        (dx - px, dy - py),
        (600, (692 - full_h) / 2),
        "x = (1600-400)/2, y = (692-GUIH)/2"
    );
    assert_eq!(style_of(form.hwnd) & WS_POPUP, WS_POPUP);
    assert_ne!(exstyle_of(form.hwnd) & WS_EX_LAYERED, 0);

    // 13 controls: 8 chrome pics (CREATEWINDOW) + header + text label +
    // Yes + No + hidden Cancel.
    let counts = class_counts(form);
    assert_eq!(counts.get("Static").copied(), Some(10));
    assert_eq!(counts.get("Button").copied(), Some(3));
    assert_eq!(inspect::children(form.hwnd).len(), 13);

    let rects = child_rects(form);
    for (instance, expected) in [
        ("YN-01", (0, 0, 400, 40)),           // top_clear.bmp
        ("YN-02", (0, 40, 4, full_h - 40)),   // back_w.bmp
        ("YN-03", (396, 40, 4, full_h - 40)), // back_e.bmp
        ("YN-04", (0, full_h - 4, 400, 4)),   // back_s.bmp
        ("YN-05", (0, full_h - 16, 16, 16)),  // back_sw.bmp
        ("YN-06", (384, full_h - 16, 16, 16)),
        ("YN-07", (0, 0, 16, 16)),
        ("YN-08", (384, 0, 16, 16)),
        ("YN-HDR", (16, 4, 384, 36)),          // 55561
        ("YN-TXT", (8, 56, 384, box_h)),       // 55567
        ("YN-09", (80, full_h - 40, 80, 24)),  // $_YES, mode 1
        ("YN-10", (240, full_h - 40, 80, 24)), // $_NO
        ("YN-11", (160, full_h - 40, 80, 24)), // $_CANCEL (hidden)
    ] {
        assert_eq!(rects.get(instance), Some(&expected), "{instance}");
    }

    let ctl = |instance: &str| form.hwnd_by_instance(instance).unwrap();
    assert_eq!(window_text(ctl("YN-HDR")), "Warning");
    assert_eq!(window_text(ctl("YN-TXT")), text);
    assert_eq!(window_text(ctl("YN-09")), "Yes");
    assert_eq!(window_text(ctl("YN-10")), "No");
    assert_eq!(window_text(ctl("YN-11")), "Cancel");
    assert_eq!(form.text("$_YES"), "Yes");
    assert_eq!(form.text("$_NO"), "No");
    assert_eq!(form.text("$_CANCEL"), "Cancel");
    assert!(form.is_enabled_var("$_YES") && form.is_enabled_var("$_NO"));
    assert!(!form.is_visible_var("$_CANCEL"), "mode 1 hides Cancel");
    assert!(form.is_visible_var("$_YES") && form.is_visible_var("$_NO"));

    // Text label: centred, black on transparent, 12 pt Bookman, drag exstyle.
    assert_eq!(style_of(ctl("YN-TXT")) & 0x3, 0x1, "$SS_CENTER");
    assert_ne!(style_of(ctl("YN-TXT")) & 0x100, 0, "SS_NOTIFY");
    assert_ne!(exstyle_of(ctl("YN-TXT")) & WS_EX_PARENTDRAG, 0);
    let (face, height) = inspect::font_face(ctl("YN-TXT")).unwrap();
    assert_eq!((face.as_str(), height), (BOOKMAN, -16), "12 pt");
    // Header label: 20 pt semi-bold Bookman (yellow, transparent).
    let (face, height) = inspect::font_face(ctl("YN-HDR")).unwrap();
    assert_eq!((face.as_str(), height), (BOOKMAN, -27), "20 pt");
    // Yes/No: 11 pt bold Bookman; hidden Cancel keeps the default 8.5 pt font.
    let (face, height) = inspect::font_face(ctl("YN-09")).unwrap();
    assert_eq!((face.as_str(), height), (BOOKMAN, -15), "11 pt");
    let (_face, height) = inspect::font_face(ctl("YN-11")).unwrap();
    assert_eq!(height, -11, "8.5 pt default for the hidden mode-1 Cancel");

    // Fixed BS_BITMAP defect: plain push buttons with visible captions.
    for instance in ["YN-09", "YN-10", "YN-11"] {
        assert_eq!(style_of(ctl(instance)) & 0xF, 0, "BS_PUSHBUTTON {instance}");
    }

    // Spec-level colours / fonts / tooltips (drive the native painting).
    let spec = |var: &str| {
        form.specs
            .iter()
            .find(|candidate| candidate.var == var)
            .unwrap()
    };
    let header = form
        .specs
        .iter()
        .find(|candidate| candidate.instance == "YN-HDR")
        .unwrap();
    assert_eq!((header.fg, header.bg), (YELLOW, -2));
    assert_eq!((header.font.pt, header.font.weight), (20.0, 600));
    let text_spec = form
        .specs
        .iter()
        .find(|candidate| candidate.instance == "YN-TXT")
        .unwrap();
    assert_eq!((text_spec.fg, text_spec.bg), (0, -2));
    assert_eq!((text_spec.font.pt, text_spec.font.weight), (12.0, 400));
    assert_eq!(text_spec.tooltip_en, "", "direct GUICtrlCreateLabel");
    assert_eq!((spec("$_YES").bg, spec("$_YES").fg), (GREEN, -1));
    assert_eq!((spec("$_NO").bg, spec("$_NO").fg), (RED, -1));
    assert_eq!(
        (spec("$_YES").font.pt, spec("$_YES").font.weight),
        (11.0, 700)
    );
    assert_eq!(spec("$_YES").tooltip_en, "Yes");
    assert_eq!(spec("$_YES").tooltip_de, "Ja");
    assert_eq!(spec("$_NO").tooltip_en, "No");
    assert_eq!(spec("$_NO").tooltip_de, "Nein");
    assert_eq!(spec("$_CANCEL").tooltip_en, "Cancel");
    assert_eq!(spec("$_CANCEL").tooltip_de, "Abbruch");
    assert_eq!((spec("$_CANCEL").bg, spec("$_CANCEL").visible), (-3, false));
    assert_eq!(
        (spec("$_CANCEL").font.pt, spec("$_CANCEL").font.face),
        (8.5, "MS Shell Dlg")
    );
    assert!(!dialog.done);
}

#[test]
fn yesno_modes_buttons_and_keyboard() {
    let resources = resources();
    let parent = make_parent("dialogs-yesno-events");
    let open = |lang: Lang, options: YesNoOptions<'_>| {
        YesNo::open(parent.hwnd, lang, &resources, &options).expect("YESNO window")
    };
    let base = || YesNoOptions {
        text: "Are you sure?",
        ..Default::default()
    };

    // Mode 1 (default): Y / Enter / J -> Yes (1), N -> No (2),
    // Esc / right-click / close -> Cancel (0) (55600–55638).
    for vk in [0x59u32, 0x0D, 0x4A] {
        let mut dialog = open(Lang::English, base());
        let hwnd = dialog.form.hwnd as isize;
        assert!(dialog.handle_event(UiEvent::Key {
            vk,
            ctrl: false,
            window: hwnd,
        }));
        assert_eq!(dialog.result, YesNoResult::Yes, "vk {vk:#x}");
        assert!(dialog.done && dialog.result.is_yes());
        assert_eq!(dialog.result.as_i32(), 1);
    }
    let mut dialog = open(Lang::English, base());
    let hwnd = dialog.form.hwnd as isize;
    assert!(dialog.handle_event(UiEvent::Key {
        vk: 0x4E,
        ctrl: false,
        window: hwnd,
    }));
    assert_eq!(dialog.result, YesNoResult::No);
    assert_eq!(dialog.result.as_i32(), 2);
    assert!(dialog.result.is_no());

    let mut dialog = open(Lang::English, base());
    let hwnd = dialog.form.hwnd as isize;
    assert!(dialog.handle_event(UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window: hwnd,
    }));
    assert_eq!(dialog.result, YesNoResult::Cancel);
    assert_eq!(dialog.result.as_i32(), 0);

    let mut dialog = open(Lang::English, base());
    let hwnd = dialog.form.hwnd as isize;
    assert!(dialog.handle_event(UiEvent::ContextMenu {
        window: hwnd,
        target: hwnd,
    }));
    assert_eq!(dialog.result, YesNoResult::Cancel, "$GUI_EVENT_SECONDARYUP");

    let mut dialog = open(Lang::English, base());
    let hwnd = dialog.form.hwnd as isize;
    assert!(dialog.handle_event(UiEvent::Close { window: hwnd }));
    assert_eq!(dialog.result, YesNoResult::Cancel);

    // Button clicks (mode 1): $_YES, $_NO; the hidden $_CANCEL is not
    // clickable by the user but its control id still maps to Cancel.
    let mut dialog = open(Lang::English, base());
    let hwnd = dialog.form.hwnd as isize;
    let yes_id = dialog.form.control_id_for_var("$_YES").unwrap();
    let no_id = dialog.form.control_id_for_var("$_NO").unwrap();
    let cancel_id = dialog.form.control_id_for_var("$_CANCEL").unwrap();
    assert!(!dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: no_id,
        code: 6, // BN_SETFOCUS is not a click
    }));
    assert!(!dialog.done);
    assert!(dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: no_id,
        code: 0,
    }));
    assert_eq!(dialog.result, YesNoResult::No);
    let mut dialog = open(Lang::English, base());
    let hwnd = dialog.form.hwnd as isize;
    assert!(dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: yes_id,
        code: 0,
    }));
    assert_eq!(dialog.result, YesNoResult::Yes);
    let mut dialog = open(Lang::English, base());
    let hwnd = dialog.form.hwnd as isize;
    assert!(dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: cancel_id,
        code: 0,
    }));
    assert_eq!(dialog.result, YesNoResult::Cancel);

    // Unknown keys (e.g. 'Z') do not finish the dialog.
    let mut dialog = open(Lang::English, base());
    let hwnd = dialog.form.hwnd as isize;
    assert!(!dialog.handle_event(UiEvent::Key {
        vk: 0x5A,
        ctrl: false,
        window: hwnd,
    }));
    assert!(!dialog.done);

    // Mode 0: Yes/No/Cancel visible at x = 40, 160, 280; Cancel is 11 pt
    // bold Bookman with yellow background (55571–55581).
    let mut dialog = open(Lang::English, YesNoOptions { mode: 0, ..base() });
    let form = &dialog.form;
    let full_h = window_rect(form.hwnd).3;
    let rects = child_rects(form);
    assert_eq!(rects.get("YN-09"), Some(&(40, full_h - 40, 80, 24)));
    assert_eq!(rects.get("YN-10"), Some(&(160, full_h - 40, 80, 24)));
    assert_eq!(rects.get("YN-11"), Some(&(280, full_h - 40, 80, 24)));
    assert!(form.is_visible_var("$_CANCEL"), "mode 0 shows Cancel");
    assert_eq!(form.text("$_CANCEL"), "Cancel");
    let cancel_hwnd = form.hwnd_by_var("$_CANCEL").unwrap();
    let (face, height) = inspect::font_face(cancel_hwnd).unwrap();
    assert_eq!((face.as_str(), height), (BOOKMAN, -15));
    let cancel_spec = form.specs.iter().find(|s| s.var == "$_CANCEL").unwrap();
    assert_eq!(
        (cancel_spec.bg, cancel_spec.font.pt, cancel_spec.font.weight),
        (YELLOW, 11.0, 700)
    );
    let hwnd = dialog.form.hwnd as isize;
    let cancel_id = dialog.form.control_id_for_var("$_CANCEL").unwrap();
    assert!(dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: cancel_id,
        code: 0,
    }));
    assert_eq!(dialog.result, YesNoResult::Cancel);

    // Mode != 0 (e.g. 2, used for notices) behaves like mode 1: Yes/No
    // visible, Cancel hidden at x = 160.
    let dialog = open(Lang::English, YesNoOptions { mode: 2, ..base() });
    let form = &dialog.form;
    let full_h = window_rect(form.hwnd).3;
    let rects = child_rects(form);
    assert_eq!(rects.get("YN-09"), Some(&(80, full_h - 40, 80, 24)));
    assert_eq!(rects.get("YN-10"), Some(&(240, full_h - 40, 80, 24)));
    assert_eq!(rects.get("YN-11"), Some(&(160, full_h - 40, 80, 24)));
    assert!(!form.is_visible_var("$_CANCEL"));

    // $FMT is accepted for signature parity but ignored by the source
    // (`BitOR($SS_CENTER, 0)` at 55567).
    let dialog = open(Lang::English, YesNoOptions { fmt: 0, ..base() });
    let text_hwnd = dialog.form.hwnd_by_instance("YN-TXT").unwrap();
    assert_eq!(style_of(text_hwnd) & 0x3, 0x1, "label stays centred");
}

#[test]
fn yesno_empty_header_default_text_and_timed_close() {
    let resources = resources();
    let parent = make_parent("dialogs-yesno-headerless");
    let open = |options: YesNoOptions<'_>, lang: Lang| {
        YesNo::open(parent.hwnd, lang, &resources, &options).expect("YESNO window")
    };

    // Empty header + short text: CREATEFRAME chrome (4 pics), no header label,
    // 18 pt font ($TLEN = 3 < 24), DY = 20, height = full_h - 40 but the y
    // offset still uses full_h (55544–55549).
    let dialog = open(
        YesNoOptions {
            header: "",
            text: "OK?",
            ..Default::default()
        },
        Lang::English,
    );
    let form = &dialog.form;
    let box_h = strings_size_height("OK?", 18.0, 200, BOOKMAN, 384);
    let full_h = box_h + 140;
    let gui_h = full_h - 40;
    let (px, py, _, _) = window_rect(parent.hwnd);
    let (dx, dy, dw, dh) = window_rect(form.hwnd);
    assert_eq!((dw, dh), (400, gui_h));
    assert_eq!((dx - px, dy - py), (600, (692 - full_h) / 2));
    assert_eq!(
        inspect::children(form.hwnd).len(),
        8,
        "4 chrome + label + Yes + No + hidden Cancel"
    );
    let rects = child_rects(form);
    assert_eq!(rects.get("YN-01"), Some(&(0, 0, 400, 4)));
    assert_eq!(rects.get("YN-02"), Some(&(0, 0, 4, gui_h)));
    assert_eq!(rects.get("YN-03"), Some(&(396, 0, 4, gui_h)));
    assert_eq!(rects.get("YN-04"), Some(&(0, gui_h - 4, 400, 4)));
    assert_eq!(rects.get("YN-TXT"), Some(&(8, 20, 384, box_h)));
    assert!(form.hwnd_by_instance("YN-HDR").is_none());
    let (face, height) = inspect::font_face(form.hwnd_by_var("$_YES").unwrap()).unwrap();
    assert_eq!(face, BOOKMAN);
    assert_eq!(height, -15, "11 pt buttons");
    let (face, height) = inspect::font_face(form.hwnd_by_instance("YN-TXT").unwrap()).unwrap();
    assert_eq!((face.as_str(), height), (BOOKMAN, -24), "18 pt short text");
    assert_eq!(form.text("$_YES"), "Yes");
    assert_eq!(form.text("$_NO"), "No");

    // Empty text: default literal "This is a question" (not translated),
    // $TLEN was 0 so the 18 pt font applies (55535–55540).
    let dialog = open(
        YesNoOptions {
            header: "",
            text: "",
            ..Default::default()
        },
        Lang::English,
    );
    assert_eq!(dialog.form.text("$_YES"), "Yes");
    let text_hwnd = dialog.form.hwnd_by_instance("YN-TXT").unwrap();
    assert_eq!(window_text(text_hwnd), "This is a question");
    let (_, height) = inspect::font_face(text_hwnd).unwrap();
    assert_eq!(height, -24, "default text uses 18 pt");
    let box_h = strings_size_height("This is a question", 18.0, 200, BOOKMAN, 384);
    assert_eq!(window_rect(dialog.form.hwnd).3, box_h + 100);

    // Header present + empty text: same default text, header layout.
    let dialog = open(
        YesNoOptions {
            header: "Info",
            text: "",
            ..Default::default()
        },
        Lang::English,
    );
    let text_hwnd = dialog.form.hwnd_by_instance("YN-TXT").unwrap();
    assert_eq!(window_text(text_hwnd), "This is a question");
    let box_h = strings_size_height("This is a question", 18.0, 200, BOOKMAN, 384);
    assert_eq!(window_rect(dialog.form.hwnd).3, box_h + 140);
    assert_eq!(
        window_text(dialog.form.hwnd_by_instance("YN-HDR").unwrap()),
        "Info"
    );

    // $CLOSE > 0: no buttons, input ignored, auto-close after $CLOSE ms with
    // $RET = 0 (55596–55598, 55640).
    let mut dialog = open(
        YesNoOptions {
            header: "",
            text: "Auto close",
            close: 5000,
            ..Default::default()
        },
        Lang::English,
    );
    assert_eq!(dialog.close_ms, 5000);
    assert_eq!(
        inspect::children(dialog.form.hwnd).len(),
        5,
        "4 chrome + label, no buttons"
    );
    assert!(dialog.form.hwnd_by_var("$_YES").is_none());
    assert!(dialog.form.hwnd_by_var("$_CANCEL").is_none());
    let hwnd = dialog.form.hwnd as isize;
    assert!(!dialog.handle_event(UiEvent::Key {
        vk: 0x59,
        ctrl: false,
        window: hwnd,
    }));
    assert!(!dialog.done, "'Y' is ignored during $CLOSE display");
    assert!(!dialog.done && dialog.result == YesNoResult::Cancel);
    let opened = dialog.opened_at;
    assert!(!dialog.tick_at(opened));
    assert!(!dialog.done);
    assert!(!dialog.tick_at(opened + Duration::from_millis(4999)));
    assert!(!dialog.done);
    assert!(dialog.tick_at(opened + Duration::from_millis(5000)));
    assert!(dialog.done);
    assert_eq!(dialog.result, YesNoResult::Cancel);
    // Finished dialogs stay finished.
    assert!(dialog.handle_event(UiEvent::Key {
        vk: 0x59,
        ctrl: false,
        window: hwnd,
    }));
    assert_eq!(dialog.result, YesNoResult::Cancel);
}

#[test]
fn yesno_multiline_and_wrapped_text_height_follows_stringsize() {
    // `_STRINGSIZE` height = line_count * line_height + 4 (37319–37321).
    let single = strings_size_height("Hi", 12.0, 200, BOOKMAN, 384);
    let two_lines = strings_size_height("Hi\nHi", 12.0, 200, BOOKMAN, 384);
    assert!(single > 4 && two_lines > single, "two lines are taller");
    assert_eq!(
        strings_size_height("Hi\r\nHi", 12.0, 200, BOOKMAN, 384),
        two_lines,
        "lone LF and CRLF normalise to the same lines"
    );
    // A 200-character sentence wraps at spaces into several lines.
    let long = "The quick brown fox jumps over the lazy dog and keeps on running through the forest \
                until it reaches the river bank where it finally stops for a rest and looks back.";
    assert!(long.chars().count() > 120);
    let wrapped = strings_size_height(long, 12.0, 200, BOOKMAN, 384);
    assert!(
        wrapped > two_lines,
        "wrapped text needs more than two lines ({wrapped} vs {two_lines})"
    );
    // Fixed defect: an unbroken word wider than the label used to make
    // _STRINGSIZE return a zeroed box (height 4); the port hard-breaks it.
    let long_word = "W".repeat(120);
    let hard_broken = strings_size_height(&long_word, 12.0, 200, BOOKMAN, 384);
    assert!(
        hard_broken > single,
        "hard-broken long word gets a real height ({hard_broken})"
    );

    // The YESNO dialog and its label use that computed height (55541–55543,
    // 55567).
    let resources = resources();
    let parent = make_parent("dialogs-yesno-wrapped");
    let dialog = YesNo::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &YesNoOptions {
            header: "Long notice",
            text: long,
            ..Default::default()
        },
    )
    .unwrap();
    let box_h = strings_size_height(long, 12.0, 200, BOOKMAN, 384);
    assert_eq!(window_rect(dialog.form.hwnd).3, box_h + 140);
    let text_hwnd = dialog.form.hwnd_by_instance("YN-TXT").unwrap();
    let (x, y, w, h) = client_rect(dialog.form.hwnd, text_hwnd);
    assert_eq!((x, y, w, h), (8, 56, 384, box_h));
    let (_, height) = inspect::font_face(text_hwnd).unwrap();
    assert_eq!(height, -16, "12 pt for long text");
}

#[test]
fn yesno_german_button_captions() {
    let resources = resources();
    let parent = make_parent("dialogs-yesno-german");
    let dialog = YesNo::open(
        parent.hwnd,
        Lang::German,
        &resources,
        &YesNoOptions {
            header: "Warnung",
            text: "Sind Sie sicher?",
            mode: 0,
            ..Default::default()
        },
    )
    .unwrap();
    let form = &dialog.form;
    assert_eq!(form.text("$_YES"), "Ja");
    assert_eq!(form.text("$_NO"), "Nein");
    assert_eq!(form.text("$_CANCEL"), "Abbruch");
    // Header/text are inserted verbatim (source uses plain GUICtrlCreateLabel).
    assert_eq!(
        window_text(form.hwnd_by_instance("YN-HDR").unwrap()),
        "Warnung"
    );
    assert_eq!(
        window_text(form.hwnd_by_instance("YN-TXT").unwrap()),
        "Sind Sie sicher?"
    );
    // Short German text (< 24 chars) uses 18 pt.
    let (_, height) = inspect::font_face(form.hwnd_by_instance("YN-TXT").unwrap()).unwrap();
    assert_eq!(height, -24);
    let yes_spec = form.specs.iter().find(|s| s.var == "$_YES").unwrap();
    assert_eq!(yes_spec.tooltip_de, "Ja");
}

// ===========================================================================
// GETUSERVALUES (55786–55844)
// ===========================================================================

#[test]
fn get_user_values_layout_fonts_and_width() {
    let resources = resources();
    let parent = make_parent("dialogs-getuservalues");
    let options = GetUserValuesOptions {
        text: "New Trader Name",
        default_name: "Ye olde Shoppe",
        clean: false,
        width: 300,
        style: -1,
        default_desc: "Description here",
    };
    let dialog = GetUserValues::open(parent.hwnd, Lang::English, &resources, &options).unwrap();
    assert_state(&dialog.form);
    let form = &dialog.form;

    // Window: $WIDTH x 210 at owner + ((1600-W)/2, (692-210)/2) (55794–55796).
    let (px, py, _, _) = window_rect(parent.hwnd);
    let (dx, dy, dw, dh) = window_rect(form.hwnd);
    assert_eq!((dx - px, dy - py), (650, 241));
    assert_eq!((dw, dh), (300, 210));
    assert_eq!(style_of(form.hwnd) & WS_POPUP, WS_POPUP);
    assert_ne!(exstyle_of(form.hwnd) & WS_EX_LAYERED, 0);

    // 10 controls: 4 chrome pics + 2 labels (Static = 6), 2 edits, 2 buttons.
    let counts = class_counts(form);
    assert_eq!(counts.get("Static").copied(), Some(6));
    assert_eq!(counts.get("Edit").copied(), Some(2));
    assert_eq!(counts.get("Button").copied(), Some(2));
    assert_eq!(inspect::children(form.hwnd).len(), 10);

    let rects = child_rects(form);
    for (instance, expected) in [
        ("GUV-01", (0, 0, 300, 4)),     // CREATEFRAME back_s top
        ("GUV-02", (0, 0, 4, 210)),     // back_w
        ("GUV-03", (296, 0, 4, 210)),   // back_e at $WIDTH-4
        ("GUV-04", (0, 206, 300, 4)),   // back_s bottom
        ("GUV-05", (8, 12, 284, 24)),   // $DTEXT
        ("GUV-06", (8, 32, 284, 24)),   // $DUSERINPUT
        ("GUV-07", (8, 70, 284, 24)),   // $DTEXT2
        ("GUV-08", (8, 90, 284, 70)),   // $DUSERINPUT2
        ("GUV-09", (20, 170, 68, 20)),  // $_OK
        ("GUV-10", (212, 170, 68, 20)), // $_NO at $WIDTH-88
    ] {
        assert_eq!(rects.get(instance), Some(&expected), "{instance}");
    }

    assert_eq!(form.text("$DTEXT"), "New Trader Name");
    assert_eq!(form.text("$DUSERINPUT"), "Ye olde Shoppe");
    assert_eq!(form.text("$DTEXT2"), "Description");
    assert_eq!(form.text("$DUSERINPUT2"), "Description here");
    assert_eq!(form.text("$_OK"), "OK");
    assert_eq!(form.text("$_NO"), "Cancel");
    assert!(form.is_enabled_var("$_OK") && form.is_enabled_var("$_NO"));

    let ctl = |instance: &str| form.hwnd_by_instance(instance).unwrap();
    // Name input: default style ($ES_AUTOHSCROLL, no ES_MULTILINE);
    // description input: $ES_MULTILINE is reset for AutoIt Input controls.
    assert_ne!(style_of(ctl("GUV-06")) & 0x80, 0, "ES_AUTOHSCROLL");
    assert_eq!(style_of(ctl("GUV-06")) & 0x4, 0, "single-line input");
    assert_eq!(style_of(ctl("GUV-08")) & 0x4, 0, "$ES_MULTILINE reset");
    assert_ne!(style_of(ctl("GUV-08")) & WS_TABSTOP, 0);
    assert_eq!(style_of(ctl("GUV-05")) & 0x3, 0x1, "SS_CENTER");
    assert_eq!(style_of(ctl("GUV-07")) & 0x3, 0x1, "SS_CENTER");
    assert_eq!(style_of(ctl("GUV-09")) & 0xF, 0x1, "BS_DEFPUSHBUTTON");
    assert_eq!(style_of(ctl("GUV-10")) & 0xF, 0, "BS_PUSHBUTTON");
    assert_ne!(exstyle_of(ctl("GUV-01")) & WS_EX_PARENTDRAG, 0);

    // All controls use the GUISetFont(10, $FW_NORMAL, 0, $G_LVFONT) font.
    for instance in ["GUV-05", "GUV-06", "GUV-07", "GUV-08", "GUV-09", "GUV-10"] {
        let (face, height) = inspect::font_face(ctl(instance)).unwrap();
        assert_eq!((face.as_str(), height), (BOOKMAN, -13), "{instance}");
    }

    // Tooltips from _GUICTRLCREATELABELTIP/_GUICTRLCREATEBUTTONTIP.
    let spec = |var: &str| {
        form.specs
            .iter()
            .find(|candidate| candidate.var == var)
            .unwrap()
    };
    assert_eq!(spec("$DTEXT").tooltip_en, "New Trader Name");
    assert_eq!(spec("$DTEXT2").tooltip_en, "Description");
    assert_eq!(spec("$DTEXT2").tooltip_de, "Beschreibung");
    assert_eq!(spec("$_OK").tooltip_en, "OK");
    assert_eq!(spec("$_NO").tooltip_en, "Cancel");
    assert_eq!(spec("$_NO").tooltip_de, "Abbruch");
    assert_eq!(spec("$DUSERINPUT2").style_value, 4);

    // $WIDTH = 400 scales every width-dependent rectangle (labels/inputs
    // $WIDTH-16, back_e at $WIDTH-4, Cancel at $WIDTH-88).
    let wide = GetUserValues::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserValuesOptions {
            width: 400,
            ..options
        },
    )
    .unwrap();
    let (_, _, dw, dh) = window_rect(wide.form.hwnd);
    assert_eq!((dw, dh), (400, 210));
    let rects = child_rects(&wide.form);
    assert_eq!(rects.get("GUV-01"), Some(&(0, 0, 400, 4)));
    assert_eq!(rects.get("GUV-03"), Some(&(396, 0, 4, 210)));
    assert_eq!(rects.get("GUV-04"), Some(&(0, 206, 400, 4)));
    assert_eq!(rects.get("GUV-05"), Some(&(8, 12, 384, 24)));
    assert_eq!(rects.get("GUV-06"), Some(&(8, 32, 384, 24)));
    assert_eq!(rects.get("GUV-08"), Some(&(8, 90, 384, 70)));
    assert_eq!(rects.get("GUV-10"), Some(&(312, 170, 68, 20)));

    // $ISTYLE applies to the name input only (55800/55802).
    let centered = GetUserValues::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserValuesOptions {
            width: 400,
            style: 1, // $ES_CENTER
            ..options
        },
    )
    .unwrap();
    let name_hwnd = centered.form.hwnd_by_var("$DUSERINPUT").unwrap();
    let desc_hwnd = centered.form.hwnd_by_var("$DUSERINPUT2").unwrap();
    assert_eq!(style_of(name_hwnd) & 0x1, 0x1, "$ISTYLE on $DUSERINPUT");
    assert_eq!(style_of(desc_hwnd) & 0x1, 0, "$ISTYLE not on $DUSERINPUT2");
}

#[test]
fn get_user_values_cleaning_events_and_last_input() {
    let resources = resources();
    let parent = make_parent("dialogs-getuservalues-events");
    set_last_user_input("");

    // --- $CLEAN = 1 (default): CLEANSTRING LOW=1 on both fields (55824–55831).
    let mut dialog = GetUserValues::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserValuesOptions {
            text: "New Trader Name",
            clean: true,
            ..Default::default()
        },
    )
    .unwrap();
    let form = &dialog.form;
    // $DEF = "" -> $LASTUSERINPUT (empty at start, 55809–55811).
    assert_eq!(form.text("$DUSERINPUT"), "");
    assert_eq!(form.text("$DUSERINPUT2"), "");
    form.set_text("$DUSERINPUT", "My Trader");
    form.set_text("$DUSERINPUT2", "A nice shop.");
    let hwnd = form.hwnd as isize;
    let ok_id = form.control_id_for_var("$_OK").unwrap();
    assert!(dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: ok_id,
        code: 0,
    }));
    assert!(dialog.done && dialog.accepted);
    let result = dialog.result.clone().unwrap();
    assert_eq!(result, ("my_trader".to_owned(), "a_nice_shop_".to_owned()));
    assert_eq!(
        format_user_values(&result.0, &result.1),
        "my_trader|a_nice_shop_"
    );
    // Accepted cleaned name becomes $LASTUSERINPUT (55833).
    assert_eq!(last_user_input(), "my_trader");

    // A new default_name="" dialog prefilled from $LASTUSERINPUT.
    let prefilled = GetUserValues::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserValuesOptions::default(),
    )
    .unwrap();
    assert_eq!(prefilled.form.text("$DUSERINPUT"), "my_trader");
    // Explicit $DEF wins over $LASTUSERINPUT.
    let explicit = GetUserValues::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserValuesOptions {
            default_name: "Explicit",
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(explicit.form.text("$DUSERINPUT"), "Explicit");
    drop(prefilled);
    drop(explicit);

    // --- $CLEAN = 0: values returned untouched.
    let mut dialog = GetUserValues::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserValuesOptions {
            text: "New skin",
            default_name: "Old Skin",
            clean: false,
            default_desc: "Old description",
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(dialog.form.text("$DUSERINPUT"), "Old Skin");
    assert_eq!(dialog.form.text("$DUSERINPUT2"), "Old description");
    dialog.form.set_text("$DUSERINPUT", "My Trader/Name");
    dialog.form.set_text("$DUSERINPUT2", "Keep Me!");
    let hwnd = dialog.form.hwnd as isize;
    let edit_id = dialog.form.control_id_for_var("$DUSERINPUT").unwrap();
    // Enter accepts (55819–55820); other keys and EN_CHANGE are ignored.
    assert!(!dialog.handle_event(UiEvent::Key {
        vk: 0x41,
        ctrl: false,
        window: hwnd,
    }));
    assert!(!dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: edit_id,
        code: 0x0300,
    }));
    assert!(!dialog.handle_event(UiEvent::ContextMenu {
        window: hwnd,
        target: hwnd,
    }));
    assert!(!dialog.done);
    assert!(dialog.handle_event(UiEvent::Key {
        vk: 0x0D,
        ctrl: false,
        window: hwnd,
    }));
    assert_eq!(
        dialog.result,
        Some(("My Trader/Name".to_owned(), "Keep Me!".to_owned()))
    );
    assert_eq!(last_user_input(), "My Trader/Name");

    // --- Empty name keeps the dialog open (55832–55835); fixed: a cancel
    // afterwards returns None instead of the stale cleaned description.
    let mut dialog = GetUserValues::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserValuesOptions {
            text: "New Trader Name",
            clean: true,
            ..Default::default()
        },
    )
    .unwrap();
    dialog.form.set_text("$DUSERINPUT", "|?\\"); // CLEANSTRING removes every char
    dialog.form.set_text("$DUSERINPUT2", "Stale Desc");
    let hwnd = dialog.form.hwnd as isize;
    assert!(!dialog.handle_event(UiEvent::Key {
        vk: 0x0D,
        ctrl: false,
        window: hwnd,
    }));
    assert!(!dialog.done, "empty cleaned name keeps the dialog open");
    assert_eq!(dialog.result, None);
    assert_eq!(
        last_user_input(),
        "My Trader/Name",
        "not updated on empty name"
    );
    // Space is accepted because CLEANSTRING maps it to "_" (LOW=1).
    dialog.form.set_text("$DUSERINPUT", " ");
    assert!(dialog.handle_event(UiEvent::Key {
        vk: 0x0D,
        ctrl: false,
        window: hwnd,
    }));
    assert_eq!(
        dialog.result,
        Some(("_".to_owned(), "stale_desc".to_owned()))
    );

    let mut dialog = GetUserValues::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserValuesOptions {
            clean: true,
            ..Default::default()
        },
    )
    .unwrap();
    dialog.form.set_text("$DUSERINPUT", "");
    dialog.form.set_text("$DUSERINPUT2", "Stale Desc");
    let hwnd = dialog.form.hwnd as isize;
    let ok_id = dialog.form.control_id_for_var("$_OK").unwrap();
    let cancel_id = dialog.form.control_id_for_var("$_NO").unwrap();
    assert!(!dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: ok_id,
        code: 0,
    }));
    assert!(!dialog.done);
    assert!(dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: cancel_id,
        code: 0,
    }));
    assert!(dialog.done && !dialog.accepted);
    assert_eq!(dialog.result, None, "no stale \"|stale_desc\" on cancel");

    // Esc cancels, window close cancels (fixed), finished dialogs stay done.
    let mut dialog = GetUserValues::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserValuesOptions::default(),
    )
    .unwrap();
    let hwnd = dialog.form.hwnd as isize;
    assert!(dialog.handle_event(UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window: hwnd,
    }));
    assert!(dialog.done && !dialog.accepted && dialog.result.is_none());
    let mut dialog = GetUserValues::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserValuesOptions::default(),
    )
    .unwrap();
    let hwnd = dialog.form.hwnd as isize;
    assert!(dialog.handle_event(UiEvent::Close { window: hwnd }));
    assert!(dialog.done && !dialog.accepted && dialog.result.is_none());

    // --- German: caption, "Description" label and Cancel are translated.
    let dialog = GetUserValues::open(
        parent.hwnd,
        Lang::German,
        &resources,
        &GetUserValuesOptions {
            text: "New Trader Name",
            ..Default::default()
        },
    )
    .unwrap();
    let form = &dialog.form;
    assert_eq!(form.text("$DTEXT"), "Neuer Händler");
    assert_eq!(form.text("$DTEXT2"), "Beschreibung");
    assert_eq!(form.text("$_OK"), "OK");
    assert_eq!(form.text("$_NO"), "Abbruch");
    let label_spec = form.specs.iter().find(|s| s.var == "$DTEXT").unwrap();
    assert_eq!(label_spec.tooltip_de, "Neuer Händler");
    let desc_spec = form.specs.iter().find(|s| s.var == "$DTEXT2").unwrap();
    assert_eq!(desc_spec.tooltip_de, "Beschreibung");

    set_last_user_input("");
}

// ===========================================================================
// GETUSERGUID (55898–55943)
// ===========================================================================

#[test]
fn get_user_guid_layout_geometry_and_defaults() {
    let resources = resources();
    let parent = make_parent("dialogs-getuserguid");
    set_used_guids(&[]);
    let dialog = GetUserGuid::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserGuidOptions {
            text: "New GUID:",
            default: "",
        },
    )
    .unwrap();
    assert_state(&dialog.form);
    let form = &dialog.form;

    // $DEF = "" -> GETFREEGUID($G_BASEGUID) = "1400000000" (55914–55916).
    assert_eq!(form.text("$DUSERINPUT"), LEGACY_GUID_BASE);
    assert_eq!(form.text("$DTEXT"), "New GUID:");
    assert!(dialog.allocated_default);
    assert_eq!(used_guids(), vec![1_400_000_000]);

    // Screen-centred at @DesktopWidth/2-100, @DesktopHeight/2-54 (55905);
    // WS_POPUP|WS_SIZEBOX, not layered. AutoIt's GUICreate width/height is
    // the client area (200x104); the WS_SIZEBOX frame makes the outer window
    // larger (AdjustWindowRectEx), exactly like AutoIt.
    let (sw, sh) = unsafe { (GetSystemMetrics(0), GetSystemMetrics(1)) };
    let (x, y, w, h) = window_rect(form.hwnd);
    let style = style_of(form.hwnd);
    assert_eq!(
        style & (WS_POPUP | WS_SIZEBOX),
        WS_POPUP | WS_SIZEBOX,
        "WS_POPUP|WS_SIZEBOX"
    );
    assert_eq!(exstyle_of(form.hwnd) & WS_EX_LAYERED, 0, "not layered");
    let mut frame: RECT = unsafe { std::mem::zeroed() };
    frame.right = 200;
    frame.bottom = 104;
    assert_ne!(
        unsafe { AdjustWindowRectEx(&mut frame, WS_POPUP | WS_SIZEBOX, 0, 0) },
        0
    );
    assert_eq!((w, h), (frame.right - frame.left, frame.bottom - frame.top));
    assert!(w > 200 && h > 104, "sizing border expands the outer window");
    if offscreen_ui_enabled() {
        // Offscreen test mode parks shown windows at (-32000, -32000).
        assert_eq!((x, y), (-32000, -32000));
    } else {
        assert_eq!((x, y), (sw / 2 - 100, sh / 2 - 54));
    }
    let mut client: RECT = unsafe { std::mem::zeroed() };
    unsafe { GetClientRect(form.hwnd, &mut client) };
    assert_eq!(
        (client.right - client.left, client.bottom - client.top),
        (200, 104),
        "AutoIt GUICreate size is the client area"
    );

    // 4 controls: heading label, GUID input, OK, Cancel.
    let counts = class_counts(form);
    assert_eq!(counts.get("Static").copied(), Some(1));
    assert_eq!(counts.get("Edit").copied(), Some(1));
    assert_eq!(counts.get("Button").copied(), Some(2));
    assert_eq!(inspect::children(form.hwnd).len(), 4);

    let rects = child_rects(form);
    for (instance, expected) in [
        ("GUG-01", (8, 8, 184, 24)),   // $DTEXT
        ("GUG-02", (8, 36, 184, 24)),  // $DUSERINPUT
        ("GUG-03", (20, 74, 67, 20)),  // $_OK
        ("GUG-04", (119, 74, 67, 20)), // $_NO
    ] {
        assert_eq!(rects.get(instance), Some(&expected), "{instance}");
    }
    assert_eq!(form.text("$_OK"), "OK");
    assert_eq!(form.text("$_NO"), "Cancel");
    assert!(form.is_enabled_var("$_OK") && form.is_enabled_var("$_NO"));

    let ctl = |instance: &str| form.hwnd_by_instance(instance).unwrap();
    assert_eq!(style_of(ctl("GUG-01")) & 0x3, 0x1, "SS_CENTER");
    assert_eq!(style_of(ctl("GUG-02")) & 0x1, 0, "default input style");
    assert_ne!(style_of(ctl("GUG-02")) & 0x80, 0, "ES_AUTOHSCROLL");
    assert_eq!(style_of(ctl("GUG-03")) & 0xF, 0x1, "BS_DEFPUSHBUTTON");
    assert_eq!(style_of(ctl("GUG-04")) & 0xF, 0, "BS_PUSHBUTTON");
    for instance in ["GUG-01", "GUG-02", "GUG-03", "GUG-04"] {
        let (face, height) = inspect::font_face(ctl(instance)).unwrap();
        assert_eq!((face.as_str(), height), (BOOKMAN, -13), "{instance}");
    }
    let spec = |var: &str| {
        form.specs
            .iter()
            .find(|candidate| candidate.var == var)
            .unwrap()
    };
    assert_eq!(spec("$DTEXT").tooltip_en, "New GUID:");
    assert_eq!(spec("$_OK").tooltip_en, "OK");
    assert_eq!(spec("$_NO").tooltip_en, "Cancel");
    assert_eq!(spec("$_NO").tooltip_de, "Abbruch");

    // Explicit $DEF is used verbatim and does not allocate a GUID.
    let explicit = GetUserGuid::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserGuidOptions {
            text: "GUID:",
            default: "2000100000",
        },
    )
    .unwrap();
    assert_eq!(explicit.form.text("$DUSERINPUT"), "2000100000");
    assert!(!explicit.allocated_default);
    assert_eq!(
        used_guids(),
        vec![1_400_000_000],
        "explicit DEF allocates nothing"
    );
    assert_eq!(explicit.form.text("$DTEXT"), "GUID:");

    // German: heading is translated through translate(), Cancel -> "Abbruch".
    let german = GetUserGuid::open(
        parent.hwnd,
        Lang::German,
        &resources,
        &GetUserGuidOptions {
            text: "New GUID:",
            default: "1400000000",
        },
    )
    .unwrap();
    assert_eq!(german.form.text("$_OK"), "OK");
    assert_eq!(german.form.text("$_NO"), "Abbruch");
    assert_eq!(german.form.text("$DTEXT"), "New GUID:");
    set_used_guids(&[]);
}

#[test]
fn get_user_guid_validation_invalid_message_and_keys() {
    let resources = resources();
    let parent = make_parent("dialogs-getuserguid-validation");
    set_used_guids(&[]);
    let mut dialog = GetUserGuid::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserGuidOptions {
            text: "New GUID:",
            default: "1400000000",
        },
    )
    .unwrap();
    let hwnd = dialog.form.hwnd as isize;
    let ok_id = dialog.form.control_id_for_var("$_OK").unwrap();

    // Invalid inputs (the original Number() check accepted the trailing
    // garbage / exponent / spaces variants; fixed to digits-only + range).
    for invalid in [
        "",
        "abc",
        "1399999999",
        "2100000001",
        "1400000000abc",
        "1.5e9",
        "1400000000.5",
        " 1400000000",
        "1400000000 ",
        "-1400000000",
        "0x53... ",
        "99999999999999999999999999",
    ] {
        dialog.form.set_text("$DUSERINPUT", invalid);
        assert!(
            !dialog.handle_event(UiEvent::Command {
                window: hwnd,
                id: ok_id,
                code: 0,
            }),
            "{invalid:?} must be rejected"
        );
        assert!(!dialog.done, "{invalid:?}");
        assert_eq!(dialog.form.text("$DTEXT"), "invalid", "{invalid:?}");
        let until = dialog.invalid_until.expect("invalid timer armed");
        assert!(!dialog.tick_at(until - Duration::from_millis(1)));
        assert_eq!(dialog.form.text("$DTEXT"), "invalid");
        // After 750 ms (55934) the original text is restored.
        let until = dialog.invalid_until.unwrap();
        dialog.tick_at(until);
        assert!(dialog.invalid_until.is_none());
        assert_eq!(dialog.form.text("$DTEXT"), "New GUID:", "{invalid:?}");
    }

    // Boundary values are accepted and returned verbatim.
    for valid in ["1400000000", "2100000000", "2000100000"] {
        let mut accepted = GetUserGuid::open(
            parent.hwnd,
            Lang::English,
            &resources,
            &GetUserGuidOptions {
                text: "New GUID:",
                default: valid,
            },
        )
        .unwrap();
        let hwnd = accepted.form.hwnd as isize;
        assert!(accepted.handle_event(UiEvent::Key {
            vk: 0x0D,
            ctrl: false,
            window: hwnd,
        }));
        assert!(accepted.done && accepted.accepted);
        assert_eq!(accepted.result.as_deref(), Some(valid));
    }

    // Valid value via the OK button after an invalid attempt: the label is
    // restored and the dialog accepts.
    dialog.form.set_text("$DUSERINPUT", "1400000001junk");
    assert!(!dialog.handle_event(UiEvent::Key {
        vk: 0x0D,
        ctrl: false,
        window: hwnd,
    }));
    assert_eq!(dialog.form.text("$DTEXT"), "invalid");
    dialog.form.set_text("$DUSERINPUT", "1400000001");
    assert!(dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: ok_id,
        code: 0,
    }));
    assert!(dialog.done && dialog.accepted);
    assert_eq!(dialog.result.as_deref(), Some("1400000001"));
    assert_eq!(dialog.form.text("$DTEXT"), "New GUID:");

    // Escape cancels (added; the source has no keyboard handling).
    let mut escaped = GetUserGuid::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserGuidOptions {
            text: "New GUID:",
            default: "1400000000",
        },
    )
    .unwrap();
    let hwnd = escaped.form.hwnd as isize;
    assert!(escaped.handle_event(UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window: hwnd,
    }));
    assert!(escaped.done && !escaped.accepted && escaped.result.is_none());

    // Non-click notifications and foreign windows are ignored.
    let mut idle = GetUserGuid::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserGuidOptions::default(),
    )
    .unwrap();
    let hwnd = idle.form.hwnd as isize;
    let ok_id = idle.form.control_id_for_var("$_OK").unwrap();
    assert!(!idle.handle_event(UiEvent::Command {
        window: hwnd,
        id: ok_id,
        code: 6,
    }));
    let edit_id = idle.form.control_id_for_var("$DUSERINPUT").unwrap();
    assert!(!idle.handle_event(UiEvent::Command {
        window: hwnd,
        id: edit_id,
        code: 0x0300,
    }));
    assert!(!idle.done);
    drop(idle);
    set_used_guids(&[]);
}

#[test]
fn get_user_guid_cancel_pops_only_allocated_default_and_ignores_right_click() {
    let resources = resources();
    let parent = make_parent("dialogs-getuserguid-cancel");
    set_used_guids(&[]);
    let open_default = |default: &str| {
        GetUserGuid::open(
            parent.hwnd,
            Lang::English,
            &resources,
            &GetUserGuidOptions {
                text: "New GUID:",
                default,
            },
        )
        .unwrap()
    };

    // Cancel (right click, 55923–55925) pops the allocated default GUID, so
    // the next dialog gets the same GUID again.
    let mut dialog = open_default("");
    assert_eq!(dialog.form.text("$DUSERINPUT"), "1400000000");
    let hwnd = dialog.form.hwnd as isize;
    assert!(dialog.handle_event(UiEvent::ContextMenu {
        window: hwnd,
        target: hwnd,
    }));
    assert!(dialog.done && !dialog.accepted && dialog.result.is_none());
    assert!(used_guids().is_empty(), "cancelled default GUID was popped");

    // Accepting keeps the GUID allocated; the next one is +1.
    let mut dialog = open_default("");
    assert_eq!(dialog.form.text("$DUSERINPUT"), "1400000000");
    let hwnd = dialog.form.hwnd as isize;
    assert!(dialog.handle_event(UiEvent::Key {
        vk: 0x0D,
        ctrl: false,
        window: hwnd,
    }));
    assert_eq!(dialog.result.as_deref(), Some("1400000000"));
    assert_eq!(used_guids(), vec![1_400_000_000]);

    let mut dialog = open_default("");
    assert_eq!(dialog.form.text("$DUSERINPUT"), "1400000001");
    let hwnd = dialog.form.hwnd as isize;
    let cancel_id = dialog.form.control_id_for_var("$_NO").unwrap();
    assert!(dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: cancel_id,
        code: 0,
    }));
    assert!(dialog.result.is_none());
    assert_eq!(
        used_guids(),
        vec![1_400_000_000],
        "cancelled 1400000001 popped, earlier accepted GUID kept"
    );

    // Window close cancels and pops too (fixed close handling).
    let mut dialog = open_default("");
    assert_eq!(dialog.form.text("$DUSERINPUT"), "1400000001");
    let hwnd = dialog.form.hwnd as isize;
    assert!(dialog.handle_event(UiEvent::Close { window: hwnd }));
    assert!(dialog.result.is_none());
    assert_eq!(used_guids(), vec![1_400_000_000]);

    // Fixed defect: an explicit $DEF never called GETFREEGUID, so cancelling
    // must not pop an unrelated GUID from $G_USEDGUIDS.
    let mut dialog = open_default("1234");
    assert_eq!(dialog.form.text("$DUSERINPUT"), "1234");
    assert!(!dialog.allocated_default);
    let hwnd = dialog.form.hwnd as isize;
    assert!(!dialog.handle_event(UiEvent::Key {
        vk: 0x0D,
        ctrl: false,
        window: hwnd,
    }));
    assert_eq!(dialog.form.text("$DTEXT"), "invalid");
    let cancel_id = dialog.form.control_id_for_var("$_NO").unwrap();
    assert!(dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: cancel_id,
        code: 0,
    }));
    assert!(dialog.result.is_none() && dialog.done);
    assert_eq!(
        used_guids(),
        vec![1_400_000_000],
        "explicit DEF cancel leaves $G_USEDGUIDS untouched"
    );

    // Pre-seeded used list: allocation skips to the first free GUID.
    set_used_guids(&[1_400_000_000, 1_400_000_001]);
    let dialog = open_default("");
    assert_eq!(dialog.form.text("$DUSERINPUT"), "1400000002");
    assert_eq!(
        used_guids(),
        vec![1_400_000_000, 1_400_000_001, 1_400_000_002]
    );
    drop(dialog);
    set_used_guids(&[]);
}

// ===========================================================================
// GETUSERVALUE (70586–70668)
// ===========================================================================

#[test]
fn get_user_value_single_layout_cleaning_and_events() {
    let resources = resources();
    let parent = make_parent("dialogs-getuservalue");
    set_last_user_input("");

    // --- Layout: 300x110 popup, $CLEAN = 0, raw accept via Enter.
    let mut dialog = GetUserValue::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserValueOptions {
            info: "Name",
            default: "Alice",
            clean: false,
            ..Default::default()
        },
    )
    .unwrap();
    assert_state(&dialog.form);
    {
        let form = &dialog.form;
        // Window: $WIDTH x 110 at $G_GUI_X + (1600-W)/2, $G_GUI_Y + (692-110)/2
        // = owner + (650, 291) (70594–70596).
        let (px, py, _, _) = window_rect(parent.hwnd);
        let (dx, dy, dw, dh) = window_rect(form.hwnd);
        assert_eq!((dx - px, dy - py), (650, 291));
        assert_eq!((dw, dh), (300, 110));
        assert_eq!(style_of(form.hwnd) & WS_POPUP, WS_POPUP);
        assert_ne!(exstyle_of(form.hwnd) & WS_EX_LAYERED, 0);
        assert_eq!(
            unsafe { GetWindow(form.hwnd, GW_OWNER) },
            parent.hwnd,
            "owned by parent"
        );
        assert_eq!(form.background, DRAG_BACKCOLOR as u32, "$COL_BACKCOLOR");
        let (key, flags) = layered_key(form.hwnd).expect("layered attributes");
        assert_eq!(key, 0x00FF_00FF, "magenta colour key 16711935 (70616)");
        assert_ne!(flags & LWA_COLORKEY, 0);

        // 4 chrome pics + label (Static = 5), 1 Edit, 2 Buttons.
        let counts = class_counts(form);
        assert_eq!(counts.get("Static").copied(), Some(5));
        assert_eq!(counts.get("Edit").copied(), Some(1));
        assert_eq!(counts.get("Button").copied(), Some(2));
        assert_eq!(counts.get("ComboBox"), None);
        assert_eq!(inspect::children(form.hwnd).len(), 8);

        let rects = child_rects(form);
        for (instance, expected) in [
            ("USV-01", (0, 0, 300, 4)),    // CREATEFRAME top back_s
            ("USV-02", (0, 0, 4, 110)),    // back_w
            ("USV-03", (296, 0, 4, 110)),  // back_e
            ("USV-04", (0, 106, 300, 4)),  // bottom back_s
            ("USV-L0", (8, 16, 284, 24)),  // label 70604
            ("USV-I0", (8, 36, 284, 24)),  // input 70611
            ("USV-OK", (77, 70, 68, 24)),  // (300-68)/3 = 77.33 -> 77
            ("USV-NO", (154, 70, 68, 24)), // 2*(300-68)/3 = 154.67 -> 154
        ] {
            assert_eq!(rects.get(instance), Some(&expected), "{instance}");
        }
        let ctl = |instance: &str| form.hwnd_by_instance(instance).unwrap();
        assert_eq!(window_text(ctl("USV-L0")), "Name");
        assert_eq!(window_text(ctl("USV-OK")), "OK");
        assert_eq!(window_text(ctl("USV-NO")), "Cancel");
        assert_eq!(form.text("$DUSERINPUTS[0]"), "Alice");
        assert_eq!(dialog.values(), vec!["Alice".to_owned()]);
        assert_eq!(
            unsafe { GetFocus() },
            ctl("USV-I0"),
            "first input focused (70623)"
        );
        assert_eq!(style_of(ctl("USV-L0")) & 0x3, 0x1, "SS_CENTER");
        assert_eq!(style_of(ctl("USV-I0")) & 0x1, 0, "default input style");
        assert_ne!(style_of(ctl("USV-I0")) & 0x80, 0, "ES_AUTOHSCROLL");
        assert_ne!(style_of(ctl("USV-I0")) & WS_TABSTOP, 0);
        assert_ne!(exstyle_of(ctl("USV-I0")) & 0x200, 0, "WS_EX_CLIENTEDGE");
        assert_eq!(style_of(ctl("USV-OK")) & 0xF, 0x1, "BS_DEFPUSHBUTTON");
        assert_eq!(style_of(ctl("USV-NO")) & 0xF, 0, "BS_PUSHBUTTON");
        assert_eq!(style_of(ctl("USV-01")) & 0xF00, 0x300, "pic chrome style");
        assert_ne!(
            exstyle_of(ctl("USV-01")) & WS_EX_PARENTDRAG,
            0,
            "drag chrome"
        );
        for instance in ["USV-L0", "USV-I0", "USV-OK", "USV-NO"] {
            let (face, height) = inspect::font_face(ctl(instance)).unwrap();
            assert_eq!((face.as_str(), height), (BOOKMAN, -13), "{instance}");
        }
        let spec = |instance: &str| form.specs.iter().find(|s| s.instance == instance).unwrap();
        assert_eq!(spec("USV-L0").tooltip_en, "Name");
        assert_eq!(spec("USV-OK").tooltip_en, "OK");
        assert_eq!(spec("USV-NO").tooltip_en, "Cancel");
        assert_eq!(spec("USV-NO").tooltip_de, "Abbruch");
        assert_eq!((spec("USV-L0").fg, spec("USV-L0").bg), (-1, -3));
        assert_eq!(spec("USV-I0").kind, Kind::Input);
        assert_eq!(spec("USV-OK").kind, Kind::Button);
    }
    // $CLEAN = 0: raw text returned untouched; LASTUSERINPUT = raw text.
    dialog.form.set_text("$DUSERINPUTS[0]", "Keep/Me!");
    let hwnd = dialog.form.hwnd as isize;
    let edit_id = dialog.form.control_id_for_var("$DUSERINPUTS[0]").unwrap();
    assert!(!dialog.handle_event(UiEvent::Key {
        vk: 0x41,
        ctrl: false,
        window: hwnd,
    }));
    assert!(!dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: edit_id,
        code: 0x0300,
    }));
    assert!(!dialog.handle_event(UiEvent::Command {
        window: 0,
        id: edit_id,
        code: 0,
    }));
    assert!(!dialog.handle_event(UiEvent::ContextMenu {
        window: hwnd,
        target: hwnd,
    }));
    assert!(!dialog.done);
    assert!(dialog.handle_event(UiEvent::Key {
        vk: 0x0D,
        ctrl: false,
        window: hwnd,
    }));
    assert!(dialog.done && dialog.accepted);
    assert_eq!(
        dialog.result(),
        Some(&GetUserValueResult::Single("Keep/Me!".to_owned()))
    );
    assert_eq!(dialog.result.as_ref().unwrap().single(), Some("Keep/Me!"));
    assert_eq!(
        dialog.result.as_ref().unwrap().values(),
        vec!["Keep/Me!".to_owned()]
    );
    assert_eq!(last_user_input(), "Keep/Me!");
    // Finished dialogs ignore further events.
    assert!(dialog.handle_event(UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window: hwnd,
    }));
    assert_eq!(
        dialog.result(),
        Some(&GetUserValueResult::Single("Keep/Me!".to_owned()))
    );
    drop(dialog);

    // --- $CLEAN = 1 + OK button: CLEANSTRING($RET) LOW=1 (70643–70648).
    // "My File/Name.xml": the generic punctuation table maps `.` to `_`
    // before the dead `.xml` removal, so the source-parity result keeps the
    // suffix as `_xml` (`my_file_name_xml`; see CleanStringMode::Lower).
    let mut cleaned = GetUserValue::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserValueOptions {
            info: "Name",
            default: "Old",
            clean: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(cleaned.form.text("$DUSERINPUTS[0]"), "Old");
    cleaned.form.set_text("$DUSERINPUTS[0]", "My File/Name.xml");
    let hwnd = cleaned.form.hwnd as isize;
    let ok_id = cleaned.form.control_id_for_var("$_OK").unwrap();
    assert!(cleaned.handle_event(UiEvent::Command {
        window: hwnd,
        id: ok_id,
        code: 0,
    }));
    assert!(cleaned.done && cleaned.accepted);
    assert_eq!(
        cleaned.result(),
        Some(&GetUserValueResult::Single("my_file_name_xml".to_owned()))
    );
    assert_eq!(last_user_input(), "my_file_name_xml");
    drop(cleaned);

    // --- $DEF = "" -> $LASTUSERINPUT prefill (70620–70622); explicit $DEF
    // wins; an explicit non-empty $DEF with an empty first part does not
    // substitute LASTUSERINPUT (the source checks `If $DEF = ""`).
    set_last_user_input("Seed Value");
    let prefilled = GetUserValue::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserValueOptions::default(),
    )
    .unwrap();
    assert_eq!(prefilled.form.text("$DUSERINPUTS[0]"), "Seed Value");
    assert_eq!(prefilled.values(), vec!["Seed Value".to_owned()]);
    assert_eq!(
        unsafe { GetFocus() },
        prefilled.form.hwnd_by_instance("USV-I0").unwrap(),
        "prefilled first input focused"
    );
    let explicit = GetUserValue::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserValueOptions {
            info: "Name",
            default: "Explicit",
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(explicit.form.text("$DUSERINPUTS[0]"), "Explicit");
    let empty_first = GetUserValue::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserValueOptions {
            info: "A|B",
            default: "|second",
            values: 2,
            clean: false,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(empty_first.form.text("$DUSERINPUTS[0]"), "");
    assert_eq!(empty_first.form.text("$DUSERINPUTS[1]"), "second");
    drop(prefilled);
    drop(explicit);
    drop(empty_first);

    // --- Empty OK stays open (raw empty or cleaned empty), then Cancel
    // returns None and leaves LASTUSERINPUT alone.
    let mut empty = GetUserValue::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserValueOptions {
            info: "Name",
            default: "",
            clean: true,
            ..Default::default()
        },
    )
    .unwrap();
    // default "" prefills with LASTUSERINPUT ("Seed Value"); clear it.
    empty.form.set_text("$DUSERINPUTS[0]", "");
    let hwnd = empty.form.hwnd as isize;
    assert!(!empty.handle_event(UiEvent::Key {
        vk: 0x0D,
        ctrl: false,
        window: hwnd,
    }));
    assert!(!empty.done && empty.result.is_none() && empty.result().is_none());
    empty.form.set_text("$DUSERINPUTS[0]", "|?\\"); // CLEANSTRING removes every char
    assert!(!empty.handle_event(UiEvent::Key {
        vk: 0x0D,
        ctrl: false,
        window: hwnd,
    }));
    assert!(!empty.done, "empty cleaned value keeps the dialog open");
    assert_eq!(
        last_user_input(),
        "Seed Value",
        "not updated on empty result"
    );
    let cancel_id = empty.form.control_id_for_var("$_NO").unwrap();
    assert!(empty.handle_event(UiEvent::Command {
        window: hwnd,
        id: cancel_id,
        code: 0,
    }));
    assert!(empty.done && !empty.accepted);
    assert!(empty.result.is_none() && empty.result().is_none());
    assert_eq!(last_user_input(), "Seed Value");

    // --- Esc / WM_CLOSE cancel (70627–70630; close fixed).
    let mut escaped = GetUserValue::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserValueOptions::default(),
    )
    .unwrap();
    let hwnd = escaped.form.hwnd as isize;
    assert!(escaped.handle_event(UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window: hwnd,
    }));
    assert!(escaped.done && !escaped.accepted && escaped.result.is_none());
    let mut closed = GetUserValue::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserValueOptions::default(),
    )
    .unwrap();
    let hwnd = closed.form.hwnd as isize;
    assert!(closed.handle_event(UiEvent::Close { window: hwnd }));
    assert!(closed.done && !closed.accepted && closed.result.is_none());
    drop(empty);
    drop(escaped);
    drop(closed);
    set_last_user_input("");
}

#[test]
fn get_user_value_multi_layout_and_raw_values() {
    let resources = resources();
    let parent = make_parent("dialogs-getuservalue-multi");
    set_last_user_input("");

    let mut dialog = GetUserValue::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserValueOptions {
            info: "Width|Height",
            default: "3|4",
            clean: true, // ignored in the multi-value branch (70650–70658)
            values: 2,
            combo: None,
            ..Default::default()
        },
    )
    .unwrap();
    assert_state(&dialog.form);
    {
        let form = &dialog.form;
        let (px, py, _, _) = window_rect(parent.hwnd);
        let (dx, dy, dw, dh) = window_rect(form.hwnd);
        assert_eq!((dx - px, dy - py), (650, 291));
        assert_eq!((dw, dh), (300, 110));
        let counts = class_counts(form);
        assert_eq!(counts.get("Static").copied(), Some(6)); // 4 chrome + 2 labels
        assert_eq!(counts.get("Edit").copied(), Some(2));
        assert_eq!(counts.get("Button").copied(), Some(2));
        assert_eq!(counts.get("ComboBox"), None);
        assert_eq!(inspect::children(form.hwnd).len(), 10);
        let rects = child_rects(form);
        for (instance, expected) in [
            ("USV-L0", (8, 16, 142, 24)),
            ("USV-L1", (150, 16, 142, 24)),
            ("USV-I0", (8, 36, 142, 24)),
            ("USV-I1", (150, 36, 142, 24)),
            ("USV-OK", (77, 70, 68, 24)),
            ("USV-NO", (154, 70, 68, 24)),
        ] {
            assert_eq!(rects.get(instance), Some(&expected), "{instance}");
        }
        let ctl = |instance: &str| form.hwnd_by_instance(instance).unwrap();
        assert_eq!(window_text(ctl("USV-L0")), "Width");
        assert_eq!(window_text(ctl("USV-L1")), "Height");
        assert_eq!(form.text("$DUSERINPUTS[0]"), "3");
        assert_eq!(form.text("$DUSERINPUTS[1]"), "4");
        assert_eq!(dialog.values(), vec!["3".to_owned(), "4".to_owned()]);
        assert_eq!(unsafe { GetFocus() }, ctl("USV-I0"), "focus first input");
        for instance in ["USV-L0", "USV-L1"] {
            assert_eq!(style_of(ctl(instance)) & 0x3, 0x1, "{instance} SS_CENTER");
        }
        let spec = |instance: &str| form.specs.iter().find(|s| s.instance == instance).unwrap();
        assert_eq!(spec("USV-L0").tooltip_en, "Width");
        assert_eq!(spec("USV-L1").tooltip_en, "Height");
        // Labels are resolved through translate(lang, ...) at open time
        // (like GETUSERVALUES' heading), so English dialogs carry the
        // English text in both slots; the German dialog below checks the
        // translated tooltips.
    }
    // $CLEAN = 1 is NOT applied to the multi-value branch; LASTUSERINPUT
    // becomes the raw first read.
    dialog.form.set_text("$DUSERINPUTS[0]", "My Width/1");
    dialog.form.set_text("$DUSERINPUTS[1]", "My Height/2");
    let hwnd = dialog.form.hwnd as isize;
    let ok_id = dialog.form.control_id_for_var("$_OK").unwrap();
    assert!(dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: ok_id,
        code: 0,
    }));
    assert!(dialog.done && dialog.accepted);
    assert_eq!(
        dialog.result(),
        Some(&GetUserValueResult::Multi(vec![
            "My Width/1".to_owned(),
            "My Height/2".to_owned()
        ]))
    );
    assert_eq!(dialog.result.as_ref().unwrap().single(), None);
    assert_eq!(
        dialog.result.as_ref().unwrap().values(),
        vec!["My Width/1".to_owned(), "My Height/2".to_owned()]
    );
    assert_eq!(last_user_input(), "My Width/1");

    // Empty values are accepted immediately in the multi branch; the first
    // (empty) read still overwrites $LASTUSERINPUT (70651).
    let mut empty = GetUserValue::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserValueOptions {
            info: "A|B",
            values: 2,
            ..Default::default()
        },
    )
    .unwrap();
    empty.form.set_text("$DUSERINPUTS[0]", "");
    empty.form.set_text("$DUSERINPUTS[1]", "");
    let hwnd = empty.form.hwnd as isize;
    assert!(empty.handle_event(UiEvent::Key {
        vk: 0x0D,
        ctrl: false,
        window: hwnd,
    }));
    assert!(empty.done && empty.accepted);
    assert_eq!(
        empty.result(),
        Some(&GetUserValueResult::Multi(vec![
            String::new(),
            String::new()
        ]))
    );
    assert_eq!(last_user_input(), "");

    // Cancel (Esc) returns None.
    let mut cancel = GetUserValue::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserValueOptions {
            info: "A|B",
            values: 2,
            ..Default::default()
        },
    )
    .unwrap();
    let hwnd = cancel.form.hwnd as isize;
    assert!(cancel.handle_event(UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window: hwnd,
    }));
    assert!(cancel.done && !cancel.accepted && cancel.result.is_none());
    assert!(cancel.result().is_none());
    assert_eq!(last_user_input(), "");
    drop(dialog);
    drop(empty);
    drop(cancel);
    set_last_user_input("");
}

#[test]
fn get_user_value_combo_second_control_and_items() {
    let resources = resources();
    let parent = make_parent("dialogs-getuservalue-combo");
    set_last_user_input("");
    let items: Vec<String> = vec!["A thing".to_owned(), "B thing".to_owned()];
    let open = |default: &str, entries: Option<&[String]>| {
        GetUserValue::open(
            parent.hwnd,
            Lang::English,
            &resources,
            &GetUserValueOptions {
                info: "Name|Type",
                default,
                clean: true,
                values: 2,
                combo: entries,
                ..Default::default()
            },
        )
        .unwrap()
    };

    let mut dialog = open("abc|A thing", Some(items.as_slice()));
    assert_state(&dialog.form);
    {
        let form = &dialog.form;
        let counts = class_counts(form);
        assert_eq!(counts.get("Static").copied(), Some(6)); // 4 chrome + 2 labels
        assert_eq!(
            counts.get("Edit").copied(),
            Some(1),
            "first input stays EDIT"
        );
        assert_eq!(
            counts.get("ComboBox").copied(),
            Some(1),
            "second control is a native ComboBox"
        );
        assert_eq!(counts.get("Button").copied(), Some(2));
        assert_eq!(inspect::children(form.hwnd).len(), 10);
        let rects = child_rects(form);
        for (instance, expected) in [
            ("USV-L0", (8, 16, 142, 24)),
            ("USV-L1", (150, 16, 142, 24)),
            ("USV-I0", (8, 36, 142, 24)),
            // A native CBS_DROPDOWNLIST ComboBox sizes its closed height
            // from the 10 pt Bookman font (26 px) even though the source
            // passes 24 (same as AutoIt's GUICtrlCreateCombo).
            ("USV-I1", (150, 36, 142, 26)),
        ] {
            assert_eq!(rects.get(instance), Some(&expected), "{instance}");
        }
        let edit = form.hwnd_by_instance("USV-I0").unwrap();
        let combo = form.hwnd_by_instance("USV-I1").unwrap();
        let spec = |instance: &str| form.specs.iter().find(|s| s.instance == instance).unwrap();
        assert_eq!(spec("USV-I0").kind, Kind::Input);
        assert_eq!(spec("USV-I1").kind, Kind::Combo);
        assert_eq!(
            (
                spec("USV-I1").rect.x,
                spec("USV-I1").rect.y,
                spec("USV-I1").rect.w,
                spec("USV-I1").rect.h
            ),
            (150, 36, 142, 24),
            "source rect passes height 24"
        );
        assert_eq!(spec("USV-I1").style_value, 3, "$CBS_DROPDOWNLIST");
        assert_eq!(style_of(combo) & 0xF, 0x3, "$CBS_DROPDOWNLIST");
        assert_ne!(style_of(combo) & WS_TABSTOP, 0);
        assert_eq!(spec("USV-I1").exstyle_value, -1, "AutoIt default exStyle");
        let (face, height) = inspect::font_face(combo).unwrap();
        assert_eq!((face.as_str(), height), (BOOKMAN, -13));
        // Default selected text and populated items: the initial default
        // text is item 0; the matching "A thing" entry selects it without
        // adding a duplicate, "B thing" is appended.
        assert_eq!(form.text("$DUSERINPUTS[0]"), "abc");
        assert_eq!(form.text("$DUSERINPUTS[1]"), "A thing");
        assert_eq!(form.combo_selected("$DUSERINPUTS[1]"), Some(0));
        assert_eq!(combo_count(combo), 2);
        assert_eq!(combo_item(combo, 0), "A thing");
        assert_eq!(combo_item(combo, 1), "B thing");
        assert_eq!(
            dialog.values(),
            vec!["abc".to_owned(), "A thing".to_owned()]
        );
        assert_eq!(
            unsafe { GetFocus() },
            edit,
            "first input focused, not the ComboBox"
        );
    }
    // OK returns the selected ComboBox text in the multi result; $CLEAN is
    // not applied.
    dialog.form.set_text("$DUSERINPUTS[0]", "My Name");
    let hwnd = dialog.form.hwnd as isize;
    assert!(dialog.handle_event(UiEvent::Key {
        vk: 0x0D,
        ctrl: false,
        window: hwnd,
    }));
    assert!(dialog.done && dialog.accepted);
    assert_eq!(
        dialog.result(),
        Some(&GetUserValueResult::Multi(vec![
            "My Name".to_owned(),
            "A thing".to_owned()
        ]))
    );
    assert_eq!(last_user_input(), "My Name");

    // Selecting another item and accepting via OK returns that selected text.
    let mut select = open("abc|A thing", Some(items.as_slice()));
    select.form.combo_select("$DUSERINPUTS[1]", 1);
    assert_eq!(select.form.text("$DUSERINPUTS[1]"), "B thing");
    let hwnd = select.form.hwnd as isize;
    let ok_id = select.form.control_id_for_var("$_OK").unwrap();
    assert!(select.handle_event(UiEvent::Command {
        window: hwnd,
        id: ok_id,
        code: 0,
    }));
    assert_eq!(
        select.result(),
        Some(&GetUserValueResult::Multi(vec![
            "abc".to_owned(),
            "B thing".to_owned()
        ]))
    );
    assert_eq!(last_user_input(), "abc");

    // An unmatched default text becomes the first selected item (AutoIt
    // observation: count 3, read "Zed"); empty entries in $COMBO are skipped.
    let entries_with_empty: Vec<String> = vec![
        String::new(),
        "A thing".to_owned(),
        String::new(),
        "B thing".to_owned(),
    ];
    let unmatched = open("x|Zed", Some(entries_with_empty.as_slice()));
    let combo = unmatched.form.hwnd_by_instance("USV-I1").unwrap();
    assert_eq!(unmatched.form.text("$DUSERINPUTS[1]"), "Zed");
    assert_eq!(unmatched.form.combo_selected("$DUSERINPUTS[1]"), Some(0));
    assert_eq!(combo_count(combo), 3);
    assert_eq!(combo_item(combo, 0), "Zed");
    assert_eq!(combo_item(combo, 1), "A thing");
    assert_eq!(combo_item(combo, 2), "B thing");

    // Case-insensitive match selects the existing initial item (same as
    // AutoIt's GUICtrlSetData ComboBox lookup) and adds no duplicate.
    let case = open("|A THING", Some(items.as_slice()));
    let combo = case.form.hwnd_by_instance("USV-I1").unwrap();
    assert_eq!(case.form.text("$DUSERINPUTS[1]"), "A THING");
    assert_eq!(case.form.combo_selected("$DUSERINPUTS[1]"), Some(0));
    assert_eq!(combo_count(combo), 2);
    assert_eq!(combo_item(combo, 0), "A THING");
    assert_eq!(combo_item(combo, 1), "B thing");

    // Empty initial default ("first|"): items are appended but none is
    // selected; GUICtrlRead returns "" (AutoIt observation: cursel -1).
    let empty_default = open("first|", Some(items.as_slice()));
    let combo = empty_default.form.hwnd_by_instance("USV-I1").unwrap();
    assert_eq!(empty_default.form.combo_selected("$DUSERINPUTS[1]"), None);
    assert_eq!(empty_default.form.text("$DUSERINPUTS[1]"), "");
    assert_eq!(combo_count(combo), 2);
    assert_eq!(combo_item(combo, 0), "A thing");
    assert_eq!(combo_item(combo, 1), "B thing");

    // Esc cancels the ComboBox dialog too (returns None).
    let mut cancel = open("abc|A thing", Some(items.as_slice()));
    let hwnd = cancel.form.hwnd as isize;
    assert!(cancel.handle_event(UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window: hwnd,
    }));
    assert!(cancel.done && !cancel.accepted && cancel.result.is_none());
    drop(dialog);
    drop(select);
    drop(unmatched);
    drop(case);
    drop(empty_default);
    drop(cancel);
    set_last_user_input("");
}

#[test]
fn get_user_value_width_style_parts_and_edge_cases() {
    let resources = resources();
    let parent = make_parent("dialogs-getuservalue-variations");
    set_last_user_input("");

    // --- $WIDTH = 400, $ISTYLE = $ES_CENTER (1): scaled geometry and style.
    let dialog = GetUserValue::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserValueOptions {
            info: "Value",
            default: "7",
            clean: false,
            width: 400,
            style: 1,
            ..Default::default()
        },
    )
    .unwrap();
    {
        let form = &dialog.form;
        let (px, py, _, _) = window_rect(parent.hwnd);
        let (dx, dy, dw, dh) = window_rect(form.hwnd);
        assert_eq!((dx - px, dy - py), (600, 291), "(1600-400)/2, 291");
        assert_eq!((dw, dh), (400, 110));
        let rects = child_rects(form);
        for (instance, expected) in [
            ("USV-01", (0, 0, 400, 4)),
            ("USV-03", (396, 0, 4, 110)),
            ("USV-04", (0, 106, 400, 4)),
            ("USV-L0", (8, 16, 384, 24)),
            ("USV-I0", (8, 36, 384, 24)),
            ("USV-OK", (110, 70, 68, 24)), // (400-68)/3 = 110.667 -> 110
            ("USV-NO", (221, 70, 68, 24)), // 2*332/3 = 221.333 -> 221
        ] {
            assert_eq!(rects.get(instance), Some(&expected), "{instance}");
        }
        let edit = form.hwnd_by_instance("USV-I0").unwrap();
        assert_eq!(style_of(edit) & 0x1, 0x1, "$ES_CENTER");
        assert_eq!(
            style_of(edit) & 0x80,
            0,
            "explicit $ISTYLE replaces ES_AUTOHSCROLL"
        );
        assert_ne!(style_of(edit) & WS_TABSTOP, 0);
        assert_eq!(form.text("$DUSERINPUTS[0]"), "7");
    }
    drop(dialog);

    // --- Odd width 301 / values 2: AutoIt's float division is truncated per
    // control (INPWIDTH = 142.5 -> w 142, second x 150; buttons 77/155).
    let odd = GetUserValue::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserValueOptions {
            info: "A|B",
            default: "1|2",
            values: 2,
            width: 301,
            ..Default::default()
        },
    )
    .unwrap();
    {
        let form = &odd.form;
        let (px, py, _, _) = window_rect(parent.hwnd);
        let (dx, dy, dw, dh) = window_rect(form.hwnd);
        assert_eq!((dx - px, dy - py), (649, 291), "(1600-301)/2 -> 649");
        assert_eq!((dw, dh), (301, 110));
        let rects = child_rects(form);
        for (instance, expected) in [
            ("USV-L0", (8, 16, 142, 24)),
            ("USV-L1", (150, 16, 142, 24)),
            ("USV-I0", (8, 36, 142, 24)),
            ("USV-I1", (150, 36, 142, 24)),
            ("USV-OK", (77, 70, 68, 24)),
            ("USV-NO", (155, 70, 68, 24)),
            ("USV-03", (297, 0, 4, 110)),
        ] {
            assert_eq!(rects.get(instance), Some(&expected), "{instance}");
        }
    }
    drop(odd);

    // --- Missing "|" parts become empty strings; 300 / 3 splits with float
    // truncation (INPWIDTH = 94.666 -> w 94 at x 8, 102, 197).
    let mut parts = GetUserValue::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserValueOptions {
            info: "A|B",
            default: "x",
            values: 3,
            clean: true,
            ..Default::default()
        },
    )
    .unwrap();
    {
        let form = &parts.form;
        assert_eq!(window_text(form.hwnd_by_instance("USV-L0").unwrap()), "A");
        assert_eq!(window_text(form.hwnd_by_instance("USV-L1").unwrap()), "B");
        assert_eq!(window_text(form.hwnd_by_instance("USV-L2").unwrap()), "");
        assert_eq!(form.text("$DUSERINPUTS[0]"), "x");
        assert_eq!(form.text("$DUSERINPUTS[1]"), "");
        assert_eq!(form.text("$DUSERINPUTS[2]"), "");
        assert_eq!(
            form.specs
                .iter()
                .find(|s| s.instance == "USV-L2")
                .unwrap()
                .tooltip_en,
            ""
        );
        let rects = child_rects(form);
        for (instance, expected) in [
            ("USV-L0", (8, 16, 94, 24)),
            ("USV-L1", (102, 16, 94, 24)),
            ("USV-L2", (197, 16, 94, 24)),
            ("USV-I0", (8, 36, 94, 24)),
            ("USV-I1", (102, 36, 94, 24)),
            ("USV-I2", (197, 36, 94, 24)),
        ] {
            assert_eq!(rects.get(instance), Some(&expected), "{instance}");
        }
    }
    // Multi branch returns all three values (no cleaning).
    let hwnd = parts.form.hwnd as isize;
    assert!(parts.handle_event(UiEvent::Key {
        vk: 0x0D,
        ctrl: false,
        window: hwnd,
    }));
    assert_eq!(
        parts.result(),
        Some(&GetUserValueResult::Multi(vec![
            "x".to_owned(),
            String::new(),
            String::new()
        ]))
    );
    assert_eq!(last_user_input(), "x");
    drop(parts);

    // --- Very small $WIDTH is clamped to 272 so OK/Cancel do not overlap
    // (OK x=68, Cancel x=136, right edge 204 <= 272) and inputs split the
    // 256 px interior: values=2 -> width 128 at x 8 and 136.
    let small = GetUserValue::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserValueOptions {
            info: "A|B",
            default: "1|2",
            values: 2,
            width: 10,
            ..Default::default()
        },
    )
    .unwrap();
    {
        let form = &small.form;
        let (px, py, _, _) = window_rect(parent.hwnd);
        let (dx, dy, dw, dh) = window_rect(form.hwnd);
        assert_eq!((dx - px, dy - py), ((1600 - MIN_USERVALUE_WIDTH) / 2, 291));
        assert_eq!((dw, dh), (MIN_USERVALUE_WIDTH, 110));
        let rects = child_rects(form);
        for (instance, expected) in [
            ("USV-L0", (8, 16, 128, 24)),
            ("USV-L1", (136, 16, 128, 24)),
            ("USV-I0", (8, 36, 128, 24)),
            ("USV-I1", (136, 36, 128, 24)),
            ("USV-OK", (68, 70, 68, 24)),
            ("USV-NO", (136, 70, 68, 24)),
            ("USV-01", (0, 0, 272, 4)),
            ("USV-03", (268, 0, 4, 110)),
        ] {
            assert_eq!(rects.get(instance), Some(&expected), "{instance}");
        }
        let ok = rects.get("USV-OK").unwrap();
        let cancel = rects.get("USV-NO").unwrap();
        assert!(ok.0 + ok.2 <= cancel.0, "OK and Cancel do not overlap");
    }
    drop(small);

    // --- $VALUES = 0 is treated as 1 (AutoIt would divide by zero).
    let mut zero = GetUserValue::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserValueOptions {
            info: "Only",
            default: "v",
            values: 0,
            clean: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(zero.values, 1);
    assert_eq!(class_counts(&zero.form).get("Edit").copied(), Some(1));
    assert_eq!(class_counts(&zero.form).get("ComboBox"), None);
    let hwnd = zero.form.hwnd as isize;
    assert!(zero.handle_event(UiEvent::Key {
        vk: 0x0D,
        ctrl: false,
        window: hwnd,
    }));
    assert_eq!(
        zero.result(),
        Some(&GetUserValueResult::Single("v".to_owned()))
    );
    drop(zero);

    // --- $COMBO with $VALUES = 1 is ignored (the `$T = 1` branch never runs):
    // the single control remains an EDIT, and $ISTYLE applies.
    let items: Vec<String> = vec!["A thing".to_owned(), "B thing".to_owned()];
    let combo_ignored = GetUserValue::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserValueOptions {
            info: "One",
            default: "text",
            values: 1,
            style: 1,
            combo: Some(items.as_slice()),
            ..Default::default()
        },
    )
    .unwrap();
    let counts = class_counts(&combo_ignored.form);
    assert_eq!(counts.get("Edit").copied(), Some(1));
    assert_eq!(counts.get("ComboBox"), None);
    assert!(!combo_ignored.combo_active);
    assert_eq!(
        style_of(combo_ignored.form.hwnd_by_instance("USV-I0").unwrap()) & 0x1,
        0x1
    );
    assert_eq!(combo_ignored.form.text("$DUSERINPUTS[0]"), "text");
    drop(combo_ignored);

    // --- German: each label part goes through _GUICTRLCREATELABELTIP /
    // translate, buttons use the translated captions.
    let german = GetUserValue::open(
        parent.hwnd,
        Lang::German,
        &resources,
        &GetUserValueOptions {
            info: "Width|Height",
            default: "1|2",
            values: 2,
            ..Default::default()
        },
    )
    .unwrap();
    {
        let form = &german.form;
        assert_eq!(
            window_text(form.hwnd_by_instance("USV-L0").unwrap()),
            "Breite"
        );
        assert_eq!(
            window_text(form.hwnd_by_instance("USV-L1").unwrap()),
            "Höhe"
        );
        assert_eq!(window_text(form.hwnd_by_instance("USV-OK").unwrap()), "OK");
        assert_eq!(
            window_text(form.hwnd_by_instance("USV-NO").unwrap()),
            "Abbruch"
        );
        let spec = |instance: &str| form.specs.iter().find(|s| s.instance == instance).unwrap();
        assert_eq!(spec("USV-L0").tooltip_de, "Breite");
        assert_eq!(spec("USV-L1").tooltip_de, "Höhe");
        assert_eq!(spec("USV-NO").tooltip_de, "Abbruch");
    }
    drop(german);
    set_last_user_input("");
}

// ===========================================================================
// Blocking helpers (real modal loops, helper thread + posted messages)
// ===========================================================================

/// Find the owned top-level dialog of `parent` (class `ModToolNativeGui`,
/// owner == parent).
fn find_owned_dialog(parent: HWND) -> Option<HWND> {
    struct Search {
        parent: HWND,
        found: HWND,
    }
    unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> i32 {
        let search = unsafe { &mut *(lparam as *mut Search) };
        if unsafe { GetWindow(hwnd, GW_OWNER) } == search.parent {
            let mut class = [0u16; 64];
            let len = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) };
            let name = String::from_utf16_lossy(&class[..len.max(0) as usize]);
            if name == "ModToolNativeGui" {
                search.found = hwnd;
                return 0;
            }
        }
        1
    }
    let mut search = Search {
        parent,
        found: std::ptr::null_mut(),
    };
    unsafe {
        EnumWindows(Some(callback), &mut search as *mut Search as LPARAM);
    }
    if search.found.is_null() {
        None
    } else {
        Some(search.found)
    }
}

/// Wait until the owned dialog exists *and* the blocking helper has disabled
/// the parent (so the modal loop has started and posted messages cannot
/// race with `open`).
fn wait_modal_dialog(parent: HWND) -> HWND {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(dialog) = find_owned_dialog(parent)
            && unsafe { IsWindowEnabled(parent) } == 0
        {
            return dialog;
        }
        assert!(
            Instant::now() < deadline,
            "modal dialog did not appear (parent {parent:p})"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Direct child of `dialog` with Win32 class `class` in ascending control-id
/// order (control ids follow the AutoIt creation order: 1000 + spec index).
fn find_child(dialog: HWND, class: &str, occurrence: usize) -> HWND {
    struct Search {
        class: String,
        list: Vec<(i32, isize)>,
    }
    unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> i32 {
        let search = unsafe { &mut *(lparam as *mut Search) };
        let mut name = [0u16; 64];
        let len = unsafe { GetClassNameW(hwnd, name.as_mut_ptr(), name.len() as i32) };
        let name = String::from_utf16_lossy(&name[..len.max(0) as usize]);
        if name.eq_ignore_ascii_case(&search.class) {
            search
                .list
                .push((unsafe { GetDlgCtrlID(hwnd) }, hwnd as isize));
        }
        1
    }
    let mut search = Search {
        class: class.to_owned(),
        list: Vec::new(),
    };
    unsafe {
        EnumChildWindows(dialog, Some(callback), &mut search as *mut Search as LPARAM);
    }
    search.list.sort_by_key(|(id, _)| *id);
    search
        .list
        .get(occurrence)
        .map(|(_, hwnd)| *hwnd as HWND)
        .unwrap_or_else(|| panic!("dialog has no {class} child #{occurrence}"))
}

#[test]
fn blocking_helpers_run_modal_loops_with_real_messages() {
    let resources = resources();
    let parent = make_parent("dialogs-blocking");
    let parent_raw = parent.hwnd as isize;
    set_last_user_input("");
    set_used_guids(&[]);

    // --- YESNO: parent disabled while open, 'Y' answers Yes (1).
    let driver = std::thread::spawn(move || {
        let parent = parent_raw as HWND;
        let dialog = wait_modal_dialog(parent);
        assert_eq!(
            unsafe { IsWindowEnabled(parent) },
            0,
            "parent disabled while modal"
        );
        unsafe {
            PostMessageW(dialog, WM_KEYDOWN, 0x59 /* Y */, 0);
        }
    });
    let result = yes_no(
        parent.hwnd,
        Lang::English,
        &resources,
        &YesNoOptions {
            text: "Proceed?",
            ..Default::default()
        },
    );
    driver.join().unwrap();
    assert_eq!(result, YesNoResult::Yes);
    assert_ne!(
        unsafe { IsWindowEnabled(parent.hwnd) },
        0,
        "parent re-enabled after YESNO"
    );
    assert!(
        find_owned_dialog(parent.hwnd).is_none(),
        "YESNO window destroyed"
    );

    // --- GET2VAL: Enter accepts the defaults.
    let driver = std::thread::spawn(move || {
        let dialog = wait_modal_dialog(parent_raw as HWND);
        unsafe {
            PostMessageW(dialog, WM_KEYDOWN, 0x0D, 0);
        }
    });
    let result = get2val(
        parent.hwnd,
        Lang::English,
        &resources,
        &Get2ValOptions::default(),
    );
    driver.join().unwrap();
    assert_eq!(result, Some(("3".to_owned(), "3".to_owned())));

    // --- GET2VAL: a real WM_CLOSE cancels (fixed close handling).
    let driver = std::thread::spawn(move || {
        let dialog = wait_modal_dialog(parent_raw as HWND);
        unsafe {
            PostMessageW(dialog, WM_CLOSE, 0, 0);
        }
    });
    let result = get2val(
        parent.hwnd,
        Lang::English,
        &resources,
        &Get2ValOptions::default(),
    );
    driver.join().unwrap();
    assert_eq!(result, None);

    // --- GETUSERVALUES: type into the name EDIT with WM_CHAR, Enter accepts
    // (the modal pump must dispatch typed keys to the focused control).
    let driver = std::thread::spawn(move || {
        let dialog = wait_modal_dialog(parent_raw as HWND);
        let name_edit = find_child(dialog, "Edit", 0);
        for unit in "Ab".encode_utf16() {
            unsafe {
                SendMessageW(name_edit, WM_CHAR, unit as usize, 1);
            }
        }
        unsafe {
            PostMessageW(dialog, WM_KEYDOWN, 0x0D, 0);
        }
    });
    let result = get_user_values(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserValuesOptions {
            text: "Name",
            clean: false,
            ..Default::default()
        },
    );
    driver.join().unwrap();
    assert_eq!(result, Some(("Ab".to_owned(), String::new())));
    assert_eq!(last_user_input(), "Ab");

    // --- GETUSERGUID: Escape cancels via the modal loop and pops the
    // allocated default GUID.
    set_used_guids(&[]);
    let driver = std::thread::spawn(move || {
        let dialog = wait_modal_dialog(parent_raw as HWND);
        unsafe {
            PostMessageW(dialog, WM_KEYDOWN, 0x1B, 0);
        }
    });
    let result = get_user_guid(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserGuidOptions::default(),
    );
    driver.join().unwrap();
    assert_eq!(result, None);
    assert!(used_guids().is_empty(), "cancelled default GUID popped");

    // --- GETUSERGUID: Enter accepts the allocated default GUID.
    let driver = std::thread::spawn(move || {
        let dialog = wait_modal_dialog(parent_raw as HWND);
        unsafe {
            PostMessageW(dialog, WM_KEYDOWN, 0x0D, 0);
        }
    });
    let result = get_user_guid(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserGuidOptions::default(),
    );
    driver.join().unwrap();
    assert_eq!(result.as_deref(), Some("1400000000"));
    assert_eq!(used_guids(), vec![1_400_000_000]);

    // --- YESNO with $CLOSE > 0: stays up for $CLOSE ms, ignores input and
    // returns Cancel (0).
    let started = Instant::now();
    let result = yes_no(
        parent.hwnd,
        Lang::English,
        &resources,
        &YesNoOptions {
            header: "",
            text: "Auto close",
            close: 60,
            ..Default::default()
        },
    );
    let elapsed = started.elapsed();
    assert_eq!(result, YesNoResult::Cancel);
    assert!(
        elapsed >= Duration::from_millis(50),
        "$CLOSE delay waited ({elapsed:?})"
    );
    assert!(find_owned_dialog(parent.hwnd).is_none());
    assert_ne!(unsafe { IsWindowEnabled(parent.hwnd) }, 0);

    set_last_user_input("");
    set_used_guids(&[]);
}

#[test]
fn blocking_get_user_guid_pumps_750ms_invalid_message() {
    let resources = resources();
    let parent = make_parent("dialogs-blocking-guid");
    let parent_raw = parent.hwnd as isize;
    set_used_guids(&[]);

    let driver = std::thread::spawn(move || {
        let dialog = wait_modal_dialog(parent_raw as HWND);
        let edit = find_child(dialog, "Edit", 0);
        let label = find_child(dialog, "Static", 0);
        // Invalid input: OK shows "invalid" for 750 ms (55933–55935).
        set_control_text(edit, "abc");
        unsafe {
            PostMessageW(dialog, WM_KEYDOWN, 0x0D, 0);
        }
        std::thread::sleep(Duration::from_millis(150));
        assert_eq!(
            control_text(label),
            "invalid",
            "message shown during 750 ms"
        );
        // The blocking loop keeps pumping: after the delay the original text
        // is restored without any further input.
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if control_text(label) == "New GUID:" {
                break;
            }
            assert!(Instant::now() < deadline, "label text was not restored");
            std::thread::sleep(Duration::from_millis(20));
        }
        // Then a valid GUID is accepted.
        set_control_text(edit, "2000100000");
        unsafe {
            PostMessageW(dialog, WM_KEYDOWN, 0x0D, 0);
        }
    });

    let started = Instant::now();
    let result = get_user_guid(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserGuidOptions {
            text: "New GUID:",
            default: "",
        },
    );
    driver.join().unwrap();
    let elapsed = started.elapsed();
    assert_eq!(result.as_deref(), Some("2000100000"));
    assert!(
        elapsed >= Duration::from_millis(INVALID_MESSAGE_MS - 10),
        "invalid message delay was pumped ({elapsed:?})"
    );
    assert_eq!(used_guids(), vec![1_400_000_000]);
    assert_ne!(unsafe { IsWindowEnabled(parent.hwnd) }, 0);
    set_used_guids(&[]);
}

#[test]
fn blocking_get_user_value_wrapper_modal_and_typing() {
    let resources = resources();
    let parent = make_parent("dialogs-blocking-getuservalue");
    let parent_raw = parent.hwnd as isize;
    set_last_user_input("");

    // Single value: type into the first EDIT (the modal pump must dispatch
    // typed characters) and Enter accepts; parent disabled while modal then
    // re-enabled, dialog destroyed.
    let driver = std::thread::spawn(move || {
        let dialog = wait_modal_dialog(parent_raw as HWND);
        assert_eq!(unsafe { IsWindowEnabled(parent_raw as HWND) }, 0);
        let edit = find_child(dialog, "Edit", 0);
        for unit in "Hi".encode_utf16() {
            unsafe {
                SendMessageW(edit, WM_CHAR, unit as usize, 1);
            }
        }
        unsafe {
            PostMessageW(dialog, WM_KEYDOWN, 0x0D, 0);
        }
    });
    let result = get_user_value(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserValueOptions {
            info: "Name",
            clean: false,
            ..Default::default()
        },
    );
    driver.join().unwrap();
    assert_eq!(result, Some(GetUserValueResult::Single("Hi".to_owned())));
    assert_eq!(last_user_input(), "Hi");
    assert_ne!(
        unsafe { IsWindowEnabled(parent.hwnd) },
        0,
        "parent re-enabled after GETUSERVALUE"
    );
    assert!(
        find_owned_dialog(parent.hwnd).is_none(),
        "GETUSERVALUE window destroyed"
    );

    // Multi value with defaults: Enter returns all values.
    let driver = std::thread::spawn(move || {
        let dialog = wait_modal_dialog(parent_raw as HWND);
        unsafe {
            PostMessageW(dialog, WM_KEYDOWN, 0x0D, 0);
        }
    });
    let result = get_user_value(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserValueOptions {
            info: "Width|Height",
            default: "3|4",
            values: 2,
            clean: true,
            ..Default::default()
        },
    );
    driver.join().unwrap();
    assert_eq!(
        result,
        Some(GetUserValueResult::Multi(vec![
            "3".to_owned(),
            "4".to_owned()
        ]))
    );
    assert_eq!(last_user_input(), "3");

    // Real WM_CLOSE cancels (fixed close handling).
    let driver = std::thread::spawn(move || {
        let dialog = wait_modal_dialog(parent_raw as HWND);
        unsafe {
            PostMessageW(dialog, WM_CLOSE, 0, 0);
        }
    });
    let result = get_user_value(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserValueOptions::default(),
    );
    driver.join().unwrap();
    assert_eq!(result, None);
    assert_ne!(unsafe { IsWindowEnabled(parent.hwnd) }, 0);

    set_last_user_input("");
}

#[test]
fn dialog_windows_are_visible_children_of_owner_and_real_close_notifies() {
    // Sanity check for the native plumbing used by the tests above: the
    // controls are real child windows (WS_CHILD) and IsWindowVisible reflects
    // the initial visibility of hidden YESNO buttons.
    let resources = resources();
    let parent = make_parent("dialogs-plumbing");
    let dialog = YesNo::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &YesNoOptions {
            text: "Plumbing?",
            ..Default::default()
        },
    )
    .unwrap();
    let yes = dialog.form.hwnd_by_var("$_YES").unwrap();
    let cancel = dialog.form.hwnd_by_var("$_CANCEL").unwrap();
    assert!(unsafe { IsWindowVisible(yes) } != 0);
    assert_eq!(unsafe { IsWindowVisible(cancel) }, 0);
    assert_eq!(style_of(yes) & 0x4000_0000, 0x4000_0000, "WS_CHILD");
}

#[test]
fn modal_desaturation_helper_matches_desaturategui_on_off() {
    use image::{Rgba, RgbaImage};
    use modtool_gui::dialogs::{
        DESATURATE_DEFAULT, ModalDesaturation, active_desaturation, desaturation_value,
        desaturation_value_in, set_desaturation_override,
    };

    // INI loader: missing AssetEditor.ini → default 0 (INILOAD 55134), and
    // `desaturate_value=-50` is read from the file.
    let temp = tempfile::tempdir().unwrap();
    assert_eq!(desaturation_value_in(temp.path()), DESATURATE_DEFAULT);
    assert_eq!(desaturation_value_in(temp.path()), 0);
    std::fs::write(
        temp.path().join("AssetEditor.ini"),
        "desaturate_value=-50\r\n",
    )
    .unwrap();
    assert_eq!(desaturation_value_in(temp.path()), -50);

    let resources = resources();
    let parent = make_parent("dialogs-desaturation");

    // $G_DESATURATE_VALUE = 0: DESATURATEGUI_ON returns 0 (74560), no guard,
    // parent stays enabled.
    set_desaturation_override(Some(0));
    assert_eq!(desaturation_value(&resources), 0);
    let inactive = ModalDesaturation::on(parent.hwnd, &resources);
    assert!(!inactive.enabled());
    assert!(!inactive.active());
    assert_eq!(unsafe { IsWindowEnabled(parent.hwnd) }, 1);
    drop(inactive);

    // Non-zero setting: guard disables the parent for its lifetime, restores
    // it on off()/Drop and is visible through active_desaturation().
    set_desaturation_override(Some(-50));
    assert_eq!(desaturation_value(&resources), -50);
    let guard = ModalDesaturation::on(parent.hwnd, &resources);
    assert!(guard.enabled() && guard.active());
    assert_eq!(guard.parent(), parent.hwnd);
    assert_eq!(guard.saturation(), -50);
    assert_eq!(guard.step(), -20);
    assert_eq!(unsafe { IsWindowEnabled(parent.hwnd) }, 0);
    let status = active_desaturation(parent.hwnd).expect("guard registered");
    assert_eq!(
        (status.parent, status.saturation, status.step),
        (parent.hwnd, -50, -20)
    );
    // Off-screen parents may capture or fall back to guard-only; both are valid.
    if guard.painted() {
        assert!(guard.overlay_hwnd().is_some());
    } else {
        assert!(guard.last_error().is_some());
    }
    guard.off();
    assert_eq!(unsafe { IsWindowEnabled(parent.hwnd) }, 1);
    assert!(active_desaturation(parent.hwnd).is_none());

    // Fixed call site DESATURATEGUI_ON($PARENT, -50, -25): still gated by the
    // setting (74560) and reports the explicit step.
    set_desaturation_override(Some(0));
    let gated = ModalDesaturation::fixed(parent.hwnd, &resources, -50, -25);
    assert!(!gated.active());
    assert_eq!(unsafe { IsWindowEnabled(parent.hwnd) }, 1);
    drop(gated);
    set_desaturation_override(Some(-50));
    let fixed = ModalDesaturation::fixed(parent.hwnd, &resources, -50, -25);
    assert!(fixed.active());
    assert_eq!((fixed.saturation(), fixed.step()), (-50, -25));
    assert_eq!(unsafe { IsWindowEnabled(parent.hwnd) }, 0);
    assert_eq!(active_desaturation(parent.hwnd).unwrap().step, -25);
    drop(fixed);
    assert_eq!(unsafe { IsWindowEnabled(parent.hwnd) }, 1);
    assert!(active_desaturation(parent.hwnd).is_none());

    // GUITRANSLATOR's own dimming is unconditional (does not check
    // $G_DESATURATE_VALUE) and uses -100 step -5.
    set_desaturation_override(Some(0));
    let translator = ModalDesaturation::unconditional(parent.hwnd, -100, -5);
    assert!(translator.active());
    assert_eq!((translator.saturation(), translator.step()), (-100, -5));
    assert_eq!(unsafe { IsWindowEnabled(parent.hwnd) }, 0);
    drop(translator);
    assert_eq!(unsafe { IsWindowEnabled(parent.hwnd) }, 1);

    // Desaturation::on_with_capture seam: a synthetic non-blank frame paints
    // the overlay; off() destroys it and restores the parent.
    let painted = ModalDesaturation::with_capture(parent.hwnd, -50, -25, &|_, rect| {
        let (width, height) = (rect.2.max(1) as u32, rect.3.max(1) as u32);
        Ok(RgbaImage::from_pixel(
            width,
            height,
            Rgba([220, 40, 30, 255]),
        ))
    });
    assert!(painted.active());
    assert!(painted.painted(), "last_error={:?}", painted.last_error());
    let overlay = painted.overlay_hwnd().expect("overlay child created");
    assert_ne!(unsafe { IsWindow(overlay) }, 0);
    assert!(active_desaturation(parent.hwnd).unwrap().painted);
    painted.off();
    assert_eq!(unsafe { IsWindow(overlay) }, 0, "overlay destroyed on off");
    assert_eq!(unsafe { IsWindowEnabled(parent.hwnd) }, 1);
    assert!(active_desaturation(parent.hwnd).is_none());

    set_desaturation_override(None);
}
