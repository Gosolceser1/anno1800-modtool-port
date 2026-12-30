//! Pictures on picture controls and buttons.

use std::fs;
use std::path::Path;

use image::{Rgba, RgbaImage};
use modtool_gui::program::resources::Resources;
use modtool_gui::ui::form::{Condition, ControlSpec, FontSpec, Kind, Lang, Rect, WindowSpec};
use modtool_gui::ui::native::{CreateOptions, NativeForm, inspect};
use tempfile::tempdir;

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

fn save(path: &Path, rows: &[&[[u8; 4]]]) {
    let mut image = RgbaImage::new(rows[0].len() as u32, rows.len() as u32);
    for (x, y, pixel) in image.enumerate_pixels_mut() {
        *pixel = Rgba(rows[y as usize][x as usize]);
    }
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    image.save(path).unwrap();
}

fn alive(bitmap: isize) -> bool {
    inspect::bitmap_dimensions(bitmap).is_some()
}

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const CREAM: [u8; 4] = [250, 240, 230, 255];

#[test]
fn files_are_shown_the_right_way_up() {
    let form = create_form(default_controls());
    let bitmap = |var| form.image_bitmap_handle(var).unwrap();
    assert_eq!(form.image_bitmap_handle("$PIC"), None);

    let folder = tempdir().unwrap();
    let png = folder.path().join("icons/a.png");
    save(&png, &[&[RED, GREEN], &[BLUE, CREAM]]);
    // A picture control stretches its picture.
    assert!(form.set_image_path("$PIC", &png));
    let first = bitmap("$PIC");
    assert_eq!(inspect::bitmap_dimensions(first), Some((48, 48)));
    for (x, y, colour) in [(0, 0, RED), (47, 0, GREEN), (0, 47, BLUE), (47, 47, CREAM)] {
        // Windows rounds the colours when it stretches a picture.
        let shown = form.image_pixel("$PIC", x, y).unwrap();
        let near = shown
            .iter()
            .zip(colour)
            .all(|(shown, right)| shown.abs_diff(right) <= 3);
        assert!(near, "{x},{y}: {shown:?}");
    }
    assert_eq!(form.image_pixel("$PIC", 48, 0), None);

    // A button does not.
    let bmp = folder.path().join("b.bmp");
    save(&bmp, &[&[[10, 20, 30, 255], [200, 100, 50, 255]]]);
    assert!(form.set_image_path("$BTN", &bmp));
    assert_eq!(inspect::bitmap_dimensions(bitmap("$BTN")), Some((2, 1)));
    assert_eq!(form.image_pixel("$BTN", 1, 0), Some([200, 100, 50, 255]));

    let dds = Path::new(env!("CARGO_MANIFEST_DIR")).join(
        "../../ModTool_5.5/ModTool/EditorFiles/ResearchFeature/data/modgraphics/icons/icon_chocolate_0.dds",
    );
    assert!(form.set_image_path("$BTN", &dds));
    assert!(inspect::bitmap_dimensions(bitmap("$BTN")).unwrap().0 > 2);

    // Windows multiplies the colours with the transparency.
    let half = RgbaImage::from_pixel(48, 48, Rgba([200, 100, 50, 128]));
    assert!(form.set_image_rgba("$PIC", &half));
    assert!(!alive(first), "the replaced picture is freed");
    let [r, g, b, a] = form.image_pixel("$PIC", 20, 20).unwrap();
    assert_eq!(a, 128);
    for (channel, expected) in [(r, 100), (g, 50), (b, 25)] {
        assert!(channel.abs_diff(expected) <= 1, "{r} {g} {b}");
    }

    let shown = [bitmap("$PIC"), bitmap("$BTN")];
    let broken = folder.path().join("broken.png");
    fs::write(&broken, "no picture").unwrap();
    assert!(!form.set_image_path("$PIC", &broken));
    assert!(!form.set_image_path("$PIC", &folder.path().join("missing.png")));
    assert!(!form.set_image_path("$UNKNOWN", &png));
    assert!(!form.set_image_path("$EDIT", &png));
    assert!(!form.set_image_rgba("$PIC", &RgbaImage::new(0, 4)));
    assert!(!form.set_image_rgba("$BTN", &RgbaImage::new(1, 8193)));
    assert_eq!([bitmap("$PIC"), bitmap("$BTN")], shown);

    drop(form);
    assert!(!shown.into_iter().any(alive));
}

#[test]
fn a_window_frees_the_pictures_it_was_made_with() {
    let resources = resources();
    let mut controls = default_controls();
    controls.push(control(
        "T-I0004",
        Kind::Pic,
        "$STATIC",
        -1,
        Rect::new(64, 64, 48, 48),
        "back_common.bmp",
    ));
    let form = create_form(controls);
    let common = form.image_bitmap_handle("$STATIC").unwrap();
    form.set_image("$STATIC", &resources, "back_rare.bmp");
    let rare = form.image_bitmap_handle("$STATIC").unwrap();
    assert!(alive(rare) && !alive(common));
    form.set_image("$STATIC", &resources, "missing.bmp");
    assert_eq!(form.image_bitmap_handle("$STATIC"), Some(rare));
    drop(form);
    assert!(!alive(rare));
}
