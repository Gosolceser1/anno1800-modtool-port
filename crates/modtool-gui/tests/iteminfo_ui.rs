//! Native `SHOWITEMINFO` (F30) tests: generated layout, real Win32 controls,
//! data filled from `ItemEditor`/`ItemModel`, tooltip/backdrop rules, modal
//! blocking helper and close/right-click/Esc handling.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use image::{ImageFormat, Rgba, RgbaImage};
use modtool_core::asset_xml::Document;
use modtool_features::editors_objects::ItemEditor;
use modtool_features::translation::GameTextDictionary;
use modtool_gui::form::{Lang, translate};
use modtool_gui::form_data_extra::form;
use modtool_gui::icon_ui::decode_image;
use modtool_gui::iteminfo_ui::{
    ITEMINFO_HEIGHT, ITEMINFO_ICON_SIZE, ITEMINFO_OWNER_OFFSET, ITEMINFO_WIDTH, ItemInfoData,
    ItemInfoDialog, show_item_info_with_hook,
};
use modtool_gui::native::{CreateOptions, NativeForm, UiEvent, inspect};
use modtool_gui::resources::Resources;
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GWL_STYLE, GetWindowLongPtrW, GetWindowRect, GetWindowTextW,
};

fn resources() -> Resources {
    Resources::discover(None, None, None, None, None)
}

fn class_counts(form: &NativeForm) -> (BTreeMap<String, usize>, usize) {
    let children = inspect::children(form.hwnd);
    let mut by_class: BTreeMap<String, usize> = BTreeMap::new();
    for child in &children {
        *by_class.entry(child.class.clone()).or_default() += 1;
    }
    (by_class, children.len())
}

fn window_rect(hwnd: windows_sys::Win32::Foundation::HWND) -> (i32, i32, i32, i32) {
    let mut rect = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rect) };
    (
        rect.left,
        rect.top,
        rect.right - rect.left,
        rect.bottom - rect.top,
    )
}

fn window_title(form: &NativeForm) -> String {
    let mut buffer = [0u16; 128];
    let len = unsafe { GetWindowTextW(form.hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..len.max(0) as usize])
}

fn make_parent(resources: &Resources) -> NativeForm {
    let window = modtool_gui::form::WindowSpec {
        title: "Parent",
        width: 400,
        height: 300,
        style: 0x8000_0000,
        exstyle: 0x0008_0000,
        color_key: 0x00FF_00FF,
        background: 0x00DA_CFA7,
        function: "TEST_PARENT",
        source_line: 0,
    };
    NativeForm::create(
        &window,
        &[],
        &[],
        resources,
        Lang::English,
        CreateOptions::default(),
    )
    .expect("parent form")
}

const ITEM_FIXTURE: &str = r#"<Asset>
  <Template>GuildhouseItem</Template>
  <Values>
    <Standard>
      <GUID>1900000001</GUID>
      <Name>Test Item</Name>
      <IconFilename>data/ui/icon_test.png</IconFilename>
      <InfoDescription>900001</InfoDescription>
    </Standard>
    <Item>
      <Allocation>Guildhouse</Allocation>
      <MaxStackSize>5</MaxStackSize>
      <Rarity>Rare</Rarity>
      <ItemType>Specialist</ItemType>
    </Item>
    <ItemEffect>
      <EffectTargets>
        <Item><GUID>777</GUID></Item>
        <Item><GUID>778</GUID></Item>
      </EffectTargets>
    </ItemEffect>
  </Values>
</Asset>"#;

fn fixture_document() -> Document {
    Document::parse_bytes(ITEM_FIXTURE.as_bytes()).expect("fixture parses")
}

fn fixture_info() -> ItemInfoData {
    let doc = fixture_document();
    let names = GameTextDictionary::new();
    ItemInfoData::from_document(&doc, "1900000001", &names).expect("item loads")
}

#[test]
fn iteminfo_window_matches_f30_layout() {
    let spec = form("F30").expect("F30 spec");
    assert_eq!(spec.inventory_total, 15);
    assert_eq!(spec.controls.len(), 15);
    assert!(spec.skipped.is_empty());
    assert!(spec.menus.is_empty());

    let resources = resources();
    let form = NativeForm::create(
        &spec.window,
        spec.controls,
        spec.menus,
        &resources,
        Lang::English,
        CreateOptions {
            hidden: true,
            ..CreateOptions::default()
        },
    )
    .expect("native F30 form");
    let (by_class, total) = class_counts(&form);
    // 15 controls: 9 Pic + 5 Label = 14 Static, 1 Button, no headers.
    assert_eq!(total, 15, "{by_class:?}");
    assert_eq!(by_class.get("Static").copied(), Some(14));
    assert_eq!(by_class.get("Button").copied(), Some(1));

    let style = unsafe { GetWindowLongPtrW(form.hwnd, GWL_STYLE) as u32 };
    let exstyle = unsafe { GetWindowLongPtrW(form.hwnd, GWL_EXSTYLE) as u32 };
    assert_eq!(style & 0x8000_0000, 0x8000_0000, "WS_POPUP");
    assert_eq!(exstyle & 0x0008_0000, 0x0008_0000, "WS_EX_LAYERED");
    assert_eq!(window_title(&form), "");
    let (_, _, width, height) = window_rect(form.hwnd);
    assert_eq!((width, height), (ITEMINFO_WIDTH, ITEMINFO_HEIGHT));

    assert_eq!(form.text("$IIPIC"), "");
    assert_eq!(form.text("$IIALLOCATION"), "");
    assert_eq!(form.text("$IITARGET"), "");
    assert!(form.hwnd_by_var("$IIPIC").is_some());
    form.show();
    assert!(form.is_visible_var("$IIPIC"));
    assert!(form.is_visible_var("$IIALLOCATION"));
    assert!(form.is_visible_var("$IITARGET"));
    drop(form);
}

#[test]
fn iteminfo_fills_labels_tooltip_and_backdrop_from_item_model() {
    let resources = resources();
    let doc = fixture_document();
    let mut names = GameTextDictionary::new();
    names.add_text("1900000001", "Test Item Name");
    names.add_text("777", "Effect One");
    names.add_text("778", "Effect Two");
    let editor = ItemEditor::load(&doc, "1900000001").expect("item editor loads");
    let info = ItemInfoData::from_model(&editor.model, &names);
    assert_eq!(info.guid, "1900000001");
    assert_eq!(info.name, "Test Item Name");
    assert_eq!(info.template, "GuildhouseItem");
    assert_eq!(info.rarity.as_deref(), Some("Rare"));
    assert_eq!(info.allocation, "Guildhouse");
    assert_eq!(info.influences, "Effect One, Effect Two");
    assert_eq!(info.icon.as_deref(), Some("data/ui/icon_test.png"));
    assert_eq!(info.backdrop(&resources), "back_rare.bmp");
    assert_eq!(
        info.tooltip(Lang::English),
        "Test Item Name\r\nRare\r\nGUID: 1900000001"
    );
    assert_eq!(
        info.tooltip(Lang::German),
        "Test Item Name\r\nSelten\r\nGUID: 1900000001"
    );

    // Without a translation the Standard/Name is used and the template
    // default allocation fills an absent Item/Allocation.
    let doc2 = Document::parse_bytes(
        br#"<Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>1900000002</GUID><Name>Raw Name</Name></Standard><Item><Rarity>Common</Rarity></Item></Values></Asset>"#,
    )
    .unwrap();
    let editor2 = ItemEditor::load(&doc2, "1900000002").unwrap();
    let info2 = ItemInfoData::from_model(&editor2.model, &GameTextDictionary::new());
    assert_eq!(info2.name, "Raw Name");
    assert_eq!(info2.allocation, "Guildhouse");
    assert_eq!(info2.influences, "");
    assert_eq!(info2.rarity.as_deref(), Some("Common"));
    assert_eq!(info2.backdrop(&resources), "back_common.bmp");
    assert_eq!(
        info2.tooltip(Lang::English),
        "Raw Name\r\nCommon\r\nGUID: 1900000002"
    );

    // Empty / zero GUID: GT("empty") tooltip and default backdrop.
    let empty = ItemInfoData::empty("0");
    assert_eq!(
        empty.tooltip(Lang::English),
        translate(Lang::English, "empty")
    );
    assert_eq!(empty.backdrop(&resources), "back_common.bmp");
    let missing = ItemInfoData::from_document(&doc, "424242", &names);
    assert!(missing.is_err(), "unknown GUID is an error");

    let parent = make_parent(&resources);
    let mut dialog =
        ItemInfoDialog::open(&resources, Lang::English, parent.hwnd, info.clone()).unwrap();
    assert_eq!(dialog.form.text("$IIPIC"), "1900000001");
    assert_eq!(dialog.form.text("$IIALLOCATION"), "Guildhouse");
    assert_eq!(dialog.form.text("$IITARGET"), "Effect One, Effect Two");
    // Owned window centred on the 1600x692 editor via owner_offset.
    let (px, py, _, _) = window_rect(parent.hwnd);
    let (x, y, w, h) = window_rect(dialog.form.hwnd);
    assert_eq!(
        (x, y, w, h),
        (
            px + ITEMINFO_OWNER_OFFSET.0,
            py + ITEMINFO_OWNER_OFFSET.1,
            ITEMINFO_WIDTH,
            ITEMINFO_HEIGHT
        )
    );
    assert_eq!(dialog.info(), &info);
    assert_eq!(dialog.info(), &info);

    // Language switch preserves the data and re-translates.
    dialog
        .set_language(&resources, Lang::German, parent.hwnd)
        .unwrap();
    assert_eq!(dialog.lang(), Lang::German);
    assert_eq!(dialog.form.text("$IIALLOCATION"), "Guildhouse");
    assert_eq!(dialog.form.text("$IITARGET"), "Effect One, Effect Two");
    assert_eq!(dialog.form.text("$IIPIC"), "1900000001");

    // Right-click (secondary up) closes the dialog (60670–60674); context
    // menus of other windows are ignored.
    let hwnd = dialog.form.hwnd as isize;
    assert!(!dialog.handle_event(UiEvent::ContextMenu {
        window: hwnd + 1,
        target: 0,
    }));
    assert!(!dialog.is_finished());
    assert!(dialog.handle_event(UiEvent::ContextMenu {
        window: hwnd,
        target: 0
    }));
    assert!(dialog.is_finished());
}

#[test]
fn iteminfo_blocking_helper_modal_close_and_esc() {
    let resources = resources();
    let info = fixture_info();
    assert_eq!(info.guid, "1900000001");
    assert_eq!(info.name, "Test Item");
    assert_eq!(info.allocation, "Guildhouse");
    assert_eq!(
        info.influences, "777, 778",
        "untranslated targets keep GUIDs"
    );
    assert_eq!(
        info.tooltip(Lang::English),
        "Test Item\r\nRare\r\nGUID: 1900000001"
    );

    let parent = make_parent(&resources);
    let parent_raw = parent.hwnd as isize;
    let disabled = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&disabled);
    let mut hook = move |dialog: &mut ItemInfoDialog| {
        flag.store(
            unsafe { IsWindowEnabled(parent_raw as _) == 0 },
            Ordering::SeqCst,
        );
        assert_eq!(dialog.form.text("$IIALLOCATION"), "Guildhouse");
        let hwnd = dialog.form.hwnd as isize;
        // Close via Esc (fixed; the source only handled secondary-up).
        dialog.handle_event(UiEvent::Key {
            vk: 0x1B,
            ctrl: false,
            window: 0,
        });
        assert!(dialog.is_finished());
        let _ = hwnd;
    };
    show_item_info_with_hook(
        parent.hwnd,
        Lang::English,
        &resources,
        info.clone(),
        true,
        Some(&mut hook),
    );
    assert!(
        disabled.load(Ordering::SeqCst),
        "parent disabled while the modal dialog runs"
    );
    assert!(
        unsafe { IsWindowEnabled(parent.hwnd) != 0 },
        "parent re-enabled afterwards"
    );

    // Non-modal helper: parent stays enabled; hook closes via window close.
    let disabled = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&disabled);
    let mut hook = move |dialog: &mut ItemInfoDialog| {
        flag.store(
            unsafe { IsWindowEnabled(parent_raw as _) == 0 },
            Ordering::SeqCst,
        );
        let hwnd = dialog.form.hwnd as isize;
        dialog.handle_event(UiEvent::Close { window: hwnd });
    };
    show_item_info_with_hook(
        parent.hwnd,
        Lang::English,
        &resources,
        info,
        false,
        Some(&mut hook),
    );
    assert!(
        !disabled.load(Ordering::SeqCst),
        "non-modal keeps parent enabled"
    );

    // Dialog standalone close/destroy handling.
    let mut dialog = ItemInfoDialog::open(
        &resources,
        Lang::English,
        parent.hwnd,
        ItemInfoData::empty("0"),
    )
    .unwrap();
    let hwnd = dialog.form.hwnd as isize;
    assert!(!dialog.handle_event(UiEvent::Close { window: hwnd + 1 }));
    assert!(dialog.handle_event(UiEvent::Destroyed { window: hwnd }));
}

// ---------------------------------------------------------------------------
// GUICTRLSETPNG custom icon painting (49200–49263, 43666–43681)
// ---------------------------------------------------------------------------

/// Isolated ModTool tree with copies of the shipped `back_rare.bmp` /
/// `back_common.bmp` under `res/` and an empty `<root>/modgraphics` tree for
/// synthetic item icons.
fn synthetic_resources(root: &Path) -> Resources {
    let res_dir = root.join("res");
    fs::create_dir_all(&res_dir).unwrap();
    let real = resources();
    for name in ["back_rare.bmp", "back_common.bmp"] {
        let source = real
            .res_file(name)
            .unwrap_or_else(|| panic!("shipped res/{name} missing"));
        fs::copy(&source, res_dir.join(name)).unwrap();
    }
    let mut res = Resources::discover(None, Some(&res_dir), None, None, Some(root));
    res.modtool_dir = Some(root.to_path_buf());
    res.res_dir = Some(res_dir);
    res
}

fn info_with(icon: Option<&str>, rarity: Option<&str>) -> ItemInfoData {
    ItemInfoData {
        guid: "1900000001".to_owned(),
        name: "Test Item".to_owned(),
        template: "GuildhouseItem".to_owned(),
        rarity: rarity.map(str::to_owned),
        allocation: "Guildhouse".to_owned(),
        influences: String::new(),
        icon: icon.map(str::to_owned),
    }
}

fn write_icon_png(path: &Path, image: &RgbaImage) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    image
        .save_with_format(path, ImageFormat::Png)
        .expect("write PNG icon fixture");
}

#[test]
fn iteminfo_paints_png_icon_over_rarity_backdrop() {
    let temp = tempfile::tempdir().unwrap();
    let resources = synthetic_resources(temp.path());
    let baseline = inspect::dynamic_image_count();

    // 64x64 synthetic icon in the <modtool_dir>/modgraphics layout: fully
    // transparent border and an opaque red square in the middle.
    let icon_relative = "data/modgraphics/icons/icon_test.png";
    let icon_path = temp
        .path()
        .join("modgraphics")
        .join(icon_relative.replace('/', "\\"));
    let mut icon = RgbaImage::new(64, 64);
    for y in 0..64 {
        for x in 0..64 {
            let pixel = if (16..48).contains(&x) && (16..48).contains(&y) {
                Rgba([255, 0, 0, 255])
            } else {
                Rgba([0, 0, 0, 0])
            };
            icon.put_pixel(x, y, pixel);
        }
    }
    write_icon_png(&icon_path, &icon);

    let parent = make_parent(&resources);
    let mut dialog = ItemInfoDialog::open(
        &resources,
        Lang::English,
        parent.hwnd,
        info_with(Some(icon_relative), Some("Rare")),
    )
    .unwrap();
    assert!(dialog.icon_painted());
    assert_eq!(dialog.painted_icon_path(), Some(icon_path.as_path()));
    assert_eq!(dialog.icon_error(), None);
    assert_eq!(dialog.painted_backdrop(), Some("back_rare.bmp"));
    let composite = dialog.composited_icon().expect("composite").clone();
    assert_eq!(
        composite.dimensions(),
        (ITEMINFO_ICON_SIZE, ITEMINFO_ICON_SIZE)
    );
    assert_eq!((ITEMINFO_ICON_SIZE, ITEMINFO_ICON_SIZE), (48, 48));
    // Icon center is the opaque red square; the transparent corner leaves
    // the high-quality-bicubic-resized rare backdrop untouched.
    assert_eq!(composite.get_pixel(24, 24).0, [255, 0, 0, 255]);
    let rare_raw = decode_image(&resources.res_file("back_rare.bmp").unwrap()).unwrap();
    assert_eq!(rare_raw.dimensions(), (75, 75));
    let rare_resized = image::imageops::resize(
        &rare_raw,
        ITEMINFO_ICON_SIZE,
        ITEMINFO_ICON_SIZE,
        image::imageops::FilterType::CatmullRom,
    );
    assert_eq!(composite.get_pixel(0, 0).0, rare_resized.get_pixel(0, 0).0);
    assert_eq!(composite.get_pixel(0, 0).0[3], 255, "opaque composite");
    assert_ne!(
        composite.get_pixel(0, 0).0,
        rare_resized.get_pixel(24, 24).0,
        "rarity backdrop gradient preserved around the icon"
    );

    // The real control holds the 48x48 composited DIB (BM_SETIMAGE handle set).
    let icon_handle = dialog.form.image_bitmap_handle("$IIPIC").expect("handle");
    assert_ne!(icon_handle, 0);
    assert_eq!(
        dialog.form.image_pixel("$IIPIC", 24, 24),
        Some([255, 0, 0, 255])
    );
    assert_eq!(
        dialog.form.image_pixel("$IIPIC", 0, 0),
        Some(rare_resized.get_pixel(0, 0).0)
    );
    assert!(dialog.form.image_pixel("$IIPIC", 47, 47).is_some());
    assert_eq!(
        dialog.form.image_pixel("$IIPIC", 48, 0),
        None,
        "composited DIB is 48x48, not the raw 75x75 backdrop"
    );
    assert_eq!(inspect::dynamic_image_count(), baseline + 1);

    // Plain backdrop fallback for comparison: raw 75x75 bitmap, different
    // handle and pixels from the composited icon.
    let plain = ItemInfoDialog::open(
        &resources,
        Lang::English,
        parent.hwnd,
        info_with(None, Some("Rare")),
    )
    .unwrap();
    assert!(!plain.icon_painted());
    assert_eq!(plain.icon_error(), None);
    assert!(plain.composited_icon().is_none());
    assert_eq!(plain.painted_backdrop(), Some("back_rare.bmp"));
    let plain_handle = plain
        .form
        .image_bitmap_handle("$IIPIC")
        .expect("backdrop handle");
    assert_ne!(
        plain_handle, icon_handle,
        "icon handle differs from backdrop"
    );
    assert!(
        plain.form.image_pixel("$IIPIC", 48, 0).is_some(),
        "fallback keeps the raw 75x75 backdrop bitmap"
    );
    assert_eq!(
        plain.form.image_pixel("$IIPIC", 24, 24),
        Some(rare_raw.get_pixel(24, 24).0)
    );
    assert_ne!(
        plain.form.image_pixel("$IIPIC", 24, 24),
        Some([255, 0, 0, 255])
    );
    assert_eq!(inspect::dynamic_image_count(), baseline + 2);
    drop(plain);
    assert_eq!(inspect::dynamic_image_count(), baseline + 1);

    // Common rarity composites over back_common.bmp; replacement swaps the
    // handle and frees the old dynamic bitmap (count stays one per dialog).
    dialog.set_info(&resources, info_with(Some(icon_relative), Some("Common")));
    assert!(dialog.icon_painted());
    assert_eq!(dialog.painted_backdrop(), Some("back_common.bmp"));
    let common_raw = decode_image(&resources.res_file("back_common.bmp").unwrap()).unwrap();
    let common_resized = image::imageops::resize(
        &common_raw,
        ITEMINFO_ICON_SIZE,
        ITEMINFO_ICON_SIZE,
        image::imageops::FilterType::CatmullRom,
    );
    let common_handle = dialog.form.image_bitmap_handle("$IIPIC").unwrap();
    assert_ne!(common_handle, icon_handle);
    assert_eq!(
        dialog.form.image_pixel("$IIPIC", 0, 0),
        Some(common_resized.get_pixel(0, 0).0)
    );
    assert_eq!(
        dialog.form.image_pixel("$IIPIC", 24, 24),
        Some([255, 0, 0, 255])
    );
    assert_ne!(
        dialog.form.image_pixel("$IIPIC", 0, 0),
        Some(rare_resized.get_pixel(0, 0).0),
        "rarity backdrop changed to back_common.bmp"
    );
    assert_eq!(inspect::dynamic_image_count(), baseline + 1);

    // Removing the icon falls back to the plain backdrop and honest state.
    dialog.set_info(&resources, info_with(None, Some("Rare")));
    assert!(!dialog.icon_painted());
    assert!(dialog.composited_icon().is_none());
    assert_eq!(dialog.icon_error(), None);
    assert_eq!(dialog.painted_backdrop(), Some("back_rare.bmp"));
    let fallback_handle = dialog.form.image_bitmap_handle("$IIPIC").unwrap();
    assert_ne!(fallback_handle, common_handle);
    assert!(dialog.form.image_pixel("$IIPIC", 48, 0).is_some());
    assert_eq!(inspect::dynamic_image_count(), baseline + 1);

    // Missing icon path -> honest error + plain backdrop fallback.
    dialog.set_info(
        &resources,
        info_with(Some("data/modgraphics/icons/missing.png"), Some("Rare")),
    );
    assert!(!dialog.icon_painted());
    assert!(dialog.painted_icon_path().is_none());
    assert!(dialog.composited_icon().is_none());
    assert!(
        dialog
            .icon_error()
            .is_some_and(|error| error.contains("icon not found")),
        "{:?}",
        dialog.icon_error()
    );
    assert_eq!(dialog.painted_backdrop(), Some("back_rare.bmp"));
    assert!(dialog.form.image_bitmap_handle("$IIPIC").is_some());
    assert_eq!(inspect::dynamic_image_count(), baseline + 1);

    // Language switch rebuilds the form and repaints the icon there; the old
    // form's dynamic bitmap is freed.
    dialog.set_info(&resources, info_with(Some(icon_relative), Some("Rare")));
    assert!(dialog.icon_painted());
    dialog
        .set_language(&resources, Lang::German, parent.hwnd)
        .unwrap();
    assert_eq!(dialog.lang(), Lang::German);
    assert!(dialog.icon_painted());
    assert_eq!(dialog.painted_icon_path(), Some(icon_path.as_path()));
    assert_eq!(dialog.painted_backdrop(), Some("back_rare.bmp"));
    assert_eq!(dialog.form.text("$IIPIC"), "1900000001");
    assert_eq!(
        dialog.form.image_pixel("$IIPIC", 24, 24),
        Some([255, 0, 0, 255])
    );
    assert_eq!(
        inspect::dynamic_image_count(),
        baseline + 1,
        "old form's dynamic bitmap freed on rebuild"
    );

    drop(dialog);
    assert_eq!(inspect::dynamic_image_count(), baseline);
}

#[test]
fn iteminfo_icon_fallbacks_and_dds_support() {
    let temp = tempfile::tempdir().unwrap();
    let resources = synthetic_resources(temp.path());
    let parent = make_parent(&resources);
    let baseline = inspect::dynamic_image_count();
    let rare_raw = decode_image(&resources.res_file("back_rare.bmp").unwrap()).unwrap();

    // Undecodable icon bytes -> decode error, honest state, backdrop fallback.
    let bad_relative = "data/modgraphics/icons/broken.png";
    let bad_path = temp
        .path()
        .join("modgraphics")
        .join(bad_relative.replace('/', "\\"));
    fs::create_dir_all(bad_path.parent().unwrap()).unwrap();
    fs::write(&bad_path, b"not an image").unwrap();
    let mut dialog = ItemInfoDialog::open(
        &resources,
        Lang::English,
        parent.hwnd,
        info_with(Some(bad_relative), Some("Rare")),
    )
    .unwrap();
    assert!(!dialog.icon_painted());
    assert!(dialog.painted_icon_path().is_none());
    assert!(dialog.composited_icon().is_none());
    let error = dialog.icon_error().expect("decode error");
    assert!(error.contains("icon decode failed"), "{error}");
    assert_eq!(dialog.painted_backdrop(), Some("back_rare.bmp"));
    assert_eq!(
        dialog.form.image_pixel("$IIPIC", 24, 24),
        Some(rare_raw.get_pixel(24, 24).0)
    );
    assert!(
        dialog.form.image_pixel("$IIPIC", 48, 0).is_some(),
        "raw 75x75 backdrop fallback"
    );
    assert_eq!(inspect::dynamic_image_count(), baseline + 1);

    // Unknown icon without rarity -> "icon not found" + back_common fallback.
    dialog.set_info(
        &resources,
        info_with(Some("data/modgraphics/icons/nope.png"), None),
    );
    assert!(!dialog.icon_painted());
    let error = dialog.icon_error().expect("not found error");
    assert!(error.contains("icon not found"), "{error}");
    assert_eq!(dialog.painted_backdrop(), Some("back_common.bmp"));
    assert!(dialog.form.image_bitmap_handle("$IIPIC").is_some());
    assert_eq!(inspect::dynamic_image_count(), baseline + 1);

    // Shipped DDS icon copied into the modgraphics layout.
    let shipped_dds = Path::new(env!("CARGO_MANIFEST_DIR")).join(
        "../../ModTool_5.5/ModTool/EditorFiles/ResearchFeature/data/modgraphics/icons/icon_chocolate_0.dds",
    );
    assert!(shipped_dds.is_file(), "shipped DDS fixture exists");
    let dds_relative = "data/modgraphics/icons/icon_chocolate.dds";
    let dds_path = temp
        .path()
        .join("modgraphics")
        .join(dds_relative.replace('/', "\\"));
    fs::create_dir_all(dds_path.parent().unwrap()).unwrap();
    fs::copy(&shipped_dds, &dds_path).unwrap();

    // Explicit .dds icon path decodes through icon_ui::decode_image.
    dialog.set_info(&resources, info_with(Some(dds_relative), Some("Rare")));
    assert!(dialog.icon_painted());
    assert_eq!(dialog.painted_icon_path(), Some(dds_path.as_path()));
    assert_eq!(dialog.icon_error(), None);
    assert_eq!(dialog.painted_backdrop(), Some("back_rare.bmp"));
    let dds_composite = dialog.composited_icon().expect("DDS composite").clone();
    assert_eq!(dds_composite.dimensions(), (48, 48));
    assert_eq!(
        dialog.form.image_pixel("$IIPIC", 24, 24),
        Some(dds_composite.get_pixel(24, 24).0)
    );
    let rare_resized = image::imageops::resize(
        &rare_raw,
        ITEMINFO_ICON_SIZE,
        ITEMINFO_ICON_SIZE,
        image::imageops::FilterType::CatmullRom,
    );
    assert!(
        (0..48).any(|y| {
            (0..48).any(|x| dds_composite.get_pixel(x, y).0 != rare_resized.get_pixel(x, y).0)
        }),
        "decoded DDS icon visibly changes the composite"
    );
    assert_eq!(inspect::dynamic_image_count(), baseline + 1);

    // A .png icon name resolves the .dds sibling when the PNG is absent;
    // missing back_epic.bmp falls back to back_common.bmp.
    let png_relative = "data/modgraphics/icons/icon_chocolate.png";
    dialog.set_info(&resources, info_with(Some(png_relative), Some("Epic")));
    assert!(dialog.icon_painted());
    assert_eq!(dialog.painted_icon_path(), Some(dds_path.as_path()));
    assert_eq!(dialog.painted_backdrop(), Some("back_common.bmp"));
    assert_eq!(inspect::dynamic_image_count(), baseline + 1);

    // Absolute icon path is accepted directly.
    dialog.set_info(
        &resources,
        info_with(Some(&dds_path.to_string_lossy()), Some("Rare")),
    );
    assert!(dialog.icon_painted());
    assert_eq!(dialog.painted_icon_path(), Some(dds_path.as_path()));

    // Missing backdrop: the icon cannot be composited; honest "backdrop not
    // found" state and no image set (the fallback res lookup fails too).
    let empty_root = tempfile::tempdir().unwrap();
    let empty_res_dir = empty_root.path().join("res");
    fs::create_dir_all(&empty_res_dir).unwrap();
    let mut no_res = Resources::discover(
        None,
        Some(&empty_res_dir),
        None,
        None,
        Some(empty_root.path()),
    );
    no_res.modtool_dir = Some(temp.path().to_path_buf());
    no_res.res_dir = Some(empty_res_dir);
    let no_res_dialog = ItemInfoDialog::open(
        &no_res,
        Lang::English,
        parent.hwnd,
        info_with(Some(dds_relative), Some("Rare")),
    )
    .unwrap();
    assert!(!no_res_dialog.icon_painted());
    assert!(
        no_res_dialog
            .icon_error()
            .is_some_and(|error| error.contains("backdrop not found")),
        "{:?}",
        no_res_dialog.icon_error()
    );
    assert_eq!(no_res_dialog.painted_backdrop(), Some("back_common.bmp"));
    assert_eq!(no_res_dialog.form.image_bitmap_handle("$IIPIC"), None);
    assert_eq!(inspect::dynamic_image_count(), baseline + 1);
    drop(no_res_dialog);

    drop(dialog);
    assert_eq!(inspect::dynamic_image_count(), baseline);
}
