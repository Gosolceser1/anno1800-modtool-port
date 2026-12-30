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
    EnumWindows, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetClassNameW, GetWindow, GetWindowLongPtrW,
    GetWindowRect, IsWindow, SendMessageW,
};

use modtool_features::icons::IconLibrary;
use modtool_gui::form::{Lang, translate};
use modtool_gui::form_data_extra;
use modtool_gui::icon_ui::{
    GenIconOptions, GenIconStage, IMPORT_IMAGE_HEIGHT, IMPORT_IMAGE_WIDTH, IconChooserOptions,
    ImportImageDialog, ImportImageOptions, ItemImageAction, apply_key_transparency,
    generate_icon_library_with_options, get_item_image, import_image, import_image_specs,
    import_image_static, plan_item_image,
};
use modtool_gui::native::{CONTROL_ID_BASE, CreateOptions, NativeForm, UiEvent, inspect};
use modtool_gui::popups::{ProgressKind, ProgressOverlay};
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

fn class_counts(form: &modtool_gui::native::NativeForm) -> (BTreeMap<String, usize>, usize) {
    let children = inspect::children(form.hwnd);
    let mut by_class: BTreeMap<String, usize> = BTreeMap::new();
    for child in &children {
        *by_class.entry(child.class.clone()).or_default() += 1;
    }
    (by_class, children.len())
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

    // Enter and Esc do nothing in the original.
    let key_dest = temp.path().join("key.png");
    let mut dialog = ImportImageDialog::open(
        std::ptr::null_mut(),
        Lang::English,
        &res,
        &ImportImageOptions::editor(&source, &key_dest),
    )
    .unwrap();
    let window = dialog.form.hwnd as isize;
    for vk in [VK_RETURN, VK_ESCAPE] {
        let ctrl = false;
        assert!(!dialog.handle_event(UiEvent::Key { vk, ctrl, window }));
    }
    assert!(!dialog.done && !key_dest.exists());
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

// ===========================================================================
// Icon chooser (CREATEICONCHOOSERGUI / ICONCHOOSERLOOP / ICUPDATEARR)
// ===========================================================================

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
        res.res_file("back_empty.bmp"),
        None,
        "temp resources have no res/ folder"
    );

    // GENICONLIB with German category names from the translation file.
    let generate = |lang, folder: &Path| {
        let options = GenIconOptions::default();
        generate_icon_library_with_options(lang, &res, &library, folder, options)
            .map(|outcome| outcome.report)
    };
    let destination = temp.path().join("out_icons");
    let report = generate(Lang::German, &destination).expect("GENICONLIB runs");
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
    let report_en = generate(Lang::English, &destination_en).expect("GENICONLIB runs (en)");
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
    label_main: String,
    label_sub: String,
    hwnd: isize,
    window_exists: bool,
    visible: bool,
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
            label_main: overlay.form.text("$PROGMAINTEXT"),
            label_sub: overlay.form.text("$PROGSUBTEXT"),
            hwnd: hwnd as isize,
            window_exists: unsafe { IsWindow(hwnd) != 0 },
            visible: overlay.form.is_visible(),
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
        ]
    );
    // _PROGRESSON(GT("Creating icon library..."), "in .\Icons", -1, -1,
    // $PARENT) (43152): F38 460x87, topmost, owned by the parent, parent
    // disabled while open; no bar painted yet.
    let opened = &recorded[0];
    assert_eq!(opened.kind, ProgressKind::Main);
    assert_eq!(opened.percent, 0);
    assert_eq!(opened.label_main, "Creating icon library...");
    assert_eq!(opened.label_sub, r"in .\Icons");
    assert!(opened.window_exists && opened.visible);
    assert!(!opened.parent_enabled);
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
        assert_eq!(record.label_main, "Creating icon library...");
        assert_eq!(record.label_sub, r"in .\Icons");
        assert!(record.window_exists && record.visible);
        assert!(!record.parent_enabled);
        assert_eq!(record.hwnd, opened.hwnd);
        assert!(record.owned_by_parent);
    }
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
            vec![GenIconStage::Opened],
            "{recorded:?}"
        );
        let opened = &recorded[0];
        assert!(opened.window_exists && opened.visible && !opened.parent_enabled);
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
        ]
    );
    assert_eq!(recorded[0].label_main, expected_main);
    assert_eq!(recorded[0].label_sub, r"in .\Icons");
    assert_eq!(recorded[1].percent, 0);
    assert_eq!(recorded[2].percent, 100);
    let de_hwnd = recorded[0].hwnd as HWND;
    drop(recorded);
    assert_eq!(unsafe { IsWindow(de_hwnd) }, 0);
    assert!(owned_native_windows(parent.hwnd).is_empty());
    assert_ne!(unsafe { IsWindowEnabled(parent.hwnd) }, 0);
}
