//! The icon editor, the change of a picture and the icon library.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use image::{Rgba, RgbaImage};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GWL_STYLE, GetWindowLongPtrW, GetWindowRect, SendMessageW,
};

use modtool_features::icons::IconLibrary;
use modtool_gui::program::resources::Resources;
use modtool_gui::tables;
use modtool_gui::ui::form::Lang;
use modtool_gui::ui::native::{CONTROL_ID_BASE, CreateOptions, NativeForm, UiEvent, inspect};
use modtool_gui::windows::icon_ui::{
    IconEditor, create_icon_library, icon_destination, import_picture,
};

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

fn relative_rect(form: &modtool_gui::ui::native::NativeForm, var: &str) -> (i32, i32, i32, i32) {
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
    form: &modtool_gui::ui::native::NativeForm,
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

fn open(lang: Lang, source: &Path, destination: &Path) -> Result<IconEditor, String> {
    IconEditor::open(
        std::ptr::null_mut(),
        lang,
        &resources(),
        source,
        destination,
    )
}

fn type_number(dialog: &mut IconEditor, var: &str, text: &str) {
    dialog.form.set_text(var, text);
    let id = dialog.form.control_id_for_var(var).unwrap();
    let window = dialog.form.hwnd as isize;
    dialog.handle_event(UiEvent::Command {
        window,
        id,
        code: EN_CHANGE,
    });
}

fn click(dialog: &mut IconEditor, var: &str) -> bool {
    let id = dialog.form.control_id_for_var(var).expect("control exists");
    let window = dialog.form.hwnd as isize;
    dialog.handle_event(UiEvent::Command {
        window,
        id,
        code: 0,
    })
}

fn class_counts(form: &modtool_gui::ui::native::NativeForm) -> (BTreeMap<String, usize>, usize) {
    let children = inspect::children(form.hwnd);
    let mut by_class: BTreeMap<String, usize> = BTreeMap::new();
    for child in &children {
        *by_class.entry(child.class.clone()).or_default() += 1;
    }
    (by_class, children.len())
}

#[test]
fn f06_inventory_and_real_controls() {
    let extra = tables::form("F06").expect("F06 inventory");
    assert_eq!(extra.function, "IMPORTIMAGE");
    assert_eq!(extra.controls.len(), 22);
    assert_eq!(extra.window.width, 732);
    assert_eq!(extra.window.height, 520);
    assert_eq!(extra.window.style, 0x8000_0000);
    assert_eq!(extra.window.exstyle, 0);
    assert_eq!(extra.window.color_key, 0);
    assert_eq!(extra.window.source_line, 43442);

    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("source.png");
    write_png(&source, &red_blue_source(128, 128));
    let dest = temp.path().join("dest.png");
    let dialog = open(Lang::English, &source, &dest).expect("F06 dialog opens");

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
    assert_eq!(window_size(dialog.form.hwnd), (732, 520));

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
    assert_eq!(dialog.image.dimensions(), (128, 128));
    assert_eq!(dialog.image.get_pixel(10, 10).0, [255, 0, 0, 255]);
    assert_eq!(dialog.image.get_pixel(100, 100).0, [0, 0, 255, 255]);
    assert_eq!(dialog.preview.get_pixel(10, 10).0, [255, 0, 0, 255]);

    // German translation (trans_ger.xml via translate table).
    let german = open(Lang::German, &source, &dest).expect("F06 dialog opens (de)");
    assert_eq!(german.form.text("$RIRESTORE"), "Wiederherstellen");
    assert_eq!(german.form.text("$RICLEAR"), "Löschen");
    assert_eq!(german.form.text("$BTICLOSE"), "Abbruch");
    assert_eq!(german.form.text("$BTISAVE"), "Speichern");
    assert_eq!(german.form.text("$TITLE"), "Simple Icon Editor");
}

#[test]
fn a_picture_becomes_an_icon() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("pic.jpeg.png");
    write_png(&source, &red_blue_source(200, 100));
    let icon = icon_destination(temp.path(), &source);
    let folder = temp.path().join("data/modgraphics/icons");
    assert_eq!(icon, folder.join("pic.jpeg.png"));
    import_picture(&source, &icon).unwrap();
    let written = read_png(&icon);
    assert_eq!(written.dimensions(), (128, 128));
    let (left, right) = (written.get_pixel(10, 64).0, written.get_pixel(118, 64).0);
    assert!(left[0] > 200 && left[2] < 40, "left is red: {left:?}");
    assert!(right[2] > 200 && right[0] < 40, "right is blue: {right:?}");

    assert!(import_picture(&temp.path().join("missing.png"), &icon).is_err());
    let broken = temp.path().join("broken.png");
    fs::write(&broken, b"not an image").unwrap();
    assert!(import_picture(&broken, &icon).is_err());

    let dds = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../ModTool_5.5/ModTool/EditorFiles/ResearchFeature/data/modgraphics/icons/icon_chocolate_0.dds");
    let icon = icon_destination(temp.path(), &dds);
    import_picture(&dds, &icon).unwrap();
    assert_eq!(read_png(&icon).dimensions(), (128, 128));
}

#[test]
fn import_image_editor_pick_key_paint_save_cancel() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("source.png");
    write_png(&source, &red_blue_source(128, 128));
    let bg_pixel = {
        // Read the expected background pixel from a probe dialog.
        let probe_dest = temp.path().join("probe.png");
        let probe = open(Lang::English, &source, &probe_dest).unwrap();
        probe.background.get_pixel(10, 10).0
    };

    let dest = temp.path().join("edited.png");
    let mut dialog = open(Lang::English, &source, &dest).unwrap();
    assert!(!dialog.solid_background);
    assert!(!dialog.restore_mode);
    assert_eq!(dialog.tolerance, 8);
    assert_eq!(dialog.pen_size, 4);

    // Left click on red: color picked, tolerance 8 range, preview keyed.
    dialog.pick_color(10, 10, false);
    assert_eq!(dialog.color, [255, 0, 0]);
    assert_eq!(
        (dialog.min_color, dialog.max_color),
        ([247, 0, 0], [255, 8, 8])
    );
    assert_eq!(
        dialog.preview.get_pixel(10, 10).0,
        bg_pixel,
        "keyed red shows background"
    );
    assert_eq!(dialog.preview.get_pixel(100, 100).0, [0, 0, 255, 255]);
    assert_eq!(dialog.image.get_pixel(10, 10).0, [255, 0, 0, 255]);

    // Tolerance 0: exact color key.
    type_number(&mut dialog, "$BTCHOOSETRANPARENT", "0");
    assert_eq!(
        (dialog.min_color, dialog.max_color),
        ([255, 0, 0], [255, 0, 0])
    );
    assert_eq!(dialog.preview.get_pixel(10, 10).0, bg_pixel);

    // Solid background -> keyed red shows magenta.
    dialog.form.set_checked("$CBIUSEMAGENTA", true);
    click(&mut dialog, "$CBIUSEMAGENTA");
    assert!(dialog.solid_background);
    assert_eq!(dialog.preview.get_pixel(10, 10).0, [255, 0, 255, 255]);
    assert_eq!(dialog.preview.get_pixel(100, 100).0, [0, 0, 255, 255]);

    // Delete brush paints the picked color; the preview keys it to magenta.
    dialog.paint(100, 100);
    assert_eq!(dialog.image.get_pixel(100, 100).0, [255, 0, 0, 255]);
    assert_eq!(dialog.preview.get_pixel(100, 100).0, [255, 0, 255, 255]);
    assert_eq!(dialog.preview.get_pixel(70, 100).0, [0, 0, 255, 255]);

    // Restore radio copies the original pixels back.
    click(&mut dialog, "$RIRESTORE");
    assert!(dialog.form.is_checked("$RIRESTORE"));
    assert!(!dialog.form.is_checked("$RICLEAR"));
    dialog.paint(100, 100);
    assert_eq!(dialog.image.get_pixel(100, 100).0, [0, 0, 255, 255]);
    assert_eq!(dialog.preview.get_pixel(100, 100).0, [0, 0, 255, 255]);

    // Radio click event toggles the mode.
    let hwnd = dialog.form.hwnd as isize;
    let clear_id = dialog.form.control_id_for_var("$RICLEAR").unwrap();
    assert!(!dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: clear_id,
        code: 0,
    }));
    assert!(!dialog.restore_mode);
    assert!(dialog.form.is_checked("$RICLEAR"));
    assert!(!dialog.form.is_checked("$RIRESTORE"));

    // Delete over blue again, then Save.
    dialog.paint(100, 100);
    assert_eq!(dialog.image.get_pixel(100, 100).0, [255, 0, 0, 255]);
    assert!(click(&mut dialog, "$BTISAVE"));
    assert!(dialog.written);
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
    let mut cancel = open(Lang::English, &source, &cancel_dest).unwrap();
    cancel.pick_color(10, 10, false);
    cancel.paint(100, 100);
    assert!(click(&mut cancel, "$BTICLOSE"));
    assert!(cancel.written);
    let saved = read_png(&cancel_dest);
    assert_eq!(saved.get_pixel(10, 10).0, [255, 0, 0, 255]);
    assert_eq!(saved.get_pixel(100, 100).0, [0, 0, 255, 255]);

    let close_dest = temp.path().join("closed.png");
    let mut closed = open(Lang::English, &source, &close_dest).unwrap();
    let window = closed.form.hwnd as isize;
    assert!(closed.handle_event(UiEvent::Close { window }));
    assert!(!closed.written);
    assert!(!close_dest.exists());

    // Enter and Esc do nothing in the original.
    let key_dest = temp.path().join("key.png");
    let mut dialog = open(Lang::English, &source, &key_dest).unwrap();
    let window = dialog.form.hwnd as isize;
    for vk in [VK_RETURN, VK_ESCAPE] {
        let ctrl = false;
        assert!(!dialog.handle_event(UiEvent::Key { vk, ctrl, window }));
    }
    assert!(!dialog.written && !key_dest.exists());
}

#[test]
fn import_image_editor_shift_adds_colors_and_input_events() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("source.png");
    write_png(&source, &red_blue_source(128, 128));

    // Shift while picking bakes the previous key range permanently.
    let dest = temp.path().join("shift.png");
    let mut dialog = open(Lang::English, &source, &dest).unwrap();
    dialog.pick_color(10, 10, false);
    type_number(&mut dialog, "$BTCHOOSETRANPARENT", "0");
    assert_eq!(dialog.image.get_pixel(10, 10).0, [255, 0, 0, 255]);
    dialog.pick_color(100, 10, true);
    assert_eq!(dialog.color, [0, 0, 255]);
    assert_eq!(
        dialog.image.get_pixel(10, 10).0,
        [0, 0, 0, 0],
        "shift baked the red range"
    );
    assert_eq!(
        dialog.image.get_pixel(100, 10).0,
        [0, 0, 0, 0],
        "shift baked the blue range too"
    );
    dialog.preview.put_pixel(5, 5, Rgba([0, 255, 0, 255]));
    dialog.pick_color(5, 5, false);
    assert_eq!(
        (dialog.min_color, dialog.max_color),
        ([0, 255, 0], [0, 255, 0])
    );

    // Input EN_CHANGE events: the tolerance stays in 0..255 (43524); a pen
    // has no limit, and a field can be empty while a number is typed.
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
    assert_eq!(dialog.tolerance, 255);
    assert_eq!(dialog.form.text("$BTCHOOSETRANPARENT"), "255");

    dialog.form.set_text("$BTCHOOSETRANPARENT", "-5");
    dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: tol_id,
        code: EN_CHANGE,
    });
    assert_eq!(dialog.tolerance, 0);
    assert_eq!(dialog.form.text("$BTCHOOSETRANPARENT"), "0");

    for (text, pen, tolerance) in [("471", 471, 255), ("", 0, 0)] {
        type_number(&mut dialog, "$BTCHOOSEPENSIZE", text);
        type_number(&mut dialog, "$BTCHOOSETRANPARENT", text);
        assert_eq!((dialog.pen_size, dialog.tolerance), (pen, tolerance));
        assert_eq!(dialog.form.text("$BTCHOOSEPENSIZE"), text);
    }
    assert_eq!(dialog.form.text("$BTCHOOSETRANPARENT"), "");

    // UpDown notifications read the buddy fields (instances F06-I0017 / I0020).
    let form_extra = tables::form("F06").unwrap();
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
    assert_eq!(dialog.tolerance, 12);
    dialog.form.set_text("$BTCHOOSEPENSIZE", "6");
    let pen_updown_id = CONTROL_ID_BASE + instance_index("F06-I0017") as u32;
    dialog.handle_event(UiEvent::Notify {
        window: hwnd,
        id: pen_updown_id,
        code: (-722i32) as u32,
    });
    assert_eq!(dialog.pen_size, 6);

    // Checkbox click event reads the real BM_GETCHECK state.
    dialog.form.set_checked("$CBIUSEMAGENTA", true);
    let cb_id = dialog.form.control_id_for_var("$CBIUSEMAGENTA").unwrap();
    dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: cb_id,
        code: 0,
    });
    assert!(dialog.solid_background);

    // Delete brush with pen 6 fills the cross shape.
    dialog.preview.put_pixel(5, 5, Rgba([10, 20, 30, 255]));
    dialog.pick_color(5, 5, false);
    dialog.paint(64, 64);
    assert_eq!(dialog.image.get_pixel(64, 64).0, [10, 20, 30, 255]);
    assert_eq!(dialog.image.get_pixel(61, 64).0, [10, 20, 30, 255]);
    assert_eq!(dialog.image.get_pixel(64, 61).0, [10, 20, 30, 255]);
}

/// Deleted pixels stay transparent when another colour is chosen.
#[test]
fn a_finished_stroke_stays_transparent() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("source.png");
    write_png(&source, &red_blue_source(128, 128));
    let icon = temp.path().join("icon.png");
    let mut dialog = open(Lang::English, &source, &icon).unwrap();
    dialog.pick_color(10, 10, false);
    dialog.paint(100, 100);
    dialog.end_stroke();
    dialog.preview.put_pixel(5, 5, Rgba([0, 255, 0, 255]));
    dialog.pick_color(5, 5, false);
    assert!(click(&mut dialog, "$BTISAVE"));
    let saved = read_png(&icon);
    assert_eq!(saved.get_pixel(100, 100).0, [0, 0, 0, 0]);
    assert_eq!(saved.get_pixel(60, 100).0, [0, 0, 0, 0]);
    assert_eq!(saved.get_pixel(80, 60).0, [0, 0, 255, 255]);
}

#[test]
fn import_image_unwritable_destination_keeps_dialog_open() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("source.png");
    write_png(&source, &red_blue_source(128, 128));
    // Destination is an existing directory -> write_png fails.
    let dest = temp.path().join("blocked");
    fs::create_dir_all(&dest).unwrap();
    let mut dialog = open(Lang::English, &source, &dest).unwrap();
    assert!(
        !click(&mut dialog, "$BTISAVE"),
        "failed save does not finish the dialog"
    );
    assert!(!dialog.written);
    let error = dialog.error.take().expect("error recorded");
    assert!(
        error.contains("cannot write") || error.contains("blocked"),
        "{error}"
    );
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
    let parent = dummy_parent(&res);
    let generate =
        |lang, folder: &Path| create_icon_library(parent.hwnd, lang, &res, &library, folder);
    let destination = temp.path().join("out_icons");
    let report = generate(Lang::German, &destination).expect("GENICONLIB runs");
    assert_eq!(report.written.len(), 3, "{:?}", report.failed);
    assert!(report.failed.is_empty());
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
    assert_eq!(report_en.written.len(), 3);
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

    // The progress window is gone, also after an error.
    fs::write(temp.path().join("blocked"), b"a file").unwrap();
    assert!(generate(Lang::English, &temp.path().join("blocked")).is_err());
    assert_ne!(unsafe { IsWindowEnabled(parent.hwnd) }, 0);
}

fn dummy_parent(res: &Resources) -> NativeForm {
    let window = modtool_gui::ui::form::WindowSpec {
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
