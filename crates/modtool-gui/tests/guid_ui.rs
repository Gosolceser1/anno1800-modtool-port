//! Real Win32 end-to-end tests of the native GUID Manager dialog
//! (`CREATEGUIDMGR`, form F47): creation parity, `$LVMODS`/`$LVGUIDS`/
//! `$LVDBLGUIDS` population, `REFRESHGUIDLISTVIEW`, `$BTCHANGEGUID` rewrite
//! (assets + language texts, XML-aware and range-validated), `$BTFIXMODS`
//! double-GUID repair with confirmation, double-click handling, language
//! switch and the blocking modal loop.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use image::{Rgba, RgbaImage};
use modtool_features::icons::IconLibrary;
use modtool_gui::dialogs::{active_desaturation, set_desaturation_override};
use modtool_gui::form::{ControlSpec, Lang};
use modtool_gui::form_data_extra::form;
use modtool_gui::guid_ui::{COL0_WIDTH, GuidManagerDialog, GuidManagerOptions};
use modtool_gui::native::{CreateOptions, NativeForm, UiEvent, inspect};
use modtool_gui::resources::Resources;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetWindowRect, GetWindowTextLengthW, GetWindowTextW, PostMessageW, SendMessageW, WM_CLOSE,
    WM_KEYDOWN,
};

const NO_CONTROLS: &[ControlSpec] = &[];
const ASSETS: &str = "data/config/export/main/asset/assets.xml";

fn resources() -> Resources {
    Resources::discover(None, None, None, None, None)
}

fn parent_window(resources: &Resources) -> NativeForm {
    let spec = form("F47").expect("F47 spec");
    NativeForm::create(
        &spec.window,
        NO_CONTROLS,
        &[],
        resources,
        Lang::English,
        CreateOptions {
            position: Some((0, 0)),
            owner: None,
            manual_guid: false,
            hidden: true,
            initial_text: &[],
            owner_offset: None,
        },
    )
    .expect("parent window")
}

fn class_counts(form: &NativeForm) -> (BTreeMap<String, usize>, usize) {
    let children = inspect::children(form.hwnd);
    let mut by_class: BTreeMap<String, usize> = BTreeMap::new();
    for child in &children {
        *by_class.entry(child.class.clone()).or_default() += 1;
    }
    (by_class, children.len())
}

fn window_origin(hwnd: HWND) -> (i32, i32) {
    let mut rect = RECT::default();
    unsafe {
        GetWindowRect(hwnd, &mut rect);
    }
    (rect.left, rect.top)
}

fn child_rect(form: &NativeForm, var: &str) -> (i32, i32, i32, i32) {
    let id = form.control_id_for_var(var).expect("control id") as i32;
    let origin = window_origin(form.hwnd);
    let child = inspect::children(form.hwnd)
        .into_iter()
        .find(|child| child.id == id)
        .unwrap_or_else(|| panic!("{var} window"));
    (
        child.rect.0 - origin.0,
        child.rect.1 - origin.1,
        child.rect.2,
        child.rect.3,
    )
}

fn window_text(hwnd: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        let mut buffer = vec![0u16; (len.max(0) + 1) as usize];
        let written = GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32);
        String::from_utf16_lossy(&buffer[..written.max(0) as usize])
    }
}

fn has_child_text(form: &NativeForm, needle: &str) -> bool {
    inspect::children(form.hwnd)
        .into_iter()
        .any(|child| window_text(child.hwnd as HWND) == needle)
}

fn write_mod(root: &Path, folder: &str, tag: Option<&str>, assets: &str, texts: &[(&str, &str)]) {
    let dir = root.join(folder);
    std::fs::create_dir_all(&dir).expect("mod dir");
    if let Some(content_type) = tag {
        std::fs::write(
            dir.join("modtool.tag"),
            format!("[ModTool]\n{content_type}\n"),
        )
        .expect("tag");
    }
    let asset_path = dir.join(ASSETS);
    std::fs::create_dir_all(asset_path.parent().unwrap()).expect("asset dir");
    std::fs::write(&asset_path, assets).expect("assets");
    let gui = dir.join("data/config/gui");
    std::fs::create_dir_all(&gui).expect("gui dir");
    for (name, xml) in texts {
        std::fs::write(gui.join(name), xml).expect("texts");
    }
}

fn options(parent: HWND, new_mods: PathBuf, cache: PathBuf) -> GuidManagerOptions {
    GuidManagerOptions {
        parent,
        lang: Lang::English,
        new_mods_dir: new_mods,
        cache_path: cache,
        suppress_dialogs: true,
    }
}

fn write_icon(path: &Path, rgba: [u8; 4], size: u32) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    RgbaImage::from_pixel(size, size, Rgba(rgba))
        .save(path)
        .unwrap();
}

fn guid_assets(guid: &str) -> String {
    format!(
        "<Assets><Asset><Values><Standard><GUID>{guid}</GUID></Standard></Values></Asset></Assets>"
    )
}

fn send_command(dialog: &mut GuidManagerDialog, var: &str) -> bool {
    let id = dialog
        .form
        .control_id_for_var(var)
        .unwrap_or_else(|| panic!("{var} control id"));
    dialog.handle_event(UiEvent::Command {
        window: dialog.form.hwnd as isize,
        id,
        code: 0,
    })
}

fn double_click(dialog: &mut GuidManagerDialog, var: &str) -> bool {
    let id = dialog
        .form
        .control_id_for_var(var)
        .unwrap_or_else(|| panic!("{var} control id"));
    dialog.handle_event(UiEvent::Notify {
        window: dialog.form.hwnd as isize,
        id,
        code: (-3i32) as u32,
    })
}

fn row_index(dialog: &GuidManagerDialog, var: &str, column: usize, value: &str) -> Option<usize> {
    let count = dialog.form.listview_count(var);
    (0..count).find(|row| dialog.form.listview_cell(var, *row, column) == value)
}

fn lv_column_width(form: &NativeForm, var: &str, column: usize) -> i32 {
    let hwnd = form.hwnd_by_var(var).expect("listview hwnd");
    unsafe {
        SendMessageW(hwnd, 0x101D /* LVM_GETCOLUMNWIDTH */, column, 0) as i32
    }
}

#[test]
fn guid_manager_creates_real_win32_controls() {
    let res = resources();
    let parent = parent_window(&res);
    let dir = tempfile::tempdir().expect("tempdir");
    let new_mods = dir.path().join("new_mods");
    write_mod(
        &new_mods,
        "_AlphaMod",
        Some("Product"),
        "<Assets><Asset><Values><Standard><GUID>1500000001</GUID><InfoDescription>1500000002</InfoDescription></Standard></Values></Asset></Assets>",
        &[],
    );
    write_mod(
        &new_mods,
        "BetaMod",
        Some("BuildMenu"),
        "<Assets><Asset><Values><Standard><GUID>1500000011</GUID><InfoDescription>1500000012</InfoDescription></Standard></Values></Asset></Assets>",
        &[],
    );
    std::fs::create_dir_all(new_mods.join("NoTagMod")).unwrap(); // skipped (no tag)
    let cache = dir.path().join("Temp").join("guids.cache");

    let mut dialog =
        GuidManagerDialog::open(&res, options(parent.hwnd, new_mods.clone(), cache.clone()))
            .expect("guid manager");

    let (by_class, total) = class_counts(&dialog.form);
    // 21 control specs: 9 pictures + 4 labels + 3 ListViews + 5 buttons = 21
    // windows, plus one SysHeader32 per ListView = 24.
    assert_eq!(total, 24, "{by_class:?}");
    assert_eq!(by_class.get("Static").copied(), Some(13));
    assert_eq!(by_class.get("Button").copied(), Some(5));
    assert_eq!(by_class.get("SysListView32").copied(), Some(3));
    assert_eq!(by_class.get("SysHeader32").copied(), Some(3));
    assert_eq!(window_text(dialog.form.hwnd), "");
    assert!(has_child_text(&dialog.form, "GUID Manager"));
    assert!(has_child_text(&dialog.form, "MODs in .\\new_mods"));
    assert!(has_child_text(&dialog.form, "Double GUIDs found"));
    assert_eq!(dialog.form.text("$BTCHANGEGUID"), "Change selected GUID");
    assert_eq!(dialog.form.text("$BTHELPMODMAN"), "Help");
    assert_eq!(dialog.form.text("$BTFIXMODS"), "Fix double GUIDs");
    assert_eq!(dialog.form.text("$BTCLOSEMODMAN"), "Close");
    assert!(dialog.form.is_visible());
    // $BTFIXMODS starts disabled (67815 / spec enabled=false); it stays
    // disabled because the two mods share no GUID.
    assert!(!dialog.form.is_enabled_var("$BTFIXMODS"));
    assert!(dialog.form.is_enabled_var("$BTCHANGEGUID"));
    assert!(dialog.form.is_enabled_var("$BTHELPMODMAN"));
    assert!(dialog.form.is_enabled_var("$BTHELPMODMAN2"));
    assert!(dialog.form.is_enabled_var("$BTCLOSEMODMAN"));

    // Source rectangles (67861–67880).
    assert_eq!(child_rect(&dialog.form, "$LVMODS"), (16, 96, 250, 342));
    assert_eq!(child_rect(&dialog.form, "$LVGUIDS"), (276, 96, 250, 216));
    assert_eq!(
        child_rect(&dialog.form, "$LVDBLGUIDS"),
        (276, 336, 436, 100)
    );
    assert_eq!(
        child_rect(&dialog.form, "$BTCHANGEGUID"),
        (532, 96, 180, 24)
    );
    assert_eq!(
        child_rect(&dialog.form, "$BTHELPMODMAN"),
        (532, 160, 180, 24)
    );
    assert_eq!(
        child_rect(&dialog.form, "$BTCLOSEMODMAN"),
        (532, 192, 180, 24)
    );
    assert_eq!(child_rect(&dialog.form, "$BTFIXMODS"), (532, 288, 180, 24));
    assert_eq!(child_rect(&dialog.form, "$BTHELPMODMAN2"), (690, 0, 50, 40));

    // Column widths set by 67887–67889: first column 170 for all lists; the
    // ListViews are report-mode with single selection (style 29).
    for var in ["$LVMODS", "$LVGUIDS", "$LVDBLGUIDS"] {
        assert_eq!(lv_column_width(&dialog.form, var, 0), COL0_WIDTH, "{var}");
        let hwnd = dialog.form.hwnd_by_var(var).unwrap();
        let style = unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(
                hwnd,
                windows_sys::Win32::UI::WindowsAndMessaging::GWL_STYLE,
            )
        } as u32;
        assert_ne!(style & 0x1, 0, "{var} LVS_REPORT");
        assert_ne!(style & 0x4, 0, "{var} LVS_SINGLESEL");
        assert_ne!(style & 0x8, 0, "{var} LVS_SHOWSELALWAYS");
        assert_ne!(style & 0x10, 0, "{var} LVS_SORTASCENDING");
    }

    // $LVMODS rows: only tagged folders, MOD|Type, MODREADTAG = line 2.
    assert_eq!(dialog.form.listview_count("$LVMODS"), 2);
    let alpha_row = row_index(&dialog, "$LVMODS", 0, "_AlphaMod").expect("_AlphaMod row");
    let beta_row = row_index(&dialog, "$LVMODS", 0, "BetaMod").expect("BetaMod row");
    assert_eq!(
        dialog.form.listview_cell("$LVMODS", alpha_row, 1),
        "Product"
    );
    assert_eq!(
        dialog.form.listview_cell("$LVMODS", beta_row, 1),
        "BuildMenu"
    );
    assert_eq!(dialog.mods.len(), 2);
    assert_eq!(dialog.mods[0].icon, "lv_mod.bmp");
    // Per-row mod icon (67901): a 16×16 image list on $LVMODS with one shared
    // lv_mod.bmp index for every row; the GUID lists have no image list.
    assert!(dialog.form.listview_has_icons("$LVMODS"));
    assert_eq!(dialog.form.listview_image_list_count("$LVMODS"), 1);
    assert_eq!(
        dialog.form.listview_item_icon("$LVMODS", alpha_row),
        Some(0)
    );
    assert_eq!(dialog.form.listview_item_icon("$LVMODS", beta_row), Some(0));
    assert!(!dialog.form.listview_has_icons("$LVGUIDS"));
    assert!(!dialog.form.listview_has_icons("$LVDBLGUIDS"));
    assert_eq!(dialog.form.listview_item_icon("$LVGUIDS", 0), None);
    // Row 0 selected (67905) and REFRESHGUIDLISTVIEW filled the lists.
    assert_eq!(dialog.form.listview_selected("$LVMODS"), Some(0));
    let first_mod = dialog.form.listview_cell("$LVMODS", 0, 0);
    assert_eq!(
        dialog.form.text("$LBLGUIDS"),
        format!("GUIDs used in {first_mod}")
    );
    if first_mod == "_AlphaMod" {
        assert_eq!(dialog.form.listview_count("$LVGUIDS"), 2);
        assert_eq!(dialog.form.listview_cell("$LVGUIDS", 0, 0), "1500000001");
        assert_eq!(dialog.form.listview_cell("$LVGUIDS", 0, 1), "GUID");
        assert_eq!(dialog.form.listview_cell("$LVGUIDS", 1, 0), "1500000002");
        assert_eq!(dialog.form.listview_cell("$LVGUIDS", 1, 1), "Desc");
        assert_eq!(dialog.form.listview_selected("$LVGUIDS"), Some(0));
        assert_eq!(dialog.selected_guid().as_deref(), Some("1500000001"));
    }
    assert_eq!(dialog.form.listview_count("$LVDBLGUIDS"), 0);
    assert!(dialog.doubles.is_empty());
    assert!(!dialog.form.is_enabled_var("$BTFIXMODS"));

    // Language switch keeps the selection and localizes captions/labels.
    let selected_guid = dialog.selected_guid();
    dialog
        .switch_language(Lang::German, &res)
        .expect("language switch");
    assert_eq!(dialog.form.text("$BTCHANGEGUID"), "GUID ändern");
    assert_eq!(dialog.form.text("$BTHELPMODMAN"), "Hilfe");
    assert_eq!(dialog.form.text("$BTFIXMODS"), "Doppelte GUIDs korrigieren");
    assert_eq!(dialog.form.text("$BTCLOSEMODMAN"), "Schließen");
    assert!(
        dialog
            .form
            .text("$LBLGUIDS")
            .starts_with("Benutzte GUIDs in ")
    );
    assert_eq!(dialog.selected_mod().as_deref(), Some(first_mod.as_str()));
    assert_eq!(dialog.selected_guid(), selected_guid);
    assert_eq!(dialog.form.listview_count("$LVMODS"), 2);
    assert_eq!(dialog.form.listview_count("$LVGUIDS"), 2);
    // The rebuilt form re-enables the icon list and repaints every row.
    assert!(dialog.form.listview_has_icons("$LVMODS"));
    assert_eq!(dialog.form.listview_image_list_count("$LVMODS"), 1);
    for row in 0..2 {
        assert_eq!(
            dialog.form.listview_item_icon("$LVMODS", row),
            Some(0),
            "rebuilt row {row}"
        );
    }
    assert!(dialog.form.is_visible());
    drop(dialog);
}

#[test]
fn guid_manager_refreshes_changes_guid_and_validates() {
    let res = resources();
    let parent = parent_window(&res);
    let dir = tempfile::tempdir().expect("tempdir");
    let new_mods = dir.path().join("new_mods");
    write_mod(
        &new_mods,
        "_ModA",
        Some("Product"),
        "<Assets><Asset><Values><Standard><GUID>1500000000</GUID><InfoDescription>1500000001</InfoDescription></Standard></Values></Asset><!-- keep 1500000000 comment --></Assets>",
        &[
            (
                "texts_german.xml",
                "<TextExport><Texts><Text><GUID>1500000000</GUID><Text>A</Text></Text><Text><GUID>1500000001</GUID><Text>B</Text></Text></Texts></TextExport>",
            ),
            (
                "texts_english.xml",
                "<TextExport><Texts><Text><GUID>1500000001</GUID><Text>B</Text></Text></Texts></TextExport>",
            ),
        ],
    );
    // Same standard GUID as _ModA (cross-mod duplicate).
    write_mod(
        &new_mods,
        "_ModB",
        Some("Product"),
        "<Assets><Asset ref=\"1500000000\"><Values><Standard><GUID>1500000000</GUID><InfoDescription>1500000002</InfoDescription></Standard></Values></Asset><!-- 1500000000 --></Assets>",
        &[],
    );
    // Tagged mod without assets (early return / stale-row fix).
    std::fs::create_dir_all(new_mods.join("_BrokenMod")).unwrap();
    std::fs::write(
        new_mods.join("_BrokenMod").join("modtool.tag"),
        "[ModTool]\nOther\n",
    )
    .unwrap();
    let cache = dir.path().join("Temp").join("guids.cache");

    let mut dialog =
        GuidManagerDialog::open(&res, options(parent.hwnd, new_mods.clone(), cache.clone()))
            .expect("guid manager");
    assert_eq!(dialog.form.listview_count("$LVMODS"), 3);
    // Every mod row has the shared lv_mod.bmp index in sorted display order.
    assert!(dialog.form.listview_has_icons("$LVMODS"));
    assert_eq!(dialog.form.listview_image_list_count("$LVMODS"), 1);
    for row in 0..3 {
        assert_eq!(
            dialog.form.listview_item_icon("$LVMODS", row),
            Some(0),
            "row {row}"
        );
    }

    // Select _ModA and refresh via the $LVMODS double-click path (67919–67926).
    let mod_a_row = row_index(&dialog, "$LVMODS", 0, "_ModA").expect("_ModA row");
    dialog.form.listview_select("$LVMODS", mod_a_row);
    assert!(!double_click(&mut dialog, "$LVMODS"));
    assert_eq!(dialog.form.text("$LBLGUIDS"), "GUIDs used in _ModA");
    assert_eq!(dialog.form.listview_count("$LVGUIDS"), 2);
    assert_eq!(dialog.form.listview_cell("$LVGUIDS", 0, 0), "1500000000");
    assert_eq!(dialog.form.listview_cell("$LVGUIDS", 0, 1), "GUID");
    assert_eq!(dialog.form.listview_cell("$LVGUIDS", 1, 0), "1500000001");
    assert_eq!(dialog.form.listview_cell("$LVGUIDS", 1, 1), "Desc");
    assert_eq!(dialog.guids.len(), 2);
    // Double GUID scan (68018–68053) → Mod|GUID|Used in row, fix enabled.
    assert_eq!(dialog.form.listview_count("$LVDBLGUIDS"), 1);
    assert_eq!(dialog.form.listview_cell("$LVDBLGUIDS", 0, 0), "_ModB");
    assert_eq!(dialog.form.listview_cell("$LVDBLGUIDS", 0, 1), "1500000000");
    assert_eq!(dialog.form.listview_cell("$LVDBLGUIDS", 0, 2), "_ModA");
    assert_eq!(dialog.doubles.len(), 1);
    assert_eq!(dialog.doubles[0].mod_name, "_ModB");
    assert_eq!(dialog.doubles[0].first_mod, "_ModA");
    assert!(dialog.form.is_enabled_var("$BTFIXMODS"));
    // REFRESHGUIDLISTVIEW clears/re-adds the ListView rows (no selection);
    // the user picks a row to change its GUID.
    assert_eq!(dialog.form.listview_selected("$LVGUIDS"), None);
    dialog.form.listview_select("$LVGUIDS", 0);
    assert_eq!(dialog.selected_guid().as_deref(), Some("1500000000"));

    // $BTCHANGEGUID with no queued prompt value: the test hook records the
    // prompt request and does nothing.
    send_command(&mut dialog, "$BTCHANGEGUID");
    assert_eq!(
        dialog.last_notice.as_deref(),
        Some("GUID prompt requested: New GUID:")
    );
    assert!(dialog.last_change.is_none());

    // Out-of-range value (67964–67966): honest invalid notice, no rewrite.
    dialog.queued_guid_input = Some("123".to_owned());
    send_command(&mut dialog, "$BTCHANGEGUID");
    let notice = dialog.last_notice.clone().expect("invalid notice");
    assert!(notice.contains("Invalid GUID. Must be in"), "{notice}");
    assert!(notice.contains("1400000000-2100000000"), "{notice}");
    assert!(dialog.last_change.is_none());
    let assets_before =
        std::fs::read_to_string(new_mods.join("_ModA").join(ASSETS)).expect("assets");
    assert!(assets_before.contains("<GUID>1500000000</GUID>"));
    // Non-numeric garbage is rejected too (Number() fix).
    dialog.queued_guid_input = Some("1500000000abc".to_owned());
    send_command(&mut dialog, "$BTCHANGEGUID");
    assert!(dialog.last_change.is_none());
    assert!(dialog.doubles.len() == 1);

    // Empty value = GETUSERGUID cancelled: silent no-op.
    dialog.queued_guid_input = Some(String::new());
    send_command(&mut dialog, "$BTCHANGEGUID");
    assert!(dialog.last_change.is_none());

    // Valid change: rewrite assets + texts_german (XML-aware; comment kept),
    // refresh lists; the duplicate disappears because only _ModB keeps the
    // old GUID.
    dialog.queued_guid_input = Some("1600000000".to_owned());
    send_command(&mut dialog, "$BTCHANGEGUID");
    let change = dialog.last_change.clone().expect("change report");
    assert_eq!(change.old_guid, "1500000000");
    assert_eq!(change.new_guid, "1600000000");
    assert_eq!(change.mod_folder, "_ModA");
    assert!(change.asset_references >= 1, "{change:?}");
    assert_eq!(
        change.text_files_changed,
        vec!["texts_german.xml".to_owned()]
    );
    let assets_after =
        std::fs::read_to_string(new_mods.join("_ModA").join(ASSETS)).expect("assets");
    assert!(assets_after.contains("<GUID>1600000000</GUID>"));
    assert!(!assets_after.contains("<GUID>1500000000</GUID>"));
    assert!(
        assets_after.contains("<!-- keep 1500000000 comment -->"),
        "XML-aware replacement keeps comments: {assets_after}"
    );
    let german = std::fs::read_to_string(
        new_mods
            .join("_ModA")
            .join("data/config/gui/texts_german.xml"),
    )
    .expect("german texts");
    assert!(german.contains("<GUID>1600000000</GUID>"));
    assert!(german.contains("<GUID>1500000001</GUID>"));
    let english = std::fs::read_to_string(
        new_mods
            .join("_ModA")
            .join("data/config/gui/texts_english.xml"),
    )
    .expect("english texts");
    assert!(english.contains("<GUID>1500000001</GUID>"));
    // Lists refreshed: new GUID listed, duplicate list empty, fix disabled.
    assert!(
        dialog
            .guids
            .iter()
            .any(|row| row.guid == "1600000000" && row.field == "GUID"),
        "{:?}",
        dialog.guids
    );
    assert!(dialog.doubles.is_empty());
    assert_eq!(dialog.form.listview_count("$LVDBLGUIDS"), 0);
    assert!(!dialog.form.is_enabled_var("$BTFIXMODS"));
    // _ModB was not touched (comments/attributes preserved there too).
    let mod_b = std::fs::read_to_string(new_mods.join("_ModB").join(ASSETS)).expect("mod b");
    assert!(mod_b.contains("<GUID>1500000000</GUID>"));
    assert!(mod_b.contains("ref=\"1500000000\""));

    // Selecting the tagged mod without assets: refresh clears stale rows and
    // does not leave the previous mod's GUIDs on screen (deviation 4).
    let broken_row = row_index(&dialog, "$LVMODS", 0, "_BrokenMod").expect("_BrokenMod row");
    dialog.form.listview_select("$LVMODS", broken_row);
    dialog.refresh_guid_listview();
    assert_eq!(dialog.form.listview_count("$LVGUIDS"), 0);
    assert_eq!(dialog.form.listview_count("$LVDBLGUIDS"), 0);
    assert!(dialog.guids.is_empty());
    assert!(dialog.doubles.is_empty());
    assert!(!dialog.form.is_enabled_var("$BTFIXMODS"));
    assert_eq!(dialog.form.text("$LBLGUIDS"), "GUIDs used in _BrokenMod");
    drop(dialog);
}

#[test]
fn guid_manager_fixes_double_guids_and_handles_commands() {
    let res = resources();
    let parent = parent_window(&res);
    let dir = tempfile::tempdir().expect("tempdir");
    let new_mods = dir.path().join("new_mods");
    let aaa_xml = "<Assets><Asset><Values><Standard><GUID>1500000000</GUID><InfoDescription>1500000001</InfoDescription></Standard></Values></Asset></Assets>";
    write_mod(&new_mods, "aaa_mod", Some("Product"), aaa_xml, &[]);
    // Cross-mod duplicate 1500000000 + attribute reference + comment.
    write_mod(
        &new_mods,
        "bbb_mod",
        Some("Product"),
        "<Assets><Asset ref=\"1500000000\"><Values><Standard><GUID>1500000000</GUID><InfoDescription>1500000003</InfoDescription></Standard></Values></Asset><!-- 1500000000 --></Assets>",
        &[(
            "texts_german.xml",
            "<TextExport><Texts><Text><GUID>1500000000</GUID><Text>B</Text></Text></Texts></TextExport>",
        )],
    );
    // Cross-mod duplicate 1500000001.
    write_mod(
        &new_mods,
        "ccc_mod",
        Some("Product"),
        "<Assets><Asset><Values><Standard><GUID>1500000004</GUID><InfoDescription>1500000001</InfoDescription></Standard></Values></Asset></Assets>",
        &[],
    );
    let cache = dir.path().join("Temp").join("guids.cache");
    let original_aaa = std::fs::read_to_string(new_mods.join("aaa_mod").join(ASSETS)).unwrap();

    let mut dialog =
        GuidManagerDialog::open(&res, options(parent.hwnd, new_mods.clone(), cache.clone()))
            .expect("guid manager");
    assert_eq!(dialog.form.listview_count("$LVMODS"), 3);
    assert_eq!(dialog.doubles.len(), 2);
    assert_eq!(dialog.form.listview_count("$LVDBLGUIDS"), 2);
    assert!(dialog.form.is_enabled_var("$BTFIXMODS"));
    assert!(row_index(&dialog, "$LVDBLGUIDS", 0, "bbb_mod").is_some());
    assert!(row_index(&dialog, "$LVDBLGUIDS", 0, "ccc_mod").is_some());

    // Help buttons (67931–67932): INFOBOX("#guidmanager") opens the native
    // F49 HtmlPanel at #guidmanager; Esc closes the help panel only.
    assert!(!send_command(&mut dialog, "$BTHELPMODMAN"));
    assert!(dialog.last_notice.is_none(), "{:?}", dialog.last_notice);
    let panel = dialog.help_panel().expect("native help panel");
    assert!(panel.is_visible());
    assert_eq!(panel.current_tag(), "#guidmanager");
    assert!(!dialog.handle_event(UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window: 0,
    }));
    assert!(dialog.help_panel().is_none());
    assert!(!dialog.done);
    // Second Help button reuses/opens the same anchor; Close button hides it.
    assert!(!send_command(&mut dialog, "$BTHELPMODMAN2"));
    let panel = dialog.help_panel().expect("native help panel");
    assert!(panel.is_visible());
    assert_eq!(panel.current_tag(), "#guidmanager");
    let panel_hwnd = panel.hwnd() as isize;
    let exit_id = panel.form.control_id_for_var("$IDBUTTON_EXIT").unwrap();
    assert!(!dialog.handle_event(UiEvent::Command {
        window: panel_hwnd,
        id: exit_id,
        code: 0,
    }));
    assert!(dialog.help_panel().is_none());
    assert!(!dialog.done);

    // Declining the YESNO confirmation leaves the files untouched.
    dialog.queued_confirm = Some(false);
    send_command(&mut dialog, "$BTFIXMODS");
    assert!(dialog.last_fix.is_none());
    assert_eq!(dialog.doubles.len(), 2);
    assert!(
        std::fs::read_to_string(new_mods.join("bbb_mod").join(ASSETS))
            .unwrap()
            .contains("<GUID>1500000000</GUID>")
    );

    // Confirm → FIXDOUBLEGUIDS renumbers both duplicates (67933–67946).
    dialog.queued_confirm = Some(true);
    send_command(&mut dialog, "$BTFIXMODS");
    let fix = dialog.last_fix.clone().expect("fix report");
    assert_eq!(fix.scan.duplicate_guids.len(), 2);
    assert_eq!(fix.assignments.len(), 2, "{:#?}", fix.assignments);
    let notice = dialog.last_notice.clone().expect("fixed notice");
    assert_eq!(notice, "2 double GUIDs fixed");
    // First mod untouched.
    assert_eq!(
        std::fs::read_to_string(new_mods.join("aaa_mod").join(ASSETS)).unwrap(),
        original_aaa
    );
    // bbb_mod: GUID + attribute reference replaced, comment preserved; texts
    // updated. New GUIDs come from the free base (1400000000, 1400000001).
    let bbb = std::fs::read_to_string(new_mods.join("bbb_mod").join(ASSETS)).unwrap();
    assert!(bbb.contains("<GUID>1400000000</GUID>"), "{bbb}");
    assert!(bbb.contains("ref=\"1400000000\""), "{bbb}");
    assert!(!bbb.contains(">1500000000<"));
    assert!(bbb.contains("<!-- 1500000000 -->"), "{bbb}");
    let german = std::fs::read_to_string(
        new_mods
            .join("bbb_mod")
            .join("data/config/gui/texts_german.xml"),
    )
    .unwrap();
    assert!(german.contains("<GUID>1400000000</GUID>"));
    let ccc = std::fs::read_to_string(new_mods.join("ccc_mod").join(ASSETS)).unwrap();
    assert!(
        ccc.contains("<InfoDescription>1400000001</InfoDescription>"),
        "{ccc}"
    );
    // Refresh after fix: duplicate list empty, fix disabled again.
    assert!(dialog.doubles.is_empty());
    assert_eq!(dialog.form.listview_count("$LVDBLGUIDS"), 0);
    assert!(!dialog.form.is_enabled_var("$BTFIXMODS"));

    // Double-click on $LVGUIDS acts as $BTCHANGEGUID (67911–67918).
    // The refresh after FIXDOUBLEGUIDS cleared the selection.
    assert_eq!(dialog.form.listview_selected("$LVGUIDS"), None);
    dialog.form.listview_select("$LVGUIDS", 0);
    let first_guid = dialog.selected_guid().expect("selected guid after refresh");
    dialog.queued_guid_input = Some("1700000000".to_owned());
    assert!(!double_click(&mut dialog, "$LVGUIDS"));
    let change = dialog.last_change.clone().expect("double-click change");
    assert_eq!(change.old_guid, first_guid);
    assert_eq!(change.new_guid, "1700000000");

    // $BTCLOSEMODMAN closes the dialog (67968–67972).
    assert!(send_command(&mut dialog, "$BTCLOSEMODMAN"));
    assert!(dialog.done);
    drop(dialog);

    // Blocking loop: Esc closes, parent is re-enabled and foregrounded.
    // $G_DESATURATE_VALUE = -50: DESATURATEGUI_ON($PARENT, -50) (67858).
    set_desaturation_override(Some(-50));
    let parent_raw = parent.hwnd as isize;
    let dialog =
        GuidManagerDialog::open(&res, options(parent.hwnd, new_mods.clone(), cache.clone()))
            .expect("guid manager");
    let hwnd = dialog.form.hwnd as isize;
    let poster = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(80));
        let status = active_desaturation(parent_raw as HWND)
            .expect("GUID manager desaturation active during the modal loop");
        assert_eq!(status.parent, parent_raw as HWND);
        assert_eq!((status.saturation, status.step), (-50, -20));
        unsafe {
            PostMessageW(hwnd as HWND, WM_KEYDOWN, VK_ESCAPE as usize, 0);
        }
    });
    dialog.run();
    poster.join().unwrap();
    assert!(parent.is_enabled());
    assert!(
        active_desaturation(parent.hwnd).is_none(),
        "GUID manager desaturation released"
    );

    // WM_CLOSE also closes the blocking loop.
    let dialog =
        GuidManagerDialog::open(&res, options(parent.hwnd, new_mods.clone(), cache.clone()))
            .expect("guid manager");
    let hwnd = dialog.form.hwnd as isize;
    let poster = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(80));
        let status = active_desaturation(parent_raw as HWND)
            .expect("GUID manager desaturation active during the modal loop");
        assert_eq!((status.saturation, status.step), (-50, -20));
        unsafe {
            PostMessageW(hwnd as HWND, WM_CLOSE, 0, 0);
        }
    });
    dialog.run();
    poster.join().unwrap();
    assert!(parent.is_enabled());
    assert!(active_desaturation(parent.hwnd).is_none());
    set_desaturation_override(None);
}

#[test]
fn guid_manager_blends_per_guid_icons_and_repaints_on_language_switch() {
    let res = resources();
    let parent = parent_window(&res);
    let dir = tempfile::tempdir().expect("tempdir");
    let new_mods = dir.path().join("new_mods");
    let cache = dir.path().join("Temp").join("guids.cache");
    let shipped_cache =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ModTool_5.5/ModTool/Temp/icons.cache");
    let shipped_existed = shipped_cache.exists();

    // Synthetic per-GUID dictionary in the derived app dir
    // (`cache = <app>/Temp/guids.cache` → app dir `dir`, dictionary
    // `<app>/Temp/icons.cache`): two valid PNG icons and one corrupt file.
    let icons = dir.path().join("modgraphics").join("icons");
    let icon_a = icons.join("icon_a.png");
    let icon_b = icons.join("icon_b.png");
    let icon_bad = icons.join("icon_bad.png");
    write_icon(&icon_a, [255, 0, 0, 255], 32);
    write_icon(&icon_b, [0, 0, 255, 255], 32);
    std::fs::write(&icon_bad, b"not an image").unwrap();
    std::fs::create_dir_all(dir.path().join("Temp")).unwrap();
    std::fs::write(
        dir.path().join("Temp").join("icons.cache"),
        format!(
            "1500000001->{}\r\n1500000011->{}\r\n1500000099->{}\r\n",
            icon_a.display(),
            icon_b.display(),
            icon_bad.display()
        ),
    )
    .unwrap();

    write_mod(
        &new_mods,
        "_AlphaMod",
        Some("Product"),
        &guid_assets("1500000001"),
        &[],
    );
    write_mod(
        &new_mods,
        "BetaMod",
        Some("BuildMenu"),
        &guid_assets("1500000011"),
        &[],
    );
    write_mod(
        &new_mods,
        "DeltaMod",
        Some("Product"),
        &guid_assets("1500000099"),
        &[],
    );
    write_mod(
        &new_mods,
        "EpsilonMod",
        Some("Product"),
        &guid_assets("1500000001"),
        &[],
    );
    write_mod(&new_mods, "GammaMod", Some("Product"), "<ModOps/>", &[]);
    write_mod(
        &new_mods,
        "MultiMod",
        Some("Product"),
        "<Assets><Asset><Values><Standard><GUID>1999999999</GUID></Standard></Values></Asset><Asset><Values><Standard><GUID>1500000001</GUID></Standard></Values></Asset></Assets>",
        &[],
    );
    // Folder-name GUID (`MODNAMEGUID`) without any assets GUID.
    write_mod(
        &new_mods,
        "1500000011 [NamedMod]",
        Some("Product"),
        "<ModOps/>",
        &[],
    );

    let mut dialog =
        GuidManagerDialog::open(&res, options(parent.hwnd, new_mods.clone(), cache.clone()))
            .expect("guid manager");
    assert_eq!(dialog.icon_library().icons_len(), 3);
    assert_eq!(dialog.form.listview_count("$LVMODS"), 7);
    // The ListView sorts display rows (locale order); icons are assigned per
    // sorted display row by folder name, not by insertion index.
    let named_row = row_index(&dialog, "$LVMODS", 0, "1500000011 [NamedMod]").expect("named row");
    assert_ne!(
        named_row, 6,
        "sorted display order differs from insertion order"
    );
    assert_eq!(
        dialog.form.listview_item_icon("$LVMODS", named_row),
        dialog.form.listview_item_icon(
            "$LVMODS",
            row_index(&dialog, "$LVMODS", 0, "BetaMod").expect("beta row")
        )
    );
    let icon_of = |name: &str| {
        let row = row_index(&dialog, "$LVMODS", 0, name).unwrap_or_else(|| panic!("{name} row"));
        dialog.form.listview_item_icon("$LVMODS", row)
    };
    let named = icon_of("1500000011 [NamedMod]").expect("named blended icon");
    let beta = icon_of("BetaMod").expect("beta blended icon");
    let alpha = icon_of("_AlphaMod").expect("alpha blended icon");
    let epsilon = icon_of("EpsilonMod").expect("epsilon blended icon");
    let multi = icon_of("MultiMod").expect("multi blended icon");
    let gamma = icon_of("GammaMod").expect("gamma generic icon");
    let delta = icon_of("DeltaMod").expect("delta generic icon");
    // `1500000011 [NamedMod]` shares the cached index with BetaMod (GUID
    // 1500000011); duplicate GUID 1500000001 is shared by
    // _AlphaMod/EpsilonMod/MultiMod; different GUIDs get distinct blends.
    assert_eq!(named, beta);
    assert_eq!(alpha, epsilon);
    assert_eq!(alpha, multi);
    assert_ne!(alpha, named);
    // No GUID (GammaMod) and corrupt icon (DeltaMod) keep the shared generic
    // lv_mod.bmp index, distinct from the blended images.
    assert_eq!(gamma, delta);
    assert_ne!(gamma, alpha);
    assert_ne!(gamma, named);
    // 2 blended images + 1 generic lv_mod.bmp; the corrupt icon added none.
    assert_eq!(dialog.form.listview_image_list_count("$LVMODS"), 3);
    // Row GUID metadata (`ModRow::guid`).
    let guid_of = |name: &str| {
        dialog
            .mods
            .iter()
            .find(|row| row.folder == name)
            .and_then(|row| row.guid.as_deref())
    };
    assert_eq!(guid_of("_AlphaMod"), Some("1500000001"));
    assert_eq!(guid_of("BetaMod"), Some("1500000011"));
    assert_eq!(guid_of("DeltaMod"), Some("1500000099"));
    assert_eq!(guid_of("GammaMod"), None);
    assert_eq!(guid_of("MultiMod"), Some("1500000001"));
    assert_eq!(guid_of("1500000011 [NamedMod]"), Some("1500000011"));
    assert_eq!(guid_of("EpsilonMod"), Some("1500000001"));

    // Language rebuild: new form + new 16×16 image list, rows repainted in
    // display order with the same blended/generic relationships.
    dialog
        .switch_language(Lang::German, &res)
        .expect("language switch");
    assert_eq!(dialog.form.listview_count("$LVMODS"), 7);
    assert!(dialog.form.listview_has_icons("$LVMODS"));
    assert_eq!(dialog.form.listview_image_list_count("$LVMODS"), 3);
    let icon_of = |name: &str| {
        let row = row_index(&dialog, "$LVMODS", 0, name).unwrap_or_else(|| panic!("{name} row"));
        dialog.form.listview_item_icon("$LVMODS", row)
    };
    let named = icon_of("1500000011 [NamedMod]").expect("named blended icon after rebuild");
    let beta = icon_of("BetaMod").expect("beta blended icon after rebuild");
    let alpha = icon_of("_AlphaMod").expect("alpha blended icon after rebuild");
    let epsilon = icon_of("EpsilonMod").expect("epsilon blended icon after rebuild");
    let gamma = icon_of("GammaMod").expect("gamma generic icon after rebuild");
    let delta = icon_of("DeltaMod").expect("delta generic icon after rebuild");
    assert_eq!(named, beta);
    assert_eq!(alpha, epsilon);
    assert_ne!(alpha, named);
    assert_eq!(gamma, delta);
    assert_ne!(gamma, alpha);
    assert_eq!(icon_of("MultiMod"), Some(alpha));
    assert_eq!(
        dialog.selected_mod().as_deref(),
        Some("1500000011 [NamedMod]")
    );
    assert!(
        dialog
            .form
            .text("$LBLGUIDS")
            .starts_with("Benutzte GUIDs in ")
    );
    for row in 0..7 {
        assert!(
            dialog.form.listview_item_icon("$LVMODS", row).is_some(),
            "row {row}"
        );
    }
    drop(dialog);
    // The shipped read-only tree was never written.
    assert_eq!(shipped_cache.exists(), shipped_existed);
}

#[test]
fn guid_manager_open_with_icon_library_injects_synthetic_dictionary() {
    let res = resources();
    let parent = parent_window(&res);
    let dir = tempfile::tempdir().expect("tempdir");
    let new_mods = dir.path().join("new_mods");
    let cache = dir.path().join("Temp").join("guids.cache");
    write_mod(&new_mods, "_PlainMod", Some("Product"), "<ModOps/>", &[]);
    write_mod(
        &new_mods,
        "_SeamMod",
        Some("Product"),
        &guid_assets("1500000001"),
        &[],
    );
    let icon = dir.path().join("icons").join("seam.png");
    write_icon(&icon, [0, 255, 0, 255], 16);
    let mut library = IconLibrary::new();
    assert!(library.add_icon("1500000001", &icon));

    // No `Temp/icons.cache` on disk: the injected dictionary is used.
    let dialog = GuidManagerDialog::open_with_icon_library(
        &res,
        options(parent.hwnd, new_mods.clone(), cache.clone()),
        library,
    )
    .expect("guid manager with injected icons");
    assert_eq!(dialog.icon_library().icons_len(), 1);
    assert_eq!(dialog.form.listview_image_list_count("$LVMODS"), 2);
    // Sorted: _PlainMod (generic lv_mod.bmp) first, _SeamMod (blended) second.
    assert_eq!(dialog.form.listview_cell("$LVMODS", 0, 0), "_PlainMod");
    let generic = dialog
        .form
        .listview_item_icon("$LVMODS", 0)
        .expect("generic icon");
    let blended = dialog
        .form
        .listview_item_icon("$LVMODS", 1)
        .expect("blended icon");
    assert_ne!(generic, blended);
    assert_eq!(
        dialog
            .mods
            .iter()
            .find(|row| row.folder == "_SeamMod")
            .and_then(|row| row.guid.as_deref()),
        Some("1500000001")
    );
    assert_eq!(
        dialog
            .mods
            .iter()
            .find(|row| row.folder == "_PlainMod")
            .and_then(|row| row.guid.as_deref()),
        None
    );
    drop(dialog);
}
