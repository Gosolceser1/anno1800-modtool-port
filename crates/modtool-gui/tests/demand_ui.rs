//! Real Win32 and backend tests for the demand preview panel (Wave 5B):
//! F57 `CREATEDEMANDPREVIEW`, `UPDATEDEMANDPREVIEW`, `CHECKDEMANDPREVIEW`,
//! the population demands database helpers (`DEMANDSUPPLYSUM`,
//! `RESIDENTSMAX`, `GET*NEEDS`) and the `Temp/Population` copy.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use image::{Rgba, RgbaImage};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GWL_STYLE, GetLayeredWindowAttributes, GetWindowLongPtrW, GetWindowRect,
    GetWindowTextW, IsWindow, LWA_COLORKEY, SendMessageW,
};

use modtool_features::icons::IconLibrary;
use modtool_gui::demand_ui::{
    ButtonVisual, DemandLayout, DemandPreviewPanel, DemandSummary, DemandsDatabase,
    POPULATION_GUIDS, PREVIEW_COLOR_KEY, PREVIEW_HEIGHT, PREVIEW_OFFSET_X, PREVIEW_OFFSET_Y,
    PREVIEW_WIDTH, PopulationCopyReport, PreviewHighlight, SupplyBalance, compose_button_image,
    demand_preview_specs, demand_summary, demand_summary_from_db, ensure_population_copy,
    population_building_path, population_index, residents_max, run_demand_preview,
    set_residents_max,
};
use modtool_gui::form::{Kind, Lang};
use modtool_gui::form_data_extra;
use modtool_gui::icon_ui::{LayeredOptions, gui_layered};
use modtool_gui::native::{UiEvent, inspect};
use modtool_gui::resources::Resources;
use modtool_gui::texts::GameTexts;

const BM_GETIMAGE: u32 = 0x00F6;
const VK_ESCAPE: u32 = 0x1B;

fn shipped_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ModTool_5.5/ModTool")
}

fn copy_dir_all(source: &Path, destination: &Path) {
    fs::create_dir_all(destination).unwrap();
    for entry in fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if path.is_dir() {
            copy_dir_all(&path, &destination.join(entry.file_name()));
        } else {
            fs::copy(&path, destination.join(entry.file_name())).unwrap();
        }
    }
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

fn write_texts(dir: &Path) {
    fs::create_dir_all(dir).unwrap();
    let english = [
        ("15000000", "Farmers"),
        ("15000001", "Workers"),
        ("112642", "Explorers"),
        ("601379", "Tourists"),
        ("120020", "Marketplace"),
        ("1010200", "Fish"),
        ("1010216", "Schnapps"),
        ("1010237", "Work Clothes"),
        ("1010349", "Pub"),
        ("114890", "Canteen"),
        ("112705", "Pemmican"),
        ("112702", "Oil Lamps"),
        ("112708", "Heat"),
        ("112701", "Sleeping Bags"),
    ];
    let german = [
        ("15000000", "Bauern"),
        ("15000001", "Arbeiter"),
        ("112642", "Entdecker"),
        ("601379", "Touristen"),
        ("120020", "Markt"),
        ("1010200", "Fische"),
        ("1010216", "Schnaps"),
        ("1010237", "Arbeitskleidung"),
        ("1010349", "Wirtshaus"),
        ("114890", "Kantine"),
        ("112705", "Pemmikan"),
        ("112702", "Öllampen"),
        ("112708", "Wärme"),
        ("112701", "Schlafsäcke"),
    ];
    let render = |rows: &[(&str, &str)]| {
        let mut xml = String::from("<TextExport><Texts>");
        for (guid, text) in rows {
            xml.push_str(&format!(
                "<Text><GUID>{guid}</GUID><Text>{text}</Text></Text>"
            ));
        }
        xml.push_str("</Texts></TextExport>");
        xml
    };
    fs::write(dir.join("texts_english.xml"), render(&english)).unwrap();
    fs::write(dir.join("texts_german.xml"), render(&german)).unwrap();
}

struct Fixture {
    _temp: tempfile::TempDir,
    app: PathBuf,
    layout: DemandLayout,
    resources: Resources,
}

/// Temporary ModTool layout containing a copy of the shipped
/// `EditorFiles/Population` fixture, synthetic English/German texts and the
/// shipped `res/` bitmaps (read-only). The shipped tree is never a layout.
fn fixture() -> Option<Fixture> {
    let source = shipped_root().join("EditorFiles/Population");
    let res = shipped_root().join("res");
    if !source.is_dir() || !res.is_dir() {
        return None;
    }
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path().join("ModTool");
    copy_dir_all(&source, &app.join("EditorFiles/Population"));
    let texts_dir = temp.path().join("texts");
    write_texts(&texts_dir);
    let layout = DemandLayout::new(&app);
    let resources = Resources::discover(
        None,
        Some(&res),
        Some(&app.join("EditorFiles")),
        Some(&texts_dir),
        Some(&app),
    );
    Some(Fixture {
        _temp: temp,
        app,
        layout,
        resources,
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

fn window_text(hwnd: HWND) -> String {
    let mut buffer = [0u16; 256];
    let len = unsafe { GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..len.max(0) as usize])
}

fn layered_key(hwnd: HWND) -> Option<(u32, u32)> {
    let mut key: u32 = 0;
    let mut alpha: u8 = 0;
    let mut flags: u32 = 0;
    let ok = unsafe { GetLayeredWindowAttributes(hwnd, &mut key, &mut alpha, &mut flags) };
    (ok != 0).then_some((key, flags))
}

fn class_counts(form: &modtool_gui::native::NativeForm) -> (BTreeMap<String, usize>, usize) {
    let children = inspect::children(form.hwnd);
    let mut by_class: BTreeMap<String, usize> = BTreeMap::new();
    for child in &children {
        *by_class.entry(child.class.clone()).or_default() += 1;
    }
    (by_class, children.len())
}

fn click(panel: &mut DemandPreviewPanel, var: &str) -> bool {
    let id = panel.form.control_id_for_var(var).expect("control exists");
    let window = panel.form.hwnd as isize;
    panel.handle_event(UiEvent::Command {
        window,
        id,
        code: 0,
    })
}

fn button_image(panel: &DemandPreviewPanel, var: &str) -> isize {
    let hwnd = panel.form.hwnd_by_var(var).unwrap();
    unsafe { SendMessageW(hwnd, BM_GETIMAGE, 0, 0) }
}

// ===========================================================================
// F57 control table + real Win32 creation
// ===========================================================================

#[test]
fn f57_inventory_matches_source() {
    let extra = form_data_extra::form("F57").expect("F57 inventory");
    assert_eq!(extra.function, "CREATEDEMANDPREVIEW");
    assert_eq!(extra.controls.len(), 61);
    assert_eq!(extra.inventory_total, 61);
    assert!(extra.skipped.is_empty());
    assert!(extra.menus.is_empty());
    assert_eq!(extra.window.width, PREVIEW_WIDTH);
    assert_eq!(extra.window.height, PREVIEW_HEIGHT);
    assert_eq!(extra.window.style, 0x8000_0000, "WS_POPUP");
    assert_eq!(extra.window.exstyle, 0x0008_0000, "WS_EX_LAYERED");
    assert_eq!(extra.window.color_key, PREVIEW_COLOR_KEY);
    assert_eq!(extra.window.background, 0x00DA_CFA7);
    assert_eq!(extra.window.source_line, 75019);

    let specs = demand_preview_specs();
    assert_eq!(specs.len(), 61);
    let count = |kind: Kind| specs.iter().filter(|spec| spec.kind == kind).count();
    assert_eq!(count(Kind::Pic), 9, "8 CREATEWINDOW + extra top_clear");
    assert_eq!(count(Kind::Label), 3, "title + Basics + Luxury");
    assert_eq!(count(Kind::Button), 49, "Close + 24 basics + 24 luxury");
    for index in 0..24 {
        let basic = specs
            .iter()
            .find(|spec| spec.var == format!("$DEMANDSBASICS[{index}]"))
            .unwrap();
        let luxury = specs
            .iter()
            .find(|spec| spec.var == format!("$DEMANDSLUXURY[{index}]"))
            .unwrap();
        assert_eq!(basic.kind, Kind::Button);
        assert_eq!(basic.style_value, 128, "$BS_BITMAP");
        assert_eq!(basic.image, "pop_empty_btn.bmp");
        assert_eq!(
            basic.tooltip_en, " ",
            "placeholder registers the native tool"
        );
        assert_eq!(luxury.kind, Kind::Button);
        assert_eq!(luxury.style_value, 128);
        assert_eq!(luxury.tooltip_en, " ");
        let row: i32 = index / 4;
        let col: i32 = index % 4;
        assert_eq!(basic.rect.x, 32 + col * 48);
        assert_eq!(basic.rect.y, 86 + row * 48);
        assert_eq!(luxury.rect.x, 252 + col * 48);
        assert_eq!(luxury.rect.y, 86 + row * 48);
    }
    // The unmodified inventory rows keep their empty tooltip.
    let raw = extra
        .controls
        .iter()
        .find(|spec| spec.var == "$DEMANDSBASICS[0]")
        .unwrap();
    assert_eq!(raw.tooltip_en, "");
}

#[test]
fn f57_panel_creates_real_win32_controls() {
    let Some(fixture) = fixture() else {
        return;
    };
    let panel = DemandPreviewPanel::open(
        std::ptr::null_mut(),
        Lang::English,
        &fixture.resources,
        &fixture.layout,
        "120020",
        None,
    )
    .expect("demand preview opens");

    // Population folder copy (75028) happened inside the temp layout only.
    let copy = panel.copy_report().clone();
    assert!(copy.copied);
    assert_eq!(copy.files, 25);
    assert!(!copy.source_missing);
    assert_eq!(copy.destination, fixture.app.join("Temp/Population"));
    assert!(
        fixture
            .app
            .join("Temp/Population/000000 [Demands].xml")
            .is_file()
    );
    assert_eq!(
        fs::read_dir(fixture.app.join("EditorFiles/Population"))
            .unwrap()
            .count(),
        25,
        "source folder stays untouched"
    );

    // Window: 480×428 layered popup, magenta key, topmost, anchored (960,254)
    // without a parent.
    assert!(panel.form.is_visible());
    let style = unsafe { GetWindowLongPtrW(panel.form.hwnd, GWL_STYLE) as u32 };
    let exstyle = unsafe { GetWindowLongPtrW(panel.form.hwnd, GWL_EXSTYLE) as u32 };
    assert_eq!(style & 0x8000_0000, 0x8000_0000, "WS_POPUP");
    assert_eq!(exstyle & 0x0008_0000, 0x0008_0000, "WS_EX_LAYERED");
    assert_eq!(exstyle & 0x0000_0008, 0x0000_0008, "WS_EX_TOPMOST");
    let (key, flags) = layered_key(panel.form.hwnd).expect("layered attributes");
    assert_eq!(key, PREVIEW_COLOR_KEY);
    assert_eq!(flags & LWA_COLORKEY, LWA_COLORKEY);
    assert_eq!(
        window_size(panel.form.hwnd),
        (PREVIEW_WIDTH, PREVIEW_HEIGHT)
    );
    assert_eq!(
        window_origin(panel.form.hwnd),
        (PREVIEW_OFFSET_X, PREVIEW_OFFSET_Y)
    );
    assert_eq!((PREVIEW_OFFSET_X, PREVIEW_OFFSET_Y), (960, 254));

    // 61 real controls: 9 Pics + 3 Labels (Static) and 48 bitmap buttons +
    // Close (Button).
    let (by_class, total) = class_counts(&panel.form);
    assert_eq!(total, 61, "{by_class:?}");
    assert_eq!(by_class.get("Static").copied(), Some(12));
    assert_eq!(by_class.get("Button").copied(), Some(49));

    // Texts (English): title/Basics/Luxury labels and Close.
    let title = panel.form.hwnd_by_instance("F57-I0010").unwrap();
    let basics_label = panel.form.hwnd_by_instance("F57-I0012").unwrap();
    let luxury_label = panel.form.hwnd_by_instance("F57-I0013").unwrap();
    assert_eq!(window_text(title), "Demand Preview");
    assert_eq!(window_text(basics_label), "Basics");
    assert_eq!(window_text(luxury_label), "Luxury");
    assert_eq!(panel.form.text("$BTCLOSEDEMANDPREVIEW"), "Close");

    // Geometry (AutoIt literal coordinates).
    assert_eq!(
        relative_rect_instance(&panel.form, "F57-I0010"),
        (16, 4, 372, 36)
    );
    assert_eq!(
        relative_rect_instance(&panel.form, "F57-I0012"),
        (32, 64, 200, 22)
    );
    assert_eq!(
        relative_rect_instance(&panel.form, "F57-I0013"),
        (252, 64, 200, 22)
    );
    assert_eq!(
        relative_rect(&panel.form, "$BTCLOSEDEMANDPREVIEW"),
        (180, 388, 120, 24)
    );
    assert_eq!(
        relative_rect(&panel.form, "$DEMANDSBASICS[0]"),
        (32, 86, 40, 40)
    );
    assert_eq!(
        relative_rect(&panel.form, "$DEMANDSBASICS[1]"),
        (80, 86, 40, 40)
    );
    assert_eq!(
        relative_rect(&panel.form, "$DEMANDSBASICS[4]"),
        (32, 134, 40, 40)
    );
    assert_eq!(
        relative_rect(&panel.form, "$DEMANDSBASICS[23]"),
        (176, 326, 40, 40)
    );
    assert_eq!(
        relative_rect(&panel.form, "$DEMANDSLUXURY[0]"),
        (252, 86, 40, 40)
    );
    assert_eq!(
        relative_rect(&panel.form, "$DEMANDSLUXURY[23]"),
        (396, 326, 40, 40)
    );
    // Frame pictures from CREATEWINDOW (F57-I0001..I0008).
    assert_eq!(
        relative_rect_instance(&panel.form, "F57-I0001"),
        (0, 0, 480, 40)
    );
    assert_eq!(
        relative_rect_instance(&panel.form, "F57-I0004"),
        (0, 424, 480, 4)
    );
    assert_eq!(
        relative_rect_instance(&panel.form, "F57-I0009"),
        (0, 0, 430, 40)
    );

    // Fonts: 20pt Bookman title, 12pt Bookman section headings, 10pt buttons.
    let (face, height) = inspect::font_face(title).expect("title font");
    assert_eq!(face, "Bookman Old Style");
    assert!(height <= -20, "20 pt height {height}");
    for hwnd in [basics_label, luxury_label] {
        let (face, height) = inspect::font_face(hwnd).expect("label font");
        assert_eq!(face, "Bookman Old Style");
        assert!(height <= -12, "12 pt height {height}");
    }
    let (face, _) = inspect::font_face(panel.form.hwnd_by_var("$BTCLOSEDEMANDPREVIEW").unwrap())
        .expect("button font");
    assert_eq!(face, "Bookman Old Style");

    // Initial state before UPDATEDEMANDPREVIEW: all 48 buttons empty with
    // pop_empty_btn.bmp and empty tooltips.
    for slot in 0..24 {
        assert!(panel.basic_buttons()[slot].is_empty());
        assert!(panel.luxury_buttons()[slot].is_empty());
        assert_eq!(panel.basic_buttons()[slot].tooltip, "");
        assert_eq!(panel.luxury_buttons()[slot].tooltip, "");
    }
    for var in [
        "$DEMANDSBASICS[0]",
        "$DEMANDSBASICS[23]",
        "$DEMANDSLUXURY[0]",
        "$DEMANDSLUXURY[23]",
    ] {
        assert_ne!(button_image(&panel, var), 0, "{var} has a bitmap");
    }
    // Initial visibility / enabled state: all 61 controls visible and
    // enabled (F57 inventory).
    let (_, total_children) = class_counts(&panel.form);
    assert_eq!(total_children, 61);
    for var in [
        "$BTCLOSEDEMANDPREVIEW",
        "$DEMANDSBASICS[0]",
        "$DEMANDSLUXURY[23]",
    ] {
        assert!(panel.form.is_visible_var(var), "{var} visible");
        assert!(panel.form.is_enabled_var(var), "{var} enabled");
    }
    let children = inspect::children(panel.form.hwnd);
    for child in children {
        let style = child.style;
        assert_ne!(style & 0x1000_0000, 0, "child {} WS_VISIBLE", child.id);
        assert_eq!(style & 0x0800_0000, 0, "child {} not WS_DISABLED", child.id);
    }

    // German labels (same temp layout; Temp/Population already exists).
    let german = DemandPreviewPanel::open(
        std::ptr::null_mut(),
        Lang::German,
        &fixture.resources,
        &fixture.layout,
        "120020",
        None,
    )
    .unwrap();
    assert!(!german.copy_report().copied);
    assert_eq!(
        window_text(german.form.hwnd_by_instance("F57-I0010").unwrap()),
        "Bedürfnis-Vorschau"
    );
    assert_eq!(
        window_text(german.form.hwnd_by_instance("F57-I0012").unwrap()),
        "Grundbedürfnisse"
    );
    assert_eq!(
        window_text(german.form.hwnd_by_instance("F57-I0013").unwrap()),
        "Luxusbedürfnisse"
    );
    assert_eq!(german.form.text("$BTCLOSEDEMANDPREVIEW"), "Schließen");

    let hwnd = panel.form.hwnd;
    drop(panel);
    assert_eq!(unsafe { IsWindow(hwnd) }, 0, "dropping destroys the window");
}

#[test]
fn f57_panel_position_follows_parent_window() {
    let Some(fixture) = fixture() else {
        return;
    };
    // Real 1600×692 parent window positioned at (100, 50) (same geometry as
    // the Product shell).
    let parent = gui_layered(
        std::ptr::null_mut(),
        Lang::English,
        &fixture.resources,
        &LayeredOptions {
            top_text: "Parent",
            width: 1600,
            height: 692,
            x: Some(100),
            y: Some(50),
        },
    )
    .expect("parent window");
    let panel = DemandPreviewPanel::open(
        parent.form.hwnd,
        Lang::English,
        &fixture.resources,
        &fixture.layout,
        "120020",
        None,
    )
    .expect("demand preview opens");
    assert_eq!(
        window_origin(panel.form.hwnd),
        (100 + PREVIEW_OFFSET_X, 50 + PREVIEW_OFFSET_Y)
    );
    assert_eq!(window_origin(panel.form.hwnd), (1060, 304));
    drop(panel);
    assert_ne!(
        unsafe { IsWindow(parent.form.hwnd) },
        0,
        "parent stays alive"
    );
}

// ===========================================================================
// Population folder copy + layout
// ===========================================================================

#[test]
fn population_copy_rules_and_layout() {
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path().join("ModTool");
    let source = app.join("EditorFiles/Population");
    fs::create_dir_all(source.join("nested")).unwrap();
    fs::write(source.join("000000 [Demands].xml"), b"<ModOps/>").unwrap();
    fs::write(source.join("1010343 [Bauernhaus].xml"), b"<ModOps/>").unwrap();
    fs::write(source.join("nested/extra.txt"), b"x").unwrap();
    let layout = DemandLayout::new(&app);
    assert_eq!(layout.editor_files(), app.join("EditorFiles"));
    assert_eq!(layout.population_source_dir(), source);
    assert_eq!(layout.temp_dir(), app.join("Temp"));
    assert_eq!(layout.population_temp_dir(), app.join("Temp/Population"));
    assert_eq!(
        layout.working_demands_path(),
        app.join("Temp/Population/000000 [Demands].xml")
    );
    assert_eq!(
        layout.working_building_path("1010343 [Bauernhaus].xml"),
        app.join("Temp/Population/1010343 [Bauernhaus].xml")
    );

    let first = ensure_population_copy(&layout).unwrap();
    assert_eq!(
        first,
        PopulationCopyReport {
            copied: true,
            files: 3,
            bytes: b"<ModOps/>".len() as u64 * 2 + 1,
            destination: app.join("Temp/Population"),
            source_missing: false,
        }
    );
    assert!(app.join("Temp/Population/nested/extra.txt").is_file());

    // Second call: Temp/Population exists, source is not copied again.
    fs::write(source.join("000000 [Demands].xml"), b"changed").unwrap();
    let second = ensure_population_copy(&layout).unwrap();
    assert!(!second.copied);
    assert_eq!(second.files, 0);
    assert_eq!(
        fs::read(app.join("Temp/Population/000000 [Demands].xml")).unwrap(),
        b"<ModOps/>",
        "existing working copy is preserved"
    );

    // Case-insensitive existing Temp/population.
    let temp2 = tempfile::tempdir().unwrap();
    let app2 = temp2.path().join("ModTool");
    fs::create_dir_all(app2.join("EditorFiles/Population")).unwrap();
    fs::write(app2.join("EditorFiles/Population/a.xml"), b"x").unwrap();
    fs::create_dir_all(app2.join("Temp/population")).unwrap();
    fs::write(app2.join("Temp/population/marker"), b"keep").unwrap();
    let layout2 = DemandLayout::new(&app2);
    let report = ensure_population_copy(&layout2).unwrap();
    assert!(!report.copied);
    assert!(report.destination.join("marker").is_file());
    assert!(!report.destination.join("a.xml").exists());

    // Missing source is reported, not an error.
    let temp3 = tempfile::tempdir().unwrap();
    let layout3 = DemandLayout::new(temp3.path().join("ModTool"));
    let report = ensure_population_copy(&layout3).unwrap();
    assert!(!report.copied);
    assert!(report.source_missing);
    assert!(!layout3.temp_dir().exists());

    // A file occupying Temp/Population is rejected.
    let temp4 = tempfile::tempdir().unwrap();
    let app4 = temp4.path().join("ModTool");
    fs::create_dir_all(app4.join("EditorFiles/Population")).unwrap();
    fs::create_dir_all(app4.join("Temp")).unwrap();
    fs::write(app4.join("Temp/Population"), b"file").unwrap();
    assert!(ensure_population_copy(&DemandLayout::new(&app4)).is_err());
}

#[test]
fn population_copy_refuses_reparse_points_and_cleans_up() {
    use std::process::Command;
    let make_junction = |link: &Path, target: &Path| -> bool {
        Command::new("cmd")
            .arg("/C")
            .arg(format!(
                "mklink /J \"{}\" \"{}\"",
                link.display(),
                target.display()
            ))
            .output()
            .map(|output| output.status.success())
            .unwrap_or(false)
    };
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path().join("ModTool");
    let source = app.join("EditorFiles/Population");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("000000 [Demands].xml"), b"<ModOps/>").unwrap();
    let outside = temp.path().join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("keep.txt"), b"keep").unwrap();
    let link = source.join("linked");
    if !make_junction(&link, &outside) {
        return; // environment does not allow creating junctions
    }
    let layout = DemandLayout::new(&app);
    let error = ensure_population_copy(&layout).unwrap_err();
    assert!(error.contains("refusing to copy link"), "{error}");
    assert!(
        !layout.population_temp_dir().exists(),
        "partial Temp/Population is removed on failure"
    );
    assert_eq!(fs::read(outside.join("keep.txt")).unwrap(), b"keep");
    let _ = fs::remove_dir(&link);

    // A junction occupying Temp/Population is rejected too and nothing is
    // written into its target.
    fs::remove_dir_all(&source).unwrap();
    let victim = temp.path().join("victim");
    fs::create_dir_all(&victim).unwrap();
    fs::write(victim.join("marker"), b"keep").unwrap();
    fs::create_dir_all(layout.temp_dir()).unwrap();
    let destination = layout.population_temp_dir();
    if make_junction(&destination, &victim) {
        fs::create_dir_all(&source).unwrap();
        fs::write(source.join("000000 [Demands].xml"), b"<ModOps/>").unwrap();
        let error = ensure_population_copy(&layout).unwrap_err();
        assert!(error.contains("not a regular directory"), "{error}");
        assert!(!victim.join("000000 [Demands].xml").exists());
        assert_eq!(fs::read(victim.join("marker")).unwrap(), b"keep");
        let _ = fs::remove_dir(&destination);
    }
}

// ===========================================================================
// Demands database + summaries (shipped fixture)
// ===========================================================================

#[test]
fn demands_database_reads_shipped_population_fixture() {
    let Some(fixture) = fixture() else {
        return;
    };
    let copy = ensure_population_copy(&fixture.layout).unwrap();
    assert!(copy.copied);
    let db = DemandsDatabase::load(&fixture.layout.working_demands_path()).unwrap();
    assert_eq!(db.len(), 13);
    let guids: Vec<&str> = db.population_guids().collect();
    assert_eq!(guids.len(), 13);
    for guid in POPULATION_GUIDS {
        assert!(guids.contains(&guid), "{guid}");
    }
    assert_eq!(population_index("15000000"), Some(0));
    assert_eq!(population_index("112642"), Some(9));
    assert_eq!(population_index("601379"), Some(6));
    assert_eq!(population_index("nope"), None);

    // Farmers (15000000): 5 inputs, 3 basic + 2 luxury in the preview.
    let inputs = db.inputs("15000000");
    let products: Vec<&str> = inputs.iter().map(|input| input.product.as_str()).collect();
    assert_eq!(
        products,
        ["120020", "1010200", "1010216", "1010237", "1010349"]
    );
    assert_eq!(inputs[0].supply_weight.as_deref(), Some("5"));
    assert_eq!(inputs[0].happiness_value, None);
    assert_eq!(inputs[0].money_value, None);
    assert_eq!(inputs[2].product, "1010216");
    assert_eq!(inputs[2].supply_weight, None);
    assert_eq!(inputs[2].happiness_value.as_deref(), Some("8"));
    assert_eq!(inputs[2].amount.as_deref(), Some("0.000555556"));
    assert_eq!(inputs[2].money_value.as_deref(), Some("30"));
    assert_eq!(inputs[3].supply_weight.as_deref(), Some("2"));
    assert!(inputs[4].happiness_value.is_some());

    let basics: Vec<&str> = db
        .preview_basics("15000000")
        .into_iter()
        .map(|input| input.product.as_str())
        .collect();
    let luxuries: Vec<&str> = db
        .preview_luxuries("15000000")
        .into_iter()
        .map(|input| input.product.as_str())
        .collect();
    assert_eq!(basics, ["120020", "1010200", "1010237"]);
    assert_eq!(luxuries, ["1010216", "1010349"]);
    assert_eq!(db.basic_needs("15000000"), ["120020", "1010200", "1010237"]);
    assert_eq!(db.luxury_needs("15000000"), ["1010216", "1010349"]);
    assert_eq!(
        db.both_needs_string("15000000"),
        "120020|1010200|1010237|1010216|1010349"
    );
    assert_eq!(db.demand_supply_sum("15000000"), 10);
    assert_eq!(residents_max(&fixture.layout, "15000000"), 10);
    assert_eq!(residents_max(&fixture.layout, "15000001"), 20);
    assert_eq!(residents_max(&fixture.layout, "601379"), 500);
    assert_eq!(residents_max(&fixture.layout, "99999999"), 0);
    assert_eq!(
        population_building_path(&fixture.layout, "15000000"),
        Some(fixture.app.join("Temp/Population/1010343 [Bauernhaus].xml"))
    );
    assert_eq!(population_building_path(&fixture.layout, "nope"), None);

    // Explorers (112642): basics have SupplyWeight, luxuries have neither
    // SupplyWeight nor HappinessValue (heat, sleeping bags, schnapps).
    let basics: Vec<&str> = db
        .preview_basics("112642")
        .into_iter()
        .map(|input| input.product.as_str())
        .collect();
    let luxuries: Vec<&str> = db
        .preview_luxuries("112642")
        .into_iter()
        .map(|input| input.product.as_str())
        .collect();
    assert_eq!(basics, ["114890", "112705", "112702"]);
    assert_eq!(luxuries, ["112708", "112701", "1010216"]);
    assert_eq!(db.demand_supply_sum("112642"), 10);
    assert_eq!(residents_max(&fixture.layout, "112642"), 10);
    assert_eq!(db.luxury_needs("112642"), ["112708", "112701", "1010216"]);

    // Tourists (601379): 20 inputs, 9 basics with SupplyWeight (sum 500),
    // 11 luxuries with HappinessValue only; Grand Hotel ResidentMax 500.
    assert_eq!(db.inputs("601379").len(), 20);
    assert_eq!(db.preview_basics("601379").len(), 9);
    assert_eq!(db.preview_luxuries("601379").len(), 11);
    assert_eq!(db.preview_basics("601379")[0].product, "133891");
    assert_eq!(db.preview_luxuries("601379")[0].product, "1010247");
    assert_eq!(db.basic_needs("601379").len(), 9);
    // GETLUXURYNEEDS: SupplyWeight == 0/missing → all 11 luxury inputs.
    assert_eq!(db.luxury_needs("601379").len(), 11);
    assert_eq!(db.luxury_needs("601379")[0], "1010247");
    assert_eq!(db.both_needs("601379").len(), 20);
    assert_eq!(db.demand_supply_sum("601379"), 500);
    assert_eq!(residents_max(&fixture.layout, "601379"), 500);
    let texts_en = fixture.resources.load_texts(Lang::English).unwrap();
    let tourists = demand_summary(&fixture.layout, &texts_en, "601379").unwrap();
    assert_eq!(tourists.name, "Tourists");
    assert_eq!(tourists.basics.len(), 9);
    assert_eq!(tourists.luxuries.len(), 11);
    assert_eq!(tourists.supply_sum, 500);
    assert_eq!(tourists.residents_max, 500);
    assert_eq!(tourists.supply_balance(), SupplyBalance::Equal);

    // Unknown population: empty inputs and zero sums.
    assert!(db.inputs("nope").is_empty());
    assert_eq!(db.demand_supply_sum("nope"), 0);
    assert_eq!(db.both_needs_string("nope"), "|");
}

#[test]
fn demand_summary_and_residents_max_write() {
    let Some(fixture) = fixture() else {
        return;
    };
    ensure_population_copy(&fixture.layout).unwrap();
    let texts_en = fixture.resources.load_texts(Lang::English).unwrap();
    let summary = demand_summary(&fixture.layout, &texts_en, "15000000").unwrap();
    assert_eq!(
        summary,
        DemandSummary {
            population_guid: "15000000".to_owned(),
            name: "Farmers".to_owned(),
            basics: summary.basics.clone(),
            luxuries: summary.luxuries.clone(),
            basic_needs: vec![
                "120020".to_owned(),
                "1010200".to_owned(),
                "1010237".to_owned()
            ],
            luxury_needs: vec!["1010216".to_owned(), "1010349".to_owned()],
            both_needs: "120020|1010200|1010237|1010216|1010349".to_owned(),
            supply_sum: 10,
            residents_max: 10,
        }
    );
    assert_eq!(summary.basics.len(), 3);
    assert_eq!(summary.luxuries.len(), 2);
    assert_eq!(summary.basics[0].product, "120020");
    assert_eq!(summary.luxuries[0].product, "1010216");
    assert_eq!(summary.supply_balance(), SupplyBalance::Equal);

    // RESIDENTSMAX($ID, $SET): returns the old value and writes the new one
    // into the temp building XML.
    let building = fixture.app.join("Temp/Population/1010343 [Bauernhaus].xml");
    let old = set_residents_max(&fixture.layout, "15000000", "5").unwrap();
    assert_eq!(old, 10);
    assert_eq!(residents_max(&fixture.layout, "15000000"), 5);
    let written = fs::read_to_string(&building).unwrap();
    assert!(
        written.contains("<ResidentMax>5</ResidentMax>"),
        "{written}"
    );
    let summary = demand_summary(&fixture.layout, &texts_en, "15000000").unwrap();
    assert_eq!(summary.residents_max, 5);
    assert_eq!(summary.supply_balance(), SupplyBalance::Over);

    let old = set_residents_max(&fixture.layout, "15000000", "20").unwrap();
    assert_eq!(old, 5);
    assert_eq!(summary.supply_balance(), SupplyBalance::Over);
    let summary = demand_summary(&fixture.layout, &texts_en, "15000000").unwrap();
    assert_eq!(summary.supply_balance(), SupplyBalance::Under);
    // Empty value is a read-only call (source `If $SET <> ""`).
    assert_eq!(
        set_residents_max(&fixture.layout, "15000000", "").unwrap(),
        20
    );
    assert_eq!(residents_max(&fixture.layout, "15000000"), 20);

    assert!(set_residents_max(&fixture.layout, "nope", "1").is_err());
    // Missing building file is an error for the setter, 0 for the getter.
    fs::remove_file(&building).unwrap();
    assert_eq!(residents_max(&fixture.layout, "15000000"), 0);
    assert!(set_residents_max(&fixture.layout, "15000000", "1").is_err());

    // Building XML without ResidentMax: source returns 0 and writes nothing.
    let without = "<ModOps><ModOp GUID=\"1010343\" Type=\"replace\" Path=\"//Residence7\"><Other>7</Other></ModOp></ModOps>";
    fs::write(&building, without).unwrap();
    assert_eq!(residents_max(&fixture.layout, "15000000"), 0);
    assert_eq!(
        set_residents_max(&fixture.layout, "15000000", "99").unwrap(),
        0
    );
    assert_eq!(fs::read_to_string(&building).unwrap(), without);

    // German text lookup.
    let texts_de = fixture.resources.load_texts(Lang::German).unwrap();
    let summary_de = demand_summary_from_db(
        &DemandsDatabase::load(&fixture.layout.working_demands_path()).unwrap(),
        &fixture.layout,
        &texts_de,
        "15000000",
    );
    assert_eq!(summary_de.name, "Bauern");
}

#[test]
fn synthetic_demands_classification_needs_and_supply_sum() {
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path().join("ModTool");
    let population_dir = app.join("EditorFiles/Population");
    fs::create_dir_all(&population_dir).unwrap();
    let demands = r#"<ModOps>
      <ModOp GUID="15000000" Type="replace" Path="/">
        <Asset>
          <Template>PopulationLevel7</Template>
          <Values>
            <Standard><GUID>15000000</GUID></Standard>
            <PopulationLevel7>
              <PopulationInputs>
                <Item><Product>1001</Product><SupplyWeight>4</SupplyWeight></Item>
                <Item><Product>1002</Product><HappinessValue>6</HappinessValue></Item>
                <Item><Product>1003</Product><SupplyWeight>2</SupplyWeight><HappinessValue>5</HappinessValue></Item>
                <Item><Product>1004</Product><SupplyWeight>7</SupplyWeight><ExcludePopulationFromMoneyAndConsumptionCalculation>1</ExcludePopulationFromMoneyAndConsumptionCalculation></Item>
                <Item><Product>1005</Product><SupplyWeight>9</SupplyWeight><RequiredToBeBuilding>24792</RequiredToBeBuilding></Item>
                <Item><Product>1006</Product><SupplyWeight>3</SupplyWeight><RequiredToBeBuilding>24793</RequiredToBeBuilding></Item>
                <Item><Product>1007</Product><SupplyWeight>2</SupplyWeight><RequiredToBeBuilding>112091</RequiredToBeBuilding></Item>
                <Item><Product>1008</Product><Amount>0.5</Amount><MoneyValue>12</MoneyValue></Item>
              </PopulationInputs>
            </PopulationLevel7>
          </Values>
        </Asset>
      </ModOp>
      <ModOp GUID="15000000" Type="replace" Path="/">
        <Asset>
          <Template>PopulationLevel7</Template>
          <Values><Standard><GUID>15000000</GUID></Standard>
            <PopulationLevel7><PopulationInputs>
              <Item><Product>9999</Product><SupplyWeight>100</SupplyWeight></Item>
            </PopulationInputs></PopulationLevel7>
          </Values>
        </Asset>
      </ModOp>
    </ModOps>"#;
    fs::write(population_dir.join("000000 [Demands].xml"), demands).unwrap();
    fs::write(
        population_dir.join("1010343 [Bauernhaus].xml"),
        "<ModOps><ModOp GUID=\"1010343\" Type=\"replace\" Path=\"//Residence7/ResidentMax\"><ResidentMax>12</ResidentMax></ModOp></ModOps>",
    )
    .unwrap();
    let layout = DemandLayout::new(&app);
    ensure_population_copy(&layout).unwrap();
    let db = DemandsDatabase::load(&layout.working_demands_path()).unwrap();
    assert_eq!(db.len(), 1, "duplicate population GUID: first asset wins");
    assert_eq!(db.inputs("15000000").len(), 8);

    let basics: Vec<&str> = db
        .preview_basics("15000000")
        .into_iter()
        .map(|input| input.product.as_str())
        .collect();
    let luxuries: Vec<&str> = db
        .preview_luxuries("15000000")
        .into_iter()
        .map(|input| input.product.as_str())
        .collect();
    // Basics: SupplyWeight present and HappinessValue absent. Item 1003 has
    // both -> Luxury. Item 1002/1008 have no SupplyWeight -> Luxury.
    assert_eq!(basics, ["1001", "1004", "1005", "1006", "1007"]);
    assert_eq!(luxuries, ["1002", "1003", "1008"]);
    assert_eq!(
        db.basic_needs("15000000"),
        ["1001", "1003", "1004", "1005", "1006", "1007"]
    );
    assert_eq!(db.luxury_needs("15000000"), ["1002", "1008"]);
    assert_eq!(
        db.both_needs_string("15000000"),
        "1001|1003|1004|1005|1006|1007|1002|1008"
    );
    // 4 + 2 + 2 = 8: 1004 excluded flag, 1005/1006 required buildings
    // 24792/24793; 1007 (other required building) and 1003 count.
    assert_eq!(db.demand_supply_sum("15000000"), 8);

    let texts = GameTexts::default();
    let summary = demand_summary(&layout, &texts, "15000000").unwrap();
    assert_eq!(summary.name, "15000000");
    assert_eq!(summary.supply_sum, 8);
    assert_eq!(summary.residents_max, 12);
    assert_eq!(summary.supply_balance(), SupplyBalance::Under);

    // README no Product on an item stops the parser like the XPath loop.
    let truncated = r#"<ModOps><ModOp><Asset><Values><Standard><GUID>15000001</GUID></Standard>
      <PopulationLevel7><PopulationInputs>
        <Item><Product>2001</Product><SupplyWeight>1</SupplyWeight></Item>
        <Item><HappinessValue>2</HappinessValue></Item>
        <Item><Product>2002</Product><SupplyWeight>2</SupplyWeight></Item>
      </PopulationInputs></PopulationLevel7>
    </Values></Asset></ModOp></ModOps>"#;
    let db = DemandsDatabase::parse_bytes(truncated.as_bytes()).unwrap();
    let products: Vec<&str> = db
        .inputs("15000001")
        .iter()
        .map(|input| input.product.as_str())
        .collect();
    assert_eq!(products, ["2001"]);

    // Validation: DTD/entity declarations and rootless documents are rejected.
    assert!(DemandsDatabase::parse_bytes(b"<!DOCTYPE ModOps><ModOps/>").is_err());
    assert!(DemandsDatabase::parse_bytes(b"").is_err());
    assert!(DemandsDatabase::parse_bytes(b"<?xml version=\"1.0\"?>").is_err());
    assert!(
        DemandsDatabase::parse_bytes(b"<ModOps/>")
            .unwrap()
            .is_empty()
    );
}

// ===========================================================================
// Panel updates: goods grid, icons, tooltips, highlight, language
// ===========================================================================

#[test]
fn panel_update_population_fills_grid_icons_tooltips_and_highlights() {
    let Some(fixture) = fixture() else {
        return;
    };
    // Icon dictionary: only 120020 and 1010216 have icons.
    let icon_dir = fixture.app.join("modgraphics/icons");
    let icon_120020 = icon_dir.join("prod_120020.png");
    let icon_1010216 = icon_dir.join("prod_1010216.png");
    write_png(
        &icon_120020,
        &RgbaImage::from_pixel(8, 8, Rgba([255, 0, 0, 255])),
    );
    write_png(
        &icon_1010216,
        &RgbaImage::from_pixel(8, 8, Rgba([0, 255, 0, 255])),
    );
    fs::create_dir_all(fixture.app.join("Temp")).unwrap();
    fs::write(
        fixture.app.join("Temp/icons.cache"),
        format!(
            "120020->{}\r\n1010216->{}\r\n",
            icon_120020.display(),
            icon_1010216.display()
        ),
    )
    .unwrap();

    let mut panel = DemandPreviewPanel::open(
        std::ptr::null_mut(),
        Lang::English,
        &fixture.resources,
        &fixture.layout,
        "1010200",
        Some("15000000"),
    )
    .unwrap();
    assert_eq!(panel.population_guid(), Some("15000000"));
    assert_eq!(panel.product_guid(), "1010200");

    let basics = panel.basic_buttons();
    let luxuries = panel.luxury_buttons();
    assert_eq!(basics.len(), 24);
    assert_eq!(luxuries.len(), 24);
    assert_eq!(
        basics[0],
        ButtonVisual {
            product: Some("120020".to_owned()),
            icon: Some(icon_120020.clone()),
            highlight: None,
            tooltip: "Marketplace\r\nGUID: 120020\r\n+5 Residents".to_owned(),
        }
    );
    assert_eq!(
        basics[1],
        ButtonVisual {
            product: Some("1010200".to_owned()),
            icon: None,
            highlight: Some(PreviewHighlight::Legendary),
            tooltip: "Fish\r\nGUID: 1010200\r\n+3 Residents".to_owned(),
        }
    );
    assert_eq!(basics[2].product.as_deref(), Some("1010237"));
    assert_eq!(basics[2].icon, None);
    assert_eq!(basics[2].highlight, None);
    assert_eq!(
        basics[2].tooltip,
        "Work Clothes\r\nGUID: 1010237\r\n+2 Residents"
    );
    assert!(basics[3].is_empty());
    assert_eq!(basics[3].tooltip, "");
    assert!(basics[4..].iter().all(ButtonVisual::is_empty));

    assert_eq!(
        luxuries[0],
        ButtonVisual {
            product: Some("1010216".to_owned()),
            icon: Some(icon_1010216.clone()),
            highlight: None,
            tooltip: "Schnapps\r\nGUID: 1010216".to_owned(),
        }
    );
    assert_eq!(
        luxuries[1],
        ButtonVisual {
            product: Some("1010349".to_owned()),
            icon: None,
            highlight: None,
            tooltip: "Pub\r\nGUID: 1010349".to_owned(),
        }
    );
    assert!(luxuries[2].is_empty());
    assert!(luxuries[3..].iter().all(ButtonVisual::is_empty));
    // Buttons still have real bitmaps (empty, icon or highlight composites).
    for var in [
        "$DEMANDSBASICS[0]",
        "$DEMANDSBASICS[1]",
        "$DEMANDSLUXURY[0]",
        "$DEMANDSLUXURY[1]",
    ] {
        assert_ne!(button_image(&panel, var), 0, "{var}");
    }
    assert_eq!(panel.form.text("$DEMANDSBASICS[0]"), "");

    // Product change requires refresh (source reads $IGUID on each
    // UPDATEDEMANDPREVIEW): luxury highlight.
    panel.set_product_guid("1010349");
    let report = panel.refresh().unwrap();
    assert_eq!(report.population_guid, "15000000");
    assert_eq!((report.basics, report.luxuries), (3, 2));
    assert_eq!((report.overflow_basics, report.overflow_luxuries), (0, 0));
    assert_eq!(
        panel.luxury_buttons()[1].highlight,
        Some(PreviewHighlight::Uncommon)
    );
    assert_eq!(panel.basic_buttons()[0].highlight, None);
    assert_eq!(panel.basic_buttons()[1].highlight, None);

    panel.set_product_guid("120020");
    panel.refresh().unwrap();
    assert_eq!(
        panel.basic_buttons()[0].highlight,
        Some(PreviewHighlight::Legendary)
    );
    assert_eq!(panel.luxury_buttons()[1].highlight, None);

    // Explorers: 3 basics + 3 luxuries, texts and icons from the dictionary.
    let report = panel.update_population("112642").unwrap();
    assert_eq!((report.basics, report.luxuries), (3, 3));
    let basics: Vec<&str> = panel
        .basic_buttons()
        .iter()
        .take(3)
        .map(|visual| visual.product.as_deref().unwrap())
        .collect();
    let luxuries: Vec<&str> = panel
        .luxury_buttons()
        .iter()
        .take(3)
        .map(|visual| visual.product.as_deref().unwrap())
        .collect();
    assert_eq!(basics, ["114890", "112705", "112702"]);
    assert_eq!(luxuries, ["112708", "112701", "1010216"]);
    assert_eq!(
        panel.basic_buttons()[0].tooltip,
        "Canteen\r\nGUID: 114890\r\n+4 Residents"
    );
    assert_eq!(
        panel.luxury_buttons()[2].tooltip,
        "Schnapps\r\nGUID: 1010216"
    );
    assert_eq!(
        panel.luxury_buttons()[2].icon.as_deref(),
        Some(icon_1010216.as_path())
    );
    assert!(panel.basic_buttons()[3].is_empty());

    // Unknown population clears all 48 buttons.
    let report = panel.update_population("99999999").unwrap();
    assert_eq!((report.basics, report.luxuries), (0, 0));
    assert!(panel.basic_buttons().iter().all(ButtonVisual::is_empty));
    assert!(panel.luxury_buttons().iter().all(ButtonVisual::is_empty));
    assert!(
        panel
            .basic_buttons()
            .iter()
            .chain(panel.luxury_buttons())
            .all(|visual| visual.tooltip.is_empty())
    );

    // Shared icon dictionary from the editor.
    panel.update_population("15000000").unwrap();
    panel.set_product_guid("1010200");
    panel.refresh().unwrap();
    assert_eq!(panel.basic_buttons()[1].icon, None);
    let new_icon = icon_dir.join("prod_1010200.png");
    write_png(
        &new_icon,
        &RgbaImage::from_pixel(6, 6, Rgba([0, 0, 255, 255])),
    );
    let mut library = IconLibrary::new();
    assert!(library.add_icon("1010200", &new_icon));
    panel.set_icon_library(library);
    assert_eq!(
        panel.basic_buttons()[1].icon.as_deref(),
        Some(new_icon.as_path())
    );
    assert_eq!(
        panel.basic_buttons()[1].highlight,
        Some(PreviewHighlight::Legendary)
    );

    // Language switch: labels, Close button, texts and tooltips refresh in
    // place.
    panel.set_product_guid("120020");
    panel.refresh().unwrap();
    panel.set_language(Lang::German, &fixture.resources);
    assert_eq!(panel.lang, Lang::German);
    assert_eq!(
        window_text(panel.form.hwnd_by_instance("F57-I0010").unwrap()),
        "Bedürfnis-Vorschau"
    );
    assert_eq!(
        window_text(panel.form.hwnd_by_instance("F57-I0012").unwrap()),
        "Grundbedürfnisse"
    );
    assert_eq!(
        window_text(panel.form.hwnd_by_instance("F57-I0013").unwrap()),
        "Luxusbedürfnisse"
    );
    assert_eq!(panel.form.text("$BTCLOSEDEMANDPREVIEW"), "Schließen");
    assert_eq!(
        panel.basic_buttons()[0].tooltip,
        "Markt\r\nGUID: 120020\r\n+5 Einwohner"
    );
    assert_eq!(
        panel.basic_buttons()[0].highlight,
        Some(PreviewHighlight::Legendary)
    );
    assert_eq!(
        panel.luxury_buttons()[0].tooltip,
        "Schnaps\r\nGUID: 1010216"
    );

    // Missing working database: error, grid reset, error exposed.
    fs::remove_file(fixture.layout.working_demands_path()).unwrap();
    let error = panel.update_population("15000000").unwrap_err();
    assert!(
        error.contains("cannot read") || error.contains("Demands"),
        "{error}"
    );
    assert!(panel.basic_buttons().iter().all(ButtonVisual::is_empty));
    assert!(panel.luxury_buttons().iter().all(ButtonVisual::is_empty));
    assert!(panel.last_error().is_some());
    assert!(panel.take_error().is_some());
    assert!(panel.last_error().is_none());
    assert!(panel.refresh().is_err());
}

#[test]
fn panel_overflow_and_compose_helpers() {
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path().join("ModTool");
    let population_dir = app.join("EditorFiles/Population");
    fs::create_dir_all(&population_dir).unwrap();
    let mut xml = String::from(
        "<ModOps><ModOp GUID=\"15000000\" Type=\"replace\" Path=\"/\"><Asset><Template>PopulationLevel7</Template><Values><Standard><GUID>15000000</GUID></Standard><PopulationLevel7><PopulationInputs>",
    );
    for index in 0..26 {
        xml.push_str(&format!(
            "<Item><Product>{}</Product><SupplyWeight>1</SupplyWeight></Item>",
            3000 + index
        ));
    }
    for index in 0..25 {
        xml.push_str(&format!(
            "<Item><Product>{}</Product><HappinessValue>1</HappinessValue></Item>",
            4000 + index
        ));
    }
    xml.push_str("</PopulationInputs></PopulationLevel7></Values></Asset></ModOp></ModOps>");
    fs::write(population_dir.join("000000 [Demands].xml"), xml).unwrap();
    let texts_dir = temp.path().join("texts");
    write_texts(&texts_dir);
    let res = shipped_root().join("res");
    if !res.is_dir() {
        return;
    }
    let layout = DemandLayout::new(&app);
    let resources = Resources::discover(
        None,
        Some(&res),
        Some(&app.join("EditorFiles")),
        Some(&texts_dir),
        Some(&app),
    );
    let mut panel = DemandPreviewPanel::open(
        std::ptr::null_mut(),
        Lang::English,
        &resources,
        &layout,
        "0",
        None,
    )
    .unwrap();
    let report = panel.update_population("15000000").unwrap();
    assert_eq!(report.basics, 26);
    assert_eq!(report.luxuries, 25);
    assert_eq!(report.overflow_basics, 2);
    assert_eq!(report.overflow_luxuries, 1);
    assert_eq!(panel.basic_buttons()[0].product.as_deref(), Some("3000"));
    assert_eq!(panel.basic_buttons()[23].product.as_deref(), Some("3023"));
    assert_eq!(panel.luxury_buttons()[23].product.as_deref(), Some("4023"));
    assert_eq!(
        panel.basic_buttons()[0].tooltip,
        "3000\r\nGUID: 3000\r\n+1 Residents"
    );

    // compose_button_image resizes both layers to 40×40 and blends.
    let background = RgbaImage::from_pixel(10, 10, Rgba([10, 20, 30, 255]));
    let front = RgbaImage::from_pixel(4, 4, Rgba([200, 0, 0, 255]));
    let composed = compose_button_image(&background, &front);
    assert_eq!(composed.dimensions(), (40, 40));
    assert_eq!(composed.get_pixel(20, 20).0, [200, 0, 0, 255]);
    let half = RgbaImage::from_pixel(2, 2, Rgba([200, 0, 0, 128]));
    let blended = compose_button_image(&background, &half);
    let pixel = blended.get_pixel(5, 5).0;
    assert!(pixel[0] > 90 && pixel[0] < 130, "{pixel:?}");
    assert!(pixel[1] > 5 && pixel[1] < 20, "{pixel:?}");
    assert_eq!(pixel[3], 255);
}

// ===========================================================================
// Events / close / blocking helper
// ===========================================================================

#[test]
fn panel_close_button_esc_window_close_and_blocking_error() {
    let Some(fixture) = fixture() else {
        return;
    };
    let mut panel = DemandPreviewPanel::open(
        std::ptr::null_mut(),
        Lang::English,
        &fixture.resources,
        &fixture.layout,
        "120020",
        None,
    )
    .unwrap();
    assert!(!panel.done());
    // Other clicks are ignored.
    assert!(!click(&mut panel, "$DEMANDSBASICS[0]"));
    assert!(!panel.done());
    // $BTCLOSEDEMANDPREVIEW (CHECKDEMANDPREVIEW 74926–74936).
    assert!(click(&mut panel, "$BTCLOSEDEMANDPREVIEW"));
    assert!(panel.done());

    // Window close and Esc also finish the panel.
    let mut esc = DemandPreviewPanel::open(
        std::ptr::null_mut(),
        Lang::English,
        &fixture.resources,
        &fixture.layout,
        "120020",
        None,
    )
    .unwrap();
    let button_hwnd = esc.form.hwnd_by_var("$DEMANDSBASICS[0]").unwrap() as isize;
    assert!(esc.is_panel_event(&UiEvent::Key {
        vk: VK_ESCAPE,
        ctrl: false,
        window: button_hwnd,
    }));
    assert!(!esc.is_panel_event(&UiEvent::Key {
        vk: VK_ESCAPE,
        ctrl: false,
        window: 0x1234_5678,
    }));
    // Esc pressed in another window (e.g. the Product editor) is ignored.
    assert!(!esc.handle_event(UiEvent::Key {
        vk: VK_ESCAPE,
        ctrl: false,
        window: 0x1234_5678,
    }));
    // Esc on a demand button or on the panel itself finishes the panel.
    assert!(esc.handle_event(UiEvent::Key {
        vk: VK_ESCAPE,
        ctrl: false,
        window: button_hwnd,
    }));
    assert!(esc.done());

    let mut esc_panel = DemandPreviewPanel::open(
        std::ptr::null_mut(),
        Lang::English,
        &fixture.resources,
        &fixture.layout,
        "120020",
        None,
    )
    .unwrap();
    let hwnd = esc_panel.form.hwnd as isize;
    assert!(esc_panel.handle_event(UiEvent::Key {
        vk: VK_ESCAPE,
        ctrl: false,
        window: hwnd,
    }));
    assert!(esc_panel.done());

    let mut closed = DemandPreviewPanel::open(
        std::ptr::null_mut(),
        Lang::English,
        &fixture.resources,
        &fixture.layout,
        "120020",
        None,
    )
    .unwrap();
    let hwnd = closed.form.hwnd as isize;
    assert!(closed.handle_event(UiEvent::Close { window: hwnd }));
    assert!(closed.done());

    // Wrong event code / wrong window are ignored; programmatic close works.
    let mut other = DemandPreviewPanel::open(
        std::ptr::null_mut(),
        Lang::English,
        &fixture.resources,
        &fixture.layout,
        "120020",
        None,
    )
    .unwrap();
    let close_id = other
        .form
        .control_id_for_var("$BTCLOSEDEMANDPREVIEW")
        .unwrap();
    let hwnd = other.form.hwnd as isize;
    assert!(!other.handle_event(UiEvent::Command {
        window: hwnd,
        id: close_id,
        code: 1,
    }));
    assert!(!other.handle_event(UiEvent::Command {
        window: 0,
        id: close_id,
        code: 0,
    }));
    assert!(!other.done());
    other.close();
    assert!(other.done());

    // Blocking helper propagates open errors (Temp/Population is a file).
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path().join("ModTool");
    fs::create_dir_all(app.join("EditorFiles/Population")).unwrap();
    fs::create_dir_all(app.join("Temp")).unwrap();
    fs::write(app.join("Temp/Population"), b"not a directory").unwrap();
    let layout = DemandLayout::new(&app);
    let result = run_demand_preview(
        std::ptr::null_mut(),
        Lang::English,
        &fixture.resources,
        &layout,
        "120020",
        None,
    );
    assert!(result.is_err());
}
