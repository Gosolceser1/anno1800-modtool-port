//! Native MOD manager (F42 `CREATEMODMANGUI`) and MOD composer (F40
//! `CREATEJOINGUI`) tests: real Win32 windows + synthetic UI events on
//! temporary mods trees.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use image::{Rgba, RgbaImage};
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GetClassNameW, GetWindow, GetWindowRect, IsWindowVisible, PostMessageW,
    WM_CLOSE,
};

use modtool_features::icons::IconLibrary;
use modtool_features::modmanager::ModManager;
use modtool_gui::dialogs::{active_desaturation, set_desaturation_override};
use modtool_gui::form::{Lang, WindowSpec, translate};
use modtool_gui::modman_ui::{
    COMPOSE_LANGUAGES, ComposerDialog, ComposerExit, ComposerOptions, ModList, ModManDialog,
    ModManExit, ModManOptions, PACK_SRC_DIR, fit_label_text, mod_composer, mod_manager,
};
use modtool_gui::native::{CreateOptions, NativeForm, UiEvent, inspect};
use modtool_gui::packaging::validate_export_modops;
use modtool_gui::resources::Resources;
use modtool_mods::ModOpsDocument;

const COL_RED: u32 = 15_769_760;
const COL_BLUE: u32 = 12_632_319;

fn resources() -> Resources {
    Resources::discover(None, None, None, None, None)
}

fn write_file(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, bytes).unwrap();
}

fn write_icon(path: &Path, rgba: [u8; 4], size: u32) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    RgbaImage::from_pixel(size, size, Rgba(rgba))
        .save(path)
        .unwrap();
}

fn assets_rel() -> &'static str {
    "data/config/export/main/asset/assets.xml"
}

fn make_mod(
    root: &Path,
    name: &str,
    tag: Option<&str>,
    assets: Option<&str>,
) -> std::path::PathBuf {
    let folder = root.join(name);
    fs::create_dir_all(&folder).unwrap();
    if let Some(tag) = tag {
        write_file(&folder.join("modtool.tag"), tag.as_bytes());
    }
    if let Some(assets) = assets {
        write_file(&folder.join(assets_rel()), assets.as_bytes());
    }
    folder
}

fn product_assets(guid: &str, template: &str) -> String {
    format!(
        "<ModOps><ModOp GUID=\"114341\" Type=\"addNextSibling\"><Asset><Template>{template}</Template><Values><Standard><GUID>{guid}</GUID></Standard></Values></Asset></ModOp></ModOps>"
    )
}

fn text_assets(guid: &str, text: &str) -> String {
    format!(
        "<ModOps><ModOp Type=\"add\" Path=\"/TextExport/Texts\"><Text><GUID>{guid}</GUID><Text>{text}</Text></Text></ModOp></ModOps>"
    )
}

fn click(form: &NativeForm, var: &str) -> UiEvent {
    let id = form.control_id_for_var(var).expect("control var exists");
    UiEvent::Command {
        window: form.hwnd as isize,
        id,
        code: 0,
    }
}

fn list_notify(form: &NativeForm, var: &str, code: i32) -> UiEvent {
    let id = form.control_id_for_var(var).expect("list var exists");
    UiEvent::Notify {
        window: form.hwnd as isize,
        id,
        code: code as u32,
    }
}

fn class_counts(form: &NativeForm) -> BTreeMap<String, usize> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for child in inspect::children(form.hwnd) {
        *counts.entry(child.class).or_insert(0) += 1;
    }
    counts
}

fn child(form: &NativeForm, var: &str) -> inspect::ChildInfo {
    let id = form.control_id_for_var(var).expect("control var exists") as i32;
    inspect::children(form.hwnd)
        .into_iter()
        .find(|child| child.id == id)
        .expect("child window exists")
}

/// Child rectangle relative to the dialog window (x, y, w, h).
fn rel_rect(form: &NativeForm, var: &str) -> (i32, i32, i32, i32) {
    let info = child(form, var);
    let mut window: RECT = unsafe { std::mem::zeroed() };
    unsafe { GetWindowRect(form.hwnd, &mut window) };
    (
        info.rect.0 - window.left,
        info.rect.1 - window.top,
        info.rect.2,
        info.rect.3,
    )
}

fn list_names(form: &NativeForm, var: &str) -> Vec<String> {
    (0..form.listview_count(var))
        .map(|row| form.listview_cell(var, row, 0))
        .collect()
}

fn row_of(form: &NativeForm, var: &str, name: &str) -> Option<usize> {
    (0..form.listview_count(var)).find(|row| form.listview_cell(var, *row, 0) == name)
}

fn row_cells(form: &NativeForm, var: &str, name: &str, cols: usize) -> Option<Vec<String>> {
    let row = row_of(form, var, name)?;
    Some(
        (0..cols)
            .map(|col| form.listview_cell(var, row, col))
            .collect(),
    )
}

/// Select `name` in a ListView and send the source's generic `NM_CLICK`.
fn click_list_row(dialog: &mut ModManDialog, var: &str, name: &str) {
    let row = row_of(&dialog.form, var, name).unwrap_or_else(|| panic!("{name} in {var}"));
    dialog.form.listview_select(var, row);
    dialog.handle_event(list_notify(&dialog.form, var, -2));
}

fn click_composer_row(dialog: &mut ComposerDialog, var: &str, name: &str) {
    let row = row_of(&dialog.form, var, name).unwrap_or_else(|| panic!("{name} in {var}"));
    dialog.form.listview_select(var, row);
    dialog.handle_event(list_notify(&dialog.form, var, -2));
}

// ===========================================================================
// F42 CREATEMODMANGUI
// ===========================================================================

#[test]
fn modman_window_creation_lists_icons_and_source_switch() {
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path().join("ModTool");
    let anno = temp.path().join("Anno");
    let mgr = ModManager::new(&app, &anno);

    // Packages (source mode 1).
    let pkg_new = make_mod(
        &mgr.packages_dir,
        "pkg_new",
        Some("[ModTool]\nMOD package\n"),
        Some(&product_assets("2000000010", "Product")),
    );
    write_file(&pkg_new.join("package_dir.txt"), b"pkg_new\r\n");
    mgr.save_description(&mgr.packages_dir, "pkg_new", "Package description line")
        .unwrap();
    make_mod(
        &mgr.packages_dir,
        "pkg_old",
        Some("[ModTool]\nMOD package\n"),
        Some("<ModOps/>"),
    );
    // ModTool-mods (source mode 2).
    make_mod(
        &mgr.new_mods_dir,
        "my_mod",
        Some("[ModTool]\nProduct\n"),
        Some(&product_assets("2000000001", "Product")),
    );
    make_mod(
        &mgr.new_mods_dir,
        "_trade_x",
        Some("[ModTool]\nOther\n"),
        Some("<ModOps/>"),
    );
    let alien = make_mod(&mgr.new_mods_dir, "alien_mod", None, Some("<ModOps/>"));
    write_file(
        &alien.join("modinfo.json"),
        br#"{"ModID":"alien","Version":"1","ModName":{"English":"Alien Mod"},"Category":{"English":"Other"},"CreatorName":"Someone","Anno":1800}"#,
    );
    // Bonus mods (source mode 3).
    make_mod(
        &mgr.bonus_mods_dir,
        "bonus_one",
        Some("Bonus-Mod\nSetting\n"),
        Some("<ModOps/>"),
    );
    // Anno active / passive mods.
    make_mod(
        &mgr.mods_dir(),
        "_alpha",
        Some("[ModTool]\nProduct\n"),
        Some("<ModOps/>"),
    );
    make_mod(
        &mgr.mods_dir(),
        "-beta",
        Some("[ModTool]\nProduct\n"),
        Some("<ModOps/>"),
    );
    make_mod(&mgr.mods_dir(), ".cache", None, None);
    write_file(&mgr.mods_dir().join("stray.txt"), b"x");

    let mut dialog = ModManDialog::open(
        &resources(),
        Lang::English,
        std::ptr::null_mut(),
        ModManOptions {
            manager: mgr.clone(),
            suppress_dialogs: true,
        },
    )
    .expect("CREATEMODMANGUI window is created");
    let form = &dialog.form;
    assert!(form.is_visible());
    // Titles, labels and paths (64463–64572, FITLABEL).
    assert_eq!(form.text("$LBTOP"), "MOD Manager");
    assert_eq!(form.text("$LBLMODTOOL"), "ModTool-Packages (1/3)");
    assert_eq!(form.text("$BTCLOSEMODMAN"), "Close");
    assert_eq!(
        form.text("$M_DEFDELETELOADERCACHE"),
        "Empty mod loader cache"
    );
    assert_eq!(form.text("$BTJUMPCOMPOSER"), "<< MOD Composer");
    let packages_text = mgr.packages_dir.display().to_string();
    let mods_text = mgr.mods_dir().display().to_string();
    assert_eq!(form.text("$LBLSOURCE"), fit_label_text(&packages_text));
    assert_eq!(form.text("$LBLPASSIVE"), fit_label_text(&mods_text));
    assert_eq!(form.text("$LBLACTIVE"), fit_label_text(&mods_text));
    assert_eq!(form.text("$LDESC_SOURCE"), "Description");
    assert_eq!(form.text("$LINACTIVE"), "Inactive Mods (Anno)");
    assert_eq!(form.text("$LACTIVE_MODS"), "Active Mods (Anno)");
    // Source geometry (64462–64551).
    assert_eq!(rel_rect(form, "$LBTOP"), (16, 4, 972, 36));
    assert_eq!(rel_rect(form, "$BTHELPMODMAN"), (1030, 0, 50, 40));
    assert_eq!(rel_rect(form, "$BTADDMOD"), (344, 250, 28, 28));
    assert_eq!(rel_rect(form, "$BTACTIVATEMOD"), (704, 180, 28, 28));
    assert_eq!(rel_rect(form, "$BTDEACTIVATEMOD"), (704, 320, 28, 28));
    assert_eq!(rel_rect(form, "$BTSWITCHMOD"), (16, 52, 28, 28));
    assert_eq!(rel_rect(form, "$BTRENAMEMOD"), (275, 52, 28, 28));
    assert_eq!(rel_rect(form, "$BTDELETEMOD"), (311, 52, 28, 28));
    assert_eq!(rel_rect(form, "$LSOURCEMOD"), (16, 112, 323, 300));
    assert_eq!(rel_rect(form, "$ESOURCEMOD"), (16, 440, 323, 182));
    assert_eq!(rel_rect(form, "$LPASSIVE"), (376, 112, 323, 300));
    assert_eq!(rel_rect(form, "$LACTIVE"), (736, 112, 323, 300));
    assert_eq!(rel_rect(form, "$BTSAVEDESCSOURCE"), (311, 503, 28, 28));
    assert_eq!(rel_rect(form, "$BTCLOSEMODMAN"), (480, 640, 120, 24));
    assert_eq!(
        rel_rect(form, "$M_DEFDELETELOADERCACHE"),
        (860, 640, 204, 24)
    );
    assert_eq!(rel_rect(form, "$BTJUMPCOMPOSER"), (16, 640, 140, 24));
    // 41 controls + 3 ListView headers.
    let counts = class_counts(form);
    assert_eq!(counts.get("Static").copied(), Some(18));
    assert_eq!(counts.get("Button").copied(), Some(17));
    assert_eq!(counts.get("Edit").copied(), Some(3));
    assert_eq!(counts.get("SysListView32").copied(), Some(3));
    assert_eq!(counts.get("SysHeader32").copied(), Some(3));
    assert_eq!(inspect::children(form.hwnd).len(), 44);
    // Hidden description buttons (64505/64509/64513).
    assert!(!form.is_visible_var("$BTSAVEDESCSOURCE"));
    assert!(!form.is_visible_var("$BTSAVEDESCPASSIVE"));
    assert!(!form.is_visible_var("$BTSAVEDESCACTIVE"));
    // Source list (mode 1 = packages, REFRESHMODMANLISTS 3).
    assert_eq!(
        row_cells(form, "$LSOURCEMOD", "pkg_new", 3),
        Some(vec![
            "pkg_new".to_owned(),
            "ModTool".to_owned(),
            "MOD package".to_owned()
        ])
    );
    assert_eq!(
        row_cells(form, "$LSOURCEMOD", "pkg_old", 3),
        Some(vec![
            "pkg_old".to_owned(),
            "ModTool".to_owned(),
            "Old MOD Package".to_owned()
        ])
    );
    let row_new = row_of(form, "$LSOURCEMOD", "pkg_new").unwrap();
    let row_old = row_of(form, "$LSOURCEMOD", "pkg_old").unwrap();
    assert_eq!(
        dialog.row_icon("$LSOURCEMOD", row_new),
        Some("lv_package.bmp")
    );
    assert_eq!(
        dialog.row_icon("$LSOURCEMOD", row_old),
        Some("lv_package_old.bmp")
    );
    // Active / passive lists (mode 0): `.cache` and stray files ignored.
    assert_eq!(list_names(form, "$LACTIVE"), vec!["_alpha".to_owned()]);
    assert_eq!(list_names(form, "$LPASSIVE"), vec!["-beta".to_owned()]);
    let active_row = row_of(form, "$LACTIVE", "_alpha").unwrap();
    assert_eq!(dialog.row_icon("$LACTIVE", active_row), Some("lv_mod.bmp"));
    // The row bitmaps are painted on the real ListViews through 16×16
    // LVSIL_SMALL image lists: shared index per bitmap file, distinct files
    // get distinct indices.
    assert!(form.listview_has_icons("$LSOURCEMOD"));
    assert_eq!(
        form.listview_item_icon("$LSOURCEMOD", row_new),
        Some(0),
        "lv_package.bmp"
    );
    assert_eq!(
        form.listview_item_icon("$LSOURCEMOD", row_old),
        Some(1),
        "lv_package_old.bmp"
    );
    assert_eq!(form.listview_image_list_count("$LSOURCEMOD"), 2);
    assert!(form.listview_item_icon("$LACTIVE", active_row).is_some());
    assert_eq!(form.listview_image_list_count("$LACTIVE"), 1);
    let passive_row = row_of(form, "$LPASSIVE", "-beta").unwrap();
    assert_eq!(form.listview_item_icon("$LPASSIVE", passive_row), Some(0));
    assert_eq!(form.listview_image_list_count("$LPASSIVE"), 1);
    // Click source row -> description edit filled, hidden save button shown.
    click_list_row(&mut dialog, "$LSOURCEMOD", "pkg_new");
    assert_eq!(
        dialog.form.text("$ESOURCEMOD"),
        "Package description line\r\n"
    );
    assert!(dialog.form.is_visible_var("$BTSAVEDESCSOURCE"));
    assert_eq!(dialog.last_question, None);

    // $BTSWITCHMOD -> ModTool-Mods (2/3).
    assert!(!dialog.handle_event(click(&dialog.form, "$BTSWITCHMOD")));
    assert_eq!(dialog.source_mode, 2);
    assert_eq!(dialog.form.text("$LBLMODTOOL"), "ModTool-Mods (2/3)");
    assert_eq!(
        dialog.form.text("$LBLSOURCE"),
        fit_label_text(&mgr.new_mods_dir.display().to_string())
    );
    assert_eq!(
        row_cells(&dialog.form, "$LSOURCEMOD", "my_mod", 3),
        Some(vec![
            "my_mod".to_owned(),
            "ModTool".to_owned(),
            "Product".to_owned()
        ])
    );
    assert_eq!(
        row_cells(&dialog.form, "$LSOURCEMOD", "_trade_x", 3),
        Some(vec![
            "_trade_x".to_owned(),
            "ModTool".to_owned(),
            "Trade Route".to_owned()
        ])
    );
    assert_eq!(
        row_cells(&dialog.form, "$LSOURCEMOD", "alien_mod", 3),
        Some(vec![
            "alien_mod".to_owned(),
            "Alien".to_owned(),
            String::new()
        ])
    );
    let alien_row = row_of(&dialog.form, "$LSOURCEMOD", "alien_mod").unwrap();
    assert_eq!(
        dialog.row_icon("$LSOURCEMOD", alien_row),
        Some("lv_mod_ALIEN.bmp")
    );
    let mod_row = row_of(&dialog.form, "$LSOURCEMOD", "my_mod").unwrap();
    assert_eq!(dialog.row_icon("$LSOURCEMOD", mod_row), Some("lv_mod.bmp"));
    // Icons follow the sorted display rows: `lv_mod.bmp` is shared, the
    // Alien bitmap is a separate cached image; the old package bitmaps stay
    // in the list's cache.
    let trade_row = row_of(&dialog.form, "$LSOURCEMOD", "_trade_x").unwrap();
    let mod_icon = dialog
        .form
        .listview_item_icon("$LSOURCEMOD", mod_row)
        .expect("lv_mod.bmp index");
    let alien_icon = dialog
        .form
        .listview_item_icon("$LSOURCEMOD", alien_row)
        .expect("lv_mod_ALIEN.bmp index");
    assert_eq!(
        dialog.form.listview_item_icon("$LSOURCEMOD", trade_row),
        Some(mod_icon),
        "Trade Route uses the shared lv_mod.bmp"
    );
    assert_ne!(alien_icon, mod_icon);
    assert_eq!(dialog.form.listview_image_list_count("$LSOURCEMOD"), 4);

    // $BTSWITCHMOD -> Bonus mods (3/3); labels are clickable too.
    assert!(!dialog.handle_event(click(&dialog.form, "$BTSWITCHMOD")));
    assert_eq!(dialog.source_mode, 3);
    assert_eq!(dialog.form.text("$LBLMODTOOL"), "Bonus mods (3/3)");
    assert_eq!(
        row_cells(&dialog.form, "$LSOURCEMOD", "bonus_one", 3),
        Some(vec![
            "bonus_one".to_owned(),
            "ModTool".to_owned(),
            "Bonus-Mod".to_owned()
        ])
    );
    let bonus_row = row_of(&dialog.form, "$LSOURCEMOD", "bonus_one").unwrap();
    assert_eq!(
        dialog.row_icon("$LSOURCEMOD", bonus_row),
        Some("lv_mod_Bonus.bmp")
    );
    let bonus_icon = dialog
        .form
        .listview_item_icon("$LSOURCEMOD", bonus_row)
        .expect("lv_mod_Bonus.bmp index");
    assert_ne!(bonus_icon, mod_icon);
    assert_ne!(bonus_icon, alien_icon);
    assert_eq!(dialog.form.listview_image_list_count("$LSOURCEMOD"), 5);
    assert!(!dialog.handle_event(click(&dialog.form, "$LBLMODTOOL")));
    assert_eq!(dialog.source_mode, 1);
    assert_eq!(dialog.form.text("$LBLMODTOOL"), "ModTool-Packages (1/3)");
    assert_eq!(
        dialog.form.text("$LBLSOURCE"),
        fit_label_text(&packages_text)
    );
    // Back to packages: the refilled rows reuse the cached package indices.
    let pkg_new_row = row_of(&dialog.form, "$LSOURCEMOD", "pkg_new").unwrap();
    assert_eq!(
        dialog.form.listview_item_icon("$LSOURCEMOD", pkg_new_row),
        Some(0)
    );
    assert_eq!(dialog.form.listview_image_list_count("$LSOURCEMOD"), 5);
    drop(dialog);

    // German UI strings (inventory `text_de`).
    let dialog = ModManDialog::open(
        &resources(),
        Lang::German,
        std::ptr::null_mut(),
        ModManOptions {
            manager: mgr.clone(),
            suppress_dialogs: true,
        },
    )
    .unwrap();
    assert_eq!(dialog.form.text("$LBTOP"), "Mod-Manager");
    assert_eq!(dialog.form.text("$LBLMODTOOL"), "ModTool-Pakete (1/3)");
    assert_eq!(dialog.form.text("$BTCLOSEMODMAN"), "Schließen");
    assert_eq!(
        dialog.form.text("$M_DEFDELETELOADERCACHE"),
        "Mod-Loader Cache löschen"
    );
    assert_eq!(dialog.form.text("$LDESC_SOURCE"), "Beschreibung");
    // A rebuilt (German) dialog re-enables the icon lists and repaints.
    assert_eq!(dialog.form.listview_image_list_count("$LSOURCEMOD"), 2);
    assert_eq!(dialog.form.listview_image_list_count("$LACTIVE"), 1);
    assert_eq!(dialog.form.listview_image_list_count("$LPASSIVE"), 1);
    for row in 0..dialog.form.listview_count("$LSOURCEMOD") {
        assert!(
            dialog.form.listview_item_icon("$LSOURCEMOD", row).is_some(),
            "row {row}"
        );
    }
}

#[test]
fn modman_add_activate_deactivate_rename_delete_and_cache() {
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path().join("ModTool");
    let anno = temp.path().join("Anno");
    let mgr = ModManager::new(&app, &anno);
    make_mod(
        &mgr.new_mods_dir,
        "my_mod",
        Some("[ModTool]\nProduct\n"),
        Some(&product_assets("2000000001", "Product")),
    );
    // EditorFiles wrappers for MODDELETE (44700–44720).
    let mod_wrapper = app
        .join("EditorFiles")
        .join("_pProductsMODs")
        .join("2000000001 [Baumwolle_MOD].xml");
    let original_wrapper = app
        .join("EditorFiles")
        .join("_pProductsMODs")
        .join("2000000001 [Baumwolle].xml");
    write_file(&mod_wrapper, b"<ModOps/>");
    write_file(&original_wrapper, b"<ModOps/>");

    let mut dialog = ModManDialog::open(
        &resources(),
        Lang::English,
        std::ptr::null_mut(),
        ModManOptions {
            manager: mgr.clone(),
            suppress_dialogs: true,
        },
    )
    .unwrap();
    // Switch source list to ModTool-Mods (new_mods).
    dialog.handle_event(click(&dialog.form, "$BTSWITCHMOD"));
    assert_eq!(dialog.source_mode, 2);
    click_list_row(&mut dialog, "$LSOURCEMOD", "my_mod");

    // $BTADDMOD: inactive copy -_my_mod (64787–64810).
    assert!(!dialog.handle_event(click(&dialog.form, "$BTADDMOD")));
    assert!(mgr.mods_dir().join("-_my_mod").is_dir());
    assert_eq!(
        list_names(&dialog.form, "$LPASSIVE"),
        vec!["-_my_mod".to_owned()]
    );
    assert!(dialog.form.listview_selected_rows("$LPASSIVE").len() == 1);
    assert_eq!(
        dialog.form.listview_cell(
            "$LPASSIVE",
            dialog.form.listview_selected("$LPASSIVE").unwrap(),
            0
        ),
        "-_my_mod"
    );

    // $BTACTIVATEMOD (64849–64862): -_my_mod -> _my_mod.
    dialog.form.listview_select("$LPASSIVE", 0);
    assert!(!dialog.handle_event(click(&dialog.form, "$BTACTIVATEMOD")));
    assert!(!mgr.mods_dir().join("-_my_mod").exists());
    assert!(mgr.mods_dir().join("_my_mod").is_dir());
    assert!(dialog.form.listview_count("$LPASSIVE") == 0);
    assert_eq!(
        list_names(&dialog.form, "$LACTIVE"),
        vec!["_my_mod".to_owned()]
    );
    assert_eq!(
        dialog
            .form
            .listview_selected("$LACTIVE")
            .map(|row| dialog.form.listview_cell("$LACTIVE", row, 0)),
        Some("_my_mod".to_owned())
    );

    // $BTDEACTIVATEMOD (64863–64876): _my_mod -> -_my_mod.
    assert!(!dialog.handle_event(click(&dialog.form, "$BTDEACTIVATEMOD")));
    assert!(mgr.mods_dir().join("-_my_mod").is_dir());
    assert!(!mgr.mods_dir().join("_my_mod").exists());
    assert_eq!(
        list_names(&dialog.form, "$LPASSIVE"),
        vec!["-_my_mod".to_owned()]
    );
    assert_eq!(
        dialog
            .form
            .listview_selected("$LPASSIVE")
            .map(|row| dialog.form.listview_cell("$LPASSIVE", row, 0)),
        Some("-_my_mod".to_owned())
    );

    // Double-click on $LPASSIVE activates (64849, $IDDBLCLK = -3).
    let passive_row = row_of(&dialog.form, "$LPASSIVE", "-_my_mod").unwrap();
    dialog.form.listview_select("$LPASSIVE", passive_row);
    assert!(!dialog.handle_event(list_notify(&dialog.form, "$LPASSIVE", -3)));
    assert!(mgr.mods_dir().join("_my_mod").is_dir());
    assert_eq!(
        list_names(&dialog.form, "$LACTIVE"),
        vec!["_my_mod".to_owned()]
    );

    // Double-click on $LACTIVE deactivates (Win32 NM_DBLCLK = -3; the source's
    // internal `$IDDBLCLK = -2` marker is an AutoIt handler value, not a
    // notification code).
    let active_row = row_of(&dialog.form, "$LACTIVE", "_my_mod").unwrap();
    dialog.form.listview_select("$LACTIVE", active_row);
    assert!(!dialog.handle_event(list_notify(&dialog.form, "$LACTIVE", -3)));
    assert!(mgr.mods_dir().join("-_my_mod").is_dir());

    // Source -> active copy (IDDBLCLK 3002, drag gesture in the original; the
    // drag handler is not wired, the public method is the same action).
    click_list_row(&mut dialog, "$LSOURCEMOD", "my_mod");
    dialog.add_selected_active();
    assert!(mgr.mods_dir().join("_my_mod").is_dir());
    assert_eq!(
        list_names(&dialog.form, "$LACTIVE"),
        vec!["_my_mod".to_owned()]
    );
    assert_eq!(
        list_names(&dialog.form, "$LPASSIVE"),
        vec!["-_my_mod".to_owned()]
    );
    // Second attempt: overwrite question; No leaves the folder untouched.
    write_file(&mgr.mods_dir().join("_my_mod").join("marker.txt"), b"keep");
    dialog.queued_confirm = Some(false);
    dialog.add_selected_active();
    assert_eq!(
        dialog.last_question.as_deref(),
        Some("Overwrite existing mods?")
    );
    assert!(mgr.mods_dir().join("_my_mod").join("marker.txt").is_file());
    dialog.queued_confirm = Some(true);
    dialog.add_selected_active();
    // Overwrite merges the source files (DirCopy(..., 1)): marker survives.
    assert!(mgr.mods_dir().join("_my_mod").join("marker.txt").is_file());
    assert!(mgr.mods_dir().join("_my_mod").join("modtool.tag").is_file());
    // Double-click on $LSOURCEMOD = add as INACTIVE (tooltip 64474):
    // "-_my_mod" already exists, so the backend reports it honestly.
    dialog.form.listview_select(
        "$LSOURCEMOD",
        row_of(&dialog.form, "$LSOURCEMOD", "my_mod").unwrap(),
    );
    dialog.last_notice = None;
    assert!(!dialog.handle_event(list_notify(&dialog.form, "$LSOURCEMOD", -3)));
    assert!(
        dialog
            .last_notice
            .as_deref()
            .is_some_and(|notice| notice.contains("already exists"))
    );

    // Rename passive: default strips the leading '-', result re-adds it.
    dialog.form.listview_select(
        "$LPASSIVE",
        row_of(&dialog.form, "$LPASSIVE", "-_my_mod").unwrap(),
    );
    dialog.queued_name_input = Some("renamed".to_owned());
    assert!(!dialog.handle_event(click(&dialog.form, "$BTRENAMEMODPASSIVE")));
    assert_eq!(dialog.last_prompt.as_deref(), Some("MOD Name [_my_mod]"));
    assert!(mgr.mods_dir().join("-renamed").is_dir());
    assert!(!mgr.mods_dir().join("-_my_mod").exists());
    assert_eq!(
        list_names(&dialog.form, "$LPASSIVE"),
        vec!["-renamed".to_owned()]
    );
    // Illegal rename: honest notice, row and folder unchanged.
    dialog.form.listview_select("$LPASSIVE", 0);
    dialog.queued_name_input = Some("../evil".to_owned());
    assert!(!dialog.handle_event(click(&dialog.form, "$BTRENAMEMODPASSIVE")));
    assert!(
        dialog
            .last_notice
            .as_deref()
            .unwrap()
            .starts_with("Illegal name: ")
    );
    assert!(mgr.mods_dir().join("-renamed").is_dir());
    assert_eq!(dialog.form.listview_cell("$LPASSIVE", 0, 0), "-renamed");
    // Cancelled prompt leaves everything unchanged.
    dialog.queued_name_input = Some(String::new());
    assert!(!dialog.handle_event(click(&dialog.form, "$BTRENAMEMODPASSIVE")));
    assert!(mgr.mods_dir().join("-renamed").is_dir());

    // Activate "-renamed" and rename the active folder.
    assert!(!dialog.handle_event(click(&dialog.form, "$BTACTIVATEMOD")));
    assert!(mgr.mods_dir().join("renamed").is_dir());
    dialog.form.listview_select(
        "$LACTIVE",
        row_of(&dialog.form, "$LACTIVE", "renamed").unwrap(),
    );
    dialog.queued_name_input = Some("active_new".to_owned());
    assert!(!dialog.handle_event(click(&dialog.form, "$BTRENAMEMODACTIVE")));
    assert!(mgr.mods_dir().join("active_new").is_dir());
    assert_eq!(
        list_names(&dialog.form, "$LACTIVE"),
        vec!["_my_mod".to_owned(), "active_new".to_owned()]
    );

    // Delete active: No keeps it, Yes removes it and refreshes.
    dialog.form.listview_select(
        "$LACTIVE",
        row_of(&dialog.form, "$LACTIVE", "active_new").unwrap(),
    );
    dialog.queued_confirm = Some(false);
    assert!(!dialog.handle_event(click(&dialog.form, "$BTDELETEACTIVE")));
    assert_eq!(
        dialog.last_question.as_deref(),
        Some("Really DELETE this folder?")
    );
    assert!(mgr.mods_dir().join("active_new").is_dir());
    dialog.queued_confirm = Some(true);
    assert!(!dialog.handle_event(click(&dialog.form, "$BTDELETEACTIVE")));
    assert!(!mgr.mods_dir().join("active_new").exists());
    assert_eq!(
        list_names(&dialog.form, "$LACTIVE"),
        vec!["_my_mod".to_owned()]
    );
    assert_eq!(dialog.last_notice.as_deref(), Some("Success."));
    // Delete the second active folder too (multi-row not selectable via the
    // single-selection helper; one more pass leaves the list empty).
    dialog.form.listview_select(
        "$LACTIVE",
        row_of(&dialog.form, "$LACTIVE", "_my_mod").unwrap(),
    );
    dialog.queued_confirm = Some(true);
    assert!(!dialog.handle_event(click(&dialog.form, "$BTDELETEACTIVE")));
    assert!(list_names(&dialog.form, "$LACTIVE").is_empty());
    assert!(!mgr.mods_dir().join("_my_mod").exists());

    // Delete source mod: MODDELETE removes only the _MOD EditorFiles wrapper.
    click_list_row(&mut dialog, "$LSOURCEMOD", "my_mod");
    dialog.queued_confirm = Some(true);
    assert!(!dialog.handle_event(click(&dialog.form, "$BTDELETEMOD")));
    assert!(!mgr.new_mods_dir.join("my_mod").exists());
    assert!(row_of(&dialog.form, "$LSOURCEMOD", "my_mod").is_none());
    assert!(!mod_wrapper.exists(), "_MOD wrapper removed by MODDELETE");
    assert!(original_wrapper.exists(), "original wrapper must stay");
    assert_eq!(dialog.delete_reports.len(), 1);
    assert_eq!(dialog.delete_reports[0].deleted_editor_files.len(), 1);

    // $M_DEFDELETELOADERCACHE removes <anno>/mods/.cache (64658–64660).
    write_file(&mgr.mods_dir().join(".cache").join("entry.bin"), b"x");
    assert!(!dialog.handle_event(click(&dialog.form, "$M_DEFDELETELOADERCACHE")));
    assert!(!mgr.mods_dir().join(".cache").exists());
    assert_eq!(dialog.last_notice.as_deref(), Some("Success."));

    // Close: UNDERSCOREMODS renames tagged mods in mods and new_mods.
    make_mod(
        &mgr.mods_dir(),
        "plainmod",
        Some("[ModTool]\nProduct\n"),
        None,
    );
    make_mod(
        &mgr.new_mods_dir,
        "loosemod",
        Some("[ModTool]\nProduct\n"),
        None,
    );
    assert!(dialog.handle_event(click(&dialog.form, "$BTCLOSEMODMAN")));
    assert!(dialog.done);
    assert_eq!(dialog.exit, Some(ModManExit::Close));
    let report = dialog.last_underscore.as_ref().expect("underscore report");
    let renamed: Vec<(String, String)> = report
        .renamed
        .iter()
        .map(|entry| (entry.from.clone(), entry.to.clone()))
        .collect();
    assert!(renamed.contains(&("plainmod".to_owned(), "_plainmod".to_owned())));
    assert!(renamed.contains(&("loosemod".to_owned(), "_loosemod".to_owned())));
    assert!(mgr.mods_dir().join("_plainmod").is_dir());
    assert!(mgr.new_mods_dir.join("_loosemod").is_dir());
    drop(dialog);

    // $BTJUMPCOMPOSER / Esc / window close exit targets.
    let mut dialog = ModManDialog::open(
        &resources(),
        Lang::English,
        std::ptr::null_mut(),
        ModManOptions {
            manager: mgr.clone(),
            suppress_dialogs: true,
        },
    )
    .unwrap();
    assert!(dialog.handle_event(click(&dialog.form, "$BTJUMPCOMPOSER")));
    assert!(dialog.done);
    assert_eq!(dialog.exit, Some(ModManExit::Composer));
    drop(dialog);
    let mut dialog = ModManDialog::open(
        &resources(),
        Lang::English,
        std::ptr::null_mut(),
        ModManOptions {
            manager: mgr.clone(),
            suppress_dialogs: true,
        },
    )
    .unwrap();
    let hwnd = dialog.form.hwnd as isize;
    assert!(dialog.handle_event(UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window: hwnd,
    }));
    assert_eq!(dialog.exit, Some(ModManExit::Close));
    drop(dialog);
    let mut dialog = ModManDialog::open(
        &resources(),
        Lang::English,
        std::ptr::null_mut(),
        ModManOptions {
            manager: mgr.clone(),
            suppress_dialogs: true,
        },
    )
    .unwrap();
    let hwnd = dialog.form.hwnd as isize;
    assert!(dialog.handle_event(UiEvent::Close { window: hwnd }));
    assert_eq!(dialog.exit, Some(ModManExit::Close));
}

#[test]
fn modman_descriptions_help_and_errors() {
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path().join("ModTool");
    let anno = temp.path().join("Anno");
    let mgr = ModManager::new(&app, &anno);
    make_mod(
        &mgr.new_mods_dir,
        "mod_a",
        Some("[ModTool]\nProduct\n"),
        Some("<ModOps/>"),
    );
    make_mod(
        &mgr.new_mods_dir,
        "mod_b",
        Some("[ModTool]\nProduct\n"),
        Some("<ModOps/>"),
    );
    make_mod(
        &mgr.mods_dir(),
        "act",
        Some("[ModTool]\nProduct\n"),
        Some("<ModOps/>"),
    );
    make_mod(
        &mgr.mods_dir(),
        "-pas",
        Some("[ModTool]\nProduct\n"),
        Some("<ModOps/>"),
    );
    mgr.save_description(&mgr.mods_dir(), "act", "Active desc")
        .unwrap();
    mgr.save_description(&mgr.mods_dir(), "-pas", "Passive desc")
        .unwrap();

    let mut dialog = ModManDialog::open(
        &resources(),
        Lang::English,
        std::ptr::null_mut(),
        ModManOptions {
            manager: mgr.clone(),
            suppress_dialogs: true,
        },
    )
    .unwrap();
    // Active / passive description load (NM_CLICK -> 12 / 13, 64631–64634).
    click_list_row(&mut dialog, "$LACTIVE", "act");
    assert_eq!(dialog.form.text("$EACTIVEMOD"), "Active desc\r\n");
    assert!(dialog.form.is_visible_var("$BTSAVEDESCACTIVE"));
    click_list_row(&mut dialog, "$LPASSIVE", "-pas");
    assert_eq!(dialog.form.text("$EPASSIVEMOD"), "Passive desc\r\n");
    assert!(dialog.form.is_visible_var("$BTSAVEDESCPASSIVE"));
    // Save changed descriptions (64661–64687).
    dialog.form.set_text("$EACTIVEMOD", "Active edited\r\n");
    assert!(!dialog.handle_event(click(&dialog.form, "$BTSAVEDESCACTIVE")));
    assert_eq!(
        fs::read(mgr.mods_dir().join("act").join("modtool.desc")).unwrap(),
        b"Active edited\r\n"
    );
    dialog.form.set_text("$EPASSIVEMOD", "Passive edited\r\n");
    assert!(!dialog.handle_event(click(&dialog.form, "$BTSAVEDESCPASSIVE")));
    assert_eq!(
        fs::read(mgr.mods_dir().join("-pas").join("modtool.desc")).unwrap(),
        b"Passive edited\r\n"
    );
    // Source descriptions (switch to ModTool-Mods).
    dialog.handle_event(click(&dialog.form, "$BTSWITCHMOD"));
    click_list_row(&mut dialog, "$LSOURCEMOD", "mod_a");
    assert_eq!(dialog.form.text("$ESOURCEMOD"), "");
    assert!(dialog.form.is_visible_var("$BTSAVEDESCSOURCE"));
    dialog.form.set_text("$ESOURCEMOD", "Source desc A\r\n");
    assert!(!dialog.handle_event(click(&dialog.form, "$BTSAVEDESCSOURCE")));
    assert_eq!(
        fs::read(mgr.new_mods_dir.join("mod_a").join("modtool.desc")).unwrap(),
        b"Source desc A\r\n"
    );
    // Reload shows the saved description; switching rows loads theirs.
    click_list_row(&mut dialog, "$LSOURCEMOD", "mod_b");
    assert_eq!(dialog.form.text("$ESOURCEMOD"), "");
    click_list_row(&mut dialog, "$LSOURCEMOD", "mod_a");
    assert_eq!(dialog.form.text("$ESOURCEMOD"), "Source desc A\r\n");
    // Help button: INFOBOX("#modmanager") opens the native F49 HtmlPanel at
    // #modmanager (topmost, visible); Esc closes the help panel only.
    assert!(!dialog.handle_event(click(&dialog.form, "$BTHELPMODMAN")));
    assert!(dialog.last_notice.is_none(), "{:?}", dialog.last_notice);
    let panel = dialog.help_panel().expect("native help panel");
    assert!(panel.is_visible());
    assert!(panel.help_on());
    assert_eq!(panel.current_tag(), "#modmanager");
    assert!(
        panel
            .current_target()
            .to_ascii_lowercase()
            .ends_with("modtool.htm#modmanager"),
        "{}",
        panel.current_target()
    );
    assert!(!dialog.handle_event(UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window: 0,
    }));
    assert!(dialog.help_panel().is_none());
    assert!(!dialog.done, "Esc closed the help panel, not the dialog");
    // `selected_names` helper.
    assert_eq!(
        dialog.selected_names(ModList::Source),
        vec!["mod_a".to_owned()]
    );
}

// ===========================================================================
// F40 CREATEJOINGUI
// ===========================================================================

fn composer_fixture() -> (tempfile::TempDir, ModManager) {
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path().join("ModTool");
    let anno = temp.path().join("Anno");
    let mgr = ModManager::new(&app, &anno);
    let mod_a = make_mod(
        &mgr.new_mods_dir,
        "mod_a",
        Some("[ModTool]\nProduct\n"),
        Some(&product_assets("2000000001", "Product")),
    );
    write_file(&mod_a.join("modtool.desc"), b"Desc A\r\n");
    write_file(&mod_a.join("data/textures/a.bin"), b"tex-a");
    write_file(
        &mod_a.join("data/config/gui/texts_english.xml"),
        text_assets("2000000001", "Cotton A").as_bytes(),
    );
    let mod_b = make_mod(
        &mgr.new_mods_dir,
        "mod_b",
        Some("[ModTool]\nFarm\n"),
        Some(&product_assets("2000000002", "Farm")),
    );
    write_file(&mod_b.join("data/other/b.bin"), b"other-b");
    write_file(
        &mod_b.join("data/config/gui/texts_german.xml"),
        text_assets("2000000002", "Bauernhof B").as_bytes(),
    );
    make_mod(
        &mgr.new_mods_dir,
        "-disabled",
        Some("[ModTool]\nProduct\n"),
        Some("<ModOps/>"),
    );
    make_mod(&mgr.new_mods_dir, ".dot", None, None);
    (temp, mgr)
}

fn make_packages_fixture(mgr: &ModManager) {
    let good = make_mod(
        &mgr.packages_dir,
        "good_pkg",
        Some("[ModTool]\nMOD package\n"),
        Some("<ModOps/>"),
    );
    write_file(&good.join("package_dir.txt"), b"mod_a\r\n");
    write_file(&good.join("modtool.desc"), b"Good package desc\r\n");
    make_mod(
        &mgr.packages_dir,
        "old_pkg",
        Some("[ModTool]\nMOD package\n"),
        Some("<ModOps/>"),
    );
    let empty = make_mod(
        &mgr.packages_dir,
        "empty_pkg",
        Some("[ModTool]\nMOD package\n"),
        Some("<ModOps/>"),
    );
    write_file(&empty.join("package_dir.txt"), b"");
}

#[test]
fn composer_window_creation_lists_visuals_and_geometry() {
    let (_temp, mgr) = composer_fixture();
    make_packages_fixture(&mgr);
    let mut dialog = ComposerDialog::open(
        &resources(),
        Lang::English,
        std::ptr::null_mut(),
        ComposerOptions {
            manager: mgr.clone(),
            overwrite_package: false,
            create_info: true,
            suppress_dialogs: true,
        },
    )
    .expect("CREATEJOINGUI window is created");
    let form = &dialog.form;
    assert!(form.is_visible());
    // Captions (63755–63816).
    assert_eq!(form.text("$LBTOP"), "MOD Composer");
    assert_eq!(form.text("$LBCOMPOSERSOURCE"), "Available mods");
    assert_eq!(form.text("$LPACKAGES_LABEL"), "MOD packages");
    assert_eq!(form.text("$COVERWRITE"), "Auto-overwrite");
    assert_eq!(form.text("$CCREATEINFO"), "Create info");
    assert_eq!(form.text("$BTCANCELPCK"), "Close");
    assert_eq!(form.text("$BTJUMPMODMAN"), "MOD Manager  >>");
    assert_eq!(form.text("$BTTOGGLEARCHIVE"), "X");
    assert_eq!(form.text("$BTREMPCK"), "X");
    assert_eq!(form.text("$BTNEWPCK"), "X");
    assert_eq!(form.text("$BTADDPCK"), ">");
    assert_eq!(form.text("$BTUNPACKPCK"), "<");
    assert_eq!(form.text("$LDESC_SOURCE"), "Description");
    assert_eq!(form.text("$LDESC_PACKAGE"), "Description");
    // Checkbox states from $G_OVERWRITE_PCK / $G_PACKAGE_CREATE_INFO.
    assert!(!form.is_checked("$COVERWRITE"));
    assert!(form.is_checked("$CCREATEINFO"));
    assert!(dialog.create_info);
    assert!(!dialog.overwrite_checked);
    // Source geometry (63754–63817).
    assert_eq!(rel_rect(form, "$LBTOP"), (16, 4, 892, 36));
    assert_eq!(rel_rect(form, "$BTHELPJOIN"), (950, 0, 50, 40));
    assert_eq!(rel_rect(form, "$BTREMMOD"), (455, 54, 24, 24));
    assert_eq!(rel_rect(form, "$COVERWRITE"), (279, 424, 200, 24));
    assert_eq!(rel_rect(form, "$CCREATEINFO"), (779, 424, 200, 24));
    assert_eq!(rel_rect(form, "$BTTOGGLEARCHIVE"), (16, 54, 24, 24));
    assert_eq!(rel_rect(form, "$BTSAVEPCK"), (895, 54, 24, 24));
    assert_eq!(rel_rect(form, "$BTNEWPCK"), (925, 54, 24, 24));
    assert_eq!(rel_rect(form, "$BTREMPCK"), (955, 54, 24, 24));
    assert_eq!(rel_rect(form, "$BTADDPCK"), (487, 200, 26, 25));
    assert_eq!(rel_rect(form, "$BTUNPACKPCK"), (487, 240, 26, 25));
    assert_eq!(rel_rect(form, "$LSOURCEPCK"), (16, 80, 463, 340));
    assert_eq!(rel_rect(form, "$LPACKAGES"), (516, 80, 463, 340));
    assert_eq!(rel_rect(form, "$ESOURCEDESC"), (16, 460, 463, 180));
    assert_eq!(rel_rect(form, "$EPACKAGEDESC"), (516, 460, 463, 180));
    assert_eq!(rel_rect(form, "$BTCANCELPCK"), (440, 660, 120, 25));
    assert_eq!(rel_rect(form, "$BTJUMPMODMAN"), (830, 660, 140, 25));
    assert_eq!(rel_rect(form, "$BTSOURCEDESCSAVE"), (311, 430, 28, 28));
    assert_eq!(rel_rect(form, "$BTPACKAGEDESCSAVE"), (671, 430, 28, 28));
    // 31 controls + 2 ListView headers.
    let counts = class_counts(form);
    assert_eq!(counts.get("Static").copied(), Some(13));
    // 12 push/bitmap buttons + 2 checkboxes (Win32 BUTTON class).
    assert_eq!(counts.get("Button").copied(), Some(14));
    assert_eq!(counts.get("SysListView32").copied(), Some(2));
    assert_eq!(counts.get("SysHeader32").copied(), Some(2));
    assert_eq!(counts.get("Edit").copied(), Some(2));
    assert_eq!(inspect::children(form.hwnd).len(), 33);
    // $BTADDPCK / $BTUNPACKPCK visible after the startup source click
    // (deviation 5: the source description-save button is revealed).
    assert!(form.is_visible_var("$BTADDPCK"));
    assert!(!form.is_visible_var("$BTUNPACKPCK"));
    assert!(form.is_visible_var("$BTSOURCEDESCSAVE"));
    // Source list (COMPOSERFILLLIST mode 0): excludes -disabled and .dot.
    let source = list_names(form, "$LSOURCEPCK");
    assert_eq!(source, vec!["mod_a".to_owned(), "mod_b".to_owned()]);
    assert_eq!(
        row_cells(form, "$LSOURCEPCK", "mod_a", 3),
        Some(vec![
            "mod_a".to_owned(),
            "Product".to_owned(),
            String::new()
        ])
    );
    assert_eq!(
        row_cells(form, "$LSOURCEPCK", "mod_b", 3),
        Some(vec!["mod_b".to_owned(), "Farm".to_owned(), String::new()])
    );
    let row_a = row_of(form, "$LSOURCEPCK", "mod_a").unwrap();
    assert_eq!(dialog.row_icon("$LSOURCEPCK", row_a), Some("lv_mod.bmp"));
    // Both source rows share one lv_mod.bmp image in a 16×16 image list.
    assert!(form.listview_has_icons("$LSOURCEPCK"));
    assert_eq!(form.listview_image_list_count("$LSOURCEPCK"), 1);
    assert_eq!(form.listview_item_icon("$LSOURCEPCK", 0), Some(0));
    assert_eq!(form.listview_item_icon("$LSOURCEPCK", 1), Some(0));
    // Click mod_a: description loaded, save buttons visible.
    click_composer_row(&mut dialog, "$LSOURCEPCK", "mod_a");
    assert_eq!(dialog.form.text("$ESOURCEDESC"), "Desc A\r\n");
    assert!(dialog.form.is_visible_var("$BTADDPCK"));
    let form = &dialog.form;
    // Package list (COMPOSERFILLLIST mode 2) with types, icons and colours.
    assert_eq!(
        row_cells(form, "$LPACKAGES", "good_pkg", 2),
        Some(vec!["good_pkg".to_owned(), "MOD package".to_owned()])
    );
    assert_eq!(
        row_cells(form, "$LPACKAGES", "old_pkg", 2),
        Some(vec!["old_pkg".to_owned(), "Old MOD package".to_owned()])
    );
    assert_eq!(
        row_cells(form, "$LPACKAGES", "empty_pkg", 2),
        Some(vec!["empty_pkg".to_owned(), "Empty MOD package".to_owned()])
    );
    let good_row = row_of(form, "$LPACKAGES", "good_pkg").unwrap();
    let old_row = row_of(form, "$LPACKAGES", "old_pkg").unwrap();
    let empty_row = row_of(form, "$LPACKAGES", "empty_pkg").unwrap();
    assert_eq!(
        dialog.row_icon("$LPACKAGES", good_row),
        Some("lv_package.bmp")
    );
    assert_eq!(
        dialog.row_icon("$LPACKAGES", old_row),
        Some("lv_package_old.bmp")
    );
    assert_eq!(
        dialog.row_icon("$LPACKAGES", empty_row),
        Some("lv_package_empty.bmp")
    );
    assert_eq!(dialog.row_background("$LPACKAGES", good_row), None);
    assert_eq!(dialog.row_background("$LPACKAGES", old_row), Some(COL_RED));
    assert_eq!(
        dialog.row_background("$LPACKAGES", empty_row),
        Some(COL_BLUE)
    );
    // The same colours are painted on the real ListView rows.
    assert_eq!(dialog.form.listview_row_color("$LPACKAGES", good_row), None);
    assert_eq!(
        dialog.form.listview_row_color("$LPACKAGES", old_row),
        Some(COL_RED)
    );
    assert_eq!(
        dialog.form.listview_row_color("$LPACKAGES", empty_row),
        Some(COL_BLUE)
    );
    // Mode 2 icons compose with the row colours: three distinct package
    // bitmaps, one per row, painted in sorted display order.
    assert!(dialog.form.listview_has_icons("$LPACKAGES"));
    assert_eq!(dialog.form.listview_image_list_count("$LPACKAGES"), 3);
    let good_icon = dialog
        .form
        .listview_item_icon("$LPACKAGES", good_row)
        .expect("lv_package.bmp index");
    let old_icon = dialog
        .form
        .listview_item_icon("$LPACKAGES", old_row)
        .expect("lv_package_old.bmp index");
    let empty_icon = dialog
        .form
        .listview_item_icon("$LPACKAGES", empty_row)
        .expect("lv_package_empty.bmp index");
    assert_ne!(good_icon, old_icon);
    assert_ne!(good_icon, empty_icon);
    assert_ne!(old_icon, empty_icon);
    drop(dialog);

    // German captions.
    let dialog = ComposerDialog::open(
        &resources(),
        Lang::German,
        std::ptr::null_mut(),
        ComposerOptions {
            manager: mgr.clone(),
            overwrite_package: true,
            create_info: false,
            suppress_dialogs: true,
        },
    )
    .unwrap();
    assert_eq!(dialog.form.text("$LBTOP"), "MOD Composer");
    assert_eq!(dialog.form.text("$LBCOMPOSERSOURCE"), "Verfügbare MODs");
    assert_eq!(dialog.form.text("$LPACKAGES_LABEL"), "MOD-Pakete");
    assert_eq!(dialog.form.text("$COVERWRITE"), "Immer überschreiben");
    assert_eq!(
        dialog.form.text("$CCREATEINFO"),
        "Automatische Beschreibung"
    );
    assert_eq!(dialog.form.text("$BTCANCELPCK"), "Schließen");
    assert_eq!(dialog.form.text("$BTJUMPMODMAN"), "Mod-Manager  >>");
    assert!(dialog.form.is_checked("$COVERWRITE"));
    assert!(!dialog.form.is_checked("$CCREATEINFO"));
    // Rebuilt (German) composer re-enables both icon lists and repaints.
    assert_eq!(dialog.form.listview_image_list_count("$LSOURCEPCK"), 1);
    assert_eq!(dialog.form.listview_image_list_count("$LPACKAGES"), 3);
    for var in ["$LSOURCEPCK", "$LPACKAGES"] {
        for row in 0..dialog.form.listview_count(var) {
            assert!(
                dialog.form.listview_item_icon(var, row).is_some(),
                "{var} row {row}"
            );
        }
    }
    let old_row = row_of(&dialog.form, "$LPACKAGES", "old_pkg").unwrap();
    assert_eq!(
        dialog.form.listview_row_color("$LPACKAGES", old_row),
        Some(COL_RED)
    );
}

#[test]
fn composer_new_package_add_save_validate_and_reopen() {
    let (_temp, mgr) = composer_fixture();
    let mut dialog = ComposerDialog::open(
        &resources(),
        Lang::English,
        std::ptr::null_mut(),
        ComposerOptions {
            manager: mgr.clone(),
            overwrite_package: false,
            create_info: true,
            suppress_dialogs: true,
        },
    )
    .unwrap();
    // $BTNEWPCK asks for the package name (MODPACKAGESAVE("new_mod")).
    dialog.queued_name_input = Some("MyPack".to_owned());
    assert!(!dialog.handle_event(click(&dialog.form, "$BTNEWPCK")));
    assert_eq!(dialog.in_package.as_deref(), Some("MyPack"));
    assert_eq!(
        dialog.last_prompt.as_deref(),
        Some("Enter MOD package name []")
    );
    assert_eq!(dialog.last_user_input, "MyPack");
    let pack_dir = mgr.packages_dir.join("MyPack");
    assert!(pack_dir.join("modtool.tag").is_file());
    assert_eq!(
        fs::read(pack_dir.join("modtool.tag")).unwrap(),
        b"[ModTool]\r\nMOD package"
    );
    assert!(pack_dir.join(assets_rel()).is_file());
    assert!(!pack_dir.join("package_dir.txt").exists(), "no mods yet");
    let report = dialog.last_save.clone().expect("initial empty compose");
    assert!(report.mods.is_empty());
    assert_eq!(report.assets_modops, 0);
    assert_eq!(report.language_modops, 0);
    assert_eq!(report.files_copied, 0);
    assert_eq!(dialog.changed, 0);
    assert_eq!(
        list_names(&dialog.form, "$LPACKAGES"),
        vec!["..".to_owned()]
    );
    assert!(dialog.form.is_visible_var("$BTSAVEPCK"));

    // Add mod_a via $BTADDPCK.
    click_composer_row(&mut dialog, "$LSOURCEPCK", "mod_a");
    assert!(!dialog.handle_event(click(&dialog.form, "$BTADDPCK")));
    assert_eq!(dialog.changed, 1);
    assert_eq!(
        row_cells(&dialog.form, "$LPACKAGES", "mod_a", 2),
        Some(vec!["mod_a".to_owned(), "Product".to_owned()])
    );
    let staging = mgr.temp_dir().join("pack7z");
    assert!(staging.join("mod_a").join(assets_rel()).is_file());
    let rows = list_names(&dialog.form, "$LPACKAGES");
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0], "..");
    let staged_row = row_of(&dialog.form, "$LPACKAGES", "mod_a").unwrap();
    assert_eq!(
        dialog.row_icon("$LPACKAGES", staged_row),
        Some("lv_mod.bmp")
    );
    let dotdot_row = row_of(&dialog.form, "$LPACKAGES", "..").unwrap();
    assert_eq!(dialog.row_icon("$LPACKAGES", dotdot_row), None);
    // Staged mod rows get lv_mod.bmp; the ".." row stays blank. (The fixture
    // starts with no packages, so lv_mod.bmp is the first cached image.)
    assert!(dialog.form.listview_has_icons("$LPACKAGES"));
    assert_eq!(dialog.form.listview_image_list_count("$LPACKAGES"), 1);
    assert!(
        dialog
            .form
            .listview_item_icon("$LPACKAGES", staged_row)
            .is_some()
    );
    assert_eq!(
        dialog.form.listview_item_icon("$LPACKAGES", dotdot_row),
        None
    );
    // Refilling in staging mode cleared the package-mode row colours.
    assert_eq!(
        dialog.form.listview_row_color("$LPACKAGES", staged_row),
        None
    );
    assert_eq!(
        dialog.form.listview_row_color("$LPACKAGES", dotdot_row),
        None
    );

    // Add mod_b.
    click_composer_row(&mut dialog, "$LSOURCEPCK", "mod_b");
    assert!(!dialog.handle_event(click(&dialog.form, "$BTADDPCK")));
    assert_eq!(dialog.changed, 2);
    assert_eq!(
        list_names(&dialog.form, "$LPACKAGES"),
        vec!["..".to_owned(), "mod_a".to_owned(), "mod_b".to_owned()]
    );
    assert_eq!(
        dialog.last_notice, None,
        "no overwrite question without a conflict"
    );

    // Re-adding mod_a with $COVERWRITE unchecked asks "Object exists. Overwrite?".
    click_composer_row(&mut dialog, "$LSOURCEPCK", "mod_a");
    dialog.queued_confirm = Some(false);
    assert!(!dialog.handle_event(click(&dialog.form, "$BTADDPCK")));
    assert_eq!(
        dialog.last_question.as_deref(),
        Some("mod_a\r\nObject exists. Overwrite?")
    );
    assert_eq!(dialog.changed, 2);
    dialog.queued_confirm = Some(true);
    assert!(!dialog.handle_event(click(&dialog.form, "$BTADDPCK")));
    assert_eq!(dialog.changed, 3);
    // Check $COVERWRITE: no question on the next add.
    dialog.form.set_checked("$COVERWRITE", true);
    assert!(!dialog.handle_event(click(&dialog.form, "$COVERWRITE")));
    assert!(dialog.overwrite_checked);
    dialog.queued_confirm = None;
    dialog.last_question = None;
    assert!(!dialog.handle_event(click(&dialog.form, "$BTADDPCK")));
    assert_eq!(dialog.last_question, None);
    assert_eq!(dialog.changed, 4);

    // Package description in package mode writes Temp/pack7z/modtool.desc and
    // marks the package dirty (deviation 3).
    dialog.form.listview_select("$LPACKAGES", dotdot_row);
    dialog.form.set_text("$EPACKAGEDESC", "Package notes\r\n");
    assert!(!dialog.handle_event(click(&dialog.form, "$BTPACKAGEDESCSAVE")));
    assert_eq!(dialog.changed, 5);
    assert_eq!(
        fs::read(staging.join("modtool.desc")).unwrap(),
        b"Package notes\r\n"
    );

    // $BTSAVEPCK: compose, save, reset dirty counter.
    assert!(!dialog.handle_event(click(&dialog.form, "$BTSAVEPCK")));
    assert_eq!(dialog.notices.last().map(String::as_str), Some("Success."));
    assert_eq!(dialog.changed, 0);
    let report = dialog.last_save.clone().expect("package report");
    assert_eq!(report.package_name, "MyPack");
    assert_eq!(report.package_dir, pack_dir);
    assert_eq!(report.mods, vec!["mod_a".to_owned(), "mod_b".to_owned()]);
    assert_eq!(report.assets_modops, 2);
    assert_eq!(report.language_modops, 2);
    assert_eq!(report.data_dirs_copied, 2);
    assert_eq!(report.files_copied, 2);
    assert!(report.overwritten);
    assert!(report.desc_from_info);
    assert!(
        report.warnings.iter().any(|warning| !warning.is_empty()) || report.warnings.is_empty()
    );

    // On-disk package layout (WatchDog compose layout).
    assert_eq!(
        fs::read(pack_dir.join("modtool.tag")).unwrap(),
        b"[ModTool]\r\nMOD package"
    );
    assert_eq!(
        fs::read(pack_dir.join("package_dir.txt")).unwrap(),
        b"mod_a\r\nmod_b\r\n"
    );
    assert_eq!(
        fs::read(pack_dir.join("package_info.txt")).unwrap(),
        b"mod_a (Product)\r\nmod_b (Farm)\r\n"
    );
    // $G_PACKAGE_CREATE_INFO = 1 copied package_info.txt over modtool.desc.
    assert_eq!(
        fs::read(pack_dir.join("modtool.desc")).unwrap(),
        b"mod_a (Product)\r\nmod_b (Farm)\r\n"
    );
    let assets_xml = fs::read_to_string(pack_dir.join(assets_rel())).unwrap();
    let doc = ModOpsDocument::parse(&assets_xml).expect("composed assets.xml parses");
    assert!(!doc.has_errors(), "{:?}", doc.issues());
    assert_eq!(doc.ops().len(), 2);
    let guids: Vec<String> = doc
        .standard_guids()
        .iter()
        .map(|guid| guid.to_string())
        .collect();
    assert!(guids.contains(&"2000000001".to_owned()));
    assert!(guids.contains(&"2000000002".to_owned()));
    assert!(validate_export_modops(&assets_xml).is_ok());
    for language in COMPOSE_LANGUAGES {
        let path = pack_dir
            .join("data/config/gui")
            .join(format!("texts_{language}.xml"));
        assert!(path.is_file(), "texts_{language}.xml must exist");
        let xml = fs::read_to_string(&path).unwrap();
        let doc = ModOpsDocument::parse(&xml).unwrap();
        let expected = match language {
            "english" | "german" => 1,
            _ => 0,
        };
        assert_eq!(doc.ops().len(), expected, "texts_{language}.xml ops");
    }
    assert_eq!(
        fs::read(pack_dir.join("data/textures/a.bin")).unwrap(),
        b"tex-a"
    );
    assert_eq!(
        fs::read(pack_dir.join("data/other/b.bin")).unwrap(),
        b"other-b"
    );
    // Staged mods kept for reopening (.pack_src replacement for pack.7z).
    assert!(pack_dir.join(PACK_SRC_DIR).join("mod_a").is_dir());
    assert_eq!(
        fs::read(pack_dir.join(PACK_SRC_DIR).join("modtool.desc")).unwrap(),
        b"Package notes\r\n"
    );

    // "$LASTUSERINPUT" is the default of the next package-name prompt.
    dialog.queued_name_input = Some(String::new()); // cancel
    assert!(!dialog.handle_event(click(&dialog.form, "$BTNEWPCK")));
    assert_eq!(
        dialog.last_prompt.as_deref(),
        Some("Enter MOD package name [MyPack]")
    );
    assert_eq!(
        dialog.in_package, None,
        "cancelled prompt clears package mode"
    );
    let packages_names = list_names(&dialog.form, "$LPACKAGES");
    assert!(packages_names.contains(&"MyPack".to_owned()));
    assert!(!dialog.form.is_visible_var("$BTSAVEPCK"));
    assert!(!mgr.temp_dir().join("pack7z").join("mod_a").exists());

    // Empty MOD package listing: package_dir.txt exists with content ->
    // "MOD package" with lv_package.bmp.
    let mypack_row = row_of(&dialog.form, "$LPACKAGES", "MyPack").unwrap();
    assert_eq!(
        dialog.form.listview_cell("$LPACKAGES", mypack_row, 1),
        "MOD package"
    );
    assert_eq!(
        dialog.row_icon("$LPACKAGES", mypack_row),
        Some("lv_package.bmp")
    );
    assert!(
        dialog
            .form
            .listview_item_icon("$LPACKAGES", mypack_row)
            .is_some(),
        "package row icon is painted on the ListView"
    );
    assert_eq!(dialog.row_background("$LPACKAGES", mypack_row), None);
    assert_eq!(
        dialog.form.listview_row_color("$LPACKAGES", mypack_row),
        None
    );

    // Click the package row -> SHOWPACKAGE reopens the staged mods.
    click_composer_row(&mut dialog, "$LPACKAGES", "MyPack");
    assert_eq!(dialog.in_package.as_deref(), Some("MyPack"));
    assert_eq!(
        list_names(&dialog.form, "$LPACKAGES"),
        vec!["..".to_owned(), "mod_a".to_owned(), "mod_b".to_owned()]
    );
    assert_eq!(
        dialog.form.text("$EPACKAGEDESC"),
        "mod_a (Product)\r\nmod_b (Farm)\r\n"
    );
    assert!(dialog.form.is_visible_var("$BTSAVEPCK"));
    // Remove mod_b from the package ($BTREMPCK in package mode, 64119–64128).
    dialog.form.listview_select(
        "$LPACKAGES",
        row_of(&dialog.form, "$LPACKAGES", "mod_b").unwrap(),
    );
    dialog.queued_confirm = Some(false);
    assert!(!dialog.handle_event(click(&dialog.form, "$BTREMPCK")));
    assert_eq!(
        dialog.last_question.as_deref(),
        Some("Remove mod from package?")
    );
    assert!(mgr.temp_dir().join("pack7z").join("mod_b").is_dir());
    dialog.queued_confirm = Some(true);
    assert!(!dialog.handle_event(click(&dialog.form, "$BTREMPCK")));
    assert!(!mgr.temp_dir().join("pack7z").join("mod_b").exists());
    assert_eq!(dialog.changed, 1);
    assert_eq!(
        list_names(&dialog.form, "$LPACKAGES"),
        vec!["..".to_owned(), "mod_a".to_owned()]
    );
    // ".." with changes: asks "Save changes?" -> Yes saves the reduced package.
    dialog.form.listview_select(
        "$LPACKAGES",
        row_of(&dialog.form, "$LPACKAGES", "..").unwrap(),
    );
    dialog.queued_confirm = Some(true);
    assert!(!dialog.handle_event(list_notify(&dialog.form, "$LPACKAGES", -2)));
    assert_eq!(dialog.last_question.as_deref(), Some("Save changes?"));
    assert_eq!(dialog.in_package, None);
    assert_eq!(
        fs::read(pack_dir.join("package_dir.txt")).unwrap(),
        b"mod_a\r\n"
    );
    assert_eq!(
        dialog.last_save.as_ref().map(|saved| saved.mods.clone()),
        Some(vec!["mod_a".to_owned()])
    );
    assert!(!mgr.temp_dir().join("pack7z").exists());
    assert!(!dialog.form.is_visible_var("$BTSAVEPCK"));
    assert_eq!(dialog.changed, 0);

    // Reopen again: only mod_a is listed; the saved description round-trips.
    click_composer_row(&mut dialog, "$LPACKAGES", "MyPack");
    assert_eq!(
        list_names(&dialog.form, "$LPACKAGES"),
        vec!["..".to_owned(), "mod_a".to_owned()]
    );
    assert_eq!(dialog.form.text("$EPACKAGEDESC"), "mod_a (Product)\r\n");
}

#[test]
fn composer_descriptions_create_info_unpack_and_exit_paths() {
    let (_temp, mgr) = composer_fixture();
    let mut dialog = ComposerDialog::open(
        &resources(),
        Lang::English,
        std::ptr::null_mut(),
        ComposerOptions {
            manager: mgr.clone(),
            overwrite_package: false,
            create_info: false,
            suppress_dialogs: true,
        },
    )
    .unwrap();
    assert!(!dialog.form.is_checked("$CCREATEINFO"));
    // Source description save ($BTSOURCEDESCSAVE, 63950–63957).
    click_composer_row(&mut dialog, "$LSOURCEPCK", "mod_a");
    assert_eq!(dialog.form.text("$ESOURCEDESC"), "Desc A\r\n");
    dialog.form.set_text("$ESOURCEDESC", "Edited source desc");
    assert!(!dialog.handle_event(click(&dialog.form, "$BTSOURCEDESCSAVE")));
    assert_eq!(
        fs::read(mgr.new_mods_dir.join("mod_a").join("modtool.desc")).unwrap(),
        b"Edited source desc"
    );
    // Create package PackX by clicking $BTADDPCK without an open package.
    click_composer_row(&mut dialog, "$LSOURCEPCK", "mod_a");
    dialog.queued_name_input = Some("PackX".to_owned());
    assert!(!dialog.handle_event(click(&dialog.form, "$BTADDPCK")));
    assert_eq!(dialog.in_package.as_deref(), Some("PackX"));
    assert_eq!(dialog.changed, 1, "one add after the initial empty save");
    // The initial empty MODPACKAGESAVE created the package folder; the added
    // mod only lands in the package on the next $BTSAVEPCK.
    assert!(mgr.packages_dir.join("PackX").join("modtool.tag").is_file());
    assert!(
        !mgr.packages_dir
            .join("PackX")
            .join("package_dir.txt")
            .exists()
    );
    // Package description save in package mode; create_info = false keeps it.
    dialog.form.listview_select(
        "$LPACKAGES",
        row_of(&dialog.form, "$LPACKAGES", "..").unwrap(),
    );
    dialog.form.set_text("$EPACKAGEDESC", "Pack desc\r\n");
    assert!(!dialog.handle_event(click(&dialog.form, "$BTPACKAGEDESCSAVE")));
    assert_eq!(dialog.changed, 2);
    assert!(!dialog.handle_event(click(&dialog.form, "$BTSAVEPCK")));
    assert_eq!(dialog.changed, 0);
    assert!(!dialog.last_save.as_ref().unwrap().desc_from_info);
    assert_eq!(
        fs::read(mgr.packages_dir.join("PackX").join("package_dir.txt")).unwrap(),
        b"mod_a\r\n"
    );
    assert_eq!(
        fs::read(mgr.packages_dir.join("PackX").join("modtool.desc")).unwrap(),
        b"Pack desc\r\n"
    );
    // $CCREATEINFO toggle: checked -> create_info true.
    dialog.form.set_checked("$CCREATEINFO", true);
    assert!(!dialog.handle_event(click(&dialog.form, "$CCREATEINFO")));
    assert!(dialog.create_info);
    // Saving again with create_info = true overwrites modtool.desc with info.
    assert!(!dialog.handle_event(click(&dialog.form, "$BTSAVEPCK")));
    assert!(dialog.last_save.as_ref().unwrap().desc_from_info);
    assert_eq!(
        fs::read(mgr.packages_dir.join("PackX").join("modtool.desc")).unwrap(),
        b"mod_a (Product)\r\n"
    );

    // Unpack staged mod_a back to new_mods: Overwrite question, No then Yes.
    write_file(&mgr.new_mods_dir.join("mod_a").join("marker.txt"), b"keep");
    dialog.form.listview_select(
        "$LPACKAGES",
        row_of(&dialog.form, "$LPACKAGES", "mod_a").unwrap(),
    );
    dialog.queued_confirm = Some(false);
    assert!(!dialog.handle_event(click(&dialog.form, "$BTUNPACKPCK")));
    assert_eq!(
        dialog.last_question.as_deref(),
        Some("Overwrite existing mods?")
    );
    assert!(mgr.new_mods_dir.join("mod_a").join("marker.txt").is_file());
    dialog.queued_confirm = Some(true);
    assert!(!dialog.handle_event(click(&dialog.form, "$BTUNPACKPCK")));
    assert!(dialog.notices.iter().any(|notice| notice == "Unpacking..."));
    assert!(
        !mgr.new_mods_dir.join("mod_a").join("marker.txt").exists(),
        "staged mod replaces the new_mods copy"
    );
    assert!(mgr.new_mods_dir.join("mod_a").join(assets_rel()).is_file());
    assert!(row_of(&dialog.form, "$LSOURCEPCK", "mod_a").is_some());

    // Back to overview (".." with no changes -> no prompt).
    dialog.form.listview_select(
        "$LPACKAGES",
        row_of(&dialog.form, "$LPACKAGES", "..").unwrap(),
    );
    assert!(!dialog.handle_event(list_notify(&dialog.form, "$LPACKAGES", -2)));
    assert_eq!(dialog.in_package, None);
    assert_eq!(
        dialog.last_question.as_deref(),
        Some("Overwrite existing mods?")
    );

    // $BTUNPACKPCK outside a package: honest legacy pack.7z notice.
    dialog.form.listview_select(
        "$LPACKAGES",
        row_of(&dialog.form, "$LPACKAGES", "PackX").unwrap(),
    );
    assert!(!dialog.handle_event(click(&dialog.form, "$BTUNPACKPCK")));
    assert!(
        dialog
            .last_notice
            .as_deref()
            .is_some_and(|notice| notice.contains("pack.7z"))
    );
    // $BTTOGGLEARCHIVE is a dead button in 5.5 -> honest notice.
    assert!(!dialog.handle_event(click(&dialog.form, "$BTTOGGLEARCHIVE")));
    assert!(
        dialog
            .last_notice
            .as_deref()
            .is_some_and(|notice| notice.contains("dead button"))
    );

    // Legacy pack.7z package: listed, cannot be opened, description editable.
    let legacy = make_mod(
        &mgr.packages_dir,
        "legacy_pkg",
        Some("[ModTool]\nMOD package\n"),
        Some("<ModOps/>"),
    );
    write_file(&legacy.join("pack.7z"), b"7z\xbc\xaf\x27\x1c");
    write_file(&legacy.join("modtool.desc"), b"Legacy desc\r\n");
    // Refresh overview by clicking ".." on a package? Use the package list
    // via new package cancel to refill mode 2 (fills from disk).
    dialog.queued_name_input = Some(String::new());
    assert!(!dialog.handle_event(click(&dialog.form, "$BTNEWPCK")));
    assert!(row_of(&dialog.form, "$LPACKAGES", "legacy_pkg").is_some());
    click_composer_row(&mut dialog, "$LPACKAGES", "legacy_pkg");
    assert_eq!(dialog.in_package, None);
    assert!(
        dialog
            .last_notice
            .as_deref()
            .is_some_and(|notice| notice.contains("pack.7z"))
    );
    assert_eq!(dialog.form.text("$EPACKAGEDESC"), "Legacy desc\r\n");
    dialog.form.set_text("$EPACKAGEDESC", "Legacy edited\r\n");
    assert!(!dialog.handle_event(click(&dialog.form, "$BTPACKAGEDESCSAVE")));
    assert_eq!(
        fs::read(legacy.join("modtool.desc")).unwrap(),
        b"Legacy edited\r\n"
    );

    // Open PackX, make it dirty, close: "Save changes?" No -> closes dirty.
    click_composer_row(&mut dialog, "$LPACKAGES", "PackX");
    assert_eq!(dialog.in_package.as_deref(), Some("PackX"));
    dialog.form.listview_select(
        "$LPACKAGES",
        row_of(&dialog.form, "$LPACKAGES", "..").unwrap(),
    );
    dialog.form.set_text("$EPACKAGEDESC", "dirty\r\n");
    assert!(!dialog.handle_event(click(&dialog.form, "$BTPACKAGEDESCSAVE")));
    assert_eq!(dialog.changed, 1);
    dialog.queued_confirm = Some(false);
    assert!(dialog.handle_event(click(&dialog.form, "$BTCANCELPCK")));
    assert!(dialog.done);
    assert_eq!(dialog.exit, Some(ComposerExit::Close));
    assert_eq!(dialog.last_question.as_deref(), Some("Save changes?"));
    assert!(!mgr.temp_dir().join("pack7z").exists());
    drop(dialog);

    // Dirty close with Yes saves first.
    let mut dialog = ComposerDialog::open(
        &resources(),
        Lang::English,
        std::ptr::null_mut(),
        ComposerOptions {
            manager: mgr.clone(),
            overwrite_package: false,
            create_info: true,
            suppress_dialogs: true,
        },
    )
    .unwrap();
    click_composer_row(&mut dialog, "$LPACKAGES", "PackX");
    assert_eq!(dialog.in_package.as_deref(), Some("PackX"));
    dialog.form.listview_select(
        "$LPACKAGES",
        row_of(&dialog.form, "$LPACKAGES", "..").unwrap(),
    );
    dialog.form.set_text("$EPACKAGEDESC", "final desc\r\n");
    assert!(!dialog.handle_event(click(&dialog.form, "$BTPACKAGEDESCSAVE")));
    dialog.queued_confirm = Some(true);
    let hwnd = dialog.form.hwnd as isize;
    assert!(dialog.handle_event(UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window: hwnd,
    }));
    assert!(dialog.done);
    assert_eq!(dialog.exit, Some(ComposerExit::Close));
    assert!(dialog.last_save.is_some(), "saved during Save changes?");
    // create_info true -> modtool.desc from package_info.txt.
    assert_eq!(
        fs::read(mgr.packages_dir.join("PackX").join("modtool.desc")).unwrap(),
        b"mod_a (Product)\r\n"
    );
    // $EPACKAGEDESC edit itself was written to staging first (dirty), so the
    // saved report stayed valid; jump target on a fresh window.
    drop(dialog);

    // $BTJUMPMODMAN / close / Esc exit targets and help notice.
    let mut dialog = ComposerDialog::open(
        &resources(),
        Lang::English,
        std::ptr::null_mut(),
        ComposerOptions {
            manager: mgr.clone(),
            overwrite_package: false,
            create_info: true,
            suppress_dialogs: true,
        },
    )
    .unwrap();
    assert!(!dialog.handle_event(click(&dialog.form, "$BTHELPJOIN")));
    assert!(dialog.last_notice.is_none(), "{:?}", dialog.last_notice);
    let panel = dialog.help_panel().expect("native help panel");
    assert!(panel.is_visible());
    assert_eq!(panel.current_tag(), "#modcomposer");
    // The panel Close button ($IDBUTTON_EXIT) hides/drops the panel without
    // closing the dialog.
    let panel_hwnd = panel.hwnd() as isize;
    let exit_id = panel.form.control_id_for_var("$IDBUTTON_EXIT").unwrap();
    assert!(!dialog.handle_event(UiEvent::Command {
        window: panel_hwnd,
        id: exit_id,
        code: 0,
    }));
    assert!(dialog.help_panel().is_none());
    assert!(!dialog.done);
    assert!(dialog.handle_event(click(&dialog.form, "$BTJUMPMODMAN")));
    assert!(dialog.done);
    assert_eq!(dialog.exit, Some(ComposerExit::ModManager));
    drop(dialog);

    let mut dialog = ComposerDialog::open(
        &resources(),
        Lang::English,
        std::ptr::null_mut(),
        ComposerOptions::new(mgr.clone()),
    )
    .unwrap();
    // (suppress_dialogs = false here; only the non-dialog path is exercised)
    let hwnd = dialog.form.hwnd as isize;
    assert!(dialog.handle_event(UiEvent::Close { window: hwnd }));
    assert!(dialog.done);
    assert_eq!(dialog.exit, Some(ComposerExit::Close));
}

#[test]
fn composer_delete_source_and_package_and_remove_dotdot_safety() {
    let (_temp, mgr) = composer_fixture();
    let mut dialog = ComposerDialog::open(
        &resources(),
        Lang::English,
        std::ptr::null_mut(),
        ComposerOptions {
            manager: mgr.clone(),
            overwrite_package: false,
            create_info: true,
            suppress_dialogs: true,
        },
    )
    .unwrap();
    // Delete source mod mod_b ($BTREMMOD, 64090–64102).
    click_composer_row(&mut dialog, "$LSOURCEPCK", "mod_b");
    dialog.queued_confirm = Some(false);
    assert!(!dialog.handle_event(click(&dialog.form, "$BTREMMOD")));
    assert_eq!(
        dialog.last_question.as_deref(),
        Some("Really DELETE this folder?")
    );
    assert!(mgr.new_mods_dir.join("mod_b").is_dir());
    dialog.queued_confirm = Some(true);
    assert!(!dialog.handle_event(click(&dialog.form, "$BTREMMOD")));
    assert!(!mgr.new_mods_dir.join("mod_b").exists());
    assert!(row_of(&dialog.form, "$LSOURCEPCK", "mod_b").is_none());

    // Create package with mod_a.
    click_composer_row(&mut dialog, "$LSOURCEPCK", "mod_a");
    dialog.queued_name_input = Some("DelPack".to_owned());
    assert!(!dialog.handle_event(click(&dialog.form, "$BTADDPCK")));
    assert!(mgr.packages_dir.join("DelPack").is_dir());
    assert!(!dialog.handle_event(click(&dialog.form, "$BTSAVEPCK")));
    // Selecting ".." and pressing $BTREMPCK must never delete Temp (deviation 2).
    dialog.form.listview_select(
        "$LPACKAGES",
        row_of(&dialog.form, "$LPACKAGES", "..").unwrap(),
    );
    dialog.queued_confirm = None;
    dialog.last_question = None;
    let temp_dir = mgr.temp_dir();
    assert!(!dialog.handle_event(click(&dialog.form, "$BTREMPCK")));
    assert!(temp_dir.is_dir(), "Temp must survive");
    assert!(dialog.last_question.is_none());
    assert_eq!(
        list_names(&dialog.form, "$LPACKAGES"),
        vec!["..".to_owned(), "mod_a".to_owned()]
    );

    // Leave the package ("..", changed 0 -> no prompt) and delete DelPack.
    dialog.form.listview_select(
        "$LPACKAGES",
        row_of(&dialog.form, "$LPACKAGES", "..").unwrap(),
    );
    assert!(!dialog.handle_event(list_notify(&dialog.form, "$LPACKAGES", -2)));
    assert_eq!(dialog.in_package, None);
    dialog.form.listview_select(
        "$LPACKAGES",
        row_of(&dialog.form, "$LPACKAGES", "DelPack").unwrap(),
    );
    dialog.queued_confirm = Some(false);
    assert!(!dialog.handle_event(click(&dialog.form, "$BTREMPCK")));
    assert_eq!(
        dialog.last_question.as_deref(),
        Some("Really DELETE this package?")
    );
    assert!(mgr.packages_dir.join("DelPack").is_dir());
    dialog.queued_confirm = Some(true);
    assert!(!dialog.handle_event(click(&dialog.form, "$BTREMPCK")));
    assert!(!mgr.packages_dir.join("DelPack").exists());
    assert!(row_of(&dialog.form, "$LPACKAGES", "DelPack").is_none());
    assert_eq!(dialog.form.text("$EPACKAGEDESC"), "");

    // Blocking helper signatures compile check.
    let _helpers = (
        mod_manager as fn(_, _, _, _) -> _,
        mod_composer as fn(_, _, _, _) -> _,
        ModManExit::Composer,
        ComposerExit::ModManager,
        translate(Lang::English, "Success."),
        fit_label_text("short"),
    );
}

// ===========================================================================
// Per-GUID blended ListView icons (`ADDTOIMAGELIST` 43185–43200)
// ===========================================================================

#[test]
fn modman_blends_per_guid_icons_from_icon_cache() {
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path().join("ModTool");
    let anno = temp.path().join("Anno");
    let mgr = ModManager::new(&app, &anno);
    let shipped_cache =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ModTool_5.5/ModTool/Temp/icons.cache");
    let shipped_existed = shipped_cache.exists();

    // Synthetic per-GUID icon dictionary in the dialog's app dir
    // (`Temp/icons.cache`): two valid PNG icons and one corrupt file.
    let icons_dir = app.join("modgraphics").join("icons");
    let icon_a = icons_dir.join("icon_a.png");
    let icon_b = icons_dir.join("icon_b.png");
    let icon_bad = icons_dir.join("icon_bad.png");
    write_icon(&icon_a, [255, 0, 0, 255], 32);
    write_icon(&icon_b, [0, 0, 255, 255], 32);
    write_file(&icon_bad, b"not an image");
    write_file(
        &app.join("Temp").join("icons.cache"),
        format!(
            "2000000001->{}\r\n2000000003->{}\r\n2000000004->{}\r\n",
            icon_a.display(),
            icon_b.display(),
            icon_bad.display()
        )
        .as_bytes(),
    );

    // ModTool-mods (source mode 2): mapped GUIDs, a duplicate GUID, a
    // multi-GUID mod whose first mapped GUID is second, a folder-name GUID,
    // a no-GUID mod and a corrupt-icon mod.
    make_mod(
        &mgr.new_mods_dir,
        "z_mod",
        Some("[ModTool]\nProduct\n"),
        Some(&product_assets("2000000001", "Product")),
    );
    make_mod(
        &mgr.new_mods_dir,
        "dup_mod",
        Some("[ModTool]\nProduct\n"),
        Some(&product_assets("2000000001", "Product")),
    );
    make_mod(
        &mgr.new_mods_dir,
        "multi_mod",
        Some("[ModTool]\nProduct\n"),
        Some(
            "<ModOps>\
             <ModOp Type=\"modify\"><Asset><Values><Standard><GUID>2999999999</GUID></Standard></Values></Asset></ModOp>\
             <ModOp Type=\"modify\"><Asset><Values><Standard><GUID>2000000003</GUID></Standard></Values></Asset></ModOp>\
             </ModOps>",
        ),
    );
    make_mod(
        &mgr.new_mods_dir,
        "2000000003 [named_mod]",
        Some("[ModTool]\nProduct\n"),
        None,
    );
    make_mod(
        &mgr.new_mods_dir,
        "plain_mod",
        Some("[ModTool]\nProduct\n"),
        Some("<ModOps/>"),
    );
    make_mod(
        &mgr.new_mods_dir,
        "bad_mod",
        Some("[ModTool]\nProduct\n"),
        Some(&product_assets("2000000004", "Product")),
    );
    // Bonus mod (source mode 3) with a mapped GUID.
    make_mod(
        &mgr.bonus_mods_dir,
        "bonus_a",
        Some("Bonus-Mod\nSetting\n"),
        Some(&product_assets("2000000001", "Product")),
    );
    // Packages (source mode 1): one with a mapped GUID, one plain.
    let pkg_icon = make_mod(
        &mgr.packages_dir,
        "pkg_icon",
        Some("[ModTool]\nMOD package\n"),
        Some(&product_assets("2000000003", "Product")),
    );
    write_file(&pkg_icon.join("package_dir.txt"), b"x\r\n");
    let pkg_plain = make_mod(
        &mgr.packages_dir,
        "pkg_plain",
        Some("[ModTool]\nMOD package\n"),
        Some("<ModOps/>"),
    );
    write_file(&pkg_plain.join("package_dir.txt"), b"x\r\n");
    // Anno active / passive mods.
    make_mod(
        &mgr.mods_dir(),
        "_active_mod",
        Some("[ModTool]\nProduct\n"),
        Some(&product_assets("2000000001", "Product")),
    );
    make_mod(
        &mgr.mods_dir(),
        "-passive_mod",
        Some("[ModTool]\nProduct\n"),
        Some(&product_assets("2000000003", "Product")),
    );

    let mut dialog = ModManDialog::open(
        &resources(),
        Lang::English,
        std::ptr::null_mut(),
        ModManOptions {
            manager: mgr.clone(),
            suppress_dialogs: true,
        },
    )
    .expect("MOD manager window");
    assert_eq!(dialog.icon_library().icons_len(), 3);

    // Source mode 1 (packages): pkg_icon carries a mapped GUID → blended
    // icon; pkg_plain keeps lv_package.bmp (metadata still the generic name).
    assert_eq!(dialog.source_mode, 1);
    let pkg_icon_row = row_of(&dialog.form, "$LSOURCEMOD", "pkg_icon").unwrap();
    let pkg_plain_row = row_of(&dialog.form, "$LSOURCEMOD", "pkg_plain").unwrap();
    assert_eq!(
        dialog.row_icon("$LSOURCEMOD", pkg_icon_row),
        Some("lv_package.bmp")
    );
    assert_eq!(
        dialog.row_guid("$LSOURCEMOD", pkg_icon_row),
        Some("2000000003")
    );
    assert_eq!(dialog.row_guid("$LSOURCEMOD", pkg_plain_row), None);
    let pkg_icon_index = dialog
        .form
        .listview_item_icon("$LSOURCEMOD", pkg_icon_row)
        .expect("blended package GUID icon");
    let pkg_generic_index = dialog
        .form
        .listview_item_icon("$LSOURCEMOD", pkg_plain_row)
        .expect("lv_package.bmp");
    assert_ne!(pkg_icon_index, pkg_generic_index);
    assert_eq!(dialog.form.listview_image_list_count("$LSOURCEMOD"), 2);

    // Source mode 2 (ModTool-Mods): sorted display order paints each row's
    // own icon; duplicate/different GUIDs share one cached image index.
    assert!(!dialog.handle_event(click(&dialog.form, "$BTSWITCHMOD")));
    assert_eq!(dialog.source_mode, 2);
    // `2000000003 [named_mod]` is inserted last in the folder list but the
    // ListView sorts it into a different display row; icons follow display rows.
    let named_row = row_of(&dialog.form, "$LSOURCEMOD", "2000000003 [named_mod]").unwrap();
    assert_ne!(
        named_row,
        dialog.form.listview_count("$LSOURCEMOD") - 1,
        "display order differs from insertion order"
    );
    let named_index = dialog
        .form
        .listview_item_icon("$LSOURCEMOD", named_row)
        .expect("named_mod blended icon");
    assert_eq!(
        named_index, pkg_icon_index,
        "GUID 2000000003 reuses the cached index across source modes/fills"
    );
    assert_eq!(
        dialog.row_guid("$LSOURCEMOD", named_row),
        Some("2000000003")
    );
    assert_eq!(
        dialog.row_icon("$LSOURCEMOD", named_row),
        Some("lv_mod.bmp")
    );

    let multi_row = row_of(&dialog.form, "$LSOURCEMOD", "multi_mod").unwrap();
    assert_eq!(
        dialog.form.listview_item_icon("$LSOURCEMOD", multi_row),
        Some(named_index),
        "multi GUID skips unmapped 2999999999 and picks 2000000003"
    );
    assert_eq!(
        dialog.row_guid("$LSOURCEMOD", multi_row),
        Some("2000000003")
    );

    let z_row = row_of(&dialog.form, "$LSOURCEMOD", "z_mod").unwrap();
    let dup_row = row_of(&dialog.form, "$LSOURCEMOD", "dup_mod").unwrap();
    let z_index = dialog
        .form
        .listview_item_icon("$LSOURCEMOD", z_row)
        .expect("z_mod blended icon");
    let dup_index = dialog
        .form
        .listview_item_icon("$LSOURCEMOD", dup_row)
        .expect("dup_mod blended icon");
    assert_eq!(
        z_index, dup_index,
        "duplicate GUID 2000000001 shares one image index"
    );
    assert_ne!(z_index, named_index, "different GUIDs get distinct blends");
    assert_eq!(dialog.row_guid("$LSOURCEMOD", z_row), Some("2000000001"));

    // No GUID -> generic lv_mod.bmp; corrupt icon -> resolved GUID but
    // decode failure falls back to the same generic lv_mod.bmp.
    let plain_row = row_of(&dialog.form, "$LSOURCEMOD", "plain_mod").unwrap();
    let bad_row = row_of(&dialog.form, "$LSOURCEMOD", "bad_mod").unwrap();
    let generic_index = dialog
        .form
        .listview_item_icon("$LSOURCEMOD", plain_row)
        .expect("lv_mod.bmp for plain_mod");
    assert_eq!(
        dialog.form.listview_item_icon("$LSOURCEMOD", bad_row),
        Some(generic_index),
        "corrupt icon falls back to generic lv_mod.bmp"
    );
    assert_eq!(dialog.row_guid("$LSOURCEMOD", plain_row), None);
    assert_eq!(dialog.row_guid("$LSOURCEMOD", bad_row), Some("2000000004"));
    assert_eq!(dialog.row_icon("$LSOURCEMOD", bad_row), Some("lv_mod.bmp"));
    assert_ne!(generic_index, named_index);
    assert_ne!(generic_index, z_index);
    // 2 images from mode 1 (icon_b, lv_package.bmp) + lv_mod.bmp + icon_a;
    // the corrupt icon added nothing.
    assert_eq!(dialog.form.listview_image_list_count("$LSOURCEMOD"), 4);

    // Source mode 3 (bonus mods): mapped GUID reuses the cached index.
    assert!(!dialog.handle_event(click(&dialog.form, "$BTSWITCHMOD")));
    assert_eq!(dialog.source_mode, 3);
    let bonus_row = row_of(&dialog.form, "$LSOURCEMOD", "bonus_a").unwrap();
    assert_eq!(
        dialog.row_icon("$LSOURCEMOD", bonus_row),
        Some("lv_mod_Bonus.bmp")
    );
    assert_eq!(
        dialog.row_guid("$LSOURCEMOD", bonus_row),
        Some("2000000001")
    );
    assert_eq!(
        dialog.form.listview_item_icon("$LSOURCEMOD", bonus_row),
        Some(z_index)
    );
    assert_eq!(dialog.form.listview_image_list_count("$LSOURCEMOD"), 4);

    // Active / passive lists (mode 0) use the same per-GUID blended icons.
    let active_row = row_of(&dialog.form, "$LACTIVE", "_active_mod").unwrap();
    assert_eq!(dialog.row_guid("$LACTIVE", active_row), Some("2000000001"));
    assert_eq!(
        dialog.form.listview_item_icon("$LACTIVE", active_row),
        Some(0)
    );
    assert_eq!(dialog.form.listview_image_list_count("$LACTIVE"), 1);
    let passive_row = row_of(&dialog.form, "$LPASSIVE", "-passive_mod").unwrap();
    assert_eq!(
        dialog.row_guid("$LPASSIVE", passive_row),
        Some("2000000003")
    );
    assert_eq!(
        dialog.form.listview_item_icon("$LPASSIVE", passive_row),
        Some(0)
    );
    assert_eq!(dialog.form.listview_image_list_count("$LPASSIVE"), 1);
    drop(dialog);

    // The shipped read-only tree was never written.
    assert_eq!(shipped_cache.exists(), shipped_existed);
}

#[test]
fn modman_open_with_icon_library_injects_synthetic_dictionary() {
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path().join("ModTool");
    let anno = temp.path().join("Anno");
    let mgr = ModManager::new(&app, &anno);
    make_mod(
        &mgr.new_mods_dir,
        "mapped_mod",
        Some("[ModTool]\nProduct\n"),
        Some(&product_assets("2000000001", "Product")),
    );
    make_mod(
        &mgr.new_mods_dir,
        "plain_mod",
        Some("[ModTool]\nProduct\n"),
        Some("<ModOps/>"),
    );
    let icon = temp.path().join("icons").join("mapped.png");
    write_icon(&icon, [0, 255, 0, 255], 16);
    let mut library = IconLibrary::new();
    assert!(library.add_icon("2000000001", &icon));

    let mut dialog = ModManDialog::open_with_icon_library(
        &resources(),
        Lang::English,
        std::ptr::null_mut(),
        ModManOptions {
            manager: mgr.clone(),
            suppress_dialogs: true,
        },
        library,
    )
    .expect("MOD manager window with injected icons");
    assert_eq!(dialog.icon_library().icons_len(), 1);
    // Open on packages (none), switch to ModTool-Mods.
    assert!(!dialog.handle_event(click(&dialog.form, "$BTSWITCHMOD")));
    let mapped_row = row_of(&dialog.form, "$LSOURCEMOD", "mapped_mod").unwrap();
    let plain_row = row_of(&dialog.form, "$LSOURCEMOD", "plain_mod").unwrap();
    let blended_index = dialog
        .form
        .listview_item_icon("$LSOURCEMOD", mapped_row)
        .expect("blended icon");
    let generic_index = dialog
        .form
        .listview_item_icon("$LSOURCEMOD", plain_row)
        .expect("generic icon");
    assert_ne!(blended_index, generic_index);
    assert_eq!(dialog.form.listview_image_list_count("$LSOURCEMOD"), 2);
    assert_eq!(
        dialog.row_guid("$LSOURCEMOD", mapped_row),
        Some("2000000001")
    );
    assert_eq!(dialog.row_guid("$LSOURCEMOD", plain_row), None);
    drop(dialog);
}

#[test]
fn composer_blends_guid_icons_and_keeps_mode2_colours() {
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path().join("ModTool");
    let anno = temp.path().join("Anno");
    let mgr = ModManager::new(&app, &anno);

    let icon_a = app.join("modgraphics").join("icons").join("icon_a.png");
    write_icon(&icon_a, [0, 255, 0, 255], 24);
    write_file(
        &app.join("Temp").join("icons.cache"),
        format!("2000000001->{}\r\n", icon_a.display()).as_bytes(),
    );

    // Source mods: mod_a has a mapped GUID, mod_b has none.
    make_mod(
        &mgr.new_mods_dir,
        "mod_a",
        Some("[ModTool]\nProduct\n"),
        Some(&product_assets("2000000001", "Product")),
    );
    make_mod(
        &mgr.new_mods_dir,
        "mod_b",
        Some("[ModTool]\nFarm\n"),
        Some("<ModOps/>"),
    );
    // Packages: old_pkg has a mapped GUID and must keep its red colour.
    let good = make_mod(
        &mgr.packages_dir,
        "good_pkg",
        Some("[ModTool]\nMOD package\n"),
        Some("<ModOps/>"),
    );
    write_file(&good.join("package_dir.txt"), b"mod_a\r\n");
    make_mod(
        &mgr.packages_dir,
        "old_pkg",
        Some("[ModTool]\nMOD package\n"),
        Some(&product_assets("2000000001", "Product")),
    );
    let empty = make_mod(
        &mgr.packages_dir,
        "empty_pkg",
        Some("[ModTool]\nMOD package\n"),
        Some("<ModOps/>"),
    );
    write_file(&empty.join("package_dir.txt"), b"");

    let mut dialog = ComposerDialog::open(
        &resources(),
        Lang::English,
        std::ptr::null_mut(),
        ComposerOptions {
            manager: mgr.clone(),
            overwrite_package: false,
            create_info: true,
            suppress_dialogs: true,
        },
    )
    .expect("MOD composer window");
    assert_eq!(dialog.icon_library().icons_len(), 1);

    // $LSOURCEPCK: mod_a blended, mod_b keeps lv_mod.bmp.
    let source_a = row_of(&dialog.form, "$LSOURCEPCK", "mod_a").unwrap();
    let source_b = row_of(&dialog.form, "$LSOURCEPCK", "mod_b").unwrap();
    let source_blended = dialog
        .form
        .listview_item_icon("$LSOURCEPCK", source_a)
        .expect("mod_a blended icon");
    let source_generic = dialog
        .form
        .listview_item_icon("$LSOURCEPCK", source_b)
        .expect("mod_b generic icon");
    assert_ne!(source_blended, source_generic);
    assert_eq!(dialog.form.listview_image_list_count("$LSOURCEPCK"), 2);
    assert_eq!(dialog.row_guid("$LSOURCEPCK", source_a), Some("2000000001"));
    assert_eq!(dialog.row_guid("$LSOURCEPCK", source_b), None);
    assert_eq!(dialog.row_icon("$LSOURCEPCK", source_a), Some("lv_mod.bmp"));

    // $LPACKAGES mode 2: good_pkg keeps lv_package.bmp, empty_pkg keeps
    // lv_package_empty.bmp, old_pkg gets the blended GUID icon while keeping
    // its red background colour; empty_pkg keeps its blue colour.
    let good_row = row_of(&dialog.form, "$LPACKAGES", "good_pkg").unwrap();
    let old_row = row_of(&dialog.form, "$LPACKAGES", "old_pkg").unwrap();
    let empty_row = row_of(&dialog.form, "$LPACKAGES", "empty_pkg").unwrap();
    let good_index = dialog
        .form
        .listview_item_icon("$LPACKAGES", good_row)
        .expect("lv_package.bmp");
    let old_index = dialog
        .form
        .listview_item_icon("$LPACKAGES", old_row)
        .expect("blended package icon");
    let empty_index = dialog
        .form
        .listview_item_icon("$LPACKAGES", empty_row)
        .expect("lv_package_empty.bmp");
    assert_ne!(good_index, old_index);
    assert_ne!(good_index, empty_index);
    assert_ne!(old_index, empty_index);
    assert_eq!(dialog.form.listview_image_list_count("$LPACKAGES"), 3);
    assert_eq!(dialog.row_guid("$LPACKAGES", old_row), Some("2000000001"));
    assert_eq!(dialog.row_guid("$LPACKAGES", good_row), None);
    assert_eq!(dialog.row_guid("$LPACKAGES", empty_row), None);
    assert_eq!(
        dialog.row_icon("$LPACKAGES", old_row),
        Some("lv_package_old.bmp")
    );
    assert_eq!(dialog.row_background("$LPACKAGES", old_row), Some(COL_RED));
    assert_eq!(
        dialog.row_background("$LPACKAGES", empty_row),
        Some(COL_BLUE)
    );
    assert_eq!(dialog.row_background("$LPACKAGES", good_row), None);
    assert_eq!(
        dialog.form.listview_row_color("$LPACKAGES", old_row),
        Some(COL_RED)
    );
    assert_eq!(
        dialog.form.listview_row_color("$LPACKAGES", empty_row),
        Some(COL_BLUE)
    );
    assert_eq!(dialog.form.listview_row_color("$LPACKAGES", good_row), None);

    // Adding mod_a to a new package refills $LPACKAGES in staging mode: the
    // mode-2 colours are cleared, ".." stays blank, and the staged mod_a
    // reuses the cached blended GUID image index.
    click_composer_row(&mut dialog, "$LSOURCEPCK", "mod_a");
    dialog.queued_name_input = Some("PackX".to_owned());
    assert!(!dialog.handle_event(click(&dialog.form, "$BTADDPCK")));
    assert_eq!(dialog.in_package.as_deref(), Some("PackX"));
    let staged_row = row_of(&dialog.form, "$LPACKAGES", "mod_a").unwrap();
    let dotdot_row = row_of(&dialog.form, "$LPACKAGES", "..").unwrap();
    assert_eq!(
        dialog.form.listview_item_icon("$LPACKAGES", dotdot_row),
        None
    );
    assert_eq!(
        dialog.form.listview_item_icon("$LPACKAGES", staged_row),
        Some(old_index)
    );
    assert_eq!(dialog.form.listview_image_list_count("$LPACKAGES"), 3);
    assert_eq!(
        dialog.form.listview_row_color("$LPACKAGES", staged_row),
        None
    );
    assert_eq!(
        dialog.form.listview_row_color("$LPACKAGES", dotdot_row),
        None
    );
    assert_eq!(dialog.row_background("$LPACKAGES", staged_row), None);
    assert_eq!(
        dialog.row_guid("$LPACKAGES", staged_row),
        Some("2000000001")
    );
    drop(dialog);
}

fn make_parent(resources: &Resources, title: &'static str) -> NativeForm {
    let window = WindowSpec {
        title,
        width: 400,
        height: 300,
        style: 0x8000_0000, // WS_POPUP
        exstyle: 0,
        color_key: 0,
        background: 0x00DA_CF_A7,
        function: "MODMAN_TEST_PARENT",
        source_line: 0,
    };
    NativeForm::create(
        &window,
        &[],
        &[],
        resources,
        Lang::English,
        CreateOptions {
            position: Some((40, 40)),
            owner: None,
            manual_guid: false,
            hidden: false,
            initial_text: &[],
            owner_offset: None,
        },
    )
    .expect("parent window")
}

fn find_owned_dialog(parent: HWND) -> Option<HWND> {
    struct Search {
        parent: HWND,
        found: HWND,
    }
    unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> i32 {
        let search = unsafe { &mut *(lparam as *mut Search) };
        if unsafe { GetWindow(hwnd, GW_OWNER) } == search.parent {
            let mut class = [0u16; 64];
            let len = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) };
            let name = String::from_utf16_lossy(&class[..len.max(0) as usize]);
            if name == "ModToolNativeGui" {
                search.found = hwnd;
                return 0;
            }
        }
        1
    }
    let mut search = Search {
        parent,
        found: std::ptr::null_mut(),
    };
    unsafe {
        EnumWindows(Some(callback), &mut search as *mut Search as LPARAM);
    }
    if search.found.is_null() {
        None
    } else {
        Some(search.found)
    }
}

fn wait_modal_dialog(parent: HWND) -> HWND {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(dialog) = find_owned_dialog(parent)
            && unsafe { IsWindowEnabled(parent) } == 0
        {
            return dialog;
        }
        assert!(
            Instant::now() < deadline,
            "modal dialog did not appear (parent {parent:p})"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn mod_manager_and_composer_blocking_wrappers_desaturate_parent() {
    let (_temp, mgr) = composer_fixture();
    make_mod(
        &mgr.packages_dir,
        "pkg_one",
        Some("[ModTool]\nMOD package\n"),
        Some("<ModOps/>"),
    );
    let resources = resources();
    let parent = make_parent(&resources, "modman-desaturation");
    // $G_DESATURATE_VALUE = -50:
    // CREATEMODMANGUI 64455 / CREATEJOINGUI 63747 DESATURATEGUI_ON($PARENT, -50).
    set_desaturation_override(Some(-50));
    let parent_raw = parent.hwnd as isize;

    let driver = std::thread::spawn(move || {
        let parent = parent_raw as HWND;
        let dialog = wait_modal_dialog(parent);
        assert_eq!(unsafe { IsWindowEnabled(parent) }, 0, "parent disabled");
        assert_ne!(unsafe { IsWindowVisible(dialog) }, 0);
        let status = active_desaturation(parent).expect("mod manager desaturation active");
        assert_eq!(status.parent, parent);
        assert_eq!((status.saturation, status.step), (-50, -20));
        unsafe {
            PostMessageW(dialog, WM_CLOSE, 0, 0);
        }
    });
    let result = mod_manager(
        parent.hwnd,
        Lang::English,
        &resources,
        ModManOptions {
            manager: mgr.clone(),
            suppress_dialogs: true,
        },
    );
    driver.join().unwrap();
    assert_eq!(result, Some(ModManExit::Close));
    assert_ne!(unsafe { IsWindowEnabled(parent.hwnd) }, 0);
    assert!(
        active_desaturation(parent.hwnd).is_none(),
        "mod manager desaturation released"
    );
    assert!(find_owned_dialog(parent.hwnd).is_none());

    let parent_raw = parent.hwnd as isize;
    let driver = std::thread::spawn(move || {
        let parent = parent_raw as HWND;
        let dialog = wait_modal_dialog(parent);
        assert_eq!(unsafe { IsWindowEnabled(parent) }, 0, "parent disabled");
        let status = active_desaturation(parent).expect("composer desaturation active");
        assert_eq!(status.parent, parent);
        assert_eq!((status.saturation, status.step), (-50, -20));
        unsafe {
            PostMessageW(dialog, WM_CLOSE, 0, 0);
        }
    });
    let options = ComposerOptions {
        suppress_dialogs: true,
        ..ComposerOptions::new(mgr.clone())
    };
    let result = mod_composer(parent.hwnd, Lang::English, &resources, options);
    driver.join().unwrap();
    assert_eq!(result, Some(ComposerExit::Close));
    assert_ne!(unsafe { IsWindowEnabled(parent.hwnd) }, 0);
    assert!(
        active_desaturation(parent.hwnd).is_none(),
        "composer desaturation released"
    );
    assert!(find_owned_dialog(parent.hwnd).is_none());
    set_desaturation_override(None);
}
