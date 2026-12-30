//! Real Win32 end-to-end tests of the native "Ignore mods" dialog
//! (`CREATEIGNOREGUI`, form F27): creation parity, `REREADIGNOREGUI` listing,
//! disable/enable folder renames, check-all/none, OK/cancel/GUID cache,
//! build-menu wiring (`UPDATEBUILDMENUS` ignore list), language switch and the
//! blocking modal loop.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use modtool_features::buildmenu::BuildMenuLayout;
use modtool_gui::dialogs::{active_desaturation, set_desaturation_override};
use modtool_gui::form::{ControlSpec, Lang};
use modtool_gui::form_data_extra::form;
use modtool_gui::ignore_ui::{COL_RED, IgnoreModsDialog, IgnoreModsOptions, load_ignore_cache};
use modtool_gui::native::{CreateOptions, NativeForm, UiEvent, inspect};
use modtool_gui::resources::Resources;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::Controls::{LVITEMW, LVM_GETITEMSTATE, LVM_SETITEMSTATE};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_RETURN;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetWindowRect, GetWindowTextLengthW, GetWindowTextW, PostMessageW, SendMessageW, WM_CLOSE,
    WM_KEYDOWN,
};

const NO_CONTROLS: &[ControlSpec] = &[];

fn resources() -> Resources {
    Resources::discover(None, None, None, None, None)
}

/// A hidden top-level owner window for owner/disable checks.
fn parent_window(resources: &Resources) -> NativeForm {
    let spec = form("F27").expect("F27 spec");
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

fn child_text_by_class(form: &NativeForm, needle: &str) -> Option<String> {
    for child in inspect::children(form.hwnd) {
        let text = window_text(child.hwnd as HWND);
        if text == needle {
            return Some(text);
        }
    }
    None
}

fn write_mod(mods: &Path, name: &str, tag: bool, assets: Option<&str>) {
    let dir = mods.join(name);
    std::fs::create_dir_all(&dir).expect("mod dir");
    if tag {
        std::fs::write(dir.join("modtool.tag"), "[ModTool]\nProduct\n").expect("tag");
    }
    if let Some(assets) = assets {
        let path = dir.join("data/config/export/main/asset/assets.xml");
        std::fs::create_dir_all(path.parent().unwrap()).expect("asset dir");
        std::fs::write(path, assets).expect("assets");
    }
}

fn base_options(parent: HWND, mods_dir: PathBuf, cache_path: PathBuf) -> IgnoreModsOptions {
    IgnoreModsOptions {
        parent,
        lang: Lang::English,
        mods_dir,
        cache_path,
        build_menu: None,
        on_top: false,
        suppress_dialogs: true,
    }
}

fn select_rows(form: &NativeForm, var: &str, rows: &[usize]) {
    let hwnd = form.hwnd_by_var(var).expect("listview hwnd");
    let count = form.listview_count(var);
    for row in 0..count {
        let mut item: LVITEMW = unsafe { std::mem::zeroed() };
        item.stateMask = 0x0002; // LVIS_SELECTED
        item.state = if rows.contains(&row) { 0x0002 } else { 0 };
        unsafe {
            SendMessageW(
                hwnd,
                LVM_SETITEMSTATE,
                row,
                &item as *const LVITEMW as isize,
            );
        }
    }
}

fn selected_rows(form: &NativeForm, var: &str) -> Vec<usize> {
    let hwnd = form.hwnd_by_var(var).expect("listview hwnd");
    let count = form.listview_count(var);
    (0..count)
        .filter(|row| unsafe { SendMessageW(hwnd, LVM_GETITEMSTATE, *row, 0x0002) != 0 })
        .collect()
}

fn send_command(dialog: &mut IgnoreModsDialog, var: &str) -> bool {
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

#[test]
fn ignore_dialog_creates_real_win32_controls() {
    let res = resources();
    let parent = parent_window(&res);
    let dir = tempfile::tempdir().expect("tempdir");
    let mods = dir.path().join("Anno1800").join("mods");
    write_mod(&mods, "Alpha Mod", true, None);
    write_mod(&mods, "-Beta Mod", false, None);
    write_mod(&mods, "Gamma", false, None);
    std::fs::create_dir_all(mods.join(".hidden")).unwrap();
    let cache = dir.path().join("Temp").join("ignore.cache");
    std::fs::create_dir_all(cache.parent().unwrap()).unwrap();
    std::fs::write(&cache, "Alpha Mod\r\n").unwrap();

    let dialog =
        IgnoreModsDialog::open(&res, base_options(parent.hwnd, mods.clone(), cache.clone()))
            .expect("ignore dialog");

    let (by_class, total) = class_counts(&dialog.form);
    // 17 control specs: 8 CREATEWINDOW pictures + label + 2 buttons + 1
    // ListView + 5 bitmap buttons = 17 windows, plus 1 SysHeader32 = 18.
    assert_eq!(total, 18, "{by_class:?}");
    assert_eq!(by_class.get("Static").copied(), Some(9));
    assert_eq!(by_class.get("Button").copied(), Some(7));
    assert_eq!(by_class.get("SysListView32").copied(), Some(1));
    assert_eq!(by_class.get("SysHeader32").copied(), Some(1));
    assert_eq!(window_text(dialog.form.hwnd), "");
    assert_eq!(dialog.form.text("$BTOK"), "OK");
    assert_eq!(dialog.form.text("$BTCANCEL"), "Cancel");
    assert!(child_text_by_class(&dialog.form, "Ignore mods").is_some());
    assert!(dialog.form.is_visible());
    assert!(dialog.form.is_visible_var("$BTOK"));
    assert!(dialog.form.is_visible_var("$BTCANCEL"));
    assert!(dialog.form.is_visible_var("$LIGNORELIST"));
    for var in [
        "$BTIGNOREHELP",
        "$BTIGNOREDISABLE",
        "$BTIGNOREENABLE",
        "$BTIGNORESELALL",
        "$BTIGNORESELNONE",
    ] {
        assert!(dialog.form.hwnd_by_var(var).is_some(), "{var}");
        assert!(dialog.form.is_enabled_var(var), "{var}");
    }
    // Source rectangles (58384–58398).
    assert_eq!(child_rect(&dialog.form, "$BTOK"), (113, 560, 80, 24));
    assert_eq!(child_rect(&dialog.form, "$BTCANCEL"), (306, 560, 80, 24));
    assert_eq!(child_rect(&dialog.form, "$LIGNORELIST"), (8, 48, 452, 504));
    assert_eq!(child_rect(&dialog.form, "$BTIGNOREHELP"), (460, 48, 24, 24));
    assert_eq!(
        child_rect(&dialog.form, "$BTIGNOREDISABLE"),
        (460, 72, 24, 24)
    );
    assert_eq!(
        child_rect(&dialog.form, "$BTIGNORESELNONE"),
        (460, 144, 24, 24)
    );
    // Extension: checkboxes enabled on the ListView and source column widths.
    let lv = dialog.form.hwnd_by_var("$LIGNORELIST").unwrap();
    let ext = unsafe {
        SendMessageW(lv, 0x1037 /* LVM_GETEXTENDEDLISTVIEWSTYLE */, 0, 0)
    };
    assert_ne!(ext & 0x4, 0, "LVS_EX_CHECKBOXES must be set");
    assert_ne!(ext & 0x20, 0, "LVS_EX_FULLROWSELECT must be set");
    let col0 = unsafe {
        SendMessageW(lv, 0x101D /* LVM_GETCOLUMNWIDTH */, 0, 0)
    };
    let col1 = unsafe { SendMessageW(lv, 0x101D, 1, 0) };
    assert_eq!(col0, 372);
    assert_eq!(col1, 436);

    // REREADIGNOREGUI (58204–58233): alphabetical, ".hidden" skipped,
    // "Alpha Mod" (tag) ModTool + checked from the cache, "-Beta Mod" red.
    assert_eq!(dialog.form.listview_count("$LIGNORELIST"), 3);
    let rows: Vec<(String, String)> = (0..3)
        .map(|row| {
            (
                dialog.form.listview_cell("$LIGNORELIST", row, 0),
                dialog.form.listview_cell("$LIGNORELIST", row, 1),
            )
        })
        .collect();
    assert_eq!(
        rows,
        vec![
            ("-Beta Mod".to_owned(), "Alien".to_owned()),
            ("Alpha Mod".to_owned(), "ModTool".to_owned()),
            ("Gamma".to_owned(), "Alien".to_owned()),
        ]
    );
    assert!(!dialog.form.listview_is_checked("$LIGNORELIST", 0));
    assert!(dialog.form.listview_is_checked("$LIGNORELIST", 1));
    assert!(!dialog.form.listview_is_checked("$LIGNORELIST", 2));
    assert_eq!(dialog.rows.len(), 3);
    assert!(dialog.rows[0].disabled);
    assert_eq!(dialog.rows[0].origin, "Alien");
    assert_eq!(dialog.rows[1].origin, "ModTool");
    assert!(!dialog.rows[2].disabled);
    assert_eq!(dialog.row_background(0), Some(COL_RED));
    assert_eq!(dialog.row_background(1), None);
    assert_eq!(dialog.row_background(2), None);
    // Disabled row is painted red on the real ListView; other rows default.
    assert_eq!(
        dialog.form.listview_row_color("$LIGNORELIST", 0),
        Some(COL_RED)
    );
    assert_eq!(dialog.form.listview_row_color("$LIGNORELIST", 1), None);
    assert_eq!(dialog.form.listview_row_color("$LIGNORELIST", 2), None);
    // Parent window was not touched by open (no modal disable).
    assert!(parent.is_enabled());

    // Language switch preserves rows and checked state.
    let mut dialog = dialog;
    dialog
        .switch_language(Lang::German, &res)
        .expect("language switch");
    assert_eq!(dialog.form.text("$BTCANCEL"), "Abbruch");
    assert!(child_text_by_class(&dialog.form, "Mods ignorieren").is_some());
    assert_eq!(dialog.form.listview_count("$LIGNORELIST"), 3);
    assert!(dialog.form.listview_is_checked("$LIGNORELIST", 1));
    assert!(!dialog.form.listview_is_checked("$LIGNORELIST", 0));
    assert_eq!(dialog.rows[0].folder, "-Beta Mod");
    assert_eq!(
        dialog.form.listview_row_color("$LIGNORELIST", 0),
        Some(COL_RED)
    );
    assert_eq!(dialog.form.listview_row_color("$LIGNORELIST", 1), None);
    assert!(dialog.form.is_visible());
    drop(dialog);
}

#[test]
fn ignore_dialog_renames_checks_saves_and_wires_build_menu() {
    let res = resources();
    let parent = parent_window(&res);
    let dir = tempfile::tempdir().expect("tempdir");
    let mods = dir.path().join("Anno1800").join("mods");
    write_mod(&mods, "ModA", true, Some("<ModOps></ModOps>"));
    write_mod(&mods, "ModB", false, Some("<ModOps></ModOps>"));
    write_mod(&mods, "-Disabled", false, None);
    let cache = dir.path().join("Temp").join("ignore.cache");

    // Writable sandbox layout for UPDATEBUILDMENUS.
    let app_dir = dir.path().join("work").join("ModTool");
    let editor_menu = app_dir
        .join("EditorFiles")
        .join("_lGlobalBuildMenu")
        .join("org")
        .join("000000 BuildMenus.xml");
    std::fs::create_dir_all(editor_menu.parent().unwrap()).unwrap();
    std::fs::write(&editor_menu, "<ModOps></ModOps>").unwrap();
    let editor_demands = app_dir
        .join("EditorFiles")
        .join("Population")
        .join("000000 [Demands].xml");
    std::fs::create_dir_all(editor_demands.parent().unwrap()).unwrap();
    std::fs::write(&editor_demands, "<ModOps></ModOps>").unwrap();
    let layout = BuildMenuLayout::new(&app_dir, &mods);
    let mut options = base_options(parent.hwnd, mods.clone(), cache.clone());
    options.build_menu = Some(layout.clone());

    let mut dialog = IgnoreModsDialog::open(&res, options).expect("ignore dialog");
    assert_eq!(dialog.form.listview_count("$LIGNORELIST"), 3);
    // Rows: -Disabled, ModA, ModB.
    assert_eq!(dialog.form.listview_cell("$LIGNORELIST", 0, 0), "-Disabled");
    assert_eq!(dialog.form.listview_cell("$LIGNORELIST", 1, 0), "ModA");
    assert_eq!(dialog.form.listview_cell("$LIGNORELIST", 2, 0), "ModB");

    // $BTIGNOREHELP (58418-58419): native F49 HtmlPanel at #ignorelist.
    assert!(!send_command(&mut dialog, "$BTIGNOREHELP"));
    assert!(dialog.last_notice.is_none(), "{:?}", dialog.last_notice);
    let panel = dialog.help_panel().expect("native help panel");
    assert!(panel.is_visible());
    assert_eq!(panel.current_tag(), "#ignorelist");
    // Esc closes only the help panel.
    assert!(!dialog.handle_event(UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window: 0,
    }));
    assert!(dialog.help_panel().is_none());
    assert!(!dialog.done);

    // $BTIGNOREALL / NONE check state (58440–58449).
    send_command(&mut dialog, "$BTIGNORESELALL");
    assert_eq!(dialog.checked_folders().len(), 3);
    send_command(&mut dialog, "$BTIGNORESELNONE");
    assert!(dialog.checked_folders().is_empty());

    // Disable/enable selected folders (58420–58439). Multi-select ModA +
    // ModB, disable both, then re-enable the disabled row.
    select_rows(&dialog.form, "$LIGNORELIST", &[1, 2]);
    assert_eq!(selected_rows(&dialog.form, "$LIGNORELIST"), vec![1, 2]);
    send_command(&mut dialog, "$BTIGNOREDISABLE");
    assert!(mods.join("-ModA").is_dir());
    assert!(mods.join("-ModB").is_dir());
    assert!(!mods.join("ModA").exists());
    assert!(!mods.join("ModB").exists());
    assert_eq!(dialog.form.listview_count("$LIGNORELIST"), 3);
    let folders: Vec<String> = (0..3)
        .map(|row| dialog.form.listview_cell("$LIGNORELIST", row, 0))
        .collect();
    assert_eq!(folders, vec!["-Disabled", "-ModA", "-ModB"]);
    for row in 0..3 {
        assert_eq!(dialog.row_background(row), Some(COL_RED));
        assert_eq!(
            dialog.form.listview_row_color("$LIGNORELIST", row),
            Some(COL_RED)
        );
    }
    // Enable ModA again: only the selected row is renamed.
    let mod_a_row = folders.iter().position(|name| name == "-ModA").unwrap();
    dialog.form.listview_select("$LIGNORELIST", mod_a_row);
    send_command(&mut dialog, "$BTIGNOREENABLE");
    assert!(mods.join("ModA").is_dir());
    assert!(!mods.join("-ModA").exists());
    assert!(mods.join("-ModB").is_dir());
    let folders: Vec<String> = (0..3)
        .map(|row| dialog.form.listview_cell("$LIGNORELIST", row, 0))
        .collect();
    assert_eq!(folders, vec!["-Disabled", "-ModB", "ModA"]);
    // Repainted after the refresh: only the two remaining `-` folders are red.
    assert_eq!(
        dialog.form.listview_row_color("$LIGNORELIST", 0),
        Some(COL_RED)
    );
    assert_eq!(
        dialog.form.listview_row_color("$LIGNORELIST", 1),
        Some(COL_RED)
    );
    assert_eq!(dialog.form.listview_row_color("$LIGNORELIST", 2), None);

    // Unchecking everything and pressing OK: cache empty, no ignored mods.
    send_command(&mut dialog, "$BTIGNORESELNONE");
    send_command(&mut dialog, "$BTOK");
    assert!(dialog.done);
    assert_eq!(dialog.result, Some(true));
    assert_eq!(load_ignore_cache(&cache), Vec::<String>::new());
    let mut report = match &dialog.last_update {
        Some(Ok(report)) => report.clone(),
        other => panic!("build menu update failed: {other:?}"),
    };
    assert_eq!(report.mods_scanned, 3);
    assert!(
        !report
            .warnings
            .iter()
            .any(|warning| warning.contains("ModA") || warning.contains("ModB")),
        "{:?}",
        report.warnings
    );

    // New dialog: ModA has assets; ignore "-Disabled" and check that the
    // build-menu run skips the ignored folder before the asset probe (no
    // "missing assets" warning for it).
    let mut options = base_options(parent.hwnd, mods.clone(), cache.clone());
    options.build_menu = Some(layout.clone());
    let mut dialog = IgnoreModsDialog::open(&res, options).expect("ignore dialog");
    let disabled_row = (0..3)
        .find(|row| dialog.form.listview_cell("$LIGNORELIST", *row, 0) == "-Disabled")
        .unwrap();
    dialog
        .form
        .listview_set_checked("$LIGNORELIST", disabled_row, true);
    send_command(&mut dialog, "$BTOK");
    assert_eq!(dialog.result, Some(true));
    assert_eq!(load_ignore_cache(&cache), vec!["-Disabled".to_owned()]);
    report = match &dialog.last_update {
        Some(Ok(report)) => report.clone(),
        other => panic!("build menu update failed: {other:?}"),
    };
    assert!(
        !report
            .warnings
            .iter()
            .any(|warning| warning.contains("Disabled")),
        "ignored folder must be skipped before the asset check: {:?}",
        report.warnings
    );
    assert!(
        app_dir
            .join("Temp")
            .join("Population")
            .join("000000 [Demands].xml")
            .is_file()
    );

    // Esc cancels and does not modify the cache.
    std::fs::remove_file(&cache).unwrap();
    let mut dialog =
        IgnoreModsDialog::open(&res, base_options(parent.hwnd, mods.clone(), cache.clone()))
            .expect("ignore dialog");
    send_command(&mut dialog, "$BTIGNORESELALL");
    assert!(dialog.handle_event(UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window: dialog.form.hwnd as isize,
    }));
    assert!(dialog.done);
    assert_eq!(dialog.result, Some(false));
    assert!(!cache.exists(), "cancel must not write ignore.cache");
    assert!(mods.join("ModA").exists());

    // Window close also cancels.
    let mut dialog =
        IgnoreModsDialog::open(&res, base_options(parent.hwnd, mods.clone(), cache.clone()))
            .expect("ignore dialog");
    assert!(dialog.handle_event(UiEvent::Close {
        window: dialog.form.hwnd as isize,
    }));
    assert_eq!(dialog.result, Some(false));
    assert!(!cache.exists());
}

#[test]
fn ignore_dialog_blocking_loop_returns_and_reenables_parent() {
    let res = resources();
    let parent = parent_window(&res);
    let dir = tempfile::tempdir().expect("tempdir");
    let mods = dir.path().join("mods");
    write_mod(&mods, "LoopMod", true, None);
    let cache = dir.path().join("Temp").join("ignore.cache");
    // $G_DESATURATE_VALUE = -50: DESATURATEGUI_ON($PARENT, -50) (58371).
    set_desaturation_override(Some(-50));
    let parent_raw = parent.hwnd as isize;

    // Enter (VK_RETURN) triggers $BTOK in the blocking loop.
    let dialog =
        IgnoreModsDialog::open(&res, base_options(parent.hwnd, mods.clone(), cache.clone()))
            .expect("ignore dialog");
    dialog.form.listview_set_checked("$LIGNORELIST", 0, true);
    let hwnd = dialog.form.hwnd as isize;
    let poster = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(80));
        let status = active_desaturation(parent_raw as HWND)
            .expect("ignore dialog desaturation active during the modal loop");
        assert_eq!(status.parent, parent_raw as HWND);
        assert_eq!((status.saturation, status.step), (-50, -20));
        unsafe {
            PostMessageW(hwnd as HWND, WM_KEYDOWN, VK_RETURN as usize, 0);
        }
    });
    let accepted = dialog.run();
    poster.join().unwrap();
    assert!(accepted);
    assert!(parent.is_enabled(), "parent re-enabled after modal loop");
    assert!(
        active_desaturation(parent.hwnd).is_none(),
        "ignore dialog desaturation released"
    );
    assert_eq!(load_ignore_cache(&cache), vec!["LoopMod".to_owned()]);

    // WM_CLOSE returns false (Cancel) and re-enables the parent.
    std::fs::remove_file(&cache).unwrap();
    let dialog =
        IgnoreModsDialog::open(&res, base_options(parent.hwnd, mods.clone(), cache.clone()))
            .expect("ignore dialog");
    let hwnd = dialog.form.hwnd as isize;
    let poster = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(80));
        let status = active_desaturation(parent_raw as HWND)
            .expect("ignore dialog desaturation active during the modal loop");
        assert_eq!((status.saturation, status.step), (-50, -20));
        unsafe {
            PostMessageW(hwnd as HWND, WM_CLOSE, 0, 0);
        }
    });
    let accepted = dialog.run();
    poster.join().unwrap();
    assert!(!accepted);
    assert!(parent.is_enabled());
    assert!(active_desaturation(parent.hwnd).is_none());
    assert!(!cache.exists());
    set_desaturation_override(None);
}

#[test]
fn ignore_help_opens_native_html_panel_and_reports_missing_file() {
    let res = resources();
    let parent = parent_window(&res);
    let dir = tempfile::tempdir().expect("tempdir");
    let mods = dir.path().join("mods");
    let cache = dir.path().join("Temp").join("ignore.cache");
    let mut dialog =
        IgnoreModsDialog::open(&res, base_options(parent.hwnd, mods.clone(), cache.clone()))
            .expect("ignore dialog");
    // $BTIGNOREHELP (58418-58419): native F49 HtmlPanel at #ignorelist.
    assert!(!send_command(&mut dialog, "$BTIGNOREHELP"));
    assert!(dialog.last_notice.is_none(), "{:?}", dialog.last_notice);
    let panel = dialog.help_panel().expect("native help panel");
    assert!(panel.is_visible());
    assert_eq!(panel.current_tag(), "#ignorelist");
    // Esc hides the help panel; the dialog stays open.
    assert!(!dialog.handle_event(UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window: 0,
    }));
    assert!(dialog.help_panel().is_none());
    assert!(!dialog.done);
    // Reopen and close with the panel's Close button.
    assert!(!send_command(&mut dialog, "$BTIGNOREHELP"));
    let panel = dialog.help_panel().expect("native help panel");
    let panel_hwnd = panel.hwnd() as isize;
    let exit_id = panel.form.control_id_for_var("$IDBUTTON_EXIT").unwrap();
    assert!(!dialog.handle_event(UiEvent::Command {
        window: panel_hwnd,
        id: exit_id,
        code: 0,
    }));
    assert!(dialog.help_panel().is_none());
    assert!(!dialog.done);
    assert!(send_command(&mut dialog, "$BTCANCEL"));
    assert!(dialog.done);

    // Missing help HTML: honest notice, no panel created.
    let mut no_help_res = res.clone();
    no_help_res.modtool_dir = Some(dir.path().join("missing_modtool"));
    let mut dialog = IgnoreModsDialog::open(&no_help_res, base_options(parent.hwnd, mods, cache))
        .expect("ignore dialog");
    assert!(!send_command(&mut dialog, "$BTIGNOREHELP"));
    assert!(dialog.help_panel().is_none());
    assert!(
        dialog
            .last_notice
            .as_deref()
            .is_some_and(|notice| notice.contains("#ignorelist") && notice.contains("not found")),
        "{:?}",
        dialog.last_notice
    );
    assert!(send_command(&mut dialog, "$BTCANCEL"));
}
