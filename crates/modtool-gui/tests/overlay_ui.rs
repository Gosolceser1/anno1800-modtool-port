//! Native overlay/splash tests: F05 `TITLESPLASH`, F12 `SHOWWAITSPLASH`,
//! F13 `SHOWWAITSPLASH2`, F45 `DISPLAYWINDOW` / `SHOWEMPTYGUI` /
//! `HIDEEMPTYGUI` / `SHOWSCREENSHOTGUI` and `DESATURATEGUI_ON/OFF`.
//!
//! Real Win32 windows and controls are created from `form_data_extra` / the
//! dynamic builders; no sleeping, no screenshots.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use image::RgbaImage;
use modtool_gui::app::EditorKind;
use modtool_gui::form::{Kind, Lang, WindowSpec};
use modtool_gui::form_data_extra::{self, ExtraFormSpec};
use modtool_gui::native::{
    CreateOptions, NativeForm, inspect, offscreen_ui_enabled, pump_messages,
};
use modtool_gui::overlay_ui::{
    self, DESATURATION_DEFAULT_STEP, Desaturation, DisplayWindowOptions, EMPTY_BACK_DRAW_RECT,
    OverlayAppMode, TITLE_DEFAULT_BACKGROUND, TITLE_EXTRACT_BACKGROUND, TITLE_WHEEL_CONTROL_ID,
    TITLE_WHEEL_MIN_DELAY_MS, TITLE_WHEEL_POS, TITLE_WHEEL_STYLE, TitlesSplash,
    TitlesSplashOptions, TransitionOverlay, WAIT_DEFAULT_SCREEN, WaitSplash, WaitSplashKind,
    WaitSplashOptions, capture_window_client, client_area_rect, desaturate_rgba,
    desaturate_rgba_steps, desaturation_step_schedule, saturation_factor,
};
use modtool_gui::resources::Resources;
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{ClientToScreen, DIBSECTION, GetObjectW, HGDIOBJ};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GWL_STYLE, GetClientRect, GetParent, GetWindowLongPtrW, GetWindowRect,
    GetWindowTextW, IsWindow, IsWindowVisible, SendMessageW, WS_CHILD, WS_EX_LAYERED,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT,
};

/// `STM_GETIMAGE` — returns the HBITMAP of a `STATIC` picture control.
const STM_GETIMAGE: u32 = 0x0173;

/// Serializes the tests that activate the process-wide `$G_DESATURATEGUI`
/// single slot (`Desaturation::on` / `TransitionOverlay` with `$SHADE`):
/// `cargo test` runs tests in one binary on parallel threads.
static DESAT_TEST_LOCK: Mutex<()> = Mutex::new(());

fn desat_lock() -> MutexGuard<'static, ()> {
    DESAT_TEST_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn resources() -> Resources {
    Resources::discover(None, None, None, None, None)
}

/// `NativeForm::show` parks on-screen windows at (-32000,-32000) when
/// `MODTOOL_OFFSCREEN_UI=1`; assert the production origin when running
/// on-screen and the off-screen park position in test-safe mode.
fn assert_shown_origin(hwnd: HWND, expected: (i32, i32)) {
    let (wx, wy, _, _) = window_rect(hwnd);
    const OFFSCREEN: i32 = -32000;
    if offscreen_ui_enabled() && expected.0 > OFFSCREEN + 1000 && expected.1 > OFFSCREEN + 1000 {
        assert_eq!((wx, wy), (OFFSCREEN, OFFSCREEN));
    } else {
        assert_eq!((wx, wy), expected);
    }
}

/// Screen rectangle `(x, y, width, height)` of `hwnd`'s client area.
fn client_rect_screen(hwnd: HWND) -> (i32, i32, i32, i32) {
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    assert_ne!(unsafe { GetClientRect(hwnd, &mut rect) }, 0);
    let mut origin = POINT { x: 0, y: 0 };
    assert_ne!(unsafe { ClientToScreen(hwnd, &mut origin) }, 0);
    (
        origin.x,
        origin.y,
        rect.right - rect.left,
        rect.bottom - rect.top,
    )
}

/// Small visible popup parent for desaturation overlay tests (parked off-screen
/// by `MODTOOL_OFFSCREEN_UI=1`).
fn dummy_parent(resources: &Resources, width: i32, height: i32) -> NativeForm {
    let window = WindowSpec {
        title: "desat-parent",
        width,
        height,
        // WS_POPUP | WS_VISIBLE
        style: 0x8000_0000 | 0x1000_0000,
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
            hidden: false,
            ..CreateOptions::default()
        },
    )
    .expect("dummy parent window")
}

fn synthetic_frame(width: u32, height: u32) -> RgbaImage {
    RgbaImage::from_fn(width, height, |x, y| match (x + y) % 4 {
        0 => image::Rgba([255, 0, 0, 255]),
        1 => image::Rgba([200, 100, 50, 255]),
        2 => image::Rgba([0, 128, 255, 128]),
        _ => image::Rgba([10, 20, 30, 0]),
    })
}

fn window_rect(hwnd: HWND) -> (i32, i32, i32, i32) {
    let mut rect: RECT = unsafe { std::mem::zeroed() };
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

fn relative_rect(form: &modtool_gui::native::NativeForm, hwnd: HWND) -> (i32, i32, i32, i32) {
    let (wx, wy, _, _) = window_rect(form.hwnd);
    let (x, y, w, h) = window_rect(hwnd);
    (x - wx, y - wy, w, h)
}

fn window_text(hwnd: HWND) -> String {
    let mut buffer = [0u16; 1024];
    let len = unsafe { GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..len.max(0) as usize])
}

fn exstyle(hwnd: HWND) -> u32 {
    unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 }
}

fn is_visible(hwnd: HWND) -> bool {
    unsafe { IsWindowVisible(hwnd) != 0 }
}

fn style(hwnd: HWND) -> u32 {
    unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 }
}

/// Read pixel `(x, y)` from the 32-bit top-down DIB currently installed on a
/// `STATIC` picture control via `STM_SETIMAGE`.
fn bitmap_pixel(hwnd: HWND, x: u32, y: u32) -> Option<[u8; 4]> {
    let handle = unsafe { SendMessageW(hwnd, STM_GETIMAGE, 0, 0) };
    if handle == 0 {
        return None;
    }
    let mut section: DIBSECTION = unsafe { std::mem::zeroed() };
    let got = unsafe {
        GetObjectW(
            handle as HGDIOBJ,
            std::mem::size_of::<DIBSECTION>() as i32,
            &mut section as *mut DIBSECTION as *mut c_void,
        )
    };
    if got == 0 || section.dsBm.bmBits.is_null() || section.dsBmih.biBitCount != 32 {
        return None;
    }
    let width = section.dsBmih.biWidth;
    let height = section.dsBmih.biHeight.abs();
    if width <= 0 || height == 0 || x >= width as u32 || y >= height as u32 {
        return None;
    }
    let offset = ((y * width as u32 + x) * 4) as usize;
    let bytes = unsafe { (section.dsBm.bmBits as *const u8).add(offset) };
    let (b, g, r, a) = unsafe { (*bytes, *bytes.add(1), *bytes.add(2), *bytes.add(3)) };
    Some([r, g, b, a])
}

fn bitmap_handle_alive(handle: isize) -> bool {
    if handle == 0 {
        return false;
    }
    let mut section: DIBSECTION = unsafe { std::mem::zeroed() };
    let got = unsafe {
        GetObjectW(
            handle as HGDIOBJ,
            std::mem::size_of::<DIBSECTION>() as i32,
            &mut section as *mut DIBSECTION as *mut c_void,
        )
    };
    got != 0
}

/// Scratch directory for generated resource directories (never `%TEMP%`).
fn scratch_subdir(name: &str) -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp/gif");
    std::fs::create_dir_all(&root).expect("create target/tmp/gif");
    let dir = root.join(format!("{name}_{}", std::process::id()));
    if dir.exists() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    std::fs::create_dir_all(&dir).expect("create scratch resource dir");
    dir
}

/// Minimal valid 2x2 two-frame GIF (`loop_count` extra repeats, 5 cs delays)
/// used to exercise the splash's finite-loop handling without the shipped
/// endless wheel asset. Transparent index 0; frame 0 fully opaque red/blue
/// checker, frame 1 blue at (0,0) drawn over it.
fn tiny_loop_gif(loop_count: Option<u16>) -> Vec<u8> {
    fn sub_blocks(out: &mut Vec<u8>, payload: &[u8]) {
        for chunk in payload.chunks(255) {
            out.push(chunk.len() as u8);
            out.extend_from_slice(chunk);
        }
        out.push(0);
    }
    fn lzw_three_literals() -> Vec<u8> {
        // min code size 2: clear=4, end=5, initial width 3 bits. Emitting
        // clear before every literal keeps the width at 3 bits.
        let mut bytes = Vec::new();
        let mut acc = 0u32;
        let mut bits = 0u32;
        let mut push = |code: u16, width: u32, bytes: &mut Vec<u8>| {
            acc |= u32::from(code) << bits;
            bits += width;
            while bits >= 8 {
                bytes.push((acc & 0xFF) as u8);
                acc >>= 8;
                bits -= 8;
            }
        };
        for pixel in [0u16, 1, 1, 0] {
            push(4, 3, &mut bytes); // clear
            push(pixel, 3, &mut bytes); // literal
        }
        push(5, 3, &mut bytes); // end
        if bits > 0 {
            bytes.push((acc & 0xFF) as u8);
        }
        bytes
    }
    let mut data = Vec::new();
    data.extend_from_slice(b"GIF89a");
    data.extend_from_slice(&2u16.to_le_bytes());
    data.extend_from_slice(&2u16.to_le_bytes());
    data.extend_from_slice(&[0x80, 0, 0]); // GCT flag, size code 0 (2 entries)
    data.extend_from_slice(&[255, 0, 0, 0, 0, 255]); // red, blue
    if let Some(count) = loop_count {
        data.extend_from_slice(&[0x21, 0xFF, 0x0B]);
        data.extend_from_slice(b"NETSCAPE2.0");
        data.extend_from_slice(&[0x03, 0x01]);
        data.extend_from_slice(&count.to_le_bytes());
        data.push(0);
    }
    // Frame 0: delay 5 cs, disposal 1, opaque 2x2 checker.
    data.extend_from_slice(&[0x21, 0xF9, 0x04, 0x04, 5, 0, 0, 0]);
    data.extend_from_slice(&[0x2C, 0, 0, 0, 0, 2, 0, 2, 0, 0, 2]);
    sub_blocks(&mut data, &lzw_three_literals());
    // Frame 1: delay 5 cs, disposal 1, transparent index 0, 1x1 blue at (0,0).
    data.extend_from_slice(&[0x21, 0xF9, 0x04, 0x05, 5, 0, 0, 0]);
    data.extend_from_slice(&[0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2]);
    let mut one = Vec::new();
    {
        // clear, literal 1, end at 3 bits.
        let mut acc = 0u32;
        let mut bits = 0u32;
        for (code, width) in [(4u16, 3u32), (1, 3), (5, 3)] {
            acc |= u32::from(code) << bits;
            bits += width;
        }
        one.push((acc & 0xFF) as u8);
        one.push(((acc >> 8) & 0xFF) as u8);
    }
    sub_blocks(&mut data, &one);
    data.push(0x3B);
    data
}

fn class_counts(hwnd: HWND) -> (BTreeMap<String, usize>, usize) {
    let children = inspect::children(hwnd);
    let mut by_class: BTreeMap<String, usize> = BTreeMap::new();
    for child in &children {
        *by_class.entry(child.class.clone()).or_default() += 1;
    }
    (by_class, children.len())
}

/// Inventory rows contributed by menus: each context menu + each menu item
/// (Product: 2 + 17 = 19 of the 228 inventory instances).
fn menu_rows(spec: &ExtraFormSpec) -> usize {
    spec.menus.len()
        + spec
            .menus
            .iter()
            .map(|menu| menu.items.len())
            .sum::<usize>()
}

// ---------------------------------------------------------------------------
// F05 TITLESPLASH
// ---------------------------------------------------------------------------

#[test]
fn titles_splash_creates_native_f05_form_with_animated_wheel_gif() {
    let res = resources();
    let splash = TitlesSplash::open(TitlesSplashOptions::default(), &res)
        .expect("TITLESPLASH (F05) native form is created");
    let hwnd = splash.hwnd();
    let (_, _, w, h) = window_rect(hwnd);
    assert_eq!((w, h), (748, 590));
    assert!(exstyle(hwnd) & WS_EX_LAYERED != 0, "F05 is WS_EX_LAYERED");
    assert!(is_visible(hwnd));
    assert_eq!(splash.background, TITLE_DEFAULT_BACKGROUND);
    assert_eq!(splash.background, "bigback3.bmp");
    // Source position: $G_GUI_X + (1600-748)/2, $G_GUI_Y + (692-590)/2.
    let (editor_x, editor_y) = overlay_ui::centered_editor_origin();
    assert_shown_origin(
        hwnd,
        (editor_x + (1600 - 748) / 2, editor_y + (692 - 590) / 2),
    );

    // Two real Win32 controls, matching the original dump: $HGIF01 animated
    // wheel (43312, id 3) above $BACKPIC (43313, 0,0,748,590).
    let (classes, total) = class_counts(hwnd);
    assert_eq!(
        total, 2,
        "F05 runtime controls ($HGIF01 + $BACKPIC): {classes:?}"
    );
    assert_eq!(classes.get("Static").copied(), Some(2));
    let backpic = splash.form.hwnd_by_var("$BACKPIC").expect("$BACKPIC");
    assert_eq!(relative_rect(&splash.form, backpic), (0, 0, 748, 590));
    let spec = splash
        .form
        .specs
        .iter()
        .find(|spec| spec.var == "$BACKPIC")
        .expect("$BACKPIC spec");
    assert_eq!(spec.kind, Kind::Pic);
    assert_eq!(spec.instance, "F05-I0002");
    assert_eq!(spec.line, 43313);
    assert_eq!(spec.image, "bigback3.bmp");
    if res.res_file(TITLE_DEFAULT_BACKGROUND).is_some() {
        let bitmap = unsafe { SendMessageW(backpic, STM_GETIMAGE, 0, 0) };
        assert_ne!(bitmap, 0, "$BACKPIC shows the bigback3.bmp bitmap");
    }

    // $HGIF01: real STATIC child at source rect (298,425) = wheel.gif 151x137,
    // with the style observed in r10-title-splash-controls.txt.
    assert!(
        TitlesSplash::wheel_gif_path(&res).is_some(),
        "shipped wheel.gif is discoverable"
    );
    let wheel = splash.wheel_hwnd().expect("$HGIF01 animated wheel control");
    assert_ne!(unsafe { IsWindow(wheel) }, 0);
    assert_eq!(TITLE_WHEEL_POS, (298, 425));
    assert_eq!(relative_rect(&splash.form, wheel), (298, 425, 151, 137));
    assert_eq!(TITLE_WHEEL_STYLE, 0x5002_010E);
    assert_eq!(style(wheel), TITLE_WHEEL_STYLE);
    assert_eq!(exstyle(wheel), 0);
    assert!(splash.wheel_visible());
    let children = inspect::children(hwnd);
    assert_eq!(children.len(), 2);
    let wheel_info = children
        .iter()
        .find(|child| child.hwnd == wheel as isize)
        .expect("wheel child in inspect::children");
    assert_eq!(wheel_info.class, "Static");
    assert_eq!(wheel_info.id, TITLE_WHEEL_CONTROL_ID as i32);
    assert_eq!(wheel_info.id, 3, "dump id=3 for $HGIF01");
    assert_eq!(wheel_info.style, TITLE_WHEEL_STYLE);
    assert_eq!(
        children.first().map(|child| child.hwnd),
        Some(wheel as isize),
        "wheel is topmost above $BACKPIC (z-order matches dump order)"
    );

    // First frame is installed on the control (STM_SETIMAGE 32bpp DIB),
    // composited over the bigback3.bmp crop at (298,425).
    let first_bitmap = unsafe { SendMessageW(wheel, STM_GETIMAGE, 0, 0) };
    assert_ne!(first_bitmap, 0, "$HGIF01 shows frame 0");
    assert_eq!(bitmap_pixel(wheel, 72, 12), Some([24, 27, 28, 255]));
    assert_eq!(bitmap_pixel(wheel, 0, 0), Some([236, 212, 167, 255]));
    assert_eq!(splash.wheel_frame_count(), 9);
    assert_eq!(splash.wheel_frame_index(), 0);
    assert_eq!(splash.wheel_frame_delays_ms(), &[20; 9]);
    assert!(
        splash
            .wheel_frame_delays_ms()
            .iter()
            .all(|&delay| delay >= TITLE_WHEEL_MIN_DELAY_MS)
    );
    assert_eq!(splash.wheel_loop_count(), Some(0));
    assert_eq!(splash.wheel_cycles_completed(), 0);
    assert!(!splash.wheel_finished());
    assert!(splash.wheel_timer_active());
    assert_eq!(splash.wheel_timer_interval_ms(), 20);
    assert_eq!(splash.wheel_paint_count(), 1);
    let rendered = splash.wheel_rendered_frame(0).expect("rendered frame 0");
    assert_eq!(rendered.dimensions(), (151, 137));
    assert_eq!(rendered.get_pixel(72, 12).0, [24, 27, 28, 255]);
    assert_eq!(rendered.get_pixel(0, 0).0, [236, 212, 167, 255]);

    // Runtime no longer skips the GIF row; the generated table keeps its
    // historical skipped row because the wheel is built dynamically.
    assert_eq!(splash.gif_error(), None);
    assert!(
        splash.gif_skipped().is_empty(),
        "F05-I0001 is drawn at runtime, not skipped"
    );
    let table = form_data_extra::form("F05").expect("F05 table");
    assert_eq!(table.inventory_total, 2);
    assert_eq!(table.controls.len(), 1);
    assert_eq!(table.skipped.len(), 1);
    assert_eq!(table.skipped[0].instance, "F05-I0001");
    assert_eq!(table.skipped[0].kind, "GIF");
    assert_eq!(
        table.controls.len() + table.skipped.len() + menu_rows(table),
        table.inventory_total,
        "1 Pic + 1 skipped GIF row = 2 inventory instances"
    );

    // Show / hide / delete lifecycle (wheel visibility follows the splash).
    splash.hide();
    assert!(!splash.is_visible());
    assert!(!splash.wheel_visible());
    splash.show();
    assert!(splash.is_visible());
    assert!(splash.wheel_visible());
    let wheel_hwnd = wheel;
    splash.close();
    assert_eq!(unsafe { IsWindow(hwnd) }, 0, "close() destroys $TITLEGUI");
    assert_eq!(
        unsafe { IsWindow(wheel_hwnd) },
        0,
        "close() destroys $HGIF01"
    );
}

#[test]
fn titles_splash_wheel_advance_tick_paint_and_cleanup() {
    let res = resources();
    let mut splash =
        TitlesSplash::open(TitlesSplashOptions::default(), &res).expect("splash with wheel");
    let wheel = splash.wheel_hwnd().expect("wheel control");
    assert_eq!(splash.wheel_frame_count(), 9);
    let bitmap0 = splash.wheel_bitmap_handle().expect("frame 0 bitmap");
    assert_eq!(
        unsafe { SendMessageW(wheel, STM_GETIMAGE, 0, 0) } as isize,
        bitmap0
    );

    // 19 ms: frame 0's 20 ms delay has not elapsed yet.
    assert!(!splash.advance_wheel(19));
    assert_eq!(splash.wheel_frame_index(), 0);
    assert_eq!(splash.wheel_paint_count(), 1);
    assert_eq!(splash.wheel_bitmap_handle(), Some(bitmap0));

    // 1 ms more: frame 1 is painted and replaces/deletes the previous DIB.
    assert!(splash.advance_wheel(1));
    assert_eq!(splash.wheel_frame_index(), 1);
    assert_eq!(splash.wheel_paint_count(), 2);
    let bitmap1 = splash.wheel_bitmap_handle().expect("frame 1 bitmap");
    assert_ne!(bitmap1, bitmap0);
    assert!(
        !bitmap_handle_alive(bitmap0),
        "replaced frame bitmap is deleted"
    );
    assert!(bitmap_handle_alive(bitmap1));
    assert_eq!(bitmap_pixel(wheel, 79, 9), Some([234, 234, 234, 255]));
    assert_eq!(bitmap_pixel(wheel, 76, 12), Some([201, 203, 201, 255]));
    let rendered1 = splash.wheel_rendered_frame(1).expect("rendered frame 1");
    assert_eq!(bitmap_pixel(wheel, 5, 5), Some(rendered1.get_pixel(5, 5).0));

    // Advance through frames 2..=8 (7 * 20 ms) and loop at 180 ms.
    assert!(splash.advance_wheel(140));
    assert_eq!(splash.wheel_frame_index(), 8);
    assert_eq!(splash.wheel_cycles_completed(), 0);
    assert!(!splash.advance_wheel(19));
    assert_eq!(splash.wheel_frame_index(), 8);
    assert!(splash.advance_wheel(1));
    assert_eq!(splash.wheel_frame_index(), 0);
    assert_eq!(splash.wheel_cycles_completed(), 1);
    assert!(!splash.wheel_finished(), "NETSCAPE loop 0 = endless");
    assert!(splash.wheel_timer_active());

    // Whole cycles fast-forward: 3 full cycles + 100 ms (5 frames).
    assert!(splash.advance_wheel(180 * 3 + 100));
    assert_eq!(splash.wheel_cycles_completed(), 4);
    assert_eq!(splash.wheel_frame_index(), 5);

    // Direct paint of frame 3 installs its composite DIB.
    let before_paint = splash.wheel_bitmap_handle().unwrap();
    assert!(splash.paint_wheel_frame(3));
    assert_eq!(splash.wheel_frame_index(), 3);
    let bitmap3 = splash.wheel_bitmap_handle().unwrap();
    assert_ne!(bitmap3, before_paint);
    assert!(!bitmap_handle_alive(before_paint));
    let rendered3 = splash.wheel_rendered_frame(3).unwrap();
    for (x, y) in [(0, 0), (72, 12), (75, 68), (140, 130)] {
        assert_eq!(
            bitmap_pixel(wheel, x, y),
            Some(rendered3.get_pixel(x, y).0),
            "frame 3 pixel ({x},{y})"
        );
    }
    assert!(!splash.paint_wheel_frame(9), "out-of-range frame rejected");
    assert_eq!(splash.wheel_frame_index(), 3);

    // Deterministic `tick(now)` uses the last-tick instant.
    let base = splash.wheel_last_tick().expect("wheel clock");
    assert!(!splash.tick(base + Duration::from_millis(19)));
    assert_eq!(splash.wheel_frame_index(), 3);
    assert!(splash.tick(base + Duration::from_millis(20)));
    assert_eq!(splash.wheel_frame_index(), 4);
    assert!(!splash.tick(base + Duration::from_millis(25)));
    assert_eq!(splash.wheel_frame_index(), 4);
    assert!(splash.tick(base + Duration::from_millis(40)));
    assert_eq!(splash.wheel_frame_index(), 5);
    assert!(!splash.tick(base + Duration::from_millis(40)));

    // close() / Drop destroy the wheel child, delete its last bitmap and stop
    // the timer.
    let wheel_hwnd = wheel;
    let last_bitmap = splash.wheel_bitmap_handle().unwrap();
    let splash_hwnd = splash.hwnd();
    splash.close();
    assert_eq!(unsafe { IsWindow(splash_hwnd) }, 0);
    assert_eq!(unsafe { IsWindow(wheel_hwnd) }, 0);
    assert!(!bitmap_handle_alive(last_bitmap), "wheel bitmap deleted");

    let (wheel2, bitmap2);
    {
        let mut dropped =
            TitlesSplash::open(TitlesSplashOptions::default(), &res).expect("second splash");
        wheel2 = dropped.wheel_hwnd().unwrap();
        assert!(dropped.advance_wheel(20));
        bitmap2 = dropped.wheel_bitmap_handle().unwrap();
        assert!(bitmap_handle_alive(bitmap2));
    }
    assert_eq!(unsafe { IsWindow(wheel2) }, 0, "Drop destroys the wheel");
    assert!(!bitmap_handle_alive(bitmap2), "Drop deletes the bitmap");
}

#[test]
fn titles_splash_wheel_honors_finite_loop_count_from_gif() {
    let dir = scratch_subdir("overlay_loop");
    std::fs::write(dir.join("wheel.gif"), tiny_loop_gif(Some(1))).expect("write tiny gif");
    let res = Resources::discover(None, Some(&dir), None, None, None);
    let mut splash = TitlesSplash::open(
        TitlesSplashOptions {
            background: TITLE_DEFAULT_BACKGROUND,
            position: Some((0, 0)),
        },
        &res,
    )
    .expect("splash with generated wheel.gif");
    assert_eq!(splash.gif_error(), None);
    assert!(splash.gif_skipped().is_empty());
    let wheel = splash.wheel_hwnd().expect("tiny wheel control");
    assert_eq!(relative_rect(&splash.form, wheel), (298, 425, 2, 2));
    assert_eq!(style(wheel), TITLE_WHEEL_STYLE);
    assert_eq!(splash.wheel_frame_count(), 2);
    assert_eq!(splash.wheel_frame_delays_ms(), &[50, 50]);
    assert_eq!(splash.wheel_loop_count(), Some(1));
    assert_eq!(splash.wheel_frame_index(), 0);
    assert!(splash.wheel_timer_active());
    assert_eq!(splash.wheel_timer_interval_ms(), 50);
    // Frame 0: opaque 2x2 red/blue checker.
    assert_eq!(bitmap_pixel(wheel, 0, 0), Some([255, 0, 0, 255]));
    assert_eq!(bitmap_pixel(wheel, 1, 0), Some([0, 0, 255, 255]));
    // Frame 1 draws blue over (0,0).
    assert!(!splash.advance_wheel(49));
    assert!(splash.advance_wheel(1));
    assert_eq!(splash.wheel_frame_index(), 1);
    assert_eq!(bitmap_pixel(wheel, 0, 0), Some([0, 0, 255, 255]));
    assert_eq!(bitmap_pixel(wheel, 1, 1), Some([255, 0, 0, 255]));

    // Loop count 1 = one extra repetition after the first play (2 passes).
    assert!(splash.advance_wheel(50));
    assert_eq!(splash.wheel_frame_index(), 0);
    assert_eq!(splash.wheel_cycles_completed(), 1);
    assert!(!splash.wheel_finished());
    assert!(splash.wheel_timer_active());
    assert!(splash.advance_wheel(50));
    assert_eq!(splash.wheel_frame_index(), 1);
    assert_eq!(splash.wheel_cycles_completed(), 1);
    assert!(!splash.wheel_finished());
    assert!(
        !splash.advance_wheel(50),
        "finishing holds the last frame without a repaint"
    );
    assert_eq!(splash.wheel_frame_index(), 1);
    assert_eq!(splash.wheel_cycles_completed(), 2);
    assert!(splash.wheel_finished());
    assert!(
        !splash.wheel_timer_active(),
        "timer stops when finite playback finishes"
    );
    assert!(!splash.advance_wheel(500));
    assert_eq!(splash.wheel_frame_index(), 1);
    splash.close();

    // Huge single dt also stops after exactly 2 passes on frame 1.
    let mut big = TitlesSplash::open(
        TitlesSplashOptions {
            background: TITLE_DEFAULT_BACKGROUND,
            position: Some((0, 0)),
        },
        &res,
    )
    .expect("fresh finite splash");
    assert!(big.advance_wheel(10_000));
    assert_eq!(big.wheel_frame_index(), 1);
    assert_eq!(big.wheel_cycles_completed(), 2);
    assert!(big.wheel_finished());
    assert!(!big.wheel_timer_active());
    big.close();

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn titles_splash_wheel_timer_advances_frames_while_pumping_messages() {
    let res = resources();
    let splash =
        TitlesSplash::open(TitlesSplashOptions::default(), &res).expect("splash with timer");
    let wheel = splash.wheel_hwnd().expect("wheel control");
    assert!(splash.wheel_timer_active());
    assert_eq!(splash.wheel_frame_index(), 0);

    // `SetTimer`/`TimerProc` callbacks fire on the creating thread while it
    // pumps messages; offscreen parked windows still receive timer callbacks.
    let started = std::time::Instant::now();
    let mut advanced = false;
    while started.elapsed() < Duration::from_millis(400) && !advanced {
        let _ = pump_messages(15);
        advanced = splash.wheel_frame_index() != 0;
    }
    assert!(
        advanced,
        "timer callback should advance the wheel (frame {}, active {})",
        splash.wheel_frame_index(),
        splash.wheel_timer_active()
    );
    assert!(splash.wheel_paint_count() >= 2);
    assert_eq!(
        splash.wheel_bitmap_handle(),
        Some(unsafe { SendMessageW(wheel, STM_GETIMAGE, 0, 0) } as isize)
    );

    // Closing kills and unregisters the timer; further pumping must not call
    // the callback on freed playback state.
    let wheel_hwnd = wheel;
    splash.close();
    assert_eq!(unsafe { IsWindow(wheel_hwnd) }, 0);
    let after_close = std::time::Instant::now();
    while after_close.elapsed() < Duration::from_millis(80) {
        let _ = pump_messages(15);
    }
}

#[test]
fn titles_splash_missing_or_corrupt_wheel_is_reported_and_degrades_gracefully() {
    // Missing wheel.gif: splash still opens with $BACKPIC only.
    let missing_dir = scratch_subdir("overlay_missing");
    let missing_res = Resources::discover(None, Some(&missing_dir), None, None, None);
    assert_eq!(TitlesSplash::wheel_gif_path(&missing_res), None);
    let mut missing = TitlesSplash::open(
        TitlesSplashOptions {
            background: TITLE_DEFAULT_BACKGROUND,
            position: Some((0, 0)),
        },
        &missing_res,
    )
    .expect("splash opens without wheel.gif");
    assert_eq!(missing.wheel_hwnd(), None);
    assert_eq!(missing.wheel_frame_count(), 0);
    assert_eq!(missing.wheel_frame_index(), 0);
    assert!(!missing.wheel_visible());
    assert!(missing.wheel_finished());
    let error = missing.gif_error().expect("missing wheel.gif reported");
    assert!(error.contains("wheel.gif"), "{error}");
    let skipped = missing.gif_skipped();
    assert_eq!(skipped.len(), 1);
    assert_eq!(skipped[0].instance, "F05-I0001");
    assert_eq!(skipped[0].kind, "GIF");
    let (_, total) = class_counts(missing.hwnd());
    assert_eq!(total, 1, "only $BACKPIC without wheel.gif");
    assert!(!missing.advance_wheel(100));
    assert!(!missing.tick(std::time::Instant::now() + Duration::from_millis(100)));
    assert!(!missing.paint_wheel_frame(0));
    missing.close();

    // Corrupt/truncated wheel.gif.
    let corrupt_dir = scratch_subdir("overlay_corrupt");
    std::fs::write(
        corrupt_dir.join("wheel.gif"),
        b"GIF89a\x02\x00\x02\x00\x80\x00\x00",
    )
    .expect("write corrupt wheel.gif");
    let corrupt_res = Resources::discover(None, Some(&corrupt_dir), None, None, None);
    let corrupt = TitlesSplash::open(
        TitlesSplashOptions {
            background: TITLE_DEFAULT_BACKGROUND,
            position: Some((0, 0)),
        },
        &corrupt_res,
    )
    .expect("splash opens with corrupt wheel.gif");
    assert_eq!(corrupt.wheel_hwnd(), None);
    assert_eq!(corrupt.wheel_frame_count(), 0);
    assert!(!corrupt.wheel_visible());
    assert!(corrupt.wheel_finished());
    let error = corrupt.gif_error().expect("corrupt wheel.gif reported");
    assert!(error.contains("decode"), "{error}");
    assert_eq!(corrupt.gif_skipped().len(), 1);
    let (_, total) = class_counts(corrupt.hwnd());
    assert_eq!(total, 1);
    corrupt.close();

    // Valid generated wheel.gif in an isolated resource dir (no $BK): the
    // wheel still decodes and paints; frames composite over the GIF logical
    // background-colour matte.
    let standalone_dir = scratch_subdir("overlay_standalone");
    std::fs::write(standalone_dir.join("wheel.gif"), tiny_loop_gif(None))
        .expect("write standalone wheel.gif");
    let standalone_res = Resources::discover(None, Some(&standalone_dir), None, None, None);
    let mut standalone = TitlesSplash::open(
        TitlesSplashOptions {
            background: TITLE_DEFAULT_BACKGROUND,
            position: Some((0, 0)),
        },
        &standalone_res,
    )
    .expect("splash with standalone wheel.gif");
    assert_eq!(standalone.gif_error(), None);
    assert_eq!(standalone.wheel_loop_count(), None, "no loop extension");
    let wheel = standalone.wheel_hwnd().expect("standalone wheel");
    assert_eq!(relative_rect(&standalone.form, wheel), (298, 425, 2, 2));
    assert_eq!(standalone.wheel_frame_count(), 2);
    assert_eq!(standalone.wheel_frame_delays_ms(), &[50, 50]);
    assert_eq!(bitmap_pixel(wheel, 0, 0), Some([255, 0, 0, 255]));
    // No loop block = one pass: frame 1 then hold on frame 1.
    assert!(standalone.advance_wheel(50));
    assert_eq!(standalone.wheel_frame_index(), 1);
    assert!(!standalone.wheel_finished());
    assert!(!standalone.advance_wheel(50));
    assert_eq!(standalone.wheel_frame_index(), 1);
    assert!(standalone.wheel_finished());
    assert_eq!(standalone.wheel_cycles_completed(), 1);
    standalone.close();

    let _ = std::fs::remove_dir_all(&missing_dir);
    let _ = std::fs::remove_dir_all(&corrupt_dir);
    let _ = std::fs::remove_dir_all(&standalone_dir);
}

#[test]
fn titles_splash_extract_variant_and_custom_position() {
    let res = resources();
    let extract = TitlesSplash::extract_splash(&res).expect("bigback4.bmp splash");
    assert_eq!(extract.background, TITLE_EXTRACT_BACKGROUND);
    assert_eq!(extract.background, "bigback4.bmp");
    let spec = extract
        .form
        .specs
        .iter()
        .find(|spec| spec.var == "$BACKPIC")
        .unwrap();
    assert_eq!(spec.image, "bigback4.bmp");
    assert!(extract.wheel_hwnd().is_some());
    extract.close();

    let custom = TitlesSplash::open(
        TitlesSplashOptions {
            background: "bigback4.bmp",
            position: Some((100, 50)),
        },
        &res,
    )
    .expect("custom-position splash");
    let (_, _, w, h) = window_rect(custom.hwnd());
    assert_shown_origin(custom.hwnd(), (100 + 426, 50 + 51));
    assert_eq!((w, h), (748, 590));
    assert!(custom.wheel_hwnd().is_some());
    custom.close();
}

// ---------------------------------------------------------------------------
// F12 SHOWWAITSPLASH / F13 SHOWWAITSPLASH2
// ---------------------------------------------------------------------------

#[test]
fn wait_splash_f12_creates_native_form_topmost_and_status_labels() {
    let res = resources();
    let splash = WaitSplash::open(
        WaitSplashOptions {
            kind: WaitSplashKind::ShowWaitSplash,
            screen: WAIT_DEFAULT_SCREEN,
            lang: Lang::English,
            parent: None,
            // Editor origin ($G_GUI_X, $G_GUI_Y); the window is placed at
            // origin + (570, 376).
            position: Some((120, 140)),
        },
        &res,
    )
    .expect("SHOWWAITSPLASH (F12) native form is created");
    let hwnd = splash.hwnd();
    let (_, _, w, h) = window_rect(hwnd);
    assert_eq!((w, h), (460, 87));
    assert_shown_origin(hwnd, (120 + 570, 140 + 376));
    assert!(exstyle(hwnd) & WS_EX_LAYERED != 0);
    assert!(
        exstyle(hwnd) & WS_EX_TOPMOST != 0,
        "F12 calls WinSetOnTop($FORMWAIT, '', 1) at 52906"
    );
    assert!(splash.is_topmost());
    assert!(is_visible(hwnd));
    assert_eq!(splash.kind.form_id(), "F12");
    assert_eq!(splash.kind.editor_offset(), (570, 376));
    assert_eq!(splash.picture_name(), "wait1_eng.jpg");
    if res.res_file("wait1_eng.jpg").is_some() {
        let pic = splash.form.hwnd_by_var("$HPIC").unwrap();
        assert_ne!(
            unsafe { SendMessageW(pic, STM_GETIMAGE, 0, 0) },
            0,
            "$HPIC shows wait1_eng.jpg"
        );
    }

    // 4 real children: $HPIC + $ISTATUS + $ISTATUS_L + $ISTATUS_R.
    let (classes, total) = class_counts(hwnd);
    assert_eq!(total, 4, "{classes:?}");
    assert_eq!(classes.get("Static").copied(), Some(4));
    assert!(
        !splash.form.is_enabled_var("$HPIC"),
        "GUICtrlSetState($HPIC, $GUI_DISABLE) at 52897"
    );
    let status = splash.form.hwnd_by_var("$ISTATUS").unwrap();
    let left = splash.form.hwnd_by_var("$ISTATUS_L").unwrap();
    let right = splash.form.hwnd_by_var("$ISTATUS_R").unwrap();
    assert_eq!(relative_rect(&splash.form, status), (100, 62, 260, 20));
    assert_eq!(relative_rect(&splash.form, left), (20, 62, 160, 20));
    assert_eq!(relative_rect(&splash.form, right), (360, 62, 80, 20));
    // SS_CENTER|SS_CENTERIMAGE (0x201), SS_LEFT|SS_CENTERIMAGE (0x200),
    // SS_RIGHT|SS_CENTERIMAGE (0x202).
    assert_eq!(style(status) & 0x203, 0x201);
    assert_eq!(style(left) & 0x203, 0x200);
    assert_eq!(style(right) & 0x203, 0x202);
    assert_eq!(splash.status(), "");
    assert_eq!(splash.left(), "");
    assert_eq!(splash.right(), "");

    // GUICtrlSetData($ISTATUS/_L/_R) updates (42993, 43012-43014).
    splash.set_status("Creating cache...");
    splash.set_left("Mods");
    splash.set_progress(3, 10);
    assert_eq!(splash.status(), "Creating cache...");
    assert_eq!(window_text(status), "Creating cache...");
    assert_eq!(splash.left(), "Mods");
    assert_eq!(splash.right(), "3/10");
    splash.set_texts("Fertig", "", "");
    assert_eq!(splash.status(), "Fertig");
    assert_eq!(splash.left(), "");
    assert_eq!(splash.right(), "");

    // Hide / re-show / destroy.
    splash.hide();
    assert!(!splash.is_visible());
    splash.show_window();
    assert!(splash.is_visible());
    splash.close();
    assert_eq!(unsafe { IsWindow(hwnd) }, 0);

    // Default editor-relative placement: $G_GUI_X + 570, $G_GUI_Y + 376.
    let default_pos = WaitSplash::open(WaitSplashOptions::default(), &res).unwrap();
    let (editor_x, editor_y) = overlay_ui::centered_editor_origin();
    let (_, _, dw, dh) = window_rect(default_pos.hwnd());
    assert_eq!((dw, dh), (460, 87));
    assert_shown_origin(default_pos.hwnd(), (editor_x + 570, editor_y + 376));
    default_pos.close();
}

#[test]
fn wait_splash_f13_creates_native_form_without_topmost_and_uses_language_picture() {
    let res = resources();
    let splash = WaitSplash::open(
        WaitSplashOptions {
            kind: WaitSplashKind::ShowWaitSplash2,
            screen: "wait2",
            lang: Lang::German,
            parent: None,
            // Editor origin; the window is placed at origin + (578, 306).
            position: Some((40, 60)),
        },
        &res,
    )
    .expect("SHOWWAITSPLASH2 (F13) native form is created");
    let hwnd = splash.hwnd();
    let (_, _, w, h) = window_rect(hwnd);
    assert_eq!((w, h), (443, 80));
    assert_shown_origin(hwnd, (40 + 578, 60 + 306));
    assert!(exstyle(hwnd) & WS_EX_LAYERED != 0);
    assert!(
        exstyle(hwnd) & WS_EX_TOPMOST == 0,
        "F13 does not call WinSetOnTop (52914-52929)"
    );
    assert!(!splash.is_topmost());
    // WinSetOnTop toggle through NativeForm::set_topmost / is_topmost.
    splash.set_topmost(true);
    assert!(splash.is_topmost());
    assert_ne!(exstyle(hwnd) & WS_EX_TOPMOST, 0);
    splash.set_topmost(false);
    assert!(!splash.is_topmost());
    assert_eq!(exstyle(hwnd) & WS_EX_TOPMOST, 0);
    assert!(is_visible(hwnd));
    assert_eq!(splash.kind.form_id(), "F13");
    assert_eq!(splash.kind.editor_offset(), (578, 306));
    let expected = overlay_ui::wait_splash_picture(&res, "wait2", Lang::German);
    assert_eq!(splash.picture_name(), expected);
    if res.res_file("wait2_ger.jpg").is_some() {
        assert_eq!(splash.picture_name(), "wait2_ger.jpg");
    }
    // German picture fallback logic: missing localized file → _eng.
    assert_eq!(
        overlay_ui::wait_splash_picture(&res, "nope", Lang::German),
        "nope_eng.jpg"
    );

    let (classes, total) = class_counts(hwnd);
    assert_eq!(total, 4, "{classes:?}");
    assert_eq!(classes.get("Static").copied(), Some(4));
    assert!(!splash.form.is_enabled_var("$HPIC"));
    let pic = splash.form.hwnd_by_var("$HPIC").unwrap();
    // 52920: GUICtrlCreatePic($PICNAME, -8, -10, 460, 92) — clipped by window.
    assert_eq!(relative_rect(&splash.form, pic), (-8, -10, 460, 92));
    let status = splash.form.hwnd_by_var("$ISTATUS").unwrap();
    let left = splash.form.hwnd_by_var("$ISTATUS_L").unwrap();
    let right = splash.form.hwnd_by_var("$ISTATUS_R").unwrap();
    assert_eq!(relative_rect(&splash.form, status), (100, 62, 260, 20));
    assert_eq!(relative_rect(&splash.form, left), (20, 62, 160, 20));
    assert_eq!(relative_rect(&splash.form, right), (360, 62, 80, 20));
    splash.set_texts("Sprache wechseln...", "A", "1/2");
    assert_eq!(splash.status(), "Sprache wechseln...");
    assert_eq!(splash.left(), "A");
    assert_eq!(splash.right(), "1/2");
    splash.close();
    assert_eq!(unsafe { IsWindow(hwnd) }, 0);

    // German wait1 + default position on F12.
    let german = WaitSplash::open(
        WaitSplashOptions {
            screen: "wait1",
            lang: Lang::German,
            ..WaitSplashOptions::default()
        },
        &res,
    )
    .unwrap();
    if res.res_file("wait1_ger.jpg").is_some() {
        assert_eq!(german.picture_name(), "wait1_ger.jpg");
    }
    german.close();
}

#[test]
fn wait_splash_singleton_guard_matches_formwait_global() {
    let res = resources();
    let first = WaitSplash::show(WaitSplashOptions::default(), &res)
        .expect("first SHOWWAITSPLASH")
        .expect("slot is free");
    let first_hwnd = first.hwnd();
    assert!(
        WaitSplash::show(WaitSplashOptions::default(), &res)
            .expect("nested call does not error")
            .is_none(),
        "If $FORMWAIT <> 0 Then Return (52887/52909)"
    );
    first.close();
    assert_eq!(unsafe { IsWindow(first_hwnd) }, 0);

    let mut slot = Some(
        WaitSplash::show(WaitSplashOptions::default(), &res)
            .expect("slot released after close")
            .expect("a new splash is created"),
    );
    let second_hwnd = slot.as_ref().unwrap().hwnd();
    overlay_ui::hide_wait_splash(&mut slot);
    assert!(slot.is_none());
    assert_eq!(unsafe { IsWindow(second_hwnd) }, 0);
    // HIDEWAITSPLASH with $FORMWAIT = 0 is a no-op.
    overlay_ui::hide_wait_splash(&mut slot);
    assert!(slot.is_none());

    let fourth = WaitSplash::show(WaitSplashOptions::default(), &res)
        .expect("slot free again")
        .expect("created");
    assert!(fourth.is_alive());
    drop(fourth);
}

// ---------------------------------------------------------------------------
// F45 DISPLAYWINDOW / SHOWEMPTYGUI / HIDEEMPTYGUI / SHOWSCREENSHOTGUI
// ---------------------------------------------------------------------------

#[test]
fn display_window_runtime_controls_reconcile_with_f45_inventory() {
    let table = form_data_extra::form("F45").expect("F45 table");
    assert_eq!(table.inventory_total, 61);
    assert_eq!(table.controls.len(), 42, "generated F45 controls");
    assert_eq!(table.menus.len(), 2);
    assert_eq!(menu_rows(table), 19, "17 + 2 menu items");
    assert!(table.skipped.is_empty());
    assert_eq!(
        table.controls.len() + menu_rows(table),
        table.inventory_total
    );

    let all_ids: Vec<&str> = table.controls.iter().map(|spec| spec.instance).collect();
    for mode in OverlayAppMode::ALL.iter() {
        let specs = overlay_ui::display_window_controls(*mode);
        assert_eq!(specs.len(), 36, "runtime F45 controls for {mode:?}");
        let count_kind = |kind: Kind| specs.iter().filter(|spec| spec.kind == kind).count();
        assert_eq!(count_kind(Kind::Pic), 17);
        assert_eq!(count_kind(Kind::Label), 2);
        assert_eq!(count_kind(Kind::Button), 17);
        let empty: Vec<_> = specs.iter().filter(|s| s.var == "$EMPTYBACK").collect();
        assert_eq!(empty.len(), 1, "exactly one $EMPTYBACK branch is created");
        assert_eq!(empty[0].instance, mode.instance_id());
        assert_eq!(empty[0].rect, EMPTY_BACK_DRAW_RECT);
        assert_eq!(empty[0].image, mode.image_name());
        assert_eq!(empty[0].line, mode.source_line());
        // 36 runtime controls + 6 unselected branch rows = all 42 table rows.
        let unselected = overlay_ui::unselected_empty_back_instances(*mode);
        assert_eq!(unselected.len(), 6);
        assert!(!unselected.contains(&mode.instance_id()));
        let mut covered: Vec<&str> = specs.iter().map(|spec| spec.instance).collect();
        covered.extend(unselected.iter().copied());
        covered.sort_unstable();
        let mut expected = all_ids.clone();
        expected.sort_unstable();
        assert_eq!(covered, expected, "every F45 table row is accounted for");
    }
}

#[test]
fn transition_overlay_creates_real_win32_form_for_every_app_mode() {
    let res = resources();
    for mode in OverlayAppMode::ALL {
        let overlay =
            TransitionOverlay::open(mode, Some((30, 40)), &res).expect("F45 DISPLAYWINDOW");
        let hwnd = overlay.hwnd();
        let (_, _, width, height) = window_rect(hwnd);
        assert_eq!((width, height), (1600, 692), "{mode:?}");
        assert_shown_origin(hwnd, (30, 40));
        assert!(exstyle(hwnd) & WS_EX_LAYERED != 0);
        assert!(is_visible(hwnd));
        assert!(!overlay.is_topmost(), "DISPLAYWINDOW itself is not topmost");
        assert_eq!(overlay.mode, mode);

        let (classes, total) = class_counts(hwnd);
        assert_eq!(total, 36, "{mode:?}: {classes:?}");
        assert_eq!(classes.get("Static").copied(), Some(19), "{mode:?}");
        assert_eq!(classes.get("Button").copied(), Some(17), "{mode:?}");

        // Selected $EMPTYBACK picture at the visible GDI+ draw rect.
        let empty = overlay.form.hwnd_by_var("$EMPTYBACK").expect("$EMPTYBACK");
        assert_eq!(
            relative_rect(&overlay.form, empty),
            (0, 40, 1448, 652),
            "{mode:?}"
        );
        let spec = overlay
            .form
            .specs
            .iter()
            .find(|spec| spec.var == "$EMPTYBACK")
            .unwrap();
        assert_eq!(spec.instance, mode.instance_id());
        assert_eq!(spec.image, mode.image_name());
        if res.res_file(mode.image_name()).is_some() {
            assert_ne!(
                unsafe { SendMessageW(empty, STM_GETIMAGE, 0, 0) },
                0,
                "{mode:?}: scaled 1448x652 empty picture bitmap is set"
            );
        }

        // Key texts and controls.
        let title = overlay.form.hwnd_by_instance("F45-I0020").unwrap();
        assert_eq!(window_text(title), "Loading...");
        if let Some((face, _)) = inspect::font_face(title) {
            assert!(face.contains("Bookman"), "Loading font face: {face}");
        }
        assert_eq!(overlay.form.text("$DEFPRODUCT"), "Product Editor");
        assert_eq!(overlay.form.text("$DEFCANCEL"), "Exit");
        assert!(overlay.form.hwnd_by_var("$BTHELP").is_some());
        assert!(overlay.form.hwnd_by_var("$BTMINIMIZE").is_some());
        assert!(overlay.form.hwnd_by_var("$BTFINDER").is_some());
        assert!(overlay.form.hwnd_by_var("$BTFINDERCUR").is_some());
        assert!(
            overlay.form.hwnd_by_var("$BTDONATE").is_none(),
            "BARE=3 CREATEBACKGROUND does not create the donate button"
        );
        assert!(overlay.form.hwnd_by_var("$BTSWITCHLANG").is_none());
        // 2 context menus from CREATEDEFBUTTONS.
        assert!(overlay.form.menu_for_var("$MHISTORYCONTEXT").is_some());
        assert!(overlay.form.menu_for_var("$MTOOLSCONTEXT").is_some());

        // WinSetOnTop toggle.
        overlay.set_topmost(true);
        assert!(overlay.is_topmost());
        assert!(exstyle(hwnd) & WS_EX_TOPMOST != 0);
        overlay.set_topmost(false);
        assert!(!overlay.is_topmost());
        assert!(exstyle(hwnd) & WS_EX_TOPMOST == 0);

        // Hide / show / destroy.
        overlay.hide();
        assert!(!overlay.is_visible());
        overlay.show();
        assert!(overlay.is_visible());
        overlay.close();
        assert_eq!(
            unsafe { IsWindow(hwnd) },
            0,
            "{mode:?} destroyed by close()"
        );
    }
}

#[test]
fn transition_overlay_german_texts_and_editor_kind_mapping() {
    let res = resources();
    let mut options = DisplayWindowOptions::for_mode(OverlayAppMode::Factory);
    options.lang = Lang::German;
    options.position = Some((0, 0));
    let overlay = TransitionOverlay::open_with_options(options, &res).expect("F45 German");
    let title = overlay.form.hwnd_by_instance("F45-I0020").unwrap();
    assert_eq!(window_text(title), "Lade...");
    assert_eq!(overlay.form.text("$DEFPRODUCT"), "Produkte");
    assert_eq!(overlay.form.text("$DEFFARM"), "Farmen");
    assert_eq!(overlay.form.text("$DEFFACTORY"), "Fabriken");
    assert_eq!(overlay.form.text("$DEFITEM"), "Items");
    assert_eq!(overlay.form.text("$DEFVEHICLE"), "Schiffe");
    assert_eq!(overlay.form.text("$DEFPUBLIC"), "Öffentlich");
    assert_eq!(overlay.form.text("$DEFDOCKLANDS"), "Speicherstadt");
    assert_eq!(overlay.form.text("$DEFRESEARCH"), "Forschung");
    assert_eq!(overlay.form.text("$DEFXMLSEARCH"), "XML-Suche");
    assert_eq!(overlay.form.text("$DEFCANCEL"), "Beenden");
    assert!(
        overlay.form.hwnd_by_var("$EMPTYBACK").is_some(),
        "Factory branch has the $EMPTYBACK picture"
    );
    overlay.close();

    assert_eq!(
        OverlayAppMode::from_editor_kind(EditorKind::Product),
        OverlayAppMode::Product
    );
    assert_eq!(
        OverlayAppMode::from_editor_kind(EditorKind::Public),
        OverlayAppMode::Public
    );
    assert_eq!(
        OverlayAppMode::from_editor_kind(EditorKind::Docklands),
        OverlayAppMode::Other
    );
    assert_eq!(
        OverlayAppMode::from_editor_kind(EditorKind::Research),
        OverlayAppMode::Other
    );
    assert_eq!(
        OverlayAppMode::from_editor_kind(EditorKind::WorldMap),
        OverlayAppMode::Other
    );
    // The fallback branch uses empty_back.jpg at line 65954 / F45-I0018.
    assert_eq!(OverlayAppMode::Other.image_name(), "empty_back.jpg");
    assert_eq!(OverlayAppMode::Other.source_line(), 65954);
    assert_eq!(OverlayAppMode::Other.instance_id(), "F45-I0018");
}

#[test]
fn show_empty_gui_and_hide_empty_gui_semantics() {
    let _lock = desat_lock();
    let res = resources();
    let parent = TitlesSplash::default_splash(&res).expect("parent window");
    let parent_hwnd = parent.hwnd();
    assert_eq!(unsafe { IsWindowEnabled(parent_hwnd) }, 1);

    let mut slot: Option<TransitionOverlay> = None;
    let mut options = DisplayWindowOptions::for_mode(OverlayAppMode::Product);
    options.parent = Some(parent_hwnd);
    options.desaturate_value = 60;
    options.shade = true;
    options.position = Some((0, 0));
    assert!(overlay_ui::show_empty_gui(&mut slot, options, &res).unwrap());
    let overlay_hwnd;
    {
        let overlay = slot.as_ref().expect("SHOWEMPTYGUI stored");
        assert!(
            overlay.is_topmost(),
            "SHOWEMPTYGUI sets WinSetOnTop 1 (65991)"
        );
        assert!(is_visible(overlay.hwnd()));
        assert_eq!(overlay.mode, OverlayAppMode::Product);
        let empty = overlay.form.hwnd_by_var("$EMPTYBACK").unwrap();
        if res.res_file("empty_product.jpg").is_some() {
            assert_ne!(unsafe { SendMessageW(empty, STM_GETIMAGE, 0, 0) }, 0);
        }
        overlay_hwnd = overlay.hwnd();
    }
    assert_eq!(
        unsafe { IsWindowEnabled(parent_hwnd) },
        0,
        "$SHADE=1 with non-zero $G_DESATURATE_VALUE disables the parent"
    );
    // If $EMPTYGUI Then Return (65988): second call is ignored.
    assert!(!overlay_ui::show_empty_gui(&mut slot, options, &res).unwrap());
    // HIDEEMPTYGUI($SHADE = 0).
    assert!(overlay_ui::hide_empty_gui(&mut slot, false));
    assert!(slot.is_none());
    assert_eq!(unsafe { IsWindow(overlay_hwnd) }, 0);
    assert_eq!(
        unsafe { IsWindowEnabled(parent_hwnd) },
        1,
        "HIDEEMPTYGUI re-enables the desaturated parent"
    );
    assert!(!overlay_ui::hide_empty_gui(&mut slot, false));

    // $G_DESATURATE_VALUE = 0 (default): $SHADE does not disable the parent.
    let mut options0 = DisplayWindowOptions::for_mode(OverlayAppMode::Farm);
    options0.parent = Some(parent_hwnd);
    options0.shade = true;
    options0.position = Some((0, 0));
    assert!(overlay_ui::show_empty_gui(&mut slot, options0, &res).unwrap());
    assert_eq!(unsafe { IsWindowEnabled(parent_hwnd) }, 1);
    assert!(slot.as_ref().unwrap().is_topmost());
    assert!(overlay_ui::hide_empty_gui(&mut slot, true));
    assert_eq!(unsafe { IsWindowEnabled(parent_hwnd) }, 1);
    parent.close();
}

#[test]
fn show_screenshot_gui_flicker_branch_matches_source() {
    let res = resources();
    let mut slot: Option<TransitionOverlay> = None;
    let mut options = DisplayWindowOptions::for_mode(OverlayAppMode::Factory);
    options.position = Some((10, 20));
    options.flicker = true;
    assert!(
        !overlay_ui::show_screenshot_gui(&mut slot, options, &res).unwrap(),
        "SHOWSCREENSHOTGUI does nothing when $G_FLICKER <> 0 (65994-65998)"
    );
    assert!(slot.is_none());

    options.flicker = false;
    assert!(overlay_ui::show_screenshot_gui(&mut slot, options, &res).unwrap());
    let overlay = slot.as_ref().unwrap();
    assert_eq!(overlay.mode, OverlayAppMode::Factory);
    assert!(overlay.is_topmost());
    let (_, _, width, height) = window_rect(overlay.hwnd());
    assert_eq!((width, height), (1600, 692));
    assert_shown_origin(overlay.hwnd(), (10, 20));
    let hwnd = overlay.hwnd();
    assert!(overlay_ui::hide_empty_gui(&mut slot, true));
    assert_eq!(unsafe { IsWindow(hwnd) }, 0);
}

#[test]
fn desaturation_guard_disables_and_restores_parent() {
    let _lock = desat_lock();
    let res = resources();
    let parent = TitlesSplash::default_splash(&res).expect("parent window");
    let parent_hwnd = parent.hwnd();

    // $G_DESATURATE_VALUE = 0 (default) → DESATURATEGUI_ON returns 0.
    assert!(Desaturation::on(parent_hwnd, 0).is_none());
    assert_eq!(unsafe { IsWindowEnabled(parent_hwnd) }, 1);
    assert!(Desaturation::on(std::ptr::null_mut(), 50).is_none());

    let desat = Desaturation::on(parent_hwnd, 50).expect("parent disabled");
    assert_eq!(desat.parent(), parent_hwnd);
    assert_eq!(desat.saturation(), 50);
    assert_eq!(desat.step(), DESATURATION_DEFAULT_STEP);
    assert_eq!(unsafe { IsWindowEnabled(parent_hwnd) }, 0);
    // Positive saturation with the default -20 step has an empty AutoIt step
    // schedule; the guard still disables the parent. Whether the real capture
    // paints on this off-screen parent depends on PrintWindow/BitBlt (either
    // painted or an honest last_error is valid here).
    if !desat.painted() {
        assert!(desat.overlay_hwnd().is_none());
        assert!(desat.last_error().is_some());
    }
    desat.off();
    assert_eq!(unsafe { IsWindowEnabled(parent_hwnd) }, 1);
    parent.close();
}

#[test]
fn desaturation_math_matches_probed_gdiplus_hsl() {
    // GDI+ HueSaturationLightness saturation parameter → HSL saturation
    // multiplier: 1 + S/100 clamped to 0..=2.
    assert_eq!(saturation_factor(0), 1.0);
    assert_eq!(saturation_factor(-25), 0.75);
    assert_eq!(saturation_factor(-50), 0.5);
    assert_eq!(saturation_factor(-100), 0.0);
    assert_eq!(saturation_factor(50), 1.5);
    assert_eq!(saturation_factor(100), 2.0);
    assert_eq!(saturation_factor(-250), 0.0);
    assert_eq!(saturation_factor(250), 2.0);

    let source = synthetic_frame(8, 4);
    assert_eq!(
        desaturate_rgba(&source, 0),
        source,
        "saturation 0 is an exact identity (unlike GDI+'s ±1-3 drift)"
    );
    assert_eq!(desaturate_rgba_steps(&source, 0, -20), source);
    // Direction mismatch (positive saturation with default negative step)
    // paints the captured frame unchanged.
    assert_eq!(desaturate_rgba_steps(&source, 60, -20), source);

    let one = |r: u8, g: u8, b: u8, a: u8, s: i32| -> [u8; 4] {
        let image = RgbaImage::from_pixel(1, 1, image::Rgba([r, g, b, a]));
        desaturate_rgba(&image, s).get_pixel(0, 0).0
    };
    let close = |actual: [u8; 4], reference: [u8; 3], tolerance: i32, label: &str| {
        assert_eq!(actual[3], 255, "{label}: alpha preserved");
        for channel in 0..3 {
            let difference = i32::from(actual[channel]) - i32::from(reference[channel]);
            assert!(
                difference.abs() <= tolerance,
                "{label}: got {:?}, probed gdiplus.dll {:?} (±{tolerance})",
                &actual[..3],
                reference
            );
        }
    };

    // Saturation -100: HSL lightness (max+min)/2 grayscale, alpha preserved.
    assert_eq!(one(200, 100, 50, 200, -100), [125, 125, 125, 200]);
    assert_eq!(one(10, 20, 30, 128, -100), [20, 20, 20, 128]);
    assert_eq!(one(128, 128, 128, 0, -100), [128, 128, 128, 0]);
    assert_eq!(one(255, 255, 255, 255, -100), [255, 255, 255, 255]);
    assert_eq!(one(0, 0, 0, 255, -100), [0, 0, 0, 255]);
    close(one(255, 0, 0, 255, -100), [127, 127, 127], 1, "red -100");

    // Probed gdiplus.dll samples for a single pass (red (255,0,0) -50 →
    // (190,64,64); (200,100,50) -50 → (162,112,88); ...). Clean float HSL
    // agrees within 1-3 levels.
    close(one(255, 0, 0, 255, -50), [190, 64, 64], 1, "red -50");
    close(
        one(200, 100, 50, 255, -50),
        [162, 112, 88],
        1,
        "(200,100,50) -50",
    );
    close(one(0, 0, 255, 255, -50), [64, 64, 190], 1, "blue -50");
    close(one(0, 255, 0, 255, -50), [64, 190, 66], 2, "green -50");
    close(one(255, 0, 0, 255, -25), [222, 32, 32], 1, "red -25");
    close(
        one(200, 100, 50, 255, -25),
        [181, 105, 69],
        1,
        "(200,100,50) -25",
    );
    close(
        one(200, 100, 50, 255, 50),
        [237, 85, 13],
        3,
        "(200,100,50) +50",
    );

    // Clamping: primaries already at HSL S=1 stay unchanged for positive
    // saturation; out-of-range values clamp like -100/+100.
    assert_eq!(one(255, 0, 0, 255, 50), [255, 0, 0, 255]);
    assert_eq!(one(255, 0, 0, 255, 100), [255, 0, 0, 255]);
    assert_eq!(one(200, 100, 50, 255, -200), one(200, 100, 50, 255, -100));
    assert_eq!(one(200, 100, 50, 255, 200), one(200, 100, 50, 255, 100));
    // Alpha is preserved on every pass (including fully transparent pixels).
    assert_eq!(one(200, 100, 50, 0, -50)[3], 0);
    assert_eq!(one(200, 100, 50, 77, 50)[3], 77);

    // AutoIt step schedules.
    assert_eq!(desaturation_step_schedule(-50, -25), vec![0, -25, -50]);
    assert_eq!(desaturation_step_schedule(-50, -20), vec![0, -20, -40]);
    assert_eq!(desaturation_step_schedule(-60, -100), vec![0]);
    assert_eq!(desaturation_step_schedule(0, -20), vec![0]);
    assert!(desaturation_step_schedule(60, -20).is_empty());
    assert!(desaturation_step_schedule(-60, 20).is_empty());
    assert_eq!(desaturation_step_schedule(50, 25), vec![0, 25, 50]);
    assert_eq!(desaturation_step_schedule(10, 0), vec![0]);

    // Cumulative passes: -25 then -50 on red → probed GDI+ (174,80,80).
    let red = RgbaImage::from_pixel(1, 1, image::Rgba([255, 0, 0, 255]));
    let stepped = desaturate_rgba_steps(&red, -50, -25);
    close(
        stepped.get_pixel(0, 0).0,
        [174, 80, 80],
        2,
        "red steps 0,-25,-50",
    );
    assert_eq!(stepped.get_pixel(0, 0).0, [175, 80, 80, 255]);
}

#[test]
fn desaturation_overlay_paints_synthetic_frame_and_cleans_up() {
    let _lock = desat_lock();
    let res = resources();
    let parent = dummy_parent(&res, 96, 64);
    let parent_hwnd = parent.hwnd;
    assert_eq!(unsafe { IsWindowEnabled(parent_hwnd) }, 1);
    let parent2 = dummy_parent(&res, 48, 32);
    let parent2_hwnd = parent2.hwnd;
    let source = synthetic_frame(96, 64);

    let seen = RefCell::new(Vec::<(HWND, (i32, i32, i32, i32))>::new());
    let desat = Desaturation::on_with_capture(parent_hwnd, -50, -25, &|hwnd, rect| {
        seen.borrow_mut().push((hwnd, rect));
        Ok(source.clone())
    })
    .expect("desaturation guard");
    assert_eq!(desat.parent(), parent_hwnd);
    assert_eq!(desat.saturation(), -50);
    assert_eq!(desat.step(), -25);
    assert_eq!(unsafe { IsWindowEnabled(parent_hwnd) }, 0);

    let expected_client = client_rect_screen(parent_hwnd);
    {
        let seen = seen.borrow();
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].0, parent_hwnd);
        assert_eq!(
            seen[0].1, expected_client,
            "capture receives the client rect"
        );
        assert_eq!((seen[0].1.2, seen[0].1.3), (96, 64));
    }

    assert!(desat.painted(), "last_error={:?}", desat.last_error());
    assert_eq!(desat.last_error(), None);
    let overlay = desat.overlay_hwnd().expect("overlay child handle");
    assert_ne!(unsafe { IsWindow(overlay) }, 0);
    assert_eq!(unsafe { GetParent(overlay) }, parent_hwnd);
    assert!(is_visible(overlay));
    assert_eq!(style(overlay) & WS_CHILD, WS_CHILD);
    assert_eq!(style(overlay) & 0xF, 0xE, "SS_BITMAP static");
    assert_ne!(exstyle(overlay) & WS_EX_TRANSPARENT, 0);
    let bitmap = unsafe { SendMessageW(overlay, STM_GETIMAGE, 0, 0) };
    assert_ne!(bitmap, 0, "DIB installed on the overlay static");
    let overlay_rect = window_rect(overlay);
    assert_eq!(
        (overlay_rect.0, overlay_rect.1),
        (expected_client.0, expected_client.1),
        "overlay covers the parent client origin"
    );
    assert_eq!((overlay_rect.2, overlay_rect.3), (96, 64));

    let painted = desat.painted_frame().expect("painted frame");
    assert_eq!(painted.dimensions(), (96, 64));
    assert_eq!(painted, &desaturate_rgba_steps(&source, -50, -25));
    assert_eq!(painted.get_pixel(0, 0).0, [175, 80, 80, 255]);
    assert_eq!(
        painted.get_pixel(1, 0).0[3],
        255,
        "alpha preserved in overlay frame"
    );
    assert_eq!(painted.get_pixel(2, 0).0[3], 128);
    assert_eq!(painted.get_pixel(3, 0).0[3], 0);

    // Single active slot ($G_DESATURATEGUI): a second ON returns None, does
    // not disable another parent, and leaves the active guard alone.
    assert!(
        Desaturation::on_with_capture(parent2_hwnd, -50, -25, &|_, _| Ok(source.clone())).is_none()
    );
    assert_eq!(unsafe { IsWindowEnabled(parent2_hwnd) }, 1);
    assert_eq!(unsafe { IsWindowEnabled(parent_hwnd) }, 0);

    // off(): overlay destroyed, parent restored, slot released.
    desat.off();
    assert_eq!(
        unsafe { IsWindow(overlay) },
        0,
        "off() destroys the overlay child"
    );
    assert_eq!(unsafe { IsWindowEnabled(parent_hwnd) }, 1);

    let second_hwnd;
    {
        let second =
            Desaturation::on_with_capture(parent_hwnd, -50, -25, &|_, _| Ok(source.clone()))
                .expect("slot released after off()");
        second_hwnd = second.overlay_hwnd().expect("second overlay");
        assert_ne!(unsafe { IsWindow(second_hwnd) }, 0);
        assert_eq!(unsafe { IsWindowEnabled(parent_hwnd) }, 0);
    }
    // Drop cleans up like off().
    assert_eq!(unsafe { IsWindow(second_hwnd) }, 0);
    assert_eq!(unsafe { IsWindowEnabled(parent_hwnd) }, 1);
    drop(parent2);
    drop(parent);
}

#[test]
fn desaturation_capture_failure_keeps_guard_without_overlay() {
    let _lock = desat_lock();
    let res = resources();
    let parent = dummy_parent(&res, 64, 48);
    let parent_hwnd = parent.hwnd;
    let children_before = inspect::children(parent_hwnd).len();

    // Injected capture failure: guard still disables the parent, but no
    // overlay window is created and the honest state is exposed.
    let failed = Desaturation::on_with_capture(parent_hwnd, -50, -25, &|_, _| {
        Err("synthetic capture failure".to_owned())
    })
    .expect("guard even when capture fails");
    assert!(!failed.painted());
    assert_eq!(failed.overlay_hwnd(), None);
    assert!(failed.painted_frame().is_none());
    assert_eq!(failed.last_error(), Some("synthetic capture failure"));
    assert_eq!(unsafe { IsWindowEnabled(parent_hwnd) }, 0);
    assert_eq!(inspect::children(parent_hwnd).len(), children_before);
    failed.off();
    assert_eq!(unsafe { IsWindowEnabled(parent_hwnd) }, 1);

    // All-black (blank/offscreen/minimized parent) frame is rejected: no
    // black window is shown over the application.
    let black = RgbaImage::from_pixel(64, 48, image::Rgba([0, 0, 0, 255]));
    let blank = Desaturation::on_with_capture(parent_hwnd, -50, -25, &|_, _| Ok(black.clone()))
        .expect("guard on blank frame");
    assert!(!blank.painted());
    assert_eq!(blank.overlay_hwnd(), None);
    assert!(blank.painted_frame().is_none());
    assert!(
        blank
            .last_error()
            .is_some_and(|message| message.contains("blank")),
        "{:?}",
        blank.last_error()
    );
    assert_eq!(unsafe { IsWindowEnabled(parent_hwnd) }, 0);
    assert_eq!(inspect::children(parent_hwnd).len(), children_before);
    blank.off();
    assert_eq!(unsafe { IsWindowEnabled(parent_hwnd) }, 1);

    // Null parent / saturation 0: no guard and no slot consumed.
    assert!(
        Desaturation::on_with_capture(std::ptr::null_mut(), -50, -25, &|_, _| Ok(black.clone()))
            .is_none()
    );
    assert!(
        Desaturation::on_with_capture(parent_hwnd, 0, -25, &|_, _| Ok(black.clone())).is_none()
    );
    assert_eq!(unsafe { IsWindowEnabled(parent_hwnd) }, 1);

    // Real capture path: honest Ok (client-sized, non-blank, opaque) or an
    // Err explanation — never a panic or a blank image.
    let rect = client_area_rect(parent_hwnd).expect("client rect");
    assert_eq!((rect.2, rect.3), (64, 48));
    match capture_window_client(parent_hwnd, rect) {
        Ok(image) => {
            assert_eq!(image.dimensions(), (64, 48));
            assert!(
                image
                    .pixels()
                    .any(|pixel| (pixel.0[0] | pixel.0[1] | pixel.0[2]) != 0)
            );
            assert!(image.pixels().all(|pixel| pixel.0[3] == 255));
        }
        Err(error) => assert!(!error.is_empty()),
    }
    assert!(capture_window_client(parent_hwnd, (0, 0, 0, 0)).is_err());
    assert!(capture_window_client(parent_hwnd, (0, 0, 9000, 1)).is_err());
    assert!(client_area_rect(std::ptr::null_mut()).is_none());
    drop(parent);
}
