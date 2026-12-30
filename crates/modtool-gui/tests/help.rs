//! The help window, on screen.

use std::path::Path;
use std::time::{Duration, Instant};

use modtool_gui::program::resources::Resources;
use modtool_gui::ui::form::{Lang, WindowSpec};
use modtool_gui::ui::native::{
    CreateOptions, ModalScope, NativeForm, UiEvent, drain_events, pump_messages, set_editor_origin,
};
use modtool_gui::windows::help;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetDlgItem, GetWindowRect, IsWindow, IsWindowVisible, PostMessageW, WM_COMMAND,
};

/// The program with the real help pages.
fn resources() -> Resources {
    let home = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ModTool_5.5/ModTool");
    let mut resources = Resources::discover(None, Some(&home.join("res")), None, None, None);
    resources.modtool_dir = Some(home);
    resources
}

fn run_until(what: &str, done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "{what}: {:?}",
            help::address()
        );
        pump_messages(10);
        // Windows of earlier steps may still report their end.
        let mut events = drain_events();
        events.retain(|event| !matches!(event, UiEvent::Destroyed { .. }));
        assert!(events.is_empty(), "the help keeps its events: {events:?}");
    }
}

fn shows(page: &str) {
    let end = page.to_lowercase();
    run_until(page, || {
        help::address().is_some_and(|address| address.to_lowercase().ends_with(&end))
    });
}

fn place(window: HWND) -> (i32, i32) {
    let mut area: RECT = unsafe { std::mem::zeroed() };
    unsafe { GetWindowRect(window, &mut area) };
    (area.left, area.top)
}

/// Presses a button the way a click does: through the message queue.
fn press(window: HWND, button: usize) {
    let table = modtool_gui::tables::form("F49").unwrap();
    let name = [
        "$IDBUTTON_BACK",
        "$IDBUTTON_CONTENT",
        "$IDBUTTON_EXIT",
        "$IDBUTTON_FARM",
    ][button];
    let place = table
        .controls
        .iter()
        .position(|control| control.var == name);
    let label = table.controls[place.unwrap()].rect;
    let found = (1..5000).find(|id| unsafe {
        let control = GetDlgItem(window, *id);
        if control.is_null() {
            return false;
        }
        let (x, y) = self::place(control);
        let (left, top) = self::place(window);
        (x - left, y - top) == (label.x, label.y)
    });
    let id = found.expect(name);
    unsafe {
        PostMessageW(
            window,
            WM_COMMAND,
            id as usize,
            GetDlgItem(window, id) as isize,
        )
    };
}

#[test]
fn one_window_with_the_real_pages_next_to_an_open_dialog() {
    let resources = resources();
    set_editor_origin((0, 0));
    let dialog = WindowSpec {
        title: "",
        width: 300,
        height: 120,
        style: 0x8000_0000, // WS_POPUP
        exstyle: 0,
        color_key: 0,
        background: 0xFFFFFF,
        function: "TEST",
        source_line: 0,
    };
    let options = CreateOptions::default();
    let dialog = NativeForm::create(&dialog, &[], &[], &resources, Lang::English, options).unwrap();
    dialog.show();
    let _open = ModalScope::enter(dialog.hwnd);

    help::show("#trigger", Lang::English, &resources);
    let window = help::window().unwrap();
    // The English pages were never part of the program (68271).
    shows("/html/ger/modtool.htm#trigger");
    assert!(unsafe { IsWindowVisible(window) } != 0);
    assert_eq!(place(window), (480, 51));

    // Its buttons work although a dialog is open.
    press(window, 3);
    shows("#farmeditor");
    // Back: Windows' browser control may leave the chapter out of the address.
    press(window, 0);
    run_until("back", || {
        help::address().is_some_and(|address| !address.contains("#farmeditor"))
    });
    press(window, 1);
    shows("#content");

    // "Close" only hides it; the next help button shows the same window.
    press(window, 2);
    run_until("closed", || unsafe { IsWindowVisible(window) } == 0);
    help::show_at("settings", Some((700, 20)), Lang::English, &resources);
    assert_eq!(help::window(), Some(window));
    shows("#settings");
    assert_eq!(place(window), (700, 20));

    // Another language has another page.
    help::close();
    assert!(unsafe { IsWindow(window) } == 0);
    help::show("#research", Lang::German, &resources);
    shows("/html/ger/modtool.htm#research");
}
