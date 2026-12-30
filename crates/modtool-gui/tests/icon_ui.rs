//! Real Win32 tests for the icon dialogs (wave 4B): F06 IMPORTIMAGE
//! (Simple Icon Editor), F26 GUILAYERED, GETITEMIMAGE conversion/edit
//! planning, the Icon Chooser grid and the GENICONLIB UI wiring.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use image::{Rgba, RgbaImage};
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetClassNameW, GetLayeredWindowAttributes,
    GetWindow, GetWindowLongPtrW, GetWindowRect, IsWindow, LWA_COLORKEY, SendMessageW,
};

use modtool_features::icons::IconLibrary;
use modtool_gui::form::{Lang, translate};
use modtool_gui::form_data_extra;
use modtool_gui::icon_ui::{
    GenIconOptions, GenIconStage, ICON_CHOOSER_CELLS, ICON_CHOOSER_HEIGHT, ICON_CHOOSER_WIDTH,
    IMPORT_IMAGE_HEIGHT, IMPORT_IMAGE_WIDTH, IconChooserOptions, IconChooserState,
    ImportImageDialog, ImportImageOptions, ItemImageAction, LayeredOptions, MAGENTA_KEY,
    apply_key_transparency, create_icon_chooser_gui, default_icon_chooser_dir,
    generate_icon_library_with_options, generate_icon_library_with_resources, get_item_image,
    gui_layered, icon_for_item, icon_library_directory, import_image, import_image_specs,
    import_image_static, layered_specs, list_icon_entries, plan_item_image, update_icon,
};
use modtool_gui::infomsg_ui::{ProgressKind, ProgressOverlay};
use modtool_gui::native::{
    CONTROL_ID_BASE, CreateOptions, NativeForm, UiEvent, inspect, offscreen_ui_enabled,
};
use modtool_gui::resources::Resources;

const BM_GETIMAGE: u32 = 0x00F6;
const STM_GETIMAGE: u32 = 0x0173;
const VK_RETURN: u32 = 0x0D;
const VK_ESCAPE: u32 = 0x1B;
const EN_CHANGE: u16 = 0x0300;

fn resources() -> Resources {
    Resources::discover(None, None, None, None, None)
}

fn write_png(path: &Path, image: &RgbaImage) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let mut bytes = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut bytes);
    image::DynamicImage::ImageRgba8(image.clone())
        .write_to(&mut cursor, image::ImageFormat::Png)
        .unwrap();
    fs::write(path, bytes).unwrap();
}

fn read_png(path: &Path) -> RgbaImage {
    image::ImageReader::open(path)
        .unwrap()
        .with_guessed_format()
        .unwrap()
        .decode()
        .unwrap()
        .to_rgba8()
}

/// 128×128 source: left half red, right half blue.
fn red_blue_source(width: u32, height: u32) -> RgbaImage {
    RgbaImage::from_fn(width, height, |x, _| {
        if x < width / 2 {
            Rgba([255, 0, 0, 255])
        } else {
            Rgba([0, 0, 255, 255])
        }
    })
}

fn window_origin(hwnd: HWND) -> (i32, i32) {
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    unsafe {
        GetWindowRect(hwnd, &mut rect);
    }
    (rect.left, rect.top)
}

fn window_size(hwnd: HWND) -> (i32, i32) {
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    unsafe {
        GetWindowRect(hwnd, &mut rect);
    }
    (rect.right - rect.left, rect.bottom - rect.top)
}

fn relative_rect(form: &modtool_gui::native::NativeForm, var: &str) -> (i32, i32, i32, i32) {
    let hwnd = form
        .hwnd_by_var(var)
        .unwrap_or_else(|| panic!("missing {var}"));
    let (ox, oy) = window_origin(form.hwnd);
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    unsafe {
        GetWindowRect(hwnd, &mut rect);
    }
    (
        rect.left - ox,
        rect.top - oy,
        rect.right - rect.left,
        rect.bottom - rect.top,
    )
}

fn relative_rect_instance(
    form: &modtool_gui::native::NativeForm,
    instance: &str,
) -> (i32, i32, i32, i32) {
    let hwnd = form
        .hwnd_by_instance(instance)
        .unwrap_or_else(|| panic!("missing {instance}"));
    let (ox, oy) = window_origin(form.hwnd);
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    unsafe {
        GetWindowRect(hwnd, &mut rect);
    }
    (
        rect.left - ox,
        rect.top - oy,
        rect.right - rect.left,
        rect.bottom - rect.top,
    )
}

fn click(dialog: &mut ImportImageDialog, var: &str) -> bool {
    let id = dialog.form.control_id_for_var(var).expect("control exists");
    let window = dialog.form.hwnd as isize;
    dialog.handle_event(UiEvent::Command {
        window,
        id,
        code: 0,
    })
}

fn click_chooser(chooser: &mut IconChooserState, var: &str) -> bool {
    let id = chooser
        .form
        .control_id_for_var(var)
        .expect("control exists");
    let window = chooser.form.hwnd as isize;
    chooser.handle_event(UiEvent::Command {
        window,
        id,
        code: 0,
    })
}

fn class_counts(form: &modtool_gui::native::NativeForm) -> (BTreeMap<String, usize>, usize) {
    let children = inspect::children(form.hwnd);
    let mut by_class: BTreeMap<String, usize> = BTreeMap::new();
    for child in &children {
        *by_class.entry(child.class.clone()).or_default() += 1;
    }
    (by_class, children.len())
}

fn layered_key(hwnd: HWND) -> Option<(u32, u32)> {
    let mut key: u32 = 0;
    let mut alpha: u8 = 0;
    let mut flags: u32 = 0;
    let ok = unsafe { GetLayeredWindowAttributes(hwnd, &mut key, &mut alpha, &mut flags) };
    (ok != 0).then_some((key, flags))
}

// ===========================================================================
// F06 IMPORTIMAGE
// ===========================================================================

#[test]
fn f06_inventory_and_real_controls() {
    let extra = form_data_extra::form("F06").expect("F06 inventory");
    assert_eq!(extra.function, "IMPORTIMAGE");
    assert_eq!(extra.controls.len(), 22);
    assert_eq!(extra.inventory_total, 22);
    assert!(extra.skipped.is_empty());
    assert_eq!(extra.window.width, IMPORT_IMAGE_WIDTH);
    assert_eq!(extra.window.height, IMPORT_IMAGE_HEIGHT);
    assert_eq!(extra.window.style, 0x8000_0000);
    assert_eq!(extra.window.exstyle, 0);
    assert_eq!(extra.window.color_key, 0);
    assert_eq!(extra.window.source_line, 43442);

    let specs = import_image_specs();
    assert_eq!(specs.len(), 22);
    let by_var = |var: &str| specs.iter().find(|spec| spec.var == var).unwrap();
    assert_eq!(by_var("$TB1").image, "mb_left.png");
    assert_eq!(by_var("$TB2").image, "mb_right.png");
    assert_eq!(
        by_var("$IPIC").rect,
        modtool_gui::form::Rect::new(4, 4, 512, 512)
    );
    assert!(by_var("$RICLEAR").checked);

    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("source.png");
    write_png(&source, &red_blue_source(128, 128));
    let dest = temp.path().join("dest.png");
    let res = resources();
    let mut dialog = ImportImageDialog::open(
        std::ptr::null_mut(),
        Lang::English,
        &res,
        &ImportImageOptions::editor(&source, &dest),
    )
    .expect("F06 dialog opens");

    assert!(dialog.form.is_visible());
    let (style, _) = unsafe {
        (
            GetWindowLongPtrW(dialog.form.hwnd, GWL_STYLE) as u32,
            GetWindowLongPtrW(dialog.form.hwnd, GWL_EXSTYLE) as u32,
        )
    };
    assert_eq!(style & 0x8000_0000, 0x8000_0000, "WS_POPUP");
    let exstyle = unsafe { GetWindowLongPtrW(dialog.form.hwnd, GWL_EXSTYLE) as u32 };
    assert_eq!(exstyle & 0x0008_0000, 0, "F06 is not a layered window");
    assert_eq!(
        window_size(dialog.form.hwnd),
        (IMPORT_IMAGE_WIDTH, IMPORT_IMAGE_HEIGHT)
    );

    let (by_class, total) = class_counts(&dialog.form);
    assert_eq!(total, 22, "{by_class:?}");
    assert_eq!(
        by_class.get("Static").copied(),
        Some(10),
        "4 frame + Pic + 5 labels? (4 frame pics, $IPIC, $TITLE, 3 labels = 10)"
    );
    assert_eq!(by_class.get("Edit").copied(), Some(2));
    assert_eq!(by_class.get("msctls_updown32").copied(), Some(2));

    // Texts (English).
    assert_eq!(dialog.form.text("$TITLE"), "Simple Icon Editor");
    assert_eq!(dialog.form.text("$RIRESTORE"), "Restore");
    assert_eq!(dialog.form.text("$RICLEAR"), "Delete");
    assert_eq!(dialog.form.text("$CBIUSEMAGENTA"), "Solid background");
    assert_eq!(dialog.form.text("$BTCHOOSEPENSIZE"), "4");
    assert_eq!(dialog.form.text("$BTCHOOSETRANPARENT"), "8");
    assert_eq!(dialog.form.text("$BTICLOSE"), "Cancel");
    assert_eq!(dialog.form.text("$BTISAVE"), "Save");
    assert_eq!(dialog.form.text("$SAMPLE"), "");
    assert_eq!(dialog.form.text("$TB1"), "");
    let labels: Vec<String> = inspect::children(dialog.form.hwnd)
        .iter()
        .filter(|child| child.class == "Static")
        .map(|child| {
            let mut buffer = [0u16; 256];
            let hwnd = child.hwnd as HWND;
            let len = unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextW(
                    hwnd,
                    buffer.as_mut_ptr(),
                    buffer.len() as i32,
                )
            };
            String::from_utf16_lossy(&buffer[..len.max(0) as usize])
        })
        .collect();
    for expected in [
        "Simple Icon Editor",
        "Pick transparent color",
        "Hold shift to add colors",
        "Pen size",
        "Tolerance",
    ] {
        assert!(
            labels.iter().any(|label| label == expected),
            "missing label {expected}"
        );
    }

    // Geometry (AutoIt literal coordinates).
    assert_eq!(relative_rect(&dialog.form, "$IPIC"), (4, 4, 512, 512));
    assert_eq!(relative_rect(&dialog.form, "$TITLE"), (524, 16, 200, 32));
    assert_eq!(relative_rect(&dialog.form, "$SAMPLE"), (599, 80, 50, 50));
    assert_eq!(relative_rect(&dialog.form, "$TB1"), (524, 217, 30, 46));
    assert_eq!(relative_rect(&dialog.form, "$TB2"), (524, 288, 30, 46));
    assert_eq!(
        relative_rect(&dialog.form, "$RIRESTORE"),
        (562, 288, 160, 24)
    );
    assert_eq!(relative_rect(&dialog.form, "$RICLEAR"), (562, 312, 160, 24));
    assert_eq!(
        relative_rect(&dialog.form, "$CBIUSEMAGENTA"),
        (524, 360, 200, 24)
    );
    // Windows shrinks a UDS_ALIGNRIGHT buddy edit by the 16 px up-down width
    // (AutoIt GUICtrlCreateUpdown(..., $UDS_ALIGNRIGHT) behaves identically).
    assert_eq!(
        relative_rect(&dialog.form, "$BTCHOOSEPENSIZE"),
        (664, 400, 44, 24)
    );
    assert_eq!(
        relative_rect(&dialog.form, "$BTCHOOSETRANPARENT"),
        (664, 440, 44, 24)
    );
    assert_eq!(relative_rect(&dialog.form, "$BTICLOSE"), (524, 480, 92, 24));
    assert_eq!(relative_rect(&dialog.form, "$BTISAVE"), (632, 480, 92, 24));
    // Frame pictures from CREATEFRAME (67735–67738).
    assert_eq!(
        relative_rect_instance(&dialog.form, "F06-I0001"),
        (0, 0, 732, 4)
    );
    assert_eq!(
        relative_rect_instance(&dialog.form, "F06-I0002"),
        (0, 0, 4, 520)
    );
    assert_eq!(
        relative_rect_instance(&dialog.form, "F06-I0003"),
        (728, 0, 4, 520)
    );
    assert_eq!(
        relative_rect_instance(&dialog.form, "F06-I0004"),
        (0, 516, 732, 4)
    );

    // Fonts: Bookman Old Style on the title and right-column controls.
    let title_hwnd = dialog.form.hwnd_by_var("$TITLE").unwrap();
    let (face, height) = inspect::font_face(title_hwnd).expect("title font");
    assert_eq!(face, "Bookman Old Style");
    assert!(height < 0, "12 pt logical height is negative: {height}");
    for var in ["$BTCHOOSEPENSIZE", "$BTICLOSE", "$BTISAVE"] {
        let hwnd = dialog.form.hwnd_by_var(var).unwrap();
        let (face, _) = inspect::font_face(hwnd).expect("font");
        assert_eq!(face, "Bookman Old Style", "{var}");
    }

    // Initial states: $RICLEAR checked, $RIRESTORE unchecked.
    assert!(dialog.form.is_checked("$RICLEAR"));
    assert!(!dialog.form.is_checked("$RIRESTORE"));
    assert!(!dialog.form.is_checked("$CBIUSEMAGENTA"));

    // Bitmaps: GUICTRLPNG buttons and the preview image are populated.
    for var in ["$TB1", "$TB2"] {
        let hwnd = dialog.form.hwnd_by_var(var).unwrap();
        let image = unsafe { SendMessageW(hwnd, BM_GETIMAGE, 0, 0) };
        assert_ne!(image, 0, "{var} has a BS_BITMAP image");
    }
    let preview = unsafe {
        SendMessageW(
            dialog.form.hwnd_by_var("$IPIC").unwrap(),
            STM_GETIMAGE,
            0,
            0,
        )
    };
    assert_ne!(preview, 0, "$IPIC shows the composed preview");

    // Preview and editable image start as the resized source.
    assert_eq!(dialog.current_image().dimensions(), (128, 128));
    assert_eq!(dialog.current_image().get_pixel(10, 10).0, [255, 0, 0, 255]);
    assert_eq!(
        dialog.current_image().get_pixel(100, 100).0,
        [0, 0, 255, 255]
    );
    assert_eq!(dialog.preview_pixel(10, 10), [255, 0, 0, 255]);

    // German translation (trans_ger.xml via translate table).
    let mut german = ImportImageDialog::open(
        std::ptr::null_mut(),
        Lang::German,
        &resources(),
        &ImportImageOptions::editor(&source, &dest),
    )
    .expect("F06 dialog opens (de)");
    assert_eq!(german.form.text("$RIRESTORE"), "Wiederherstellen");
    assert_eq!(german.form.text("$RICLEAR"), "Löschen");
    assert_eq!(german.form.text("$BTICLOSE"), "Abbruch");
    assert_eq!(german.form.text("$BTISAVE"), "Sichern");
    assert_eq!(german.form.text("$TITLE"), "Simple Icon Editor");
    german.done = true;
    dialog.done = true;
}

#[test]
fn import_image_mode0_resizes_and_converts() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("source.png");
    write_png(&source, &red_blue_source(200, 100));
    let dest = temp.path().join("out/icon.png");
    let result = import_image_static(&source, &dest).unwrap();
    assert_eq!(result.destination, dest);
    assert!(!result.edited);
    assert_eq!((result.width, result.height), (128, 128));
    let decoded = read_png(&dest);
    assert_eq!(decoded.dimensions(), (128, 128));
    let left = decoded.get_pixel(10, 64).0;
    let right = decoded.get_pixel(118, 64).0;
    assert!(left[0] > 200 && left[2] < 40, "left is red: {left:?}");
    assert!(right[2] > 200 && right[0] < 40, "right is blue: {right:?}");

    // Blocking wrapper with $MODE = 0 (no window): same conversion.
    let dest2 = temp.path().join("out/icon2.png");
    let res = resources();
    let via_wrapper = import_image(
        std::ptr::null_mut(),
        Lang::English,
        &res,
        &ImportImageOptions::new(&source, &dest2),
    )
    .expect("mode 0 returns a result");
    assert!(!via_wrapper.edited);
    assert_eq!(via_wrapper.destination, dest2);
    assert!(dest2.is_file());

    // Invalid source is a structured error, not a panic.
    assert!(import_image_static(&temp.path().join("missing.png"), &dest).is_err());
    let broken = temp.path().join("broken.png");
    fs::write(&broken, b"not an image").unwrap();
    assert!(import_image_static(&broken, &dest).is_err());

    // Real shipped DDS decodes through the pure-Rust icons backend.
    let shipped_dds = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../ModTool_5.5/ModTool/EditorFiles/ResearchFeature/data/modgraphics/icons/icon_chocolate_0.dds");
    if shipped_dds.is_file() {
        let dds = temp.path().join("chocolate_0.dds");
        fs::copy(&shipped_dds, &dds).unwrap();
        let dest_dds = temp.path().join("out/chocolate.png");
        let result = import_image_static(&dds, &dest_dds).unwrap();
        assert!(!result.edited);
        assert_eq!(read_png(&dest_dds).dimensions(), (128, 128));
        assert!(!dest_dds.with_extension("dds").exists());
    }
}

#[test]
fn import_image_editor_pick_key_paint_save_cancel() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("source.png");
    write_png(&source, &red_blue_source(128, 128));
    let res = resources();
    let bg_pixel = {
        // Read the expected background pixel from a probe dialog.
        let probe_dest = temp.path().join("probe.png");
        let probe = ImportImageDialog::open(
            std::ptr::null_mut(),
            Lang::English,
            &res,
            &ImportImageOptions::editor(&source, &probe_dest),
        )
        .unwrap();
        probe.background_image().get_pixel(10, 10).0
    };

    let dest = temp.path().join("edited.png");
    let mut dialog = ImportImageDialog::open(
        std::ptr::null_mut(),
        Lang::English,
        &res,
        &ImportImageOptions::editor(&source, &dest),
    )
    .unwrap();
    assert!(!dialog.is_solid_background());
    assert!(!dialog.is_restore_mode());
    assert_eq!(dialog.tolerance(), 8);
    assert_eq!(dialog.pen_size(), 4);

    // Left click on red: color picked, tolerance 8 range, preview keyed.
    dialog.pick_color_at_image_pixel(10, 10, false);
    assert_eq!(dialog.color_rgb(), [255, 0, 0]);
    assert_eq!(dialog.key_range(), ([247, 0, 0], [255, 8, 8]));
    assert_eq!(
        dialog.preview_pixel(10, 10),
        bg_pixel,
        "keyed red shows background"
    );
    assert_eq!(dialog.preview_pixel(100, 100), [0, 0, 255, 255]);
    assert_eq!(dialog.current_image().get_pixel(10, 10).0, [255, 0, 0, 255]);

    // Tolerance 0: exact color key.
    dialog.set_tolerance(0, false);
    assert_eq!(dialog.key_range(), ([255, 0, 0], [255, 0, 0]));
    assert_eq!(dialog.preview_pixel(10, 10), bg_pixel);

    // Solid background -> keyed red shows magenta.
    dialog.set_solid_background(true);
    assert!(dialog.is_solid_background());
    assert_eq!(dialog.preview_pixel(10, 10), [255, 0, 255, 255]);
    assert_eq!(dialog.preview_pixel(100, 100), [0, 0, 255, 255]);

    // Delete brush paints the picked color; the preview keys it to magenta.
    dialog.paint_at_image_pixel(100, 100);
    assert_eq!(
        dialog.current_image().get_pixel(100, 100).0,
        [255, 0, 0, 255]
    );
    assert_eq!(dialog.preview_pixel(100, 100), [255, 0, 255, 255]);
    assert_eq!(dialog.preview_pixel(70, 100), [0, 0, 255, 255]);

    // Restore radio copies the original pixels back.
    dialog.set_restore_mode(true);
    assert!(dialog.form.is_checked("$RIRESTORE"));
    assert!(!dialog.form.is_checked("$RICLEAR"));
    dialog.paint_at_image_pixel(100, 100);
    assert_eq!(
        dialog.current_image().get_pixel(100, 100).0,
        [0, 0, 255, 255]
    );
    assert_eq!(dialog.preview_pixel(100, 100), [0, 0, 255, 255]);

    // Radio click event toggles the mode.
    let hwnd = dialog.form.hwnd as isize;
    let clear_id = dialog.form.control_id_for_var("$RICLEAR").unwrap();
    assert!(!dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: clear_id,
        code: 0,
    }));
    assert!(!dialog.is_restore_mode());
    assert!(dialog.form.is_checked("$RICLEAR"));
    assert!(!dialog.form.is_checked("$RIRESTORE"));

    // Delete over blue again, then Save.
    dialog.paint_at_image_pixel(100, 100);
    assert_eq!(
        dialog.current_image().get_pixel(100, 100).0,
        [255, 0, 0, 255]
    );
    assert!(click(&mut dialog, "$BTISAVE"));
    assert!(dialog.done && dialog.accepted);
    let result = dialog.result().unwrap();
    assert_eq!(result.destination, dest);
    assert!(result.edited);
    assert_eq!((result.width, result.height), (128, 128));
    let saved = read_png(&dest);
    assert_eq!(saved.dimensions(), (128, 128));
    assert_eq!(
        saved.get_pixel(10, 10).0,
        [0, 0, 0, 0],
        "keyed red is transparent"
    );
    assert_eq!(
        saved.get_pixel(100, 100).0,
        [0, 0, 0, 0],
        "painted red is transparent"
    );
    assert_eq!(saved.get_pixel(70, 100).0, [0, 0, 255, 255]);

    // Cancel ($BTICLOSE): writes the untouched resized original.
    let cancel_dest = temp.path().join("cancelled.png");
    let mut cancel = ImportImageDialog::open(
        std::ptr::null_mut(),
        Lang::English,
        &res,
        &ImportImageOptions::editor(&source, &cancel_dest),
    )
    .unwrap();
    cancel.pick_color_at_image_pixel(10, 10, false);
    cancel.paint_at_image_pixel(100, 100);
    assert!(click(&mut cancel, "$BTICLOSE"));
    let result = cancel.result().unwrap();
    assert_eq!(result.destination, cancel_dest);
    assert!(!result.edited);
    assert!(cancel.done && !cancel.accepted);
    let saved = read_png(&cancel_dest);
    assert_eq!(saved.get_pixel(10, 10).0, [255, 0, 0, 255]);
    assert_eq!(saved.get_pixel(100, 100).0, [0, 0, 255, 255]);

    // Esc cancels without writing; Close does the same.
    let esc_dest = temp.path().join("escaped.png");
    let mut escape = ImportImageDialog::open(
        std::ptr::null_mut(),
        Lang::English,
        &res,
        &ImportImageOptions::editor(&source, &esc_dest),
    )
    .unwrap();
    let window = escape.form.hwnd as isize;
    assert!(escape.handle_event(UiEvent::Key {
        vk: VK_ESCAPE,
        ctrl: false,
        window,
    }));
    assert!(escape.done && !escape.accepted);
    assert!(escape.result().is_none());
    assert!(!esc_dest.exists());

    let close_dest = temp.path().join("closed.png");
    let mut closed = ImportImageDialog::open(
        std::ptr::null_mut(),
        Lang::English,
        &res,
        &ImportImageOptions::editor(&source, &close_dest),
    )
    .unwrap();
    let window = closed.form.hwnd as isize;
    assert!(closed.handle_event(UiEvent::Close { window }));
    assert!(closed.done && !closed.accepted);
    assert!(closed.result().is_none());
    assert!(!close_dest.exists());

    // Enter = Save.
    let enter_dest = temp.path().join("enter.png");
    let mut enter = ImportImageDialog::open(
        std::ptr::null_mut(),
        Lang::English,
        &res,
        &ImportImageOptions::editor(&source, &enter_dest),
    )
    .unwrap();
    enter.pick_color_at_image_pixel(10, 10, false);
    enter.set_tolerance(0, false);
    let window = enter.form.hwnd as isize;
    assert!(enter.handle_event(UiEvent::Key {
        vk: VK_RETURN,
        ctrl: false,
        window,
    }));
    assert!(enter.done && enter.accepted);
    let saved = read_png(&enter_dest);
    assert_eq!(saved.get_pixel(10, 10).0, [0, 0, 0, 0]);
    assert_eq!(saved.get_pixel(100, 100).0, [0, 0, 255, 255]);
}

#[test]
fn import_image_editor_shift_adds_colors_and_input_events() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("source.png");
    write_png(&source, &red_blue_source(128, 128));
    let res = resources();

    // Shift while picking bakes the previous key range permanently.
    let dest = temp.path().join("shift.png");
    let mut dialog = ImportImageDialog::open(
        std::ptr::null_mut(),
        Lang::English,
        &res,
        &ImportImageOptions::editor(&source, &dest),
    )
    .unwrap();
    dialog.pick_color_at_image_pixel(10, 10, false);
    dialog.set_tolerance(0, false);
    assert_eq!(dialog.current_image().get_pixel(10, 10).0, [255, 0, 0, 255]);
    dialog.pick_color_at_image_pixel(100, 10, true);
    assert_eq!(dialog.color_rgb(), [0, 0, 255]);
    assert_eq!(
        dialog.current_image().get_pixel(10, 10).0,
        [0, 0, 0, 0],
        "shift baked the red range"
    );
    assert_eq!(
        dialog.current_image().get_pixel(100, 10).0,
        [0, 0, 255, 255],
        "current blue range is only previewed, not baked"
    );
    dialog.set_picked_color([0, 255, 0], false);
    assert_eq!(dialog.key_range(), ([0, 255, 0], [0, 255, 0]));

    // Input EN_CHANGE events: tolerance clamped to 0..255, pen clamped >= 1.
    let hwnd = dialog.form.hwnd as isize;
    dialog.form.set_text("$BTCHOOSETRANPARENT", "300");
    let tol_id = dialog
        .form
        .control_id_for_var("$BTCHOOSETRANPARENT")
        .unwrap();
    assert!(!dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: tol_id,
        code: EN_CHANGE,
    }));
    assert_eq!(dialog.tolerance(), 255);
    assert_eq!(dialog.form.text("$BTCHOOSETRANPARENT"), "255");

    dialog.form.set_text("$BTCHOOSETRANPARENT", "-5");
    dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: tol_id,
        code: EN_CHANGE,
    });
    assert_eq!(dialog.tolerance(), 0);
    assert_eq!(dialog.form.text("$BTCHOOSETRANPARENT"), "0");

    dialog.form.set_text("$BTCHOOSEPENSIZE", "0");
    let pen_id = dialog.form.control_id_for_var("$BTCHOOSEPENSIZE").unwrap();
    dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: pen_id,
        code: EN_CHANGE,
    });
    assert_eq!(dialog.pen_size(), 1);
    assert_eq!(dialog.form.text("$BTCHOOSEPENSIZE"), "1");

    // UpDown notifications read the buddy fields (instances F06-I0017 / I0020).
    let form_extra = form_data_extra::form("F06").unwrap();
    let instance_index = |instance: &str| {
        form_extra
            .controls
            .iter()
            .position(|spec| spec.instance == instance)
            .unwrap()
    };
    dialog.form.set_text("$BTCHOOSETRANPARENT", "12");
    let tol_updown_id = CONTROL_ID_BASE + instance_index("F06-I0020") as u32;
    assert!(!dialog.handle_event(UiEvent::Notify {
        window: hwnd,
        id: tol_updown_id,
        code: (-722i32) as u32, // UDN_DELTAPOS
    }));
    assert_eq!(dialog.tolerance(), 12);
    dialog.form.set_text("$BTCHOOSEPENSIZE", "6");
    let pen_updown_id = CONTROL_ID_BASE + instance_index("F06-I0017") as u32;
    dialog.handle_event(UiEvent::Notify {
        window: hwnd,
        id: pen_updown_id,
        code: (-722i32) as u32,
    });
    assert_eq!(dialog.pen_size(), 6);

    // Checkbox click event reads the real BM_GETCHECK state.
    dialog.form.set_checked("$CBIUSEMAGENTA", true);
    let cb_id = dialog.form.control_id_for_var("$CBIUSEMAGENTA").unwrap();
    dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: cb_id,
        code: 0,
    });
    assert!(dialog.is_solid_background());

    // Delete brush with pen 6 fills the cross shape.
    dialog.set_picked_color([10, 20, 30], false);
    dialog.paint_at_image_pixel(64, 64);
    assert_eq!(
        dialog.current_image().get_pixel(64, 64).0,
        [10, 20, 30, 255]
    );
    assert_eq!(
        dialog.current_image().get_pixel(61, 64).0,
        [10, 20, 30, 255]
    );
    assert_eq!(
        dialog.current_image().get_pixel(64, 61).0,
        [10, 20, 30, 255]
    );
    dialog.done = true;

    // apply_key_transparency directly (UPDATETRANSPARENCY).
    let mut probe = RgbaImage::from_pixel(2, 1, Rgba([100, 100, 100, 255]));
    probe.put_pixel(1, 0, Rgba([200, 0, 0, 255]));
    apply_key_transparency(&mut probe, [90, 90, 90], [110, 110, 110]);
    assert_eq!(probe.get_pixel(0, 0).0, [0, 0, 0, 0]);
    assert_eq!(probe.get_pixel(1, 0).0, [200, 0, 0, 255]);
}

#[test]
fn import_image_unwritable_destination_keeps_dialog_open() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("source.png");
    write_png(&source, &red_blue_source(128, 128));
    // Destination is an existing directory -> write_png fails.
    let dest = temp.path().join("blocked");
    fs::create_dir_all(&dest).unwrap();
    let res = resources();
    let mut dialog = ImportImageDialog::open(
        std::ptr::null_mut(),
        Lang::English,
        &res,
        &ImportImageOptions::editor(&source, &dest),
    )
    .unwrap();
    assert!(
        !click(&mut dialog, "$BTISAVE"),
        "failed save does not finish the dialog"
    );
    assert!(!dialog.done, "save error keeps the dialog open");
    assert!(dialog.result().is_none());
    let error = dialog.take_error().expect("error recorded");
    assert!(
        error.contains("cannot write") || error.contains("blocked"),
        "{error}"
    );
}

// ===========================================================================
// F26 GUILAYERED
// ===========================================================================

#[test]
fn f26_gui_layered_window_style_controls_and_title() {
    let res = resources();
    let options = LayeredOptions {
        top_text: "MOD Manager",
        width: 500,
        height: 320,
        x: None,
        y: None,
    };
    let layered = gui_layered(std::ptr::null_mut(), Lang::English, &res, &options).unwrap();
    assert_eq!(layered.title, "MOD Manager");
    assert_eq!(layered.form.text("$LBTOP"), "MOD Manager");

    let style = unsafe { GetWindowLongPtrW(layered.form.hwnd, GWL_STYLE) as u32 };
    let exstyle = unsafe { GetWindowLongPtrW(layered.form.hwnd, GWL_EXSTYLE) as u32 };
    assert_eq!(style & 0x8000_0000, 0x8000_0000, "WS_POPUP");
    assert_eq!(exstyle & 0x0008_0000, 0x0008_0000, "WS_EX_LAYERED");
    let (key, flags) = layered_key(layered.form.hwnd).expect("layered attributes");
    assert_eq!(key, MAGENTA_KEY, "16711935 magenta colour key");
    assert_eq!(flags & LWA_COLORKEY, LWA_COLORKEY, "LWA_COLORKEY");
    assert_eq!(window_size(layered.form.hwnd), (500, 320));

    let (by_class, total) = class_counts(&layered.form);
    assert_eq!(total, 9, "{by_class:?}");
    assert_eq!(
        by_class.get("Static").copied(),
        Some(9),
        "8 frame pics + label"
    );

    // CREATEWINDOW frame geometry and the GUILAYERED label (58239).
    assert_eq!(
        relative_rect(&layered.form, "$LBTOP"),
        (16, 4, 500 - 108, 36)
    );
    assert_eq!(
        relative_rect_instance(&layered.form, "CW-TOP"),
        (0, 0, 450, 40)
    );
    assert_eq!(
        relative_rect_instance(&layered.form, "CW-W"),
        (0, 40, 4, 280)
    );
    assert_eq!(
        relative_rect_instance(&layered.form, "CW-E"),
        (496, 40, 4, 280)
    );
    assert_eq!(
        relative_rect_instance(&layered.form, "CW-S"),
        (0, 316, 500, 4)
    );
    assert_eq!(
        relative_rect_instance(&layered.form, "CW-SW"),
        (0, 304, 16, 16)
    );
    assert_eq!(
        relative_rect_instance(&layered.form, "CW-SE"),
        (484, 304, 16, 16)
    );
    assert_eq!(
        relative_rect_instance(&layered.form, "CW-NW"),
        (0, 0, 16, 16)
    );
    assert_eq!(
        relative_rect_instance(&layered.form, "CW-NE"),
        (484, 0, 16, 16)
    );

    // Label: 20 pt bold Bookman; frame pictures are drag handles.
    let label_hwnd = layered.form.hwnd_by_var("$LBTOP").unwrap();
    let (face, height) = inspect::font_face(label_hwnd).expect("label font");
    assert_eq!(face, "Bookman Old Style");
    assert!(height <= -20, "20 pt font height {height}");
    for instance in ["CW-TOP", "CW-W", "CW-SW"] {
        let hwnd = layered.form.hwnd_by_instance(instance).unwrap();
        let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 };
        assert_eq!(
            style & 0x5000_0000,
            0x5000_0000,
            "{instance} WS_CHILD|WS_VISIBLE"
        );
        let exstyle = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 };
        assert_eq!(exstyle & 0x0010_0000, 0x0010_0000, "{instance} drag handle");
    }

    // German title translation.
    let german = gui_layered(
        std::ptr::null_mut(),
        Lang::German,
        &res,
        &LayeredOptions {
            top_text: "MOD Manager",
            width: 300,
            height: 200,
            x: None,
            y: None,
        },
    )
    .unwrap();
    assert_eq!(german.title, "Mod-Manager");
    assert_eq!(german.form.text("$LBTOP"), "Mod-Manager");

    // Explicit screen position and layer specs helper.
    let placed = gui_layered(
        std::ptr::null_mut(),
        Lang::English,
        &res,
        &LayeredOptions {
            top_text: "Icon Chooser",
            width: 400,
            height: 300,
            x: Some(40),
            y: Some(60),
        },
    )
    .unwrap();
    // `MODTOOL_OFFSCREEN_UI=1` moves every NativeForm to (-32000, -32000);
    // the explicit (40, 60) position applies otherwise.
    let expected_origin = if offscreen_ui_enabled() {
        (-32000, -32000)
    } else {
        (40, 60)
    };
    assert_eq!(window_origin(placed.form.hwnd), expected_origin);
    let specs = layered_specs(400, 300, "Icon Chooser");
    assert_eq!(specs.len(), 9);
    assert_eq!(specs[0].rect, modtool_gui::form::Rect::new(0, 0, 350, 40));
    assert_eq!(specs[8].font.pt, 20.0);
    assert_eq!(specs[8].font.weight, 800);
    assert_eq!(specs[8].fg, 15_843_084);
    assert_eq!(specs[8].bg, -2);

    // Sanity: invalid sizes are rejected.
    assert!(
        gui_layered(
            std::ptr::null_mut(),
            Lang::English,
            &res,
            &LayeredOptions {
                top_text: "x",
                width: 0,
                height: 10,
                x: None,
                y: None,
            },
        )
        .is_err()
    );

    let hwnd = placed.form.hwnd;
    drop(placed);
    assert_eq!(
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(hwnd) },
        0
    );
}

// ===========================================================================
// Icon chooser (CREATEICONCHOOSERGUI / ICONCHOOSERLOOP / ICUPDATEARR)
// ===========================================================================

fn chooser_tree() -> (tempfile::TempDir, PathBuf) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("icons");
    fs::create_dir_all(root.join("sub")).unwrap();
    write_png(
        &root.join("sub/nested.png"),
        &RgbaImage::from_pixel(2, 2, Rgba([0, 255, 0, 255])),
    );
    write_png(
        &root.join("b.png"),
        &RgbaImage::from_pixel(4, 4, Rgba([255, 0, 0, 255])),
    );
    write_png(
        &root.join("a.png"),
        &RgbaImage::from_pixel(4, 4, Rgba([0, 0, 255, 255])),
    );
    fs::write(root.join("notes.txt"), b"not an image").unwrap();
    (temp, root)
}

#[test]
fn icon_chooser_controls_geometry_and_cells() {
    let (_temp, root) = chooser_tree();
    let res = resources();
    let mut chooser =
        IconChooserState::open(std::ptr::null_mut(), Lang::English, &res, Some(&root))
            .expect("icon chooser opens");

    assert!(chooser.form.is_visible());
    let style = unsafe { GetWindowLongPtrW(chooser.form.hwnd, GWL_STYLE) as u32 };
    let exstyle = unsafe { GetWindowLongPtrW(chooser.form.hwnd, GWL_EXSTYLE) as u32 };
    assert_eq!(style & 0x8000_0000, 0x8000_0000, "WS_POPUP");
    assert_eq!(exstyle & 0x0008_0000, 0x0008_0000, "WS_EX_LAYERED");
    let (key, flags) = layered_key(chooser.form.hwnd).expect("layered");
    assert_eq!(key, MAGENTA_KEY);
    assert_eq!(flags & LWA_COLORKEY, LWA_COLORKEY);
    assert_eq!(
        window_size(chooser.form.hwnd),
        (ICON_CHOOSER_WIDTH, ICON_CHOOSER_HEIGHT)
    );

    let (by_class, total) = class_counts(&chooser.form);
    assert_eq!(total, 107, "{by_class:?}");
    assert_eq!(
        by_class.get("Static").copied(),
        Some(9),
        "8 frame + title label"
    );
    assert_eq!(
        by_class.get("Button").copied(),
        Some(98),
        "OK + Cancel + 96 cells"
    );

    // Title + buttons (58352–58357).
    assert_eq!(chooser.form.text("$LBTOP"), "Icon Chooser");
    assert_eq!(chooser.form.text("$__OK"), "OK");
    assert_eq!(chooser.form.text("$__CANCEL"), "Cancel");
    assert_eq!(relative_rect(&chooser.form, "$__OK"), (213, 600, 80, 24));
    assert_eq!(
        relative_rect(&chooser.form, "$__CANCEL"),
        (506, 600, 80, 24)
    );

    // 8×12 grid of 60×60 BS_BITMAP buttons (58358–58364).
    assert_eq!(relative_rect(&chooser.form, "$ICBTN0"), (16, 56, 60, 60));
    assert_eq!(relative_rect(&chooser.form, "$ICBTN1"), (80, 56, 60, 60));
    assert_eq!(relative_rect(&chooser.form, "$ICBTN12"), (16, 120, 60, 60));
    assert_eq!(relative_rect(&chooser.form, "$ICBTN95"), (720, 504, 60, 60));
    let cell_hwnd = chooser.form.hwnd_by_var("$ICBTN37").unwrap();
    let cell_style = unsafe { GetWindowLongPtrW(cell_hwnd, GWL_STYLE) as u32 };
    assert_eq!(cell_style & 0x80, 0x80, "BS_BITMAP");
    assert_eq!(cell_style & 0x5000_0000, 0x5000_0000, "WS_CHILD|WS_VISIBLE");
    assert!(chooser.form.control_id_for_var("$ICBTN96").is_none());
    for cell in 0..ICON_CHOOSER_CELLS {
        let var = format!("$ICBTN{cell}");
        let hwnd = chooser.form.hwnd_by_var(&var).unwrap();
        let image = unsafe { SendMessageW(hwnd, BM_GETIMAGE, 0, 0) };
        assert_ne!(image, 0, "cell {cell} has a bitmap");
    }

    // ICUPDATEARR: folders first, then files, full paths, sorted.
    assert_eq!(chooser.current_dir(), root.as_path());
    let names: Vec<&str> = chooser
        .entries()
        .iter()
        .map(|entry| entry.name.as_str())
        .collect();
    assert_eq!(names, ["sub", "a.png", "b.png", "notes.txt"]);
    let path_string = |relative: &str| {
        let mut path = root.clone();
        for part in relative.split('/') {
            path.push(part);
        }
        path.to_string_lossy().into_owned()
    };

    // ICONCHOOSERDRAW: cell 0 = "..", cells 1.. = entries, empty cells blank.
    assert_eq!(chooser.form.text("$ICBTN0"), "..");
    assert_eq!(chooser.cell_tooltip(0), "..");
    assert_eq!(chooser.form.text("$ICBTN1"), path_string("sub"));
    assert_eq!(chooser.cell_tooltip(1), path_string("sub"));
    assert_eq!(chooser.form.text("$ICBTN2"), path_string("a.png"));
    assert_eq!(chooser.cell_tooltip(2), path_string("a.png"));
    assert_eq!(chooser.form.text("$ICBTN3"), path_string("b.png"));
    assert_eq!(chooser.form.text("$ICBTN4"), path_string("notes.txt"));
    assert_eq!(chooser.form.text("$ICBTN5"), "");
    assert_eq!(chooser.cell_tooltip(5), "");
    assert_eq!(chooser.form.text("$ICBTN95"), "");

    // Clicking a file returns its full path (58323–58324 / 58309–58312).
    assert!(click_chooser(&mut chooser, "$ICBTN2"));
    assert!(chooser.done && chooser.accepted);
    assert_eq!(
        chooser.result.as_deref(),
        Some(path_string("a.png").as_str())
    );

    // German button captions.
    let german =
        IconChooserState::open(std::ptr::null_mut(), Lang::German, &res, Some(&root)).unwrap();
    assert_eq!(german.form.text("$__OK"), "OK");
    assert_eq!(german.form.text("$__CANCEL"), "Abbruch");
    assert_eq!(german.form.text("$LBTOP"), "Icon Chooser");
}

#[test]
fn icon_chooser_navigation_selection_and_cancel() {
    let (_temp, root) = chooser_tree();
    let res = resources();
    let path_string = |relative: &str| {
        let mut path = root.clone();
        for part in relative.split('/') {
            path.push(part);
        }
        path.to_string_lossy().into_owned()
    };

    // Directory click enters the folder and redraws (58324–58329).
    let mut chooser =
        IconChooserState::open(std::ptr::null_mut(), Lang::English, &res, Some(&root)).unwrap();
    assert!(!click_chooser(&mut chooser, "$ICBTN1"));
    assert!(!chooser.done);
    assert_eq!(chooser.current_dir(), root.join("sub"));
    let names: Vec<&str> = chooser
        .entries()
        .iter()
        .map(|entry| entry.name.as_str())
        .collect();
    assert_eq!(names, ["nested.png"]);
    assert_eq!(chooser.form.text("$ICBTN0"), "..");
    assert_eq!(chooser.form.text("$ICBTN1"), path_string("sub/nested.png"));
    assert_eq!(chooser.form.text("$ICBTN2"), "");

    // Parent navigation via ".." (58317–58321).
    assert!(!click_chooser(&mut chooser, "$ICBTN0"));
    assert_eq!(chooser.current_dir(), root.as_path());
    assert_eq!(chooser.entries().len(), 4);
    assert_eq!(chooser.form.text("$ICBTN2"), path_string("a.png"));

    // Enter sub again and choose the file.
    assert!(!click_chooser(&mut chooser, "$ICBTN1"));
    assert!(click_chooser(&mut chooser, "$ICBTN1"));
    assert!(chooser.done && chooser.accepted);
    assert_eq!(
        chooser.result.as_deref(),
        Some(path_string("sub/nested.png").as_str())
    );

    // Empty cell clicks are ignored.
    let mut empty_click =
        IconChooserState::open(std::ptr::null_mut(), Lang::English, &res, Some(&root)).unwrap();
    assert!(!click_chooser(&mut empty_click, "$ICBTN20"));
    assert!(!empty_click.done);
    assert!(empty_click.result.is_none());

    // OK, Cancel, Esc and window close all cancel with no result (58335–58342).
    for how in ["ok", "cancel", "esc", "close"] {
        let mut chooser =
            IconChooserState::open(std::ptr::null_mut(), Lang::English, &res, Some(&root)).unwrap();
        let hwnd = chooser.form.hwnd as isize;
        match how {
            "ok" => assert!(click_chooser(&mut chooser, "$__OK")),
            "cancel" => assert!(click_chooser(&mut chooser, "$__CANCEL")),
            "esc" => assert!(chooser.handle_event(UiEvent::Key {
                vk: VK_ESCAPE,
                ctrl: false,
                window: hwnd,
            })),
            _ => assert!(chooser.handle_event(UiEvent::Close { window: hwnd })),
        }
        assert!(chooser.done, "{how}");
        assert!(!chooser.accepted, "{how}");
        assert!(chooser.result.is_none(), "{how}");
    }
}

#[test]
fn icon_chooser_off_by_one_fix_and_95_entry_limit() {
    let res = resources();

    // Original ICONCHOOSERDRAW hid folders with 1 or 2 entries
    // (`$ICONARR[0] > $BTNCOUNT + $START`); the port shows them.
    let single = tempfile::tempdir().unwrap();
    write_png(
        &single.path().join("only.png"),
        &RgbaImage::from_pixel(2, 2, Rgba([200, 100, 50, 255])),
    );
    let mut one = IconChooserState::open(
        std::ptr::null_mut(),
        Lang::English,
        &res,
        Some(single.path()),
    )
    .unwrap();
    assert_eq!(one.entries().len(), 1);
    assert_eq!(
        one.form.text("$ICBTN1"),
        single.path().join("only.png").to_string_lossy()
    );
    assert!(click_chooser(&mut one, "$ICBTN1"));
    assert_eq!(
        one.result.as_deref(),
        Some(single.path().join("only.png").to_string_lossy().as_ref())
    );

    // 100 entries: 95 cells show entries 0..=94; no cell 96 exists.
    let many = tempfile::tempdir().unwrap();
    for index in 0..100 {
        write_png(
            &many.path().join(format!("f{index:03}.png")),
            &RgbaImage::from_pixel(2, 2, Rgba([1, 2, 3, 255])),
        );
    }
    let chooser =
        IconChooserState::open(std::ptr::null_mut(), Lang::English, &res, Some(many.path()))
            .unwrap();
    assert_eq!(chooser.entries().len(), 100);
    assert_eq!(
        chooser.form.text("$ICBTN1"),
        many.path().join("f000.png").to_string_lossy()
    );
    assert_eq!(
        chooser.form.text("$ICBTN95"),
        many.path().join("f094.png").to_string_lossy()
    );
    assert!(chooser.form.control_id_for_var("$ICBTN96").is_none());
    let listed = list_icon_entries(many.path());
    assert_eq!(listed.len(), 100);
    assert_eq!(listed[0].name, "f000.png");
}

#[test]
fn icon_chooser_default_start_dir_and_listing() {
    let res = resources();
    if let Some(dir) = default_icon_chooser_dir(&res) {
        let chooser =
            IconChooserState::open(std::ptr::null_mut(), Lang::English, &res, None).unwrap();
        assert_eq!(chooser.current_dir(), dir.as_path());
        assert!(
            chooser
                .current_dir()
                .to_string_lossy()
                .replace('\\', "/")
                .ends_with("modgraphics/data/ui/2kimages/main/3dicons")
        );
    }
    // Missing directory yields an empty listing, not an error.
    let missing = std::env::temp_dir().join("modtool-icon-chooser-missing-dir");
    let entries = list_icon_entries(&missing);
    assert!(entries.is_empty());
    let chooser =
        IconChooserState::open(std::ptr::null_mut(), Lang::English, &res, Some(&missing)).unwrap();
    assert!(chooser.entries().is_empty());
    assert_eq!(chooser.form.text("$ICBTN0"), "..");
    assert_eq!(chooser.form.text("$ICBTN1"), "");
}

// ===========================================================================
// GETITEMIMAGE / UPDATEICON / GENICONLIB UI wiring
// ===========================================================================

#[test]
fn get_item_image_plan_and_conversion() {
    let temp = tempfile::tempdir().unwrap();
    let modgraphics = temp.path().join("modgraphics");
    let source_dir = temp.path().join("src");
    let source = source_dir.join("pic.png");
    write_png(&source, &red_blue_source(64, 32));
    let res = resources();

    // Plan: non-Ctrl asks the injected picker (or FileOpenDialog).
    let picked = source.clone();
    let picker = move || -> Option<PathBuf> { Some(picked.clone()) };
    let options = IconChooserOptions {
        current_icon: None,
        ctrl_pressed: false,
        modgraphics_dir: Some(&modgraphics),
        pick_file: Some(&picker),
        background: None,
    };
    let destination = modgraphics
        .join("data")
        .join("modgraphics")
        .join("icons")
        .join("pic.png");
    assert_eq!(
        plan_item_image(std::ptr::null_mut(), Lang::English, &res, &options),
        Some(ItemImageAction::Convert {
            source: source.clone(),
            destination: destination.clone(),
        })
    );

    // get_item_image converts $MODE = 0 into the modgraphics icons folder.
    let chosen = get_item_image(std::ptr::null_mut(), Lang::English, &res, &options)
        .expect("image converted");
    assert_eq!(chosen, destination.to_string_lossy());
    assert!(destination.is_file());
    let decoded = read_png(&destination);
    assert_eq!(decoded.dimensions(), (128, 128));
    assert!(decoded.get_pixel(10, 10).0[0] > 200);
    assert!(decoded.get_pixel(100, 100).0[2] > 200);

    // Picker cancel -> None, nothing written.
    let cancel = || -> Option<PathBuf> { None };
    let cancel_options = IconChooserOptions {
        current_icon: None,
        ctrl_pressed: false,
        modgraphics_dir: Some(&modgraphics),
        pick_file: Some(&cancel),
        background: None,
    };
    assert_eq!(
        plan_item_image(std::ptr::null_mut(), Lang::English, &res, &cancel_options),
        None
    );
    assert_eq!(
        get_item_image(std::ptr::null_mut(), Lang::English, &res, &cancel_options),
        None
    );

    // Ctrl branch plans an edit of $CURRENTICON in the Simple Icon Editor.
    let current = modgraphics.join("data/modgraphics/icons/old_icon.png");
    let current_text = current.to_string_lossy().into_owned();
    let edit_options = IconChooserOptions {
        current_icon: Some(&current_text),
        ctrl_pressed: true,
        modgraphics_dir: Some(&modgraphics),
        pick_file: None,
        background: None,
    };
    assert_eq!(
        plan_item_image(std::ptr::null_mut(), Lang::English, &res, &edit_options),
        Some(ItemImageAction::Edit {
            source: current.clone(),
            destination: current.clone(),
        })
    );
    let no_current = IconChooserOptions {
        current_icon: None,
        ctrl_pressed: true,
        modgraphics_dir: Some(&modgraphics),
        pick_file: None,
        background: None,
    };
    assert_eq!(
        plan_item_image(std::ptr::null_mut(), Lang::English, &res, &no_current),
        None
    );

    // DDS source converts through the pure-Rust path.
    let shipped_dds = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../ModTool_5.5/ModTool/EditorFiles/ResearchFeature/data/modgraphics/icons/icon_chocolate_0.dds");
    if shipped_dds.is_file() {
        let dds = source_dir.join("icon_chocolate_0.dds");
        fs::copy(&shipped_dds, &dds).unwrap();
        let dds_picker = move || -> Option<PathBuf> { Some(dds.clone()) };
        let dds_options = IconChooserOptions {
            current_icon: None,
            ctrl_pressed: false,
            modgraphics_dir: Some(&modgraphics),
            pick_file: Some(&dds_picker),
            background: None,
        };
        let chosen = get_item_image(std::ptr::null_mut(), Lang::English, &res, &dds_options)
            .expect("DDS converted");
        assert!(chosen.ends_with("icon_chocolate_0.png"));
        let converted = read_png(Path::new(&chosen));
        assert_eq!(converted.dimensions(), (128, 128));
    }

    // UPDATEICON data part + ICONFORID helper.
    let mut library = IconLibrary::new();
    let current = update_icon(&mut library, "2000000001", &destination);
    assert_eq!(current, destination.to_string_lossy().replace('/', "\\"));
    assert!(library.contains_icon("2000000001"));
    assert_eq!(icon_for_item(&library, "2000000001"), current);
    assert_eq!(icon_for_item(&library, "9999999"), "9999999");
    let before = library.icons_len();
    let _ = update_icon(&mut library, "0", &destination);
    assert_eq!(library.icons_len(), before, "GUID 0 is not registered");
}

#[test]
fn geniconlib_ui_wiring_with_resources() {
    let temp = tempfile::tempdir().unwrap();
    let modtool_dir = temp.path().join("ModTool");
    let editor_files = modtool_dir.join("EditorFiles");
    let t_all = editor_files.join("_tAll");
    let wrapper = |template: &str, guid: &str| {
        format!(
            "<ModOps><ModOp GUID=\"1\" Type=\"Replace\" Path=\"/\"><Asset><Template>{template}</Template><Values><Standard><GUID>{guid}</GUID></Standard></Values></Asset></ModOp></ModOps>"
        )
    };
    let entries = [
        ("5001", "Product", "Testprodukt"),
        ("5002", "FarmBuilding", "Testfarm"),
        ("5003", "TradeShip", "Testschiff"),
    ];
    let icons_dir = temp.path().join("icons");
    let mut library = IconLibrary::new();
    for (guid, template, _) in entries {
        fs::create_dir_all(&t_all).unwrap();
        fs::write(
            t_all.join(format!("{guid} [{guid}].xml")),
            wrapper(template, guid),
        )
        .unwrap();
        let icon = icons_dir.join(format!("{guid}.png"));
        write_png(
            &icon,
            &RgbaImage::from_pixel(3, 3, Rgba([guid.as_bytes()[3], 100, 200, 255])),
        );
        assert!(library.add_icon(guid, &icon));
    }
    let texts_path = temp.path().join("texts_german.xml");
    let texts = format!(
        "<TextExport><Texts><Text><GUID>5001</GUID><Text>{}</Text></Text><Text><GUID>5002</GUID><Text>{}</Text></Text><Text><GUID>5003</GUID><Text>{}</Text></Text></Texts></TextExport>",
        entries[0].2, entries[1].2, entries[2].2
    );
    fs::write(&texts_path, texts).unwrap();
    fs::create_dir_all(modtool_dir.join("local")).unwrap();
    fs::write(
        modtool_dir.join("local/trans_ger.xml"),
        "<Translations>\
         <Item><gui>Products</gui><trans>Produkte</trans></Item>\
         <Item><gui>Farms</gui><trans>Farmen</trans></Item>\
         <Item><gui>Factories</gui><trans>Fabriken</trans></Item>\
         <Item><gui>Items</gui><trans>Items</trans></Item>\
         <Item><gui>Vehicles</gui><trans>Schiffe</trans></Item>\
         <Item><gui>Public</gui><trans>Öffentlich</trans></Item>\
         </Translations>",
    )
    .unwrap();

    let res = Resources::discover(
        None,
        None,
        Some(&editor_files),
        Some(&texts_path),
        Some(&modtool_dir),
    );
    assert_eq!(
        icon_library_directory(&res),
        Some(modtool_dir.join("Icons"))
    );
    assert_eq!(
        res.res_file("back_empty.bmp"),
        None,
        "temp resources have no res/ folder"
    );

    // GENICONLIB with German category names from the translation file.
    let destination = temp.path().join("out_icons");
    let report = generate_icon_library_with_resources(Lang::German, &res, &library, &destination)
        .expect("GENICONLIB runs");
    assert_eq!(report.copied.len(), 3, "{:?}", report.failed);
    assert!(report.failed.is_empty());
    assert!(report.skipped_no_text.is_empty());
    assert!(report.skipped_no_template.is_empty());
    assert!(
        destination
            .join("Produkte/5001 [Testprodukt].png")
            .is_file(),
        "German Products folder"
    );
    assert!(destination.join("Farmen/5002 [Testfarm].png").is_file());
    assert!(destination.join("Schiffe/5003 [Testschiff].png").is_file());
    assert_eq!(
        read_png(&destination.join("Produkte/5001 [Testprodukt].png")).dimensions(),
        (3, 3)
    );

    // English run uses the English translation keys as folder names.
    let destination_en = temp.path().join("out_icons_en");
    let report_en =
        generate_icon_library_with_resources(Lang::English, &res, &library, &destination_en)
            .expect("GENICONLIB runs (en)");
    assert_eq!(report_en.copied.len(), 3);
    assert!(
        destination_en
            .join("Products/5001 [Testprodukt].png")
            .is_file()
    );
    assert!(destination_en.join("Farms/5002 [Testfarm].png").is_file());
    assert!(
        destination_en
            .join("Vehicles/5003 [Testschiff].png")
            .is_file()
    );
}

#[test]
fn icon_library_folder_picker_is_declared() {
    // The folder picker uses SHBrowseForFolderW; calling it would open a modal
    // dialog, so only the non-interactive path is exercised here:
    let temp = tempfile::tempdir().unwrap();
    let res = Resources::discover(
        None,
        None,
        Some(&temp.path().join("EditorFiles")),
        None,
        Some(temp.path()),
    );
    assert_eq!(
        icon_library_directory(&res),
        Some(temp.path().join("Icons"))
    );
    // create_icon_chooser_gui is a blocking wrapper; verify its non-blocking
    // core open path in the chooser tests above.
    let _: fn(HWND, Lang, &Resources, i32) -> Option<String> = create_icon_chooser_gui;
}

// ===========================================================================
// GENICONLIB F38 progress overlay (`_PROGRESSON` / `_PROGRESSSET` / `_PROGRESSOFF`)
// ===========================================================================

fn shipped_res() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../ModTool_5.5/ModTool/res")
}

fn overlay_resources(modtool_dir: &Path, editor_files: &Path, texts_path: &Path) -> Resources {
    Resources::discover(
        None,
        Some(&shipped_res()),
        Some(editor_files),
        Some(texts_path),
        Some(modtool_dir),
    )
}

fn dummy_parent(res: &Resources) -> NativeForm {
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
        res,
        Lang::English,
        CreateOptions {
            hidden: true,
            ..Default::default()
        },
    )
    .expect("dummy parent window")
}

/// Top-level `ModToolNativeGui` windows owned by `parent` (hidden/owned test
/// forms only).
fn owned_native_windows(parent: HWND) -> Vec<HWND> {
    struct Search {
        parent: HWND,
        found: Vec<HWND>,
    }
    unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> i32 {
        let search = unsafe { &mut *(lparam as *mut Search) };
        if unsafe { GetWindow(hwnd, GW_OWNER) } == search.parent {
            let mut class = [0u16; 64];
            let len = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) };
            let name = String::from_utf16_lossy(&class[..len.max(0) as usize]);
            if name == "ModToolNativeGui" {
                search.found.push(hwnd);
            }
        }
        1
    }
    let mut search = Search {
        parent,
        found: Vec::new(),
    };
    unsafe { EnumWindows(Some(callback), &mut search as *mut Search as LPARAM) };
    search.found
}

struct GenIconFixture {
    _temp: tempfile::TempDir,
    editor_files: PathBuf,
    texts_path: PathBuf,
    modtool_dir: PathBuf,
    library: IconLibrary,
}

impl GenIconFixture {
    fn new(keys: usize) -> Self {
        let temp = tempfile::tempdir().expect("tempdir");
        let modtool_dir = temp.path().join("ModTool");
        let editor_files = modtool_dir.join("EditorFiles");
        let t_all = editor_files.join("_tAll");
        fs::create_dir_all(&t_all).unwrap();
        let icon = temp.path().join("icon.png");
        write_png(&icon, &RgbaImage::from_pixel(3, 3, Rgba([10, 20, 30, 255])));
        let mut library = IconLibrary::new();
        let mut text_entries = String::new();
        for index in 0..keys {
            let guid = format!("{:07}", 1_000_000 + index);
            let template = match index % 3 {
                0 => "Product",
                1 => "FarmBuilding",
                _ => "TradeShip",
            };
            fs::write(
                t_all.join(format!("{guid} [{guid}].xml")),
                format!(
                    "<ModOps><ModOp GUID=\"1\" Type=\"Replace\" Path=\"/\"><Asset><Template>{template}</Template><Values><Standard><GUID>{guid}</GUID></Standard></Values></Asset></ModOp></ModOps>"
                ),
            )
            .unwrap();
            assert!(library.add_icon(&guid, &icon));
            text_entries.push_str(&format!(
                "<Text><GUID>{guid}</GUID><Text>Name {index}</Text></Text>"
            ));
        }
        let texts_path = temp.path().join("texts_english.xml");
        fs::write(
            &texts_path,
            format!("<TextExport><Texts>{text_entries}</Texts></TextExport>"),
        )
        .unwrap();
        Self {
            _temp: temp,
            editor_files,
            texts_path,
            modtool_dir,
            library,
        }
    }

    fn resources(&self) -> Resources {
        overlay_resources(&self.modtool_dir, &self.editor_files, &self.texts_path)
    }
}

#[derive(Debug, Clone)]
struct GenIconOverlayRecord {
    stage: GenIconStage,
    kind: ProgressKind,
    percent: i32,
    main_text: String,
    sub_text: String,
    label_main: String,
    label_sub: String,
    progress_rect: Option<(i32, i32, i32, i32)>,
    back_rect: Option<(i32, i32, i32, i32)>,
    hwnd: isize,
    window_exists: bool,
    visible: bool,
    topmost: bool,
    closed: bool,
    size: (i32, i32),
    owned_by_parent: bool,
    parent_enabled: bool,
}

/// Snapshots the live F38 `ProgressOverlay` at every `GenIconStage` (same
/// pattern as the splitter overlay hook).
fn overlay_recorder(
    records: Rc<RefCell<Vec<GenIconOverlayRecord>>>,
    parent: HWND,
) -> impl FnMut(&ProgressOverlay, GenIconStage) + 'static {
    let parent_raw = parent as isize;
    move |overlay: &ProgressOverlay, stage: GenIconStage| {
        let parent = parent_raw as HWND;
        let hwnd = overlay.hwnd();
        records.borrow_mut().push(GenIconOverlayRecord {
            stage,
            kind: overlay.kind,
            percent: overlay.percent,
            main_text: overlay.main_text.clone(),
            sub_text: overlay.sub_text.clone(),
            label_main: overlay.form.text("$PROGMAINTEXT"),
            label_sub: overlay.form.text("$PROGSUBTEXT"),
            progress_rect: overlay.progress_rect,
            back_rect: overlay.back_rect,
            hwnd: hwnd as isize,
            window_exists: unsafe { IsWindow(hwnd) != 0 },
            visible: overlay.form.is_visible(),
            topmost: overlay.is_topmost(),
            closed: overlay.is_closed(),
            size: window_size(hwnd),
            owned_by_parent: unsafe { GetWindow(hwnd, GW_OWNER) } == parent,
            parent_enabled: unsafe { IsWindowEnabled(parent) != 0 },
        });
    }
}

#[test]
fn geniconlib_progress_overlay_drives_updates_and_closes_on_success() {
    let fixture = GenIconFixture::new(205);
    let res = fixture.resources();
    let parent = dummy_parent(&res);
    let destination = fixture._temp.path().join("out_icons");
    let records = Rc::new(RefCell::new(Vec::new()));
    let options = GenIconOptions::new()
        .with_parent(parent.hwnd)
        .with_progress_hook(overlay_recorder(records.clone(), parent.hwnd));
    let outcome = generate_icon_library_with_options(
        Lang::English,
        &res,
        &fixture.library,
        &destination,
        options,
    )
    .expect("GENICONLIB runs");
    assert!(outcome.progress_overlay_error.is_none());
    assert_eq!(outcome.report.copied.len(), 205);
    assert!(
        outcome.report.failed.is_empty(),
        "{:?}",
        outcome.report.failed
    );
    assert!(outcome.report.skipped_no_text.is_empty());
    assert!(destination.join("Products/1000000 [Name 0].png").is_file());
    assert!(destination.join("Farms/1000001 [Name 1].png").is_file());
    assert!(destination.join("Vehicles/1000002 [Name 2].png").is_file());

    let recorded = records.borrow().clone();
    assert_eq!(
        recorded.iter().map(|r| r.stage).collect::<Vec<_>>(),
        vec![
            GenIconStage::Opened,
            GenIconStage::Updated,
            GenIconStage::Updated,
            GenIconStage::Updated,
            GenIconStage::Updated,
            GenIconStage::Closed,
        ]
    );
    // _PROGRESSON(GT("Creating icon library..."), "in .\Icons", -1, -1,
    // $PARENT) (43152): F38 460x87, topmost, owned by the parent, parent
    // disabled while open; no bar painted yet.
    let opened = &recorded[0];
    assert_eq!(opened.kind, ProgressKind::Main);
    assert_eq!(opened.percent, 0);
    assert_eq!(opened.main_text, "Creating icon library...");
    assert_eq!(opened.sub_text, r"in .\Icons");
    assert_eq!(opened.label_main, "Creating icon library...");
    assert_eq!(opened.label_sub, r"in .\Icons");
    assert_eq!(opened.progress_rect, None);
    assert_eq!(opened.back_rect, None);
    assert!(opened.window_exists && opened.visible && opened.topmost);
    assert!(!opened.closed && !opened.parent_enabled);
    assert_eq!(opened.size, (460, 87));
    assert!(opened.owned_by_parent);
    // Backend callbacks (0,100,200,205) -> _PROGRESSSET integer percents
    // 0, 48, 97 and final 100 (43156, 43175).
    assert_eq!(
        recorded[1..5].iter().map(|r| r.percent).collect::<Vec<_>>(),
        vec![0, 48, 97, 100]
    );
    for record in &recorded[1..5] {
        assert_eq!(record.stage, GenIconStage::Updated);
        assert_eq!(record.kind, ProgressKind::Main);
        let width = record.percent * 434 / 100;
        assert_eq!(record.progress_rect, Some((13, 60, width, 12)));
        assert_eq!(record.back_rect, Some((13 + width, 60, 434 - width, 12)));
        assert_eq!(record.label_main, "Creating icon library...");
        assert_eq!(record.label_sub, r"in .\Icons");
        assert!(record.window_exists && record.visible && record.topmost);
        assert!(!record.closed && !record.parent_enabled);
        assert_eq!(record.hwnd, opened.hwnd);
        assert!(record.owned_by_parent);
    }
    // _PROGRESSOFF (43176): hidden, closed, parent re-enabled inside the hook;
    // the window is destroyed once the call returns.
    let closed = &recorded[5];
    assert_eq!(closed.stage, GenIconStage::Closed);
    assert_eq!(closed.hwnd, opened.hwnd);
    assert!(closed.window_exists && !closed.visible && closed.closed);
    assert!(closed.parent_enabled);
    let overlay_hwnd = opened.hwnd as HWND;
    assert_eq!(
        unsafe { IsWindow(overlay_hwnd) },
        0,
        "F38 overlay destroyed after GENICONLIB"
    );
    assert!(owned_native_windows(parent.hwnd).is_empty());
    assert_ne!(unsafe { IsWindowEnabled(parent.hwnd) }, 0);
}

#[test]
fn geniconlib_progress_overlay_error_headless_and_german() {
    let fixture = GenIconFixture::new(3);
    let res = fixture.resources();
    let parent = dummy_parent(&res);
    let records = Rc::new(RefCell::new(Vec::new()));

    // Error path: destination exists as a file -> DirCreate fails (43153);
    // the overlay still opens, closes and re-enables the parent, Err is returned.
    let blocked = fixture._temp.path().join("blocked");
    fs::write(&blocked, b"not a directory").unwrap();
    let options = GenIconOptions::new()
        .with_parent(parent.hwnd)
        .with_progress_hook(overlay_recorder(records.clone(), parent.hwnd));
    let error = generate_icon_library_with_options(
        Lang::English,
        &res,
        &fixture.library,
        &blocked,
        options,
    )
    .expect_err("invalid destination is an error");
    assert!(!error.is_empty());
    let overlay_hwnd = {
        let recorded = records.borrow();
        assert_eq!(
            recorded.iter().map(|r| r.stage).collect::<Vec<_>>(),
            vec![GenIconStage::Opened, GenIconStage::Closed],
            "{recorded:?}"
        );
        let opened = &recorded[0];
        assert!(opened.window_exists && opened.visible && !opened.closed && !opened.parent_enabled);
        assert_eq!(opened.main_text, "Creating icon library...");
        let closed = &recorded[1];
        assert_eq!(closed.hwnd, opened.hwnd);
        assert!(closed.window_exists && !closed.visible && closed.closed);
        assert!(closed.parent_enabled);
        opened.hwnd as HWND
    };
    assert_eq!(
        unsafe { IsWindow(overlay_hwnd) },
        0,
        "overlay destroyed on error path"
    );
    assert!(owned_native_windows(parent.hwnd).is_empty());
    assert_ne!(unsafe { IsWindowEnabled(parent.hwnd) }, 0);
    records.borrow_mut().clear();

    // Headless: show_progress=false creates no window and calls no hook.
    let headless_dest = fixture._temp.path().join("out_headless");
    let options = GenIconOptions::new()
        .with_show_progress(false)
        .with_parent(parent.hwnd)
        .with_progress_hook(overlay_recorder(records.clone(), parent.hwnd));
    let outcome = generate_icon_library_with_options(
        Lang::English,
        &res,
        &fixture.library,
        &headless_dest,
        options,
    )
    .expect("headless GENICONLIB runs");
    assert_eq!(outcome.report.copied.len(), 3);
    assert!(outcome.progress_overlay_error.is_none());
    assert!(records.borrow().is_empty(), "hook is not called headless");
    assert!(owned_native_windows(parent.hwnd).is_empty());
    assert_ne!(unsafe { IsWindowEnabled(parent.hwnd) }, 0);
    assert!(
        headless_dest
            .join("Products/1000000 [Name 0].png")
            .is_file()
    );

    // German run: main text is translate(Lang::German, "Creating icon
    // library...") (no German entry in the shipped table -> source key), the
    // sub text stays "in .\Icons"; same overlay lifecycle.
    let de_dest = fixture._temp.path().join("out_de");
    let options = GenIconOptions::new()
        .with_parent(parent.hwnd)
        .with_progress_hook(overlay_recorder(records.clone(), parent.hwnd));
    let outcome =
        generate_icon_library_with_options(Lang::German, &res, &fixture.library, &de_dest, options)
            .expect("GENICONLIB runs in German");
    assert_eq!(outcome.report.copied.len(), 3);
    assert!(outcome.progress_overlay_error.is_none());
    let expected_main = translate(Lang::German, "Creating icon library...");
    assert_eq!(expected_main, "Creating icon library...");
    let recorded = records.borrow().clone();
    assert_eq!(
        recorded.iter().map(|r| r.stage).collect::<Vec<_>>(),
        vec![
            GenIconStage::Opened,
            GenIconStage::Updated,
            GenIconStage::Updated,
            GenIconStage::Closed,
        ]
    );
    assert_eq!(recorded[0].main_text, expected_main);
    assert_eq!(recorded[0].label_main, expected_main);
    assert_eq!(recorded[0].sub_text, r"in .\Icons");
    assert_eq!(recorded[0].label_sub, r"in .\Icons");
    assert_eq!(recorded[1].percent, 0);
    assert_eq!(recorded[1].progress_rect, Some((13, 60, 0, 12)));
    assert_eq!(recorded[2].percent, 100);
    assert_eq!(recorded[2].progress_rect, Some((13, 60, 434, 12)));
    assert!(recorded[3].closed && recorded[3].parent_enabled && !recorded[3].visible);
    let de_hwnd = recorded[0].hwnd as HWND;
    drop(recorded);
    assert_eq!(unsafe { IsWindow(de_hwnd) }, 0);
    assert!(owned_native_windows(parent.hwnd).is_empty());
    assert_ne!(unsafe { IsWindowEnabled(parent.hwnd) }, 0);

    // Compatibility wrapper (original 4-argument signature) still works with
    // real resources and the default parentless overlay.
    let legacy_dest = fixture._temp.path().join("out_legacy");
    let report =
        generate_icon_library_with_resources(Lang::English, &res, &fixture.library, &legacy_dest)
            .expect("legacy wrapper runs");
    assert_eq!(report.copied.len(), 3);
    assert_eq!(report.failed.len(), 0, "{:?}", report.failed);
}

#[test]
fn icon_chooser_owned_assets_and_empty_cell_backdrop_fallback() {
    let res = resources();
    // Shared palette / colour-key constants (form.rs is the single source).
    assert_eq!(MAGENTA_KEY, modtool_gui::form::LAYERED_COLOR_KEY);
    assert_eq!(MAGENTA_KEY, 0x00FF_00FF);
    // Frame/folder/backdrop assets used by icon_ui resolve in res/.
    for name in [
        "top_clear.bmp",
        "back_w.bmp",
        "back_e.bmp",
        "back_s.bmp",
        "back_sw.bmp",
        "back_se.bmp",
        "back_nw.bmp",
        "back_ne.bmp",
        "back_factory.bmp",
        "back_empty.bmp",
        "bt_folder.png",
        "bt_folder_up.png",
        "mb_left.png",
        "mb_right.png",
        "icon_item.png",
    ] {
        assert!(res.res_file(name).is_some(), "{name} resolves in res/");
    }
    // AutoIt ICONCHOOSERDRAW asks for bt_empty.png (58289); the shipped res/
    // has no bt_empty.png (only the 30x21 solid bt_empty.bmp), so empty cells
    // show the plain back_factory.bmp backdrop like the original GDI+ failure.
    assert!(res.res_file("bt_empty.png").is_none());
    assert!(res.res_file("bt_empty.bmp").is_some());

    let (_temp, root) = chooser_tree();
    let chooser = IconChooserState::open(std::ptr::null_mut(), Lang::English, &res, Some(&root))
        .expect("icon chooser opens");
    let backdrop_path = res.res_file("back_factory.bmp").expect("back_factory.bmp");
    let backdrop = modtool_gui::icon_ui::decode_image(&backdrop_path).expect("decode backdrop");
    let backdrop60 =
        image::imageops::resize(&backdrop, 60, 60, image::imageops::FilterType::CatmullRom);
    let expected = backdrop60.get_pixel(10, 10).0;
    // Cell 37 is empty (4 entries in chooser_tree); it holds the plain backdrop.
    let empty_px = chooser
        .form
        .image_pixel("$ICBTN37", 10, 10)
        .expect("empty cell bitmap");
    assert_eq!(empty_px, expected, "empty cell = resized back_factory.bmp");
    // Cell 1 is the folder entry: bt_folder.png is alpha-blended over the backdrop.
    let folder_px = chooser
        .form
        .image_pixel("$ICBTN1", 10, 10)
        .expect("folder cell bitmap");
    assert_ne!(folder_px, expected, "folder cell composites bt_folder.png");
    // Populated file cells keep real bitmaps too.
    assert!(chooser.form.image_pixel("$ICBTN2", 10, 10).is_some());
}
