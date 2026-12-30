//! Native Emergency Trigger dialog tests (`CREATEEMERGENCYGUI`, F41): real
//! Win32 creation from the F41 table, manual GUID validation/dedupe, list
//! population from `EditorFiles/_tAll` wrappers, `QUICKLOAD` request mapping
//! for the default blocking picker and the `with_quickload` seam, `zzzTrigger`
//! creation validated as ModOps, language switch and the blocking modal loop.

use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use modtool_core::asset_xml::Document;
use modtool_gui::emergency_ui::{
    EMERGENCY_WINDOW_HEIGHT, EMERGENCY_WINDOW_WIDTH, EmergencyDialog, EmergencyNotice,
    EmergencyOptions, EmergencyResult, EmergencyRow, EmergencyTriggerOptions, FILTER_ADD_ASSET,
    FILTER_ADD_GROUP, FILTER_ADD_MOD, NoticeKind, QUICKLOAD_MODE_GUID, QUICKLOAD_NUMSEL_MULTI,
    QUICKLOAD_NUMSEL_SINGLE, QUICKLOAD_TAG_ASSET, QUICKLOAD_TAG_GROUP, QuickLoadPickerRequest,
    create_emergency_trigger, open_emergency, parse_manual_guid, quickload_request_for,
};
use modtool_gui::form::{Lang, WindowSpec};
use modtool_gui::form_data_extra;
use modtool_gui::native::{CreateOptions, NativeForm, UiEvent, close_window, inspect};
use modtool_gui::packaging::validate_export_modops;
use modtool_gui::resources::Resources;
use modtool_gui::texts::GameTexts;
use modtool_mods::ModOpsDocument;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::Controls::{LVCF_TEXT, LVCF_WIDTH, LVCOLUMNW, LVM_GETCOLUMNW};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetWindowLongPtrW, GetWindowRect, GetWindowTextW, SendMessageW, WS_EX_LAYERED,
};

fn resources() -> Resources {
    Resources::discover(None, None, None, None, None)
}

fn write_file(path: &Path, content: impl AsRef<[u8]>) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create fixture parent");
    }
    fs::write(path, content).expect("write fixture");
}

fn copy_dir_all(source: &Path, destination: &Path) {
    fs::create_dir_all(destination).unwrap();
    for entry in fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let target = destination.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir_all(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn window_rect(hwnd: HWND) -> (i32, i32, i32, i32) {
    let mut rect: RECT = unsafe { std::mem::zeroed() };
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

fn relative_rect(form: &NativeForm, hwnd: HWND) -> (i32, i32, i32, i32) {
    let (wx, wy, _, _) = window_rect(form.hwnd);
    let (x, y, w, h) = window_rect(hwnd);
    (x - wx, y - wy, w, h)
}

fn window_text(hwnd: HWND) -> String {
    let mut buffer = [0u16; 512];
    let len = unsafe { GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..len.max(0) as usize])
}

fn listview_columns(hwnd: HWND) -> Vec<(String, i32)> {
    let mut columns = Vec::new();
    for index in 0..8 {
        let mut buffer = [0u16; 128];
        let mut column: LVCOLUMNW = unsafe { std::mem::zeroed() };
        column.mask = LVCF_TEXT | LVCF_WIDTH;
        column.pszText = buffer.as_mut_ptr();
        column.cchTextMax = buffer.len() as i32;
        let ok = unsafe {
            SendMessageW(
                hwnd,
                LVM_GETCOLUMNW,
                index,
                &mut column as *mut LVCOLUMNW as isize,
            )
        };
        if ok == 0 {
            break;
        }
        let len = buffer
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(buffer.len());
        columns.push((String::from_utf16_lossy(&buffer[..len]), column.cx));
    }
    columns
}

fn click(panel: &mut EmergencyDialog, var: &str) -> bool {
    let hwnd = panel.form.hwnd as isize;
    let id = panel
        .form
        .control_id_for_var(var)
        .unwrap_or_else(|| panic!("missing control {var}"));
    panel.handle_event(UiEvent::Command {
        window: hwnd,
        id,
        code: 0,
    })
}

fn press_key(panel: &mut EmergencyDialog, vk: u32) -> bool {
    panel.handle_event(UiEvent::Key {
        vk,
        ctrl: false,
        window: panel.form.hwnd as isize,
    })
}

fn texts_from_pairs(temp: &tempfile::TempDir, pairs: &[(&str, &str)]) -> GameTexts {
    let mut xml = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<TextExport><Texts>\n");
    for (guid, text) in pairs {
        xml.push_str(&format!(
            "  <Text><GUID>{guid}</GUID><Text>{text}</Text></Text>\n"
        ));
    }
    xml.push_str("</Texts></TextExport>\n");
    let path = temp.path().join("texts_test.xml");
    write_file(&path, xml);
    GameTexts::load(&path).expect("load synthetic texts")
}

/// Synthetic app folder with `EditorFiles/_tAll` and the shipped read-only
/// `res/zzzTrigger` template copied into `res/zzzTrigger`.
fn setup_app(temp: &tempfile::TempDir) -> PathBuf {
    let app = temp.path().join("app");
    fs::create_dir_all(app.join("EditorFiles/_tAll")).unwrap();
    fs::create_dir_all(app.join("res")).unwrap();
    let res = resources();
    let template = res
        .res_dir
        .as_ref()
        .expect("shipped res directory")
        .join("zzzTrigger");
    assert!(template.is_dir(), "shipped res/zzzTrigger fixture");
    copy_dir_all(&template, &app.join("res/zzzTrigger"));
    app
}

/// Write an `EditorFiles/_tAll/<guid> [<name>].xml` wrapper. `template` is the
/// `<Template>` element text (`None` = omit the element, like ProdChain
/// wrappers); `body` is appended inside `<Values>`.
fn write_wrapper(app: &Path, guid: &str, name: &str, template: Option<&str>, body: &str) {
    let template_xml = match template {
        Some(value) => format!("<Template>{value}</Template>"),
        None => String::new(),
    };
    let xml = format!(
        "<ModOp Type=\"replace\" GUID=\"{guid}\"><Asset>{template_xml}<Values><Standard><GUID>{guid}</GUID><Name>{name}</Name></Standard>{body}</Values></Asset></ModOp>\n"
    );
    write_file(
        &app.join("EditorFiles/_tAll")
            .join(format!("{guid} [{name}].xml")),
        xml,
    );
}

fn find_row(panel: &EmergencyDialog, guid: &str) -> Option<EmergencyRow> {
    panel.rows().iter().find(|row| row.guid == guid).cloned()
}

#[test]
fn native_window_matches_f41_inventory() {
    let table = form_data_extra::form("F41").expect("F41 form table");
    assert_eq!(table.function, "CREATEEMERGENCYGUI");
    assert_eq!(table.kind, "dialog");
    assert_eq!(table.inventory_total, 30);
    assert_eq!(table.controls.len(), 21);
    assert_eq!(table.skipped.len(), 9);
    assert!(table.skipped.iter().all(|row| row.kind == "ListViewItem"));
    assert!(table.menus.is_empty());
    assert_eq!(table.window.width, EMERGENCY_WINDOW_WIDTH);
    assert_eq!(table.window.height, EMERGENCY_WINDOW_HEIGHT);
    assert_eq!(table.window.source_line, 64331);
    assert_eq!(table.window.color_key, 0x00FF_00FF);

    let resources = resources();
    let app = setup_app(&tempfile::tempdir().unwrap());
    let panel = EmergencyDialog::open(
        std::ptr::null_mut(),
        Lang::English,
        &resources,
        EmergencyOptions::new()
            .with_app_dir(&app)
            .with_texts(GameTexts::default()),
    )
    .expect("Emergency Trigger window is created");
    let form = &panel.form;

    // GUICreate("", 420, 420, $G_GUI_X + (1600-420)/2, $G_GUI_Y + (692-420)/2, ...)
    // 64328-64331: empty title, centred over the canonical 1600x692 shell.
    assert_eq!(window_text(form.hwnd), "");
    let (_, _, win_w, win_h) = window_rect(form.hwnd);
    assert_eq!((win_w, win_h), (420, 420));
    if !modtool_gui::native::offscreen_ui_enabled() {
        assert_eq!(window_rect(form.hwnd), (590, 136, 420, 420));
    }
    assert_eq!(panel.window().title, "");
    assert_eq!(panel.window().width, 420);
    assert_eq!(panel.window().height, 420);
    assert_eq!(panel.window().style, 0x8000_0000);
    assert_eq!(panel.window().exstyle, 0x0008_0000);
    // WS_EX_LAYERED with the magenta colour key (the source's line 64375
    // passed the wrong window handle `$MODMANGUI`; the F41 window spec fixes
    // that) and the WinSetOnTop($EMERGENCYGUI, "", 1) call at open (64378).
    // Note: on a headless/background test desktop Windows may not reflect
    // WS_EX_TOPMOST for a window of a non-foreground process, so only the
    // layered style is asserted here.
    let exstyle = unsafe { GetWindowLongPtrW(form.hwnd, GWL_EXSTYLE) } as u32;
    assert_ne!(exstyle & WS_EX_LAYERED, 0);

    // Descendants: 21 controls + the ListView header.
    let children = inspect::children(form.hwnd);
    let mut by_class: BTreeMap<String, usize> = BTreeMap::new();
    for child in &children {
        *by_class.entry(child.class.clone()).or_default() += 1;
    }
    assert_eq!(children.len(), 22, "{by_class:?}");
    assert_eq!(by_class.get("Static").copied(), Some(10), "{by_class:?}");
    assert_eq!(by_class.get("Button").copied(), Some(9), "{by_class:?}");
    assert_eq!(by_class.get("Edit").copied(), Some(1), "{by_class:?}");
    assert_eq!(by_class.get("SysListView32").copied(), Some(1));
    assert_eq!(by_class.get("SysHeader32").copied(), Some(1));

    // Title + help button (64333-64339).
    assert_eq!(form.text("$LBTOP"), "Emergency Trigger");
    let top = form.hwnd_by_var("$LBTOP").unwrap();
    assert_eq!(relative_rect(form, top), (16, 4, 312, 36));
    let help = form.hwnd_by_var("$BTHELPEMERGENCY").unwrap();
    assert_eq!(relative_rect(form, help), (370, 0, 50, 40));

    // Five 28x28 bitmap buttons above the list (64340-64355).
    for (var, expected) in [
        ("$BTADDGROUP", (376, 84, 28, 28)),
        ("$BTADDASSET", (348, 84, 28, 28)),
        ("$BTADDMOD", (320, 84, 28, 28)),
        ("$BTDELETEASSET", (292, 84, 28, 28)),
        ("$BTCLEARASSET", (264, 84, 28, 28)),
    ] {
        let hwnd = form.hwnd_by_var(var).unwrap();
        assert_eq!(relative_rect(form, hwnd), expected, "{var}");
    }
    let spec = |var: &str| form.specs.iter().find(|spec| spec.var == var).unwrap();
    assert_eq!(spec("$BTHELPEMERGENCY").image, "bt_help.bmp");
    assert_eq!(spec("$BTADDGROUP").image, "bt_add_group.bmp");
    assert_eq!(spec("$BTADDASSET").image, "bt_add.bmp");
    assert_eq!(spec("$BTADDMOD").image, "bt_mod_24.bmp");
    assert_eq!(spec("$BTDELETEASSET").image, "bt_delete_28.bmp");
    assert_eq!(spec("$BTCLEARASSET").image, "bt_clear.bmp");
    assert_eq!(
        spec("$BTADDGROUP").tooltip(Lang::English),
        "Add asset group from menues"
    );
    assert_eq!(
        spec("$BTADDGROUP").tooltip(Lang::German),
        "Objektgruppen aus Menüs hinzufügen"
    );
    assert_eq!(spec("$BTADDASSET").tooltip(Lang::English), "Add asset(s)");
    assert_eq!(spec("$BTADDMOD").tooltip(Lang::English), "Add mod asset(s)");
    assert_eq!(
        spec("$BTDELETEASSET").tooltip(Lang::English),
        "Delete asset(s)"
    );
    assert_eq!(spec("$BTCLEARASSET").tooltip(Lang::English), "Clear list");
    assert_eq!(
        spec("$BTADDMANUAL").tooltip(Lang::English),
        "Add GUID (if valid)"
    );

    // "Unlock these assets" label + manual GUID input + Add button (64359-64366).
    assert_eq!(form.text("$LBLMODTOOL"), "Unlock these assets");
    let label = form.hwnd_by_var("$LBLMODTOOL").unwrap();
    assert_eq!(relative_rect(form, label), (16, 56, 200, 25));
    let input = form.hwnd_by_var("$IASSETMANUAL").unwrap();
    assert_eq!(relative_rect(form, input), (16, 84, 140, 25));
    assert_eq!(form.text("$IASSETMANUAL"), "");
    let add = form.hwnd_by_var("$BTADDMANUAL").unwrap();
    assert_eq!(relative_rect(form, add), (160, 84, 56, 25));
    assert_eq!(form.text("$BTADDMANUAL"), "Add");

    // Asset list (64367-64372): Asset|GUID|Type, widths 160/70/150.
    let list = form.hwnd_by_var("$LASSETLIST").unwrap();
    assert_eq!(relative_rect(form, list), (16, 112, 388, 250));
    let columns = listview_columns(list);
    assert_eq!(
        columns
            .iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>(),
        ["Asset", "GUID", "Type"]
    );
    assert_eq!(
        columns.iter().map(|(_, width)| *width).collect::<Vec<_>>(),
        [160, 70, 150]
    );

    // Bottom buttons (64373-64374).
    for (var, expected, text) in [
        ("$BTCLOSEMODMAN", (284, 380, 120, 24), "Close"),
        (
            "$BTCREATEEMERGENCYTRIGGER",
            (16, 380, 200, 24),
            "Create trigger from list",
        ),
    ] {
        let hwnd = form.hwnd_by_var(var).unwrap();
        assert_eq!(relative_rect(form, hwnd), expected, "{var}");
        assert_eq!(form.text(var), text, "{var}");
    }

    // CREATEBACKGROUND's offscreen author label is kept 1:1 (x = 420 - 750).
    let author = form.hwnd_by_instance("F41-I0007").unwrap();
    assert_eq!(relative_rect(form, author), (-330, 0, 550, 40));
    assert_eq!(window_text(author), "");
}

#[test]
fn manual_add_validation_dedupe_delete_clear() {
    let temp = tempfile::tempdir().unwrap();
    let app = setup_app(&temp);
    write_wrapper(&app, "1001", "Cotton", Some("Product"), "");
    write_wrapper(&app, "1003", "Steel", Some("Factory"), "");
    let texts = texts_from_pairs(
        &temp,
        &[
            ("1001", "Cotton"),
            ("1003", "Steel"),
            ("2001", "Menu Thing"),
        ],
    );
    let notices: Arc<Mutex<Vec<EmergencyNotice>>> = Arc::new(Mutex::new(Vec::new()));
    let n = notices.clone();
    let mut panel = EmergencyDialog::open(
        std::ptr::null_mut(),
        Lang::English,
        &resources(),
        EmergencyOptions::new()
            .with_app_dir(&app)
            .with_mods_dir(temp.path().join("mods"))
            .with_texts(texts)
            .with_notify(move |notice| n.lock().unwrap().push(notice.clone())),
    )
    .expect("Emergency Trigger window");

    // $BTADDMANUAL with a valid GUID: TEXTFORID name + //Template type from
    // the _tAll wrapper; the input keeps its text (64404-64414).
    panel.form.set_text("$IASSETMANUAL", "1001");
    assert!(!click(&mut panel, "$BTADDMANUAL"));
    assert_eq!(
        panel.rows(),
        &[EmergencyRow {
            name: "Cotton".to_owned(),
            guid: "1001".to_owned(),
            kind: "Product".to_owned(),
        }]
    );
    assert_eq!(panel.form.text("$IASSETMANUAL"), "1001");

    // Duplicate manual add is skipped (fixed legacy defect).
    assert!(!click(&mut panel, "$BTADDMANUAL"));
    assert_eq!(panel.rows().len(), 1);

    // "0042" is normalised to "42" (Int($RES)); no wrapper -> empty type, name
    // falls back to the GUID; the ListView sorts by the Asset column.
    panel.form.set_text("$IASSETMANUAL", " 00042 ");
    assert!(!click(&mut panel, "$BTADDMANUAL"));
    assert_eq!(panel.rows().len(), 2);
    assert_eq!(panel.rows()[0].guid, "42");
    assert_eq!(panel.rows()[0].name, "42");
    assert_eq!(panel.rows()[0].kind, "");
    assert_eq!(panel.rows()[1].guid, "1001");

    // Invalid values clear the input and add nothing (fixed Int() prefix bug).
    for raw in ["", "abc", "0", "000", "-7", "123abc", "999999999999"] {
        panel.form.set_text("$IASSETMANUAL", raw);
        assert!(!click(&mut panel, "$BTADDMANUAL"));
        assert_eq!(
            panel.form.text("$IASSETMANUAL"),
            "",
            "input cleared for {raw:?}"
        );
        assert_eq!(panel.rows().len(), 2, "nothing added for {raw:?}");
    }
    assert!(
        panel.notices().is_empty(),
        "invalid input is silently cleared like the source"
    );

    // Wrapper with //Template.
    panel.form.set_text("$IASSETMANUAL", "1003");
    assert!(!click(&mut panel, "$BTADDMANUAL"));
    assert_eq!(
        find_row(&panel, "1003"),
        Some(EmergencyRow {
            name: "Steel".to_owned(),
            guid: "1003".to_owned(),
            kind: "Factory".to_owned(),
        })
    );

    // Enter adds the manual GUID as well; duplicates are skipped.
    panel.form.set_text("$IASSETMANUAL", "1001");
    assert!(!press_key(&mut panel, 0x0D));
    assert_eq!(panel.rows().len(), 3);
    panel.form.set_text("$IASSETMANUAL", "2001");
    assert!(!press_key(&mut panel, 0x0D));
    assert_eq!(panel.rows().len(), 4);
    assert_eq!(
        find_row(&panel, "2001"),
        Some(EmergencyRow {
            name: "Menu Thing".to_owned(),
            guid: "2001".to_owned(),
            kind: String::new(),
        })
    );
    assert_eq!(panel.form.text("$IASSETMANUAL"), "2001");

    // $BTDELETEASSET removes the selected row (64342-64343).
    let index = panel
        .rows()
        .iter()
        .position(|row| row.guid == "1001")
        .unwrap();
    panel.form.listview_select("$LASSETLIST", index);
    assert!(!click(&mut panel, "$BTDELETEASSET"));
    assert_eq!(find_row(&panel, "1001"), None);
    assert_eq!(panel.rows().len(), 3);
    // Display order is by the Asset column: "42" < "Menu Thing" (2001) < "Steel" (1003).
    assert_eq!(
        panel
            .rows()
            .iter()
            .map(|row| row.guid.as_str())
            .collect::<Vec<_>>(),
        ["42", "2001", "1003"]
    );
    assert_eq!(panel.list_guids(), ["42", "2001", "1003"]);

    // Deleting with no selection keeps the list.
    assert!(!click(&mut panel, "$BTDELETEASSET"));
    assert_eq!(panel.rows().len(), 3);

    // $BTCLEARASSET empties the list (64440-64441).
    assert!(!click(&mut panel, "$BTCLEARASSET"));
    assert!(panel.rows().is_empty());
    assert_eq!(panel.form.listview_count("$LASSETLIST"), 0);
    assert!(panel.list_guids().is_empty());

    // Pure validation helper parity.
    assert_eq!(parse_manual_guid(" 0042 ").as_deref(), Some("42"));
    assert_eq!(parse_manual_guid("123abc"), None);
}

#[test]
fn picker_lists_and_trigger_creation() {
    let temp = tempfile::tempdir().unwrap();
    let app = setup_app(&temp);
    write_wrapper(&app, "2001", "Cotton", Some("Product"), "");
    // Wrapper without <Template>: ASSETSTOLISTVIEW falls back to "ProdChain".
    write_wrapper(&app, "3001", "Farm", None, "");
    write_wrapper(
        &app,
        "5001",
        "Menu",
        Some("Menu"),
        "<Building>2001</Building><Building>3001</Building><Building>9999</Building>",
    );
    write_wrapper(
        &app,
        "6001",
        "Ship",
        Some("Ship"),
        "<AssemblyOptions><Item><Vehicle>7001</Vehicle></Item><Item><Vehicle>7002</Vehicle></Item></AssemblyOptions>",
    );
    let texts = texts_from_pairs(
        &temp,
        &[
            ("2001", "Cotton"),
            ("3001", "Farm"),
            ("4001", "NoWrapper"),
            ("5001", "Menu"),
            ("6001", "Ship"),
            ("7001", "Yard A"),
            ("7002", "Yard B"),
            ("8001", "Chain Factory"),
        ],
    );

    let queue: Arc<Mutex<VecDeque<Option<String>>>> = Arc::new(Mutex::new(VecDeque::new()));
    let calls: Arc<Mutex<Vec<(i32, String)>>> = Arc::new(Mutex::new(Vec::new()));
    let q = queue.clone();
    let c = calls.clone();
    let notices: Arc<Mutex<Vec<EmergencyNotice>>> = Arc::new(Mutex::new(Vec::new()));
    let n = notices.clone();
    let mods = temp.path().join("mods");
    let mut panel = EmergencyDialog::open(
        std::ptr::null_mut(),
        Lang::English,
        &resources(),
        EmergencyOptions::new()
            .with_app_dir(&app)
            .with_mods_dir(&mods)
            .with_texts(texts)
            .with_quickload(move |tag, filter| {
                c.lock().unwrap().push((tag, filter.to_owned()));
                q.lock().unwrap().pop_front().flatten()
            })
            .with_notify(move |notice| n.lock().unwrap().push(notice.clone())),
    )
    .expect("Emergency Trigger window");

    // $BTADDASSET: tag 1, filter FILTER_ADD_ASSET, multi GUIDs split by ';'.
    // 2001 -> Product, 3001 -> ProdChain, 4001 (no wrapper) -> "", duplicate
    // 2001 skipped.
    queue
        .lock()
        .unwrap()
        .push_back(Some("2001;3001;4001;2001".to_owned()));
    assert!(!click(&mut panel, "$BTADDASSET"));
    assert_eq!(calls.lock().unwrap()[0], (1, FILTER_ADD_ASSET.to_owned()));
    assert_eq!(
        panel.last_picker_request(),
        quickload_request_for("$BTADDASSET").as_ref()
    );
    assert_eq!(panel.rows().len(), 3);
    assert_eq!(
        find_row(&panel, "2001"),
        Some(EmergencyRow {
            name: "Cotton".to_owned(),
            guid: "2001".to_owned(),
            kind: "Product".to_owned(),
        })
    );
    assert_eq!(
        find_row(&panel, "3001"),
        Some(EmergencyRow {
            name: "Farm".to_owned(),
            guid: "3001".to_owned(),
            kind: "ProdChain".to_owned(),
        })
    );
    assert_eq!(
        find_row(&panel, "4001"),
        Some(EmergencyRow {
            name: "NoWrapper".to_owned(),
            guid: "4001".to_owned(),
            kind: String::new(),
        })
    );
    // Sorted by the Asset column: Cotton, Farm, NoWrapper.
    assert_eq!(
        panel
            .rows()
            .iter()
            .map(|row| row.guid.as_str())
            .collect::<Vec<_>>(),
        ["2001", "3001", "4001"]
    );

    // $BTADDMOD: tag 1, filter FILTER_ADD_MOD; ASSETSTOLISTVIEW + YARD.
    queue.lock().unwrap().push_back(Some("6001".to_owned()));
    assert!(!click(&mut panel, "$BTADDMOD"));
    assert_eq!(calls.lock().unwrap()[1], (1, FILTER_ADD_MOD.to_owned()));
    assert_eq!(
        panel.last_picker_request(),
        quickload_request_for("$BTADDMOD").as_ref()
    );
    assert_eq!(panel.rows().len(), 6);
    assert_eq!(
        find_row(&panel, "6001"),
        Some(EmergencyRow {
            name: "Ship".to_owned(),
            guid: "6001".to_owned(),
            kind: "Ship".to_owned(),
        })
    );
    // YARDASSETSTOLISTVIEW adds //AssemblyOptions/Item/Vehicle with empty type.
    assert_eq!(
        find_row(&panel, "7001"),
        Some(EmergencyRow {
            name: "Yard A".to_owned(),
            guid: "7001".to_owned(),
            kind: String::new(),
        })
    );
    assert_eq!(
        find_row(&panel, "7002"),
        Some(EmergencyRow {
            name: "Yard B".to_owned(),
            guid: "7002".to_owned(),
            kind: String::new(),
        })
    );

    // $BTADDGROUP: tag 4, filter FILTER_ADD_GROUP; MENUASSETSTOLISTVIEW expands
    // //Building values (2001 -> Product, 3001 wrapper without template -> "",
    // 9999 without wrapper -> skipped).
    assert!(!click(&mut panel, "$BTCLEARASSET"));
    queue.lock().unwrap().push_back(Some("5001".to_owned()));
    assert!(!click(&mut panel, "$BTADDGROUP"));
    assert_eq!(calls.lock().unwrap()[2], (4, FILTER_ADD_GROUP.to_owned()));
    assert_eq!(
        panel.last_picker_request(),
        quickload_request_for("$BTADDGROUP").as_ref()
    );
    assert_eq!(panel.rows().len(), 2);
    assert_eq!(
        find_row(&panel, "2001"),
        Some(EmergencyRow {
            name: "Cotton".to_owned(),
            guid: "2001".to_owned(),
            kind: "Product".to_owned(),
        })
    );
    assert_eq!(
        find_row(&panel, "3001"),
        Some(EmergencyRow {
            name: "Farm".to_owned(),
            guid: "3001".to_owned(),
            kind: String::new(),
        })
    );
    assert_eq!(find_row(&panel, "9999"), None);

    // Empty list: "List is empty!" notice, no mod folder created.
    assert!(!click(&mut panel, "$BTCLEARASSET"));
    assert!(!click(&mut panel, "$BTCREATEEMERGENCYTRIGGER"));
    assert_eq!(
        panel
            .last_notice()
            .map(|notice| (notice.kind, notice.text.as_str())),
        Some((NoticeKind::Info, "List is empty!"))
    );
    assert!(panel.last_trigger().is_none());
    assert!(!mods.join("_zzzTrigger").exists());

    // Populate the list again: Cotton (2001) then Farm (3001).
    queue
        .lock()
        .unwrap()
        .push_back(Some("2001;3001".to_owned()));
    assert!(!click(&mut panel, "$BTADDASSET"));
    assert_eq!(panel.list_guids(), ["2001", "3001"]);

    // $BTCREATEEMERGENCYTRIGGER: copies res/zzzTrigger to <mods>/_zzzTrigger,
    // inserts <Item><Asset>GUID</Asset></Item> in list order, validates.
    assert!(!click(&mut panel, "$BTCREATEEMERGENCYTRIGGER"));
    let report = panel.last_trigger().cloned().expect("trigger report");
    assert_eq!(report.mod_dir, mods.join("_zzzTrigger"));
    assert_eq!(
        report.assets_xml_path,
        mods.join("_zzzTrigger/data/config/export/main/asset/assets.xml")
    );
    assert_eq!(report.assets, ["2001", "3001"]);
    assert_eq!(report.files_copied, 3);
    assert!(report.valid_modops);
    assert!(mods.join("_zzzTrigger/modtool.tag").is_file());
    assert!(mods.join("_zzzTrigger/modinfo.Json").is_file());
    assert!(
        fs::read_to_string(mods.join("_zzzTrigger/modtool.tag"))
            .unwrap()
            .starts_with("Trigger")
    );
    let notice = panel.last_notice().unwrap();
    assert_eq!(notice.kind, NoticeKind::Success);
    assert_eq!(
        notice.text,
        "Trigger created and activated.\r\n\r\nNow run Anno 1800, load your savegame and the objects should be unlocked."
    );

    // The generated assets.xml keeps ISO-8859-1, both template ModOps and the
    // UnlockAssets items in list order; ModOpsDocument + validate_export_modops
    // accept it.
    let bytes = fs::read(&report.assets_xml_path).unwrap();
    assert!(bytes.starts_with(b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?>"));
    let document = Document::parse_bytes(&bytes).unwrap();
    let root = document.root_element().unwrap();
    let unlock = document
        .descendants_named(root, "UnlockAssets")
        .next()
        .unwrap();
    let unlocked: Vec<String> = document
        .children_named(unlock, "Item")
        .map(|item| {
            let asset = document.child(item, "Asset").expect("Item/Asset");
            document.text_content(asset).unwrap().trim().to_owned()
        })
        .collect();
    assert_eq!(unlocked, ["2001", "3001"]);
    let modops = ModOpsDocument::parse_bytes(&bytes).unwrap();
    assert!(!modops.has_errors());
    let text = String::from_utf8(bytes.clone()).unwrap();
    let notes = validate_export_modops(&text).expect("valid ModOps");
    assert_eq!(report.validation_notes, notes);
    assert!(text.contains("<GUID>2100000001</GUID>"));
    assert!(text.contains("<GUID>2100000002</GUID>"));

    // Clicking again resets assets.xml from the template (DirCopy overwrite):
    // exactly two Item entries remain, never four.
    assert!(!click(&mut panel, "$BTCREATEEMERGENCYTRIGGER"));
    let bytes = fs::read(&report.assets_xml_path).unwrap();
    let document = Document::parse_bytes(&bytes).unwrap();
    let root = document.root_element().unwrap();
    let unlock = document
        .descendants_named(root, "UnlockAssets")
        .next()
        .unwrap();
    assert_eq!(document.children_named(unlock, "Item").count(), 2);

    // Help button: INFOBOX("#emergency_trigger") opens the native F49
    // HtmlPanel at modtool.htm#emergency_trigger (no browser launch), visible
    // and topmost; Esc closes the help panel without closing the dialog.
    let notices_before_help = panel.notices().len();
    assert!(!click(&mut panel, "$BTHELPEMERGENCY"));
    let help = panel.help_panel().expect("native help panel");
    assert!(help.is_visible());
    assert!(help.is_topmost());
    assert_eq!(help.current_tag(), "#emergency_trigger");
    assert!(
        help.current_target()
            .to_ascii_lowercase()
            .ends_with("modtool.htm#emergency_trigger"),
        "unexpected help target: {}",
        help.current_target()
    );
    assert_eq!(panel.notices().len(), notices_before_help);
    assert!(!press_key(&mut panel, 0x1B));
    assert!(panel.help_panel().is_none());
    assert!(!panel.is_finished(), "Esc closed only the help panel");
    // Reopen and close with the panel's own Close button ($IDBUTTON_EXIT).
    assert!(!click(&mut panel, "$BTHELPEMERGENCY"));
    let help = panel.help_panel().expect("native help panel");
    let help_hwnd = help.hwnd() as isize;
    let exit_id = help.form.control_id_for_var("$IDBUTTON_EXIT").unwrap();
    assert!(!panel.handle_event(UiEvent::Command {
        window: help_hwnd,
        id: exit_id,
        code: 0,
    }));
    assert!(panel.help_panel().is_none());
    assert!(!panel.is_finished());

    // modtool_first = false: folder name without the "_" sorter prefix.
    let texts = texts_from_pairs(&temp, &[("2001", "Cotton")]);
    let mods2 = temp.path().join("mods2");
    let mut no_prefix = EmergencyDialog::open(
        std::ptr::null_mut(),
        Lang::English,
        &resources(),
        EmergencyOptions::new()
            .with_app_dir(&app)
            .with_mods_dir(&mods2)
            .with_modtool_first(false)
            .with_texts(texts)
            .with_notify(|_| {}),
    )
    .expect("no-prefix panel");
    no_prefix.form.set_text("$IASSETMANUAL", "2001");
    assert!(!click(&mut no_prefix, "$BTADDMANUAL"));
    assert!(!click(&mut no_prefix, "$BTCREATEEMERGENCYTRIGGER"));
    assert!(
        mods2
            .join("zzzTrigger/data/config/export/main/asset/assets.xml")
            .is_file()
    );
    assert!(!mods2.join("_zzzTrigger").exists());
    let report = no_prefix.last_trigger().unwrap();
    assert_eq!(report.assets, ["2001"]);

    // Missing mods_dir: honest error notice, no trigger.
    let mut no_mods = EmergencyDialog::open(
        std::ptr::null_mut(),
        Lang::English,
        &resources(),
        EmergencyOptions::new()
            .with_app_dir(&app)
            .with_texts(texts_from_pairs(&temp, &[("2001", "Cotton")]))
            .with_notify(|_| {}),
    )
    .expect("no-mods panel");
    no_mods.form.set_text("$IASSETMANUAL", "2001");
    assert!(!click(&mut no_mods, "$BTADDMANUAL"));
    assert!(!click(&mut no_mods, "$BTCREATEEMERGENCYTRIGGER"));
    let notice = no_mods.last_notice().unwrap();
    assert_eq!(notice.kind, NoticeKind::Error);
    assert!(
        notice.text.contains("mods directory is not configured"),
        "{}",
        notice.text
    );
    assert!(no_mods.last_trigger().is_none());

    // Missing res/zzzTrigger template: honest error notice.
    let bare_app = temp.path().join("bare-app");
    fs::create_dir_all(bare_app.join("EditorFiles/_tAll")).unwrap();
    write_wrapper(&bare_app, "2001", "Cotton", Some("Product"), "");
    let mods3 = temp.path().join("mods3");
    let mut no_template = EmergencyDialog::open(
        std::ptr::null_mut(),
        Lang::English,
        &resources(),
        EmergencyOptions::new()
            .with_app_dir(&bare_app)
            .with_mods_dir(&mods3)
            .with_texts(texts_from_pairs(&temp, &[("2001", "Cotton")]))
            .with_notify(|_| {}),
    )
    .expect("no-template panel");
    no_template.form.set_text("$IASSETMANUAL", "2001");
    assert!(!click(&mut no_template, "$BTADDMANUAL"));
    assert!(!click(&mut no_template, "$BTCREATEEMERGENCYTRIGGER"));
    let notice = no_template.last_notice().unwrap();
    assert_eq!(notice.kind, NoticeKind::Error);
    assert!(
        notice.text.contains("template mod not found"),
        "{}",
        notice.text
    );
    assert!(no_template.last_trigger().is_none());
    assert!(!mods3.join("_zzzTrigger").exists());

    // Direct backend helper: EmptyList error; prod-chain branch via options.
    let empty = create_emergency_trigger(
        &EmergencyTriggerOptions {
            res_dir: &app.join("res"),
            mods_dir: &mods,
            modtool_first: true,
        },
        &[],
    )
    .unwrap_err();
    assert!(matches!(
        empty,
        modtool_gui::emergency_ui::EmergencyTriggerError::EmptyList
    ));

    let chain_queue: Arc<Mutex<VecDeque<Option<String>>>> = Arc::new(Mutex::new(VecDeque::new()));
    chain_queue
        .lock()
        .unwrap()
        .push_back(Some("2001".to_owned()));
    let cq = chain_queue.clone();
    let mut chained = EmergencyDialog::open(
        std::ptr::null_mut(),
        Lang::English,
        &resources(),
        EmergencyOptions::new()
            .with_app_dir(&app)
            .with_texts(texts_from_pairs(
                &temp,
                &[("2001", "Cotton"), ("8001", "Chain Factory")],
            ))
            .with_prod_chain("2001", vec!["8001".to_owned()])
            .with_quickload(move |_, _| cq.lock().unwrap().pop_front().flatten())
            .with_notify(|_| {}),
    )
    .expect("chain panel");
    assert!(!click(&mut chained, "$BTADDASSET"));
    assert_eq!(
        find_row(&chained, "8001"),
        Some(EmergencyRow {
            name: "Chain Factory".to_owned(),
            guid: "8001".to_owned(),
            kind: "ProdChain".to_owned(),
        })
    );
}

#[test]
fn quickload_request_mapping_and_seam_preference() {
    // Source `QUICKLOAD($TITLE, $FILEFILTER, $TAG, $MODE, $PARENT, $SHOWICON,
    // $MULTI)` calls in CREATEEMERGENCYGUI:
    //   $BTADDASSET 64420: "", FILTER, 1, 0, GETPARENTGUI(), 1, 1
    //   $BTADDMOD   64427: "", FILTER, 1, 0, GETPARENTGUI(), 1, 1
    //   $BTADDGROUP 64435: "", FILTER, 4, 0, GETPARENTGUI(), 1
    assert_eq!(QUICKLOAD_TAG_ASSET, 1);
    assert_eq!(QUICKLOAD_TAG_GROUP, 4);
    assert_eq!(QUICKLOAD_MODE_GUID, 0);
    assert_eq!(QUICKLOAD_NUMSEL_SINGLE, 1);
    assert_eq!(QUICKLOAD_NUMSEL_MULTI, -1);
    assert_eq!(
        FILTER_ADD_ASSET,
        "_pProductsAll;_tFarmsAll;_tFactoriesAll;_iItemsAll;_sShipsAll;_tPublicAll"
    );
    assert_eq!(
        FILTER_ADD_MOD,
        "_pProductsMODS;_tFarmsMODS;_tFactoriesMODS;_iItemsMODS;_sShipsMODS;_tPublicMODS"
    );
    assert_eq!(
        FILTER_ADD_GROUP,
        "_lMenuAll;_lMenuConsumable;_lMenuGoods;_lMenuResidents;_lMenuTown;_lProdChainAll;_lProdChainMODs"
    );

    let add_asset = quickload_request_for("$BTADDASSET").expect("$BTADDASSET mapping");
    assert_eq!(
        add_asset,
        QuickLoadPickerRequest {
            tag: 1,
            filter: FILTER_ADD_ASSET.to_owned(),
            title: String::new(),
            numsel: -1,
        }
    );
    let add_mod = quickload_request_for("$BTADDMOD").expect("$BTADDMOD mapping");
    assert_eq!(
        add_mod,
        QuickLoadPickerRequest {
            tag: 1,
            filter: FILTER_ADD_MOD.to_owned(),
            title: String::new(),
            numsel: -1,
        }
    );
    let add_group = quickload_request_for("$BTADDGROUP").expect("$BTADDGROUP mapping");
    assert_eq!(
        add_group,
        QuickLoadPickerRequest {
            tag: 4,
            filter: FILTER_ADD_GROUP.to_owned(),
            title: String::new(),
            numsel: 1,
        }
    );
    // Only the three picker buttons map; other F41 buttons do not.
    for other in [
        "$BTADDMANUAL",
        "$BTCREATEEMERGENCYTRIGGER",
        "$BTCLEARASSET",
        "$BTDELETEASSET",
        "$BTHELPEMERGENCY",
        "$BTCLOSEMODMAN",
        "",
        "BTADDASSET",
    ] {
        assert_eq!(quickload_request_for(other), None, "{other}");
    }

    // The default `EmergencyOptions::new()` leaves the seam unset (so production
    // dispatches to quickload::pick_quickload); `with_quickload` installs the
    // test seam and that closure is preferred over the blocking default picker.
    assert!(EmergencyOptions::new().quickload.is_none());
    let temp = tempfile::tempdir().unwrap();
    let app = setup_app(&temp);
    let calls: Arc<Mutex<Vec<(i32, String)>>> = Arc::new(Mutex::new(Vec::new()));
    let c = calls.clone();
    let notices: Arc<Mutex<Vec<EmergencyNotice>>> = Arc::new(Mutex::new(Vec::new()));
    let n = notices.clone();
    let mut panel = EmergencyDialog::open(
        std::ptr::null_mut(),
        Lang::English,
        &resources(),
        EmergencyOptions::new()
            .with_app_dir(&app)
            .with_texts(GameTexts::default())
            .with_quickload(move |tag, filter| {
                c.lock().unwrap().push((tag, filter.to_owned()));
                Some("2001".to_owned())
            })
            .with_notify(move |notice| n.lock().unwrap().push(notice.clone())),
    )
    .expect("seam panel");
    assert!(!click(&mut panel, "$BTADDASSET"));
    assert_eq!(
        calls.lock().unwrap().as_slice(),
        &[(1, FILTER_ADD_ASSET.to_owned())]
    );
    assert_eq!(panel.last_picker_request(), Some(&add_asset));
    assert_eq!(panel.list_guids(), ["2001"]);
    assert!(
        notices.lock().unwrap().is_empty(),
        "seam path must not fall through to a notice"
    );
    assert!(panel.notices().is_empty());
}

#[test]
fn blocking_open_emergency_close_esc_language() {
    let resources = resources();
    let temp = tempfile::tempdir().unwrap();
    let app = setup_app(&temp);
    write_wrapper(&app, "2001", "Cotton", Some("Product"), "");

    let parent_window = WindowSpec {
        title: "parent",
        width: 1600,
        height: 692,
        style: 0x8000_0000, // $WS_POPUP
        exstyle: 0,
        color_key: 0,
        background: 0x00DA_CFA7,
        function: "TEST",
        source_line: 0,
    };
    let parent_form = NativeForm::create(
        &parent_window,
        &[],
        &[],
        &resources,
        Lang::English,
        CreateOptions {
            position: Some((100, 50)),
            owner: None,
            manual_guid: false,
            hidden: false,
            initial_text: &[],
            owner_offset: None,
        },
    )
    .expect("parent window");
    let parent_hwnd = parent_form.hwnd;

    // Hook: parent disabled, owner_offset (590, 136) over the 1600x692 parent
    // at (100, 50) -> (690, 186); Enter adds the manual GUID; Close finishes.
    let disabled_in_hook = Arc::new(AtomicBool::new(false));
    let flag = disabled_in_hook.clone();
    let options = EmergencyOptions::new()
        .with_app_dir(&app)
        .with_texts(texts_from_pairs(&temp, &[("2001", "Cotton")]))
        .with_notify(|_| {})
        .with_on_opened(move |panel: &mut EmergencyDialog| {
            flag.store(
                unsafe { IsWindowEnabled(parent_hwnd) == 0 },
                Ordering::SeqCst,
            );
            let (_, _, w, h) = window_rect(panel.form.hwnd);
            assert_eq!((w, h), (420, 420));
            if !modtool_gui::native::offscreen_ui_enabled() {
                assert_eq!(window_rect(panel.form.hwnd), (690, 186, 420, 420));
            }
            panel.form.set_text("$IASSETMANUAL", "2001");
            assert!(!press_key(panel, 0x0D));
            assert_eq!(panel.rows().len(), 1);
            assert!(click(panel, "$BTCLOSEMODMAN"));
        });
    let result: EmergencyResult =
        open_emergency(parent_form.hwnd, Lang::English, &resources, options)
            .expect("emergency result");
    assert!(disabled_in_hook.load(Ordering::SeqCst));
    assert!(
        unsafe { IsWindowEnabled(parent_form.hwnd) != 0 },
        "parent re-enabled"
    );
    assert_eq!(result.guids, ["2001"]);
    assert!(result.trigger.is_none());
    assert!(result.notices.is_empty());

    // Real WM_CLOSE posted from the hook is pumped and ends the dialog.
    let options = EmergencyOptions::new()
        .with_app_dir(&app)
        .with_texts(texts_from_pairs(&temp, &[("2001", "Cotton")]))
        .with_notify(|_| {})
        .with_on_opened(move |panel: &mut EmergencyDialog| {
            close_window(panel.form.hwnd);
        });
    let result = open_emergency(parent_form.hwnd, Lang::English, &resources, options)
        .expect("closed emergency result");
    assert!(result.guids.is_empty());
    assert!(result.notices.is_empty());
    assert!(unsafe { IsWindowEnabled(parent_form.hwnd) != 0 });

    // Esc / Close / WM_CLOSE on the non-blocking dialog.
    let make_panel = |temp: &tempfile::TempDir| {
        EmergencyDialog::open(
            std::ptr::null_mut(),
            Lang::English,
            &resources,
            EmergencyOptions::new()
                .with_app_dir(&app)
                .with_texts(texts_from_pairs(temp, &[("2001", "Cotton")]))
                .with_notify(|_| {}),
        )
        .expect("panel")
    };
    let mut esc_panel = make_panel(&temp);
    assert!(press_key(&mut esc_panel, 0x1B));
    assert!(esc_panel.is_finished());
    assert!(!esc_panel.form.is_visible());

    let mut close_panel = make_panel(&temp);
    assert!(click(&mut close_panel, "$BTCLOSEMODMAN"));
    assert!(close_panel.is_finished());
    assert!(!close_panel.form.is_visible());

    let mut wm_panel = make_panel(&temp);
    assert!(wm_panel.handle_event(UiEvent::Close {
        window: wm_panel.form.hwnd as isize,
    }));
    assert!(wm_panel.is_finished());

    // Language switch rebuilds the form in place preserving rows, input text,
    // topmost state and placement.
    let mut panel = make_panel(&temp);
    panel.form.set_text("$IASSETMANUAL", "2001");
    assert!(!click(&mut panel, "$BTADDMANUAL"));
    panel.form.set_text("$IASSETMANUAL", "123");
    let old_hwnd = panel.form.hwnd;
    panel.set_language(Lang::German).expect("German rebuild");
    assert_eq!(panel.lang, Lang::German);
    assert_eq!(
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(old_hwnd) },
        0
    );
    assert_eq!(window_text(panel.form.hwnd), "");
    let (_, _, win_w, win_h) = window_rect(panel.form.hwnd);
    assert_eq!((win_w, win_h), (420, 420));
    if !modtool_gui::native::offscreen_ui_enabled() {
        assert_eq!(window_rect(panel.form.hwnd), (590, 136, 420, 420));
    }
    let exstyle = unsafe { GetWindowLongPtrW(panel.form.hwnd, GWL_EXSTYLE) } as u32;
    assert_ne!(
        exstyle & WS_EX_LAYERED,
        0,
        "layered style survives the rebuild"
    );
    assert_eq!(panel.form.text("$LBTOP"), "Notfall-Trigger");
    assert_eq!(panel.form.text("$BTCLOSEMODMAN"), "Schließen");
    assert_eq!(
        panel.form.text("$BTCREATEEMERGENCYTRIGGER"),
        "Trigger aus Liste erzeugen"
    );
    assert_eq!(panel.form.text("$BTADDMANUAL"), "Hinzu");
    assert_eq!(panel.form.text("$LBLMODTOOL"), "Objekte freischalten");
    assert_eq!(panel.form.text("$IASSETMANUAL"), "123");
    assert_eq!(
        panel.rows(),
        &[EmergencyRow {
            name: "Cotton".to_owned(),
            guid: "2001".to_owned(),
            kind: "Product".to_owned(),
        }]
    );
    let list = panel.form.hwnd_by_var("$LASSETLIST").unwrap();
    let columns = listview_columns(list);
    assert_eq!(
        columns
            .iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>(),
        ["Asset", "GUID", "Type"]
    );
    assert_eq!(
        columns.iter().map(|(_, width)| *width).collect::<Vec<_>>(),
        [160, 70, 150]
    );
    let tooltip = panel
        .form
        .specs
        .iter()
        .find(|spec| spec.var == "$BTADDASSET")
        .unwrap()
        .tooltip(Lang::German);
    assert_eq!(tooltip, "Objekt(e) hinzufügen");
    panel.toggle_language().expect("English rebuild");
    assert_eq!(panel.lang, Lang::English);
    assert_eq!(panel.form.text("$BTCLOSEMODMAN"), "Close");
    assert_eq!(panel.form.text("$LBTOP"), "Emergency Trigger");
    assert_eq!(panel.rows().len(), 1);
    assert_eq!(panel.form.text("$IASSETMANUAL"), "123");
}
