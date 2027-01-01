//! The windows over the editor: greyed out under a dialog, the title with its
//! wheel, the wait pictures and the loading window.

use std::path::Path;
use std::ptr::null_mut;
use std::time::{Duration, Instant};

use image::RgbaImage;
use modtool_gui::program::app::EditorKind;
use modtool_gui::program::loading_screen;
use modtool_gui::program::resources::Resources;
use modtool_gui::program::splash::{TITLE, TitleSplash, WaitSplash};
use modtool_gui::ui::desaturate::{ModalDesaturation, is_desaturated, set_test_setting};
use modtool_gui::ui::form::{Lang, WindowSpec};
use modtool_gui::ui::native::{
    CreateOptions, NativeForm, inspect, pump_messages, set_editor_origin,
};
use modtool_gui::ui::pictures::{self, Picture};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, DeleteDC, GetDC, ReleaseDC, SRCCOPY, SelectObject,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetClientRect, GetWindowLongPtrW, GetWindowRect, GetWindowTextW, IsWindow,
    IsWindowVisible, SendMessageW, WM_SETCURSOR, WS_EX_TOPMOST,
};

/// Where the editor window would be.
const EDITOR: (i32, i32) = (40, 30);

fn resources() -> Resources {
    let res = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ModTool_5.5/ModTool/res");
    set_editor_origin(EDITOR);
    Resources::discover(None, Some(&res), None, None, None)
}

/// A window in one colour.
fn window(background: u32) -> NativeForm {
    let window = WindowSpec {
        title: "",
        width: 300,
        height: 120,
        style: 0x8000_0000, // WS_POPUP
        exstyle: 0,
        color_key: 0,
        background,
        function: "TEST",
        source_line: 0,
    };
    let options = CreateOptions::default();
    let form = NativeForm::create(&window, &[], &[], &resources(), Lang::English, options).unwrap();
    form.show();
    pump_messages(0);
    form
}

/// The content of a window as the user sees it.
fn shot(window: HWND) -> RgbaImage {
    unsafe {
        let mut area: RECT = std::mem::zeroed();
        GetClientRect(window, &mut area);
        let picture = Picture::new(&RgbaImage::new(area.right as u32, area.bottom as u32)).unwrap();
        let source = GetDC(window);
        let target = CreateCompatibleDC(source);
        let old = SelectObject(target, picture.handle());
        BitBlt(target, 0, 0, area.right, area.bottom, source, 0, 0, SRCCOPY);
        SelectObject(target, old);
        DeleteDC(target);
        ReleaseDC(window, source);
        pictures::pixels(picture.handle()).unwrap()
    }
}

/// Whether the window shows the colour at the point. Other tests may keep the computer busy,
/// so the window is given two seconds to be drawn; a colour that never comes is printed.
fn shows(window: HWND, (x, y): (u32, u32), expected: [u8; 3]) -> bool {
    let end = Instant::now() + Duration::from_secs(2);
    loop {
        let colour = shot(window).get_pixel(x, y).0;
        if colour
            .iter()
            .zip(expected)
            .all(|(shown, expected)| shown.abs_diff(expected) <= 3)
        {
            return true;
        }
        if Instant::now() >= end {
            eprintln!("shows: {expected:?} expected at {x},{y}, {colour:?} seen");
            return false;
        }
        pump_messages(0);
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn place(window: HWND) -> (i32, i32, i32, i32) {
    let mut area: RECT = unsafe { std::mem::zeroed() };
    unsafe { GetWindowRect(window, &mut area) };
    (
        area.left,
        area.top,
        area.right - area.left,
        area.bottom - area.top,
    )
}

fn text(window: HWND) -> String {
    let mut buffer = [0; 100];
    let length = unsafe { GetWindowTextW(window, buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..length as usize])
}

fn topmost(window: HWND) -> bool {
    unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0 }
}

fn enabled(window: HWND) -> bool {
    unsafe { IsWindowEnabled(window) != 0 }
}

#[test]
fn a_window_under_a_dialog_is_blocked_and_loses_its_colours() {
    let resources = resources();
    let (parent, other) = (window(0x00C8_6432), window(0x0000_FF00));
    let full = [200, 100, 50];
    assert!(shows(parent.hwnd, (10, 10), full));

    set_test_setting(Some(-50));
    let effect = ModalDesaturation::on(parent.hwnd, &resources);
    assert!(effect.active() && !enabled(parent.hwnd) && is_desaturated(parent.hwnd));
    // 0, -20 and -40 % one after the other.
    assert!(shows(parent.hwnd, (10, 10), [161, 113, 89]));
    // Only one window at a time is grey.
    let second = ModalDesaturation::on(other.hwnd, &resources);
    assert!(second.active() && !enabled(other.hwnd) && !is_desaturated(other.hwnd));
    drop(second);
    // A dialog on a dialog leaves the blocked window blocked.
    drop(ModalDesaturation::block(parent.hwnd));
    assert!(!enabled(parent.hwnd));
    drop(effect);
    pump_messages(0);
    assert!(enabled(parent.hwnd) && !is_desaturated(parent.hwnd));
    assert!(shows(parent.hwnd, (10, 10), full));

    // The default setting: blocked, but in colour.
    set_test_setting(Some(0));
    let effect = ModalDesaturation::fixed(parent.hwnd, &resources, -50, -25);
    assert!(effect.active() && !enabled(parent.hwnd) && !is_desaturated(parent.hwnd));
    drop(effect);
    let effect = ModalDesaturation::unconditional(parent.hwnd, -100, -5);
    assert!(is_desaturated(parent.hwnd));
    assert!(shows(parent.hwnd, (10, 10), [125, 125, 125]));
    drop(effect);
    assert!(!ModalDesaturation::on(null_mut(), &resources).active());
}

#[test]
fn the_wheel_of_the_title_turns() {
    let title = TitleSplash::open(TITLE, &resources()).unwrap();
    let window = title.form.hwnd;
    assert_eq!(&place(window).0, &(EDITOR.0 + 426));
    assert_eq!(&place(window).1, &(EDITOR.1 + 51));
    // The program is busy: no messages are handled.
    let wheel = || image::imageops::crop_imm(&shot(window), 298, 425, 151, 137).to_image();
    let turned = (0..50).any(|_| {
        let before = wheel();
        std::thread::sleep(Duration::from_millis(30));
        before != wheel()
    });
    assert!(turned);
    drop(title);
    assert_eq!(unsafe { IsWindow(window) }, 0);
}

#[test]
fn the_wait_pictures_have_three_texts() {
    let resources = resources();
    let start = WaitSplash::at_start(null_mut(), Lang::German, &resources).unwrap();
    let (x, y, ..) = place(start.form.hwnd);
    assert_eq!((x, y), (EDITOR.0 + 570, EDITOR.1 + 376));
    assert!(topmost(start.form.hwnd));
    start.set_texts("left", "middle", "right");
    let texts = ["$ISTATUS_L", "$ISTATUS", "$ISTATUS_R"].map(|label| start.form.text(label));
    assert_eq!(texts, ["left", "middle", "right"]);
    pump_messages(0);
    let german = shot(start.form.hwnd);
    drop(start);

    // Only German and English have a picture of their own.
    let french = WaitSplash::at_start(null_mut(), Lang::French, &resources).unwrap();
    assert!(french.form.image_bitmap_handle("$HPIC").is_some());
    pump_messages(0);
    assert_ne!(shot(french.form.hwnd), german);

    let restart = WaitSplash::at_restart(null_mut(), Lang::German, &resources).unwrap();
    let (x, y, ..) = place(restart.form.hwnd);
    assert_eq!((x, y), (EDITOR.0 + 578, EDITOR.1 + 306));
    assert!(!topmost(restart.form.hwnd));
}

#[test]
fn the_loading_window_covers_the_editor() {
    let resources = resources();
    let editor = window(0x00C8_6432);
    set_editor_origin(EDITOR);
    set_test_setting(Some(-1));
    loading_screen::show(EditorKind::Farm, editor.hwnd, Lang::German, &resources);
    let window = loading_screen::window().unwrap();
    assert_eq!(place(window), (EDITOR.0, EDITOR.1, 1600, 692));
    assert!(topmost(window) && is_desaturated(editor.hwnd));
    let texts: Vec<_> = inspect::children(window)
        .iter()
        .map(|child| text(child.hwnd as HWND))
        .collect();
    assert!(texts.iter().any(|text| text == "Lade..."), "{texts:?}");
    let farm = shot(window);
    let picture = image::open(resources.res_file("empty_farm.jpg").unwrap()).unwrap();
    let picture = pictures::resized(&picture.to_rgba8(), 1448, 652);
    for (x, y) in [(100, 100), (724, 326), (1200, 500)] {
        let (shown, expected) = (farm.get_pixel(x, y + 40).0, picture.get_pixel(x, y).0);
        assert!((0..3).all(|channel| shown[channel].abs_diff(expected[channel]) <= 3));
    }
    // The mouse shows that the program is busy.
    let answer = unsafe { SendMessageW(window, WM_SETCURSOR, window as usize, 1) };
    assert_eq!(answer, 1);
    // It is already open.
    loading_screen::show(EditorKind::Item, null_mut(), Lang::German, &resources);
    assert_eq!(loading_screen::window(), Some(window));

    loading_screen::hide();
    assert_eq!(loading_screen::window(), None);
    assert_eq!(unsafe { IsWindow(window) }, 0);
    assert!(enabled(editor.hwnd) && !is_desaturated(editor.hwnd));

    loading_screen::show(EditorKind::Item, null_mut(), Lang::German, &resources);
    assert_ne!(shot(loading_screen::window().unwrap()), farm);
    // The next editor appears together with its object.
    editor.hide();
    loading_screen::reveal(&editor, false, Lang::German, &resources);
    assert_eq!(loading_screen::window(), None);
    assert_ne!(unsafe { IsWindowVisible(editor.hwnd) }, 0);

    // The world map opens over the editor instead.
    loading_screen::show(EditorKind::WorldMap, editor.hwnd, Lang::German, &resources);
    assert_eq!(loading_screen::window(), None);
}
