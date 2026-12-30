//! Real Win32 tests for the raw RGBA ListView icon-image APIs in `native.rs`
//! (shared `LVSIL_SMALL` `HIMAGELIST` with `listview_set_item_icon`,
//! `listview_enable_icon_images`, `listview_add_item_icon_rgba`,
//! `listview_set_item_icon_rgba`, `listview_set_item_icon_index`) and the
//! end-to-end `icon_empty.bmp` + per-GUID icon blend from
//! `modtool_features::icons`. Temp fixtures only; offscreen-safe.

#![allow(clippy::field_reassign_with_default)]

use std::fs;
use std::path::{Path, PathBuf};

use image::{Rgba, RgbaImage};
use modtool_features::icons::{IconLibrary, blend_icon_over_base_files};
use modtool_gui::form::{Condition, ControlSpec, FontSpec, Kind, Lang, Rect, WindowSpec};
use modtool_gui::native::{CreateOptions, NativeForm, inspect};
use modtool_gui::resources::Resources;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Controls::{
    HIMAGELIST, ImageList_GetIconSize, ImageList_GetImageCount, LVM_GETIMAGELIST, LVSIL_SMALL,
};
use windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW;

const TEST_WINDOW: WindowSpec = WindowSpec {
    title: "ListView Icon Images",
    width: 560,
    height: 380,
    style: 0x8000_0000, // WS_POPUP
    exstyle: 0,
    color_key: 0,
    background: 0x00DA_CFA7,
    function: "TEST_LISTVIEW_ICON_IMAGES",
    source_line: 1,
};

fn base_control(
    instance: &'static str,
    kind: Kind,
    var: &'static str,
    header: &'static str,
    style_value: i32,
    rect: Rect,
) -> ControlSpec {
    ControlSpec {
        instance,
        line: 1,
        function: "TEST_LISTVIEW_ICON_IMAGES",
        kind,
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

fn listview(
    instance: &'static str,
    var: &'static str,
    header: &'static str,
    style_value: i32,
    rect: Rect,
) -> ControlSpec {
    base_control(instance, Kind::ListView, var, header, style_value, rect)
}

fn button(instance: &'static str, var: &'static str) -> ControlSpec {
    base_control(
        instance,
        Kind::Button,
        var,
        "Button",
        0,
        Rect::new(10, 320, 80, 24),
    )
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

fn cells(row: &[&str]) -> Vec<String> {
    row.iter().map(|cell| (*cell).to_owned()).collect()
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

fn write_image(path: &Path, width: u32, height: u32, rgba: [u8; 4]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let image = RgbaImage::from_pixel(width, height, Rgba(rgba));
    image.save(path).unwrap();
}

fn synthetic_resources(root: &Path) -> (PathBuf, Resources) {
    let res_dir = root.join("app").join("res");
    write_image(&res_dir.join("icon_a.bmp"), 8, 8, [255, 0, 0, 255]);
    let resources = Resources::discover(None, Some(&res_dir), None, None, Some(root));
    (res_dir, resources)
}

#[test]
fn listview_rgba_icon_api_shares_image_list_and_validates() {
    let form = create_form(vec![
        listview(
            "I0001",
            "$LV",
            "Name|Value",
            -1,
            Rect::new(10, 10, 300, 150),
        ),
        listview(
            "I0002",
            "$PLAIN",
            "Name|Value",
            -1,
            Rect::new(10, 170, 300, 100),
        ),
        button("I0003", "$BTN"),
    ]);
    let lv = form.hwnd_by_var("$LV").unwrap();
    let plain = form.hwnd_by_var("$PLAIN").unwrap();
    form.listview_add_row("$LV", &cells(&["Row 0", "zero"]));
    form.listview_add_row("$LV", &cells(&["Row 1", "one"]));
    form.listview_add_row("$LV", &cells(&["Row 2", "two"]));
    form.listview_add_row("$PLAIN", &cells(&["Plain 0", "0"]));

    // Nothing enabled yet.
    assert_eq!(form.listview_image_list_count("$LV"), 0);
    assert_eq!(small_image_list(lv), 0);
    assert_eq!(form.listview_item_icon("$LV", 0), None);
    assert_eq!(inspect::icon_listview_count(), 0);
    // Index assignment without an image list is rejected.
    assert!(!form.listview_set_item_icon_index("$LV", 0, 0));

    // listview_enable_icon_images shares listview_enable_icons state.
    assert!(form.listview_enable_icon_images("$LV", 32));
    assert!(form.listview_has_icons("$LV"));
    let himl = small_image_list(lv);
    assert_ne!(himl, 0);
    assert_eq!(icon_size(himl), (32, 32));
    assert_eq!(form.listview_image_list_count("$LV"), 0);
    assert_eq!(inspect::icon_listview_count(), 1);
    assert!(
        form.listview_enable_icons("$LV", 32),
        "same state/size no-op"
    );
    assert!(form.listview_enable_icon_images("$LV", 32));
    assert_eq!(small_image_list(lv), himl);
    // Non-ListView controls and unknown vars are rejected.
    assert!(!form.listview_enable_icon_images("$BTN", 16));
    assert!(!form.listview_enable_icons("$BTN", 16));
    assert!(!form.listview_enable_icon_images("$MISSING", 16));
    assert!(!form.listview_has_icons("$BTN"));
    assert_eq!(inspect::icon_listview_count(), 1);

    // Selection/check state must survive icon assignment (LVIF_IMAGE only).
    form.listview_select("$LV", 1);
    form.listview_set_checked("$LV", 1, true);

    // First raw RGBA image -> index 0.
    let red = RgbaImage::from_pixel(32, 32, Rgba([255, 0, 0, 255]));
    let red_index = form
        .listview_add_item_icon_rgba("$LV", &red)
        .expect("first RGBA image index");
    assert_eq!(red_index, 0);
    assert_eq!(form.listview_image_list_count("$LV"), 1);
    assert_eq!(image_count(himl), 1);

    // Second raw image (64x64 scaled to enabled 32x32) -> index 1.
    let blue = RgbaImage::from_pixel(64, 64, Rgba([0, 0, 255, 128]));
    let blue_index = form
        .listview_add_item_icon_rgba("$LV", &blue)
        .expect("second RGBA image index");
    assert_eq!(blue_index, 1);
    assert_eq!(form.listview_image_list_count("$LV"), 2);
    assert_eq!(image_count(himl), 2);

    // Rows stay blank until an index is assigned explicitly.
    for row in 0..3 {
        assert_eq!(form.listview_item_icon("$LV", row), None);
    }
    assert!(form.listview_set_item_icon_index("$LV", 0, red_index));
    assert_eq!(form.listview_item_icon("$LV", 0), Some(0));
    assert_eq!(form.listview_item_icon("$LV", 1), None);
    assert_eq!(form.listview_item_icon("$LV", 2), None);
    // Reuse index 0 and assign index 1 to other rows; no new images are added.
    assert!(form.listview_set_item_icon_index("$LV", 1, red_index));
    assert!(form.listview_set_item_icon_index("$LV", 2, blue_index));
    assert_eq!(form.listview_item_icon("$LV", 0), Some(0));
    assert_eq!(form.listview_item_icon("$LV", 1), Some(0));
    assert_eq!(form.listview_item_icon("$LV", 2), Some(1));
    assert_eq!(form.listview_image_list_count("$LV"), 2);
    assert_eq!(form.listview_cells("$LV", 1, 2), cells(&["Row 1", "one"]));
    assert_eq!(form.listview_selected("$LV"), Some(1));
    assert!(form.listview_is_checked("$LV", 1));

    // Invalid rows, indices, images and controls are rejected without
    // changing rows or adding images.
    assert!(!form.listview_set_item_icon_index("$LV", 9, red_index));
    assert!(!form.listview_set_item_icon_index("$LV", 0, 2));
    assert!(!form.listview_set_item_icon_index("$LV", 0, -1));
    assert!(!form.listview_set_item_icon_index("$LV", 0, 99));
    assert!(!form.listview_set_item_icon_index("$BTN", 0, 0));
    assert!(!form.listview_set_item_icon_index("$MISSING", 0, 0));
    assert_eq!(form.listview_item_icon("$LV", 0), Some(0));
    assert_eq!(
        form.listview_add_item_icon_rgba("$LV", &RgbaImage::new(0, 0)),
        None
    );
    assert_eq!(
        form.listview_add_item_icon_rgba("$LV", &RgbaImage::new(4, 0)),
        None
    );
    assert_eq!(
        form.listview_add_item_icon_rgba("$LV", &RgbaImage::new(8193, 1)),
        None
    );
    assert_eq!(form.listview_add_item_icon_rgba("$BTN", &red), None);
    assert!(!form.listview_set_item_icon_rgba("$BTN", 0, &red));
    assert!(!form.listview_set_item_icon_rgba("$LV", 9, &red));
    assert_eq!(
        form.listview_image_list_count("$LV"),
        2,
        "rejected calls add nothing"
    );

    // listview_set_item_icon_rgba adds a new image and assigns it.
    let green = RgbaImage::from_pixel(16, 16, Rgba([0, 255, 0, 255]));
    assert!(form.listview_set_item_icon_rgba("$LV", 0, &green));
    assert_eq!(form.listview_item_icon("$LV", 0), Some(2));
    assert_eq!(form.listview_item_icon("$LV", 1), Some(0));
    assert_eq!(form.listview_item_icon("$LV", 2), Some(1));
    assert_eq!(form.listview_image_list_count("$LV"), 3);
    assert_eq!(image_count(himl), 3);

    // Auto-enable seam: a plain ListView with no image list auto-enables
    // 16x16 on the first raw add (index 0) and still starts rows blank.
    assert!(!form.listview_has_icons("$PLAIN"));
    let plain_index = form
        .listview_add_item_icon_rgba("$PLAIN", &red)
        .expect("auto-enabled raw add");
    assert_eq!(plain_index, 0);
    assert!(form.listview_has_icons("$PLAIN"));
    let plain_himl = small_image_list(plain);
    assert_ne!(plain_himl, 0);
    assert_eq!(icon_size(plain_himl), (16, 16));
    assert_eq!(form.listview_item_icon("$PLAIN", 0), None);
    assert_eq!(form.listview_image_list_count("$PLAIN"), 1);
    assert!(form.listview_set_item_icon_index("$PLAIN", 0, plain_index));
    assert_eq!(form.listview_item_icon("$PLAIN", 0), Some(0));
    assert_eq!(inspect::icon_listview_count(), 2);

    drop(form);
    assert_eq!(inspect::icon_listview_count(), 0);
}

#[test]
fn listview_rgba_icons_share_file_indices_and_sorted_rows() {
    let temp = tempfile::tempdir().unwrap();
    let (_res_dir, resources) = synthetic_resources(temp.path());
    let form = create_form(vec![listview(
        "I0001",
        "$SORTED",
        "Name|GUID",
        0x0010, // LVS_SORTASCENDING
        Rect::new(10, 10, 340, 200),
    )]);
    let lv = form.hwnd_by_var("$SORTED").unwrap();
    form.listview_add_row("$SORTED", &cells(&["Charlie", "3"]));
    form.listview_add_row("$SORTED", &cells(&["Alpha", "1"]));
    form.listview_add_row("$SORTED", &cells(&["Bravo", "2"]));
    let display: Vec<String> = (0..3)
        .map(|row| form.listview_cell("$SORTED", row, 0))
        .collect();
    assert_eq!(display, cells(&["Alpha", "Bravo", "Charlie"]));

    assert!(form.listview_enable_icon_images("$SORTED", 32));
    let himl = small_image_list(lv);
    assert_ne!(himl, 0);
    assert_eq!(icon_size(himl), (32, 32));

    // File-based add first: index 0 in the shared list.
    assert!(form.listview_set_item_icon("$SORTED", 0, "icon_a.bmp", &resources)); // Alpha
    assert_eq!(form.listview_item_icon("$SORTED", 0), Some(0));
    assert_eq!(form.listview_image_list_count("$SORTED"), 1);

    // Raw RGBA adds continue from the same ImageList: indices 1 and 2.
    let blue = RgbaImage::from_pixel(32, 32, Rgba([0, 0, 255, 255]));
    let green = RgbaImage::from_pixel(32, 32, Rgba([0, 255, 0, 255]));
    let blue_index = form
        .listview_add_item_icon_rgba("$SORTED", &blue)
        .expect("blue index");
    let green_index = form
        .listview_add_item_icon_rgba("$SORTED", &green)
        .expect("green index");
    assert_eq!((blue_index, green_index), (1, 2));
    assert_eq!(form.listview_image_list_count("$SORTED"), 3);
    assert_eq!(image_count(himl), 3);

    // Assign cached indices to display rows (row 1 = Bravo, row 2 = Charlie).
    assert!(form.listview_set_item_icon_index("$SORTED", 1, blue_index));
    assert!(form.listview_set_item_icon_index("$SORTED", 2, green_index));
    assert_eq!(form.listview_item_icon("$SORTED", 0), Some(0));
    assert_eq!(form.listview_item_icon("$SORTED", 1), Some(1));
    assert_eq!(form.listview_item_icon("$SORTED", 2), Some(2));
    assert_eq!(form.listview_image_list_count("$SORTED"), 3);

    // Inserting a row re-sorts: icons travel with their items (Aaron blank,
    // Alpha -> 0, Bravo -> 1, Charlie -> 2).
    form.listview_add_row("$SORTED", &cells(&["Aaron", "0"]));
    let display: Vec<String> = (0..4)
        .map(|row| form.listview_cell("$SORTED", row, 0))
        .collect();
    assert_eq!(display, cells(&["Aaron", "Alpha", "Bravo", "Charlie"]));
    assert_eq!(form.listview_item_icon("$SORTED", 0), None);
    assert_eq!(form.listview_item_icon("$SORTED", 1), Some(0));
    assert_eq!(form.listview_item_icon("$SORTED", 2), Some(1));
    assert_eq!(form.listview_item_icon("$SORTED", 3), Some(2));
    // File cache still maps icon_a.bmp to index 0 after raw adds; a raw add
    // after re-sorting still appends index 3.
    assert!(form.listview_set_item_icon("$SORTED", 0, "icon_a.bmp", &resources)); // Aaron
    assert_eq!(form.listview_item_icon("$SORTED", 0), Some(0));
    assert_eq!(form.listview_image_list_count("$SORTED"), 3);
    let yellow = RgbaImage::from_pixel(8, 8, Rgba([255, 255, 0, 255]));
    assert_eq!(
        form.listview_add_item_icon_rgba("$SORTED", &yellow),
        Some(3)
    );
    assert_eq!(form.listview_image_list_count("$SORTED"), 4);

    // Different icon size recreates the shared image list: all row icons
    // reset, raw and file indices restart from 0 at 24x24.
    assert!(form.listview_enable_icon_images("$SORTED", 24));
    let himl24 = small_image_list(lv);
    assert_ne!(himl24, 0);
    assert_ne!(himl24, himl);
    assert_eq!(icon_size(himl24), (24, 24));
    assert_eq!(form.listview_image_list_count("$SORTED"), 0);
    for row in 0..4 {
        assert_eq!(form.listview_item_icon("$SORTED", row), None);
    }
    assert_eq!(
        form.listview_add_item_icon_rgba(
            "$SORTED",
            &RgbaImage::from_pixel(48, 48, Rgba([1, 2, 3, 255]))
        ),
        Some(0)
    );
    assert!(form.listview_set_item_icon_index("$SORTED", 0, 0));
    assert_eq!(form.listview_item_icon("$SORTED", 0), Some(0));
    assert!(form.listview_set_item_icon("$SORTED", 1, "icon_a.bmp", &resources));
    assert_eq!(form.listview_item_icon("$SORTED", 1), Some(1));
    assert_eq!(form.listview_image_list_count("$SORTED"), 2);

    drop(form);
    assert_eq!(inspect::icon_listview_count(), 0);
}

#[test]
fn listview_icon_images_end_to_end_blended_guid_icon() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ModTool_5.5/ModTool");
    let empty_base = root.join("res/icon_empty.bmp");
    let icon_png =
        root.join("EditorFiles/ResearchFeature/data/modgraphics/icons/icon_chocolate.png");
    let icon_dds =
        root.join("EditorFiles/ResearchFeature/data/modgraphics/icons/icon_chocolate_0.dds");
    if !empty_base.is_file() || !icon_png.is_file() || !icon_dds.is_file() {
        eprintln!("SKIP: shipped icon_empty.bmp / icon_chocolate fixtures not found");
        return;
    }

    // IconLibrary maps GUID -> icon path (ICONFORID); blend each over
    // res/icon_empty.bmp at the legacy 32x32 list icon size.
    let mut library = IconLibrary::new();
    assert!(library.add_icon("1900000001", &icon_png));
    assert!(library.add_icon("1900000002", &icon_dds));
    let png_icon = library.icon_path("1900000001").expect("PNG icon path");
    let dds_icon = library.icon_path("1900000002").expect("DDS icon path");
    let png_rgba = blend_icon_over_base_files(&empty_base, png_icon, 32, 32)
        .expect("blend PNG icon over icon_empty.bmp");
    let dds_rgba = blend_icon_over_base_files(&empty_base, dds_icon, 32, 32)
        .expect("blend DDS icon over icon_empty.bmp");
    assert_eq!(png_rgba.len(), 32 * 32 * 4);
    assert_eq!(dds_rgba.len(), 32 * 32 * 4);
    assert!(
        png_rgba
            .as_chunks::<4>()
            .0
            .iter()
            .all(|pixel| pixel[3] == 255)
    );
    assert!(
        dds_rgba
            .as_chunks::<4>()
            .0
            .iter()
            .all(|pixel| pixel[3] == 255)
    );
    let png_image = RgbaImage::from_raw(32, 32, png_rgba).expect("32x32 RGBA buffer");
    let dds_image = RgbaImage::from_raw(32, 32, dds_rgba).expect("32x32 RGBA buffer");

    let form = create_form(vec![listview(
        "I0001",
        "$LV",
        "Item|GUID",
        -1,
        Rect::new(10, 10, 320, 180),
    )]);
    let lv = form.hwnd_by_var("$LV").unwrap();
    form.listview_add_row("$LV", &cells(&["Chocolate A", "1900000001"]));
    form.listview_add_row("$LV", &cells(&["Chocolate B", "1900000002"]));
    assert!(form.listview_enable_icon_images("$LV", 32));
    let himl = small_image_list(lv);
    assert_eq!(icon_size(himl), (32, 32));

    // Cache GUID -> image index and reuse it for rows (ADDTOIMAGELIST style).
    let png_index = form
        .listview_add_item_icon_rgba("$LV", &png_image)
        .expect("PNG icon index");
    let dds_index = form
        .listview_add_item_icon_rgba("$LV", &dds_image)
        .expect("DDS icon index");
    assert_eq!((png_index, dds_index), (0, 1));
    assert!(form.listview_set_item_icon_index("$LV", 0, png_index));
    assert!(form.listview_set_item_icon_index("$LV", 1, dds_index));
    assert_eq!(form.listview_item_icon("$LV", 0), Some(0));
    assert_eq!(form.listview_item_icon("$LV", 1), Some(1));
    assert_eq!(form.listview_image_list_count("$LV"), 2);
    assert_eq!(image_count(himl), 2);
    assert_eq!(
        form.listview_cells("$LV", 0, 2),
        cells(&["Chocolate A", "1900000001"])
    );

    // Missing icon path errors honestly; callers fall back to the empty base
    // (which still yields a valid 32x32 list icon).
    let missing = root.join("res/does-not-exist.png");
    assert!(blend_icon_over_base_files(&empty_base, &missing, 32, 32).is_err());
    let base_rgba = blend_icon_over_base_files(&empty_base, &empty_base, 32, 32)
        .expect("base-only fallback blend");
    let base_index = form
        .listview_add_item_icon_rgba("$LV", &RgbaImage::from_raw(32, 32, base_rgba).unwrap())
        .expect("base-only index");
    assert_eq!(base_index, 2);
    assert!(form.listview_set_item_icon_index("$LV", 1, base_index));
    assert_eq!(form.listview_item_icon("$LV", 1), Some(2));

    drop(form);
    assert_eq!(inspect::icon_listview_count(), 0);
}
