//! Tests for the native item preview panel (`ITEMPREVIEW_INTERNAL`, F10):
//! generated inventory, item_dict parsing, pure layout computation (rarity,
//! allocation, affects, every property row kind, header coalescing), real
//! Win32 creation, icon/picture fallback, English/German, `$ID = 0`
//! (`Temp/export/current/assets.xml`), wrapper lookup and Esc/Close.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use image::{ImageFormat, Rgba, RgbaImage};
use modtool_core::asset_xml::Document;
use modtool_gui::form::{Lang, translate};
use modtool_gui::form_data_extra::form;
use modtool_gui::itempreview_ui::{
    COL_COMMON, COL_RARE, COL_SHADE01, ItemDictionaryEntry, ItemPreview, ItemPreviewOptions,
    QUICK_WINDOW_HEIGHT, QUICK_WINDOW_WIDTH, QuickPreview, QuickPreviewOptions,
    build_item_preview_layout, build_quick_preview_layout, find_preview_wrapper,
    load_item_dictionary, parse_item_dictionary, strings_size,
};
use modtool_gui::native::{CreateOptions, NativeForm, UiEvent, inspect};
use modtool_gui::resources::Resources;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetClientRect, GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW,
    GetWindowTextW, IsWindow, SendMessageW,
};

const ITEM_GUID: &str = "1400000100";

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn shipped_res() -> PathBuf {
    workspace_root().join("ModTool_5.5/ModTool/res")
}

fn asset_xml(guid: &str) -> String {
    format!(
        r#"<ModOps>
  <ModOp GUID="191388" Type="addNextSibling">
    <Asset>
      <Template>GuildhouseItem</Template>
      <Values>
        <Standard><GUID>{guid}</GUID><Name>Test Item</Name></Standard>
        <Item><Rarity>Rare</Rarity><Allocation>Guildhouse</Allocation></Item>
        <ItemEffect>
          <EffectTargets>
            <Item><GUID>1010192</GUID></Item>
            <Item><GUID>1010207</GUID></Item>
          </EffectTargets>
        </ItemEffect>
        <FactoryUpgrade>
          <ProductivityUpgrade><Value>15</Value></ProductivityUpgrade>
          <AddedFertility>1400000999</AddedFertility>
          <AdditionalOutput>
            <Item>
              <Product>1010192</Product>
              <Amount>2</Amount>
              <AdditionalOutputCycle>3</AdditionalOutputCycle>
            </Item>
          </AdditionalOutput>
          <ReplaceInputs>
            <Item><OldInput>1010205</OldInput><NewInput>1010207</NewInput></Item>
          </ReplaceInputs>
        </FactoryUpgrade>
        <KontorUpgrade><BlockBuyShare>1</BlockBuyShare></KontorUpgrade>
        <ExpeditionAttribute>
          <BaseMorale>10</BaseMorale>
          <ExpeditionAttributes>
            <Item><Attribute>Might</Attribute><Amount>5</Amount></Item>
            <Item><Attribute>UnknownPerk</Attribute><Amount>2</Amount></Item>
          </ExpeditionAttributes>
        </ExpeditionAttribute>
      </Values>
    </Asset>
  </ModOp>
</ModOps>
"#
    )
}

fn write_texts(path: &Path, entries: &[(&str, &str)]) {
    let mut xml = String::from("<?xml version=\"1.0\"?>\n<TextExport><Texts>\n");
    for (guid, text) in entries {
        xml.push_str(&format!(
            "<Text><GUID>{guid}</GUID><Text>{text}</Text></Text>\n"
        ));
    }
    xml.push_str("</Texts></TextExport>\n");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, xml).unwrap();
}

struct Fixture {
    _temp: tempfile::TempDir,
    app: PathBuf,
    texts_dir: PathBuf,
    icon_path: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().expect("tempdir");
        let app = temp.path().join("app");
        let t_all = app.join("EditorFiles/_tAll");
        fs::create_dir_all(&t_all).unwrap();
        fs::write(
            t_all.join(format!("{ITEM_GUID} [Test Item].xml")),
            asset_xml(ITEM_GUID),
        )
        .unwrap();
        fs::write(
            t_all.join(format!("{ITEM_GUID} [Test Item_MOD].xml")),
            asset_xml(ITEM_GUID),
        )
        .unwrap();
        // Default $ID = 0 document.
        let current = app.join("Temp/export/current");
        fs::create_dir_all(&current).unwrap();
        fs::write(current.join("assets.xml"), asset_xml(ITEM_GUID)).unwrap();
        // Icon cache + icon PNG.
        let icon_path = temp.path().join("icon.png");
        let icon = RgbaImage::from_pixel(32, 32, Rgba([255, 0, 0, 255]));
        icon.save_with_format(&icon_path, ImageFormat::Png).unwrap();
        fs::write(
            app.join("Temp/icons.cache"),
            format!("{ITEM_GUID}->{}\n", icon_path.display()),
        )
        .unwrap();
        let texts_dir = temp.path().join("texts");
        write_texts(
            &texts_dir.join("texts_english.xml"),
            &[
                ("1400000100", "Test Item"),
                ("1010192", "Brick"),
                ("1010207", "Clay"),
                ("1010205", "Water"),
                ("1400000999", "Fertility X"),
                ("3922", "Might"),
            ],
        );
        write_texts(
            &texts_dir.join("texts_german.xml"),
            &[("1400000100", "Testobjekt"), ("3922", "Macht")],
        );
        Self {
            _temp: temp,
            app,
            texts_dir,
            icon_path,
        }
    }

    fn resources(&self) -> Resources {
        let res = shipped_res();
        Resources::discover(
            None,
            Some(&res),
            None,
            Some(&self.texts_dir),
            Some(&self.app),
        )
    }

    fn options(&self) -> ItemPreviewOptions {
        let mut options = ItemPreviewOptions::for_id(ITEM_GUID);
        options.position = Some((100, 120));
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
fn f10_spec_and_item_dictionary_parser() {
    let spec = form("F10").expect("F10 registered");
    assert_eq!(spec.id, "F10");
    assert_eq!(spec.function, "ITEMPREVIEW_INTERNAL");
    assert_eq!(spec.kind, "dialog_preview");
    assert_eq!(spec.inventory_total, 34);
    assert_eq!(spec.controls.len(), 34);
    assert_eq!(spec.skipped.len(), 0);
    assert_eq!(spec.menus.len(), 0);
    assert_eq!(spec.secondary_windows.len(), 0);
    assert_eq!(spec.window.width, 360);
    assert_eq!(spec.window.height, 100);
    assert_eq!(spec.window.style, 0x8000_0000);
    assert_eq!(spec.window.exstyle, 0x0008_0000);
    assert_eq!(spec.window.color_key, 0x00FF_00FF);
    assert_eq!(spec.window.background, 0x00DA_CFA7);
    assert_eq!(spec.window.source_line, 45918);
    let by_instance = |instance: &str| {
        spec.controls
            .iter()
            .find(|control| control.instance == instance)
            .unwrap_or_else(|| panic!("{instance} exists"))
    };
    let confirm = by_instance("F10-I0001");
    assert_eq!(confirm.var, "$PREVICON");
    assert_eq!(confirm.style_value, 128);
    assert_eq!(confirm.rect.x, 8);
    assert_eq!(by_instance("F10-I0002").var, "$BKLABEL");
    let title = by_instance("F10-I0034");
    assert_eq!(title.text_en, "Item Preview");
    assert_eq!(title.text_de, "Item-Vorschau");
    assert_eq!(title.font.pt, 20.0);
    assert_eq!(title.font.weight, 800);
    assert_eq!(title.font.face, "Bookman Old Style");
    assert_eq!(title.fg, 15_843_084);
    assert_eq!(title.bg, -2);
    assert_eq!(by_instance("F10-I0026").image, "top_clear.bmp");
    assert_eq!(by_instance("F10-I0033").image, "back_ne.bmp");

    // ITEMFILLDICT parser (`type->xpath#description`, no-# keeps the key).
    let dict = parse_item_dictionary(
        "header->00010#Upgrades\npercent->//FactoryUpgrade/ProductivityUpgrade/Value#Productivity\nplain->//A/B\nnot an entry\nempty->//C/D#\n",
    );
    assert_eq!(dict.len(), 4);
    assert_eq!(dict[0].kind, "header");
    assert_eq!(dict[0].xpath, "00010");
    assert_eq!(dict[0].description, "Upgrades");
    assert_eq!(dict[1].kind, "percent");
    assert_eq!(dict[1].xpath, "//FactoryUpgrade/ProductivityUpgrade/Value");
    assert_eq!(dict[1].description, "Productivity");
    assert_eq!(dict[2].kind, "plain");
    assert_eq!(dict[2].xpath, "//A/B");
    assert_eq!(dict[2].description, "plain->//A/B");
    assert_eq!(dict[3].description, "");

    let fixture = Fixture::new();
    let resources = fixture.resources();
    let shipped = load_item_dictionary(&resources);
    assert!(
        shipped.len() > 50,
        "shipped item_dict.txt entries: {}",
        shipped.len()
    );
    assert!(shipped.iter().any(|entry| entry.kind == "expedition"));
    assert!(shipped.iter().any(|entry| entry.kind == "addgoods"));
    assert!(shipped.iter().any(|entry| entry.kind == "replace"));
    assert!(shipped.iter().any(|entry| entry.kind == "end"));

    // _STRINGSIZE: short text fits, long text wraps to the max width.
    let (w, h) = strings_size("Hi", 11.0, 200, "Arial", 384);
    assert!(w > 0 && w < 384 && h > 0);
    let long = "word ".repeat(40);
    let (wrapped_w, wrapped_h) = strings_size(&long, 11.0, 200, "Arial", 344);
    assert_eq!(wrapped_w, 344);
    assert!(wrapped_h > h);
    // Overlong single word is hard-broken instead of returning a zeroed box.
    let (_, broken_h) = strings_size(&"x".repeat(200), 11.0, 200, "Arial", 160);
    assert!(broken_h > h);
}

#[test]
fn preview_layout_renders_item_properties() {
    let fixture = Fixture::new();
    let resources = fixture.resources();
    let document = Document::parse(&asset_xml(ITEM_GUID)).expect("asset XML");
    let texts = resources.load_texts(Lang::English).expect("English texts");
    let dictionary = load_item_dictionary(&resources);
    let layout = build_item_preview_layout(&document, &texts, &dictionary, Lang::English)
        .expect("layout")
        .expect("item has a GUID");

    assert_eq!(layout.guid, ITEM_GUID);
    assert_eq!(layout.name, "Test Item");
    assert_eq!(layout.rarity.as_deref(), Some("Rare"));
    assert_eq!(layout.rarity_label, translate(Lang::English, "Rare"));
    assert_eq!(layout.rarity_index, 2);
    assert_eq!(layout.rarity_color, COL_RARE);
    assert_eq!(layout.template.as_deref(), Some("GuildhouseItem"));
    assert_eq!(layout.allocation.as_deref(), Some("Guildhouse"));
    assert_eq!(layout.width, 360);
    assert!(layout.height > 100, "content grows beyond the 100 px start");
    assert_eq!(
        layout.icon_rect,
        modtool_gui::form::Rect::new(8, 44, 64, 64)
    );
    assert_eq!(
        layout.background_rect,
        modtool_gui::form::Rect::new(72, 44, 280, 64)
    );
    assert_eq!(layout.name_rect.x, 76);
    assert_eq!(layout.name_rect.w, 276);
    assert_eq!(layout.rarity_rect.y, 48 + layout.name_rect.h);
    assert_eq!(layout.rarity_rect.h, 24);
    assert_eq!(
        layout.title_rect,
        modtool_gui::form::Rect::new(16, 4, 252, 36)
    );

    let texts_out = layout.label_texts();
    let has = |text: &str| texts_out.contains(&text);
    assert!(has("Equipped in Guildhouse"), "{texts_out:?}");
    assert!(has("Affects Brick, Clay"), "{texts_out:?}");
    // Upgrades section rows.
    assert!(has("Upgrades"), "{texts_out:?}");
    assert!(has("Productivity"), "{texts_out:?}");
    assert!(has("+15%"), "{texts_out:?}");
    assert!(has("Provided Fertility"), "{texts_out:?}");
    assert!(has("Fertility X"), "{texts_out:?}");
    // addgoods (consumes 3 dictionary entries) and replace (consumes 2).
    assert!(has("Additional Supply"), "{texts_out:?}");
    assert!(has("Brick"), "{texts_out:?}");
    assert!(has("(2/3)"), "{texts_out:?}");
    assert!(has("Replace Input"), "{texts_out:?}");
    assert!(has("Water => Clay"), "{texts_out:?}");
    // Expedition block.
    assert!(has("Expedition Bonus"), "{texts_out:?}");
    assert!(has("Base Morale"), "{texts_out:?}");
    assert!(has("10"), "{texts_out:?}");
    assert!(has("Might"), "{texts_out:?}");
    assert!(has("5"), "{texts_out:?}");
    assert!(has("<<UnknownPerk>>"), "{texts_out:?}");
    assert!(has("2"), "{texts_out:?}");
    // Boolean rows only appear when true.
    assert!(has("Block buy share"), "{texts_out:?}");
    assert!(!has("Block hostile takeover"), "{texts_out:?}");
    // Headers without any rendered row are dropped; Generic is removed by
    // the trailing `end` entry while `$DY` stays advanced (legacy quirk).
    assert!(!has("Public Incidents"), "{texts_out:?}");
    assert!(!has("Rarity weight"), "{texts_out:?}");
    assert!(!has("Generic"), "{texts_out:?}");
    // Fonts/colours.
    let equipped = layout.label("Equipped in Guildhouse").expect("equipped");
    assert_eq!(equipped.font_pt, 11.0);
    assert_eq!(equipped.weight, 800);
    assert_eq!(equipped.face, "Arial");
    assert_eq!(equipped.line, 45939);
    let productivity = layout.label("Productivity").expect("productivity");
    assert_eq!(productivity.weight, 200);
    assert_eq!(productivity.line, 46003);
    let header = layout.label("Upgrades").expect("header");
    assert!(header.header);
    assert_eq!(header.weight, 800);
    assert_eq!(header.line, 46021);
    // Spacer label last.
    let spacer = layout.labels.last().expect("spacer");
    assert!(spacer.spacer);
    assert_eq!(spacer.text, " ");
    assert_eq!(spacer.font_pt, 12.0);
    assert_eq!(spacer.weight, 800);
    assert_eq!(spacer.line, 46117);
    assert_eq!(layout.height, spacer.y + 24 + spacer.h);

    // Missing rarity node → index 5, "Common", shade colour.
    let no_rarity = Document::parse(&format!(
        "<ModOps><ModOp GUID=\"1\" Type=\"replace\" Path=\"/\"><Asset><Template>CultureItem</Template>\
         <Values><Standard><GUID>{ITEM_GUID}</GUID></Standard></Values></Asset></ModOp></ModOps>"
    ))
    .unwrap();
    let layout = build_item_preview_layout(&no_rarity, &texts, &[], Lang::English)
        .unwrap()
        .unwrap();
    assert_eq!(layout.rarity, None);
    assert_eq!(layout.rarity_label, translate(Lang::English, "Common"));
    assert_eq!(layout.rarity_index, 5);
    assert_eq!(layout.rarity_color, COL_SHADE01);
    assert_eq!(layout.allocation.as_deref(), Some("Zoo"));

    // Document without Standard/GUID → Ok(None).
    let no_guid = Document::parse(
        "<ModOps><ModOp GUID=\"1\" Type=\"replace\" Path=\"/\"><Asset/></ModOp></ModOps>",
    )
    .unwrap();
    assert!(
        build_item_preview_layout(&no_guid, &texts, &[], Lang::English)
            .unwrap()
            .is_none()
    );
}

#[test]
fn item_preview_real_win32_form_icon_and_languages() {
    let fixture = Fixture::new();
    let resources = fixture.resources();
    let options = fixture.options();
    let dialog = ItemPreview::open(std::ptr::null_mut(), Lang::English, &resources, &options)
        .expect("F10 opens")
        .expect("panel shown");
    let hwnd = dialog.hwnd();
    assert_eq!(client_size(hwnd), (360, dialog.layout.height));
    // `MODTOOL_OFFSCREEN_UI=1` parks on-screen windows at (-32000, -32000);
    // the size is always preserved, the explicit position only on-screen.
    let (x, y, w, h) = window_pos(hwnd);
    assert_eq!((w, h), (360, dialog.layout.height));
    if modtool_gui::native::offscreen_ui_enabled() {
        assert_eq!((x, y), (-32000, -32000));
    } else {
        assert_eq!((x, y), (100, 120));
    }
    let exstyle = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 };
    assert_eq!(exstyle & 0x0008_0000, 0x0008_0000);
    assert_eq!(hwnd_text(hwnd), "");
    let children = inspect::children(hwnd);
    let mut by_class: BTreeMap<String, usize> = BTreeMap::new();
    for child in &children {
        *by_class.entry(child.class.clone()).or_default() += 1;
    }
    assert_eq!(
        children.len(),
        13 + dialog.layout.labels.len(),
        "{by_class:?}"
    );
    assert_eq!(
        by_class.get("Static").copied(),
        Some(12 + dialog.layout.labels.len())
    );
    assert_eq!(by_class.get("Button").copied(), Some(1));
    assert_eq!(by_class.get("SysListView32").copied(), None);

    // Fixed labels and rarity block.
    assert_eq!(instance_text(&dialog.form, "F10-I0034"), "Item Preview");
    assert_eq!(instance_text(&dialog.form, "F10-I0003"), "Test Item");
    assert_eq!(instance_text(&dialog.form, "F10-I0004"), "Rare");
    let spec_of = |instance: &str| {
        dialog
            .form
            .specs
            .iter()
            .find(|spec| spec.instance == instance)
            .unwrap()
    };
    assert_eq!(spec_of("F10-I0001").var, "$PREVICON");
    assert_eq!(
        spec_of("F10-I0001").rect,
        modtool_gui::form::Rect::new(8, 44, 64, 64)
    );
    assert!(spec_of("F10-I0001").tooltip_en.contains("Test Item"));
    assert!(spec_of("F10-I0001").tooltip_en.contains("Rare"));
    assert!(
        spec_of("F10-I0001")
            .tooltip_en
            .contains(&format!("GUID: {ITEM_GUID}"))
    );
    assert_eq!(spec_of("F10-I0002").var, "$BKLABEL");
    assert_eq!(spec_of("F10-I0002").bg, COL_RARE as i32);
    assert_eq!(spec_of("F10-I0003").bg, COL_RARE as i32);
    assert_eq!(spec_of("F10-I0003").fg, 16_777_215);
    assert_eq!(spec_of("F10-I0003").font.pt, 11.0);
    assert_eq!(spec_of("F10-I0003").font.weight, 800);
    assert_eq!(spec_of("F10-I0003").font.face, "Arial");
    assert_eq!(spec_of("F10-I0004").bg, COL_RARE as i32);
    assert_eq!(spec_of("F10-I0004").fg, 16_777_215);
    assert_eq!(spec_of("F10-I0004").rect.y, 48 + dialog.layout.name_rect.h);
    // Resolved CREATEWINDOW geometry.
    assert_eq!(
        spec_of("F10-I0026").rect,
        modtool_gui::form::Rect::new(0, 0, 360, 40)
    );
    assert_eq!(spec_of("F10-I0027").rect.h, dialog.layout.height - 40);
    assert_eq!(spec_of("F10-I0028").rect.x, 356);
    assert_eq!(spec_of("F10-I0029").rect.y, dialog.layout.height - 4);
    assert_eq!(spec_of("F10-I0031").rect.x, 344);
    assert_eq!(spec_of("F10-I0031").rect.y, dialog.layout.height - 16);
    // Dynamic labels carry the computed rows.
    let dynamic_texts: Vec<String> = dialog
        .form
        .specs
        .iter()
        .filter(|spec| spec.instance.starts_with('P'))
        .map(|spec| spec.text_en.to_owned())
        .collect();
    assert!(
        dynamic_texts
            .iter()
            .any(|text| text == "Equipped in Guildhouse")
    );
    assert!(dynamic_texts.iter().any(|text| text == "Water => Clay"));
    // Icon loaded through Temp/icons.cache + BM_SETIMAGE.
    assert_eq!(
        dialog.icon_path.as_deref(),
        Some(fixture.icon_path.as_path())
    );
    assert!(dialog.icon_loaded);
    let icon_hwnd = dialog.form.hwnd_by_var("$PREVICON").unwrap();
    let image = unsafe {
        SendMessageW(icon_hwnd, 0x00F6 /* BM_GETIMAGE */, 0, 0)
    };
    assert_ne!(image, 0, "BM_SETIMAGE set on $PREVICON");

    // Esc closes; Close event closes.
    let window = dialog.form.hwnd as isize;
    let mut dialog = dialog;
    assert!(dialog.handle_event(UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window,
    }));
    assert!(dialog.is_closed());
    assert!(!dialog.is_visible());
    drop(dialog);

    let mut dialog = ItemPreview::open(std::ptr::null_mut(), Lang::English, &resources, &options)
        .unwrap()
        .unwrap();
    let window = dialog.form.hwnd as isize;
    assert!(dialog.handle_event(UiEvent::Close { window }));
    assert!(dialog.is_closed());
    drop(dialog);

    // German open: "Item-Vorschau" title, German name/labels.
    let dialog = ItemPreview::open(std::ptr::null_mut(), Lang::German, &resources, &options)
        .unwrap()
        .unwrap();
    assert_eq!(dialog.form.lang, Lang::German);
    assert_eq!(instance_text(&dialog.form, "F10-I0034"), "Item-Vorschau");
    assert_eq!(instance_text(&dialog.form, "F10-I0003"), "Testobjekt");
    assert_eq!(
        instance_text(&dialog.form, "F10-I0004"),
        translate(Lang::German, "Rare")
    );
    drop(dialog);

    // `$CLOSE = 1` narrows top_clear by 50 px (CREATEWINDOW $BTNS).
    let mut closed_param = fixture.options();
    closed_param.close_param = 1;
    let dialog = ItemPreview::open(
        std::ptr::null_mut(),
        Lang::English,
        &resources,
        &closed_param,
    )
    .unwrap()
    .unwrap();
    let top = dialog
        .form
        .specs
        .iter()
        .find(|spec| spec.instance == "F10-I0026")
        .unwrap();
    assert_eq!(top.rect.w, 310);
    drop(dialog);

    // `$ID = 0` opens Temp/export/current/assets.xml.
    let mut default_id = fixture.options();
    default_id.id = None;
    let dialog = ItemPreview::open(std::ptr::null_mut(), Lang::English, &resources, &default_id)
        .unwrap()
        .expect("default current assets panel");
    assert_eq!(dialog.layout.guid, ITEM_GUID);
    drop(dialog);

    // Wrapper lookup preference (`$G_PREFER_MODS`).
    let editor_files = fixture.app.join("EditorFiles");
    let non_mod = find_preview_wrapper(&editor_files, ITEM_GUID, false).unwrap();
    assert!(non_mod.ends_with(format!("{ITEM_GUID} [Test Item].xml")));
    let mod_wrapper = find_preview_wrapper(&editor_files, ITEM_GUID, true).unwrap();
    assert!(mod_wrapper.ends_with(format!("{ITEM_GUID} [Test Item_MOD].xml")));

    // Disabled / missing wrapper / missing GUID → Ok(None); malformed → Err.
    let mut disabled = fixture.options();
    disabled.enabled = false;
    assert!(
        ItemPreview::open(std::ptr::null_mut(), Lang::English, &resources, &disabled)
            .unwrap()
            .is_none()
    );
    let missing = ItemPreviewOptions::for_id("999999999");
    assert!(
        ItemPreview::open(std::ptr::null_mut(), Lang::English, &resources, &missing)
            .unwrap()
            .is_none()
    );
    let missing_file = ItemPreviewOptions::for_document(fixture.app.join("Temp/missing.xml"));
    assert!(
        ItemPreview::open(
            std::ptr::null_mut(),
            Lang::English,
            &resources,
            &missing_file
        )
        .unwrap()
        .is_none()
    );
    let no_guid_file = fixture.app.join("Temp/noguid.xml");
    fs::write(
        &no_guid_file,
        "<ModOps><ModOp GUID=\"1\" Type=\"replace\" Path=\"/\"><Asset/></ModOp></ModOps>",
    )
    .unwrap();
    let no_guid = ItemPreviewOptions::for_document(&no_guid_file);
    assert!(
        ItemPreview::open(std::ptr::null_mut(), Lang::English, &resources, &no_guid)
            .unwrap()
            .is_none()
    );

    // Window with a parent alive is owned and created hidden until shown.
    let parent_window = modtool_gui::form::WindowSpec {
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
    let parent = NativeForm::create(
        &parent_window,
        &[],
        &[],
        &resources,
        Lang::English,
        CreateOptions {
            hidden: true,
            ..Default::default()
        },
    )
    .unwrap();
    let dialog = ItemPreview::open(parent.hwnd, Lang::English, &resources, &options)
        .unwrap()
        .unwrap();
    assert!(dialog.is_visible());
    drop(dialog);
}

fn other_asset_xml(guid: &str) -> String {
    format!(
        r#"<ModOps>
  <ModOp GUID="191388" Type="addNextSibling">
    <Asset>
      <Template>TownhallItem</Template>
      <Values>
        <Standard><GUID>{guid}</GUID></Standard>
        <Building><AssociatedRegions>Moderate</AssociatedRegions></Building>
      </Values>
    </Asset>
  </ModOp>
</ModOps>
"#
    )
}

#[test]
fn quick_preview_layout_matches_quickpreview_internal_rules() {
    let fixture = Fixture::new();
    let resources = fixture.resources();
    let texts = resources.load_texts(Lang::English).expect("English texts");
    let dictionary = load_item_dictionary(&resources);
    let document = Document::parse(&asset_xml(ITEM_GUID)).expect("asset XML");
    let layout = build_quick_preview_layout(&document, &texts, &dictionary, Lang::English)
        .expect("layout")
        .expect("item has a GUID");

    assert_eq!(layout.guid, ITEM_GUID);
    assert_eq!(layout.name, "Test Item");
    assert_eq!(layout.rarity.as_deref(), Some("Rare"));
    assert_eq!(layout.second_line, translate(Lang::English, "Rare"));
    assert_eq!(layout.rarity_index, 2);
    assert_eq!(layout.rarity_color, COL_RARE);
    assert!(!layout.shade);
    assert_eq!(layout.template.as_deref(), Some("GuildhouseItem"));
    assert_eq!(layout.allocation.as_deref(), Some("Guildhouse"));
    assert_eq!(layout.region, "");
    assert_eq!(layout.width, QUICK_WINDOW_WIDTH);
    assert_eq!(layout.height, QUICK_WINDOW_HEIGHT);
    // `$XOFF = 12`, `$YOFF = 10` geometry (46197–46225).
    assert_eq!(
        layout.icon_rect,
        modtool_gui::form::Rect::new(14, 52, 64, 64)
    );
    assert_eq!(
        layout.background_rect,
        modtool_gui::form::Rect::new(84, 53, 280, 64)
    );
    assert_eq!(layout.name_rect.x, 88);
    assert_eq!(layout.name_rect.y, 58);
    assert_eq!(layout.name_rect.w, 276);
    assert_eq!(layout.second_line_rect.x, 88);
    assert_eq!(layout.second_line_rect.y, 58 + layout.name_rect.h);
    assert_eq!(layout.second_line_rect.w, 276);
    assert_eq!(layout.second_line_rect.h, 24);

    let texts_out = layout.label_texts();
    let has = |text: &str| texts_out.contains(&text);
    assert!(has("Equipped in Guildhouse"), "{texts_out:?}");
    assert!(has("Affects Brick, Clay"), "{texts_out:?}");
    assert!(has("Upgrades"), "{texts_out:?}");
    assert!(has("Productivity"), "{texts_out:?}");
    assert!(has("+15%"), "{texts_out:?}");
    assert!(has("Provided Fertility"), "{texts_out:?}");
    assert!(has("Fertility X"), "{texts_out:?}");
    assert!(has("Additional Supply"), "{texts_out:?}");
    assert!(has("Brick"), "{texts_out:?}");
    assert!(has("(2/3)"), "{texts_out:?}");
    assert!(has("Replace Input"), "{texts_out:?}");
    assert!(has("Water => Clay"), "{texts_out:?}");
    assert!(has("Expedition Bonus"), "{texts_out:?}");
    assert!(has("Base Morale"), "{texts_out:?}");
    assert!(has("10"), "{texts_out:?}");
    assert!(has("Might"), "{texts_out:?}");
    assert!(has("<<UnknownPerk>>"), "{texts_out:?}");
    assert!(has("Block buy share"), "{texts_out:?}");
    assert!(!has("Block hostile takeover"), "{texts_out:?}");
    assert!(!has("Public Incidents"), "{texts_out:?}");
    assert!(!has("Rarity weight"), "{texts_out:?}");
    assert!(!has("Generic"), "{texts_out:?}");
    // No F10 spacer or title in the quick strip.
    assert!(layout.labels.iter().all(|label| !label.spacer));
    assert!(!has("Item Preview"), "{texts_out:?}");

    // First dynamic label is "Equipped in" at (20, 138), bold 11 pt Arial.
    let first = layout.labels.first().expect("first label");
    assert_eq!(first.text, "Equipped in Guildhouse");
    assert_eq!((first.x, first.y, first.w, first.h), (20, 138, 290, 24));
    assert_eq!(
        (first.font_pt, first.weight, first.face),
        (11.0, 800, "Arial")
    );
    assert_eq!(first.line, 46236);
    let affects = layout.label("Affects Brick, Clay").expect("affects");
    assert_eq!(affects.x, 20);
    assert_eq!(affects.w, 344);
    assert_eq!(affects.line, 46248);
    // Item-dict rows use QUICKPREVIEW line numbers, x = 20, and right-hand
    // values are SS_RIGHT at x = 352 - width.
    let productivity = layout.label("Productivity").expect("productivity");
    assert_eq!(productivity.x, 20);
    assert_eq!(productivity.line, 46312);
    let plus = layout.label("+15%").expect("+15%");
    assert_eq!(plus.line, 46317);
    assert_eq!(plus.style, 2, "$SS_RIGHT");
    assert_eq!(plus.x + plus.w, 352);
    let header = layout.label("Upgrades").expect("header");
    assert!(header.header);
    assert_eq!(header.line, 46337);
    assert_eq!((header.x, header.weight), (20, 800));
    let replace = layout.label("Water => Clay").expect("replace");
    assert_eq!(replace.line, 46437);
    assert_eq!(replace.x, 20);
    assert!(layout.labels.iter().all(|label| label.y <= 590));
    for label in &layout.labels {
        if label.style == 2 {
            assert_eq!(label.x + label.w, 352, "{label:?}");
        }
    }

    // Missing //Values/Item/Rarity: shade index 5, black text, second line
    // "Template, Region" (MODGETTEMPLATE + MODGETREGION, 46213).
    let no_rarity = Document::parse(&format!(
        "<ModOps><ModOp GUID=\"1\" Type=\"replace\" Path=\"/\"><Asset><Template>TownhallItem</Template>\
         <Values><Standard><GUID>{ITEM_GUID}</GUID></Standard>\
         <Building><AssociatedRegions>Moderate;Colony01</AssociatedRegions></Building></Values></Asset></ModOp></ModOps>"
    ))
    .unwrap();
    let layout = build_quick_preview_layout(&no_rarity, &texts, &dictionary, Lang::English)
        .unwrap()
        .unwrap();
    assert_eq!(layout.rarity, None);
    assert_eq!(layout.rarity_index, 5);
    assert_eq!(layout.rarity_color, COL_SHADE01);
    assert!(layout.shade);
    assert_eq!(layout.region, "Moderate;Colony01");
    assert_eq!(layout.second_line, "TownhallItem, Moderate;Colony01");
    assert_eq!(layout.allocation.as_deref(), Some("Townhall"));
    assert!(layout.label_texts().contains(&"Equipped in Townhall"));

    // Unknown rarity falls back to colour index 0 and keeps the raw label.
    let unknown_rarity = Document::parse(&format!(
        "<ModOps><ModOp GUID=\"1\" Type=\"replace\" Path=\"/\"><Asset><Template>CultureItem</Template>\
         <Values><Standard><GUID>{ITEM_GUID}</GUID></Standard>\
         <Item><Rarity>Mythic</Rarity></Item></Values></Asset></ModOp></ModOps>"
    ))
    .unwrap();
    let layout = build_quick_preview_layout(&unknown_rarity, &texts, &dictionary, Lang::English)
        .unwrap()
        .unwrap();
    assert_eq!(layout.rarity_index, 0);
    assert_eq!(layout.rarity_color, COL_COMMON);
    assert!(!layout.shade);
    assert_eq!(layout.second_line, "Mythic");
    assert_eq!(layout.allocation.as_deref(), Some("Zoo"));
    assert!(layout.label_texts().contains(&"Equipped in Zoo"));

    // QUICKPREVIEW `text` rows skip blank/whitespace values (46287); F10 does
    // not.
    let blank_text = Document::parse(
        "<ModOps><ModOp GUID=\"1\" Type=\"replace\" Path=\"/\"><Asset><Template>GuildhouseItem</Template>\
         <Values><Standard><GUID>1400000100</GUID></Standard>\
         <Item><Rarity>Rare</Rarity><Allocation>Guildhouse</Allocation></Item>\
         <EmptyText>   </EmptyText><ZeroText>0</ZeroText><SomeInt>5</SomeInt></Values></Asset></ModOp></ModOps>",
    )
    .unwrap();
    let dict = vec![
        ItemDictionaryEntry {
            kind: "text".into(),
            xpath: "//EmptyText".into(),
            description: "Empty".into(),
        },
        ItemDictionaryEntry {
            kind: "int".into(),
            xpath: "//SomeInt".into(),
            description: "TestInt".into(),
        },
    ];
    let quick = build_quick_preview_layout(&blank_text, &texts, &dict, Lang::English)
        .unwrap()
        .unwrap();
    assert!(
        !quick.label_texts().contains(&"Empty"),
        "{:?}",
        quick.label_texts()
    );
    assert!(quick.label_texts().contains(&"TestInt"));
    assert!(quick.label_texts().contains(&"+5"));
    let item = build_item_preview_layout(&blank_text, &texts, &dict, Lang::English)
        .unwrap()
        .unwrap();
    assert!(item.label_texts().contains(&"Empty"));

    // QUICKLABEL clipping (y > 590 stops, y + h > 590 clips) and the header
    // cutoff at DY >= 560 (46336/46345).
    let mut dict = Vec::new();
    for row in 0..24 {
        dict.push(ItemDictionaryEntry {
            kind: "int".into(),
            xpath: "//SomeInt".into(),
            description: format!("Row {row}"),
        });
    }
    dict.push(ItemDictionaryEntry {
        kind: "header".into(),
        xpath: "//Never".into(),
        description: "Late Header".into(),
    });
    dict.push(ItemDictionaryEntry {
        kind: "int".into(),
        xpath: "//SomeInt".into(),
        description: "After Header".into(),
    });
    let clipped = build_quick_preview_layout(&blank_text, &texts, &dict, Lang::English)
        .unwrap()
        .unwrap();
    assert!(
        clipped
            .labels
            .iter()
            .all(|label| label.y <= 590 && label.y + label.h <= 590),
        "{:?}",
        clipped.labels
    );
    assert!(
        clipped
            .labels
            .iter()
            .any(|label| label.y == 576 && label.h == 14),
        "last row clipped from 18 to 14 px at y=576: {:?}",
        clipped.labels
    );
    assert!(clipped.label_texts().contains(&"Row 23"));
    assert!(!clipped.label_texts().contains(&"Late Header"));
    assert!(!clipped.label_texts().contains(&"After Header"));

    // Document without Standard/GUID → Ok(None).
    let no_guid = Document::parse(
        "<ModOps><ModOp GUID=\"1\" Type=\"replace\" Path=\"/\"><Asset/></ModOp></ModOps>",
    )
    .unwrap();
    assert!(
        build_quick_preview_layout(&no_guid, &texts, &dictionary, Lang::English)
            .unwrap()
            .is_none()
    );
}

#[test]
fn quick_preview_real_win32_form_geometry_controls_icon_and_fallback() {
    let fixture = Fixture::new();
    // Second wrapper: missing rarity + region (shade header path).
    fs::write(
        fixture
            .app
            .join("EditorFiles/_tAll/1400000101 [Other Item].xml"),
        other_asset_xml("1400000101"),
    )
    .unwrap();
    // Malformed and GUID-less wrappers.
    fs::write(
        fixture
            .app
            .join("EditorFiles/_tAll/1400000102 [Broken].xml"),
        "<!DOCTYPE ModOps><ModOps></ModOps>",
    )
    .unwrap();
    fs::write(
        fixture
            .app
            .join("EditorFiles/_tAll/1400000103 [NoGuid].xml"),
        "<ModOps><ModOp GUID=\"1\" Type=\"replace\" Path=\"/\"><Asset/></ModOp></ModOps>",
    )
    .unwrap();
    let resources = fixture.resources();
    let mut options = QuickPreviewOptions::for_id(ITEM_GUID);
    options.position = Some((100, 120));

    let mut preview = QuickPreview::open(std::ptr::null_mut(), Lang::English, &resources, &options)
        .expect("quick preview opens")
        .expect("strip shown");
    let hwnd = preview.hwnd();
    assert_eq!(client_size(hwnd), (QUICK_WINDOW_WIDTH, QUICK_WINDOW_HEIGHT));
    let (x, y, w, h) = window_pos(hwnd);
    assert_eq!((w, h), (QUICK_WINDOW_WIDTH, QUICK_WINDOW_HEIGHT));
    if modtool_gui::native::offscreen_ui_enabled() {
        assert_eq!((x, y), (-32000, -32000));
    } else {
        assert_eq!((x, y), (100, 120));
    }
    let exstyle = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 };
    assert_eq!(exstyle & 0x0008_0000, 0x0008_0000);
    assert_eq!(hwnd_text(hwnd), "");
    assert!(preview.is_visible());
    assert!(!preview.is_closed());

    let children = inspect::children(hwnd);
    let mut by_class: BTreeMap<String, usize> = BTreeMap::new();
    for child in &children {
        *by_class.entry(child.class.clone()).or_default() += 1;
    }
    // 4 border styles + icon button + background + name + second line +
    // dynamic labels.
    assert_eq!(
        children.len(),
        4 + 1 + 1 + 1 + 1 + preview.layout.labels.len(),
        "{by_class:?}"
    );
    assert_eq!(
        by_class.get("Static").copied(),
        Some(4 + 3 + preview.layout.labels.len())
    );
    assert_eq!(by_class.get("Button").copied(), Some(1));

    let spec_of = |instance: &str| {
        preview
            .form
            .specs
            .iter()
            .find(|spec| spec.instance == instance)
            .unwrap()
    };
    // Border approximation of GDI+ rectangle (13, 51, 356×544).
    assert_eq!(
        spec_of("QP-BORDER-T").rect,
        modtool_gui::form::Rect::new(13, 51, 347, 1)
    );
    assert_eq!(
        spec_of("QP-BORDER-B").rect,
        modtool_gui::form::Rect::new(13, 595, 347, 1)
    );
    assert_eq!(
        spec_of("QP-BORDER-L").rect,
        modtool_gui::form::Rect::new(13, 51, 1, 545)
    );
    assert_eq!(
        spec_of("QP-BORDER-R").rect,
        modtool_gui::form::Rect::new(359, 51, 1, 545)
    );
    assert_eq!(spec_of("QP-BORDER-T").bg, 0);
    assert_eq!(spec_of("QP-BORDER-T").line, 46203);

    // Header specs: icon, background, name, second line.
    let icon_spec = preview
        .form
        .specs
        .iter()
        .find(|spec| spec.var == "$PREVICON")
        .expect("$PREVICON");
    assert_eq!(icon_spec.rect, modtool_gui::form::Rect::new(14, 52, 64, 64));
    assert_eq!(icon_spec.line, 46199);
    assert_eq!(icon_spec.function, "QUICKPREVIEW_INTERNAL");
    assert!(icon_spec.tooltip_en.contains("Name: Test Item"));
    assert!(icon_spec.tooltip_en.contains(&format!("GUID: {ITEM_GUID}")));
    assert_eq!(
        spec_of("QP-BK").rect,
        modtool_gui::form::Rect::new(84, 53, 280, 64)
    );
    assert_eq!(spec_of("QP-BK").bg, COL_RARE as i32);
    assert_eq!(spec_of("QP-NAME").text_en, "Test Item");
    assert_eq!(spec_of("QP-NAME").fg, 16_777_215);
    assert_eq!(spec_of("QP-NAME").bg, COL_RARE as i32);
    assert_eq!(spec_of("QP-NAME").font.pt, 11.0);
    assert_eq!(spec_of("QP-NAME").font.weight, 800);
    assert_eq!(spec_of("QP-NAME").font.face, "Arial");
    assert_eq!(
        spec_of("QP-LINE").rect,
        modtool_gui::form::Rect::new(88, 58 + preview.layout.name_rect.h, 276, 24)
    );
    assert_eq!(spec_of("QP-LINE").text_en, translate(Lang::English, "Rare"));
    assert_eq!(spec_of("QP-LINE").fg, 16_777_215);
    assert_eq!(spec_of("QP-LINE").bg, COL_RARE as i32);
    assert_eq!(spec_of("QP-LINE").line, 46225);
    let equipped_spec = preview
        .form
        .specs
        .iter()
        .find(|spec| spec.text_en == "Equipped in Guildhouse")
        .expect("Equipped spec");
    assert!(equipped_spec.instance.starts_with("QP-L"));
    assert_eq!(equipped_spec.line, 46236);
    assert_eq!(equipped_spec.font.weight, 800);
    // Icon loaded through Temp/icons.cache + BM_SETIMAGE.
    assert_eq!(
        preview.icon_path.as_deref(),
        Some(fixture.icon_path.as_path())
    );
    assert!(preview.icon_loaded);
    let icon_hwnd = preview.form.hwnd_by_var("$PREVICON").unwrap();
    let image = unsafe {
        SendMessageW(icon_hwnd, 0x00F6 /* BM_GETIMAGE */, 0, 0)
    };
    assert_ne!(image, 0, "BM_SETIMAGE set on $PREVICON");

    // set_item/show_for rebuild the strip for another asset (shade path).
    let first_hwnd = preview.hwnd();
    assert!(preview.set_item(&resources, "1400000101").unwrap());
    assert!(preview.is_visible());
    assert!(!preview.is_closed());
    assert_ne!(preview.hwnd(), first_hwnd);
    assert_eq!(unsafe { IsWindow(first_hwnd) }, 0);
    assert_eq!(preview.layout.guid, "1400000101");
    assert!(preview.layout.shade);
    assert_eq!(preview.layout.rarity_color, COL_SHADE01);
    assert_eq!(preview.layout.second_line, "TownhallItem, Moderate");
    let shade_hwnd = preview.hwnd();
    let spec_of = |instance: &str| {
        preview
            .form
            .specs
            .iter()
            .find(|spec| spec.instance == instance)
            .unwrap()
    };
    assert_eq!(spec_of("QP-BK").bg, COL_SHADE01 as i32);
    assert_eq!(spec_of("QP-BK").line, 46205);
    assert_eq!(spec_of("QP-NAME").fg, 0);
    assert_eq!(spec_of("QP-NAME").bg, COL_SHADE01 as i32);
    assert_eq!(spec_of("QP-LINE").text_en, "TownhallItem, Moderate");
    assert_eq!(spec_of("QP-LINE").line, 46213);
    assert_eq!(spec_of("QP-LINE").fg, 0);
    assert_eq!(spec_of("QP-LINE").bg, COL_SHADE01 as i32);

    // Missing wrapper / GUID-less doc → Ok(false), strip hidden honestly.
    assert!(!preview.show_for(&resources, "999999999").unwrap());
    assert!(!preview.is_visible());
    assert_eq!(
        unsafe { IsWindow(shade_hwnd) },
        1,
        "hidden form kept until next item"
    );
    assert!(!preview.set_item(&resources, "1400000103").unwrap());
    assert!(!preview.is_visible());
    // Valid item shows again on the same popup object.
    assert!(preview.show_for(&resources, ITEM_GUID).unwrap());
    assert!(preview.is_visible());
    assert_eq!(preview.layout.guid, ITEM_GUID);

    // hide/show/close and Esc/Close handling.
    preview.hide();
    assert!(!preview.is_visible());
    preview.show();
    assert!(preview.is_visible());
    let window = preview.hwnd() as isize;
    assert!(preview.handle_event(UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window,
    }));
    assert!(preview.is_closed());
    assert!(!preview.is_visible());
    preview.show();
    assert!(!preview.is_visible(), "closed strip does not reopen");
    drop(preview);

    // Close event closes too.
    let mut preview = QuickPreview::open(std::ptr::null_mut(), Lang::English, &resources, &options)
        .unwrap()
        .unwrap();
    let window = preview.hwnd() as isize;
    assert!(preview.handle_event(UiEvent::Close { window }));
    assert!(preview.is_closed());
    drop(preview);

    // German open: localized name and rarity line.
    let preview = QuickPreview::open(std::ptr::null_mut(), Lang::German, &resources, &options)
        .unwrap()
        .unwrap();
    assert_eq!(preview.form.lang, Lang::German);
    assert_eq!(preview.layout.name, "Testobjekt");
    assert_eq!(preview.layout.second_line, translate(Lang::German, "Rare"));
    assert_eq!(
        preview
            .form
            .specs
            .iter()
            .find(|spec| spec.instance == "QP-NAME")
            .unwrap()
            .text_en,
        "Testobjekt"
    );
    assert_eq!(
        preview
            .form
            .specs
            .iter()
            .find(|spec| spec.instance == "QP-LINE")
            .unwrap()
            .text_en,
        translate(Lang::German, "Rare")
    );
    assert!(
        preview
            .layout
            .label_texts()
            .iter()
            .any(|text| text.starts_with(&translate(Lang::German, "Equipped in")))
    );
    drop(preview);

    // Disabled / missing wrapper / missing GUID → Ok(None); malformed → Err.
    let mut disabled = QuickPreviewOptions::for_id(ITEM_GUID);
    disabled.enabled = false;
    assert!(
        QuickPreview::open(std::ptr::null_mut(), Lang::English, &resources, &disabled)
            .unwrap()
            .is_none()
    );
    let missing = QuickPreviewOptions::for_id("999999999");
    assert!(
        QuickPreview::open(std::ptr::null_mut(), Lang::English, &resources, &missing)
            .unwrap()
            .is_none()
    );
    let missing_file = QuickPreviewOptions::for_document(fixture.app.join("Temp/missing.xml"));
    assert!(
        QuickPreview::open(
            std::ptr::null_mut(),
            Lang::English,
            &resources,
            &missing_file
        )
        .unwrap()
        .is_none()
    );
    let broken = QuickPreviewOptions::for_id("1400000102");
    assert!(QuickPreview::open(std::ptr::null_mut(), Lang::English, &resources, &broken).is_err());
}
