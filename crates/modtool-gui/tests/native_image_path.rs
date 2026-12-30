//! Real Win32 tests for the path/DDS/RGBA image API in `native.rs`:
//! `NativeForm::set_image_path` (PNG/BMP/DDS), `set_image_rgba` /
//! `set_image_rgba_on` (alpha flattening), `set_image` legacy path, HBITMAP
//! replacement/free tracking (`inspect::dynamic_image_count`) and cleanup on
//! form drop. Temp fixtures only; no on-screen position assumptions.

#![allow(clippy::field_reassign_with_default)]

use std::fs;
use std::path::Path;

use image::{ImageFormat, Rgba, RgbaImage};
use modtool_gui::form::{Condition, ControlSpec, FontSpec, Kind, Lang, Rect, WindowSpec};
use modtool_gui::native::{CreateOptions, NativeForm, inspect};
use modtool_gui::resources::Resources;
use tempfile::tempdir;
use windows_sys::Win32::Graphics::Gdi::{BITMAP, GetObjectW, HGDIOBJ};
use windows_sys::Win32::UI::WindowsAndMessaging::{BM_GETIMAGE, STM_GETIMAGE, SendMessageW};

const TEST_WINDOW: WindowSpec = WindowSpec {
    title: "Native Image Path Test",
    width: 360,
    height: 220,
    style: 0x8000_0000, // WS_POPUP
    exstyle: 0,
    color_key: 0,
    background: 0x00DA_CFA7,
    function: "TEST_NATIVE_IMAGE_PATH",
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
    image: &'static str,
) -> ControlSpec {
    ControlSpec {
        instance,
        line: 1,
        function: "TEST_NATIVE_IMAGE_PATH",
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
        image,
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
    let form = NativeForm::create(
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
    .expect("test form is created");
    form.show();
    form
}

fn default_controls() -> Vec<ControlSpec> {
    vec![
        control(
            "T-I0001",
            Kind::Pic,
            "$PIC",
            -1,
            Rect::new(8, 8, 48, 48),
            "",
        ),
        control(
            "T-I0002",
            Kind::Button,
            "$BTN",
            0x80, // BS_BITMAP
            Rect::new(64, 8, 48, 48),
            "",
        ),
        control(
            "T-I0003",
            Kind::Edit,
            "$EDIT",
            -1,
            Rect::new(8, 64, 160, 24),
            "",
        ),
    ]
}

fn write_png(path: &Path, image: &RgbaImage) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    image
        .save_with_format(path, ImageFormat::Png)
        .expect("write PNG fixture");
}

fn write_bmp(path: &Path, image: &RgbaImage) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    image
        .save_with_format(path, ImageFormat::Bmp)
        .expect("write BMP fixture");
}

fn bitmap_valid(handle: isize) -> bool {
    if handle == 0 {
        return false;
    }
    let mut bitmap: BITMAP = unsafe { std::mem::zeroed() };
    let got = unsafe {
        GetObjectW(
            handle as HGDIOBJ,
            std::mem::size_of::<BITMAP>() as i32,
            &mut bitmap as *mut BITMAP as *mut core::ffi::c_void,
        )
    };
    got > 0 && bitmap.bmWidth > 0 && bitmap.bmHeight != 0
}

fn control_image(form: &NativeForm, var: &str) -> isize {
    let hwnd = form.hwnd_by_var(var).expect("control hwnd");
    let spec = form
        .specs
        .iter()
        .find(|spec| spec.var == var)
        .expect("control spec");
    let message = if spec.kind == Kind::Pic {
        STM_GETIMAGE
    } else {
        BM_GETIMAGE
    };
    unsafe { SendMessageW(hwnd, message, 0, 0) }
}

#[test]
fn set_image_path_png_bmp_dds_rgba_and_validation() {
    let baseline = inspect::dynamic_image_count();
    let form = create_form(default_controls());
    assert_eq!(inspect::dynamic_image_count(), baseline);
    assert_eq!(form.image_bitmap_handle("$PIC"), None);
    assert_eq!(form.image_bitmap_handle("$BTN"), None);
    assert_eq!(form.image_bitmap_handle("$EDIT"), None);
    assert_eq!(form.image_pixel("$PIC", 0, 0), None);

    // Verify the controls really have the expected Win32 styles.
    let btn_hwnd = form.hwnd_by_var("$BTN").unwrap();
    let btn_style = unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(
            btn_hwnd,
            windows_sys::Win32::UI::WindowsAndMessaging::GWL_STYLE,
        ) as u32
    };
    assert_eq!(btn_style & 0x80, 0x80, "BS_BITMAP button");
    let pic_hwnd = form.hwnd_by_var("$PIC").unwrap();
    assert_eq!(unsafe { SendMessageW(pic_hwnd, STM_GETIMAGE, 0, 0) }, 0);

    let temp = tempdir().unwrap();
    let png_path = temp.path().join("icons/icon_a.png");
    let mut png = RgbaImage::new(2, 2);
    png.put_pixel(0, 0, Rgba([255, 0, 0, 255]));
    png.put_pixel(1, 0, Rgba([0, 255, 0, 255]));
    png.put_pixel(0, 1, Rgba([0, 0, 255, 255]));
    png.put_pixel(1, 1, Rgba([250, 240, 230, 255]));
    write_png(&png_path, &png);

    let bmp_path = temp.path().join("icon_b.bmp");
    let mut bmp = RgbaImage::new(2, 1);
    bmp.put_pixel(0, 0, Rgba([10, 20, 30, 255]));
    bmp.put_pixel(1, 0, Rgba([200, 100, 50, 255]));
    write_bmp(&bmp_path, &bmp);

    // --- set_image_path: PNG on a Kind::Pic (`STM_SETIMAGE`) ---
    assert!(form.set_image_path("$PIC", &png_path));
    let pic_handle = form.image_bitmap_handle("$PIC").expect("pic handle");
    assert_ne!(pic_handle, 0);
    assert_eq!(control_image(&form, "$PIC"), pic_handle);
    assert_eq!(inspect::dynamic_image_count(), baseline + 1);
    // Top-down DIB order matches the PNG rows; image_pixel returns RGBA.
    assert_eq!(form.image_pixel("$PIC", 0, 0), Some([255, 0, 0, 255]));
    assert_eq!(form.image_pixel("$PIC", 1, 0), Some([0, 255, 0, 255]));
    assert_eq!(form.image_pixel("$PIC", 0, 1), Some([0, 0, 255, 255]));
    assert_eq!(form.image_pixel("$PIC", 1, 1), Some([250, 240, 230, 255]));
    assert_eq!(form.image_pixel("$PIC", 2, 0), None);
    assert_eq!(form.image_pixel("$PIC", 0, 2), None);

    // --- set_image_path: BMP on a Kind::Button (`BM_SETIMAGE`) ---
    assert!(form.set_image_path("$BTN", &bmp_path));
    let btn_handle = form.image_bitmap_handle("$BTN").expect("button handle");
    assert_ne!(btn_handle, 0);
    assert_eq!(control_image(&form, "$BTN"), btn_handle);
    assert_eq!(inspect::dynamic_image_count(), baseline + 2);
    assert_eq!(form.image_pixel("$BTN", 0, 0), Some([10, 20, 30, 255]));
    assert_eq!(form.image_pixel("$BTN", 1, 0), Some([200, 100, 50, 255]));

    // --- Replacing a dynamic bitmap changes the handle and frees the old one ---
    let png2_path = temp.path().join("icon_c.png");
    let png2 = RgbaImage::from_pixel(1, 1, Rgba([1, 2, 3, 255]));
    write_png(&png2_path, &png2);
    assert!(form.set_image_path("$PIC", &png2_path));
    let replaced_handle = form.image_bitmap_handle("$PIC").expect("new pic handle");
    assert_ne!(replaced_handle, pic_handle);
    assert!(!bitmap_valid(pic_handle), "old dynamic bitmap deleted");
    assert!(bitmap_valid(replaced_handle));
    assert_eq!(
        inspect::dynamic_image_count(),
        baseline + 2,
        "replacement keeps one dynamic bitmap per control"
    );
    assert_eq!(form.image_pixel("$PIC", 0, 0), Some([1, 2, 3, 255]));

    // --- DDS through icon_ui::decode_image ---
    let shipped_dds = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../ModTool_5.5/ModTool/EditorFiles/ResearchFeature/data/modgraphics/icons/icon_chocolate_0.dds");
    assert!(shipped_dds.is_file(), "shipped DDS fixture exists");
    let dds_path = temp.path().join("icon_d.dds");
    fs::copy(&shipped_dds, &dds_path).unwrap();
    assert!(form.set_image_path("$BTN", &dds_path));
    let dds_handle = form.image_bitmap_handle("$BTN").expect("DDS button handle");
    assert_ne!(dds_handle, btn_handle);
    assert!(!bitmap_valid(btn_handle));
    assert!(bitmap_valid(dds_handle));
    assert_eq!(inspect::dynamic_image_count(), baseline + 2);
    assert!(form.image_pixel("$BTN", 0, 0).is_some());

    // --- set_image_rgba_on: flatten straight alpha onto background ---
    let mut alpha = RgbaImage::new(2, 1);
    alpha.put_pixel(0, 0, Rgba([200, 100, 50, 128]));
    alpha.put_pixel(1, 0, Rgba([0, 0, 0, 0]));
    assert!(form.set_image_rgba_on("$PIC", &alpha, Some([10, 20, 30])));
    let flat_handle = form.image_bitmap_handle("$PIC").expect("flattened handle");
    assert_ne!(flat_handle, replaced_handle);
    assert!(!bitmap_valid(replaced_handle));
    // (200*128 + 10*127 + 127)/255 = 105; (100*128+20*127+127)/255 = 60;
    // (50*128+30*127+127)/255 = 40; alpha becomes 255.
    assert_eq!(form.image_pixel("$PIC", 0, 0), Some([105, 60, 40, 255]));
    assert_eq!(form.image_pixel("$PIC", 1, 0), Some([10, 20, 30, 255]));
    assert_eq!(inspect::dynamic_image_count(), baseline + 2);

    // set_image_rgba (None background) keeps raw BGRA/alpha channels.
    let mut raw = RgbaImage::new(1, 2);
    raw.put_pixel(0, 0, Rgba([1, 2, 3, 128]));
    raw.put_pixel(0, 1, Rgba([9, 8, 7, 0]));
    assert!(form.set_image_rgba("$PIC", &raw));
    assert_eq!(form.image_pixel("$PIC", 0, 0), Some([1, 2, 3, 128]));
    assert_eq!(form.image_pixel("$PIC", 0, 1), Some([9, 8, 7, 0]));
    let raw_handle = form.image_bitmap_handle("$PIC").expect("raw handle");
    assert!(bitmap_valid(raw_handle));
    assert_eq!(inspect::dynamic_image_count(), baseline + 2);

    // --- Failures leave the current image untouched ---
    let missing = temp.path().join("does-not-exist.png");
    assert!(!form.set_image_path("$PIC", &missing));
    assert_eq!(form.image_bitmap_handle("$PIC"), Some(raw_handle));
    let bad = temp.path().join("not_an_image.png");
    fs::write(&bad, b"this is not an image").unwrap();
    assert!(!form.set_image_path("$PIC", &bad));
    assert_eq!(form.image_bitmap_handle("$PIC"), Some(raw_handle));
    assert!(!form.set_image_path("$UNKNOWN", &png_path));
    assert!(!form.set_image_path("$EDIT", &png_path));
    assert!(!form.set_image_rgba("$EDIT", &png));
    assert!(!form.set_image_rgba_on("$EDIT", &png, Some([0, 0, 0])));
    assert_eq!(form.image_bitmap_handle("$EDIT"), None);
    // Invalid dimensions (0 and > 8192) are rejected before creating a bitmap.
    assert!(!form.set_image_rgba("$PIC", &RgbaImage::new(0, 0)));
    assert!(!form.set_image_rgba("$PIC", &RgbaImage::new(0, 4)));
    assert!(!form.set_image_rgba("$PIC", &RgbaImage::new(4, 0)));
    let huge = RgbaImage::new(8193, 1);
    assert!(!form.set_image_rgba_on("$PIC", &huge, Some([0, 0, 0])));
    assert!(!form.set_image_rgba("$BTN", &RgbaImage::new(1, 8193)));
    assert_eq!(form.image_bitmap_handle("$PIC"), Some(raw_handle));
    assert_eq!(form.image_bitmap_handle("$BTN"), Some(dds_handle));
    assert_eq!(inspect::dynamic_image_count(), baseline + 2);

    drop(form);
    assert!(!bitmap_valid(raw_handle));
    assert!(!bitmap_valid(dds_handle));
    assert_eq!(inspect::dynamic_image_count(), baseline);
}

#[test]
fn dynamic_bitmap_tracking_legacy_set_image_and_drop_cleanup() {
    let baseline = inspect::dynamic_image_count();
    let resources = resources();
    let mut controls = default_controls();
    // Static spec bitmap loaded by load_image_cached (not tracked as dynamic).
    controls.push(control(
        "T-I0004",
        Kind::Pic,
        "$STATIC",
        -1,
        Rect::new(64, 64, 48, 48),
        "back_common.bmp",
    ));
    let form = create_form(controls);
    assert_eq!(inspect::dynamic_image_count(), baseline);
    let static_handle = form
        .image_bitmap_handle("$STATIC")
        .expect("static spec bitmap");
    assert!(bitmap_valid(static_handle));
    assert!(form.image_pixel("$STATIC", 0, 0).is_some());

    // Legacy set_image creates/tracks a dynamic bitmap that replaces the
    // static one: the static HBITMAP is not deleted (no double free) and the
    // dynamic count grows by one.
    form.set_image("$STATIC", &resources, "back_rare.bmp");
    let dynamic_handle = form
        .image_bitmap_handle("$STATIC")
        .expect("dynamic backdrop");
    assert_ne!(dynamic_handle, static_handle);
    assert!(bitmap_valid(static_handle), "static bitmap untouched");
    assert!(bitmap_valid(dynamic_handle));
    assert_eq!(inspect::dynamic_image_count(), baseline + 1);
    assert_eq!(
        control_image(&form, "$STATIC"),
        dynamic_handle,
        "STM_SETIMAGE installed the dynamic handle"
    );

    // Replacing the dynamic bitmap frees it and swaps the handle; the static
    // bitmap is still untouched.
    form.set_image("$STATIC", &resources, "back_common.bmp");
    let dynamic_handle2 = form
        .image_bitmap_handle("$STATIC")
        .expect("second dynamic backdrop");
    assert_ne!(dynamic_handle2, dynamic_handle);
    assert!(!bitmap_valid(dynamic_handle), "first dynamic bitmap freed");
    assert!(bitmap_valid(dynamic_handle2));
    assert!(bitmap_valid(static_handle));
    assert_eq!(inspect::dynamic_image_count(), baseline + 1);

    // Missing res file leaves the current image in place.
    form.set_image("$STATIC", &resources, "no_such_backdrop.bmp");
    assert_eq!(form.image_bitmap_handle("$STATIC"), Some(dynamic_handle2));
    assert_eq!(inspect::dynamic_image_count(), baseline + 1);

    // Dynamic bitmaps on other controls are independently tracked.
    let png_path =
        std::env::temp_dir().join(format!("modtool-native-image-{}.png", std::process::id()));
    let png = RgbaImage::from_pixel(2, 2, Rgba([7, 8, 9, 255]));
    write_png(&png_path, &png);
    assert!(form.set_image_path("$PIC", &png_path));
    assert!(form.set_image_rgba("$BTN", &png));
    let _ = fs::remove_file(&png_path);
    let pic_handle = form.image_bitmap_handle("$PIC").unwrap();
    let btn_handle = form.image_bitmap_handle("$BTN").unwrap();
    assert_eq!(inspect::dynamic_image_count(), baseline + 3);

    drop(form);
    assert!(!bitmap_valid(dynamic_handle2));
    assert!(!bitmap_valid(pic_handle));
    assert!(!bitmap_valid(btn_handle));
    assert_eq!(
        inspect::dynamic_image_count(),
        baseline,
        "all dynamic bitmaps freed on drop"
    );
    // Static spec bitmaps were never owned by the dynamic map and are never
    // double-freed by it (existing load_image_cached behaviour is unchanged).
    assert!(bitmap_valid(static_handle));
    let _ = resources;
}
