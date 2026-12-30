//! Real Win32 end-to-end tests of the native Fertility Editor dialog
//! (`CREATEFERTILITYGUI`, form F29): creation parity (tabs, 112 checkboxes,
//! `$BS_AUTO3STATE` Africa boxes), `FERTUPDATE` from the shipped template,
//! tab switching, language switch, checkbox edits, `FERTSAVE`/`PACKMOD`/
//! `CREATEMODTAG` round-trip with validation, overwrite, install, `FERTRESTORE`
//! and `SEPMODLOAD`/`UNPACKMOD` import, plus the blocking modal loop.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use modtool_features::editors::{FERTILITY_ROWS, FertilityCheck};
use modtool_gui::dialogs::{active_desaturation, set_desaturation_override};
use modtool_gui::fertility_ui::{FertilityDialog, FertilityLayout, FertilityOptions, checkbox_var};
use modtool_gui::form::{ControlSpec, Kind, Lang};
use modtool_gui::form_data_extra::form;
use modtool_gui::native::{CreateOptions, NativeForm, UiEvent, inspect};
use modtool_gui::packaging::validate_export_modops;
use modtool_gui::resources::Resources;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::Controls::TCITEMW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_STYLE, GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW,
    PostMessageW, SendMessageW, WM_CLOSE, WM_KEYDOWN,
};

const NO_CONTROLS: &[ControlSpec] = &[];
const ASSETS: &str = "data/config/export/main/asset/assets.xml";

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn template_dir() -> PathBuf {
    repo_root().join("ModTool_5.5/ModTool/EditorFiles/Fertility")
}

fn texts_xml(entries: &[(&str, &str)]) -> String {
    let mut out = String::from("<TextExport><Texts>");
    for (guid, text) in entries {
        out.push_str(&format!(
            "<Text><GUID>{guid}</GUID><Text>{text}</Text></Text>"
        ));
    }
    out.push_str("</Texts></TextExport>\n");
    out
}

fn write_texts(dir: &Path) {
    std::fs::create_dir_all(dir).expect("texts dir");
    std::fs::write(
        dir.join("texts_english.xml"),
        texts_xml(&[
            ("5000000", "The Old World"),
            ("5000001", "The New World"),
            ("160001", "The Arctic"),
            ("114327", "Enbesa"),
            ("1010569", "Potato"),
            ("1010570", "Grain"),
            ("1010571", "Hop"),
            ("1010572", "Corn"),
            ("1010573", "Fur"),
            ("1010273", "Potato Field"),
            ("1010274", "Grain Field"),
            ("114490", "Flax Field"),
            ("114488", "Hibiscus Field"),
        ]),
    )
    .expect("english texts");
    std::fs::write(
        dir.join("texts_german.xml"),
        texts_xml(&[
            ("5000000", "Die Alte Welt"),
            ("5000001", "Die Neue Welt"),
            ("160001", "Die Arktis"),
            ("114327", "Enbesa"),
            ("1010569", "Kartoffel"),
            ("1010570", "Getreide"),
            ("1010571", "Hopfen"),
            ("1010572", "Mais"),
            ("1010573", "Pelz"),
            ("1010273", "Kartoffelacker"),
        ]),
    )
    .expect("german texts");
}

fn resources(texts_dir: &Path) -> Resources {
    Resources::discover(None, None, None, Some(texts_dir), None)
}

fn parent_window(resources: &Resources) -> NativeForm {
    let spec = form("F29").expect("F29 spec");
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

fn layout(temp: &Path) -> FertilityLayout {
    FertilityLayout {
        work_dir: temp.join("Temp").join("Fertility"),
        template_dir: template_dir(),
        new_mods_dir: temp.join("new_mods"),
        game_mods_dir: Some(temp.join("game").join("mods")),
        sorter_prefix: "_".to_owned(),
    }
}

fn options(parent: HWND, lang: Lang, layout: FertilityLayout) -> FertilityOptions {
    FertilityOptions {
        parent,
        lang,
        layout,
        auto_install: false,
        suppress_dialogs: true,
    }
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

fn style_of(form: &NativeForm, var: &str) -> u32 {
    let hwnd = form.hwnd_by_var(var).expect("control hwnd");
    unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 }
}

fn tab_item_text(form: &NativeForm, index: usize) -> String {
    let hwnd = form.hwnd_by_var("$TABFRT").expect("tab hwnd");
    let mut buffer = [0u16; 128];
    let mut item: TCITEMW = unsafe { std::mem::zeroed() };
    item.mask = 0x0001; // TCIF_TEXT
    item.pszText = buffer.as_mut_ptr();
    item.cchTextMax = buffer.len() as i32;
    let ok = unsafe {
        SendMessageW(
            hwnd,
            0x133C, /* TCM_GETITEMW */
            index,
            &mut item as *mut TCITEMW as isize,
        )
    };
    if ok == 0 {
        return String::new();
    }
    let len = buffer
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..len])
}

fn send_command(dialog: &mut FertilityDialog, var: &str) -> bool {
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
fn fertility_dialog_creates_real_win32_controls() {
    let dir = tempfile::tempdir().expect("tempdir");
    let texts_dir = dir.path().join("texts");
    write_texts(&texts_dir);
    let res = resources(&texts_dir);
    let parent = parent_window(&res);
    let mut dialog = FertilityDialog::open(
        &res,
        options(parent.hwnd, Lang::English, layout(dir.path())),
    )
    .expect("fertility dialog");

    let (by_class, total) = class_counts(&dialog.form);
    // 8 CREATEWINDOW pictures + 2 labels (title + tab background) + 5 buttons
    // + 1 tab + 112 checkboxes (BUTTON class) = 128 child windows.
    assert_eq!(total, 128, "{by_class:?}");
    assert_eq!(by_class.get("Static").copied(), Some(10));
    assert_eq!(by_class.get("Button").copied(), Some(117));
    assert_eq!(by_class.get("SysTabControl32").copied(), Some(1));
    assert_eq!(window_text(dialog.form.hwnd), "");
    assert!(has_child_text(&dialog.form, "Fertility Editor"));
    assert!(has_child_text(&dialog.form, "Create mod"));
    assert!(has_child_text(&dialog.form, "Restore all"));
    assert!(has_child_text(&dialog.form, "Import"));
    assert!(has_child_text(&dialog.form, "Close"));
    assert_eq!(dialog.form.text("$LBTOP"), "Fertility Editor");
    assert_eq!(dialog.form.text("$BTCANCELFRT"), "Close");
    assert_eq!(dialog.form.text("$BTRESTOREALLFRT"), "Restore all");
    assert_eq!(dialog.form.text("$BTRESTOREFRT"), "Import");
    assert_eq!(dialog.form.text("$BTSAVEFRT"), "Create mod");
    assert_eq!(dialog.form.text("$BTHELPFERT"), "");
    assert!(dialog.form.is_visible());

    // Source rectangles (58716–58745).
    assert_eq!(child_rect(&dialog.form, "$LBTOP"), (16, 4, 612, 36));
    assert_eq!(child_rect(&dialog.form, "$BTHELPFERT"), (670, 0, 50, 40));
    assert_eq!(
        child_rect(&dialog.form, "$BTCANCELFRT"),
        (560, 272, 120, 25)
    );
    assert_eq!(
        child_rect(&dialog.form, "$BTRESTOREFRT"),
        (213, 272, 120, 25)
    );
    assert_eq!(
        child_rect(&dialog.form, "$BTRESTOREALLFRT"),
        (387, 272, 120, 25)
    );
    assert_eq!(child_rect(&dialog.form, "$BTSAVEFRT"), (40, 272, 120, 25));
    assert_eq!(child_rect(&dialog.form, "$TABFRT"), (16, 52, 689, 209));

    // Four tabs (TEXTFORID of 5000000/5000001/160001/114327), first selected;
    // only page 0 controls are visible (native hides inactive pages).
    assert_eq!(dialog.form.tab_item_count("$TABFRT"), 4);
    assert_eq!(dialog.form.tab_page_count("$TABFRT"), 4);
    let tab_texts: Vec<String> = (0..4).map(|i| tab_item_text(&dialog.form, i)).collect();
    assert_eq!(
        tab_texts,
        vec!["The Old World", "The New World", "The Arctic", "Enbesa"]
    );
    assert_eq!(dialog.form.tab_selected("$TABFRT"), Some(0));
    assert!(dialog.form.tab_page_visible("$TABFRT", 0));
    assert!(!dialog.form.tab_page_visible("$TABFRT", 1));
    assert!(!dialog.form.tab_page_visible("$TABFRT", 2));
    assert!(!dialog.form.tab_page_visible("$TABFRT", 3));
    assert!(dialog.form.is_visible_var("$CFERTILITIES[1][1]"));
    assert!(!dialog.form.is_visible_var("$CFERTILITIES[2][1]"));

    // 28 checkboxes per tab: texts, geometry (4 columns of 160 px, rows of
    // 24 px from (24, 88)) and tooltip GUIDs.
    for tab in 1..=4 {
        for row in 1..=FERTILITY_ROWS {
            let var = checkbox_var(tab - 1, row - 1);
            assert!(
                dialog.form.hwnd_by_var(&var).is_some(),
                "missing checkbox {var}"
            );
        }
    }
    assert_eq!(dialog.form.text("$CFERTILITIES[1][1]"), "Potato");
    assert_eq!(dialog.form.text("$CFERTILITIES[1][2]"), "Grain");
    assert_eq!(
        child_rect(&dialog.form, "$CFERTILITIES[1][1]"),
        (24, 88, 160, 20)
    );
    assert_eq!(
        child_rect(&dialog.form, "$CFERTILITIES[1][4]"),
        (504, 88, 160, 20)
    );
    assert_eq!(
        child_rect(&dialog.form, "$CFERTILITIES[1][5]"),
        (24, 112, 160, 20)
    );
    assert_eq!(
        child_rect(&dialog.form, "$CFERTILITIES[4][28]"),
        (504, 232, 160, 20)
    );
    // BS_AUTOCHECKBOX for tabs 1–3, BS_AUTO3STATE (6) for Africa (tab 4); all
    // boxes are real Kind::Checkbox controls (no Button workaround).
    assert_eq!(style_of(&dialog.form, "$CFERTILITIES[1][1]") & 0xF, 3);
    assert_eq!(style_of(&dialog.form, "$CFERTILITIES[2][1]") & 0xF, 3);
    assert_eq!(style_of(&dialog.form, "$CFERTILITIES[4][1]") & 0xF, 6);
    for var in ["$CFERTILITIES[1][1]", "$CFERTILITIES[4][1]"] {
        let id = dialog.form.control_id_for_var(var).unwrap();
        assert_eq!(
            dialog.form.kind_by_control_id(id),
            Some(Kind::Checkbox),
            "{var}"
        );
    }
    assert_eq!(dialog.form.text("$CFERTILITIES[4][1]"), "Potato");
    // Unknown TEXTFORID falls back to the numeric GUID.
    assert_eq!(dialog.form.text("$CFERTILITIES[4][6]"), "1010574");

    // FERTUPDATE over the shipped EditorFiles\Fertility template:
    // Old World: 1010569, 1010570, 1010571, 1010572, 1010581, 120013, 120017.
    assert_eq!(dialog.check_state(0, 0), FertilityCheck::Checked);
    assert_eq!(dialog.check_state(0, 1), FertilityCheck::Checked);
    assert_eq!(dialog.check_state(0, 2), FertilityCheck::Checked);
    assert_eq!(dialog.check_state(0, 3), FertilityCheck::Checked);
    assert_eq!(dialog.check_state(0, 9), FertilityCheck::Checked);
    assert_eq!(dialog.check_state(0, 22), FertilityCheck::Checked); // 120013
    assert_eq!(dialog.check_state(0, 27), FertilityCheck::Checked); // 120017
    assert_eq!(dialog.check_state(0, 4), FertilityCheck::Unchecked);
    // New World: 1010573 (row 4), 1010574, 1010575, 1010576, 1010577, ...
    assert_eq!(dialog.check_state(1, 0), FertilityCheck::Unchecked);
    assert_eq!(dialog.check_state(1, 4), FertilityCheck::Checked);
    assert_eq!(dialog.check_state(1, 26), FertilityCheck::Checked); // 120040
    // Arctic: 114236 (row 13), 115264 (row 20), 112858..112860, 1010581.
    assert_eq!(dialog.check_state(2, 13), FertilityCheck::Checked);
    assert_eq!(dialog.check_state(2, 20), FertilityCheck::Checked);
    assert_eq!(dialog.check_state(2, 0), FertilityCheck::Unchecked);
    // Enbesa (3-state): 114343 (row 14) / 114345 (row 15) / 114352 (row 19)
    // require irrigation per 000000 [FarmFix].xml -> indeterminate.
    assert_eq!(dialog.check_state(3, 14), FertilityCheck::Irrigation);
    assert_eq!(dialog.check_state(3, 15), FertilityCheck::Irrigation);
    assert_eq!(dialog.check_state(3, 19), FertilityCheck::Irrigation);
    // 118727 (row 21) is checked without irrigation (no farm field).
    assert_eq!(dialog.check_state(3, 21), FertilityCheck::Checked);
    // Work folder restored from the template.
    assert!(dialog.layout().work_dir.is_dir());
    for rid in ["5000000", "5000001", "160001", "114327"] {
        let mut found = false;
        for entry in std::fs::read_dir(&dialog.layout().work_dir).unwrap() {
            if entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(&format!("{rid} "))
            {
                found = true;
            }
        }
        assert!(found, "sheet {rid} restored in work folder");
    }
    assert!(
        dialog
            .layout()
            .work_dir
            .join("000000 [FarmFix].xml")
            .is_file()
    );

    // Real BS_AUTO3STATE click cycle on an unrelated Enbesa row (row 22 =
    // 118727): Checked → Irrigation → Unchecked → Checked.
    let row22 = checkbox_var(3, 21);
    let hwnd = dialog.form.hwnd_by_var(&row22).unwrap();
    assert_eq!(dialog.check_state(3, 21), FertilityCheck::Checked);
    assert_eq!(dialog.form.check_state(&row22), 1);
    unsafe {
        SendMessageW(hwnd, 0x00F5 /* BM_CLICK */, 0, 0);
    }
    assert_eq!(dialog.check_state(3, 21), FertilityCheck::Irrigation);
    assert_eq!(dialog.form.check_state(&row22), 2);
    unsafe {
        SendMessageW(hwnd, 0x00F5, 0, 0);
    }
    assert_eq!(dialog.check_state(3, 21), FertilityCheck::Unchecked);
    assert_eq!(dialog.form.check_state(&row22), 0);
    unsafe {
        SendMessageW(hwnd, 0x00F5, 0, 0);
    }
    assert_eq!(dialog.check_state(3, 21), FertilityCheck::Checked);
    assert_eq!(dialog.form.check_state(&row22), 1);

    // Tab switch: TCM_SETCURSEL + TCN_SELCHANGE notification → page 2 visible.
    let tab_hwnd = dialog.form.hwnd_by_var("$TABFRT").unwrap();
    unsafe {
        SendMessageW(tab_hwnd, 0x130C /* TCM_SETCURSEL */, 2, 0);
    }
    let tab_id = dialog.form.control_id_for_var("$TABFRT").unwrap();
    assert!(!dialog.handle_event(UiEvent::Notify {
        window: dialog.form.hwnd as isize,
        id: tab_id,
        code: (-551i32) as u32,
    }));
    assert_eq!(dialog.form.tab_selected("$TABFRT"), Some(2));
    assert!(dialog.form.tab_page_visible("$TABFRT", 2));
    assert!(!dialog.form.tab_page_visible("$TABFRT", 0));
    assert!(dialog.form.is_visible_var("$CFERTILITIES[3][1]"));
    assert!(!dialog.form.is_visible_var("$CFERTILITIES[1][1]"));

    // Language switch: German captions and TEXTFORID texts, checkbox states
    // and selected tab preserved.
    dialog
        .switch_language(Lang::German, &res)
        .expect("language switch");
    assert_eq!(dialog.form.text("$LBTOP"), "Fruchtbarkeiten-Editor");
    assert_eq!(dialog.form.text("$BTCANCELFRT"), "Schließen");
    assert_eq!(dialog.form.text("$BTRESTOREALLFRT"), "Alle zurücksetzen");
    assert_eq!(dialog.form.text("$BTSAVEFRT"), "Export");
    assert_eq!(dialog.form.text("$CFERTILITIES[1][1]"), "Kartoffel");
    assert_eq!(dialog.form.text("$CFERTILITIES[1][2]"), "Getreide");
    assert_eq!(dialog.form.text("$CFERTILITIES[4][1]"), "Kartoffel");
    assert_eq!(dialog.form.tab_selected("$TABFRT"), Some(2));
    assert_eq!(dialog.form.tab_item_count("$TABFRT"), 4);
    let tab_texts: Vec<String> = (0..4).map(|i| tab_item_text(&dialog.form, i)).collect();
    assert_eq!(
        tab_texts,
        vec!["Die Alte Welt", "Die Neue Welt", "Die Arktis", "Enbesa"]
    );
    assert!(dialog.form.tab_page_visible("$TABFRT", 2));
    assert_eq!(dialog.check_state(0, 0), FertilityCheck::Checked);
    assert_eq!(dialog.check_state(3, 14), FertilityCheck::Irrigation);
    assert_eq!(dialog.check_state(3, 21), FertilityCheck::Checked);
    assert!(dialog.form.is_visible());

    // $BTCANCELFRT (58778–58781) closes the dialog.
    assert!(send_command(&mut dialog, "$BTCANCELFRT"));
    assert!(dialog.done);
    drop(dialog);
}

#[test]
fn fertility_help_missing_file_is_honest_notice() {
    let dir = tempfile::tempdir().expect("tempdir");
    let texts_dir = dir.path().join("texts");
    write_texts(&texts_dir);
    let mut res = resources(&texts_dir);
    res.modtool_dir = Some(dir.path().join("missing_modtool"));
    let parent = parent_window(&res);
    let layout = layout(dir.path());
    let mut dialog =
        FertilityDialog::open(&res, options(parent.hwnd, Lang::English, layout)).expect("dialog");
    assert!(!send_command(&mut dialog, "$BTHELPFERT"));
    assert!(dialog.help_panel().is_none());
    assert!(
        dialog
            .last_notice
            .as_deref()
            .is_some_and(|notice| notice.contains("#fertilities") && notice.contains("not found")),
        "{:?}",
        dialog.last_notice
    );
    assert!(send_command(&mut dialog, "$BTCANCELFRT"));
    assert!(dialog.done);
}

#[test]
fn fertility_dialog_edits_restore_save_and_import_round_trip() {
    let dir = tempfile::tempdir().expect("tempdir");
    let texts_dir = dir.path().join("texts");
    write_texts(&texts_dir);
    let res = resources(&texts_dir);
    let parent = parent_window(&res);
    let layout = layout(dir.path());
    let work_dir = layout.work_dir.clone();
    let new_mods = layout.new_mods_dir.clone();
    let game_mods = layout.game_mods_dir.clone().unwrap();

    let mut dialog =
        FertilityDialog::open(&res, options(parent.hwnd, Lang::English, layout.clone()))
            .expect("fertility dialog");
    assert_eq!(dialog.check_state(0, 0), FertilityCheck::Checked);
    assert_eq!(dialog.check_state(1, 0), FertilityCheck::Unchecked);

    // No importable mods yet.
    assert!(dialog.list_import_choices().is_empty());
    send_command(&mut dialog, "$BTRESTOREFRT");
    assert_eq!(dialog.last_notice.as_deref(), Some("No mods found."));
    assert!(!dialog.done);

    // Help button: INFOBOX("#fertilities") opens the native F49 HtmlPanel at
    // #fertilities; Esc closes the help panel only, the dialog stays open.
    let notice_before_help = dialog.last_notice.clone();
    assert!(!send_command(&mut dialog, "$BTHELPFERT"));
    let help = dialog.help_panel().expect("native help panel");
    assert!(help.is_visible());
    assert_eq!(help.current_tag(), "#fertilities");
    assert_eq!(dialog.last_notice, notice_before_help);
    assert!(!dialog.handle_event(UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window: 0,
    }));
    assert!(dialog.help_panel().is_none());
    assert!(!dialog.done);

    // Edits: remove potato from Old World, add it to New World, add 114236 to
    // Enbesa, set Africa flax (114343, row 14) to plain Checked (no longer
    // irrigation).
    dialog.set_check(0, 0, FertilityCheck::Unchecked);
    dialog.set_check(1, 0, FertilityCheck::Checked);
    dialog.set_check(3, 13, FertilityCheck::Checked);
    dialog.set_check(3, 14, FertilityCheck::Checked);

    // Save with prompt hook None: records the prompt request only.
    send_command(&mut dialog, "$BTSAVEFRT");
    assert_eq!(
        dialog.last_notice.as_deref(),
        Some("New MOD Name prompt requested")
    );
    assert!(dialog.last_save.is_none());

    // Empty name / illegal folder name / already-prefixed name handling.
    assert!(dialog.save_mod("", true).expect("empty name").is_none());
    assert!(dialog.save_mod("bad/name", true).is_err());
    assert!(!new_mods.join("_0fert_bad").exists());

    // FERTSAVE + PACKMOD + CREATEMODTAG.
    let report = dialog
        .save_mod("Test Fertility", false)
        .expect("save")
        .expect("saved report");
    assert_eq!(report.mod_name, "0fert_Test Fertility");
    assert_eq!(report.package_name, "_0fert_Test Fertility");
    assert_eq!(report.package_dir, new_mods.join("_0fert_Test Fertility"));
    assert_eq!(report.patched_regions, 4);
    assert_eq!(report.region_files_written.len(), 4);
    assert!(report.installed_dir.is_none());
    validate_export_modops(&report.assets_xml).expect("exported assets.xml is valid ModOps");
    // Region strings / irrigation from the backend FERTSAVE.
    assert_eq!(report.region_strings[0], "Colony01");
    assert_eq!(report.region_strings[2], "Moderate");
    assert_eq!(report.region_strings[13], "Arctic;Africa");
    assert_eq!(report.region_strings[14], "Africa");
    assert!(!report.irrigation[14], "Africa flax is now plain");
    assert!(report.irrigation[19], "Africa hibiscus still irrigation");
    assert!(report.irrigation[15], "Africa tef still irrigation");
    // PACKMOD wrapper: one ModOps document with START/END markers for the
    // four region files (alphabetical) and the farm fix.
    let xml = &report.assets_xml;
    assert!(xml.starts_with("<?xml version=\"1.0\"?>\r\n<ModOps>\r\n"));
    let start_farmfix = xml.find("<!-- START 000000 [FarmFix].xml -->").unwrap();
    let start_old = xml.find("<!-- START 5000000 ").unwrap();
    let start_enbesa = xml.find("<!-- START 114327 [Enbesa].xml -->").unwrap();
    // _FILELISTTOARRAY sorts the *.xml names alphabetically: 000000, 114327,
    // 160001, 5000000, 5000001.
    assert!(start_farmfix < start_enbesa && start_enbesa < start_old);
    assert!(xml.contains("<!-- END 114327 [Enbesa].xml -->"));
    assert_eq!(xml.matches("<ModOps>").count(), 1);
    // Farm fix contents: removed Old World potato still emits 1010273 with
    // Colony01; flax field 114490 (row 14) is now RequiresIrrigation=0;
    // hibiscus field 114488 (row 19) stays 1; comments carry TEXTFORID names.
    assert!(xml.contains("<!-- Potato Field -->"), "{xml}");
    assert!(xml.contains("<AssociatedRegions>Moderate;Colony01;Africa;Arctic</AssociatedRegions>"));
    let flax = xml.find("<ModOp GUID=\"114490\" Type=\"add\" Path=\"/Values\">\r\n    <ModuleIrrigation>\r\n      <BoostedByIrrigation>").unwrap();
    let flax_block = &xml[flax..flax + 420];
    assert!(
        flax_block.contains("<BoostedByIrrigation>0</BoostedByIrrigation>")
            && flax_block.contains("<RequiresIrrigation>0</RequiresIrrigation>"),
        "{flax_block}"
    );
    let hibiscus = xml.find("<ModOp GUID=\"114488\" Type=\"add\" Path=\"/Values\">\r\n    <ModuleIrrigation>\r\n      <BoostedByIrrigation>").unwrap();
    let hibiscus_block = &xml[hibiscus..hibiscus + 420];
    assert!(
        hibiscus_block.contains("<BoostedByIrrigation>1</BoostedByIrrigation>")
            && hibiscus_block.contains("<RequiresIrrigation>1</RequiresIrrigation>"),
        "{hibiscus_block}"
    );
    // Working folder was patched in place.
    let old_world_file = std::fs::read_to_string(work_dir.join("5000000 [Die Alte Welt].xml"))
        .expect("old world work file");
    assert!(!old_world_file.contains("<Fertility>1010569</Fertility>"));
    let new_world_file = std::fs::read_to_string(work_dir.join("5000001 [Die Neue Welt].xml"))
        .expect("new world work file");
    assert!(new_world_file.contains("<Fertility>1010569</Fertility>"));
    let enbesa_file =
        std::fs::read_to_string(work_dir.join("114327 [Enbesa].xml")).expect("enbesa work file");
    assert!(enbesa_file.contains("<Fertility>114236</Fertility>"));
    let farm_fix_file = std::fs::read_to_string(work_dir.join("000000 [FarmFix].xml")).unwrap();
    assert!(farm_fix_file.contains("<ModOp GUID=\"114490\" Type=\"add\" Path=\"/Values\">"));
    // Packaged mod folder.
    let packaged_assets = new_mods.join("_0fert_Test Fertility").join(ASSETS);
    assert_eq!(
        std::fs::read_to_string(&packaged_assets).expect("packaged assets"),
        report.assets_xml
    );
    let tag = std::fs::read_to_string(new_mods.join("_0fert_Test Fertility").join("modtool.tag"))
        .expect("modtool.tag");
    assert_eq!(tag, report.tag_text);
    assert!(tag.starts_with("[ModTool]\r\nFertility settings\r\n\r\nGUIDs used:\r\n"));

    // Overwrite prompt declined: Ok(None), existing package untouched.
    let before = std::fs::read(&packaged_assets).unwrap();
    assert!(
        dialog
            .save_mod("Test Fertility", false)
            .expect("declined overwrite")
            .is_none()
    );
    assert_eq!(std::fs::read(&packaged_assets).unwrap(), before);
    // Overwrite confirmed: package rebuilt.
    let second = dialog
        .save_mod("Test Fertility", true)
        .expect("overwrite")
        .expect("report");
    assert_eq!(second.package_name, "_0fert_Test Fertility");
    // AUTOINSTALL: copy the saved package (currently "Test Fertility") to
    // <game>\mods\<package>.
    let installed = dialog.install_saved().expect("install");
    assert_eq!(installed, game_mods.join("_0fert_Test Fertility"));
    assert!(installed.join(ASSETS).is_file());
    assert!(installed.join("modtool.tag").is_file());
    assert_eq!(
        dialog
            .last_save
            .as_ref()
            .and_then(|r| r.installed_dir.clone()),
        Some(installed.clone())
    );

    // Name already carrying the 0fert_ prefix is not prefixed twice.
    let prefixed = dialog
        .save_mod("0fert_Already", true)
        .expect("prefixed")
        .expect("report");
    assert_eq!(prefixed.mod_name, "0fert_Already");
    assert_eq!(prefixed.package_name, "_0fert_Already");
    assert!(new_mods.join("_0fert_Already").join(ASSETS).is_file());

    // FERTRESTORE + FERTUPDATE via $BTRESTOREALLFRT: back to the template.
    dialog.set_check(0, 0, FertilityCheck::Unchecked);
    send_command(&mut dialog, "$BTRESTOREALLFRT");
    assert_eq!(dialog.check_state(0, 0), FertilityCheck::Checked);
    assert_eq!(dialog.check_state(3, 14), FertilityCheck::Irrigation);
    let restored_old_world =
        std::fs::read_to_string(work_dir.join("5000000 [Die Alte Welt].xml")).unwrap();
    assert!(restored_old_world.contains("<Fertility>1010569</Fertility>"));

    // SEPMODLOAD("0fert"): list choices and import the saved package.
    let choices = dialog.list_import_choices();
    assert_eq!(
        choices,
        vec!["Already".to_owned(), "Test Fertility".to_owned()]
    );
    assert!(dialog.import_mod("Missing").is_err());
    dialog.import_mod("Test Fertility").expect("import");
    assert_eq!(dialog.last_import.as_deref(), Some("Test Fertility"));
    // Extracted region files + farm fix replace the working folder and
    // FERTUPDATE reflects the packaged checkbox states.
    assert!(!work_dir.join("data").exists());
    assert_eq!(dialog.check_state(0, 0), FertilityCheck::Unchecked);
    assert_eq!(dialog.check_state(1, 0), FertilityCheck::Checked);
    assert_eq!(dialog.check_state(3, 13), FertilityCheck::Checked);
    assert_eq!(dialog.check_state(3, 14), FertilityCheck::Checked);
    assert_eq!(dialog.check_state(3, 15), FertilityCheck::Irrigation);
    assert_eq!(dialog.check_state(3, 19), FertilityCheck::Irrigation);
    let imported_old_world =
        std::fs::read_to_string(work_dir.join("5000000 [Die Alte Welt].xml")).unwrap();
    assert!(!imported_old_world.contains("<Fertility>1010569</Fertility>"));
    let imported_farm_fix = std::fs::read_to_string(work_dir.join("000000 [FarmFix].xml")).unwrap();
    // The last `add ModuleIrrigation` ModOp for 114490 is the full one.
    let flax = imported_farm_fix
        .rfind("<ModOp GUID=\"114490\" Type=\"add\" Path=\"/Values\">")
        .expect("flax block in imported farm fix");
    let flax_block = imported_farm_fix[flax..(flax + 420).min(imported_farm_fix.len())].to_owned();
    assert!(
        flax_block.contains("<BoostedByIrrigation>0</BoostedByIrrigation>")
            && flax_block.contains("<RequiresIrrigation>0</RequiresIrrigation>"),
        "{flax_block}"
    );

    // $BTRESTOREFRT button: no choice queued → prompt request; queued choice
    // imports; queued save name + overwrite + install answers save + install.
    dialog.queued_import_choice = None;
    send_command(&mut dialog, "$BTRESTOREFRT");
    assert!(
        dialog
            .last_notice
            .as_deref()
            .is_some_and(|notice| notice.starts_with("Import prompt requested: ")),
        "{:?}",
        dialog.last_notice
    );
    dialog.queued_import_choice = Some("Test Fertility".to_owned());
    send_command(&mut dialog, "$BTRESTOREFRT");
    assert_eq!(dialog.last_import.as_deref(), Some("Test Fertility"));

    dialog.queued_mod_name = Some("Event Mod".to_owned());
    dialog.queued_overwrite_confirm = Some(true);
    dialog.queued_install_answer = Some(true);
    send_command(&mut dialog, "$BTSAVEFRT");
    let event_report = dialog.last_save.clone().expect("event save");
    assert_eq!(event_report.mod_name, "0fert_Event Mod");
    assert_eq!(event_report.package_name, "_0fert_Event Mod");
    assert!(new_mods.join("_0fert_Event Mod").join(ASSETS).is_file());
    assert!(game_mods.join("_0fert_Event Mod").join(ASSETS).is_file());
    assert_eq!(
        event_report.installed_dir,
        Some(game_mods.join("_0fert_Event Mod"))
    );
    assert!(
        dialog
            .last_notice
            .as_deref()
            .is_some_and(|notice| notice.starts_with("Success.")),
        "{:?}",
        dialog.last_notice
    );
    // Declining overwrite from the button keeps the folder.
    dialog.queued_mod_name = Some("Event Mod".to_owned());
    dialog.queued_overwrite_confirm = Some(false);
    dialog.queued_install_answer = None;
    let campaign_before = std::fs::read(new_mods.join("_0fert_Event Mod").join(ASSETS)).unwrap();
    send_command(&mut dialog, "$BTSAVEFRT");
    assert_eq!(
        std::fs::read(new_mods.join("_0fert_Event Mod").join(ASSETS)).unwrap(),
        campaign_before
    );
    assert!(!dialog.done);
    drop(dialog);
}

#[test]
fn fertility_dialog_blocking_loop_closes_and_reenables_parent() {
    let dir = tempfile::tempdir().expect("tempdir");
    let texts_dir = dir.path().join("texts");
    write_texts(&texts_dir);
    let res = resources(&texts_dir);
    let parent = parent_window(&res);
    // $G_DESATURATE_VALUE = -50: DESATURATEGUI_ON($PARENT, -50) (58708).
    set_desaturation_override(Some(-50));
    let parent_raw = parent.hwnd as isize;

    // Esc closes the blocking loop.
    let dialog = FertilityDialog::open(
        &res,
        options(parent.hwnd, Lang::English, layout(dir.path())),
    )
    .expect("fertility dialog");
    let hwnd = dialog.form.hwnd as isize;
    let poster = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(80));
        let status = active_desaturation(parent_raw as HWND)
            .expect("fertility desaturation active during the modal loop");
        assert_eq!(status.parent, parent_raw as HWND);
        assert_eq!((status.saturation, status.step), (-50, -20));
        unsafe {
            PostMessageW(hwnd as HWND, WM_KEYDOWN, VK_ESCAPE as usize, 0);
        }
    });
    dialog.run();
    poster.join().unwrap();
    assert!(parent.is_enabled(), "parent re-enabled after modal loop");
    assert!(
        active_desaturation(parent.hwnd).is_none(),
        "fertility desaturation released"
    );

    // WM_CLOSE closes the blocking loop too.
    let dialog = FertilityDialog::open(
        &res,
        options(parent.hwnd, Lang::English, layout(dir.path())),
    )
    .expect("fertility dialog");
    let hwnd = dialog.form.hwnd as isize;
    let poster = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(80));
        let status = active_desaturation(parent_raw as HWND)
            .expect("fertility desaturation active during the modal loop");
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

    // Non-blocking close event and $BTCANCELFRT.
    let mut dialog = FertilityDialog::open(
        &res,
        options(parent.hwnd, Lang::English, layout(dir.path())),
    )
    .expect("fertility dialog");
    assert!(dialog.handle_event(UiEvent::Close {
        window: dialog.form.hwnd as isize,
    }));
    assert!(dialog.done);
    let mut dialog = FertilityDialog::open(
        &res,
        options(parent.hwnd, Lang::English, layout(dir.path())),
    )
    .expect("fertility dialog");
    assert!(send_command(&mut dialog, "$BTCANCELFRT"));
    assert!(dialog.done);
}
