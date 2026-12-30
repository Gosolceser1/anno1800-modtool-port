//! Tests for the native `SHOWINFOMSG` overlay (F17) and the progress overlays
//! `_PROGRESSON` (F38) / `_PROGRESSONSTART` (F39): generated inventory,
//! geometry/layout, real Win32 creation, show/update/hide/close, auto-hide
//! timings (synthetic `Instant`s, no sleeps), modal keys and parent handling.

use std::path::PathBuf;
use std::time::Duration;

use modtool_gui::form::{Lang, Rect};
use modtool_gui::form_data_extra::form;
use modtool_gui::infomsg_ui::{
    COL_BACK, COL_GREEN, COL_RED, COL_YELLOW, InfoMsg, InfoMsgLayout, InfoMsgOptions, InfoOverlay,
    ProgressKind, ProgressOptions, ProgressOverlay, centered_editor_origin, hide_info_msg,
    is_window_topmost, layout_info_msg, show_info,
};
use modtool_gui::native::{CreateOptions, NativeForm, UiEvent, inspect};
use modtool_gui::resources::Resources;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, IsWindowEnabled, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GWL_STYLE, GetClientRect, GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW,
    GetWindowTextW, IsWindow,
};

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn resources() -> Resources {
    let res = workspace_root().join("ModTool_5.5/ModTool/res");
    Resources::discover(None, Some(&res), None, None, None)
}

fn dummy_parent(resources: &Resources) -> NativeForm {
    let window = modtool_gui::form::WindowSpec {
        title: "parent",
        width: 200,
        height: 100,
        style: 0x1000_0000,
        exstyle: 0,
        color_key: 0,
        background: 0x00DA_CFA7,
        function: "TEST",
        source_line: 0,
    };
    NativeForm::create(
        &window,
        &[],
        &[],
        resources,
        Lang::English,
        CreateOptions {
            hidden: true,
            ..Default::default()
        },
    )
    .expect("dummy parent window")
}

fn hwnd_text(hwnd: HWND) -> String {
    let len = unsafe { GetWindowTextLengthW(hwnd) };
    if len <= 0 {
        return String::new();
    }
    let mut buffer = vec![0u16; len as usize + 1];
    let copied = unsafe { GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..copied.max(0) as usize])
}

fn instance_text(form: &NativeForm, instance: &str) -> String {
    form.hwnd_by_instance(instance)
        .map(hwnd_text)
        .unwrap_or_else(|| panic!("{instance} missing"))
}

fn client_size(hwnd: HWND) -> (i32, i32) {
    let mut rect = RECT::default();
    unsafe {
        GetClientRect(hwnd, &mut rect);
    }
    (rect.right - rect.left, rect.bottom - rect.top)
}

fn window_pos(hwnd: HWND) -> (i32, i32, i32, i32) {
    let mut rect = RECT::default();
    unsafe {
        GetWindowRect(hwnd, &mut rect);
    }
    (
        rect.left,
        rect.top,
        rect.right - rect.left,
        rect.bottom - rect.top,
    )
}

#[test]
fn f17_spec_and_layout_follow_showinfomsg() {
    let spec = form("F17").expect("F17 is registered");
    assert_eq!(spec.id, "F17");
    assert_eq!(spec.function, "SHOWINFOMSG");
    assert_eq!(spec.kind, "overlay_message");
    assert_eq!(spec.inventory_total, 17);
    assert_eq!(spec.controls.len(), 17);
    assert_eq!(spec.skipped.len(), 0);
    assert_eq!(spec.menus.len(), 0);
    assert_eq!(spec.window.width, 0);
    assert_eq!(spec.window.height, 0);
    assert_eq!(spec.window.style, 0x8000_0000);
    assert_eq!(spec.window.exstyle, 0x0008_0000);
    assert_eq!(spec.window.color_key, 0x00FF_00FF);
    assert_eq!(spec.window.background, 0x00DA_CFA7);
    assert_eq!(spec.window.source_line, 55457);

    let by_instance = |instance: &str| {
        spec.controls
            .iter()
            .find(|control| control.instance == instance)
            .unwrap_or_else(|| panic!("{instance} exists"))
    };
    let by_var = |var: &str| {
        spec.controls
            .iter()
            .find(|control| control.var == var)
            .unwrap_or_else(|| panic!("{var} exists"))
    };
    let header = by_instance("F17-I0013");
    assert_eq!(header.text_key, "");
    assert_eq!(header.font.pt, 20.0);
    assert_eq!(header.font.weight, 600);
    assert_eq!(header.font.face, "Bookman Old Style");
    assert_eq!(header.fg, COL_YELLOW as i32);
    assert_eq!(header.bg, -2);
    let shadow = by_instance("F17-I0014");
    assert_eq!(shadow.style_value, 1);
    assert_eq!(shadow.exstyle_value, 1_048_576);
    let main = by_instance("F17-I0015");
    assert_eq!(main.style_value, 1);
    assert_eq!(main.exstyle_value, 1_048_576);
    assert_eq!(main.fg, 0);
    assert_eq!(main.bg, -2);
    let input = by_instance("F17-I0016");
    assert_eq!(input.kind, modtool_gui::form::Kind::Input);
    assert_eq!(input.style_value, 2178);
    assert_eq!(input.bg, COL_BACK as i32);
    let ok = by_var("$_CANCEL");
    assert_eq!(ok.text_en, "OK");
    assert_eq!(ok.text_de, "OK");
    assert_eq!(ok.tooltip_en, "OK");
    assert_eq!(ok.style_value, 128);
    assert_eq!(ok.font.pt, 11.0);
    assert_eq!(ok.font.weight, 700);
    assert_eq!(by_instance("F17-I0001").image, "back_s.bmp");
    assert_eq!(by_instance("F17-I0005").image, "top_clear.bmp");
    assert_eq!(by_instance("F17-I0009").image, "back_sw.bmp");

    // Short text (< 24): 18 pt, window 400 wide with OK button.
    let mut options = InfoMsgOptions {
        text: "Saved".to_owned(),
        color: COL_GREEN,
        ..Default::default()
    };
    let layout = layout_info_msg(&options);
    assert_eq!(layout.text, "Saved");
    assert_eq!(layout.font_pt, 18.0);
    assert!(layout.box_width > 0 && layout.box_width <= 384);
    assert_eq!(layout.width, 400);
    // No header: height = box + 80 + 60 (OK button) - 40 (header cut).
    assert_eq!(layout.height, layout.box_height + 80 + 60 - 40);
    assert!(!layout.oversize);
    assert!(layout.ok_button);
    assert!(layout.header.is_none() && layout.header_rect.is_none());
    assert_eq!(layout.text_rect, Rect::new(16, 20, 368, layout.box_height));
    assert_eq!(
        layout.shadow_rect,
        Some(Rect::new(18, 22, 368, layout.box_height))
    );
    assert_eq!(
        layout.ok_rect,
        Some(Rect::new(160, layout.height - 40, 80, 24))
    );
    let origin = centered_editor_origin();
    // Legacy quirk (55451–55456): the centre is computed before the 40 px
    // header cut, so the no-header window sits 20 px higher than exact
    // centring of its final height.
    assert_eq!(
        layout.default_position,
        (
            origin.0 + (1600 - layout.width) / 2,
            origin.1 + (692 - (layout.height + 40)) / 2
        )
    );

    // 24+ characters: 12 pt.
    options.text = "123456789012345678901234".to_owned();
    assert_eq!(layout_info_msg(&options).font_pt, 12.0);

    // Empty text shows "Something went wrong"; toast has no OK button.
    let toast = InfoMsgOptions {
        forget: true,
        ..Default::default()
    };
    let layout = layout_info_msg(&toast);
    assert_eq!(layout.text, "Something went wrong");
    assert!(!layout.ok_button && layout.ok_rect.is_none());
    assert_eq!(layout.height, layout.box_height + 80 - 40);

    // Header variant: header label + CREATEWINDOW chrome, DY = 56.
    let with_header = InfoMsgOptions {
        header: "Export".to_owned(),
        text: "Done".to_owned(),
        ..Default::default()
    };
    let layout = layout_info_msg(&with_header);
    assert_eq!(layout.header.as_deref(), Some("Export"));
    assert_eq!(
        layout.header_rect,
        Some(Rect::new(16, 4, layout.width - 16, 36))
    );
    assert_eq!(layout.text_rect.y, 56);
    assert_eq!(layout.height, layout.box_height + 80 + 60);

    // close_ms > 0: auto-hide, no OK button; 60 px not reserved.
    let auto = InfoMsgOptions {
        text: "Auto".to_owned(),
        close_ms: 500,
        ..Default::default()
    };
    let layout = layout_info_msg(&auto);
    assert!(!layout.ok_button);
    assert_eq!(layout.height, layout.box_height + 80 - 40);

    // Explicit origin / position overrides.
    let positioned = InfoMsgOptions {
        text: "Pos".to_owned(),
        editor_origin: Some((0, 0)),
        position: Some((10, 20)),
        ..Default::default()
    };
    let layout = layout_info_msg(&positioned);
    assert_eq!(layout.default_position, (10, 20));
    let origin_layout = layout_info_msg(&InfoMsgOptions {
        text: "Pos".to_owned(),
        editor_origin: Some((0, 0)),
        ..Default::default()
    });
    assert_eq!(
        origin_layout.default_position,
        (
            (1600 - origin_layout.width) / 2,
            (692 - (origin_layout.height + 40)) / 2
        )
    );

    // SHOWINFO / SHOWDEBUGMSG helpers.
    let info = InfoMsgOptions::show_info("Hello", 500);
    assert_eq!(info.text, "Hello");
    assert_eq!(info.close_ms, 500);
    assert!(info.forget);
    let modal = InfoMsgOptions::show_info("Hello", -1);
    assert_eq!(modal.close_ms, 0);
    assert!(!modal.forget);
    assert!(InfoMsgOptions::show_debug(false, "H", "T").is_none());
    let debug = InfoMsgOptions::show_debug(true, "H", "T").expect("debug options");
    assert_eq!(debug.header, "H");
    assert_eq!(debug.text, "T");
}

#[test]
fn info_overlay_real_win32_modal_update_keys_and_hide() {
    let resources = resources();
    let mut overlay = InfoOverlay::new();
    let options = InfoMsgOptions {
        header: "Saved".to_owned(),
        text: "All good".to_owned(),
        color: COL_GREEN,
        editor_origin: Some((0, 0)),
        ..Default::default()
    };
    assert!(overlay.show(&options, &resources).expect("overlay opens"));
    let msg: &InfoMsg = overlay.current().expect("current overlay");
    let layout: InfoMsgLayout = msg.layout.clone();
    let hwnd = msg.hwnd();
    assert_eq!(client_size(hwnd), (layout.width, layout.height));
    if modtool_gui::native::offscreen_ui_enabled() {
        // `MODTOOL_OFFSCREEN_UI=1` parks every native form at (-32000, -32000).
        assert_eq!((window_pos(hwnd).0, window_pos(hwnd).1), (-32000, -32000));
    } else {
        assert_eq!(window_pos(hwnd).0, layout.default_position.0);
        assert_eq!(window_pos(hwnd).1, layout.default_position.1);
    }
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 };
    let exstyle = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 };
    assert_eq!(style & 0x8000_0000, 0x8000_0000);
    assert_eq!(exstyle & 0x0008_0000, 0x0008_0000);
    assert!(is_window_topmost(hwnd));
    assert!(msg.is_visible());
    assert!(!msg.is_closed());
    assert!(msg.is_modal());
    assert_eq!(msg.color(), COL_GREEN);

    // Header mode: CREATEWINDOW 8 pictures + header + shadow + main + OK.
    let children = inspect::children(hwnd);
    assert_eq!(children.len(), 12);
    let mut statics = 0;
    let mut buttons = 0;
    for child in &children {
        if child.class == "Static" {
            statics += 1;
        } else if child.class == "Button" {
            buttons += 1;
        }
    }
    assert_eq!(statics, 11);
    assert_eq!(buttons, 1);

    let form = &msg.form;
    assert_eq!(instance_text(form, "F17-I0013"), "Saved");
    assert_eq!(instance_text(form, "F17-I0014"), "All good");
    assert_eq!(instance_text(form, "F17-I0015"), "All good");
    assert_eq!(form.text("$_CANCEL"), "OK");
    let spec_of = |instance: &str| {
        form.specs
            .iter()
            .find(|spec| spec.instance == instance)
            .unwrap()
    };
    let header = spec_of("F17-I0013");
    assert_eq!(header.font.pt, 20.0);
    assert_eq!(header.font.weight, 600);
    assert_eq!(header.fg, COL_YELLOW as i32);
    let main = spec_of("F17-I0015");
    assert_eq!(main.font.pt, 18.0);
    assert_eq!(main.font.weight, 400);
    assert_eq!(main.fg, 0);
    assert_eq!(main.bg, -2);
    let shadow = spec_of("F17-I0014");
    assert_eq!(shadow.font.pt, 18.0);
    assert_eq!(shadow.font.weight, 400);
    assert_eq!(shadow.fg, COL_GREEN as i32);
    let ok = spec_of("F17-I0017");
    assert_eq!(ok.style_value, 1, "BS_DEFPUSHBUTTON fix");
    assert_eq!(ok.bg, COL_GREEN as i32);
    assert_eq!(ok.font.pt, 11.0);
    assert_eq!(ok.font.weight, 700);

    // update_text writes both labels; set_color records + recolours the OK bg.
    assert!(overlay.update_text("Changed"));
    let msg = overlay.current().expect("still open");
    assert_eq!(instance_text(&msg.form, "F17-I0015"), "Changed");
    assert_eq!(instance_text(&msg.form, "F17-I0014"), "Changed");
    assert_eq!(msg.layout.text, "Changed");
    assert!(overlay.set_color(COL_RED));
    assert_eq!(overlay.current().unwrap().color(), COL_RED);

    // OK click closes the modal overlay and clears the slot.
    let (ok_hwnd, ok_id) = {
        let msg = overlay.current().unwrap();
        (
            msg.form.hwnd,
            msg.form.control_id_for_var("$_CANCEL").unwrap(),
        )
    };
    assert!(overlay.handle_event(UiEvent::Command {
        window: ok_hwnd as isize,
        id: ok_id,
        code: 0,
    }));
    assert!(!overlay.is_open());
    assert_eq!(unsafe { IsWindow(ok_hwnd) }, 0, "old overlay destroyed");

    // Esc closes a modal overlay.
    assert!(overlay.show(&options, &resources).unwrap());
    let (esc_hwnd, esc_window) = {
        let msg = overlay.current().unwrap();
        (msg.hwnd(), msg.form.hwnd as isize)
    };
    assert!(overlay.handle_event(UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window: esc_window,
    }));
    assert!(!overlay.is_open());
    assert_eq!(unsafe { IsWindow(esc_hwnd) }, 0);

    // Right-click (`$GUI_EVENT_SECONDARYUP`) closes a modal overlay.
    assert!(overlay.show(&options, &resources).unwrap());
    let window = overlay.current().unwrap().form.hwnd as isize;
    assert!(overlay.handle_event(UiEvent::ContextMenu { window, target: 0 }));
    assert!(!overlay.is_open());

    // Header-less toast: CREATEFRAME 4 pictures + shadow + main, no OK button.
    let toast = InfoMsgOptions {
        text: "Toast".to_owned(),
        forget: true,
        editor_origin: Some((0, 0)),
        ..Default::default()
    };
    assert!(overlay.show(&toast, &resources).unwrap());
    let msg = overlay.current().expect("toast");
    assert!(!msg.is_modal());
    assert_eq!(client_size(msg.hwnd()).0, 400);
    let children = inspect::children(msg.hwnd());
    let class_count = |class: &str| children.iter().filter(|child| child.class == class).count();
    assert_eq!(children.len(), 6);
    assert_eq!(class_count("Static"), 6);
    assert_eq!(class_count("Button"), 0);
    assert!(instance_text(&msg.form, "F17-I0014") == "Toast");
    assert_eq!(instance_text(&msg.form, "F17-I0015"), "Toast");
    // Non-modal toast ignores Esc and right click.
    let window = msg.form.hwnd as isize;
    assert!(!overlay.handle_event(UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window,
    }));
    assert!(!overlay.handle_event(UiEvent::ContextMenu { window, target: 0 }));
    assert!(overlay.is_open());
    overlay.hide();
    assert!(!overlay.is_open());
    assert_eq!(unsafe { IsWindow(window as HWND) }, 0);

    // `$SHIFTED` suppresses only while Shift is not pressed.
    let shift_held = unsafe { GetAsyncKeyState(VK_SHIFT as i32) < 0 };
    if !shift_held {
        let shifted = InfoMsgOptions {
            text: "Shift".to_owned(),
            shifted: true,
            ..Default::default()
        };
        assert!(!overlay.show(&shifted, &resources).unwrap());
        assert!(!overlay.is_open());
    }
}

#[test]
fn info_overlay_auto_hide_timer_and_replacement() {
    let resources = resources();
    let mut overlay = InfoOverlay::new();
    let auto = InfoMsgOptions {
        text: "Auto hide".to_owned(),
        close_ms: 250,
        color: COL_BACK,
        ..Default::default()
    };
    assert!(overlay.show(&auto, &resources).unwrap());
    let (hwnd, opened) = {
        let msg = overlay.current().unwrap();
        (msg.hwnd(), msg.opened)
    };
    assert!(!overlay.current().unwrap().is_modal());
    assert!(!overlay.tick_at(opened + Duration::from_millis(100)));
    assert!(overlay.is_open());
    assert!(overlay.tick_at(opened + Duration::from_millis(250)));
    assert!(!overlay.is_open());
    assert_eq!(
        unsafe { IsWindow(hwnd) },
        0,
        "auto-hidden overlay destroyed"
    );

    // Showing a new overlay replaces (destroys) the previous one.
    let first = InfoMsgOptions {
        text: "First".to_owned(),
        forget: true,
        ..Default::default()
    };
    let second = InfoMsgOptions {
        text: "Second".to_owned(),
        forget: true,
        ..Default::default()
    };
    assert!(overlay.show(&first, &resources).unwrap());
    let first_hwnd = overlay.current().unwrap().hwnd();
    assert!(overlay.show(&second, &resources).unwrap());
    let second_hwnd = overlay.current().unwrap().hwnd();
    assert_ne!(first_hwnd, second_hwnd);
    assert_eq!(unsafe { IsWindow(first_hwnd) }, 0);
    assert_eq!(
        instance_text(&overlay.current().unwrap().form, "F17-I0015"),
        "Second"
    );
    // HIDEINFOMSG helper.
    let mut slot = overlay.take();
    hide_info_msg(&mut slot);
    assert!(slot.is_none());
    assert_eq!(unsafe { IsWindow(second_hwnd) }, 0);

    // SHOWINFO convenience: positive delay = toast, -1 = modal with OK.
    let toast = show_info("Saved.", 500, &resources, None)
        .expect("toast opens")
        .expect("shown");
    assert!(!toast.is_modal());
    assert!(toast.layout.ok_rect.is_none());
    drop(toast);
    let modal = show_info("Dialog.", -1, &resources, None)
        .expect("modal opens")
        .expect("shown");
    assert!(modal.is_modal());
    assert!(modal.layout.ok_rect.is_some());
    assert_eq!(modal.form.text("$_CANCEL"), "OK");
}

#[test]
fn progress_overlay_main_real_win32_set_and_off() {
    let resources = resources();
    let parent = dummy_parent(&resources);
    let mut options = ProgressOptions::main("Scanning...", "in .\\Icons");
    options.parent = Some(parent.hwnd);
    options.editor_origin = Some((0, 0));
    let mut progress = ProgressOverlay::open(&options, &resources).expect("F38 opens");

    assert_eq!(progress.kind, ProgressKind::Main);
    assert_eq!(progress.size(), (460, 87));
    assert_eq!(progress.kind.form_id(), "F38");
    let hwnd = progress.hwnd();
    assert_eq!(client_size(hwnd), (460, 87));
    let expected_main = if modtool_gui::native::offscreen_ui_enabled() {
        (-32000, -32000, 460, 87)
    } else {
        (570, 256, 460, 87)
    };
    assert_eq!(window_pos(hwnd), expected_main);
    assert_eq!(
        unsafe { IsWindowEnabled(parent.hwnd) },
        0,
        "parent disabled"
    );
    assert!(progress.is_topmost());
    assert!(!progress.is_closed() && progress.form.is_visible());

    let children = inspect::children(hwnd);
    assert_eq!(children.len(), 3);
    assert!(children.iter().all(|child| child.class == "Static"));
    let pic = progress
        .form
        .hwnd_by_instance("F38-I0001")
        .expect("picture");
    assert_eq!(unsafe { IsWindowEnabled(pic) }, 0, "$HPIC disabled");
    assert_eq!(progress.form.text("$PROGMAINTEXT"), "Scanning...");
    assert_eq!(progress.form.text("$PROGSUBTEXT"), "in .\\Icons");
    assert!(progress.form.is_visible_var("$PROGMAINTEXT"));
    let spec_of = |var: &str| {
        progress
            .form
            .specs
            .iter()
            .find(|spec| spec.var == var)
            .unwrap()
    };
    let main = spec_of("$PROGMAINTEXT");
    assert_eq!(main.rect, Rect::new(16, 12, 428, 18));
    assert_eq!(main.font.pt, 12.0);
    assert_eq!(main.font.weight, 800);
    assert_eq!(main.fg, 128);
    assert_eq!(main.exstyle_value, 1_048_576);
    let sub = spec_of("$PROGSUBTEXT");
    assert_eq!(sub.rect, Rect::new(16, 32, 428, 14));
    assert_eq!(sub.font.pt, 9.0);
    assert_eq!(sub.font.weight, 400);
    assert_eq!(sub.fg, 128);

    // _PROGRESSSET: 50 % fills 217 px of the 434 px track at (13,60,·,12).
    assert!(progress.set_progress(50, "", "step 2"));
    assert_eq!(progress.percent, 50);
    assert_eq!(progress.form.text("$PROGMAINTEXT"), "Scanning...");
    assert_eq!(progress.form.text("$PROGSUBTEXT"), "step 2");
    assert_eq!(progress.main_text, "Scanning...");
    assert_eq!(progress.sub_text, "step 2");
    assert_eq!(progress.progress_rect, Some((13, 60, 217, 12)));
    assert_eq!(progress.back_rect, Some((230, 60, 217, 12)));

    assert!(progress.set_progress(100, "Done", ""));
    assert_eq!(progress.percent, 100);
    assert_eq!(progress.form.text("$PROGMAINTEXT"), "Done");
    assert_eq!(progress.form.text("$PROGSUBTEXT"), "step 2");
    assert_eq!(progress.progress_rect, Some((13, 60, 434, 12)));
    assert_eq!(progress.back_rect, Some((447, 60, 0, 12)));

    // Percent clamp fix.
    assert!(progress.set_progress(150, "", ""));
    assert_eq!(progress.percent, 100);
    assert_eq!(progress.progress_rect, Some((13, 60, 434, 12)));
    assert!(progress.set_progress(-10, "", ""));
    assert_eq!(progress.percent, 0);
    assert_eq!(progress.progress_rect, Some((13, 60, 0, 12)));
    assert_eq!(progress.back_rect, Some((13, 60, 434, 12)));

    progress.set_texts(Some("New main"), Some("New sub"));
    assert_eq!(progress.form.text("$PROGMAINTEXT"), "New main");
    assert_eq!(progress.form.text("$PROGSUBTEXT"), "New sub");

    progress.close();
    assert!(progress.is_closed());
    assert_ne!(
        unsafe { IsWindowEnabled(parent.hwnd) },
        0,
        "parent re-enabled"
    );
    assert!(!progress.form.is_visible());
    assert!(
        !progress.set_progress(10, "", ""),
        "closed overlay ignores updates"
    );
}

#[test]
fn progress_overlay_start_real_win32() {
    let resources = resources();
    let parent = dummy_parent(&resources);
    let mut options = ProgressOptions::start("", "");
    options.parent = Some(parent.hwnd);
    options.editor_origin = Some((0, 0));
    let mut progress = ProgressOverlay::open(&options, &resources).expect("F39 opens");

    assert_eq!(progress.kind, ProgressKind::Start);
    assert_eq!(progress.size(), (430, 8));
    assert_eq!(progress.kind.form_id(), "F39");
    let hwnd = progress.hwnd();
    assert_eq!(client_size(hwnd), (430, 8));
    let expected_start = if modtool_gui::native::offscreen_ui_enabled() {
        (-32000, -32000, 430, 8)
    } else {
        (585, 296, 430, 8)
    };
    assert_eq!(window_pos(hwnd), expected_start);
    assert_eq!(
        unsafe { IsWindowEnabled(parent.hwnd) },
        0,
        "parent disabled"
    );
    assert!(!progress.is_topmost(), "F39 has no WinSetOnTop call");
    let children = inspect::children(hwnd);
    assert_eq!(children.len(), 1);
    assert_eq!(children[0].class, "Static");
    let pic = progress
        .form
        .hwnd_by_instance("F39-I0001")
        .expect("picture");
    assert_eq!(unsafe { IsWindowEnabled(pic) }, 0, "$HPIC disabled");
    assert!(progress.form.hwnd_by_var("$PROGMAINTEXT").is_none());
    assert!(progress.form.hwnd_by_var("$PROGSUBTEXT").is_none());
    let spec = &progress.form.specs[0];
    assert_eq!(spec.instance, "F39-I0001");
    assert_eq!(spec.image, "progressstart.bmp");
    assert_eq!(spec.rect, Rect::new(0, 0, 430, 8));
    assert!(!spec.enabled);

    // _PROGRESSSETSTART: x=1,y=1,h=6, track width 428 (legacy hard-coded 428).
    assert!(progress.set_progress_start(50));
    assert_eq!(progress.percent, 50);
    assert_eq!(progress.progress_rect, Some((1, 1, 214, 6)));
    assert_eq!(progress.back_rect, Some((215, 1, 214, 6)));
    assert!(progress.set_progress_start(100));
    assert_eq!(progress.progress_rect, Some((1, 1, 428, 6)));
    assert_eq!(progress.back_rect, Some((429, 1, 0, 6)));
    assert!(progress.set_percent(25));
    assert_eq!(progress.progress_rect, Some((1, 1, 107, 6)));
    assert_eq!(progress.back_rect, Some((108, 1, 321, 6)));
    // F39 has no labels: text updates are ignored.
    progress.set_texts(Some("Main"), Some("Sub"));
    assert_eq!(progress.main_text, "");

    progress.close();
    assert!(progress.is_closed());
    assert_ne!(unsafe { IsWindowEnabled(parent.hwnd) }, 0);
    assert!(!progress.form.is_visible());
}
