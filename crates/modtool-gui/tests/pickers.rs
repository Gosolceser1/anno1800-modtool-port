//! Native picker / helper dialog tests (real Win32 windows + synthetic UI
//! events): QUICKFROMDICT (F07), FILEDLG (F08), GETOBJECTPERCENT (F19),
//! GETOBJECTREPLACE (F20), STRING_TO_BINARY (F22), GETSESSIONNAME (F62).

use std::collections::BTreeMap;
use std::fs;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GetClassNameW, GetWindow, GetWindowRect, IsWindowVisible, PostMessageW,
    SendMessageW, WM_CLOSE,
};

use modtool_features::editors_objects::{
    CraftableCost, GoodConsumption, ObjectPercent, ObjectReplace, ReplaceInput,
};
use modtool_features::worldmap::{
    NewSessionSelection, SessionNameCatalog, SessionRegion, WorldMapLayout, new_session_fill,
    random_session_name,
};
use modtool_gui::dialogs::{active_desaturation, set_desaturation_override};
use modtool_gui::form::{Kind, Lang, WindowSpec};
use modtool_gui::native::{CreateOptions, NativeForm, UiEvent, inspect};
use modtool_gui::pickers::{
    FileDlgDialog, FileDlgOptions, ObjectPercentDialog, ObjectPercentOptions, ObjectReplaceDialog,
    ObjectReplaceOptions, QuickFromDictDialog, QuickFromDictOptions, SessionNameDialog,
    SessionNameOptions, StringToBinaryDialog, binary_hex_to_string, file_dlg, get_object_percent,
    get_object_replace, get_session_name, quick_dict, quick_from_dict, refresh_workspaces,
    string_to_binary_hex,
};
use modtool_gui::resources::Resources;
use modtool_gui::texts::GameTexts;

fn resources() -> Resources {
    Resources::discover(None, None, None, None, None)
}

fn entries(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

fn synthetic_texts(pairs: &[(&str, &str)]) -> GameTexts {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("texts_test.xml");
    let mut xml = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?><TextExport><Texts>");
    for (guid, text) in pairs {
        xml.push_str(&format!(
            "<Text><GUID>{guid}</GUID><Text>{text}</Text></Text>"
        ));
    }
    xml.push_str("</Texts></TextExport>");
    fs::write(&path, xml).expect("write texts");
    GameTexts::load(&path).expect("load synthetic texts")
}

fn command(window: isize, id: u32) -> UiEvent {
    UiEvent::Command {
        window,
        id,
        code: 0,
    }
}

fn key(window: isize, vk: u32) -> UiEvent {
    UiEvent::Key {
        vk,
        ctrl: false,
        window,
    }
}

fn notify(window: isize, id: u32, code: i32) -> UiEvent {
    UiEvent::Notify {
        window,
        id,
        code: code as u32,
    }
}

fn click(form: &NativeForm, var: &str) -> UiEvent {
    let id = form.control_id_for_var(var).expect("control var exists");
    command(form.hwnd as isize, id)
}

fn list_notify(form: &NativeForm, var: &str, code: i32) -> UiEvent {
    let id = form.control_id_for_var(var).expect("list var exists");
    notify(form.hwnd as isize, id, code)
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

/// `BM_GETIMAGE` bitmap handle of a button (0 = no image).
fn button_image(form: &NativeForm, var: &str) -> isize {
    let hwnd = form.hwnd_by_var(var).expect("button hwnd exists");
    unsafe {
        SendMessageW(
            hwnd, 0x00F6, /* BM_GETIMAGE */
            0,      /* IMAGE_BITMAP */
            0,
        )
    }
}

/// Minimal valid 1×1 24-bit BMP (decoded regardless of the `.png` extension by
/// the magic-byte-sniffing `image` reader used by `NativeForm::set_image`).
fn one_pixel_bmp() -> Vec<u8> {
    let mut data = Vec::new();
    data.extend_from_slice(b"BM");
    data.extend_from_slice(&58u32.to_le_bytes());
    data.extend_from_slice(&0u32.to_le_bytes());
    data.extend_from_slice(&54u32.to_le_bytes());
    data.extend_from_slice(&40u32.to_le_bytes());
    data.extend_from_slice(&1i32.to_le_bytes());
    data.extend_from_slice(&1i32.to_le_bytes());
    data.extend_from_slice(&1u16.to_le_bytes());
    data.extend_from_slice(&24u16.to_le_bytes());
    data.extend_from_slice(&0u32.to_le_bytes());
    data.extend_from_slice(&4u32.to_le_bytes());
    data.extend_from_slice(&[0u8; 16]);
    data.extend_from_slice(&[0x00, 0x00, 0xFF, 0x00]);
    assert_eq!(data.len(), 58);
    data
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

// ===========================================================================
// F07 QUICKFROMDICT
// ===========================================================================

#[test]
fn quick_from_dict_selection_mode_sorts_rows_and_accepts() {
    let texts = GameTexts::default();
    let items = entries(&["300", "100", "200", "100", ""]);
    let options = QuickFromDictOptions {
        title0: "Multiple entries",
        title1: "Choose an object",
        choices: &items,
        numsel: 1,
        checkboxes: 0,
        width: 400,
        height: 400,
        sort: true,
        show_regions: 0,
        single: 1,
        texts: &texts,
        region_of: None,
        template_of: None,
        is_mod_file: None,
    };
    let mut dialog =
        QuickFromDictDialog::open(&resources(), Lang::English, std::ptr::null_mut(), &options)
            .expect("QUICKFROMDICT window is created");
    let form = &dialog.form;
    assert!(form.is_visible());
    // Titles, tooltips and button captions (45440–45484).
    assert_eq!(form.text("$QTITLE0"), "Multiple entries");
    assert_eq!(form.text("$QTITLE1"), "Choose an object");
    assert_eq!(form.text("$OK"), "OK");
    assert_eq!(form.text("$CANCEL"), "Cancel");
    assert!(dialog.ok_enabled());
    assert!(form.is_enabled_var("$OK"));
    // Window 400×400; CREATEFRAME chrome + 2 labels + list + 2 buttons.
    let counts = class_counts(form);
    assert_eq!(
        counts.get("Static").copied(),
        Some(6),
        "4 frame pics + 2 labels"
    );
    assert_eq!(counts.get("Button").copied(), Some(2));
    assert_eq!(counts.get("SysListView32").copied(), Some(1));
    assert_eq!(
        counts.get("SysHeader32").copied(),
        Some(1),
        "ListView header column"
    );
    assert_eq!(inspect::children(form.hwnd).len(), 10);
    assert_eq!(rel_rect(form, "$QTITLE0"), (16, 8, 368, 24));
    assert_eq!(rel_rect(form, "$QTITLE1"), (16, 28, 368, 16));
    assert_eq!(rel_rect(form, "$QPICKLIST2"), (16, 56, 368, 292));
    // single=1: OK sits at (W-160)/2, CANCEL at W/2+16 (45456–45459).
    assert_eq!(rel_rect(form, "$OK"), (120, 360, 64, 24));
    assert_eq!(rel_rect(form, "$CANCEL"), (216, 360, 64, 24));
    // Duplicate "100" and the empty entry are skipped; LVS_SORTASCENDING
    // orders the rows by the Name column.
    assert_eq!(form.listview_count("$QPICKLIST2"), 3);
    let rows: Vec<(String, String)> = (0..3)
        .map(|row| {
            (
                form.listview_cell("$QPICKLIST2", row, 0),
                form.listview_cell("$QPICKLIST2", row, 1),
            )
        })
        .collect();
    assert_eq!(
        rows,
        vec![
            ("100".to_owned(), "100".to_owned()),
            ("200".to_owned(), "200".to_owned()),
            ("300".to_owned(), "300".to_owned()),
        ]
    );
    // Selection mode ($CHECKBOXES = 0): OK starts enabled; a click on the
    // list only refreshes state, OK collects the selected row's GUID column.
    dialog.form.listview_select("$QPICKLIST2", 2);
    assert!(!dialog.handle_event(list_notify(&dialog.form, "$QPICKLIST2", -2))); // NM_CLICK
    assert!(!dialog.done);
    assert!(dialog.handle_event(click(&dialog.form, "$OK")));
    assert!(dialog.done && dialog.accepted);
    assert_eq!(dialog.result.as_deref(), Some("300"));
    drop(dialog);

    // A double-click on the list accepts the selected row in selection mode
    // (45547–45550).
    let mut dialog =
        QuickFromDictDialog::open(&resources(), Lang::English, std::ptr::null_mut(), &options)
            .unwrap();
    dialog.form.listview_select("$QPICKLIST2", 0);
    assert!(dialog.handle_event(list_notify(&dialog.form, "$QPICKLIST2", -3))); // NM_DBLCLK
    assert!(dialog.done && dialog.accepted);
    assert_eq!(dialog.result.as_deref(), Some("100"));
    drop(dialog);

    // OK click and cancel paths.
    let mut dialog =
        QuickFromDictDialog::open(&resources(), Lang::English, std::ptr::null_mut(), &options)
            .unwrap();
    dialog.form.listview_select("$QPICKLIST2", 1);
    assert!(dialog.handle_event(click(&dialog.form, "$OK")));
    assert!(dialog.done && dialog.accepted);
    assert_eq!(dialog.result.as_deref(), Some("200"));
    drop(dialog);

    for cancel_event in [
        UiEvent::Close { window: 0 },
        UiEvent::Key {
            vk: 0x1B,
            ctrl: false,
            window: 0,
        },
        UiEvent::ContextMenu {
            window: 0,
            target: 0,
        },
    ] {
        let mut dialog =
            QuickFromDictDialog::open(&resources(), Lang::English, std::ptr::null_mut(), &options)
                .unwrap();
        let hwnd = dialog.form.hwnd as isize;
        let event = match cancel_event {
            UiEvent::Close { .. } => UiEvent::Close { window: hwnd },
            UiEvent::Key { vk, ctrl, .. } => UiEvent::Key {
                vk,
                ctrl,
                window: hwnd,
            },
            UiEvent::ContextMenu { target, .. } => UiEvent::ContextMenu {
                window: hwnd,
                target,
            },
            other => other,
        };
        assert!(dialog.handle_event(event));
        assert!(dialog.done && !dialog.accepted);
        assert_eq!(dialog.result, None);
    }
}

#[test]
fn quick_from_dict_checkbox_mode_counts_exact_rows() {
    let texts = GameTexts::default();
    let items = entries(&["101", "102", "103"]);
    let mut options = QuickFromDictOptions::new(&texts);
    options.title0 = "Choose two";
    options.title1 = "subtitle";
    options.choices = &items;
    options.numsel = 2;
    options.sort = false;
    let mut dialog =
        QuickFromDictDialog::open(&resources(), Lang::English, std::ptr::null_mut(), &options)
            .expect("checkbox QUICKFROMDICT window is created");
    let hwnd = dialog.form.hwnd as isize;
    // $OK disabled at creation (45476) and while the checked count differs.
    assert!(!dialog.ok_enabled());
    assert!(!dialog.form.is_enabled_var("$OK"));
    dialog.form.listview_set_checked("$QPICKLIST2", 0, true);
    assert!(!dialog.handle_event(list_notify(&dialog.form, "$QPICKLIST2", -101))); // LVN_ITEMCHANGED
    assert!(!dialog.ok_enabled());
    dialog.form.listview_set_checked("$QPICKLIST2", 1, true);
    assert!(!dialog.handle_event(list_notify(&dialog.form, "$QPICKLIST2", -101)));
    assert!(dialog.ok_enabled());
    assert!(dialog.form.is_enabled_var("$OK"));
    // Recompute fix: the old $CC accumulated across events; unchecking one row
    // must disable $OK again.
    dialog.form.listview_set_checked("$QPICKLIST2", 0, false);
    assert!(!dialog.handle_event(list_notify(&dialog.form, "$QPICKLIST2", -101)));
    assert!(!dialog.ok_enabled());
    assert!(!dialog.form.is_enabled_var("$OK"));
    assert!(!dialog.handle_event(key(hwnd, 0x0D))); // Enter does not accept
    assert!(!dialog.done);
    assert!(!dialog.handle_event(click(&dialog.form, "$OK")));
    // Checkbox mode ignores list double-clicks (only $CHECKBOXES = 0 accepts).
    assert!(!dialog.handle_event(list_notify(&dialog.form, "$QPICKLIST2", -3)));
    assert!(!dialog.done);
    // Three checked rows are too many; unchecking row 1 leaves rows 0 and 2 ->
    // exact count 2 -> Enter accepts both in list order.
    dialog.form.listview_set_checked("$QPICKLIST2", 0, true);
    dialog.form.listview_set_checked("$QPICKLIST2", 2, true);
    assert!(!dialog.handle_event(list_notify(&dialog.form, "$QPICKLIST2", -101)));
    assert!(!dialog.ok_enabled(), "row 1 is still checked: 3 of 2");
    dialog.form.listview_set_checked("$QPICKLIST2", 1, false);
    assert!(!dialog.handle_event(list_notify(&dialog.form, "$QPICKLIST2", -101)));
    assert!(dialog.ok_enabled());
    assert!(dialog.handle_event(key(hwnd, 0x0D)));
    assert!(dialog.done && dialog.accepted);
    assert_eq!(dialog.result.as_deref(), Some("101|103"));
    drop(dialog);

    // Read-only branch ($NUMSEL = 0): legacy variable naming 1:1 — $OK is the
    // off-screen "Close" button and $CANCEL is the visible "OK" button.
    let mut options = QuickFromDictOptions::new(&texts);
    options.choices = &items;
    options.numsel = 0;
    options.width = 200;
    options.height = 200;
    options.single = 1;
    let mut dialog =
        QuickFromDictDialog::open(&resources(), Lang::German, std::ptr::null_mut(), &options)
            .unwrap();
    assert_eq!(dialog.form.text("$OK"), "Schließen");
    assert_eq!(dialog.form.text("$CANCEL"), "OK");
    assert_eq!(rel_rect(&dialog.form, "$OK"), (-268, 175, 64, 24));
    assert_eq!(rel_rect(&dialog.form, "$CANCEL"), (68, 160, 64, 24));
    assert!(dialog.ok_enabled());
    assert!(dialog.handle_event(click(&dialog.form, "$CANCEL")));
    assert!(dialog.done && !dialog.accepted && dialog.result.is_none());
    drop(dialog);

    let mut dialog =
        QuickFromDictDialog::open(&resources(), Lang::English, std::ptr::null_mut(), &options)
            .unwrap();
    // $OK = "Close": returns the collected rows (checked rows since
    // $CHECKBOXES defaults to 1, none can be checked -> empty string).
    dialog.form.listview_select("$QPICKLIST2", 0);
    assert!(dialog.handle_event(click(&dialog.form, "$OK")));
    assert!(dialog.done && dialog.accepted);
    assert_eq!(dialog.result.as_deref(), Some(""));
}

#[test]
fn quick_from_dict_regions_templates_and_german_captions() {
    let texts = synthetic_texts(&[
        ("100", "Old"),
        ("200", "New"),
        ("900", "Nine Hundred"),
        ("1400000001", "Mod Thing"),
    ]);
    let items = entries(&["100", "200", "900", "1400000001", "100", ""]);
    let region = |guid: &str| match guid {
        "100" | "900" => "Old World".to_owned(),
        "200" => "New World".to_owned(),
        "1400000001" => "Arctic".to_owned(),
        _ => String::new(),
    };
    let template = |guid: &str| match guid {
        "1400000001" => "ProductionChain".to_owned(),
        "900" => "ConstructionCategory".to_owned(),
        _ => "Product".to_owned(),
    };
    let is_mod = |guid: &str| guid == "900" || guid == "1400000001";

    // $SHOWREGIONS = 1: "TEXTFORID (Region)" and "(Region, Mod)" rows with the
    // original/mod-range background decision (45500–45506).
    let options = QuickFromDictOptions {
        title0: "Multiple entries",
        title1: "",
        choices: &items,
        numsel: 1,
        checkboxes: 0,
        width: 500,
        height: 320,
        sort: false,
        show_regions: 1,
        single: 0,
        texts: &texts,
        region_of: Some(&region),
        template_of: Some(&template),
        is_mod_file: Some(&is_mod),
    };
    let dialog =
        QuickFromDictDialog::open(&resources(), Lang::English, std::ptr::null_mut(), &options)
            .expect("show-regions QUICKFROMDICT window is created");
    let form = &dialog.form;
    assert_eq!(form.listview_count("$QPICKLIST2"), 4);
    assert_eq!(form.listview_cell("$QPICKLIST2", 0, 0), "Old (Old World)");
    assert_eq!(form.listview_cell("$QPICKLIST2", 0, 1), "100");
    assert_eq!(form.listview_cell("$QPICKLIST2", 1, 0), "New (New World)");
    assert_eq!(
        form.listview_cell("$QPICKLIST2", 2, 0),
        "Nine Hundred (Old World, Mod)"
    );
    assert_eq!(form.listview_cell("$QPICKLIST2", 2, 1), "900");
    assert_eq!(
        form.listview_cell("$QPICKLIST2", 3, 0),
        "Mod Thing (Arctic, Mod)"
    );
    assert_eq!(form.listview_cell("$QPICKLIST2", 3, 1), "1400000001");
    // Original-range GUID (< 1400000000) vs mod-range GUID colour decision.
    assert_eq!(dialog.row_background(0), None);
    assert_eq!(dialog.row_background(1), None);
    assert_eq!(dialog.row_background(2), Some(15_790_208));
    assert_eq!(dialog.row_background(3), Some(8_450_176));
    // The same colours are painted on the real ListView rows.
    assert_eq!(form.listview_row_color("$QPICKLIST2", 0), None);
    assert_eq!(form.listview_row_color("$QPICKLIST2", 1), None);
    assert_eq!(form.listview_row_color("$QPICKLIST2", 2), Some(15_790_208));
    assert_eq!(form.listview_row_color("$QPICKLIST2", 3), Some(8_450_176));
    // List handle is focused; window controls are real children (+ header).
    assert_eq!(inspect::children(form.hwnd).len(), 10);
    drop(dialog);

    // Sorted list ($SORT = 1 → LVS_SORTASCENDING): colours follow the GUID
    // column after the ListView re-sorted the rows.
    let sorted = QuickFromDictDialog::open(
        &resources(),
        Lang::English,
        std::ptr::null_mut(),
        &QuickFromDictOptions {
            title0: "Multiple entries",
            title1: "",
            choices: &items,
            numsel: 1,
            checkboxes: 0,
            width: 500,
            height: 320,
            sort: true,
            show_regions: 1,
            single: 0,
            texts: &texts,
            region_of: Some(&region),
            template_of: Some(&template),
            is_mod_file: Some(&is_mod),
        },
    )
    .expect("sorted show-regions QUICKFROMDICT window is created");
    let sorted_colours: Vec<Option<u32>> = (0..4)
        .map(|row| sorted.form.listview_row_color("$QPICKLIST2", row))
        .collect();
    let sorted_backgrounds: Vec<Option<u32>> =
        (0..4).map(|row| sorted.row_background(row)).collect();
    assert_eq!(sorted_colours, sorted_backgrounds);
    assert_eq!(
        sorted_colours,
        vec![Some(8_450_176), None, Some(15_790_208), None],
        "sorted rows: Mod Thing, New, Nine Hundred, Old"
    );
    drop(sorted);

    // $SHOWREGIONS = 2: Name|GUID|Template|Region with translucent selection
    // mode (callers pass $NUMSEL = -1, $CHECKBOXES = 0, 540×420).
    let options = QuickFromDictOptions {
        title0: "Multiple entries",
        title1: "Choose an object",
        choices: &items,
        numsel: -1,
        checkboxes: 0,
        width: 540,
        height: 420,
        sort: false,
        show_regions: 2,
        single: 0,
        texts: &texts,
        region_of: Some(&region),
        template_of: Some(&template),
        is_mod_file: Some(&is_mod),
    };
    let mut dialog =
        QuickFromDictDialog::open(&resources(), Lang::English, std::ptr::null_mut(), &options)
            .expect("4-column QUICKFROMDICT window is created");
    let form = &dialog.form;
    assert_eq!(form.listview_count("$QPICKLIST2"), 4);
    let rows: Vec<Vec<String>> = (0..4)
        .map(|row| {
            (0..4)
                .map(|column| form.listview_cell("$QPICKLIST2", row, column))
                .collect()
        })
        .collect();
    assert_eq!(
        rows,
        vec![
            vec![
                "Old".to_owned(),
                "100".to_owned(),
                "Product".to_owned(),
                "Old World".to_owned()
            ],
            vec![
                "New".to_owned(),
                "200".to_owned(),
                "Product".to_owned(),
                "New World".to_owned()
            ],
            vec![
                "Nine Hundred".to_owned(),
                "900".to_owned(),
                "ConstructionCategory".to_owned(),
                "Old World".to_owned()
            ],
            vec![
                "Mod Thing".to_owned(),
                "1400000001".to_owned(),
                "ProductionChain".to_owned(),
                "Arctic".to_owned()
            ],
        ]
    );
    assert!(dialog.ok_enabled());
    assert_eq!(form.text("$OK"), "OK");
    assert_eq!(form.text("$CANCEL"), "Cancel");
    form.listview_select("$QPICKLIST2", 2);
    assert!(dialog.handle_event(click(form, "$OK")));
    assert_eq!(dialog.result.as_deref(), Some("900"));
    drop(dialog);

    // German captions for tooltips/buttons on a normal branch.
    let options = QuickFromDictOptions {
        title0: "Mehrere Einträge",
        title1: "",
        choices: &items,
        numsel: 1,
        checkboxes: 0,
        width: 400,
        height: 300,
        sort: false,
        show_regions: 0,
        single: 0,
        texts: &texts,
        region_of: None,
        template_of: None,
        is_mod_file: None,
    };
    let dialog =
        QuickFromDictDialog::open(&resources(), Lang::German, std::ptr::null_mut(), &options)
            .unwrap();
    assert_eq!(dialog.form.text("$CANCEL"), "Abbruch");
    assert_eq!(dialog.form.text("$OK"), "OK");
    assert_eq!(dialog.form.listview_count("$QPICKLIST2"), 4);
}

// ===========================================================================
// F08 FILEDLG / REFRESHWORKSPACES
// ===========================================================================

#[test]
fn refresh_workspaces_filters_files_and_sorts() {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("a.wsp"), "a").unwrap();
    fs::write(dir.path().join("B.WSP"), "b").unwrap();
    fs::write(dir.path().join("notes.txt"), "n").unwrap();
    fs::create_dir(dir.path().join("folder.wsp")).unwrap();
    assert_eq!(
        refresh_workspaces(dir.path(), "*.wsp"),
        vec!["a.wsp".to_owned(), "B.WSP".to_owned()]
    );
    assert_eq!(
        refresh_workspaces(dir.path(), "*"),
        vec![
            "a.wsp".to_owned(),
            "B.WSP".to_owned(),
            "notes.txt".to_owned()
        ]
    );
    assert_eq!(
        refresh_workspaces(dir.path(), "?.wsp"),
        vec!["a.wsp".to_owned(), "B.WSP".to_owned()]
    );
    assert_eq!(
        refresh_workspaces(dir.path(), "a.*"),
        vec!["a.wsp".to_owned()]
    );
    assert!(refresh_workspaces(&dir.path().join("missing"), "*.wsp").is_empty());
}

#[test]
fn file_dlg_populates_workspace_and_handles_all_actions() {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("a.wsp"), "a").unwrap();
    fs::write(dir.path().join("B.WSP"), "b").unwrap();
    fs::write(dir.path().join("notes.txt"), "n").unwrap();
    let folder = format!("{}\\", dir.path().display());
    let options = FileDlgOptions {
        title: "Save workspace",
        folder: &folder,
        filter: "*.wsp",
        must_exist: false,
    };
    let mut dialog =
        FileDlgDialog::open(&resources(), Lang::English, std::ptr::null_mut(), &options)
            .expect("FILEDLG window is created");
    let form = &dialog.form;
    assert!(form.is_visible());
    assert_eq!(form.text("$LTITLE"), "Save workspace");
    assert_eq!(form.text("$INPUT"), "");
    assert_eq!(form.text("$BT_OK"), "OK");
    assert_eq!(form.text("$BT_DELETE"), "Delete");
    assert_eq!(form.text("$BT_CANCEL"), "Cancel");
    // Source geometry (45624–45643).
    assert_eq!(rel_rect(form, "$LTITLE"), (16, 16, 368, 24));
    assert_eq!(rel_rect(form, "$INPUT"), (16, 44, 368, 24));
    assert_eq!(rel_rect(form, "$LIST"), (16, 72, 368, 222));
    assert_eq!(rel_rect(form, "$BT_OK"), (16, 310, 80, 24));
    assert_eq!(rel_rect(form, "$BT_DELETE"), (160, 310, 80, 24));
    assert_eq!(rel_rect(form, "$BT_CANCEL"), (304, 310, 80, 24));
    let counts = class_counts(form);
    assert_eq!(
        counts.get("Static").copied(),
        Some(5),
        "4 frame pics + title"
    );
    assert_eq!(counts.get("Edit").copied(), Some(1));
    assert_eq!(counts.get("SysListView32").copied(), Some(1));
    assert_eq!(
        counts.get("SysHeader32").copied(),
        Some(1),
        "ListView header"
    );
    assert_eq!(counts.get("Button").copied(), Some(3));
    assert_eq!(inspect::children(form.hwnd).len(), 11);
    // REFRESHWORKSPACES populated the filtered, sorted file list.
    assert_eq!(form.listview_count("$LIST"), 2);
    assert_eq!(form.listview_cell("$LIST", 0, 0), "a.wsp");
    assert_eq!(form.listview_cell("$LIST", 1, 0), "B.WSP");
    // Single click (NM_CLICK -> $IDDBLCLK = 2) copies the selected name into
    // $INPUT; double-click ($IDDBLCLK = 1) returns $FOLDER & name at once.
    dialog.form.listview_select("$LIST", 1);
    assert!(!dialog.handle_event(list_notify(&dialog.form, "$LIST", -2)));
    assert_eq!(dialog.form.text("$INPUT"), "B.WSP");
    assert!(!dialog.done);
    // Double-click on a fresh dialog with row 0 selected.
    let mut dbl =
        FileDlgDialog::open(&resources(), Lang::English, std::ptr::null_mut(), &options).unwrap();
    dbl.form.listview_select("$LIST", 0);
    assert!(dbl.handle_event(list_notify(&dbl.form, "$LIST", -3)));
    assert!(dbl.done && dbl.accepted);
    assert_eq!(dbl.result, Some(format!("{folder}a.wsp")));
    assert_eq!(dbl.form.listview_cell("$LIST", 0, 0), "a.wsp");
    drop(dbl);

    // OK: empty input keeps the dialog open (45665–45671); non-empty returns
    // $FOLDER & input. (Clear the name copied by the single click above.)
    dialog.form.set_text("$INPUT", "");
    assert!(!dialog.handle_event(click(&dialog.form, "$BT_OK")));
    assert!(!dialog.done);
    assert!(!dialog.handle_event(key(dialog.form.hwnd as isize, 0x0D)));
    dialog.form.set_text("$INPUT", "new.wsp");
    assert!(dialog.handle_event(click(&dialog.form, "$BT_OK")));
    assert!(dialog.done && dialog.accepted);
    assert_eq!(dialog.result, Some(format!("{folder}new.wsp")));
    drop(dialog);

    // Enter = OK on a fresh dialog; Enter on empty input stays open.
    let mut dialog =
        FileDlgDialog::open(&resources(), Lang::English, std::ptr::null_mut(), &options).unwrap();
    let hwnd = dialog.form.hwnd as isize;
    assert!(!dialog.handle_event(key(hwnd, 0x0D)));
    dialog.form.set_text("$INPUT", "typed.wsp");
    assert!(dialog.handle_event(key(hwnd, 0x0D)));
    assert_eq!(dialog.result, Some(format!("{folder}typed.wsp")));
    drop(dialog);

    // Delete: removes the selected file and refreshes the list (45672–45674).
    let mut dialog =
        FileDlgDialog::open(&resources(), Lang::English, std::ptr::null_mut(), &options).unwrap();
    dialog.form.listview_select("$LIST", 0);
    assert!(!dialog.handle_event(click(&dialog.form, "$BT_DELETE")));
    assert!(!dialog.done);
    assert!(!dir.path().join("a.wsp").exists());
    assert_eq!(dialog.form.listview_count("$LIST"), 1);
    assert_eq!(dialog.form.listview_cell("$LIST", 0, 0), "B.WSP");
    // A second delete without any selection does nothing harmful.
    assert!(!dialog.handle_event(click(&dialog.form, "$BT_DELETE")));
    assert!(dir.path().join("B.WSP").exists());
    drop(dialog);

    // Folder without a trailing separator is normalised for the result.
    fs::write(dir.path().join("a.wsp"), "a").unwrap();
    let plain = dir.path().display().to_string();
    let options = FileDlgOptions {
        title: "Save workspace",
        folder: &plain,
        filter: "*.wsp",
        must_exist: true,
    };
    let mut dialog =
        FileDlgDialog::open(&resources(), Lang::English, std::ptr::null_mut(), &options).unwrap();
    dialog.form.set_text("$INPUT", "x.wsp");
    assert!(dialog.handle_event(click(&dialog.form, "$BT_OK")));
    assert_eq!(dialog.result, Some(format!("{plain}\\x.wsp")));
    drop(dialog);

    // Cancel / Esc / close.
    let mut dialog =
        FileDlgDialog::open(&resources(), Lang::English, std::ptr::null_mut(), &options).unwrap();
    assert!(dialog.handle_event(click(&dialog.form, "$BT_CANCEL")));
    assert!(dialog.done && !dialog.accepted && dialog.result.is_none());
    drop(dialog);
    let mut dialog =
        FileDlgDialog::open(&resources(), Lang::English, std::ptr::null_mut(), &options).unwrap();
    let hwnd = dialog.form.hwnd as isize;
    assert!(dialog.handle_event(key(hwnd, 0x1B)));
    assert!(dialog.done && !dialog.accepted);
    drop(dialog);
    let mut dialog =
        FileDlgDialog::open(&resources(), Lang::German, std::ptr::null_mut(), &options).unwrap();
    assert_eq!(dialog.form.text("$BT_DELETE"), "Löschen");
    assert_eq!(dialog.form.text("$BT_CANCEL"), "Abbruch");
    assert_eq!(dialog.form.text("$LTITLE"), "Save workspace");
    let hwnd = dialog.form.hwnd as isize;
    assert!(dialog.handle_event(UiEvent::Close { window: hwnd }));
    assert!(dialog.done && !dialog.accepted);
}

// ===========================================================================
// F19 GETOBJECTPERCENT
// ===========================================================================

#[test]
fn object_percent_dialog_geometry_picker_and_confirm() {
    let texts = synthetic_texts(&[("1010253", "Cotton"), ("1010223", "Advanced Weapons")]);
    let picker = |filter: &str| -> Option<String> {
        assert_eq!(filter, "#_pProducts");
        Some("1010253".to_owned())
    };
    let options = ObjectPercentOptions {
        filter: "#_pProducts",
        object: "",
        percent: "50",
        show_percent: true,
        texts: &texts,
        object_picker: Some(&picker),
    };
    let mut dialog =
        ObjectPercentDialog::open(&resources(), Lang::English, std::ptr::null_mut(), &options)
            .expect("GETOBJECTPERCENT window is created");
    let form = &dialog.form;
    assert!(form.is_visible());
    assert_eq!(form.text("$LTITLE"), "Pick an object");
    assert_eq!(form.text("$DOBJECT"), "- Select -");
    assert_eq!(form.text("$DPERCENT"), "50");
    assert_eq!(form.text("$LPERCENT"), "%");
    assert_eq!(form.text("$DID"), "");
    assert!(
        !form.is_visible_var("$DID"),
        "$DID is created hidden (55676)"
    );
    assert_eq!(form.text("$_OK"), "OK");
    assert_eq!(form.text("$_NO"), "Cancel");
    // Source geometry (55660–55678).
    assert_eq!(rel_rect(form, "$LTITLE"), (16, 12, 264, 24));
    assert_eq!(rel_rect(form, "$DOBJECT"), (16, 48, 190, 24));
    assert_eq!(rel_rect(form, "$DPERCENT"), (210, 48, 40, 24));
    assert_eq!(rel_rect(form, "$LPERCENT"), (250, 48, 24, 24));
    assert_eq!(rel_rect(form, "$DID"), (-100, -100, 10, 20));
    assert_eq!(rel_rect(form, "$_OK"), (48, 100, 80, 24));
    assert_eq!(rel_rect(form, "$_NO"), (168, 100, 80, 24));
    let counts = class_counts(form);
    assert_eq!(
        counts.get("Static").copied(),
        Some(6),
        "4 frame pics + 2 labels"
    );
    assert_eq!(
        counts.get("Edit").copied(),
        Some(2),
        "$DPERCENT + hidden $DID"
    );
    assert_eq!(counts.get("Button").copied(), Some(3));
    assert_eq!(inspect::children(form.hwnd).len(), 11);
    // BS_BITMAP dropped on the text buttons; OK keeps BS_DEFPUSHBUTTON.
    let ok_style = child(form, "$_OK").style;
    assert_eq!(
        ok_style & 0x80,
        0,
        "BS_BITMAP dropped so the caption renders"
    );
    assert_eq!(ok_style & 0x1, 0x1, "BS_DEFPUSHBUTTON");
    let cancel_style = child(form, "$_NO").style;
    assert_eq!(cancel_style & 0x80, 0);
    assert_eq!(cancel_style & 0x1, 0);
    // $DOBJECT click runs the picker: $DID gets the GUID, the caption gets
    // TEXTFORID (55692–55697).
    assert!(!dialog.handle_event(click(form, "$DOBJECT")));
    assert_eq!(dialog.form.text("$DID"), "1010253");
    assert_eq!(dialog.form.text("$DOBJECT"), "Cotton");
    dialog.form.set_text("$DPERCENT", "25");
    assert!(dialog.handle_event(click(&dialog.form, "$_OK")));
    assert!(dialog.done && dialog.accepted);
    let result = dialog.result.clone().expect("confirmed ObjectPercent");
    assert_eq!(
        result,
        ObjectPercent {
            object: "1010253".to_owned(),
            percent: "25".to_owned(),
            show_percent: true,
        }
    );
    let mut craft = CraftableCost::default();
    result.apply_to_craft_row(&mut craft);
    assert_eq!(craft.product.as_deref(), Some("1010253"));
    assert_eq!(craft.amount.as_deref(), Some("25"));
    let mut need = GoodConsumption::default();
    result.apply_to_good_consumption_row(&mut need);
    assert_eq!(need.provided_need.as_deref(), Some("1010253"));
    assert_eq!(need.amount_in_percent.as_deref(), Some("25"));
    drop(dialog);

    // $SHOW_PERCENT = false: 64 px input, no "%" label; initial $DEFOBJ is
    // shown with TEXTFORID; Esc cancels; Enter confirms.
    let none_picker = |_filter: &str| -> Option<String> { None };
    let options = ObjectPercentOptions {
        filter: "#_pProducts",
        object: "1010223",
        percent: "7",
        show_percent: false,
        texts: &texts,
        object_picker: Some(&none_picker),
    };
    let mut dialog =
        ObjectPercentDialog::open(&resources(), Lang::English, std::ptr::null_mut(), &options)
            .unwrap();
    assert_eq!(dialog.form.text("$DOBJECT"), "Advanced Weapons");
    assert_eq!(rel_rect(&dialog.form, "$DPERCENT"), (210, 48, 64, 24));
    assert!(dialog.form.hwnd_by_var("$LPERCENT").is_none());
    assert_eq!(inspect::children(dialog.form.hwnd).len(), 10);
    assert!(!dialog.handle_event(click(&dialog.form, "$DOBJECT")));
    assert_eq!(dialog.form.text("$DID"), "1010223");
    assert_eq!(dialog.form.text("$DOBJECT"), "Advanced Weapons");
    let hwnd = dialog.form.hwnd as isize;
    assert!(dialog.handle_event(key(hwnd, 0x0D)));
    assert!(dialog.done && dialog.accepted);
    assert_eq!(
        dialog.result,
        Some(ObjectPercent {
            object: "1010223".to_owned(),
            percent: "7".to_owned(),
            show_percent: false,
        })
    );
    drop(dialog);

    // Cancel via Cancel button, Esc and window close.
    let cancel_options = ObjectPercentOptions {
        filter: "#_pProducts",
        object: "1010253",
        percent: "50",
        show_percent: true,
        texts: &texts,
        object_picker: None,
    };
    for mode in 0..3 {
        let mut dialog = ObjectPercentDialog::open(
            &resources(),
            Lang::English,
            std::ptr::null_mut(),
            &cancel_options,
        )
        .unwrap();
        let hwnd = dialog.form.hwnd as isize;
        let finished = match mode {
            0 => dialog.handle_event(click(&dialog.form, "$_NO")),
            1 => dialog.handle_event(key(hwnd, 0x1B)),
            _ => dialog.handle_event(UiEvent::Close { window: hwnd }),
        };
        assert!(finished);
        assert!(dialog.done && !dialog.accepted);
        assert_eq!(dialog.result, None);
    }

    // OK with no object (or whitespace only) is rejected by
    // ObjectPercent::confirm and behaves as cancelled.
    let empty_options = ObjectPercentOptions {
        filter: "#_pProducts",
        object: "",
        percent: "50",
        show_percent: true,
        texts: &texts,
        object_picker: None,
    };
    let mut dialog = ObjectPercentDialog::open(
        &resources(),
        Lang::English,
        std::ptr::null_mut(),
        &empty_options,
    )
    .unwrap();
    assert!(dialog.handle_event(click(&dialog.form, "$_OK")));
    assert!(dialog.done && !dialog.accepted);
    assert_eq!(dialog.result, None);
    drop(dialog);
    let blank_picker = |_filter: &str| -> Option<String> { Some("   ".to_owned()) };
    let blank_options = ObjectPercentOptions {
        object_picker: Some(&blank_picker),
        ..empty_options
    };
    let mut dialog = ObjectPercentDialog::open(
        &resources(),
        Lang::English,
        std::ptr::null_mut(),
        &blank_options,
    )
    .unwrap();
    assert!(!dialog.handle_event(click(&dialog.form, "$DOBJECT")));
    assert_eq!(dialog.form.text("$DID"), "   ");
    assert!(dialog.handle_event(click(&dialog.form, "$_OK")));
    assert!(dialog.done && !dialog.accepted);
    assert_eq!(dialog.result, None);
    drop(dialog);

    // German labels.
    let dialog = ObjectPercentDialog::open(
        &resources(),
        Lang::German,
        std::ptr::null_mut(),
        &empty_options,
    )
    .unwrap();
    assert_eq!(dialog.form.text("$LTITLE"), "Wähle ein Objekt");
    assert_eq!(dialog.form.text("$DOBJECT"), "- Wählen -");
    assert_eq!(dialog.form.text("$_NO"), "Abbruch");
}

// ===========================================================================
// F20 GETOBJECTREPLACE
// ===========================================================================

#[test]
fn object_replace_dialog_flow_and_return_format() {
    let texts = synthetic_texts(&[("1010253", "Cotton"), ("1010223", "Advanced Weapons")]);
    let calls = std::cell::Cell::new(0usize);
    let picker = |filter: &str| -> Option<String> {
        assert_eq!(filter, "#_pProducts");
        let call = calls.get();
        calls.set(call + 1);
        match call {
            0 => Some("1010253".to_owned()),
            1 => Some("1010223".to_owned()),
            2 => Some(String::new()),
            _ => None,
        }
    };
    let options = ObjectReplaceOptions {
        filter: "#_pProducts",
        source: "",
        target: "",
        texts: &texts,
        object_picker: Some(&picker),
    };
    let mut dialog =
        ObjectReplaceDialog::open(&resources(), Lang::English, std::ptr::null_mut(), &options)
            .expect("GETOBJECTREPLACE window is created");
    let form = &dialog.form;
    assert!(form.is_visible());
    assert_eq!(form.text("$LREPLACE"), "Replace");
    assert_eq!(form.text("$LWITH"), "with");
    assert_eq!(form.text("$DOBJECT1"), "- Select -");
    assert_eq!(form.text("$DOBJECT2"), "- Select -");
    assert_eq!(form.text("$_OK"), "OK");
    assert_eq!(form.text("$_NO"), "Cancel");
    // Source geometry (55728–55744).
    assert_eq!(rel_rect(form, "$LREPLACE"), (16, 20, 190, 24));
    assert_eq!(rel_rect(form, "$LWITH"), (210, 20, 190, 24));
    assert_eq!(rel_rect(form, "$DOBJECT1"), (16, 48, 190, 24));
    assert_eq!(rel_rect(form, "$DOBJECT2"), (210, 48, 190, 24));
    assert_eq!(rel_rect(form, "$_OK"), (108, 108, 80, 24));
    assert_eq!(rel_rect(form, "$_NO"), (228, 108, 80, 24));
    let counts = class_counts(form);
    assert_eq!(
        counts.get("Static").copied(),
        Some(6),
        "4 frame pics + 2 labels"
    );
    assert_eq!(counts.get("Button").copied(), Some(4));
    assert_eq!(inspect::children(form.hwnd).len(), 10);
    let ok_style = child(form, "$_OK").style;
    assert_eq!(ok_style & 0x80, 0, "BS_BITMAP dropped");
    assert_eq!(ok_style & 0x1, 0x1, "BS_DEFPUSHBUTTON");
    assert_eq!(child(form, "$_NO").style & 0x80, 0);
    assert_eq!(dialog.values(), ("", ""));
    // $DOBJECT1 / $DOBJECT2 pickers (55758–55771).
    assert!(!dialog.handle_event(click(form, "$DOBJECT1")));
    assert_eq!(dialog.values(), ("1010253", ""));
    assert_eq!(dialog.form.text("$DOBJECT1"), "Cotton");
    assert!(!dialog.handle_event(click(&dialog.form, "$DOBJECT2")));
    assert_eq!(dialog.values(), ("1010253", "1010223"));
    assert_eq!(dialog.form.text("$DOBJECT2"), "Advanced Weapons");
    // Empty picker result leaves both the hidden id and the caption unchanged.
    assert!(!dialog.handle_event(click(&dialog.form, "$DOBJECT1")));
    assert_eq!(dialog.values(), ("1010253", "1010223"));
    assert_eq!(dialog.form.text("$DOBJECT1"), "Cotton");
    // OK: $RET = $DID1 & ";" & $DID2 (55772–55776).
    assert!(dialog.handle_event(click(&dialog.form, "$_OK")));
    assert!(dialog.done && dialog.accepted);
    let result = dialog.result.clone().expect("confirmed ObjectReplace");
    assert_eq!(
        result,
        ObjectReplace {
            source: "1010253".to_owned(),
            target: "1010223".to_owned(),
        }
    );
    assert_eq!(result.to_semicolon_string(), "1010253;1010223");
    assert_eq!(
        ObjectReplace::parse("1010253;1010223"),
        Some(result.clone())
    );
    let mut row = ReplaceInput::default();
    result.apply_to_replace_input(&mut row);
    assert_eq!(row.old_input.as_deref(), Some("1010253"));
    assert_eq!(row.new_input.as_deref(), Some("1010223"));
    drop(dialog);

    // Initial $DEFSRC/$DEFDST values: captions use TEXTFORID; Enter confirms.
    let options = ObjectReplaceOptions {
        filter: "#_pProducts",
        source: "1010253",
        target: "1010223",
        texts: &texts,
        object_picker: None,
    };
    let mut dialog =
        ObjectReplaceDialog::open(&resources(), Lang::English, std::ptr::null_mut(), &options)
            .unwrap();
    assert_eq!(dialog.form.text("$DOBJECT1"), "Cotton");
    assert_eq!(dialog.form.text("$DOBJECT2"), "Advanced Weapons");
    let hwnd = dialog.form.hwnd as isize;
    assert!(dialog.handle_event(key(hwnd, 0x0D)));
    assert!(dialog.done && dialog.accepted);
    assert_eq!(
        dialog.result,
        Some(ObjectReplace::new("1010253", "1010223"))
    );
    drop(dialog);

    // Empty source: OK with only a replacement selected cancels instead of
    // returning the legacy ";dst" string (fixed defect).
    let options = ObjectReplaceOptions {
        filter: "#_pProducts",
        source: "",
        target: "1010253",
        texts: &texts,
        object_picker: None,
    };
    let mut dialog =
        ObjectReplaceDialog::open(&resources(), Lang::English, std::ptr::null_mut(), &options)
            .unwrap();
    assert_eq!(dialog.form.text("$DOBJECT1"), "- Select -");
    assert_eq!(dialog.form.text("$DOBJECT2"), "Cotton");
    assert!(dialog.handle_event(click(&dialog.form, "$_OK")));
    assert!(dialog.done && !dialog.accepted);
    assert_eq!(dialog.result, None);
    drop(dialog);

    // Cancel via button, Esc and close; German captions.
    let options = ObjectReplaceOptions {
        filter: "#_pProducts",
        source: "1010253",
        target: "1010223",
        texts: &texts,
        object_picker: None,
    };
    for mode in 0..3 {
        let mut dialog =
            ObjectReplaceDialog::open(&resources(), Lang::German, std::ptr::null_mut(), &options)
                .unwrap();
        assert_eq!(dialog.form.text("$LREPLACE"), "Ersetze");
        assert_eq!(dialog.form.text("$LWITH"), "mit");
        assert_eq!(dialog.form.text("$_NO"), "Abbruch");
        let hwnd = dialog.form.hwnd as isize;
        let finished = match mode {
            0 => dialog.handle_event(click(&dialog.form, "$_NO")),
            1 => dialog.handle_event(key(hwnd, 0x1B)),
            _ => dialog.handle_event(UiEvent::Close { window: hwnd }),
        };
        assert!(finished);
        assert!(dialog.done && !dialog.accepted);
        assert_eq!(dialog.result, None);
    }
}

// ===========================================================================
// F22 STRING_TO_BINARY
// ===========================================================================

#[test]
fn string_to_binary_hex_conversions() {
    assert_eq!(string_to_binary_hex(""), "");
    assert_eq!(string_to_binary_hex("A"), "4100");
    assert_eq!(string_to_binary_hex("AB"), "41004200");
    assert_eq!(string_to_binary_hex("a\n"), "61000A00");
    assert_eq!(string_to_binary_hex("Ä"), "C400");
    // Non-BMP code point becomes a UTF-16 surrogate pair (little-endian).
    assert_eq!(string_to_binary_hex("😀"), "3DD800DE");
    assert_eq!(binary_hex_to_string("41004200").as_deref(), Ok("AB"));
    assert_eq!(binary_hex_to_string("0x41004200").as_deref(), Ok("AB"));
    assert_eq!(binary_hex_to_string("0x61000a00").as_deref(), Ok("a\n"));
    assert_eq!(binary_hex_to_string("3DD800DE").as_deref(), Ok("😀"));
    assert_eq!(binary_hex_to_string("").as_deref(), Ok(""));
    assert_eq!(binary_hex_to_string("0x").as_deref(), Ok(""));
    assert_eq!(binary_hex_to_string("C400").as_deref(), Ok("Ä"));
    // Invalid inputs are rejected explicitly.
    assert!(binary_hex_to_string("410").is_err(), "odd digit count");
    assert!(binary_hex_to_string("41 00").is_err(), "space is not hex");
    assert!(binary_hex_to_string("ZZ").is_err(), "not hex");
    assert!(
        binary_hex_to_string("41").is_err(),
        "half a UTF-16 code unit"
    );
    assert!(
        binary_hex_to_string("00D8").is_err(),
        "unpaired high surrogate"
    );
    assert!(
        binary_hex_to_string("4100420000").is_err(),
        "odd byte count"
    );
    // Round-trip of a mixed string.
    let text = "Grüße 😀 123";
    let hex = string_to_binary_hex(text);
    assert_eq!(binary_hex_to_string(&hex).as_deref(), Ok(text));
}

#[test]
fn string_to_binary_dialog_converts_and_returns_last_value() {
    let mut dialog = StringToBinaryDialog::open(&resources(), Lang::English, std::ptr::null_mut())
        .expect("STRING_TO_BINARY window is created");
    let form = &dialog.form;
    assert!(form.is_visible());
    assert_eq!(form.text("$DTEXT"), "string");
    assert_eq!(form.text("$DTEXT2"), "binary");
    assert_eq!(form.text("$DUSERINPUT"), "");
    assert_eq!(form.text("$DUSERINPUT2"), "");
    assert_eq!(form.text("$_OK"), "StrToBin");
    assert_eq!(form.text("$_OK2"), "BinToStr");
    assert_eq!(form.text("$_NO"), "Cancel");
    // Source geometry (55859–55865).
    assert_eq!(rel_rect(form, "$DTEXT"), (8, 12, 284, 24));
    assert_eq!(rel_rect(form, "$DUSERINPUT"), (8, 32, 284, 24));
    assert_eq!(rel_rect(form, "$DTEXT2"), (8, 70, 284, 24));
    assert_eq!(rel_rect(form, "$DUSERINPUT2"), (8, 90, 284, 24));
    assert_eq!(rel_rect(form, "$_OK"), (20, 170, 68, 20));
    assert_eq!(rel_rect(form, "$_OK2"), (90, 170, 68, 20));
    assert_eq!(rel_rect(form, "$_NO"), (212, 170, 68, 20));
    let counts = class_counts(form);
    assert_eq!(
        counts.get("Static").copied(),
        Some(6),
        "4 frame pics + 2 labels"
    );
    assert_eq!(counts.get("Edit").copied(), Some(2));
    assert_eq!(counts.get("Button").copied(), Some(3));
    assert_eq!(inspect::children(form.hwnd).len(), 11);
    for var in ["$_OK", "$_OK2", "$_NO"] {
        assert_eq!(child(form, var).style & 0x80, 0, "{var}: BS_BITMAP dropped");
    }
    let ok_style = child(form, "$_OK").style;
    assert_eq!(ok_style & 0x1, 0x1, "$_OK keeps BS_DEFPUSHBUTTON");
    assert_eq!(child(form, "$_OK2").style & 0x1, 0x1);
    assert!(dialog.result().is_none());
    assert_eq!(dialog.autoit_return(), "|");

    // StrToBin (55881–55884): does not close the dialog.
    let hwnd = dialog.form.hwnd as isize;
    dialog.form.set_text("$DUSERINPUT", "AB");
    assert!(!dialog.handle_event(click(&dialog.form, "$_OK")));
    assert!(!dialog.done);
    assert_eq!(dialog.form.text("$DUSERINPUT2"), "41004200");
    assert_eq!(dialog.result().as_deref(), Some("AB|41004200"));
    assert_eq!(dialog.autoit_return(), "AB|41004200");
    assert!(dialog.error().is_none());
    // Enter is $_OK (StrToBin).
    dialog.form.set_text("$DUSERINPUT", "X");
    assert!(!dialog.handle_event(key(hwnd, 0x0D)));
    assert_eq!(dialog.form.text("$DUSERINPUT2"), "5800");
    assert_eq!(dialog.result().as_deref(), Some("X|5800"));

    // BinToStr (55885–55888): converts back into the string input.
    dialog.form.set_text("$DUSERINPUT2", "41004200");
    assert!(!dialog.handle_event(click(&dialog.form, "$_OK2")));
    assert!(!dialog.done);
    assert_eq!(dialog.form.text("$DUSERINPUT"), "AB");
    assert_eq!(dialog.result().as_deref(), Some("41004200|AB"));
    // Invalid hex leaves the string input untouched and records the error.
    dialog.form.set_text("$DUSERINPUT2", "4100ZZ");
    assert!(!dialog.handle_event(click(&dialog.form, "$_OK2")));
    assert_eq!(dialog.form.text("$DUSERINPUT"), "AB");
    assert!(dialog.error().is_some());
    assert_eq!(dialog.result().as_deref(), Some("41004200|AB"));
    // Unicode round trip through the dialog controls.
    dialog.form.set_text("$DUSERINPUT", "Grüße 😀");
    assert!(!dialog.handle_event(click(&dialog.form, "$_OK")));
    let hex = dialog.form.text("$DUSERINPUT2");
    assert_eq!(hex, string_to_binary_hex("Grüße 😀"));
    assert!(dialog.error().is_none());
    dialog.form.set_text("$DUSERINPUT2", &hex);
    assert!(!dialog.handle_event(click(&dialog.form, "$_OK2")));
    assert_eq!(dialog.form.text("$DUSERINPUT"), "Grüße 😀");
    // Cancel returns the last conversion ($RET|$RET2, fixed).
    assert!(dialog.handle_event(click(&dialog.form, "$_NO")));
    assert!(dialog.done);
    assert_eq!(
        dialog.result().as_deref(),
        Some(format!("{hex}|Grüße 😀").as_str())
    );
    drop(dialog);

    // Cancel without any conversion: None / "|".
    let mut dialog =
        StringToBinaryDialog::open(&resources(), Lang::English, std::ptr::null_mut()).unwrap();
    let hwnd = dialog.form.hwnd as isize;
    assert!(dialog.handle_event(key(hwnd, 0x1B)));
    assert!(dialog.done);
    assert!(dialog.result().is_none());
    assert_eq!(dialog.autoit_return(), "|");
    drop(dialog);

    // Closing the window exits the loop (the original hung on close).
    let mut dialog =
        StringToBinaryDialog::open(&resources(), Lang::German, std::ptr::null_mut()).unwrap();
    assert_eq!(dialog.form.text("$_NO"), "Abbruch");
    assert_eq!(dialog.form.text("$_OK"), "StrToBin");
    let hwnd = dialog.form.hwnd as isize;
    assert!(dialog.handle_event(UiEvent::Close { window: hwnd }));
    assert!(dialog.done);
    assert!(dialog.result().is_none());
}

// ===========================================================================
// F62 GETSESSIONNAME
// ===========================================================================

fn session_fixture() -> (tempfile::TempDir, WorldMapLayout, SessionNameCatalog) {
    let temp = tempfile::tempdir().expect("tempdir");
    let app = temp.path();
    let sessions = app.join("res").join("Sessions");
    for region in ["Moderate", "Colony01"] {
        fs::create_dir_all(sessions.join(region)).unwrap();
    }
    fs::write(sessions.join("Moderate").join("Moderate.a7tinfo"), "x").unwrap();
    fs::write(sessions.join("Moderate").join("Bermudas.a7tinfo"), "x").unwrap();
    fs::write(sessions.join("Moderate").join("Caligula.a7tinfo"), "x").unwrap();
    fs::write(
        sessions.join("Moderate").join("Caligula.png"),
        one_pixel_bmp(),
    )
    .unwrap();
    fs::write(sessions.join("Colony01").join("colony01.a7tinfo"), "x").unwrap();
    fs::write(sessions.join("Colony01").join("Cuba Libre.a7tinfo"), "x").unwrap();
    fs::write(sessions.join("names.txt"), "Alpha\nBeta\nGamma\n").unwrap();
    let layout = WorldMapLayout::new(app.join("game"), app);
    let catalog = SessionNameCatalog::load(&layout);
    assert_eq!(
        catalog.names,
        vec!["Pogobuckel's Paradise", "Alpha", "Beta", "Gamma"]
    );
    (temp, layout, catalog)
}

#[test]
fn session_name_dialog_layouts_regions_randomize_and_return() {
    let (_temp, layout, catalog) = session_fixture();
    let options = SessionNameOptions {
        info: "New session name:",
        default_name: "",
        default_region: SessionRegion::Moderate,
        existing_names: &[],
        layout: Some(&layout),
        catalog: Some(&catalog),
        seed: 42,
    };
    let mut dialog =
        SessionNameDialog::open(&resources(), Lang::English, std::ptr::null_mut(), &options)
            .expect("GETSESSIONNAME window is created");
    let form = &dialog.form;
    assert!(form.is_visible());
    // NEWSESSIONFILL: every *.a7tinfo except the region's own template,
    // sorted case-insensitively; row 0 is clicked immediately, which replaces
    // the randomised name with the first layout stem.
    assert_eq!(dialog.model().layouts, vec!["Bermudas", "Caligula"]);
    assert_eq!(dialog.model().region, SessionRegion::Moderate);
    assert_eq!(form.text("$INPUT"), "Bermudas");
    assert_eq!(dialog.model().name, "Bermudas");
    assert_eq!(dialog.model().selected_layout.as_deref(), Some("Bermudas"));
    assert!(
        dialog
            .preview_png()
            .is_some_and(|path| path.ends_with("Moderate/Bermudas.png"))
    );
    assert_eq!(form.listview_count("$LLAYOUT"), 2);
    assert_eq!(form.listview_cell("$LLAYOUT", 0, 0), "Bermudas");
    assert_eq!(form.listview_cell("$LLAYOUT", 1, 0), "Caligula");
    assert_eq!(form.listview_selected("$LLAYOUT"), Some(0));
    assert_eq!(form.text("$LINFO"), "New session name:");
    assert_eq!(form.text("$LKEYLABEL"), "Keyboard shortcut");
    assert_eq!(form.text("$DEFAULTKEY"), "Keypad 7");
    assert_eq!(form.text("$_OK"), "OK");
    assert_eq!(form.text("$_NO"), "Cancel");
    for (index, name) in ["Blake", "Eli", "Kahina", "Nate", "Harlow", "Sarmento"]
        .iter()
        .enumerate()
    {
        assert_eq!(form.text(&format!("$TRADER[{index}]")), *name);
        assert!(!form.is_checked(&format!("$TRADER[{index}]")));
    }
    assert!(form.is_checked("$RADIOOLDWORLD"));
    assert!(!form.is_checked("$RADIONEWWORLD"));
    assert!(!form.is_checked("$RADIOARCTIC"));
    assert!(!form.is_checked("$RADIOAFRICA"));
    // Source geometry (78023–78068).
    assert_eq!(rel_rect(form, "$LINFO"), (16, 16, 268, 24));
    assert_eq!(rel_rect(form, "$INPUT"), (16, 36, 240, 24));
    assert_eq!(rel_rect(form, "$RANDNAME"), (260, 36, 24, 24));
    assert_eq!(rel_rect(form, "$RADIOOLDWORLD"), (16, 70, 134, 24));
    assert_eq!(rel_rect(form, "$RADIONEWWORLD"), (157, 70, 134, 24));
    assert_eq!(rel_rect(form, "$RADIOARCTIC"), (16, 94, 134, 24));
    assert_eq!(rel_rect(form, "$RADIOAFRICA"), (157, 94, 134, 24));
    assert_eq!(rel_rect(form, "$TRADER[0]"), (16, 310, 94, 24));
    assert_eq!(rel_rect(form, "$TRADER[5]"), (486, 310, 94, 24));
    assert_eq!(rel_rect(form, "$LKEYLABEL"), (16, 340, 150, 24));
    assert_eq!(rel_rect(form, "$DEFAULTKEY"), (170, 340, 134, 24));
    assert_eq!(rel_rect(form, "$LLAYOUT"), (16, 130, 268, 174));
    assert_eq!(rel_rect(form, "$PLAYOUT"), (316, 36, 268, 268));
    assert_eq!(rel_rect(form, "$_OK"), (353, 384, 68, 24));
    assert_eq!(rel_rect(form, "$_NO"), (459, 384, 68, 24));
    // 4 frame pics + 2 labels (Static 6), 2 edits, 14 buttons, 1 ListView.
    let counts = class_counts(form);
    assert_eq!(counts.get("Static").copied(), Some(6));
    assert_eq!(counts.get("Edit").copied(), Some(2));
    assert_eq!(counts.get("Button").copied(), Some(14));
    assert_eq!(counts.get("SysListView32").copied(), Some(1));
    assert_eq!(
        counts.get("SysHeader32").copied(),
        Some(1),
        "ListView header"
    );
    assert_eq!(inspect::children(form.hwnd).len(), 24);
    // Row 0 ("Bermudas") has no PNG: $PLAYOUT keeps the bt_empty.bmp fallback.
    // Clicking row 1 (NM_CLICK) sets the name input, preview path and loads
    // Caligula.png (valid bitmap bytes) into the $PLAYOUT button image.
    let fallback_image = button_image(&dialog.form, "$PLAYOUT");
    form.listview_select("$LLAYOUT", 1);
    assert!(!dialog.handle_event(list_notify(form, "$LLAYOUT", -2)));
    assert_eq!(dialog.form.text("$INPUT"), "Caligula");
    assert_eq!(dialog.model().name, "Caligula");
    assert_eq!(dialog.model().selected_layout.as_deref(), Some("Caligula"));
    assert!(
        dialog
            .preview_png()
            .is_some_and(|path| path.ends_with("Moderate/Caligula.png"))
    );
    let preview_image = button_image(&dialog.form, "$PLAYOUT");
    assert_ne!(preview_image, 0, "preview bitmap is loaded into $PLAYOUT");
    assert_ne!(
        preview_image, fallback_image,
        "$PLAYOUT switches from the fallback placeholder to the layout preview"
    );
    // Region radio: switch to Colony01 -> NEWSESSIONFILL refills + row 0.
    assert!(!dialog.handle_event(click(&dialog.form, "$RADIONEWWORLD")));
    assert_eq!(dialog.model().region, SessionRegion::Colony01);
    assert!(dialog.form.is_checked("$RADIONEWWORLD"));
    assert!(!dialog.form.is_checked("$RADIOOLDWORLD"));
    assert_eq!(dialog.model().layouts, vec!["Cuba Libre"]);
    assert_eq!(dialog.form.text("$INPUT"), "Cuba Libre");
    assert_eq!(dialog.form.listview_count("$LLAYOUT"), 1);
    assert!(
        dialog
            .preview_png()
            .is_some_and(|path| path.ends_with("Colony01/Cuba Libre.png"))
    );
    // Switching back to Moderate refills and re-applies row 0.
    assert!(!dialog.handle_event(click(&dialog.form, "$RADIOOLDWORLD")));
    assert!(dialog.form.is_checked("$RADIOOLDWORLD"));
    assert!(!dialog.form.is_checked("$RADIONEWWORLD"));
    assert_eq!(dialog.model().layouts, vec!["Bermudas", "Caligula"]);
    assert_eq!(dialog.form.text("$INPUT"), "Bermudas");
    // $RANDNAME: random unused name with seed + 1.
    let expected_random = random_session_name(&catalog.names, &[], 43);
    assert!(!expected_random.is_empty());
    assert!(!dialog.handle_event(click(&dialog.form, "$RANDNAME")));
    assert_eq!(dialog.form.text("$INPUT"), expected_random);
    assert_eq!(dialog.model().name, expected_random);
    // OK: $RETARR[0] = input, [1] = region, [2..8] trader flags, [8] = key.
    dialog.form.set_text("$INPUT", "My Town");
    dialog.form.set_checked("$TRADER[0]", true);
    dialog.form.set_checked("$TRADER[3]", true);
    dialog.form.set_text("$DEFAULTKEY", "Keypad 4");
    assert!(dialog.handle_event(click(&dialog.form, "$_OK")));
    assert!(dialog.done && dialog.accepted);
    assert_eq!(
        dialog.result,
        Some(NewSessionSelection {
            name: "My Town".to_owned(),
            region: SessionRegion::Moderate,
            traders: [true, false, false, true, false, false],
            keyboard_shortcut: "Keypad 4".to_owned(),
            layout: Some("Bermudas".to_owned()),
        })
    );
    drop(dialog);
}

#[test]
fn session_name_defaults_cancel_and_existing_names() {
    let (_temp, layout, catalog) = session_fixture();
    // Missing region directory: no layouts, so the random suggested name
    // stays in the input; radio Arctic is checked.
    let options = SessionNameOptions {
        info: "New session name:",
        default_name: "",
        default_region: SessionRegion::Arctic,
        existing_names: &[],
        layout: Some(&layout),
        catalog: Some(&catalog),
        seed: 42,
    };
    let mut dialog =
        SessionNameDialog::open(&resources(), Lang::English, std::ptr::null_mut(), &options)
            .unwrap();
    assert!(dialog.model().layouts.is_empty());
    assert_eq!(dialog.form.listview_count("$LLAYOUT"), 0);
    assert_eq!(
        dialog.form.text("$INPUT"),
        random_session_name(&catalog.names, &[], 42)
    );
    assert!(dialog.form.is_checked("$RADIOARCTIC"));
    assert!(dialog.preview_png().is_none());
    // Empty name: OK and Enter keep the dialog open (78136–78140).
    dialog.form.set_text("$INPUT", "");
    assert!(!dialog.handle_event(click(&dialog.form, "$_OK")));
    assert!(!dialog.done);
    assert!(!dialog.handle_event(key(dialog.form.hwnd as isize, 0x0D)));
    assert!(!dialog.done);
    // Whitespace-only name passes the source StringLen check but the backend
    // selection() trims it to an empty name.
    dialog.form.set_text("$INPUT", "   ");
    assert!(dialog.handle_event(click(&dialog.form, "$_OK")));
    assert!(dialog.done && dialog.accepted);
    assert_eq!(
        dialog
            .result
            .as_ref()
            .map(|selection| selection.name.as_str()),
        Some("")
    );
    drop(dialog);

    // Existing names are avoided by both the initial suggestion and $RANDNAME.
    let existing = entries(&["Pogobuckel's Paradise", "Alpha", "Beta", "Gamma", "Used"]);
    let options = SessionNameOptions {
        existing_names: &existing,
        default_region: SessionRegion::Africa,
        seed: 7,
        ..options
    };
    let dialog =
        SessionNameDialog::open(&resources(), Lang::English, std::ptr::null_mut(), &options)
            .unwrap();
    // All catalog names are already used -> the retry loop gives up with "".
    assert_eq!(dialog.form.text("$INPUT"), "");
    drop(dialog);

    let existing = entries(&["Pogobuckel's Paradise", "Alpha", "Used"]);
    let options = SessionNameOptions {
        existing_names: &existing,
        default_region: SessionRegion::Africa,
        seed: 7,
        ..options
    };
    let dialog =
        SessionNameDialog::open(&resources(), Lang::English, std::ptr::null_mut(), &options)
            .unwrap();
    assert_eq!(random_session_name(&catalog.names, &existing, 7), "Gamma");
    assert_eq!(dialog.form.text("$INPUT"), "Gamma");
    drop(dialog);

    // Explicit $DEF is kept; German radio captions.
    let options = SessionNameOptions {
        info: "Neuer Sessionname:",
        default_name: "Fixed Name",
        default_region: SessionRegion::Colony01,
        existing_names: &[],
        layout: Some(&layout),
        catalog: Some(&catalog),
        seed: 1,
    };
    let dialog =
        SessionNameDialog::open(&resources(), Lang::German, std::ptr::null_mut(), &options)
            .unwrap();
    assert!(dialog.form.is_checked("$RADIONEWWORLD"));
    assert_eq!(dialog.form.text("$RADIOOLDWORLD"), "Alte Welt");
    assert_eq!(dialog.form.text("$RADIOARCTIC"), "Arktis");
    assert_eq!(dialog.form.text("$RADIOAFRICA"), "Enbesa");
    // Non-empty Colony01 layout list applies row 0 ("Cuba Libre").
    assert_eq!(dialog.form.text("$INPUT"), "Cuba Libre");
    // Cancel paths: $NO click, Esc and window close.
    for mode in 0..3 {
        let mut dialog =
            SessionNameDialog::open(&resources(), Lang::English, std::ptr::null_mut(), &options)
                .unwrap();
        let hwnd = dialog.form.hwnd as isize;
        let finished = match mode {
            0 => dialog.handle_event(click(&dialog.form, "$_NO")),
            1 => dialog.handle_event(key(hwnd, 0x1B)),
            _ => dialog.handle_event(UiEvent::Close { window: hwnd }),
        };
        assert!(finished);
        assert!(dialog.done && !dialog.accepted);
        assert_eq!(dialog.result, None);
    }
    // Enter on a non-empty name accepts.
    let mut dialog =
        SessionNameDialog::open(&resources(), Lang::English, std::ptr::null_mut(), &options)
            .unwrap();
    let hwnd = dialog.form.hwnd as isize;
    assert!(dialog.handle_event(key(hwnd, 0x0D)));
    assert!(dialog.done && dialog.accepted);
    assert_eq!(
        dialog
            .result
            .as_ref()
            .map(|selection| selection.name.as_str()),
        Some("Cuba Libre")
    );
    drop(dialog);

    // Empty directory with explicit $DEF keeps the default name.
    let empty = tempfile::tempdir().unwrap();
    let empty_layout = WorldMapLayout::new(empty.path().join("game"), empty.path());
    let options = SessionNameOptions {
        info: "",
        default_name: "Fixed Name",
        default_region: SessionRegion::Moderate,
        existing_names: &[],
        layout: Some(&empty_layout),
        catalog: None,
        seed: 1,
    };
    let dialog =
        SessionNameDialog::open(&resources(), Lang::English, std::ptr::null_mut(), &options)
            .unwrap();
    assert_eq!(dialog.form.text("$INPUT"), "Fixed Name");
    assert!(dialog.model().layouts.is_empty());
    // Catalog fallback from a missing names.txt: only the default name.
    assert_eq!(catalog.names[0], "Pogobuckel's Paradise");
}

#[test]
fn session_name_uses_bundled_res_sessions_when_available() {
    let res = resources();
    let Some(modtool_dir) = res.modtool_dir.clone() else {
        eprintln!("skipping bundled session layout test: ModTool_5.5 not found");
        return;
    };
    let layout = WorldMapLayout::new("", modtool_dir);
    if !layout.res_sessions_dir().is_dir() {
        eprintln!("skipping bundled session layout test: res/Sessions missing");
        return;
    }
    let expected = new_session_fill(&layout, SessionRegion::Moderate).expect("NEWSESSIONFILL");
    assert!(!expected.is_empty());
    let options = SessionNameOptions {
        info: "New session name:",
        default_name: "",
        default_region: SessionRegion::Moderate,
        existing_names: &[],
        layout: Some(&layout),
        catalog: None,
        seed: 99,
    };
    let dialog = SessionNameDialog::open(&res, Lang::English, std::ptr::null_mut(), &options)
        .expect("GETSESSIONNAME window from bundled layout");
    assert_eq!(dialog.model().layouts, expected);
    // Row 0 is applied immediately: input + preview path follow the first layout.
    assert_eq!(dialog.form.text("$INPUT"), expected[0]);
    assert!(
        dialog
            .preview_png()
            .is_some_and(|path| path.ends_with(format!("Moderate/{}.png", expected[0])))
    );
}

// ===========================================================================
// Blocking wrapper signatures / convenience helpers (compile-level checks)
// ===========================================================================

#[test]
fn blocking_helpers_and_quick_dict_share_the_public_signatures() {
    // The blocking wrappers take a parent HWND, language, resources and the
    // options struct and return Option<...>; referencing them here keeps the
    // public API contract checked at compile time without opening a modal loop.
    let _helpers = (
        quick_from_dict,
        file_dlg,
        get_object_percent,
        get_object_replace,
        modtool_gui::pickers::string_to_binary,
        get_session_name,
        quick_dict,
    );
    // Kind stays re-exported for downstream callers building custom specs.
    assert_eq!(Kind::Button.class_name(), "BUTTON");
}

fn make_parent(title: &'static str) -> NativeForm {
    let window = WindowSpec {
        title,
        width: 400,
        height: 300,
        style: 0x8000_0000, // WS_POPUP
        exstyle: 0,
        color_key: 0,
        background: 0x00DA_CF_A7,
        function: "PICKERS_TEST_PARENT",
        source_line: 0,
    };
    NativeForm::create(
        &window,
        &[],
        &[],
        &resources(),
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
fn object_percent_and_replace_blocking_wrappers_desaturate_parent() {
    use modtool_gui::pickers::ObjectReplaceOptions;
    let resources = resources();
    let parent = make_parent("pickers-desaturation");
    let texts = synthetic_texts(&[("1400000001", "Test Object")]);
    set_desaturation_override(Some(-50));

    // GETOBJECTPERCENT: DESATURATEGUI_ON($PARENT, -50) (55653), step -20.
    let parent_raw = parent.hwnd as isize;
    let driver = std::thread::spawn(move || {
        let parent = parent_raw as HWND;
        let dialog = wait_modal_dialog(parent);
        assert_eq!(unsafe { IsWindowEnabled(parent) }, 0, "parent disabled");
        assert_ne!(unsafe { IsWindowVisible(dialog) }, 0);
        let status = active_desaturation(parent).expect("GETOBJECTPERCENT desaturation active");
        assert_eq!(status.parent, parent);
        assert_eq!((status.saturation, status.step), (-50, -20));
        unsafe {
            PostMessageW(dialog, WM_CLOSE, 0, 0);
        }
    });
    let options = ObjectPercentOptions {
        filter: "#_pProducts",
        object: "",
        percent: "",
        show_percent: true,
        texts: &texts,
        object_picker: None,
    };
    let result = get_object_percent(parent.hwnd, Lang::English, &resources, &options);
    driver.join().unwrap();
    assert!(result.is_none());
    assert_ne!(unsafe { IsWindowEnabled(parent.hwnd) }, 0);
    assert!(
        active_desaturation(parent.hwnd).is_none(),
        "GETOBJECTPERCENT desaturation released"
    );
    assert!(find_owned_dialog(parent.hwnd).is_none());

    // GETOBJECTREPLACE: DESATURATEGUI_ON($PARENT, -50) (55721), step -20.
    let parent_raw = parent.hwnd as isize;
    let driver = std::thread::spawn(move || {
        let parent = parent_raw as HWND;
        let dialog = wait_modal_dialog(parent);
        assert_eq!(unsafe { IsWindowEnabled(parent) }, 0, "parent disabled");
        let status = active_desaturation(parent).expect("GETOBJECTREPLACE desaturation active");
        assert_eq!(status.parent, parent);
        assert_eq!((status.saturation, status.step), (-50, -20));
        unsafe {
            PostMessageW(dialog, WM_CLOSE, 0, 0);
        }
    });
    let options = ObjectReplaceOptions {
        filter: "#_pProducts",
        source: "",
        target: "",
        texts: &texts,
        object_picker: None,
    };
    let result = get_object_replace(parent.hwnd, Lang::English, &resources, &options);
    driver.join().unwrap();
    assert!(result.is_none());
    assert_ne!(unsafe { IsWindowEnabled(parent.hwnd) }, 0);
    assert!(
        active_desaturation(parent.hwnd).is_none(),
        "GETOBJECTREPLACE desaturation released"
    );
    assert!(find_owned_dialog(parent.hwnd).is_none());

    // $G_DESATURATE_VALUE = 0: DESATURATEGUI_ON returns 0 (74560), so no
    // guard is created; the plain parent disable fallback still runs.
    set_desaturation_override(Some(0));
    let parent_raw = parent.hwnd as isize;
    let driver = std::thread::spawn(move || {
        let parent = parent_raw as HWND;
        let dialog = wait_modal_dialog(parent);
        assert_eq!(unsafe { IsWindowEnabled(parent) }, 0, "parent disabled");
        assert!(
            active_desaturation(parent).is_none(),
            "setting 0 → no desaturation guard"
        );
        unsafe {
            PostMessageW(dialog, WM_CLOSE, 0, 0);
        }
    });
    let options = ObjectPercentOptions {
        filter: "#_pProducts",
        object: "",
        percent: "",
        show_percent: true,
        texts: &texts,
        object_picker: None,
    };
    let result = get_object_percent(parent.hwnd, Lang::English, &resources, &options);
    driver.join().unwrap();
    assert!(result.is_none());
    assert_ne!(unsafe { IsWindowEnabled(parent.hwnd) }, 0);
    assert!(active_desaturation(parent.hwnd).is_none());
    assert!(find_owned_dialog(parent.hwnd).is_none());
    set_desaturation_override(None);
}
