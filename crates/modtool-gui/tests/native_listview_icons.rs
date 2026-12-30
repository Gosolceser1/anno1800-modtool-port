//! Real Win32 tests for per-row ListView icons in the shared native runtime
//! (`native/mod.rs`): small image list creation/attachment, icon scaling and
//! per-file index sharing, sorted/checked rows, clearing, auto-enable and
//! cleanup on control/form destruction.

#![allow(clippy::field_reassign_with_default)]

use std::fs;
use std::path::{Path, PathBuf};

use modtool_gui::program::resources::Resources;
use modtool_gui::ui::form::{Condition, ControlSpec, FontSpec, Kind, Lang, Rect, WindowSpec};
use modtool_gui::ui::native::{CreateOptions, NativeForm, inspect};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Controls::{
    HIMAGELIST, ImageList_GetIconSize, ImageList_GetImageCount, LVM_GETIMAGELIST, LVSIL_SMALL,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyWindow, IsWindow, SendMessageW};

const TEST_WINDOW: WindowSpec = WindowSpec {
    title: "ListView Icons",
    width: 520,
    height: 360,
    style: 0x8000_0000, // WS_POPUP
    exstyle: 0,
    color_key: 0,
    background: 0x00DA_CFA7,
    function: "TEST_LISTVIEW_ICONS",
    source_line: 1,
};

fn listview(
    instance: &'static str,
    var: &'static str,
    header: &'static str,
    style_value: i32,
    rect: Rect,
) -> ControlSpec {
    ControlSpec {
        instance,
        line: 1,
        function: "TEST_LISTVIEW_ICONS",
        kind: Kind::ListView,
        var,
        text_key: "",
        text_en: header,
        text_de: header,
        rect,
        style_value,
        style_expr: "",
        exstyle_value: -1,
        exstyle_expr: "",
        parent: "",
        image: "",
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
    let resources = Resources::default();
    let specs: &'static [ControlSpec] = Box::leak(items.into_boxed_slice());
    NativeForm::create(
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
    .expect("test form is created")
}

fn write_image(path: &Path, width: u32, height: u32, rgba: [u8; 4]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let image = image::RgbaImage::from_pixel(width, height, image::Rgba(rgba));
    image.save(path).unwrap();
}

fn write_bytes(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, bytes).unwrap();
}

/// Build a `Resources` with `res_dir` pointing at a temp directory of
/// synthetic icons (never the shipped tree).
fn synthetic_resources(root: &Path) -> (PathBuf, Resources) {
    let res_dir = root.join("app").join("res");
    write_image(&res_dir.join("icon_a.bmp"), 8, 8, [255, 0, 0, 255]);
    write_image(&res_dir.join("icon_b.png"), 32, 32, [0, 0, 255, 128]);
    write_bytes(&res_dir.join("bad.bmp"), b"not an image");
    let resources = Resources::discover(None, Some(&res_dir), None, None, Some(root));
    (res_dir, resources)
}

fn small_image_list(hwnd: HWND) -> HIMAGELIST {
    unsafe { SendMessageW(hwnd, LVM_GETIMAGELIST, LVSIL_SMALL as usize, 0) }
}

fn icon_size(himl: HIMAGELIST) -> (i32, i32) {
    let mut cx = 0;
    let mut cy = 0;
    let ok = unsafe { ImageList_GetIconSize(himl, &mut cx, &mut cy) };
    assert_ne!(ok, 0, "ImageList_GetIconSize succeeds");
    (cx, cy)
}

fn image_count(himl: HIMAGELIST) -> usize {
    unsafe { ImageList_GetImageCount(himl) }.max(0) as usize
}

fn cells(row: &[&str]) -> Vec<String> {
    row.iter().map(|cell| (*cell).to_owned()).collect()
}

#[test]
fn listview_icons_attach_share_indices_and_preserve_state() {
    let temp = tempfile::tempdir().unwrap();
    let (_res_dir, resources) = synthetic_resources(temp.path());
    let form = create_form(vec![
        listview(
            "I0001",
            "$LV",
            "Name|Value",
            -1,
            Rect::new(10, 10, 300, 150),
        ),
        listview("I0002", "$PLAIN", "A|B", -1, Rect::new(10, 180, 300, 100)),
    ]);
    let lv = form.hwnd_by_var("$LV").unwrap();
    let plain = form.hwnd_by_var("$PLAIN").unwrap();
    form.listview_add_row("$LV", &cells(&["Row 0", "zero"]));
    form.listview_add_row("$LV", &cells(&["Row 1", "one"]));
    form.listview_add_row("$LV", &cells(&["Row 2", "two"]));
    form.listview_add_row("$PLAIN", &cells(&["P0", "0"]));
    assert_eq!(form.listview_count("$LV"), 3);

    // No image lists before icons are enabled.
    assert!(!form.listview_has_icons("$LV"));
    assert!(!form.listview_has_icons("$PLAIN"));
    assert_eq!(form.listview_image_list_count("$LV"), 0);
    assert_eq!(small_image_list(lv), 0);
    assert_eq!(form.listview_item_icon("$LV", 0), None);
    assert_eq!(inspect::icon_listview_count(), 0);

    // Enabling attaches a 16x16 LVSIL_SMALL image list and keeps rows blank.
    assert!(form.listview_enable_icons("$LV", 16));
    assert!(form.listview_has_icons("$LV"));
    let himl = small_image_list(lv);
    assert_ne!(himl, 0, "LVSIL_SMALL image list attached");
    assert_eq!(icon_size(himl), (16, 16));
    assert_eq!(form.listview_image_list_count("$LV"), 0);
    assert_eq!(inspect::icon_listview_count(), 1);
    for row in 0..3 {
        assert_eq!(form.listview_item_icon("$LV", row), None);
    }
    assert_eq!(small_image_list(plain), 0);
    // Same size is a no-op (same handle); plain ListView untouched.
    assert!(form.listview_enable_icons("$LV", 16));
    assert_eq!(small_image_list(lv), himl);

    // Selection and check state around icon assignment.
    form.listview_select("$LV", 1);
    form.listview_set_checked("$LV", 1, true);
    assert_eq!(form.listview_selected("$LV"), Some(1));
    assert!(form.listview_is_checked("$LV", 1));

    // First icon: index 0, row 0/2 stay blank, text/state preserved.
    assert!(form.listview_set_item_icon("$LV", 1, "icon_a.bmp", &resources));
    assert_eq!(form.listview_item_icon("$LV", 1), Some(0));
    assert_eq!(form.listview_item_icon("$LV", 0), None);
    assert_eq!(form.listview_item_icon("$LV", 2), None);
    assert_eq!(form.listview_image_list_count("$LV"), 1);
    assert_eq!(image_count(himl), 1);
    assert_eq!(form.listview_cells("$LV", 1, 2), cells(&["Row 1", "one"]));
    assert_eq!(form.listview_selected("$LV"), Some(1));
    assert!(form.listview_is_checked("$LV", 1));

    // Same file (case-insensitive) shares image index 0; row 2 gets it too.
    assert!(form.listview_set_item_icon("$LV", 2, "ICON_A.BMP", &resources));
    assert_eq!(form.listview_item_icon("$LV", 2), Some(0));
    assert_eq!(form.listview_image_list_count("$LV"), 1);
    assert_eq!(image_count(himl), 1);

    // A second file (PNG, 32x32 -> scaled to 16x16) adds index 1.
    assert!(form.listview_set_item_icon("$LV", 0, "icon_b.png", &resources));
    assert_eq!(form.listview_item_icon("$LV", 0), Some(1));
    assert_eq!(form.listview_item_icon("$LV", 1), Some(0));
    assert_eq!(form.listview_image_list_count("$LV"), 2);
    assert_eq!(image_count(himl), 2);

    // Invalid rows/files/controls are rejected without changing state.
    assert!(!form.listview_set_item_icon("$LV", 0, "missing.bmp", &resources));
    assert_eq!(form.listview_item_icon("$LV", 0), Some(1));
    assert_eq!(form.listview_image_list_count("$LV"), 2);
    assert!(!form.listview_set_item_icon("$LV", 0, "bad.bmp", &resources));
    assert_eq!(form.listview_item_icon("$LV", 0), Some(1));
    assert!(!form.listview_set_item_icon("$LV", 9, "icon_a.bmp", &resources));
    assert!(!form.listview_set_item_icon("$LV", 0, "   ", &resources));
    assert!(!form.listview_set_item_icon("$MISSING", 0, "icon_a.bmp", &resources));
    assert_eq!(form.listview_image_list_count("$LV"), 2);

    // Rows added while icons are enabled start blank (iImage = -1), not
    // showing image index 0.
    form.listview_add_row("$LV", &cells(&["Row 3", "three"]));
    assert_eq!(form.listview_item_icon("$LV", 3), None);
    assert_eq!(form.listview_item_icon("$LV", 0), Some(1));

    // Clearing rows removes the items but keeps the image list/cache; new
    // rows are blank and reuse cached file indices.
    form.listview_clear("$LV");
    assert_eq!(form.listview_count("$LV"), 0);
    assert_eq!(form.listview_image_list_count("$LV"), 2);
    assert!(form.listview_has_icons("$LV"));
    form.listview_add_row("$LV", &cells(&["Again 0", "a"]));
    form.listview_add_row("$LV", &cells(&["Again 1", "b"]));
    assert_eq!(form.listview_item_icon("$LV", 0), None);
    assert_eq!(form.listview_item_icon("$LV", 1), None);
    assert!(form.listview_set_item_icon("$LV", 0, "icon_b.png", &resources));
    assert_eq!(form.listview_item_icon("$LV", 0), Some(1));
    assert_eq!(form.listview_image_list_count("$LV"), 2);
    assert!(form.listview_set_item_icon("$LV", 1, "icon_a.bmp", &resources));
    assert_eq!(form.listview_item_icon("$LV", 1), Some(0));
    assert_eq!(form.listview_image_list_count("$LV"), 2);

    // Per-row clear and clear-all keep the image list attached.
    form.listview_clear_item_icon("$LV", 0);
    assert_eq!(form.listview_item_icon("$LV", 0), None);
    assert_eq!(form.listview_item_icon("$LV", 1), Some(0));
    form.listview_clear_item_icons("$LV");
    assert_eq!(form.listview_item_icon("$LV", 0), None);
    assert_eq!(form.listview_item_icon("$LV", 1), None);
    assert_eq!(form.listview_image_list_count("$LV"), 2);
    assert_eq!(small_image_list(lv), himl);

    // Plain ListView stays unaffected and auto-enables on first icon use.
    assert!(!form.listview_has_icons("$PLAIN"));
    assert_eq!(form.listview_item_icon("$PLAIN", 0), None);
    form.listview_clear_item_icons("$PLAIN");
    assert!(form.listview_set_item_icon("$PLAIN", 0, "icon_b.png", &resources));
    assert!(form.listview_has_icons("$PLAIN"));
    let plain_himl = small_image_list(plain);
    assert_ne!(plain_himl, 0);
    assert_eq!(icon_size(plain_himl), (16, 16));
    assert_eq!(form.listview_item_icon("$PLAIN", 0), Some(0));
    assert_eq!(form.listview_image_list_count("$PLAIN"), 1);
    assert_eq!(inspect::icon_listview_count(), 2);

    drop(form);
    assert_eq!(inspect::icon_listview_count(), 0);
}

#[test]
fn listview_icons_follow_sorted_rows_and_resize() {
    let temp = tempfile::tempdir().unwrap();
    let (_res_dir, resources) = synthetic_resources(temp.path());
    let form = create_form(vec![listview(
        "I0001",
        "$SORTED",
        "Name|GUID",
        0x0010, // LVS_SORTASCENDING
        Rect::new(10, 10, 320, 180),
    )]);
    let lv = form.hwnd_by_var("$SORTED").unwrap();
    form.listview_add_row("$SORTED", &cells(&["Charlie", "3"]));
    form.listview_add_row("$SORTED", &cells(&["Alpha", "1"]));
    form.listview_add_row("$SORTED", &cells(&["Bravo", "2"]));
    let display: Vec<String> = (0..3)
        .map(|row| form.listview_cell("$SORTED", row, 0))
        .collect();
    assert_eq!(display, cells(&["Alpha", "Bravo", "Charlie"]));

    assert!(form.listview_enable_icons("$SORTED", 16));
    let himl16 = small_image_list(lv);
    assert_ne!(himl16, 0);
    assert_eq!(icon_size(himl16), (16, 16));

    form.listview_set_checked("$SORTED", 1, true); // Bravo
    assert!(form.listview_set_item_icon("$SORTED", 0, "icon_a.bmp", &resources)); // Alpha
    assert_eq!(form.listview_item_icon("$SORTED", 0), Some(0));
    assert_eq!(form.listview_item_icon("$SORTED", 1), None);
    assert_eq!(form.listview_item_icon("$SORTED", 2), None);
    assert!(form.listview_set_item_icon("$SORTED", 2, "icon_b.png", &resources)); // Charlie
    assert_eq!(form.listview_item_icon("$SORTED", 2), Some(1));
    assert_eq!(form.listview_cell("$SORTED", 0, 0), "Alpha");
    assert_eq!(form.listview_cell("$SORTED", 2, 0), "Charlie");
    assert_eq!(form.listview_cell("$SORTED", 0, 1), "1");
    assert!(form.listview_is_checked("$SORTED", 1));

    // Inserting a row re-sorts the list: icons and check state travel with
    // their items (Alpha moves to row 1, Bravo to row 2, Charlie to row 3).
    form.listview_add_row("$SORTED", &cells(&["Aaron", "0"]));
    let display: Vec<String> = (0..4)
        .map(|row| form.listview_cell("$SORTED", row, 0))
        .collect();
    assert_eq!(display, cells(&["Aaron", "Alpha", "Bravo", "Charlie"]));
    assert_eq!(form.listview_item_icon("$SORTED", 0), None);
    assert_eq!(form.listview_item_icon("$SORTED", 1), Some(0));
    assert_eq!(form.listview_item_icon("$SORTED", 2), None);
    assert_eq!(form.listview_item_icon("$SORTED", 3), Some(1));
    assert!(!form.listview_is_checked("$SORTED", 1));
    assert!(form.listview_is_checked("$SORTED", 2));

    // Clearing one row leaves the other row's icon intact.
    form.listview_clear_item_icon("$SORTED", 1);
    assert_eq!(form.listview_item_icon("$SORTED", 1), None);
    assert_eq!(form.listview_item_icon("$SORTED", 3), Some(1));
    form.listview_clear_item_icons("$SORTED");
    assert_eq!(form.listview_item_icon("$SORTED", 3), None);
    assert_eq!(form.listview_image_list_count("$SORTED"), 2);

    // Enabling a different icon size recreates the image list: new size,
    // empty cache, rows reset to blank.
    assert!(form.listview_enable_icons("$SORTED", 24));
    let himl24 = small_image_list(lv);
    assert_ne!(himl24, 0);
    assert_ne!(himl24, himl16, "image list recreated for the new size");
    assert_eq!(icon_size(himl24), (24, 24));
    assert_eq!(form.listview_image_list_count("$SORTED"), 0);
    for row in 0..4 {
        assert_eq!(form.listview_item_icon("$SORTED", row), None);
    }
    // 8x8 BMP scaled up to 24x24.
    assert!(form.listview_set_item_icon("$SORTED", 2, "icon_a.bmp", &resources));
    assert_eq!(form.listview_item_icon("$SORTED", 2), Some(0));
    assert_eq!(form.listview_image_list_count("$SORTED"), 1);
    assert_eq!(icon_size(himl24), (24, 24));

    drop(form);
    assert_eq!(inspect::icon_listview_count(), 0);
}

#[test]
fn listview_icons_cleanup_on_control_and_form_destroy() {
    let temp = tempfile::tempdir().unwrap();
    let (_res_dir, resources) = synthetic_resources(temp.path());

    // Individual child destruction runs the ListView subclass cleanup.
    let form = create_form(vec![listview(
        "I0001",
        "$LV",
        "Name|Value",
        -1,
        Rect::new(10, 10, 260, 140),
    )]);
    let lv = form.hwnd_by_var("$LV").unwrap();
    form.listview_add_row("$LV", &cells(&["Row 0", "0"]));
    assert!(form.listview_set_item_icon("$LV", 0, "icon_a.bmp", &resources));
    assert_eq!(form.listview_item_icon("$LV", 0), Some(0));
    assert_eq!(inspect::icon_listview_count(), 1);
    assert_ne!(unsafe { DestroyWindow(lv) }, 0);
    assert_eq!(
        inspect::icon_listview_count(),
        0,
        "ListView subclass WM_NCDESTROY cleanup"
    );
    assert_ne!(unsafe { IsWindow(form.hwnd) }, 0, "form survives");
    drop(form);
    assert_eq!(inspect::icon_listview_count(), 0);

    // Dropping the form releases its ListView image lists.
    let form = create_form(vec![listview(
        "I0001",
        "$LV",
        "Name|Value",
        -1,
        Rect::new(10, 10, 260, 140),
    )]);
    form.listview_add_row("$LV", &cells(&["Row 0", "0"]));
    form.listview_add_row("$LV", &cells(&["Row 1", "1"]));
    assert!(form.listview_enable_icons("$LV", 16));
    assert!(form.listview_set_item_icon("$LV", 0, "icon_a.bmp", &resources));
    assert!(form.listview_set_item_icon("$LV", 1, "icon_b.png", &resources));
    assert_eq!(form.listview_image_list_count("$LV"), 2);
    assert_eq!(inspect::icon_listview_count(), 1);
    drop(form);
    assert_eq!(
        inspect::icon_listview_count(),
        0,
        "form drop destroys ListView image lists"
    );
}

#[test]
fn listview_icons_load_shipped_bitmaps_read_only() {
    let resources = Resources::discover(None, None, None, None, None);
    if resources.res_file("lv_mod.bmp").is_none() || resources.res_file("lv_package.bmp").is_none()
    {
        eprintln!("SKIP: shipped lv_mod.bmp/lv_package.bmp not found");
        return;
    }
    let form = create_form(vec![listview(
        "I0001",
        "$LV",
        "Name|Value",
        -1,
        Rect::new(10, 10, 280, 140),
    )]);
    let lv = form.hwnd_by_var("$LV").unwrap();
    form.listview_add_row("$LV", &cells(&["Mod", "1"]));
    form.listview_add_row("$LV", &cells(&["Package", "2"]));
    form.listview_add_row("$LV", &cells(&["Empty", "3"]));
    assert!(form.listview_enable_icons("$LV", 16));
    let himl = small_image_list(lv);
    assert_ne!(himl, 0);
    assert_eq!(icon_size(himl), (16, 16));
    for (row, file) in [
        (0usize, "lv_mod.bmp"),
        (1usize, "lv_package.bmp"),
        (2usize, "lv_package_old.bmp"),
    ] {
        assert!(
            form.listview_set_item_icon("$LV", row, file, &resources),
            "load shipped {file}"
        );
        assert_eq!(form.listview_item_icon("$LV", row), Some(row as i32));
    }
    assert_eq!(form.listview_image_list_count("$LV"), 3);
    assert_eq!(image_count(himl), 3);

    // Recreating the list at 24x24 scales the shipped 16x16 BMPs and resets
    // row assignments; file indices restart from 0.
    assert!(form.listview_enable_icons("$LV", 24));
    let himl24 = small_image_list(lv);
    assert_ne!(himl24, 0);
    assert_ne!(himl24, himl);
    assert_eq!(icon_size(himl24), (24, 24));
    assert_eq!(form.listview_image_list_count("$LV"), 0);
    for row in 0..3 {
        assert_eq!(form.listview_item_icon("$LV", row), None);
    }
    assert!(form.listview_set_item_icon("$LV", 2, "lv_package_old.bmp", &resources));
    assert_eq!(form.listview_item_icon("$LV", 2), Some(0));
    assert_eq!(form.listview_image_list_count("$LV"), 1);
    assert_eq!(icon_size(himl24), (24, 24));
    drop(form);
    assert_eq!(inspect::icon_listview_count(), 0);
}
