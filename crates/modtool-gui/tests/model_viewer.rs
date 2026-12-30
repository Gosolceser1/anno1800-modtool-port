//! The model viewer: ground, model, bar, mouse and menu.

use std::fs;
use std::path::Path;
use std::ptr::null;
use std::time::{Duration, Instant};

use modtool_gui::data::texts::GameTexts;
use modtool_gui::program::resources::Resources;
use modtool_gui::ui::form::Lang;
use modtool_gui::ui::native::{drain_events, pump_messages, wide};
use modtool_gui::windows::model_viewer;
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GW_CHILD, GetClientRect, GetWindow, GetWindowRect, IsWindowVisible, SendMessageW,
    WM_COMMAND, WM_MOUSEMOVE, WM_MOUSEWHEEL,
};

const RED: [u8; 3] = [250, 10, 20];

fn viewer() -> HWND {
    unsafe { FindWindowW(wide("ModToolModelViewer").as_ptr(), null()) }
}

fn pump(milliseconds: u64) {
    let end = Instant::now() + Duration::from_millis(milliseconds);
    while Instant::now() < end {
        pump_messages(10);
        drain_events();
    }
}

fn color((x, y): (i32, i32)) -> [u8; 3] {
    let [red, green, blue, _] = model_viewer::test_picture()
        .unwrap()
        .get_pixel(x as u32, y as u32)
        .0;
    [red, green, blue]
}

fn size(window: HWND) -> (i32, i32) {
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    unsafe { GetClientRect(window, &mut rect) };
    (rect.right, rect.bottom)
}

/// Object 77 with `data/x.cfg`: one red ground picture of 4 × 4 tiles.
fn write_model(home: &Path) {
    let all = home.join("EditorFiles").join("_tAll");
    let graphics = home.join("modgraphics").join("data");
    fs::create_dir_all(&all).unwrap();
    fs::create_dir_all(&graphics).unwrap();
    fs::write(
        all.join("77 [House].xml"),
        "<Asset><Values><Object><Variations><Item><Filename>data/x.cfg</Filename></Item>\
         </Variations></Object></Values></Asset>",
    )
    .unwrap();
    fs::write(
        graphics.join("x.cfg"),
        "<Config><Decals><Config><Type>Prop</Type><Extents.x>2</Extents.x><Extents.y>0</Extents.y>\
         <Extents.z>2</Extents.z><Materials><Config><cModelDiffTex>data/x.psd</cModelDiffTex>\
         </Config></Materials></Config></Decals></Config>",
    )
    .unwrap();
    // 4 × 4 pixels, uncompressed.
    let mut header = [0u32; 31];
    header[..5].copy_from_slice(&[124, 0x100F, 4, 4, 16]);
    header[18..26].copy_from_slice(&[32, 0x41, 0, 32, 0xFF, 0xFF00, 0xFF_0000, 0xFF00_0000]);
    header[26] = 0x1000;
    let mut dds = b"DDS ".to_vec();
    header
        .iter()
        .for_each(|value| dds.extend(value.to_le_bytes()));
    (0..16).for_each(|_| dds.extend([RED[0], RED[1], RED[2], 255]));
    fs::write(graphics.join("x_0.dds"), dds).unwrap();
}

#[test]
fn the_viewer_shows_the_model_and_follows_the_mouse() {
    let home = tempfile::tempdir().unwrap();
    write_model(home.path());
    unsafe { std::env::set_var("MODTOOL_APP_ROOT", home.path()) };
    let mut resources = Resources::discover(None, None, None, None, None);
    resources.editor_files = Some(home.path().join("EditorFiles"));
    let texts = GameTexts::default();
    texts.insert("77", "Small house");

    model_viewer::toggle(Lang::English, &resources, &texts, "77", 3);
    assert!(model_viewer::is_open());
    let window = viewer();
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    unsafe { GetWindowRect(window, &mut rect) };
    assert_eq!((rect.right - rect.left, rect.bottom - rect.top), (600, 600));
    pump(700);
    let canvas = unsafe { GetWindow(window, GW_CHILD) };
    let (width, height) = size(window);
    let middle = (width / 2, height / 2);
    assert_eq!(color(middle), RED);

    // Dragging down looks from above, the wheel goes away.
    let at = |x: i32, y: i32| ((y << 16) | x) as LPARAM;
    unsafe {
        SendMessageW(canvas, WM_MOUSEMOVE, 0, at(100, 100));
        SendMessageW(canvas, WM_MOUSEMOVE, 1, at(155, 155));
    }
    pump(100);
    let corner = (width / 2 - 60, height / 2 - 60);
    assert_eq!(color(corner), RED);
    unsafe { SendMessageW(window, WM_MOUSEWHEEL, (-1200i32 << 16) as usize, 0) };
    pump(100);
    assert_ne!(color(corner), RED);
    assert_eq!(color(middle), RED);

    // Without a model there is only the ground.
    model_viewer::show_object(&resources, &texts, "78", 3);
    pump(300);
    assert_ne!(color(middle), RED);

    model_viewer::set_visible(false);
    assert_eq!(unsafe { IsWindowVisible(window) }, 0);
    model_viewer::set_visible(true);
    assert_ne!(unsafe { IsWindowVisible(window) }, 0);
    // Menu: Exit
    unsafe { SendMessageW(window, WM_COMMAND, 103, 0) };
    assert!(!model_viewer::is_open());
    assert!(viewer().is_null());
}
