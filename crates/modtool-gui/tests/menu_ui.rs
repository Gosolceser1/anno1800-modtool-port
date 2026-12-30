//! Native Win32 tests for the F35 `CREATEMENUGUI` build-menu editor window
//! (`menu_ui.rs`): real form creation from the generated inventory table,
//! list population / selection, add/remove/edit/paging, language switch,
//! export XML validation and the blocking wrapper.

#![allow(clippy::field_reassign_with_default)]

use std::fs;
use std::path::{Path, PathBuf};

use modtool_features::buildmenu::{
    BuildMenuLayout, ChainMode, IconTable, InsertMode, load_menu_from_db,
};
use modtool_features::editors::{FactoryIndex, Tier1Branch, Tier2Branch, TierRecipe};
use modtool_features::modmanager::CompatibilityList;
use modtool_features::settings::{HelpAnchor, HelpTarget};
use modtool_gui::form::{Lang, translate};
use modtool_gui::form_data_extra::form;
use modtool_gui::menu_ui::{
    DEFAULT_HOST_MENU, HISTORY_NOTICE, MENU_PICKER_HEIGHT, MENU_PICKER_WIDTH, MenuClose,
    MenuEditorDialog, MenuEditorOptions, MenuEditorParams, MenuEditorTarget, MenuRequest, MenuTool,
    PRODUCTS_PICKER_FILTER, PickerPlan, SWITCH_GAME_LANGUAGE_NOTICE, TIER_CHOICE_PICKER_FILTER,
    TierSlot, default_icon_table, handle_request, load_factory_index, menu_request_notice,
    open_menu_editor, plan_output_picker, plan_tier_picker, switch_editor_notice,
    tier_slot_for_var, tier_slots_from_recipe, tool_notice,
};
use modtool_gui::native::{CreateOptions, NativeForm, UiEvent, inspect};
use modtool_gui::picker_support;
use modtool_gui::resources::Resources;
use modtool_gui::texts::GameTexts;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetParent, GetWindowLongPtrW, GetWindowRect, GetWindowTextW, SendMessageW,
};

const BN_CLICKED: u16 = 0;
const BN_DOUBLECLICKED: u16 = 5;
const LVN_ITEMCHANGED: i32 = -101;
const NM_DBLCLK: i32 = -3;

fn resources() -> Resources {
    Resources::discover(None, None, None, None, None)
}

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("workspace root above crates/modtool-gui")
        .to_path_buf()
}

fn write_file(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, text).unwrap();
}

fn window_size(hwnd: HWND) -> (i32, i32) {
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    unsafe {
        GetWindowRect(hwnd, &mut rect);
    }
    (rect.right - rect.left, rect.bottom - rect.top)
}

fn exstyle(hwnd: HWND) -> u32 {
    unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 }
}

fn window_title(hwnd: HWND) -> String {
    let mut buffer = [0u16; 256];
    let len = unsafe { GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..len.max(0) as usize])
}

/// Direct children of the form (excludes nested helper windows such as a
/// ListView header or a ComboBox's inner edit).
fn direct_children(form_hwnd: HWND) -> Vec<inspect::ChildInfo> {
    inspect::children(form_hwnd)
        .into_iter()
        .filter(|child| unsafe { GetParent(child.hwnd as HWND) } == form_hwnd)
        .collect()
}

/// Count direct children of a Win32 class (case-insensitive).
fn count_class(children: &[inspect::ChildInfo], class: &str) -> usize {
    children
        .iter()
        .filter(|child| child.class.eq_ignore_ascii_case(class))
        .count()
}

/// `WS_VISIBLE` of a control from the direct-children snapshot (works while
/// the top-level window is hidden, where `IsWindowVisible` is always false).
fn child_visible(children: &[inspect::ChildInfo], form: &NativeForm, var: &str) -> bool {
    let id = form
        .control_id_for_var(var)
        .unwrap_or_else(|| panic!("control {var} has an id")) as i32;
    let child = children
        .iter()
        .find(|child| child.id == id)
        .unwrap_or_else(|| panic!("child info for {var}"));
    (child.style & 0x1000_0000) != 0
}

/// Child rectangle relative to the form's top-left corner (the snapshot from
/// `inspect::children` uses screen coordinates).
fn child_rect(
    children: &[inspect::ChildInfo],
    form: &NativeForm,
    var: &str,
) -> (i32, i32, i32, i32) {
    let id = form
        .control_id_for_var(var)
        .unwrap_or_else(|| panic!("control {var} has an id")) as i32;
    let child = children
        .iter()
        .find(|child| child.id == id)
        .unwrap_or_else(|| panic!("child info for {var}"));
    let mut origin: RECT = unsafe { std::mem::zeroed() };
    unsafe {
        GetWindowRect(form.hwnd, &mut origin);
    }
    (
        child.rect.0 - origin.left,
        child.rect.1 - origin.top,
        child.rect.2,
        child.rect.3,
    )
}

fn listview_column_count(hwnd: HWND) -> usize {
    let header = unsafe {
        SendMessageW(hwnd, 0x101F /* LVM_GETHEADER */, 0, 0)
    } as HWND;
    unsafe {
        SendMessageW(header, 0x1200 /* HDM_GETITEMCOUNT */, 0, 0) as usize
    }
}

fn listview_column_width(hwnd: HWND, column: usize) -> i32 {
    unsafe {
        SendMessageW(hwnd, 0x101D /* LVM_GETCOLUMNWIDTH */, column, 0) as i32
    }
}

fn listview_text_color(hwnd: HWND) -> u32 {
    unsafe {
        SendMessageW(hwnd, 4131 /* LVM_GETTEXTCOLOR */, 0, 0) as u32
    }
}

// ---------------------------------------------------------------------------
// Synthetic EditorFiles fixture
// ---------------------------------------------------------------------------

/// One `ConstructionCategory` menu asset inside `<ModOps>`.
fn menu_asset_modop(guid: &str, name: &str, buildings: &[&str]) -> String {
    let items: String = buildings
        .iter()
        .map(|building| format!("<Item><Building>{building}</Building></Item>"))
        .collect();
    format!(
        "<ModOp GUID=\"{guid}\" Type=\"Replace\" Path=\"/\"><Asset>\
         <Template>ConstructionCategory</Template><Values>\
         <Standard><GUID>{guid}</GUID><Name>{name}</Name></Standard>\
         <ConstructionCategory><BuildingList>{items}</BuildingList></ConstructionCategory>\
         </Values></Asset></ModOp>"
    )
}

/// Write a merged menu database, the `_lMenuAll/xml.list` summary and the
/// per-menu `all/` wrappers: `menus: &[(guid, name, [buildings])]`.
fn write_menu_files(app_dir: &Path, menus: &[(&str, &str, &[&str])]) {
    let mut database = String::from("<ModOps>");
    let mut list = String::new();
    for (guid, name, buildings) in menus {
        let modop = menu_asset_modop(guid, name, buildings);
        database.push_str(&modop);
        list.push_str(&format!("{guid} [{name}].xml\n"));
        write_file(
            &app_dir
                .join("EditorFiles/_lGlobalBuildMenu/all")
                .join(format!("{guid} [{name}].xml")),
            &format!("<ModOps>{modop}</ModOps>"),
        );
    }
    database.push_str("</ModOps>");
    write_file(
        &app_dir.join("EditorFiles/_lGlobalBuildMenu/000000 BuildMenus.xml"),
        &database,
    );
    write_file(&app_dir.join("EditorFiles/_lMenuAll/xml.list"), &list);
}

fn game_texts(dir: &Path, pairs: &[(&str, &str)]) -> GameTexts {
    let mut xml = String::from("<TextExport><Texts>");
    for (guid, text) in pairs {
        xml.push_str(&format!(
            "<Text><GUID>{guid}</GUID><Text>{text}</Text></Text>"
        ));
    }
    xml.push_str("</Texts></TextExport>");
    let path = dir.join("texts_fixture.xml");
    write_file(&path, &xml);
    GameTexts::load(&path).unwrap()
}

fn default_pairs() -> Vec<(&'static str, &'static str)> {
    vec![
        ("112790", "Arctic Menu"),
        ("1400000500", "Custom Menu"),
        ("1001", "House"),
        ("1002", "Road"),
        ("1003", "Market"),
        ("9999", "Hidden Thing"),
        ("9001", "New Object"),
        ("1400000005", "My Object"),
    ]
}

fn default_icons() -> IconTable {
    IconTable::from_pairs([
        ("1001", "icon1.png"),
        ("1002", "icon2.png"),
        ("1003", "icon3.png"),
    ])
}

struct Fixture {
    temp: tempfile::TempDir,
    layout: BuildMenuLayout,
}

impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let app_dir = temp.path().join("app");
        write_menu_files(
            &app_dir,
            &[
                ("112790", "Arctic Menu", &["1001", "1002", "1003", "9999"]),
                ("1400000500", "Custom Menu", &["1002", "1003"]),
            ],
        );
        let layout = BuildMenuLayout::new(&app_dir, temp.path().join("mods"));
        Self { temp, layout }
    }

    fn texts(&self) -> GameTexts {
        game_texts(self.temp.path(), &default_pairs())
    }
}

fn open_dialog(
    fixture: &Fixture,
    resources: &Resources,
    lang: Lang,
    current_object: &str,
    output_object: Option<&str>,
    menu_id: Option<&str>,
    icons: Option<&IconTable>,
) -> MenuEditorDialog {
    MenuEditorDialog::open(MenuEditorParams {
        parent: std::ptr::null_mut(),
        lang,
        resources,
        layout: fixture.layout.clone(),
        texts: fixture.texts(),
        icons,
        current_object: current_object.to_owned(),
        output_object: output_object.map(str::to_owned),
        menu_id: menu_id.map(str::to_owned),
    })
    .expect("F35 dialog opens")
}

// ---------------------------------------------------------------------------
// Synthetic UI event helpers
// ---------------------------------------------------------------------------

fn click(dialog: &mut MenuEditorDialog, var: &str) -> bool {
    command(dialog, var, BN_CLICKED)
}

fn double_click(dialog: &mut MenuEditorDialog, var: &str) -> bool {
    command(dialog, var, BN_DOUBLECLICKED)
}

fn command(dialog: &mut MenuEditorDialog, var: &str, code: u16) -> bool {
    let id = dialog
        .form
        .control_id_for_var(var)
        .unwrap_or_else(|| panic!("F35 control {var} exists"));
    let window = dialog.form.hwnd as isize;
    dialog.handle_event(UiEvent::Command { window, id, code })
}

fn key(dialog: &mut MenuEditorDialog, vk: u32, ctrl: bool) -> bool {
    let window = dialog.form.hwnd as isize;
    dialog.handle_event(UiEvent::Key { vk, ctrl, window })
}

fn list_notify(dialog: &mut MenuEditorDialog, code: i32) -> bool {
    let id = dialog
        .form
        .control_id_for_var("$LBUILDMENULIST")
        .expect("$LBUILDMENULIST exists");
    let window = dialog.form.hwnd as isize;
    dialog.handle_event(UiEvent::Notify {
        window,
        id,
        code: code as u32,
    })
}

fn marker_visible(dialog: &MenuEditorDialog, slot: usize) -> bool {
    dialog
        .form
        .is_visible_var(&format!("$MENUMARKERARR[{slot}]"))
}

// ---------------------------------------------------------------------------
// 1. Real Win32 creation of the generated F35 form
// ---------------------------------------------------------------------------

#[test]
fn generated_f35_form_creates_real_win32_window() {
    let resources = resources();
    let spec = form("F35").expect("F35 spec");
    // Inventory reconciliation: 87 controls + 2 menus + 17 items = 106.
    assert_eq!(spec.id, "F35");
    assert_eq!(spec.function, "CREATEMENUGUI");
    assert_eq!(spec.controls.len(), 87);
    assert_eq!(spec.menus.len(), 2);
    let menu_items: usize = spec.menus.iter().map(|menu| menu.items.len()).sum();
    assert_eq!(menu_items, 17);
    assert_eq!(spec.skipped.len(), 0);
    assert_eq!(spec.inventory_total, 106);
    assert_eq!(spec.window.title, "Factory Editor");
    assert_eq!((spec.window.width, spec.window.height), (1600, 692));
    assert_eq!(spec.window.exstyle, 0x0008_0000);

    let f35 = NativeForm::create(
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
    .expect("F35 window created");
    assert_eq!(window_size(f35.hwnd), (1600, 692));
    assert_eq!(window_title(f35.hwnd), "Factory Editor");
    assert_eq!(exstyle(f35.hwnd), 0x0008_0000);
    assert_ne!(exstyle(f35.hwnd) & 0x0008_0000, 0, "WS_EX_LAYERED");

    let children = direct_children(f35.hwnd);
    assert_eq!(children.len(), 87);
    assert_eq!(count_class(&children, "BUTTON"), 51);
    assert_eq!(count_class(&children, "STATIC"), 31);
    assert_eq!(count_class(&children, "EDIT"), 4);
    assert_eq!(count_class(&children, "SysListView32"), 1);

    // Key texts, states and geometry from the inventory.
    assert_eq!(f35.text("$BTPREVMENU"), "<");
    assert_eq!(f35.text("$BTNEXTMENU"), ">");
    assert_eq!(f35.text("$DEFPRODUCT"), "Product Editor");
    assert_eq!(f35.text("$DEFFACTORY"), "Factory Editor");
    assert_eq!(f35.text("$DEFCANCEL"), "Exit");
    assert_eq!(f35.text("$BTTIER0"), "");
    assert_eq!(f35.text("$IOUTPUTAMOUNT"), "");
    assert_eq!(f35.text("$LBUILDMENULIST"), "");
    assert!(!child_visible(&children, &f35, "$MENUMARKERARR[1]"));
    assert!(child_visible(&children, &f35, "$MENUARR[1]"));
    assert_eq!(
        child_rect(&children, &f35, "$LBUILDMENULIST"),
        (296, 492, 369, 92)
    );
    assert_eq!(child_rect(&children, &f35, "$BTTIER0"), (984, 408, 96, 96));
    assert_eq!(
        child_rect(&children, &f35, "$BTTIER3_2_1_1"),
        (792, 488, 32, 32)
    );
    assert_eq!(
        child_rect(&children, &f35, "$BTTIER3_2_1_2"),
        (792, 456, 32, 32)
    );
    assert_eq!(
        child_rect(&children, &f35, "$DEFCANCEL"),
        (1462, 644, 123, 25)
    );
    // Disabled background picture (62726).
    assert_eq!(
        unsafe { IsWindowEnabled(f35.hwnd_by_var("$BMPBACK").unwrap()) },
        0
    );
    // The generated Koda list has its stale 6-column header.
    let list_hwnd = f35.hwnd_by_var("$LBUILDMENULIST").unwrap();
    assert_eq!(listview_column_count(list_hwnd), 6);

    // Context menus: 2 popups, 13 named items (4 separators + 2 history +
    // 11 tools entries).
    assert_eq!(f35.menu_items.len(), 13);
    assert!(f35.menu_for_var("$MTOOLSCONTEXT").is_some());
    assert!(f35.menu_for_var("$MHISTORYCONTEXT").is_some());
    assert!(f35.menu_for_owner("$DEFTOOLS").is_some());
    assert!(f35.menu_items.contains_key("$M_DEFSETTINGS"));
    assert!(f35.menu_items.contains_key("$M_HIST_DEL"));
    drop(f35);

    // German inventory texts.
    let f35_de = NativeForm::create(
        &spec.window,
        spec.controls,
        spec.menus,
        &resources,
        Lang::German,
        CreateOptions {
            hidden: true,
            ..CreateOptions::default()
        },
    )
    .unwrap();
    assert_eq!(f35_de.text("$DEFPRODUCT"), "Produkte");
    assert_eq!(f35_de.text("$DEFFACTORY"), "Fabriken");
    assert_eq!(f35_de.text("$DEFCANCEL"), "Beenden");
    assert_eq!(f35_de.text("$DEFPUBLIC"), "Öffentlich");
}

// ---------------------------------------------------------------------------
// 2. Dialog population from synthetic EditorFiles
// ---------------------------------------------------------------------------

#[test]
fn menu_editor_populates_list_and_preview_from_editor_files() {
    let fixture = Fixture::new();
    let resources = resources();
    let icons = default_icons();
    let dialog = open_dialog(
        &fixture,
        &resources,
        Lang::English,
        "1002",
        None,
        None,
        Some(&icons),
    );

    // Patched 7-column list (FARMCREATEBUILDMENU 66413) with the
    // BUILDMENUCOLUMNCORRECT widths and text colour 16384.
    let list_hwnd = dialog.form.hwnd_by_var("$LBUILDMENULIST").unwrap();
    assert_eq!(listview_column_count(list_hwnd), 7);
    let widths: Vec<i32> = (0..7)
        .map(|column| listview_column_width(list_hwnd, column))
        .collect();
    assert_eq!(widths, vec![120, 62, 132, 84, 70, 0, 80]);
    assert_eq!(listview_text_color(list_hwnd), 16_384);

    // MENUSUSING("1002") seeded two rows, sorted by menu name.
    assert_eq!(dialog.list.rows.len(), 2);
    assert_eq!(dialog.form.listview_count("$LBUILDMENULIST"), 2);
    let row0: Vec<String> = dialog.form.listview_cells("$LBUILDMENULIST", 0, 7);
    assert_eq!(
        row0,
        vec![
            "Arctic Menu".to_owned(),
            "replace".to_owned(),
            "Road".to_owned(),
            "112790".to_owned(),
            "1002".to_owned(),
            "2".to_owned(),
            "1".to_owned(),
        ]
    );
    let row1: Vec<String> = dialog.form.listview_cells("$LBUILDMENULIST", 1, 7);
    assert_eq!(row1[0], "Custom Menu");
    assert_eq!(row1[3], "1400000500");
    assert_eq!(row1[4], "1002");
    assert_eq!(row1[5], "2");
    assert_eq!(dialog.form.listview_selected("$LBUILDMENULIST"), Some(0));
    assert_eq!(dialog.build_menu_guid, "112790");
    assert_eq!(dialog.form.text("$IBUILDMENUGUID"), "112790");

    // LOADMENU drops the entry without an icon (9999).
    assert_eq!(dialog.editor.loaded_menu, vec!["1001", "1002", "1003"]);
    assert_eq!(dialog.editor.selected_index, Some(2));
    assert_eq!(dialog.editor.mode, InsertMode::Replace);
    assert_eq!(dialog.editor.page_start, 0);

    // Preview: slot 2 is the replacement marker for the current object.
    assert_eq!(dialog.form.text("$MENUARR[1]"), "1001");
    assert_eq!(dialog.form.text("$MENUARR[2]"), "1002");
    assert_eq!(dialog.form.text("$MENUARR[3]"), "1003");
    assert_eq!(dialog.form.text("$MENUARR[4]"), "");
    assert_eq!(dialog.form.text("$HLASTBUTTON"), "");
    assert!(marker_visible(&dialog, 2));
    assert!(!marker_visible(&dialog, 1));
    assert!(!marker_visible(&dialog, 3));
    let preview = dialog.preview();
    assert_eq!(preview.marker_position, Some(2));
    assert_eq!(preview.selected_slot, Some(2));
    assert!(!preview.can_page_prev);
    assert!(!preview.can_page_next);
    drop(dialog);

    // Explicit icon table missing 1002: the selection GUID is not found and
    // the icon filter keeps only 1001/1003.
    let reduced = IconTable::from_pairs([("1001", "a.png"), ("1003", "c.png")]);
    let dialog = open_dialog(
        &fixture,
        &resources,
        Lang::English,
        "1002",
        None,
        None,
        Some(&reduced),
    );
    assert_eq!(dialog.editor.loaded_menu, vec!["1001", "1003"]);
    assert_eq!(dialog.editor.selected_index, None);
    assert_eq!(dialog.form.text("$MENUARR[1]"), "1001");
    assert_eq!(dialog.form.text("$MENUARR[2]"), "1003");
    assert_eq!(dialog.form.text("$MENUARR[3]"), "");
    assert_eq!(dialog.preview().marker_position, None);
    drop(dialog);

    // No icon table: default_icon_table marks every building of the database
    // (including 9999) as icon-bearing.
    let auto = default_icon_table(&fixture.layout);
    assert!(auto.contains("1001") && auto.contains("1002") && auto.contains("1003"));
    assert!(auto.contains("9999"));
    let dialog = open_dialog(
        &fixture,
        &resources,
        Lang::English,
        "1002",
        None,
        None,
        None,
    );
    assert_eq!(
        dialog.editor.loaded_menu,
        vec!["1001", "1002", "1003", "9999"]
    );
    assert_eq!(dialog.form.text("$MENUARR[4]"), "9999");
    drop(dialog);

    // Explicit host menu without seeded rows (no object) falls back to the
    // wrapper file when no merged database exists.
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path().join("app");
    write_file(
        &app.join("EditorFiles/_lGlobalBuildMenu/all/112790 [Arctic Menu].xml"),
        &format!(
            "<ModOps>{}</ModOps>",
            menu_asset_modop("112790", "Arctic Menu", &["1001", "1002"])
        ),
    );
    let layout = BuildMenuLayout::new(&app, temp.path().join("mods"));
    let texts = game_texts(temp.path(), &default_pairs());
    let dialog = MenuEditorDialog::open(MenuEditorParams {
        parent: std::ptr::null_mut(),
        lang: Lang::English,
        resources: &resources,
        layout,
        texts,
        icons: Some(&icons),
        current_object: String::new(),
        output_object: None,
        menu_id: Some("112790".to_owned()),
    })
    .unwrap();
    assert_eq!(dialog.editor.loaded_menu, vec!["1001", "1002"]);
    assert_eq!(dialog.form.text("$MENUARR[2]"), "1002");
    assert!(dialog.list.rows.is_empty());
    // No MENUSUSING seeding without an object.
    assert_eq!(dialog.form.listview_count("$LBUILDMENULIST"), 0);
}

// ---------------------------------------------------------------------------
// 3. Preview selection, paging, insert modes, keys
// ---------------------------------------------------------------------------

fn big_menu_fixture() -> (tempfile::TempDir, BuildMenuLayout, GameTexts, IconTable) {
    let temp = tempfile::tempdir().unwrap();
    let app_dir = temp.path().join("app");
    let buildings: Vec<String> = (1..=20).map(|index| format!("{}", 1000 + index)).collect();
    let building_refs: Vec<&str> = buildings.iter().map(String::as_str).collect();
    write_menu_files(&app_dir, &[("112790", "Big Menu", &building_refs)]);
    let layout = BuildMenuLayout::new(&app_dir, temp.path().join("mods"));
    let mut pairs: Vec<(String, String)> = vec![
        ("112790".to_owned(), "Big Menu".to_owned()),
        ("9001".to_owned(), "New Object".to_owned()),
    ];
    let mut icons = IconTable::new();
    for (offset, building) in buildings.iter().enumerate() {
        pairs.push((building.clone(), format!("Item {:02}", offset + 1)));
        icons.insert(building.clone(), format!("icon{offset}.png"));
    }
    let pair_refs: Vec<(&str, &str)> = pairs
        .iter()
        .map(|(guid, text)| (guid.as_str(), text.as_str()))
        .collect();
    let texts = game_texts(temp.path(), &pair_refs);
    (temp, layout, texts, icons)
}

#[test]
fn menu_editor_preview_selection_paging_and_modes() {
    let (temp, layout, texts, icons) = big_menu_fixture();
    let resources = resources();
    let mut dialog = MenuEditorDialog::open(MenuEditorParams {
        parent: std::ptr::null_mut(),
        lang: Lang::English,
        resources: &resources,
        layout,
        texts,
        icons: Some(&icons),
        current_object: "9001".to_owned(),
        output_object: None,
        menu_id: Some("112790".to_owned()),
    })
    .unwrap();

    assert_eq!(dialog.editor.loaded_menu.len(), 20);
    assert_eq!(dialog.preview().page_start, 0);
    assert_eq!(dialog.form.text("$MENUARR[1]"), "1001");
    assert_eq!(dialog.form.text("$MENUARR[15]"), "1015");
    assert!(dialog.preview().can_page_next);
    assert!(!dialog.preview().can_page_prev);
    assert!(!marker_visible(&dialog, 1));

    // $BTNEXTMENU / $BTPREVMENU page the 15-slot window (67541–67575).
    click(&mut dialog, "$BTNEXTMENU");
    assert_eq!(dialog.preview().page_start, 1);
    assert_eq!(dialog.form.text("$MENUARR[1]"), "1002");
    assert_eq!(dialog.form.text("$MENUARR[15]"), "1016");
    click(&mut dialog, "$BTPREVMENU");
    assert_eq!(dialog.preview().page_start, 0);
    assert_eq!(dialog.form.text("$MENUARR[1]"), "1001");
    for _ in 0..25 {
        click(&mut dialog, "$BTNEXTMENU");
    }
    assert_eq!(dialog.preview().page_start, 5);
    assert_eq!(dialog.form.text("$MENUARR[1]"), "1006");
    assert_eq!(dialog.form.text("$MENUARR[15]"), "1020");
    assert!(dialog.preview().can_page_prev);
    assert!(!dialog.preview().can_page_next);
    click(&mut dialog, "$BTNEXTMENU");
    assert_eq!(dialog.preview().page_start, 5, "clamped at the last page");
    assert!(dialog.preview().can_page_prev);
    assert!(!dialog.preview().can_page_next);

    // Click $MENUARR[3] (1008): $HLASTBUTTON + selection + marker after it.
    click(&mut dialog, "$MENUARR[3]");
    assert_eq!(dialog.last_button_guid, "1008");
    assert_eq!(dialog.form.text("$HLASTBUTTON"), "1008");
    assert_eq!(dialog.editor.selected_index, Some(8));
    let preview = dialog.preview();
    assert_eq!(preview.selected_slot, Some(3));
    assert_eq!(preview.marker_position, Some(4));
    assert_eq!(preview.slots[2].guid, "1008");
    assert_eq!(preview.slots[3].guid, "9001");
    assert_eq!(dialog.form.text("$MENUARR[4]"), "9001");
    assert!(marker_visible(&dialog, 4));
    assert!(!marker_visible(&dialog, 3));

    // PageUp/PageDown keys move the page without losing the selection.
    key(&mut dialog, 0x21 /* PageUp */, false);
    assert_eq!(dialog.preview().page_start, 4);
    key(&mut dialog, 0x22 /* PageDown */, false);
    assert_eq!(dialog.preview().page_start, 5);
    assert_eq!(dialog.editor.selected_index, Some(8));

    // Ctrl+B toggles the insert preview (CBUILDMENUMODE 67594–67603).
    key(&mut dialog, 0x42 /* B */, true);
    assert!(!dialog.editor.insert_enabled);
    let preview = dialog.preview();
    assert_eq!(preview.marker_position, None);
    assert_eq!(preview.slots[2].guid, "1008");
    assert_eq!(dialog.form.text("$MENUARR[3]"), "1008");
    assert_eq!(dialog.form.text("$MENUARR[4]"), "1009");
    assert!(!marker_visible(&dialog, 4));
    key(&mut dialog, 0x42 /* B */, true);
    assert!(dialog.editor.insert_enabled);

    // Ctrl+M cycles after → replace → before (67652–67677).
    key(&mut dialog, 0x4D /* M */, true);
    assert_eq!(dialog.editor.mode, InsertMode::Replace);
    let preview = dialog.preview();
    assert_eq!(preview.marker_position, Some(3));
    assert_eq!(preview.slots[2].guid, "9001");
    assert_eq!(dialog.form.text("$MENUARR[3]"), "9001");
    assert_eq!(dialog.form.text("$MENUARR[4]"), "1009");
    assert!(marker_visible(&dialog, 3));
    key(&mut dialog, 0x4D /* M */, true);
    assert_eq!(dialog.editor.mode, InsertMode::Before);
    let preview = dialog.preview();
    assert_eq!(preview.marker_position, Some(3));
    assert_eq!(preview.selected_slot, Some(4));
    assert_eq!(preview.slots[2].guid, "9001");
    assert_eq!(preview.slots[3].guid, "1008");
    assert_eq!(dialog.form.text("$MENUARR[3]"), "9001");
    assert_eq!(dialog.form.text("$MENUARR[4]"), "1008");
    key(&mut dialog, 0x4D /* M */, true);
    assert_eq!(dialog.editor.mode, InsertMode::After);
    dialog.set_insert_mode(InsertMode::Before);
    assert_eq!(dialog.form.text("$MENUARR[3]"), "9001");
    dialog.set_insert_mode(InsertMode::After);
    assert_eq!(dialog.form.text("$MENUARR[4]"), "9001");

    // Esc cancels, Enter accepts, $DEFCANCEL exits.
    assert!(key(&mut dialog, 0x1B, false));
    assert!(dialog.done);
    assert_eq!(dialog.close_reason, MenuClose::Cancelled);
    drop(dialog);

    let mut enter = MenuEditorDialog::open(MenuEditorParams {
        parent: std::ptr::null_mut(),
        lang: Lang::English,
        resources: &resources,
        layout: BuildMenuLayout::new(
            workspace_root().join("target/tmp/menu-ui-no-such-app"),
            workspace_root().join("target/tmp/menu-ui-no-such-mods"),
        ),
        texts: game_texts(temp.path(), &default_pairs()),
        icons: None,
        current_object: String::new(),
        output_object: None,
        menu_id: Some("112790".to_owned()),
    })
    .unwrap();
    // Missing database: empty preview, no error in open (notice recorded).
    assert!(enter.editor.loaded_menu.is_empty());
    assert!(key(&mut enter, 0x0D, false));
    assert!(enter.done);
    assert_eq!(enter.close_reason, MenuClose::Accepted);
    drop(enter);

    let mut exit = MenuEditorDialog::open(MenuEditorParams {
        parent: std::ptr::null_mut(),
        lang: Lang::English,
        resources: &resources,
        layout: BuildMenuLayout::new(
            workspace_root().join("target/tmp/menu-ui-no-such-app"),
            workspace_root().join("target/tmp/menu-ui-no-such-mods"),
        ),
        texts: game_texts(temp.path(), &default_pairs()),
        icons: None,
        current_object: String::new(),
        output_object: None,
        menu_id: None,
    })
    .unwrap();
    assert!(click(&mut exit, "$DEFCANCEL"));
    assert!(exit.done);
    assert_eq!(exit.close_reason, MenuClose::Exit);
}

// ---------------------------------------------------------------------------
// 4. Build-menu list: add, replace, remove, edit fallback, language switch
// ---------------------------------------------------------------------------

#[test]
fn menu_editor_list_add_remove_edit_and_language_switch() {
    let fixture = Fixture::new();
    let resources = resources();
    let icons = default_icons();
    let mut dialog = open_dialog(
        &fixture,
        &resources,
        Lang::English,
        "9001",
        None,
        Some("112790"),
        Some(&icons),
    );
    assert!(dialog.list.rows.is_empty());

    // Select 1002 in the preview and add it (Insert = BTADDBUILDMENU).
    click(&mut dialog, "$MENUARR[2]");
    assert_eq!(dialog.editor.selected_index, Some(2));
    assert_eq!(dialog.last_button_guid, "1002");
    key(&mut dialog, 0x2D /* Insert */, false);
    assert_eq!(dialog.list.rows.len(), 1);
    assert_eq!(dialog.form.listview_count("$LBUILDMENULIST"), 1);
    let row: Vec<String> = dialog.form.listview_cells("$LBUILDMENULIST", 0, 7);
    assert_eq!(
        row,
        vec![
            "Arctic Menu".to_owned(),
            "after".to_owned(),
            "Road".to_owned(),
            "112790".to_owned(),
            "1002".to_owned(),
            "1".to_owned(),
            "2".to_owned(),
        ]
    );

    // Mode "after" shows the inserted 9001 in slot 3, so 1003 is slot 4.
    // Switch to replace and add 1003: same host menu replaces the row.
    click(&mut dialog, "$MENUARR[4]");
    assert_eq!(dialog.editor.selected_index, Some(3));
    assert_eq!(dialog.last_button_guid, "1003");
    key(&mut dialog, 0x4D /* M */, true);
    assert_eq!(dialog.editor.mode, InsertMode::Replace);
    assert!(dialog.add_selection_to_list());
    assert_eq!(dialog.list.rows.len(), 1);
    let row: Vec<String> = dialog.form.listview_cells("$LBUILDMENULIST", 0, 7);
    assert_eq!(row[1], "replace");
    assert_eq!(row[2], "Market");
    assert_eq!(row[4], "1003");
    assert_eq!(row[5], "2");
    assert_eq!(row[6], "3");

    // Second host menu in "before" mode: second row, sorted by menu name.
    dialog.load_host_menu("1400000500");
    assert_eq!(dialog.editor.loaded_menu, vec!["1002", "1003"]);
    assert_eq!(dialog.form.text("$MENUARR[1]"), "1002");
    click(&mut dialog, "$MENUARR[1]");
    dialog.set_insert_mode(InsertMode::Before);
    assert!(dialog.add_selection_to_list());
    assert_eq!(dialog.list.rows.len(), 2);
    assert_eq!(dialog.form.listview_count("$LBUILDMENULIST"), 2);
    let row1: Vec<String> = dialog.form.listview_cells("$LBUILDMENULIST", 1, 7);
    assert_eq!(
        row1,
        vec![
            "Custom Menu".to_owned(),
            "before".to_owned(),
            "Road".to_owned(),
            "1400000500".to_owned(),
            "1002".to_owned(),
            "0".to_owned(),
            "1".to_owned(),
        ]
    );

    // Selecting list row 0 loads its host menu, mode and position
    // (CHECKBUILDMENU 67527–67539, LVN_ITEMCHANGED).
    dialog.form.listview_select("$LBUILDMENULIST", 0);
    list_notify(&mut dialog, LVN_ITEMCHANGED);
    assert_eq!(dialog.build_menu_guid, "112790");
    assert_eq!(dialog.form.text("$IBUILDMENUGUID"), "112790");
    assert_eq!(dialog.editor.mode, InsertMode::Replace);
    assert_eq!(dialog.editor.selected_index, Some(3));
    assert_eq!(dialog.preview().marker_position, Some(3));
    // Replace: 1003 (the third and last item) is shown as the replacement.
    assert_eq!(dialog.form.text("$MENUARR[3]"), "9001");
    assert_eq!(dialog.form.text("$MENUARR[4]"), "");
    assert!(marker_visible(&dialog, 3));

    // Double-click emits EditFallbackPosition; edit + validation.
    list_notify(&mut dialog, NM_DBLCLK);
    assert_eq!(
        dialog.take_requests(),
        vec![MenuRequest::EditFallbackPosition { row: 0 }]
    );
    assert!(dialog.edit_row_fallback(0, "5"));
    assert_eq!(dialog.form.listview_cell("$LBUILDMENULIST", 0, 6), "5");
    assert!(!dialog.edit_row_fallback(0, "5"), "unchanged value");
    assert!(!dialog.edit_row_fallback(0, "  "));
    assert!(!dialog.edit_row_fallback(0, "abc"));
    let notices = dialog.take_notices();
    assert_eq!(notices.len(), 1);
    assert!(notices[0].contains("not a valid integer"), "{}", notices[0]);
    assert!(!dialog.edit_row_fallback(0, "-1"));
    let notices = dialog.take_notices();
    assert!(notices[0].contains("negative"), "{}", notices[0]);
    assert!(!dialog.edit_row_fallback(99, "1"));
    assert_eq!(dialog.form.listview_cell("$LBUILDMENULIST", 0, 6), "5");
    assert!(dialog.edit_selected_fallback("7"));
    assert_eq!(dialog.form.listview_cell("$LBUILDMENULIST", 0, 6), "7");

    // Delete removes the selected row and re-activates row 0.
    dialog.form.listview_select("$LBUILDMENULIST", 1);
    key(&mut dialog, 0x2E /* Delete */, false);
    assert_eq!(dialog.list.rows.len(), 1);
    assert_eq!(dialog.form.listview_count("$LBUILDMENULIST"), 1);
    assert_eq!(dialog.form.listview_selected("$LBUILDMENULIST"), Some(0));
    assert_eq!(dialog.build_menu_guid, "112790");
    assert_eq!(dialog.editor.mode, InsertMode::Replace);

    // Add the second row again, then Ctrl+Delete clears the list.
    dialog.load_host_menu("1400000500");
    click(&mut dialog, "$MENUARR[1]");
    dialog.set_insert_mode(InsertMode::Before);
    assert!(dialog.add_selection_to_list());
    assert_eq!(dialog.list.rows.len(), 2);
    key(&mut dialog, 0x2E /* Delete */, true);
    assert!(dialog.list.rows.is_empty());
    assert_eq!(dialog.form.listview_count("$LBUILDMENULIST"), 0);

    // Double-clicking a preview button selects it and adds it to the list
    // ($IDBUTTONDCLICK → $BTADDBUILDMENU, 71851–71853).
    dialog.load_host_menu("112790");
    dialog.set_insert_mode(InsertMode::After);
    double_click(&mut dialog, "$MENUARR[2]");
    assert_eq!(dialog.list.rows.len(), 1);
    assert_eq!(
        dialog.row_cells(0),
        Some([
            "Arctic Menu".to_owned(),
            "after".to_owned(),
            "Road".to_owned(),
            "112790".to_owned(),
            "1002".to_owned(),
            "1".to_owned(),
            "2".to_owned(),
        ])
    );
    assert_eq!(dialog.editor.selected_index, Some(2));
    assert_eq!(dialog.last_button_guid, "1002");

    // Language switch ($BTSWITCHLANG): click the flag button; captions,
    // labels and list re-localise while preview/list state survives the form
    // rebuild.
    click(&mut dialog, "$MENUARR[2]");

    assert!(!click(&mut dialog, "$BTSWITCHLANG"));
    assert_eq!(dialog.lang, Lang::German);
    assert_eq!(dialog.form.text("$DEFPRODUCT"), "Produkte");
    assert_eq!(dialog.form.text("$DEFCANCEL"), "Beenden");
    assert_eq!(dialog.form.listview_cell("$LBUILDMENULIST", 0, 1), "hinter");
    assert_eq!(dialog.form.listview_cell("$LBUILDMENULIST", 0, 2), "Road");
    assert_eq!(
        listview_column_count(dialog.form.hwnd_by_var("$LBUILDMENULIST").unwrap()),
        7
    );
    assert_eq!(
        listview_text_color(dialog.form.hwnd_by_var("$LBUILDMENULIST").unwrap()),
        16_384
    );
    // Preview state survived: item 2 selected, 9001 inserted after it.
    assert_eq!(dialog.editor.menu_id, "112790");
    assert_eq!(dialog.editor.loaded_menu, vec!["1001", "1002", "1003"]);
    assert_eq!(dialog.editor.selected_index, Some(2));
    assert_eq!(dialog.editor.mode, InsertMode::After);
    assert_eq!(dialog.form.text("$HLASTBUTTON"), "1002");
    assert_eq!(dialog.form.text("$IBUILDMENUGUID"), "112790");
    assert_eq!(dialog.form.text("$MENUARR[1]"), "1001");
    assert_eq!(dialog.form.text("$MENUARR[3]"), "9001");
    assert!(marker_visible(&dialog, 3));
    assert_eq!(
        dialog.take_requests(),
        vec![MenuRequest::LanguageChanged(Lang::German)]
    );

    // Toggle back to English.
    click(&mut dialog, "$BTSWITCHLANG");
    assert_eq!(dialog.lang, Lang::English);
    assert_eq!(dialog.form.text("$DEFPRODUCT"), "Product Editor");
    assert_eq!(dialog.form.listview_cell("$LBUILDMENULIST", 0, 1), "after");
    assert_eq!(
        dialog.take_requests(),
        vec![MenuRequest::LanguageChanged(Lang::English)]
    );
}

// ---------------------------------------------------------------------------
// 5. OUTPUTBUILDMENU export + validation
// ---------------------------------------------------------------------------

#[test]
fn menu_editor_export_xml_round_trip_and_validation() {
    let fixture = Fixture::new();
    let resources = resources();
    let icons = default_icons();
    let mut dialog = open_dialog(
        &fixture,
        &resources,
        Lang::English,
        "1400000005",
        None,
        Some("112790"),
        Some(&icons),
    );
    assert!(dialog.list.rows.is_empty());

    // Row 1: original menu 112790, 1002 "after" (emergency 2).
    click(&mut dialog, "$MENUARR[2]");
    assert!(dialog.add_selection_to_list());
    // Row 2: mod-range menu 1400000500, 1002 "replace" (emergency 1).
    dialog.load_host_menu("1400000500");
    click(&mut dialog, "$MENUARR[1]");
    dialog.set_insert_mode(InsertMode::Replace);
    assert!(dialog.add_selection_to_list());
    assert_eq!(dialog.list.rows.len(), 2);
    // Selection is item 1 (1002) of the custom menu -> cursor position 1.
    assert_eq!(dialog.editor.selected_index, Some(1));

    // Direct OUTPUTBUILDMENU data part with chain GUID and cursor 2.
    let output = dialog.build_output(Some("1400000009"), 2).unwrap();
    assert_eq!(output.rows_written, 2);
    assert_eq!(
        output.menu_string,
        "next;112790;1002;2;replace;1400000500;1002;2"
    );
    assert!(output.xml.contains("Type=\"addNextSibling\" GUID='112790'"));
    assert!(output.xml.contains("<Building>1400000009</Building>"));
    assert!(output.xml.contains("Type=\"remove\" GUID='1400000500'"));
    assert!(output.xml.contains("<Building>1400000005</Building>"));
    assert!(output.xml.contains("<!-- replace building:"));

    // export_xml writes a validated <ModOps> document to a temp dir.
    let out_path = fixture.temp.path().join("out/menu_export.xml");
    let report = dialog.export_xml(&out_path, Some("1400000009")).unwrap();
    assert_eq!(report.path, out_path);
    assert_eq!(report.rows_written, 2);
    assert_eq!(
        report.menu_string,
        "next;112790;1002;1;replace;1400000500;1002;1"
    );
    assert!(report.xml.starts_with("<ModOps>\n"));
    assert!(report.xml.ends_with("</ModOps>\n"));
    assert_eq!(report.bytes, report.xml.len());
    assert_eq!(fs::read_to_string(&out_path).unwrap(), report.xml);
    assert_eq!(report.xml.matches("<ModOp ").count(), 4);
    // validate_export_modops and ModOpsDocument both accept the document.
    let notes = modtool_gui::packaging::validate_export_modops(&report.xml).unwrap();
    assert_eq!(notes, report.lint_notes);
    let parsed = modtool_mods::ModOpsDocument::parse_file(&out_path).expect("ModOps parse");
    assert!(
        !parsed.has_errors(),
        "exported ModOps errors: {:?}",
        parsed.issues()
    );
    assert_eq!(parsed.ops().len(), 4);
    assert_eq!(
        dialog
            .last_export
            .as_ref()
            .map(|export| export.path.clone()),
        Some(out_path)
    );
    // No chain GUID: the original menu row uses the object GUID too.
    let output_no_chain = dialog.build_output(None, 0).unwrap();
    assert!(
        output_no_chain
            .xml
            .contains("<Building>1400000005</Building>")
    );

    // Empty list: valid empty <ModOps> export.
    dialog.clear_list();
    let empty_path = fixture.temp.path().join("out/empty.xml");
    let empty_report = dialog.export_xml(&empty_path, None).unwrap();
    assert_eq!(empty_report.rows_written, 0);
    assert_eq!(empty_report.xml, "<ModOps>\n</ModOps>\n");
    assert!(empty_path.is_file());
    assert!(modtool_gui::packaging::validate_export_modops(&empty_report.xml).is_ok());

    // Invalid object GUID: build_output and export_xml fail, no file written.
    let invalid_path = fixture.temp.path().join("out/invalid.xml");
    dialog.current_object = "bad guid!".to_owned();
    assert!(dialog.build_output(None, 0).is_err());
    assert!(dialog.export_xml(&invalid_path, None).is_err());
    assert!(!invalid_path.exists());
    dialog.current_object.clear();
    dialog.output_object.clear();
    assert!(dialog.export_xml(&invalid_path, None).is_err());
    assert!(!invalid_path.exists());
}

// ---------------------------------------------------------------------------
// 6. Shipped distribution fixture caches (read-only)
// ---------------------------------------------------------------------------

#[test]
fn menu_editor_reads_shipped_distribution_caches_read_only() {
    let app = workspace_root().join("ModTool_5.5").join("ModTool");
    let layout_check = BuildMenuLayout::new(&app, workspace_root().join("target/tmp/menu-ui-mods"));
    if !layout_check.build_menu_path().is_file() {
        eprintln!("SKIP: shipped build-menu database missing");
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    let layout = BuildMenuLayout::new(&app, temp.path().join("mods"));
    let resources = resources();

    // Default icon table sees the shipped menu buildings.
    let auto = default_icon_table(&layout);
    assert!(auto.len() > 50, "auto icons: {}", auto.len());
    let expected = [
        "601873",
        "112113",
        "114889",
        "112091",
        "112656",
        "1400000226",
        "112856",
        "112709",
        "112710",
        "112669",
        "112712",
        "112713",
        "117077",
        "134880",
    ];
    for guid in expected {
        assert!(auto.contains(guid), "auto icon table contains {guid}");
    }

    // Explicit host menu 112790 from the merged database.
    let dialog = MenuEditorDialog::open(MenuEditorParams {
        parent: std::ptr::null_mut(),
        lang: Lang::English,
        resources: &resources,
        layout: layout.clone(),
        texts: GameTexts::default(),
        icons: None,
        current_object: String::new(),
        output_object: None,
        menu_id: Some("112790".to_owned()),
    })
    .expect("shipped menu dialog opens");
    assert_eq!(dialog.editor.loaded_menu, expected);
    assert_eq!(dialog.form.text("$MENUARR[1]"), "601873");
    assert_eq!(dialog.form.text("$MENUARR[14]"), "134880");
    assert_eq!(dialog.form.text("$MENUARR[15]"), "");
    assert!(!dialog.preview().can_page_next);
    assert!(dialog.list.rows.is_empty());
    drop(dialog);

    // Current object 112709 (a production chain): MENUSUSING finds 112790 and
    // 116342 in the shipped _lMenuAll list; names are the GUIDs because the
    // test passes an empty TEXTFORID dictionary.
    let seeded = MenuEditorDialog::open(MenuEditorParams {
        parent: std::ptr::null_mut(),
        lang: Lang::English,
        resources: &resources,
        layout,
        texts: GameTexts::default(),
        icons: None,
        current_object: "112709".to_owned(),
        output_object: None,
        menu_id: None,
    })
    .expect("seeded shipped menu dialog opens");
    let menu_ids: Vec<&str> = seeded
        .list
        .rows
        .iter()
        .map(|row| row.menu_id.as_str())
        .collect();
    assert_eq!(menu_ids, vec!["112790", "116342"]);
    assert_eq!(seeded.form.listview_count("$LBUILDMENULIST"), 2);
    assert_eq!(seeded.build_menu_guid, "112790");
    assert_eq!(seeded.form.text("$MENUARR[1]"), "601873");
    assert_eq!(seeded.editor.loaded_menu.len(), 14);
}

// ---------------------------------------------------------------------------
// 7. Refresh (UPDATEBUILDMENUS) on a writable temp layout
// ---------------------------------------------------------------------------

#[test]
fn menu_editor_refresh_menus_applies_mod_and_reloads() {
    let temp = tempfile::tempdir().unwrap();
    let app_dir = temp.path().join("app");
    let layout = BuildMenuLayout::new(&app_dir, temp.path().join("mods"));
    let original = format!(
        "<ModOps>{}</ModOps>",
        menu_asset_modop("112790", "Arctic Menu", &["1001", "1002"])
    );
    write_file(&layout.build_menu_original_path(), &original);
    write_file(&layout.build_menu_path(), &original);
    // A mod that inserts 1003 before 1002 in menu 112790.
    write_file(
        &layout
            .mods_root
            .join("MyMod/data/config/export/main/asset/assets.xml"),
        "<ModOps><ModOp Type=\"addPrevSibling\" GUID=\"112790\" \
         Path=\"/Values/ConstructionCategory/BuildingList/Item[Building=1002 or (position()=2 and (not(../Item[Building='1002'])))]\">\
         <Item><Building>1003</Building></Item></ModOp></ModOps>",
    );
    let resources = resources();
    let icons = default_icons();
    let texts = game_texts(temp.path(), &default_pairs());
    let mut dialog = MenuEditorDialog::open(MenuEditorParams {
        parent: std::ptr::null_mut(),
        lang: Lang::English,
        resources: &resources,
        layout: layout.clone(),
        texts,
        icons: Some(&icons),
        current_object: String::new(),
        output_object: None,
        menu_id: Some("112790".to_owned()),
    })
    .unwrap();
    assert_eq!(dialog.editor.loaded_menu, vec!["1001", "1002"]);
    assert_eq!(dialog.form.text("$MENUARR[3]"), "");

    let report = dialog.refresh_menus().expect("update_build_menus");
    assert_eq!(report.mods_scanned, 1);
    assert_eq!(report.menu_patches_applied, 1);
    assert_eq!(report.menu_ops_applied, 1);
    assert_eq!(dialog.editor.loaded_menu, vec!["1001", "1003", "1002"]);
    assert_eq!(dialog.form.text("$MENUARR[1]"), "1001");
    assert_eq!(dialog.form.text("$MENUARR[2]"), "1003");
    assert_eq!(dialog.form.text("$MENUARR[3]"), "1002");
    // The merged database was rewritten in place.
    let merged = fs::read_to_string(layout.build_menu_path()).unwrap();
    assert!(merged.contains("<Building>1003</Building>"));
    drop(dialog);

    // F5 without the original snapshot: honest notice + preview reload.
    let fixture = Fixture::new();
    let mut no_org = open_dialog(
        &fixture,
        &resources,
        Lang::English,
        "",
        None,
        Some("112790"),
        Some(&icons),
    );
    key(&mut no_org, 0x74 /* F5 */, false);
    let notices = no_org.take_notices();
    assert_eq!(notices.len(), 1);
    assert!(
        notices[0].contains("UPDATEBUILDMENUS failed"),
        "{}",
        notices[0]
    );
    assert_eq!(no_org.editor.loaded_menu, vec!["1001", "1002", "1003"]);
}

// ---------------------------------------------------------------------------
// 8. Output object, tier preview, notices and blocking wrapper
// ---------------------------------------------------------------------------

#[test]
fn menu_editor_output_tier_preview_requests_and_notices() {
    let temp = tempfile::tempdir().unwrap();
    let app_dir = temp.path().join("app");
    write_menu_files(
        &app_dir,
        &[("112790", "Arctic Menu", &["1001", "1002", "1003"])],
    );
    // Production chain 112709 outputs 114704 with tier-1 114703.
    write_file(
        &app_dir.join("EditorFiles/ProductionChain/112709 [Planks].xml"),
        "<ModOps><ModOp GUID=\"112709\" Type=\"Replace\" Path=\"/\"><Asset>\
         <Template>ProductionChain</Template><Values>\
         <Standard><GUID>112709</GUID><Name>Planks Chain</Name></Standard>\
         <ProductionChain><Building>114704</Building><Tier1><Item><Building>114703</Building></Item></Tier1></ProductionChain>\
         </Values></Asset></ModOp></ModOps>",
    );
    let layout = BuildMenuLayout::new(&app_dir, temp.path().join("mods"));
    let resources = resources();
    let mut pairs = default_pairs();
    pairs.push(("114704", "Planks"));
    pairs.push(("114703", "Timber"));
    pairs.push(("112709", "Planks Chain"));
    let texts = game_texts(temp.path(), &pairs);
    let mut dialog = MenuEditorDialog::open(MenuEditorParams {
        parent: std::ptr::null_mut(),
        lang: Lang::English,
        resources: &resources,
        layout,
        texts,
        icons: None,
        current_object: String::new(),
        output_object: None,
        menu_id: Some("112790".to_owned()),
    })
    .unwrap();

    // Validation of the output GUID.
    assert!(!dialog.set_output_object(""));
    assert!(!dialog.set_output_object("not-a-guid"));
    let notices = dialog.take_notices();
    assert_eq!(notices.len(), 1);
    assert!(notices[0].contains("Invalid output object GUID"));
    assert_eq!(dialog.form.text("$BTTIER0"), "");

    // $BTTIER0 click requests the QUICKLOAD picker.
    click(&mut dialog, "$BTTIER0");
    assert_eq!(dialog.take_requests(), vec![MenuRequest::PickOutputObject]);
    // Applying the picked output sets the hidden GUID input, the output
    // button, defaults the amount to 1 and loads the tier preview.
    assert!(dialog.set_output_object("114704"));
    assert_eq!(dialog.form.text("$IOUTPUTGUID"), "114704");
    assert_eq!(dialog.form.text("$BTTIER0"), "114704");
    assert_eq!(dialog.form.text("$IOUTPUTAMOUNT"), "1");
    assert_eq!(dialog.output_object, "114704");
    // Without a supplied current object the output becomes the object.
    assert_eq!(dialog.current_object, "114704");
    assert_eq!(dialog.editor.current_object, "114704");
    let slots = dialog.tier_slots.as_ref().expect("tier preview loaded");
    assert_eq!(slots.tier0, "114704");
    assert_eq!(slots.tier1[0], "114703");
    assert_eq!(dialog.form.text("$BTTIER1_1"), "114703");
    assert_eq!(dialog.form.text("$BTTIER1_2"), "");
    assert_eq!(dialog.form.text("$BTTIER2_1_1"), "");
    // Existing non-zero amount is kept.
    dialog.form.set_text("$IOUTPUTAMOUNT", "7");
    assert!(dialog.set_output_object("114704"));
    assert_eq!(dialog.form.text("$IOUTPUTAMOUNT"), "7");

    // Tier button click requests the recipe picker.
    click(&mut dialog, "$BTTIER2_1_1");
    assert_eq!(
        dialog.take_requests(),
        vec![MenuRequest::PickTierObject {
            var: "$BTTIER2_1_1"
        }]
    );
    // $BTOUTPUT clears the output (GUIHANDLERCLICK 52710–52713).
    click(&mut dialog, "$BTOUTPUT");
    assert_eq!(dialog.output_object, "");
    assert_eq!(dialog.form.text("$BTTIER0"), "");
    assert_eq!(dialog.form.text("$IOUTPUTGUID"), "");
    assert!(dialog.tier_slots.is_none());
    assert_eq!(dialog.form.text("$BTTIER1_1"), "");

    // Def/tool/help/donate requests.
    click(&mut dialog, "$BTHELP");
    click(&mut dialog, "$BTINFOREGION");
    click(&mut dialog, "$BTDONATE");
    click(&mut dialog, "$BTSWITCHGAMELANG");
    click(&mut dialog, "$DEFPRODUCT");
    click(&mut dialog, "$DEFDOCKLANDS");
    click(&mut dialog, "$DEFXMLSEARCH");
    click(&mut dialog, "$DEFIMPORT");
    click(&mut dialog, "$DEFEXPORT");
    let requests = dialog.take_requests();
    assert_eq!(requests.len(), 9);
    match &requests[0] {
        MenuRequest::ShowHelp(target) => {
            assert_eq!(target.tag, "buildmenu");
            assert!(target.uri.ends_with("#buildmenu"));
        }
        other => panic!("unexpected {other:?}"),
    }
    match &requests[1] {
        MenuRequest::ShowHelp(target) => {
            assert_eq!(target.tag, "Region");
            assert!(target.uri.ends_with("#Region"));
        }
        other => panic!("unexpected {other:?}"),
    }
    assert_eq!(requests[2], MenuRequest::OpenAbout);
    assert_eq!(requests[3], MenuRequest::SwitchGameLanguage);
    assert_eq!(
        requests[4],
        MenuRequest::SwitchEditor(MenuEditorTarget::Product)
    );
    assert_eq!(
        requests[5],
        MenuRequest::SwitchEditor(MenuEditorTarget::Docklands)
    );
    assert_eq!(requests[6], MenuRequest::Tool(MenuTool::XmlSearch));
    assert_eq!(requests[7], MenuRequest::Tool(MenuTool::ImportObject));
    assert_eq!(requests[8], MenuRequest::Tool(MenuTool::ExportMod));
    drop(requests);

    // Tools/history menu items by variable (the popup itself is modal, so the
    // core dispatch is exercised directly).
    assert!(dialog.handle_menu_command("$M_DEFSETTINGS"));
    assert!(dialog.handle_menu_command("$M_DEFCOMPOSE"));
    assert!(dialog.handle_menu_command("$M_DEFWORLDMAPPER"));
    assert!(dialog.handle_menu_command("$M_HIST_DEL"));
    assert!(dialog.handle_menu_command("$M_HIST_SHOW"));
    assert!(!dialog.handle_menu_command("$NOT_A_MENU_ITEM"));
    let requests = dialog.take_requests();
    assert_eq!(
        requests,
        vec![
            MenuRequest::Tool(MenuTool::ModToolConfiguration),
            MenuRequest::Tool(MenuTool::ModComposer),
            MenuRequest::Tool(MenuTool::SessionEditor),
            MenuRequest::History(modtool_gui::menu_ui::MenuHistoryAction::DeleteAll),
            MenuRequest::History(modtool_gui::menu_ui::MenuHistoryAction::ShowList),
        ]
    );

    // Honest notices for everything the standalone wrapper cannot execute.
    // The QuickLoad picker requests are handled by the wrapper (native
    // picker_support dialogs + set_output_object / set_tier_object) and no
    // longer produce a notice.
    assert!(menu_request_notice(&MenuRequest::PickOutputObject).is_none());
    assert!(menu_request_notice(&MenuRequest::PickTierObject { var: "$BTTIER1_1" }).is_none());
    assert_eq!(
        menu_request_notice(&MenuRequest::SwitchGameLanguage).as_deref(),
        Some(SWITCH_GAME_LANGUAGE_NOTICE)
    );
    assert!(
        menu_request_notice(&MenuRequest::SwitchEditor(MenuEditorTarget::Farm))
            .unwrap()
            .contains("$DEFFARM")
    );
    assert!(switch_editor_notice(MenuEditorTarget::Item).contains("Item Editor"));
    assert!(tool_notice(MenuTool::ModManager).contains("MOD Manager"));
    assert_eq!(
        menu_request_notice(&MenuRequest::History(
            modtool_gui::menu_ui::MenuHistoryAction::DeleteAll
        ))
        .as_deref(),
        Some(HISTORY_NOTICE)
    );
    assert!(menu_request_notice(&MenuRequest::OpenAbout).is_none());
    assert!(menu_request_notice(&MenuRequest::EditFallbackPosition { row: 0 }).is_none());
    assert!(menu_request_notice(&MenuRequest::LanguageChanged(Lang::German)).is_none());
}

#[test]
fn menu_editor_blocking_wrapper_runs_modal_and_returns_outcome() {
    let fixture = Fixture::new();
    let resources = resources();
    let icons = default_icons();
    let outcome = open_menu_editor(MenuEditorOptions {
        texts: Some(fixture.texts()),
        icons: Some(&icons),
        current_object: "1002".to_owned(),
        auto_close_ms: Some(70),
        ..MenuEditorOptions::new(
            std::ptr::null_mut(),
            Lang::English,
            &resources,
            fixture.layout.clone(),
        )
    })
    .expect("open_menu_editor returns");
    assert_eq!(outcome.close_reason, MenuClose::Cancelled);
    assert_eq!(outcome.current_object, "1002");
    assert_eq!(outcome.menu_id, "112790");
    assert_eq!(outcome.lang, Lang::English);
    assert_eq!(outcome.list.rows.len(), 2);
    assert_eq!(outcome.list.rows[0].menu_id, "112790");
    assert!(outcome.notices.is_empty());
    assert!(outcome.requests.is_empty());
    assert!(outcome.last_export.is_none());
    assert_eq!(DEFAULT_HOST_MENU, "112790");

    // Owner window disabled while modal and re-enabled (and foregrounded)
    // afterwards.
    let spec = form("F44").unwrap();
    let parent = NativeForm::create(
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
    .unwrap();
    let outcome = open_menu_editor(MenuEditorOptions {
        parent: parent.hwnd,
        texts: Some(fixture.texts()),
        icons: Some(&icons),
        current_object: "1002".to_owned(),
        auto_close_ms: Some(70),
        ..MenuEditorOptions::new(
            parent.hwnd,
            Lang::English,
            &resources,
            fixture.layout.clone(),
        )
    })
    .expect("open_menu_editor with parent returns");
    assert_eq!(outcome.close_reason, MenuClose::Cancelled);
    assert_ne!(
        unsafe { IsWindowEnabled(parent.hwnd) },
        0,
        "parent re-enabled after modal dialog"
    );
    // The underlying read-only helper still reports the same menu items.
    let items = load_menu_from_db(&fixture.layout.build_menu_path(), "112790", &icons).unwrap();
    assert_eq!(items, vec!["1001", "1002", "1003"]);
}

// ---------------------------------------------------------------------------
// 9. QuickLoad picker wiring (F35 $BTTIER0 / tier buttons)
// ---------------------------------------------------------------------------

/// Production chain 112709: output 114704 → tier-1 114703 → tier-2 114702 →
/// tier-3 114701.
const CHAIN_XML: &str = "<ModOps><ModOp GUID=\"112709\" Type=\"Replace\" Path=\"/\"><Asset>\
     <Template>ProductionChain</Template><Values>\
     <Standard><GUID>112709</GUID><Name>Planks Chain</Name></Standard>\
     <ProductionChain><Building>114704</Building><Tier1><Item><Building>114703</Building>\
     <Tier2><Item><Building>114702</Building><Tier3><Item><Building>114701</Building></Item></Tier3></Item></Tier2>\
     </Item></Tier1></ProductionChain>\
     </Values></Asset></ModOp></ModOps>";

fn write_chain_fixture(app_dir: &Path) {
    write_menu_files(
        app_dir,
        &[("112790", "Arctic Menu", &["1001", "1002", "1003"])],
    );
    write_file(
        &app_dir.join("EditorFiles/ProductionChain/112709 [Planks].xml"),
        CHAIN_XML,
    );
}

fn chain_pairs() -> Vec<(&'static str, &'static str)> {
    let mut pairs = default_pairs();
    pairs.extend([
        ("114704", "Planks"),
        ("114703", "Timber"),
        ("114702", "Sawmill"),
        ("114701", "Logs"),
        ("2001", "Product A"),
        ("2002", "Product B"),
        ("3001", "Factory One"),
        ("3002", "Factory Two"),
        ("3003", "Factory Three"),
        ("3101", "Tier2 A"),
        ("3102", "Tier2 B"),
        ("3103", "Tier2 C"),
        ("3201", "Tier3 A"),
    ]);
    pairs
}

fn open_chain_dialog(
    temp: &tempfile::TempDir,
    resources: &Resources,
) -> (BuildMenuLayout, MenuEditorDialog) {
    let app_dir = temp.path().join("app");
    write_chain_fixture(&app_dir);
    let layout = BuildMenuLayout::new(&app_dir, temp.path().join("mods"));
    let dialog = MenuEditorDialog::open(MenuEditorParams {
        parent: std::ptr::null_mut(),
        lang: Lang::English,
        resources,
        layout: layout.clone(),
        texts: game_texts(temp.path(), &chain_pairs()),
        icons: None,
        current_object: String::new(),
        output_object: None,
        menu_id: Some("112790".to_owned()),
    })
    .expect("F35 dialog opens");
    (layout, dialog)
}

#[test]
fn picker_filters_captions_and_tier_candidates_are_wired() {
    let resources = resources();

    // Shipped EditorFiles list caches behind the F35 filters: `#_pProducts`
    // expands to every `_pProducts*` folder except `_pProductsAll`; `#_tChoose`
    // resolves to the two `_tChoose*` folders (the shipped stale lists are
    // non-empty, though the port passes tier-2/3 candidates in memory).
    let folders = picker_support::filter_folders(&resources, PRODUCTS_PICKER_FILTER);
    assert!(folders.iter().any(|folder| folder == "_pProductsBasics"));
    assert!(
        folders
            .iter()
            .all(|folder| !folder.eq_ignore_ascii_case("_pProductsAll"))
    );
    let products = picker_support::list_filter_entries(&resources, PRODUCTS_PICKER_FILTER);
    assert!(
        products.len() > 50,
        "shipped #_pProducts entries: {}",
        products.len()
    );
    assert!(
        products
            .iter()
            .all(|entry| entry.guid.bytes().all(|byte| byte.is_ascii_digit()))
    );
    let choose_folders = picker_support::filter_folders(&resources, TIER_CHOICE_PICKER_FILTER);
    assert!(
        choose_folders
            .iter()
            .any(|folder| folder == "_tChooseOriginal")
    );
    assert!(choose_folders.iter().any(|folder| folder == "_tChooseMODs"));
    assert!(!picker_support::list_filter_entries(&resources, TIER_CHOICE_PICKER_FILTER).is_empty());

    // Captions: F07 QUICKFROMDICT title0="" / title1=translate("Choose").
    let output_en = plan_output_picker(Lang::English);
    assert_eq!(
        output_en,
        PickerPlan {
            title0: String::new(),
            title1: translate(Lang::English, "Choose"),
            filter: Some(PRODUCTS_PICKER_FILTER),
            candidates: Vec::new(),
        }
    );
    assert_eq!(output_en.title1, "Choose");
    let output_de = plan_output_picker(Lang::German);
    assert_eq!(output_de.title1, translate(Lang::German, "Choose"));
    assert_eq!(output_de.title1, "Wähle");
    assert_eq!((MENU_PICKER_WIDTH, MENU_PICKER_HEIGHT), (400, 300));

    // Tier slot map (F35 button order / row-major NEWPRODCHAIN_LOAD slots).
    assert_eq!(tier_slot_for_var("$BTTIER1_1"), Some(TierSlot::Tier1(0)));
    assert_eq!(tier_slot_for_var("$BTTIER1_2"), Some(TierSlot::Tier1(1)));
    assert_eq!(tier_slot_for_var("$BTTIER2_1_1"), Some(TierSlot::Tier2(0)));
    assert_eq!(tier_slot_for_var("$BTTIER2_1_2"), Some(TierSlot::Tier2(1)));
    assert_eq!(tier_slot_for_var("$BTTIER2_2_1"), Some(TierSlot::Tier2(2)));
    assert_eq!(tier_slot_for_var("$BTTIER2_2_2"), Some(TierSlot::Tier2(3)));
    assert_eq!(
        tier_slot_for_var("$BTTIER3_1_1_1"),
        Some(TierSlot::Tier3(0))
    );
    assert_eq!(
        tier_slot_for_var("$BTTIER3_1_1_2"),
        Some(TierSlot::Tier3(1))
    );
    assert_eq!(
        tier_slot_for_var("$BTTIER3_1_2_1"),
        Some(TierSlot::Tier3(2))
    );
    assert_eq!(
        tier_slot_for_var("$BTTIER3_1_2_2"),
        Some(TierSlot::Tier3(3))
    );
    assert_eq!(
        tier_slot_for_var("$BTTIER3_2_1_1"),
        Some(TierSlot::Tier3(4))
    );
    assert_eq!(
        tier_slot_for_var("$BTTIER3_2_1_2"),
        Some(TierSlot::Tier3(5))
    );
    assert_eq!(
        tier_slot_for_var("$BTTIER3_2_2_1"),
        Some(TierSlot::Tier3(6))
    );
    assert_eq!(
        tier_slot_for_var("$BTTIER3_2_2_2"),
        Some(TierSlot::Tier3(7))
    );
    assert_eq!(tier_slot_for_var("$BTTIER0"), None);

    // Tier-1 plans always use #_pProducts.
    let empty_index = FactoryIndex::new();
    let empty_compat = CompatibilityList::new();
    let names = std::collections::BTreeMap::new();
    for var in ["$BTTIER1_1", "$BTTIER1_2"] {
        assert_eq!(
            plan_tier_picker(Lang::English, var, "", &empty_index, &empty_compat, &names),
            Some(PickerPlan::products(Lang::English))
        );
    }
    // Tier-2/3: producer list containing the clicked building, filtered by
    // MODCHECKCOMPATIBILITY; only >1 compatible candidate opens the picker.
    let mut index = FactoryIndex::new();
    index.outputs.insert(
        "2001".to_owned(),
        vec!["3001".to_owned(), "3002".to_owned(), "3003".to_owned()],
    );
    index
        .outputs
        .insert("2002".to_owned(), vec!["4001".to_owned()]);
    let plan = plan_tier_picker(
        Lang::English,
        "$BTTIER2_1_1",
        "3001",
        &index,
        &CompatibilityList::new(),
        &names,
    )
    .expect("three producers => picker opens");
    assert_eq!(plan.filter, None);
    assert_eq!(plan.title1, "Choose");
    assert_eq!(plan.candidates, vec!["3001", "3002", "3003"]);
    let filtered = CompatibilityList::from_guids(["3003", "4001"]);
    let plan = plan_tier_picker(
        Lang::English,
        "$BTTIER3_2_1_2",
        "3002",
        &index,
        &filtered,
        &names,
    )
    .expect("two compatible producers => picker opens");
    assert_eq!(plan.candidates, vec!["3001", "3002"]);
    // Single candidate / no compatible candidate / no producer group: no dialog.
    assert_eq!(
        plan_tier_picker(
            Lang::English,
            "$BTTIER2_1_1",
            "4001",
            &index,
            &empty_compat,
            &names
        ),
        None
    );
    assert_eq!(
        plan_tier_picker(
            Lang::English,
            "$BTTIER2_1_1",
            "3001",
            &index,
            &CompatibilityList::from_guids(["3002", "3003"]),
            &names
        ),
        None
    );
    assert_eq!(
        plan_tier_picker(
            Lang::English,
            "$BTTIER2_1_1",
            "",
            &index,
            &empty_compat,
            &names
        ),
        None
    );
    assert_eq!(
        plan_tier_picker(
            Lang::English,
            "$BTTIER0",
            "3001",
            &index,
            &empty_compat,
            &names
        ),
        None
    );

    // Pure recipe → TierSlots conversion (binary 2×2×2 row-major layout).
    let recipe = TierRecipe {
        branches: vec![
            Tier1Branch {
                building: "3001".to_owned(),
                tier2: vec![
                    Tier2Branch {
                        building: "3101".to_owned(),
                        tier3: vec!["3201".to_owned(), "3202".to_owned()],
                        tier3_emitted: true,
                    },
                    Tier2Branch {
                        building: "3102".to_owned(),
                        tier3: Vec::new(),
                        tier3_emitted: false,
                    },
                ],
                tier2_emitted: true,
            },
            Tier1Branch {
                building: "3002".to_owned(),
                tier2: vec![Tier2Branch {
                    building: "3103".to_owned(),
                    tier3: vec!["3203".to_owned()],
                    tier3_emitted: true,
                }],
                tier2_emitted: true,
            },
        ],
    };
    let slots = tier_slots_from_recipe("114704", &recipe);
    assert_eq!(slots.mode, ChainMode::Binary);
    assert_eq!(slots.tier0, "114704");
    assert_eq!(slots.tier1, ["3001", "3002", ""]);
    assert_eq!(slots.tier2, ["3101", "3102", "3103", "", "", ""]);
    assert_eq!(slots.tier3, ["3201", "3202", "", "", "3203", "", "", ""]);
}

#[test]
fn factory_index_loads_from_temp_caches_with_compatibility() {
    let temp = tempfile::tempdir().unwrap();
    let app_dir = temp.path().join("app");
    write_file(
        &app_dir.join("Temp/inputs.cache"),
        "3001->2101;2201\n3001 braucht 2101; 2201\n3002->2202\n4001->2101\n",
    );
    write_file(
        &app_dir.join("Temp/outputs.cache"),
        "2001->3001;3002\n2001 wird produziert von 3001; 3002\n2002->4001\n2003->3001;5000\n",
    );
    let compatibility = CompatibilityList::from_guids(["3002", "2202", "5000"]);
    let index = load_factory_index(&app_dir, &compatibility);
    // Entries with any unsupported key/value token are dropped (DOREFRESH
    // 44448–44477); human-readable lines without `->` are ignored.
    assert_eq!(
        index.inputs.get("3001"),
        Some(&vec!["2101".to_owned(), "2201".to_owned()])
    );
    assert!(!index.inputs.contains_key("3002"));
    assert_eq!(index.inputs.get("4001"), Some(&vec!["2101".to_owned()]));
    assert!(!index.outputs.contains_key("2001"));
    assert!(!index.outputs.contains_key("2003"));
    assert_eq!(index.outputs.get("2002"), Some(&vec!["4001".to_owned()]));

    // Missing caches: empty index, nothing is created.
    let empty_dir = temp.path().join("no-caches");
    let empty = load_factory_index(&empty_dir, &compatibility);
    assert!(empty.inputs.is_empty());
    assert!(empty.outputs.is_empty());
    assert!(!empty_dir.exists());
}

#[test]
fn menu_editor_output_and_tier_apply_update_slots_preview_and_tips() {
    let temp = tempfile::tempdir().unwrap();
    let resources = resources();
    let (_layout, mut dialog) = open_chain_dialog(&temp, &resources);

    // Output picker result: hidden input, output button, default amount,
    // production-chain preview and button tooltips.
    assert!(dialog.set_output_object("114704"));
    assert_eq!(dialog.output_object, "114704");
    assert_eq!(dialog.form.text("$IOUTPUTGUID"), "114704");
    assert_eq!(dialog.form.text("$BTTIER0"), "114704");
    assert_eq!(dialog.form.text("$IOUTPUTAMOUNT"), "1");
    let output_image = unsafe {
        SendMessageW(
            dialog.form.hwnd_by_var("$BTTIER0").unwrap(),
            0x00F6, /* BM_GETIMAGE */
            0,
            0,
        )
    };
    assert_ne!(output_image, 0, "$BTTIER0 has an icon bitmap");
    let output_tip = dialog.form.tip_text("$BTTIER0").unwrap_or_default();
    assert!(output_tip.contains("Planks"), "tip: {output_tip:?}");
    assert!(output_tip.contains("114704"), "tip: {output_tip:?}");
    assert!(output_tip.contains("(Original)"), "tip: {output_tip:?}");
    let slots = dialog.tier_slots.as_ref().expect("chain preview loaded");
    assert_eq!(slots.tier1[0], "114703");
    assert_eq!(slots.tier2[0], "114702");
    assert_eq!(slots.tier3[0], "114701");
    assert_eq!(dialog.form.text("$BTTIER1_1"), "114703");
    assert_eq!(dialog.form.text("$BTTIER2_1_1"), "114702");
    assert_eq!(dialog.form.text("$BTTIER3_1_1_1"), "114701");
    for (var, name, guid) in [
        ("$BTTIER1_1", "Timber", "114703"),
        ("$BTTIER2_1_1", "Sawmill", "114702"),
        ("$BTTIER3_1_1_1", "Logs", "114701"),
    ] {
        let tip = dialog.form.tip_text(var).unwrap_or_default();
        assert!(tip.contains(name), "{var} tip: {tip:?}");
        assert!(tip.contains(guid), "{var} tip: {tip:?}");
    }

    // Tier-2 direct apply with no production index: writes the clicked slot
    // only (72528–72530) and refreshes text/image/tooltip.
    assert!(dialog.set_tier_object("$BTTIER2_1_1", "3101"));
    assert_eq!(dialog.tier_slots.as_ref().unwrap().tier2[0], "3101");
    assert_eq!(dialog.form.text("$BTTIER2_1_1"), "3101");
    let tip = dialog.form.tip_text("$BTTIER2_1_1").unwrap_or_default();
    assert!(tip.contains("Tier2 A"), "tip: {tip:?}");
    assert!(tip.contains("3101"), "tip: {tip:?}");
    // Other slots are untouched by a tier-2 choice.
    assert_eq!(dialog.form.text("$BTTIER3_1_1_1"), "114701");
    assert_eq!(dialog.form.text("$BTTIER2_1_2"), "");

    // Invalid / unknown / clearing inputs.
    assert!(!dialog.set_tier_object("$BTTIER0", "3101"));
    assert!(!dialog.set_tier_object("$BTTIER2_1_1", "not-a-guid"));
    let notices = dialog.take_notices();
    assert_eq!(notices.len(), 1);
    assert!(notices[0].contains("Invalid tier object GUID"));
    assert!(!dialog.set_tier_object("$BTTIER2_1_1", ""));
    assert_eq!(dialog.tier_slots.as_ref().unwrap().tier2[0], "");
    assert_eq!(dialog.form.text("$BTTIER2_1_1"), "");
    assert_eq!(dialog.form.tip_text("$BTTIER2_1_1").unwrap_or_default(), "");

    // Tier-1 fallback without index: stores the picked product GUID directly.
    assert!(dialog.set_tier_object("$BTTIER1_1", "2001"));
    assert_eq!(dialog.tier_slots.as_ref().unwrap().tier1[0], "2001");
    assert_eq!(dialog.form.text("$BTTIER1_1"), "2001");
    let tip = dialog.form.tip_text("$BTTIER1_1").unwrap_or_default();
    assert!(tip.contains("Product A"), "tip: {tip:?}");

    // With a production index the tier-1 apply mirrors CREATETIERS
    // (49040–49199): GETOUTPUT resolves the producer and its inputs fill the
    // tier-2/3 buttons.
    let mut index = FactoryIndex::new();
    index.outputs.insert(
        "2001".to_owned(),
        vec!["3001".to_owned(), "3002".to_owned()],
    );
    index
        .outputs
        .insert("2002".to_owned(), vec!["3003".to_owned()]);
    index
        .outputs
        .insert("2101".to_owned(), vec!["3101".to_owned()]);
    index
        .outputs
        .insert("2201".to_owned(), vec!["3102".to_owned()]);
    index
        .outputs
        .insert("3301".to_owned(), vec!["3201".to_owned()]);
    index
        .outputs
        .insert("2301".to_owned(), vec!["3103".to_owned()]);
    index.inputs.insert(
        "3001".to_owned(),
        vec!["2101".to_owned(), "2201".to_owned()],
    );
    index
        .inputs
        .insert("3101".to_owned(), vec!["3301".to_owned()]);
    index
        .inputs
        .insert("3003".to_owned(), vec!["2301".to_owned()]);
    index
        .outputs
        .insert("4000".to_owned(), vec!["114703".to_owned()]);
    dialog.set_factory_index(index);
    // Seed lookup: the fallback tier1[0] "2001" is a product, not a producer,
    // so both inputs start empty; the pick fills $IINPUTGUID1.
    assert_eq!(dialog.tier_inputs(), ["", ""]);
    assert!(dialog.set_tier_object("$BTTIER1_1", "2001"));
    assert_eq!(dialog.tier_inputs(), ["2001", ""]);
    let slots = dialog.tier_slots.as_ref().unwrap();
    assert_eq!(slots.tier1[0], "3001");
    assert_eq!(slots.tier1[1], "");
    assert_eq!(slots.tier2[0], "3101");
    assert_eq!(slots.tier2[1], "3102");
    assert_eq!(slots.tier3[0], "3201");
    assert_eq!(dialog.form.text("$BTTIER1_1"), "3001");
    assert_eq!(dialog.form.text("$BTTIER2_1_1"), "3101");
    assert_eq!(dialog.form.text("$BTTIER2_1_2"), "3102");
    assert_eq!(dialog.form.text("$BTTIER3_1_1_1"), "3201");
    let tip = dialog.form.tip_text("$BTTIER1_1").unwrap_or_default();
    assert!(tip.contains("Factory One"), "tip: {tip:?}");
    assert!(tip.contains("3001"), "tip: {tip:?}");

    // Second tier-1 branch: the rebuild keeps the first branch via the
    // stored $IINPUTGUID1 ("2001").
    assert!(dialog.set_tier_object("$BTTIER1_2", "2002"));
    assert_eq!(dialog.tier_inputs(), ["2001", "2002"]);
    let slots = dialog.tier_slots.as_ref().unwrap();
    assert_eq!(slots.tier1[0], "3001");
    assert_eq!(slots.tier1[1], "3003");
    assert_eq!(slots.tier2[2], "3103");
    assert_eq!(dialog.form.text("$BTTIER1_2"), "3003");
    assert_eq!(dialog.form.text("$BTTIER2_2_1"), "3103");

    // Loading a new output re-seeds $IINPUTGUID1/2 from the chain preview's
    // tier-1 buildings using the index (producer 114703 ← product 4000), and
    // clearing a tier-1 button rebuilds via CREATETIERS from the remaining
    // input (none → empty preview).
    assert!(dialog.set_output_object("114704"));
    assert_eq!(dialog.tier_inputs(), ["4000", ""]);
    assert_eq!(dialog.form.text("$BTTIER1_1"), "114703");
    assert_eq!(dialog.form.text("$BTTIER2_1_1"), "114702");
    assert!(!dialog.set_tier_object("$BTTIER1_1", ""));
    assert_eq!(dialog.tier_inputs(), ["", ""]);
    assert_eq!(dialog.tier_slots.as_ref().unwrap().tier1[0], "");
    assert_eq!(dialog.tier_slots.as_ref().unwrap().tier2[0], "");
    assert_eq!(dialog.form.text("$BTTIER1_1"), "");
    assert!(dialog.take_notices().is_empty());
}

#[test]
fn menu_editor_handle_request_opens_picker_plan_and_applies() {
    let temp = tempfile::tempdir().unwrap();
    let resources = resources();
    let (_layout, mut dialog) = open_chain_dialog(&temp, &resources);

    // $BTTIER0 request: picker plan #_pProducts; primed result applied via
    // set_output_object without any notice.
    assert!(menu_request_notice(&MenuRequest::PickOutputObject).is_none());
    dialog.test_set_picker_result("114704");
    let notice = handle_request(&mut dialog, MenuRequest::PickOutputObject, &resources);
    assert!(notice.is_none());
    assert!(dialog.take_notices().is_empty());
    assert!(dialog.take_requests().is_empty());
    assert_eq!(dialog.output_object, "114704");
    assert_eq!(dialog.form.text("$IOUTPUTGUID"), "114704");
    assert_eq!(dialog.form.text("$BTTIER0"), "114704");
    assert_eq!(dialog.form.text("$IOUTPUTAMOUNT"), "1");
    assert_eq!(dialog.form.text("$BTTIER1_1"), "114703");
    assert_eq!(dialog.form.text("$BTTIER3_1_1_1"), "114701");

    // Tier-1 request without a production index: #_pProducts picker result
    // stored directly in the tier-1 slot.
    dialog.test_set_picker_result("2001");
    let notice = handle_request(
        &mut dialog,
        MenuRequest::PickTierObject { var: "$BTTIER1_1" },
        &resources,
    );
    assert!(notice.is_none());
    assert_eq!(dialog.form.text("$BTTIER1_1"), "2001");
    assert_eq!(dialog.tier_slots.as_ref().unwrap().tier1[0], "2001");
    assert!(dialog.take_notices().is_empty());

    // Production index: single candidate (`$SPLIT[0] > 1` false) opens no
    // picker and does not consume the one-shot seam; a multi-candidate tier-2
    // button opens the #_tChoose-equivalent candidate plan and applies the
    // chosen building to the clicked slot.
    let mut index = FactoryIndex::new();
    index.outputs.insert(
        "2001".to_owned(),
        vec!["3001".to_owned(), "3002".to_owned()],
    );
    index
        .outputs
        .insert("2002".to_owned(), vec!["3003".to_owned()]);
    index
        .outputs
        .insert("2301".to_owned(), vec!["3103".to_owned()]);
    index
        .outputs
        .insert("5001".to_owned(), vec!["6001".to_owned()]);
    index
        .inputs
        .insert("3003".to_owned(), vec!["2301".to_owned()]);
    dialog.set_factory_index(index);
    assert!(dialog.set_tier_object("$BTTIER2_1_1", "6001"));
    let plan = dialog.tier_picker_plan("$BTTIER2_1_1");
    assert!(plan.is_none(), "single candidate opens no picker");
    dialog.test_set_picker_result("3002");
    let notice = handle_request(
        &mut dialog,
        MenuRequest::PickTierObject {
            var: "$BTTIER2_1_1",
        },
        &resources,
    );
    assert!(notice.is_none());
    // Seam untouched because no picker was planned.
    assert_eq!(dialog.form.text("$BTTIER2_1_1"), "6001");

    assert!(dialog.set_tier_object("$BTTIER2_1_2", "3001"));
    let plan = dialog
        .tier_picker_plan("$BTTIER2_1_2")
        .expect("two compatible producers => #_tChoose plan");
    assert_eq!(plan.filter, None);
    assert_eq!(plan.candidates, vec!["3001", "3002"]);
    let notice = handle_request(
        &mut dialog,
        MenuRequest::PickTierObject {
            var: "$BTTIER2_1_2",
        },
        &resources,
    );
    assert!(notice.is_none());
    assert_eq!(dialog.form.text("$BTTIER2_1_2"), "3002");
    assert_eq!(dialog.tier_slots.as_ref().unwrap().tier2[1], "3002");
    let tip = dialog.form.tip_text("$BTTIER2_1_2").unwrap_or_default();
    assert!(tip.contains("Factory Two"), "tip: {tip:?}");
    assert!(dialog.take_notices().is_empty());

    // Tier-1 request with the production index: CREATETIERS rebuild from the
    // primed picker result (2002 → producer 3003 → tier-2 3103).
    dialog.test_set_picker_result("2002");
    let notice = handle_request(
        &mut dialog,
        MenuRequest::PickTierObject { var: "$BTTIER1_2" },
        &resources,
    );
    assert!(notice.is_none());
    assert_eq!(dialog.form.text("$BTTIER1_2"), "3003");
    assert_eq!(dialog.form.text("$BTTIER2_2_1"), "3103");
    assert_eq!(dialog.tier_slots.as_ref().unwrap().tier1[1], "3003");
    assert_eq!(dialog.tier_inputs(), ["", "2002"]);
    assert!(dialog.take_requests().is_empty());
    assert!(dialog.take_notices().is_empty());
}

// ---------------------------------------------------------------------------
// 10. Native F49 help panel (INFOBOX "#buildmenu" / "#Region")
// ---------------------------------------------------------------------------

/// Click `var` on the help panel and feed the `WM_COMMAND` to the dialog.
fn help_command(dialog: &mut MenuEditorDialog, var: &str) -> bool {
    let panel = dialog.help_panel().expect("help panel open");
    let hwnd = panel.hwnd() as isize;
    let id = panel
        .form
        .control_id_for_var(var)
        .unwrap_or_else(|| panic!("help panel control {var} exists"));
    dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id,
        code: BN_CLICKED,
    })
}

#[test]
fn menu_editor_help_opens_native_html_panel_and_routes_controls() {
    let fixture = Fixture::new();
    let resources = resources();
    let icons = default_icons();
    let mut dialog = open_dialog(
        &fixture,
        &resources,
        Lang::English,
        "",
        None,
        Some("112790"),
        Some(&icons),
    );

    // Non-blocking core: `$BTHELP` queues ShowHelp with the `#buildmenu`
    // anchor (INFOBOX("#buildmenu"), 67643) and does not open a panel itself.
    assert!(!click(&mut dialog, "$BTHELP"));
    assert!(dialog.help_panel().is_none());
    let requests = dialog.take_requests();
    assert_eq!(requests.len(), 1);
    let request = requests.into_iter().next().unwrap();
    match &request {
        MenuRequest::ShowHelp(target) => {
            assert_eq!(target.anchor, Some(HelpAnchor::BuildMenu));
            assert_eq!(target.tag, "buildmenu");
            assert!(target.uri.ends_with("#buildmenu"));
            assert!(target.file.is_file(), "shipped help file exists");
        }
        other => panic!("unexpected {other:?}"),
    }

    // handle_request opens the native F49 HtmlPanel (no browser fallback).
    let notice = handle_request(&mut dialog, request, &resources);
    assert!(notice.is_none(), "unexpected notice: {notice:?}");
    assert!(dialog.take_notices().is_empty());
    let panel = dialog.help_panel().expect("native help panel");
    assert!(panel.is_visible());
    assert!(panel.is_topmost());
    assert!(panel.help_on());
    assert_eq!(panel.current_tag(), "#buildmenu");
    assert!(
        panel
            .current_target()
            .to_ascii_lowercase()
            .ends_with("modtool.htm#buildmenu"),
        "unexpected help target: {}",
        panel.current_target()
    );
    assert_eq!(panel.anchor_found(), Some(true));
    assert!(!panel.content_text().trim().is_empty());
    let panel_hwnd = dialog.help_panel_hwnd().expect("help panel hwnd");
    assert_eq!(panel_hwnd, panel.hwnd());

    // `$BTINFOREGION` → `#Region` (71907 / 72447): the same native panel is
    // reused (same HWND) and the previous anchor stays in the Back history.
    assert!(!click(&mut dialog, "$BTINFOREGION"));
    let requests = dialog.take_requests();
    assert_eq!(requests.len(), 1);
    let request = requests.into_iter().next().unwrap();
    match &request {
        MenuRequest::ShowHelp(target) => {
            assert_eq!(target.anchor, Some(HelpAnchor::Region));
            assert_eq!(target.tag, "Region");
            assert!(target.uri.ends_with("#Region"));
        }
        other => panic!("unexpected {other:?}"),
    }
    assert!(handle_request(&mut dialog, request, &resources).is_none());
    assert!(dialog.take_notices().is_empty());
    let panel = dialog.help_panel().expect("native help panel reused");
    assert_eq!(panel.hwnd(), panel_hwnd, "panel reused across anchors");
    assert_eq!(panel.current_tag(), "#Region");
    assert_eq!(panel.anchor_found(), Some(true));
    assert!(panel.can_go_back());
    assert_eq!(panel.back_len(), 1);

    // Home / Content / Back / Forward / topics are routed through
    // html_ui::dispatch_info_box by MenuEditorDialog::handle_event.
    assert!(!help_command(&mut dialog, "$IDBUTTON_CONTENT"));
    assert_eq!(dialog.help_panel().unwrap().current_tag(), "#content");
    assert!(!help_command(&mut dialog, "$IDBUTTON_HOME"));
    assert_eq!(dialog.help_panel().unwrap().current_tag(), "#title");
    assert!(!help_command(&mut dialog, "$IDBUTTON_BACK"));
    assert_eq!(dialog.help_panel().unwrap().current_tag(), "#content");
    assert!(!help_command(&mut dialog, "$IDBUTTON_FORWARD"));
    assert_eq!(dialog.help_panel().unwrap().current_tag(), "#title");
    assert!(!dialog.done);

    // Esc closes the visible help panel first; the dialog stays open.
    assert!(!key(&mut dialog, 0x1B, false));
    assert!(dialog.help_panel().is_none());
    assert!(!dialog.done, "Esc closed only the help panel");
    assert!(unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(panel_hwnd) } == 0);

    // Reopen and use the panel's own Close button (`$IDBUTTON_EXIT`).
    assert!(!click(&mut dialog, "$BTHELP"));
    let request = dialog.take_requests().into_iter().next().unwrap();
    assert!(handle_request(&mut dialog, request, &resources).is_none());
    let hwnd = dialog.help_panel_hwnd().expect("help panel reopened");
    assert!(!help_command(&mut dialog, "$IDBUTTON_EXIT"));
    assert!(dialog.help_panel().is_none());
    assert!(unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(hwnd) } == 0);
    assert!(!dialog.done);

    // Panel window close (`WM_CLOSE`) hides/destroys the panel only.
    assert!(!click(&mut dialog, "$BTHELP"));
    let request = dialog.take_requests().into_iter().next().unwrap();
    assert!(handle_request(&mut dialog, request, &resources).is_none());
    let hwnd = dialog.help_panel_hwnd().expect("help panel reopened");
    assert!(!dialog.handle_event(UiEvent::Close {
        window: hwnd as isize,
    }));
    assert!(dialog.help_panel().is_none());
    assert!(!dialog.done);

    // Esc with no visible panel cancels the dialog as before.
    assert!(key(&mut dialog, 0x1B, false));
    assert!(dialog.done);
    assert_eq!(dialog.close_reason, MenuClose::Cancelled);
}

#[test]
fn menu_editor_help_closes_with_dialog_and_language_rebuild() {
    let resources = resources();
    let icons = default_icons();

    // Window close (`WM_CLOSE`) on the dialog destroys the help panel too.
    let fixture = Fixture::new();
    let mut dialog = open_dialog(
        &fixture,
        &resources,
        Lang::English,
        "",
        None,
        Some("112790"),
        Some(&icons),
    );
    assert!(!click(&mut dialog, "$BTHELP"));
    let request = dialog.take_requests().into_iter().next().unwrap();
    assert!(handle_request(&mut dialog, request, &resources).is_none());
    let panel_hwnd = dialog.help_panel_hwnd().expect("help panel");
    let dialog_hwnd = dialog.form.hwnd as isize;
    assert!(dialog.handle_event(UiEvent::Close {
        window: dialog_hwnd,
    }));
    assert!(dialog.done);
    assert_eq!(dialog.close_reason, MenuClose::Cancelled);
    assert!(dialog.help_panel().is_none());
    assert!(unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(panel_hwnd) } == 0);

    // `$DEFCANCEL` (Exit, 65874–65876 / 72416–72419) closes the panel too.
    let fixture = Fixture::new();
    let mut dialog = open_dialog(
        &fixture,
        &resources,
        Lang::English,
        "",
        None,
        Some("112790"),
        Some(&icons),
    );
    assert!(!click(&mut dialog, "$BTHELP"));
    let request = dialog.take_requests().into_iter().next().unwrap();
    assert!(handle_request(&mut dialog, request, &resources).is_none());
    let panel_hwnd = dialog.help_panel_hwnd().expect("help panel");
    assert!(click(&mut dialog, "$DEFCANCEL"));
    assert!(dialog.done);
    assert_eq!(dialog.close_reason, MenuClose::Exit);
    assert!(dialog.help_panel().is_none());
    assert!(unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(panel_hwnd) } == 0);

    // Language rebuild (`$BTSWITCHLANG` / F7 → switch_language) closes the
    // panel; the next help request opens a fresh panel in the new language.
    let fixture = Fixture::new();
    let mut dialog = open_dialog(
        &fixture,
        &resources,
        Lang::English,
        "",
        None,
        Some("112790"),
        Some(&icons),
    );
    assert!(!click(&mut dialog, "$BTHELP"));
    let request = dialog.take_requests().into_iter().next().unwrap();
    assert!(handle_request(&mut dialog, request, &resources).is_none());
    let old_panel = dialog.help_panel_hwnd().expect("help panel");
    assert_eq!(dialog.switch_language().unwrap(), Lang::German);
    assert!(dialog.help_panel().is_none());
    assert!(unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(old_panel) } == 0);
    assert_eq!(
        dialog.take_requests(),
        vec![MenuRequest::LanguageChanged(Lang::German)]
    );
    assert!(!click(&mut dialog, "$BTHELP"));
    let request = dialog.take_requests().into_iter().next().unwrap();
    assert!(handle_request(&mut dialog, request, &resources).is_none());
    let panel = dialog.help_panel().expect("German help panel");
    assert_eq!(panel.lang, Lang::German);
    assert_eq!(panel.current_tag(), "#buildmenu");
    assert!(panel.is_visible());

    // Enter accept closes the dialog and the visible help panel.
    let panel_hwnd = panel.hwnd();
    assert!(key(&mut dialog, 0x0D, false));
    assert!(dialog.done);
    assert_eq!(dialog.close_reason, MenuClose::Accepted);
    assert!(dialog.help_panel().is_none());
    assert!(unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(panel_hwnd) } == 0);

    // F7 (switch_language) also closes an open panel directly.
    let fixture = Fixture::new();
    let mut dialog = open_dialog(
        &fixture,
        &resources,
        Lang::English,
        "",
        None,
        Some("112790"),
        Some(&icons),
    );
    assert!(!click(&mut dialog, "$BTHELP"));
    let request = dialog.take_requests().into_iter().next().unwrap();
    assert!(handle_request(&mut dialog, request, &resources).is_none());
    assert!(dialog.help_panel().is_some());
    assert!(!key(&mut dialog, 0x76 /* VK_F7 */, false));
    assert!(dialog.help_panel().is_none());
    assert!(!dialog.done);
    assert_eq!(dialog.lang, Lang::German);
}

#[test]
fn menu_editor_help_missing_file_returns_honest_notice_without_browser() {
    let fixture = Fixture::new();
    let resources = resources();
    let icons = default_icons();
    let mut dialog = open_dialog(
        &fixture,
        &resources,
        Lang::English,
        "",
        None,
        Some("112790"),
        Some(&icons),
    );

    // Missing help file: honest notice naming the file, no panel, no browser
    // fallback (`settings_ui::open_help_target` / ShellExecute is not used).
    let missing_file = fixture.temp.path().join("html/eng/modtool.htm");
    let missing = HelpTarget {
        file: missing_file.clone(),
        anchor: Some(HelpAnchor::BuildMenu),
        tag: "buildmenu".to_owned(),
        uri: format!(
            "file:///{}#buildmenu",
            missing_file.display().to_string().replace('\\', "/")
        ),
    };
    let notice = handle_request(
        &mut dialog,
        MenuRequest::ShowHelp(missing.clone()),
        &resources,
    )
    .expect("missing help file returns an honest notice");
    assert!(notice.contains("Help viewer (INFOBOX)"), "{notice}");
    assert!(notice.contains("missing"), "{notice}");
    assert!(notice.contains("modtool.htm"), "{notice}");
    assert!(dialog.help_panel().is_none());
    assert!(dialog.take_notices().is_empty());
    assert!(dialog.show_help_target(&missing, &resources).is_err());
    assert!(dialog.help_panel().is_none());

    // An already-open valid panel is kept when a later target is missing
    // (the honest notice is returned, the old panel is not replaced).
    assert!(!click(&mut dialog, "$BTHELP"));
    let request = dialog.take_requests().into_iter().next().unwrap();
    assert!(handle_request(&mut dialog, request, &resources).is_none());
    let panel_hwnd = dialog.help_panel_hwnd().expect("valid help panel");
    let notice = handle_request(&mut dialog, MenuRequest::ShowHelp(missing), &resources)
        .expect("honest notice");
    assert!(notice.contains("Help viewer (INFOBOX)"), "{notice}");
    assert_eq!(dialog.help_panel_hwnd(), Some(panel_hwnd));
    assert_eq!(dialog.help_panel().unwrap().current_tag(), "#buildmenu");
    assert!(!dialog.done);

    // Esc closes the panel; Drop also destroys it when a dialog is dropped.
    assert!(!key(&mut dialog, 0x1B, false));
    assert!(dialog.help_panel().is_none());
    assert!(!click(&mut dialog, "$BTHELP"));
    let request = dialog.take_requests().into_iter().next().unwrap();
    assert!(handle_request(&mut dialog, request, &resources).is_none());
    let dropped_panel = dialog.help_panel_hwnd().expect("help panel before drop");
    drop(dialog);
    assert!(unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(dropped_panel) } == 0);
}
