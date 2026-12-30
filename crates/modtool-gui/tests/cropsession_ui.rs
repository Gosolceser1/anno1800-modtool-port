//! Tests for the native `CROPSESSIONSHOT` tool (F61): generated inventory,
//! real Win32 form, crop geometry, preview images, region/layout selection,
//! Replace into a temporary sessions tree, `mapshot.bmp`, Esc/Enter/Close and
//! the shipped-tree guard.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use image::{ImageFormat, Rgba, RgbaImage};
use modtool_features::worldmap::{SessionRegion, WorldMapLayout, session_shot_crop};
use modtool_gui::cropsession_ui::{
    APP_TEMP_DIR, CropSessionDialog, CropSessionOptions, MAPSHOT_FILE, PREVIEW_SIZE, SessionShot,
    blend_preview_images, crop_session_shot,
};
use modtool_gui::form::Lang;
use modtool_gui::form_data_extra::form;
use modtool_gui::native::{NativeForm, UiEvent, inspect, offscreen_ui_enabled};
use modtool_gui::resources::Resources;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetClientRect, GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW,
    GetWindowTextW, SendMessageW,
};

const LVM_GETCOLUMNWIDTH: u32 = 0x101D;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn shipped_modtool() -> PathBuf {
    workspace_root().join("ModTool_5.5/ModTool")
}

fn shipped_res() -> PathBuf {
    shipped_modtool().join("res")
}

fn save_png(path: &Path, image: &RgbaImage) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    image
        .save_with_format(path, ImageFormat::Png)
        .unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
}

fn solid(width: u32, height: u32, rgb: [u8; 3]) -> RgbaImage {
    RgbaImage::from_pixel(width, height, Rgba([rgb[0], rgb[1], rgb[2], 255]))
}

/// Synthetic 2560×1440 desktop: blue with a red session-card crop region and a
/// green marker in its top-left corner.
fn synthetic_source() -> RgbaImage {
    let mut image = solid(2560, 1440, [0, 0, 255]);
    let crop = session_shot_crop(2560.0, 1440.0);
    for y in crop.top as u32..crop.bottom as u32 {
        for x in crop.left as u32..crop.right as u32 {
            image.put_pixel(x, y, Rgba([255, 0, 0, 255]));
        }
    }
    for y in crop.top as u32..crop.top as u32 + 40 {
        for x in 0..40 {
            image.put_pixel(x, y, Rgba([0, 255, 0, 255]));
        }
    }
    image
}

struct Fixture {
    _temp: tempfile::TempDir,
    app: PathBuf,
    game: PathBuf,
    sessions: PathBuf,
    temp_dir: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().expect("tempdir");
        let app = temp.path().join("app");
        let game = temp.path().join("game");
        let layout = WorldMapLayout::new(&game, &app);
        let sessions = layout.res_sessions_dir();
        fs::create_dir_all(sessions.join("Moderate")).unwrap();
        fs::create_dir_all(sessions.join("Colony01")).unwrap();
        fs::create_dir_all(sessions.join("Arctic")).unwrap();
        fs::create_dir_all(sessions.join("Africa")).unwrap();
        // Moderate: default layout (excluded) + two offered layouts.
        fs::write(sessions.join("Moderate/Moderate.a7tinfo"), "default").unwrap();
        fs::write(sessions.join("Moderate/Bermudas.a7tinfo"), "bermudas").unwrap();
        fs::write(sessions.join("Moderate/NoPreview.a7tinfo"), "nopreview").unwrap();
        save_png(
            &sessions.join("Moderate/Bermudas.png"),
            &solid(100, 80, [0, 255, 0]),
        );
        // Colony01.
        fs::write(sessions.join("Colony01/Colony01.a7tinfo"), "default").unwrap();
        fs::write(sessions.join("Colony01/Cuba Libre.a7tinfo"), "cuba").unwrap();
        save_png(
            &sessions.join("Colony01/Cuba Libre.png"),
            &solid(100, 80, [0, 255, 0]),
        );
        // Africa: one layout, no preview yet.
        fs::write(sessions.join("Africa/Aghuna.a7tinfo"), "aghuna").unwrap();
        let temp_dir = temp.path().join("Temp");
        Self {
            _temp: temp,
            app,
            game,
            sessions,
            temp_dir,
        }
    }

    fn layout(&self) -> WorldMapLayout {
        WorldMapLayout::new(&self.game, &self.app)
    }

    fn resources(&self) -> Resources {
        let res = shipped_res();
        Resources::discover(None, Some(&res), None, None, Some(&self.app))
    }

    fn options(&self, source: &RgbaImage) -> CropSessionOptions {
        let mut options = CropSessionOptions::new(self.layout()).with_image(source.clone());
        options.temp_dir = Some(self.temp_dir.clone());
        options.editor_origin = Some((0, 0));
        options
    }
}

fn hwnd_text(hwnd: HWND) -> String {
    let len = unsafe { GetWindowTextLengthW(hwnd) };
    if len <= 0 {
        return String::new();
    }
    let mut buffer = vec![0u16; len as usize + 1];
    let copied = unsafe { GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..copied.max(0) as usize])
}

fn instance_text(form: &NativeForm, instance: &str) -> String {
    form.hwnd_by_instance(instance)
        .map(hwnd_text)
        .unwrap_or_else(|| panic!("{instance} missing"))
}

fn client_size(hwnd: HWND) -> (i32, i32) {
    let mut rect = RECT::default();
    unsafe {
        GetClientRect(hwnd, &mut rect);
    }
    (rect.right - rect.left, rect.bottom - rect.top)
}

fn window_pos(hwnd: HWND) -> (i32, i32, i32, i32) {
    let mut rect = RECT::default();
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

#[test]
fn f61_spec_and_real_win32_form_english_and_german() {
    let spec = form("F61").expect("F61 registered");
    assert_eq!(spec.id, "F61");
    assert_eq!(spec.function, "CROPSESSIONSHOT");
    assert_eq!(spec.kind, "dialog_tool");
    assert_eq!(spec.inventory_total, 21);
    assert_eq!(spec.controls.len(), 17);
    assert_eq!(spec.skipped.len(), 4);
    assert!(spec.skipped.iter().all(|row| row.kind == "ListViewItem"));
    assert_eq!(spec.menus.len(), 0);
    assert_eq!(spec.secondary_windows.len(), 0);
    assert_eq!(spec.window.width, 870);
    assert_eq!(spec.window.height, 360);
    assert_eq!(spec.window.style, 0x8000_0000);
    assert_eq!(spec.window.exstyle, 0x0008_0000);
    assert_eq!(spec.window.color_key, 0x00FF_00FF);
    assert_eq!(spec.window.background, 0x00DA_CFA7);
    assert_eq!(spec.window.source_line, 77910);

    let by_var = |var: &str| {
        spec.controls
            .iter()
            .find(|control| control.var == var)
            .unwrap_or_else(|| panic!("{var} exists"))
    };
    let by_instance = |instance: &str| {
        spec.controls
            .iter()
            .find(|control| control.instance == instance)
            .unwrap_or_else(|| panic!("{instance} exists"))
    };
    let save_label = by_instance("F61-I0005");
    assert_eq!(save_label.text_en, "Save screenshot to layout");
    assert_eq!(save_label.text_de, "Screenshot als Layout speichern");
    assert_eq!(save_label.font.pt, 11.0);
    assert_eq!(save_label.font.weight, 800);
    let moderate = by_var("$SG_RADIOOLDWORLD");
    assert_eq!(moderate.text_en, "Moderate");
    assert_eq!(moderate.text_de, "Alte Welt");
    assert!(moderate.checked);
    let colony = by_var("$SG_RADIONEWWORLD");
    assert_eq!(colony.text_en, "Colony01");
    assert_eq!(colony.text_de, "Neue Welt");
    assert_eq!(by_var("$SG_RADIOARCTIC").text_de, "Arktis");
    assert_eq!(by_var("$SG_RADIOAFRICA").text_de, "Enbesa");
    let select_label = by_instance("F61-I0010");
    assert_eq!(select_label.text_en, "Select layout");
    assert_eq!(select_label.text_de, "Layout wählen");
    let ok = by_var("$SG__OK");
    assert_eq!(ok.text_en, "Replace");
    assert_eq!(ok.text_de, "Ersetze");
    assert_eq!(ok.bg, 10_547_360);
    let cancel = by_var("$SG__NO");
    assert_eq!(cancel.text_en, "Cancel");
    assert_eq!(cancel.text_de, "Abbruch");
    assert_eq!(cancel.bg, 15_769_760);
    let list = by_var("$SG_LLAYOUT");
    assert_eq!(list.text_en, "Layout");
    assert_eq!(list.bg, 14_340_007);
    assert_eq!(
        (list.rect.x, list.rect.y, list.rect.w, list.rect.h),
        (16, 130, 268, 174)
    );
    let new_preview = by_var("$SG_PLAYOUT");
    assert_eq!(new_preview.image, "mapshot.bmp");
    assert_eq!(
        (
            new_preview.rect.x,
            new_preview.rect.y,
            new_preview.rect.w,
            new_preview.rect.h
        ),
        (316, 36, 268, 268)
    );
    let old_preview = by_var("$SG_PLAYOUTOLD");
    assert_eq!(
        (
            old_preview.rect.x,
            old_preview.rect.y,
            old_preview.rect.w,
            old_preview.rect.h
        ),
        (586, 36, 268, 268)
    );
    let old_label = by_instance("F61-I0016");
    assert_eq!(old_label.text_en, "Old preview to be replaced");
    assert_eq!(old_label.text_de, "Altes, zu ersetzendes Layout");

    let fixture = Fixture::new();
    let resources = fixture.resources();
    let source = synthetic_source();
    let options = fixture.options(&source);
    let dialog = CropSessionDialog::open(std::ptr::null_mut(), Lang::English, &resources, &options)
        .expect("F61 opens");
    let hwnd = dialog.form.hwnd;
    assert_eq!(client_size(hwnd), (870, 360));
    // Source offset (365, 166) on a 1600×692 editor origin; with
    // MODTOOL_OFFSCREEN_UI=1 the shown window is parked at (-32000, -32000)
    // while keeping its 870×360 size.
    if offscreen_ui_enabled() {
        assert_eq!(window_pos(hwnd), (-32_000, -32_000, 870, 360));
    } else {
        assert_eq!(window_pos(hwnd), (365, 166, 870, 360));
    }
    let exstyle = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 };
    assert_eq!(exstyle & 0x0008_0000, 0x0008_0000);
    assert_eq!(hwnd_text(hwnd), "");
    let children = inspect::children(hwnd);
    let mut by_class: BTreeMap<String, usize> = BTreeMap::new();
    for child in &children {
        *by_class.entry(child.class.clone()).or_default() += 1;
    }
    assert_eq!(children.len(), 18, "{by_class:?}"); // 17 controls + SysHeader32
    assert_eq!(by_class.get("Static").copied(), Some(8));
    assert_eq!(by_class.get("Button").copied(), Some(8));
    assert_eq!(by_class.get("SysListView32").copied(), Some(1));
    assert_eq!(by_class.get("SysHeader32").copied(), Some(1));

    assert_eq!(
        instance_text(&dialog.form, "F61-I0005"),
        "Save screenshot to layout"
    );
    assert_eq!(instance_text(&dialog.form, "F61-I0010"), "Select layout");
    assert_eq!(instance_text(&dialog.form, "F61-I0014"), "New preview");
    assert_eq!(
        instance_text(&dialog.form, "F61-I0016"),
        "Old preview to be replaced"
    );
    assert_eq!(dialog.form.text("$SG__OK"), "Replace");
    assert_eq!(dialog.form.text("$SG__NO"), "Cancel");
    assert_eq!(dialog.form.text("$SG_RADIOOLDWORLD"), "Moderate");
    assert_eq!(dialog.form.text("$SG_RADIONEWWORLD"), "Colony01");
    assert_eq!(dialog.form.text("$SG_RADIOARCTIC"), "Arctic");
    assert_eq!(dialog.form.text("$SG_RADIOAFRICA"), "Africa");
    assert!(dialog.form.is_checked("$SG_RADIOOLDWORLD"));
    assert!(!dialog.form.is_checked("$SG_RADIONEWWORLD"));
    assert!(!dialog.form.is_checked("$SG_RADIOARCTIC"));
    assert!(!dialog.form.is_checked("$SG_RADIOAFRICA"));

    // Default region, NEWSESSIONFILL rows (default layout excluded), row 0
    // selected, old preview loaded.
    assert_eq!(dialog.current_region, SessionRegion::Moderate);
    assert_eq!(
        dialog.layouts,
        vec!["Bermudas".to_owned(), "NoPreview".to_owned()]
    );
    assert_eq!(dialog.form.listview_count("$SG_LLAYOUT"), 2);
    assert_eq!(dialog.form.listview_cell("$SG_LLAYOUT", 0, 0), "Bermudas");
    assert_eq!(dialog.form.listview_cell("$SG_LLAYOUT", 1, 0), "NoPreview");
    let list_hwnd = dialog.form.hwnd_by_var("$SG_LLAYOUT").unwrap();
    let width = unsafe { SendMessageW(list_hwnd, LVM_GETCOLUMNWIDTH, 0, 0) };
    assert_eq!(width, 300);
    assert_eq!(dialog.form.listview_selected("$SG_LLAYOUT"), Some(0));
    assert_eq!(dialog.selected_layout.as_deref(), Some("Bermudas"));
    assert_eq!(
        dialog.old_preview_path,
        Some(fixture.sessions.join("Moderate/Bermudas.png"))
    );
    assert!(dialog.old_preview_loaded);
    assert!(dialog.old_preview_bitmap_set);
    assert!(dialog.new_preview_bitmap_set);

    // Cropped thumbnail + mapshot.bmp.
    assert_eq!(dialog.shot.image.dimensions(), (PREVIEW_SIZE, PREVIEW_SIZE));
    assert_eq!(dialog.shot.crop, session_shot_crop(2560.0, 1440.0));
    let bmp_path = fixture.temp_dir.join(MAPSHOT_FILE);
    assert_eq!(dialog.preview_bmp_path.as_ref(), Some(&bmp_path));
    assert!(bmp_path.is_file());
    let bmp = image::ImageReader::open(&bmp_path)
        .unwrap()
        .with_guessed_format()
        .unwrap()
        .decode()
        .unwrap()
        .to_rgba8();
    assert_eq!(bmp.dimensions(), (PREVIEW_SIZE, PREVIEW_SIZE));
    let center = bmp.get_pixel(134, 134).0;
    assert!(
        center[0] > 200 && center[1] < 60 && center[2] < 60,
        "{center:?}"
    );
    drop(dialog);

    // German captions from the F61 table.
    let dialog = CropSessionDialog::open(std::ptr::null_mut(), Lang::German, &resources, &options)
        .expect("F61 opens in German");
    assert_eq!(dialog.form.lang, Lang::German);
    assert_eq!(
        instance_text(&dialog.form, "F61-I0005"),
        "Screenshot als Layout speichern"
    );
    assert_eq!(instance_text(&dialog.form, "F61-I0010"), "Layout wählen");
    assert_eq!(instance_text(&dialog.form, "F61-I0006"), "Alte Welt");
    assert_eq!(instance_text(&dialog.form, "F61-I0007"), "Neue Welt");
    assert_eq!(instance_text(&dialog.form, "F61-I0008"), "Arktis");
    assert_eq!(instance_text(&dialog.form, "F61-I0009"), "Enbesa");
    assert_eq!(dialog.form.text("$SG__OK"), "Ersetze");
    assert_eq!(dialog.form.text("$SG__NO"), "Abbruch");
}

#[test]
fn crop_selection_region_switch_and_replace_into_temp_dir() {
    let fixture = Fixture::new();
    let resources = fixture.resources();
    let source = synthetic_source();
    let options = fixture.options(&source);
    let mut dialog =
        CropSessionDialog::open(std::ptr::null_mut(), Lang::English, &resources, &options)
            .expect("F61 opens");

    // Selecting a layout without a preview PNG: path recorded, not loaded.
    assert!(dialog.test_select_layout(1));
    assert_eq!(dialog.selected_layout.as_deref(), Some("NoPreview"));
    assert_eq!(
        dialog.old_preview_path,
        Some(fixture.sessions.join("Moderate/NoPreview.png"))
    );
    assert!(!dialog.old_preview_loaded);
    assert!(dialog.test_select_layout(0));
    assert!(dialog.old_preview_loaded);

    // Replace the existing Bermudas.png (was a 100×80 green preview).
    assert!(dialog.test_click("$SG__OK"));
    assert!(dialog.done && !dialog.cancelled);
    let result = dialog.result.take().expect("replace result");
    assert_eq!(result.region, SessionRegion::Moderate);
    assert_eq!(result.layout, "Bermudas");
    assert_eq!(
        result.saved_path,
        fixture.sessions.join("Moderate/Bermudas.png")
    );
    assert!(result.replaced_existing);
    assert_eq!(
        result.preview_bmp,
        Some(fixture.temp_dir.join(MAPSHOT_FILE))
    );
    let saved = image::ImageReader::open(&result.saved_path)
        .unwrap()
        .with_guessed_format()
        .unwrap()
        .decode()
        .unwrap()
        .to_rgba8();
    assert_eq!(saved.dimensions(), (PREVIEW_SIZE, PREVIEW_SIZE));
    assert_eq!(saved, dialog.shot.image);
    let report = result.report();
    assert!(report.contains("cropsessionshot_ok: true"), "{report}");
    assert!(
        report.contains("cropsessionshot_region: Moderate"),
        "{report}"
    );
    assert!(
        report.contains("cropsessionshot_window_activation: inert"),
        "{report}"
    );
    assert!(!report.contains("not_ported"), "{report}");
    drop(dialog);

    // Replace a missing preview: replaced_existing == false.
    let mut dialog =
        CropSessionDialog::open(std::ptr::null_mut(), Lang::English, &resources, &options)
            .expect("F61 opens");
    assert!(dialog.test_select_layout(1));
    assert!(dialog.test_click("$SG__OK"));
    let result = dialog.result.take().expect("NoPreview replace");
    assert_eq!(result.layout, "NoPreview");
    assert!(!result.replaced_existing);
    assert!(result.saved_path.is_file());
    let saved = image::ImageReader::open(&result.saved_path)
        .unwrap()
        .with_guessed_format()
        .unwrap()
        .decode()
        .unwrap()
        .to_rgba8();
    assert_eq!(saved.dimensions(), (PREVIEW_SIZE, PREVIEW_SIZE));
    drop(dialog);

    // Region radio switch: Colony01 refreshes the list + old preview.
    let mut dialog =
        CropSessionDialog::open(std::ptr::null_mut(), Lang::English, &resources, &options)
            .expect("F61 opens");
    assert!(!dialog.test_click("$SG_RADIONEWWORLD"));
    assert_eq!(dialog.current_region, SessionRegion::Colony01);
    assert!(!dialog.form.is_checked("$SG_RADIOOLDWORLD"));
    assert!(dialog.form.is_checked("$SG_RADIONEWWORLD"));
    assert!(!dialog.form.is_checked("$SG_RADIOARCTIC"));
    assert!(!dialog.form.is_checked("$SG_RADIOAFRICA"));
    assert_eq!(dialog.layouts, vec!["Cuba Libre".to_owned()]);
    assert_eq!(dialog.form.listview_count("$SG_LLAYOUT"), 1);
    assert_eq!(dialog.form.listview_cell("$SG_LLAYOUT", 0, 0), "Cuba Libre");
    assert_eq!(dialog.form.listview_selected("$SG_LLAYOUT"), Some(0));
    assert_eq!(dialog.selected_layout.as_deref(), Some("Cuba Libre"));
    assert_eq!(
        dialog.old_preview_path,
        Some(fixture.sessions.join("Colony01/Cuba Libre.png"))
    );
    assert!(dialog.old_preview_loaded);
    assert!(dialog.test_click("$SG__OK"));
    let result = dialog.result.take().expect("Colony01 replace");
    assert_eq!(result.region, SessionRegion::Colony01);
    assert_eq!(result.layout, "Cuba Libre");
    assert_eq!(
        result.saved_path,
        fixture.sessions.join("Colony01/Cuba Libre.png")
    );
    assert!(result.replaced_existing);
    let saved = image::ImageReader::open(&result.saved_path)
        .unwrap()
        .with_guessed_format()
        .unwrap()
        .decode()
        .unwrap()
        .to_rgba8();
    assert_eq!(saved.dimensions(), (PREVIEW_SIZE, PREVIEW_SIZE));
    drop(dialog);

    // Arctic has no layouts: empty list, Replace does nothing (stays open).
    let mut dialog =
        CropSessionDialog::open(std::ptr::null_mut(), Lang::English, &resources, &options)
            .expect("F61 opens");
    assert!(!dialog.test_click("$SG_RADIOARCTIC"));
    assert_eq!(dialog.current_region, SessionRegion::Arctic);
    assert!(dialog.layouts.is_empty());
    assert_eq!(dialog.form.listview_count("$SG_LLAYOUT"), 0);
    assert_eq!(dialog.selected_layout, None);
    assert_eq!(dialog.old_preview_path, None);
    assert!(!dialog.old_preview_loaded);
    assert!(!dialog.test_click("$SG__OK"));
    assert!(!dialog.done);
    assert!(dialog.result.is_none());
    assert!(dialog.take_notices().is_empty());
    // Africa is refreshed from disk.
    assert!(!dialog.test_click("$SG_RADIOAFRICA"));
    assert_eq!(dialog.layouts, vec!["Aghuna".to_owned()]);
    assert_eq!(dialog.selected_layout.as_deref(), Some("Aghuna"));
    assert!(!dialog.old_preview_loaded);
    assert!(dialog.test_click("$SG__OK"));
    let result = dialog.result.take().expect("Africa replace");
    assert_eq!(result.region, SessionRegion::Africa);
    assert_eq!(result.layout, "Aghuna");
    assert!(!result.replaced_existing);
    assert_eq!(
        result.saved_path,
        fixture.sessions.join("Africa/Aghuna.png")
    );
}

#[test]
fn crop_geometry_keys_notify_and_shipped_tree_guard() {
    // Pure crop geometry + resize.
    let source = synthetic_source();
    let shot = SessionShot::from_source(&source).expect("session shot");
    let crop = session_shot_crop(2560.0, 1440.0);
    assert_eq!(
        (crop.left, crop.top, crop.right, crop.bottom),
        (0.0, 1086.0, 310.0, 1386.0)
    );
    assert_eq!((crop.width, crop.height), (310.0, 300.0));
    assert_eq!((crop.target_width, crop.target_height), (268, 268));
    assert_eq!(shot.crop, crop);
    assert_eq!(shot.image.dimensions(), (268, 268));
    let center = shot.image.get_pixel(134, 134).0;
    assert!(
        center[0] > 200 && center[1] < 60 && center[2] < 60,
        "{center:?}"
    );
    let corner = shot.image.get_pixel(2, 2).0;
    assert!(corner[1] > 180 && corner[0] < 80, "{corner:?}");
    assert_eq!(crop_session_shot(&source).expect("crop"), shot.image);
    // Scaled desktop geometry used for 1920×1080 sources.
    let small = solid(1920, 1080, [12, 34, 56]);
    let small_shot = SessionShot::from_source(&small).expect("small shot");
    assert!((small_shot.crop.top - 814.5).abs() < 1e-9);
    assert!((small_shot.crop.right - 232.5).abs() < 1e-9);
    assert!((small_shot.crop.height - 225.0).abs() < 1e-9);
    assert_eq!(small_shot.image.dimensions(), (268, 268));

    let fixture = Fixture::new();
    let resources = fixture.resources();
    let source = synthetic_source();
    let options = fixture.options(&source);

    // Esc cancels.
    let mut dialog =
        CropSessionDialog::open(std::ptr::null_mut(), Lang::English, &resources, &options)
            .expect("F61 opens");
    assert!(dialog.test_key(0x1B));
    assert!(dialog.done && dialog.cancelled && dialog.result.is_none());
    drop(dialog);

    // Cancel button cancels.
    let mut dialog =
        CropSessionDialog::open(std::ptr::null_mut(), Lang::English, &resources, &options)
            .expect("F61 opens");
    assert!(dialog.test_click("$SG__NO"));
    assert!(dialog.done && dialog.cancelled && dialog.result.is_none());
    drop(dialog);

    // WM_CLOSE cancels.
    let mut dialog =
        CropSessionDialog::open(std::ptr::null_mut(), Lang::English, &resources, &options)
            .expect("F61 opens");
    let hwnd = dialog.form.hwnd as isize;
    assert!(dialog.handle_event(UiEvent::Close { window: hwnd }));
    assert!(dialog.done && dialog.cancelled && dialog.result.is_none());
    drop(dialog);

    // Enter triggers Replace (port addition).
    let mut dialog =
        CropSessionDialog::open(std::ptr::null_mut(), Lang::English, &resources, &options)
            .expect("F61 opens");
    assert!(dialog.test_key(0x0D));
    assert!(dialog.done && !dialog.cancelled);
    let result = dialog.result.take().expect("Enter replace");
    assert_eq!(result.layout, "Bermudas");
    drop(dialog);

    // ListView LVN_ITEMCHANGED updates the old preview selection.
    let mut dialog =
        CropSessionDialog::open(std::ptr::null_mut(), Lang::English, &resources, &options)
            .expect("F61 opens");
    dialog.form.listview_select("$SG_LLAYOUT", 1);
    let hwnd = dialog.form.hwnd as isize;
    let list_id = dialog.form.control_id_for_var("$SG_LLAYOUT").unwrap();
    assert!(!dialog.handle_event(UiEvent::Notify {
        window: hwnd,
        id: list_id,
        code: (-101i32) as u32,
    }));
    assert_eq!(dialog.selected_layout.as_deref(), Some("NoPreview"));
    assert_eq!(
        dialog.old_preview_path,
        Some(fixture.sessions.join("Moderate/NoPreview.png"))
    );
    assert!(!dialog.old_preview_loaded);
    dialog.form.listview_select("$SG_LLAYOUT", 0);
    assert!(!dialog.handle_event(UiEvent::Notify {
        window: hwnd,
        id: list_id,
        code: (-2i32) as u32,
    }));
    assert_eq!(dialog.selected_layout.as_deref(), Some("Bermudas"));
    assert!(dialog.old_preview_loaded);
    drop(dialog);

    // The shipped read-only tree is refused (app dir inside ModTool_5.5).
    let shipped = shipped_modtool();
    if shipped.is_dir() {
        let guard_layout = WorldMapLayout::new(&fixture.game, &shipped);
        let mut guard = CropSessionOptions::new(guard_layout).with_image(source);
        guard.editor_origin = Some((0, 0));
        let error =
            CropSessionDialog::open(std::ptr::null_mut(), Lang::English, &resources, &guard)
                .err()
                .expect("shipped tree refused");
        assert!(error.contains("read-only shipped ModTool tree"), "{error}");
    }
}

/// `res/bt_empty.bmp` decoded and Catmull-Rom resized to 268×268 exactly like
/// the dialog's `CONTROLSETIMAGE` backdrop (`_GDIBLENDIMAGESGETBITMAP`,
/// 43666–43681).
fn shipped_backdrop() -> RgbaImage {
    let path = shipped_res().join("bt_empty.bmp");
    let decoded = image::ImageReader::open(&path)
        .expect("open bt_empty.bmp")
        .with_guessed_format()
        .expect("guess bt_empty.bmp format")
        .decode()
        .expect("decode bt_empty.bmp")
        .to_rgba8();
    if decoded.width() == PREVIEW_SIZE && decoded.height() == PREVIEW_SIZE {
        decoded
    } else {
        image::imageops::resize(
            &decoded,
            PREVIEW_SIZE,
            PREVIEW_SIZE,
            image::imageops::FilterType::CatmullRom,
        )
    }
}

#[test]
fn old_preview_blends_over_bt_empty_backdrop_and_sets_bitmaps() {
    // Pure `_GDIBLENDIMAGESGETBITMAP` composition: resized front over resized
    // back with GDI+ source-over alpha.
    let front = RgbaImage::from_pixel(268, 268, Rgba([255, 0, 0, 128]));
    let back = solid(30, 21, [0, 0, 255]);
    let blended = blend_preview_images(&front, &back);
    assert_eq!(blended.dimensions(), (PREVIEW_SIZE, PREVIEW_SIZE));
    assert_eq!(blended.get_pixel(134, 134).0, [128, 0, 127, 255]);
    // Fully transparent front leaves the opaque backdrop untouched.
    let clear = RgbaImage::from_pixel(268, 268, Rgba([10, 20, 30, 0]));
    let blended = blend_preview_images(&clear, &back);
    assert_eq!(blended.get_pixel(0, 0).0, [0, 0, 255, 255]);
    // Opaque front replaces the backdrop completely.
    let opaque = RgbaImage::from_pixel(268, 268, Rgba([0, 255, 0, 255]));
    let blended = blend_preview_images(&opaque, &back);
    assert_eq!(blended.get_pixel(12, 34).0, [0, 255, 0, 255]);
    // Front and back are resized to 268×268 before compositing.
    let small_front = solid(100, 80, [255, 255, 0]);
    let blended = blend_preview_images(&small_front, &back);
    assert_eq!(blended.dimensions(), (PREVIEW_SIZE, PREVIEW_SIZE));
    assert_eq!(blended.get_pixel(267, 267).0, [255, 255, 0, 255]);

    // Dialog: the old preview PNG (with alpha) is blended over the shipped
    // res/bt_empty.bmp backdrop and installed through set_image_rgba.
    let fixture = Fixture::new();
    let resources = fixture.resources();
    let backdrop = shipped_backdrop();
    let mut old_front = RgbaImage::from_pixel(268, 268, Rgba([0, 0, 0, 0]));
    for y in 0..268 {
        for x in 0..268 {
            if x < 134 {
                old_front.put_pixel(x, y, Rgba([255, 0, 0, 128]));
            } else {
                old_front.put_pixel(x, y, Rgba([0, 255, 0, 255]));
            }
        }
    }
    save_png(&fixture.sessions.join("Moderate/Bermudas.png"), &old_front);
    let source = synthetic_source();
    let options = fixture.options(&source);
    let mut dialog =
        CropSessionDialog::open(std::ptr::null_mut(), Lang::English, &resources, &options)
            .expect("F61 opens");
    assert!(dialog.old_preview_loaded);
    assert!(dialog.old_preview_bitmap_set);
    assert!(dialog.new_preview_bitmap_set);
    assert!(dialog.form.image_bitmap_handle("$SG_PLAYOUT").is_some());
    assert!(dialog.form.image_bitmap_handle("$SG_PLAYOUTOLD").is_some());

    let expected = blend_preview_images(&old_front, &backdrop);
    for (x, y) in [(10, 10), (133, 200), (134, 10), (200, 260), (267, 267)] {
        assert_eq!(
            dialog.form.image_pixel("$SG_PLAYOUTOLD", x, y),
            Some(expected.get_pixel(x, y).0),
            "old preview pixel ({x},{y})"
        );
    }
    // Left half: translucent red blended onto the backdrop, now opaque.
    let pixel = dialog.form.image_pixel("$SG_PLAYOUTOLD", 10, 10).unwrap();
    assert_eq!(pixel[3], 255);
    assert_ne!(pixel, [255, 0, 0, 128]);
    assert_ne!(pixel, [255, 0, 0, 255]);
    // Right half: opaque green from the preview.
    assert_eq!(
        dialog.form.image_pixel("$SG_PLAYOUTOLD", 200, 10),
        Some([0, 255, 0, 255])
    );
    // New preview shows the cropped shot directly (plain GUICtrlSetImage at
    // 77937, no CONTROLSETIMAGE backdrop blend; center is opaque red).
    let new_pixel = dialog.form.image_pixel("$SG_PLAYOUT", 134, 134).unwrap();
    assert!(
        new_pixel[0] > 200 && new_pixel[1] < 60 && new_pixel[2] < 60,
        "{new_pixel:?}"
    );
    assert_eq!(new_pixel[3], 255);

    // Layout without preview PNG: the bt_empty.bmp backdrop alone.
    assert!(dialog.test_select_layout(1));
    assert!(!dialog.old_preview_loaded);
    assert!(dialog.old_preview_bitmap_set);
    for (x, y) in [(0, 0), (10, 10), (134, 134), (267, 267)] {
        assert_eq!(
            dialog.form.image_pixel("$SG_PLAYOUTOLD", x, y),
            Some(backdrop.get_pixel(x, y).0),
            "fallback backdrop pixel ({x},{y})"
        );
    }
}

#[test]
fn mapshot_bmp_defaults_to_app_temp_and_guards_shipped_tree() {
    let fixture = Fixture::new();
    let resources = fixture.resources();
    let source = synthetic_source();
    let mut options = CropSessionOptions::new(fixture.layout()).with_image(source);
    options.editor_origin = Some((0, 0));
    assert_eq!(options.temp_dir, None);
    assert_eq!(
        options.resolved_temp_dir(),
        fixture.app.join(APP_TEMP_DIR),
        "$APPTEMP defaults to @ScriptDir\\Temp (38544)"
    );
    let expected_bmp = fixture.app.join(APP_TEMP_DIR).join(MAPSHOT_FILE);
    assert!(!expected_bmp.exists());
    let mut dialog =
        CropSessionDialog::open(std::ptr::null_mut(), Lang::English, &resources, &options)
            .expect("F61 opens with default $APPTEMP");
    assert_eq!(dialog.preview_bmp_path.as_ref(), Some(&expected_bmp));
    assert!(
        expected_bmp.is_file(),
        "mapshot.bmp written to <app>/Temp by default"
    );
    let bmp = image::ImageReader::open(&expected_bmp)
        .unwrap()
        .with_guessed_format()
        .unwrap()
        .decode()
        .unwrap()
        .to_rgba8();
    assert_eq!(bmp.dimensions(), (PREVIEW_SIZE, PREVIEW_SIZE));
    let center = bmp.get_pixel(134, 134).0;
    assert!(
        center[0] > 200 && center[1] < 60 && center[2] < 60,
        "{center:?}"
    );
    assert!(dialog.test_click("$SG__OK"));
    let result = dialog.result.take().expect("replace result");
    assert_eq!(result.preview_bmp, Some(expected_bmp.clone()));
    let report = result.report();
    assert!(
        report.contains(&format!(
            "cropsessionshot_preview_bmp: {}",
            expected_bmp.display()
        )),
        "{report}"
    );
    assert!(!report.contains("not_ported"), "{report}");

    // Explicit temp_dir override is still honoured.
    let explicit = fixture._temp.path().join("ExplicitTemp");
    let mut override_options = options.clone();
    override_options.temp_dir = Some(explicit.clone());
    assert_eq!(override_options.resolved_temp_dir(), explicit);
    let dialog = CropSessionDialog::open(
        std::ptr::null_mut(),
        Lang::English,
        &resources,
        &override_options,
    )
    .expect("F61 opens with temp_dir override");
    assert_eq!(dialog.preview_bmp_path, Some(explicit.join(MAPSHOT_FILE)));
    assert!(explicit.join(MAPSHOT_FILE).is_file());

    // Explicit temp_dir inside the shipped read-only tree is refused before
    // any write happens (app_dir itself is writable).
    let shipped = shipped_modtool();
    if shipped.is_dir() {
        let shipped_mapshot = shipped.join("Temp").join(MAPSHOT_FILE);
        let existed_before = shipped_mapshot.exists();
        let mut guard_options = options.clone();
        guard_options.temp_dir = Some(shipped.join("Temp"));
        let error = CropSessionDialog::open(
            std::ptr::null_mut(),
            Lang::English,
            &resources,
            &guard_options,
        )
        .err()
        .expect("shipped $APPTEMP refused");
        assert!(error.contains("read-only shipped ModTool tree"), "{error}");
        assert_eq!(shipped_mapshot.exists(), existed_before);
    }
}
