//! Native history panel tests (`CREATEHISTORYGUI`, F28): real Win32 creation
//! from the generated F28 table, non-blocking interaction with synthetic
//! `UiEvent`s, workspace round trips and the blocking `open_history` loop.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use modtool_features::history::{
    AssetOrigin, HISTORY_MAX, History, HistoryLookup, HistoryUiState, LIST_INSET_DEFAULT,
    LIST_INSET_LEGEND, ensure_workspace_extension,
};
use modtool_gui::form::{Kind, Lang, WindowSpec};
use modtool_gui::form_data_extra;
use modtool_gui::history_ui::{
    COL_BACKCOLOR, COL_MODCOLOR, COL_ORGCOLOR, HistoryOptions, HistoryPanel, LEGEND_INSTANCES,
    MemoryLookup, WorkspaceFileDialog, open_history, origin_color,
};
use modtool_gui::native::{CreateOptions, NativeForm, UiEvent, close_window, inspect};
use modtool_gui::resources::Resources;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::Controls::{
    LVCF_TEXT, LVCF_WIDTH, LVCOLUMNW, LVITEMW, LVM_GETCOLUMNW, LVM_SETITEMSTATE,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetWindowLongPtrW, GetWindowRect, GetWindowTextW, IsWindow, IsWindowVisible,
    SendMessageW, WS_EX_TOPMOST,
};

fn resources() -> Resources {
    Resources::discover(None, None, None, None, None)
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

fn sample_lookup() -> MemoryLookup {
    let mut lookup = MemoryLookup::new();
    lookup.insert("15000000", "Cotton", "Product", "Moderate");
    lookup.insert_with_mod_flag("1010052", "Farmer Workforce", "Workforce", "Moderate", true);
    lookup.insert("1400000001", "My Product", "Product", "Colony01");
    // Known GUID without a template: hidden from the list (REFRESHHISTORY 58619).
    lookup.insert("15000001", "", "", "");
    lookup
}

fn sample_history() -> History {
    let mut history = History::new();
    for guid in ["15000000", "1010052", "1400000001", "15000001"] {
        assert!(history.add(guid));
    }
    history
}

fn click(panel: &mut HistoryPanel, var: &str) -> bool {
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

fn double_click(panel: &mut HistoryPanel) -> bool {
    let hwnd = panel.form.hwnd as isize;
    let id = panel.form.control_id_for_var("$LHHISTORYLIST").unwrap();
    panel.handle_event(UiEvent::Notify {
        window: hwnd,
        id,
        code: (-3i32) as u32, // NM_DBLCLK
    })
}

fn press_key(panel: &mut HistoryPanel, vk: u32) -> bool {
    panel.handle_event(UiEvent::Key {
        vk,
        ctrl: false,
        window: panel.form.hwnd as isize,
    })
}

fn select_rows(panel: &HistoryPanel, rows: &[usize]) {
    let hwnd = panel.form.hwnd_by_var("$LHHISTORYLIST").unwrap();
    unsafe {
        let mut clear: LVITEMW = std::mem::zeroed();
        clear.stateMask = 0x2; // LVIS_SELECTED
        clear.state = 0;
        SendMessageW(
            hwnd,
            LVM_SETITEMSTATE,
            usize::MAX,
            &clear as *const LVITEMW as isize,
        );
        for &row in rows {
            let mut item: LVITEMW = std::mem::zeroed();
            item.stateMask = 0x2;
            item.state = 0x2;
            SendMessageW(
                hwnd,
                LVM_SETITEMSTATE,
                row,
                &item as *const LVITEMW as isize,
            );
        }
    }
}

#[derive(Default)]
struct DialogState {
    save: Option<PathBuf>,
    load: Option<PathBuf>,
    calls: Vec<(bool, PathBuf, String)>,
}

#[derive(Clone)]
struct StubDialog(Arc<Mutex<DialogState>>);

impl StubDialog {
    fn new() -> Self {
        Self(Arc::new(Mutex::new(DialogState::default())))
    }

    fn set_save(&self, path: Option<PathBuf>) {
        self.0.lock().unwrap().save = path;
    }

    fn set_load(&self, path: Option<PathBuf>) {
        self.0.lock().unwrap().load = path;
    }

    fn calls(&self) -> Vec<(bool, PathBuf, String)> {
        self.0.lock().unwrap().calls.clone()
    }
}

impl WorkspaceFileDialog for StubDialog {
    fn choose(&self, _owner: HWND, save: bool, dir: &Path, title: &str) -> Option<PathBuf> {
        let mut state = self.0.lock().unwrap();
        state
            .calls
            .push((save, dir.to_path_buf(), title.to_owned()));
        if save {
            state.save.clone()
        } else {
            state.load.clone()
        }
    }
}

#[test]
fn native_window_matches_f28_inventory() {
    let table = form_data_extra::form("F28").expect("F28 form table");
    assert_eq!(table.function, "CREATEHISTORYGUI");
    assert_eq!(table.kind, "panel_dialog");
    assert_eq!(table.inventory_total, 21);
    assert_eq!(table.controls.len(), 21);
    assert!(table.skipped.is_empty());
    assert!(table.menus.is_empty());

    let resources = resources();
    let panel = HistoryPanel::open(
        std::ptr::null_mut(),
        Lang::English,
        &resources,
        HistoryOptions::default(),
    )
    .expect("history panel window is created");
    let form = &panel.form;

    // GUICreate("", 300, $G_GUI_H, $G_GUI_X + $G_GUI_W, $G_GUI_Y, ...) 58642-58646:
    // empty title, 300x692 at (1600, 0) with the canonical 1600x692 editor rect.
    assert_eq!(window_text(form.hwnd), "");
    assert_eq!(window_rect(form.hwnd), (1600, 0, 300, 692));
    assert_eq!(panel.window().title, "");
    assert_eq!(panel.window().width, 300);
    assert_eq!(panel.window().height, 692);
    assert_eq!(panel.window().style, 0x8000_0000); // $WS_POPUP
    assert_eq!(panel.window().exstyle, 0x0008_0080); // $WS_EX_LAYERED | $WS_EX_TOOLWINDOW
    assert_eq!(panel.window_position(), (1600, 0));

    // Descendants: 20 rendered controls (21 inventory rows minus the unstyled
    // duplicate "Original object" label at 58692) + the ListView header.
    let children = inspect::children(form.hwnd);
    let mut by_class: BTreeMap<String, usize> = BTreeMap::new();
    for child in &children {
        *by_class.entry(child.class.clone()).or_default() += 1;
    }
    assert_eq!(children.len(), 21, "{by_class:?}");
    assert_eq!(by_class.get("Static").copied(), Some(12), "{by_class:?}");
    assert_eq!(by_class.get("Button").copied(), Some(7), "{by_class:?}");
    assert_eq!(by_class.get("SysListView32").copied(), Some(1));
    assert_eq!(by_class.get("SysHeader32").copied(), Some(1));

    // Title label 58648, legend labels 58693/58697/58701 (each exactly once).
    let labels: Vec<String> = children
        .iter()
        .filter(|child| child.class == "Static")
        .map(|child| window_text(child.hwnd as HWND))
        .filter(|text| !text.is_empty())
        .collect();
    assert_eq!(labels.iter().filter(|t| t.as_str() == "History").count(), 1);
    assert_eq!(
        labels
            .iter()
            .filter(|t| t.as_str() == "Original object")
            .count(),
        1,
        "legacy duplicate legend label is dropped"
    );
    assert_eq!(
        labels
            .iter()
            .filter(|t| t.as_str() == "Edited object")
            .count(),
        1
    );
    assert_eq!(
        labels
            .iter()
            .filter(|t| t.as_str() == "Created object")
            .count(),
        1
    );
    let title_label = form
        .hwnd_by_instance("F28-I0009")
        .expect("History title label");
    assert_eq!(window_text(title_label), "History");
    assert_eq!(relative_rect(form, title_label), (16, 4, 192, 36));

    // $BTHCLOSE (58654): x = (300 - 80) / 2 = 110, y = 692 - 40 = 652.
    let close = form.hwnd_by_var("$BTHCLOSE").unwrap();
    assert_eq!(relative_rect(form, close), (110, 652, 80, 24));
    assert_eq!(form.text("$BTHCLOSE"), "Close");

    // $LHHISTORYLIST (58657-58659): (8, 48, 252, $GUIH - 192) while the
    // legend ($H_LEGEND = 1) is shown.
    assert_eq!(
        form.kind_by_control_id(form.control_id_for_var("$LHHISTORYLIST").unwrap()),
        Some(Kind::ListView)
    );
    let list = form.hwnd_by_var("$LHHISTORYLIST").unwrap();
    assert_eq!(relative_rect(form, list), (8, 48, 252, 500));
    assert_eq!(panel.list_rect(), (8, 48, 252, 500));
    let columns = listview_columns(list);
    assert_eq!(
        columns
            .iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>(),
        ["Name", "GUID", "Template", "Region"]
    );
    assert_eq!(
        columns.iter().map(|(_, width)| *width).collect::<Vec<_>>(),
        [126, 42, 42, 42]
    );

    // Six bitmap buttons: $GUIW - 36 = 264, $DY sequence 48, 80, 128, 160, 208, 256.
    for (var, expected) in [
        ("$BTHDELETE", (264, 48, 24, 24)),
        ("$BTHCLEAR", (264, 80, 24, 24)),
        ("$BTHSAVE", (264, 128, 24, 24)),
        ("$BTHLOAD", (264, 160, 24, 24)),
        ("$BTHONTOP", (264, 208, 24, 24)),
        ("$BTHLEGEND", (264, 256, 24, 24)),
    ] {
        let hwnd = form.hwnd_by_var(var).unwrap();
        assert_eq!(relative_rect(form, hwnd), expected, "{var}");
    }

    // Three legend entries at y = $GUIH - 132, -108, -84 (58691-58704).
    for (instance, expected, text) in [
        (LEGEND_INSTANCES[0], (8, 560, 252, 24), "Original object"),
        (LEGEND_INSTANCES[1], (8, 584, 252, 24), "Edited object"),
        (LEGEND_INSTANCES[2], (8, 608, 252, 24), "Created object"),
    ] {
        let hwnd = form.hwnd_by_instance(instance).unwrap();
        assert_eq!(relative_rect(form, hwnd), expected, "{instance}");
        assert_eq!(window_text(hwnd), text);
    }
    assert!(form.hwnd_by_instance("F28-I0018").is_none());

    // Empty history: UPDATEHISTORYBUTTONS fixed stub → Delete/Save disabled.
    assert!(!form.is_enabled_var("$BTHDELETE"));
    assert!(form.is_enabled_var("$BTHCLEAR"));
    assert!(!form.is_enabled_var("$BTHSAVE"));
    assert!(form.is_enabled_var("$BTHLOAD"));
}

#[test]
fn synthetic_workspace_rows_select_confirm_and_cancel() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = dir.path().join("Workspace");
    let seed = sample_history();
    let seed_path = seed.write_workspace(&workspace.join("seed")).unwrap();
    assert_eq!(
        seed_path,
        ensure_workspace_extension(&workspace.join("seed")),
        ".wsp is appended by the backend"
    );
    assert_eq!(seed_path.file_name().unwrap(), "seed.wsp");

    let dialog = StubDialog::new();
    dialog.set_load(Some(PathBuf::from("seed.wsp"))); // relative to $APPWSP
    let panel = HistoryPanel::open(
        std::ptr::null_mut(),
        Lang::English,
        &resources(),
        HistoryOptions::new()
            .with_workspace_dir(&workspace)
            .with_current_guid("15000000")
            .with_lookup(Box::new(sample_lookup()))
            .with_editor_rect(100, 50, 1600, 692)
            .with_workspace_dialog(Box::new(dialog.clone())),
    )
    .expect("history panel");
    let mut panel = panel;
    // $GUIX = $G_GUI_X + $G_GUI_W = 1700, $GUIY = $G_GUI_Y = 50.
    assert_eq!(window_rect(panel.form.hwnd), (1700, 50, 300, 692));
    assert_eq!(panel.rows().len(), 0);
    assert_eq!(panel.form.listview_count("$LHHISTORYLIST"), 0);
    assert_eq!(
        panel.state(),
        HistoryUiState {
            visible: true,
            on_top: false,
            legend: true,
        }
    );

    // $BTHLOAD through the dialog seam: FILEDLG returns "seed.wsp" relative to
    // $APPWSP; the backend parses [history] and clears/skips nothing here.
    assert!(!click(&mut panel, "$BTHLOAD"));
    assert_eq!(
        dialog.calls(),
        vec![(false, workspace.clone(), "Load workspace".to_owned())]
    );
    assert_eq!(panel.form.listview_count("$LHHISTORYLIST"), 3);
    assert_eq!(
        panel.form.listview_cells("$LHHISTORYLIST", 0, 4),
        ["Cotton", "15000000", "Product", "Moderate"]
    );
    assert_eq!(
        panel.form.listview_cells("$LHHISTORYLIST", 1, 4),
        ["Farmer Workforce", "1010052", "Workforce", "Moderate"]
    );
    assert_eq!(
        panel.form.listview_cells("$LHHISTORYLIST", 2, 4),
        ["My Product", "1400000001", "Product", "Colony01"]
    );
    assert_eq!(panel.rows().len(), 3);
    assert_eq!(panel.rows()[0].origin, AssetOrigin::Original);
    assert_eq!(panel.rows()[1].origin, AssetOrigin::Edited);
    assert_eq!(panel.rows()[2].origin, AssetOrigin::Created);
    assert_eq!(panel.row_origin(0), Some(AssetOrigin::Original));
    assert_eq!(panel.row_origin(1), Some(AssetOrigin::Edited));
    assert_eq!(panel.row_origin(2), Some(AssetOrigin::Created));
    assert_eq!(panel.row_origin(3), None);
    // Hidden entry without a template stays in $G_HISTORY (REFRESHHISTORY skips it).
    assert_eq!(
        panel.history().entries(),
        &["15000000", "1010052", "1400000001", "15000001"]
    );
    assert_eq!(panel.last_status(), Some("Success."));
    assert_eq!(panel.last_loaded_path(), Some(seed_path.as_path()));
    assert!(panel.buttons().can_delete);
    assert!(panel.buttons().can_save);
    assert!(panel.form.is_enabled_var("$BTHDELETE"));
    assert!(panel.form.is_enabled_var("$BTHSAVE"));

    // Selection getters read the real ListView state.
    panel.form.listview_select("$LHHISTORYLIST", 1);
    assert_eq!(panel.selected_row(), Some(1));
    assert_eq!(panel.selected_guid().as_deref(), Some("1010052"));

    // Double-click (NM_DBLCLK → $GH_DBLCLK = 1, CHECKHISTORY 58474-58479):
    // GUID column of the selected row becomes the LOADOBJECT request.
    assert!(double_click(&mut panel));
    assert!(panel.is_finished());
    assert!(panel.is_accepted());
    assert!(
        panel.is_visible(),
        "the original panel stays open after LOADOBJECT"
    );
    let result = panel.result().expect("accepted result");
    assert_eq!(result.load_guid, "1010052");
    assert_eq!(result.history, sample_history());
    assert_eq!(result.history_current, 0);
    assert!(result.ui.visible);
    assert_eq!(panel.take_load_request().as_deref(), Some("1010052"));
    assert_eq!(panel.take_load_request(), None);

    // Non-modal editor flow: acknowledge() keeps using the same panel.
    panel.acknowledge();
    assert!(!panel.is_finished());
    assert!(!panel.is_accepted());
    assert!(panel.result().is_none());
    panel.form.listview_select("$LHHISTORYLIST", 2);
    assert_eq!(panel.selected_guid().as_deref(), Some("1400000001"));
    assert!(press_key(&mut panel, 0x0D)); // Enter confirms the selected row
    assert!(panel.is_accepted());
    let result = panel.take_result().expect("Enter result");
    assert_eq!(result.load_guid, "1400000001");
    assert_eq!(panel.take_load_request().as_deref(), Some("1400000001"));

    // Enter with no selection does not confirm.
    panel.acknowledge();
    select_rows(&panel, &[]);
    assert!(!press_key(&mut panel, 0x0D));
    assert!(!panel.is_finished());
    assert!(!panel.is_accepted());

    // Esc → HIDEHISTORY (cancelled, no result, no load request).
    panel.form.listview_select("$LHHISTORYLIST", 0);
    assert!(press_key(&mut panel, 0x1B));
    assert!(panel.is_finished());
    assert!(!panel.is_accepted());
    assert!(!panel.is_visible());
    assert!(!panel.form.is_visible());
    assert!(panel.result().is_none());
    assert_eq!(panel.take_load_request(), None);
    assert!(!press_key(&mut panel, 0x1B), "hidden panel ignores keys");

    // SHOWHISTORY / HIDEHISTORY (58628-58640) via the visibility toggle.
    panel.show();
    assert!(panel.is_visible());
    assert!(panel.form.is_visible());
    assert!(!panel.is_finished());
    assert!(!panel.toggle_visible());
    assert!(!panel.is_visible());
    assert!(panel.toggle_visible());
    assert!(panel.is_visible());

    // $BTHCLOSE (58579-58581) cancels and hides.
    assert!(click(&mut panel, "$BTHCLOSE"));
    assert!(panel.is_finished());
    assert!(!panel.is_accepted());
    assert!(!panel.is_visible());
    assert!(panel.result().is_none());

    // WM_CLOSE behaves the same (CHECKHISTORY + HIDEHISTORY).
    panel.show();
    assert!(panel.handle_event(UiEvent::Close {
        window: panel.form.hwnd as isize,
    }));
    assert!(panel.is_finished() && !panel.is_accepted() && !panel.is_visible());

    // HISTADDTHIS (52068-52074): add_guid validates through History::add and
    // always refreshes. Unknown-template GUIDs are added but hidden.
    panel.show();
    assert!(!panel.add_guid(""));
    assert!(!panel.add_guid("15000000"), "duplicate is rejected");
    assert!(panel.add_guid("15000002"), "new valid GUID is stored");
    assert_eq!(panel.history().len(), 5);
    assert_eq!(panel.form.listview_count("$LHHISTORYLIST"), 3);
    panel.add_guid("1400000001");
    assert!(!panel.add_guid("1400000001"));
    assert_eq!(panel.history().len(), 5);

    // choice_entries ($M_HIST_SHOW, 58599-58606) lists every non-empty entry.
    assert_eq!(
        panel.choice_entries(),
        vec![
            "15000000".to_owned(),
            "1010052".to_owned(),
            "1400000001".to_owned(),
            "15000001".to_owned(),
            "15000002".to_owned()
        ]
    );

    // Without a lookup no template is known, so no rows are listed.
    let empty = HistoryPanel::open(
        std::ptr::null_mut(),
        Lang::English,
        &resources(),
        HistoryOptions::new()
            .with_workspace_dir(&workspace)
            .with_history(sample_history()),
    )
    .expect("history panel without lookup");
    assert_eq!(empty.rows().len(), 0);
    assert_eq!(empty.form.listview_count("$LHHISTORYLIST"), 0);
    assert_eq!(empty.history().len(), 4);
}

#[test]
fn workspace_buttons_clear_delete_and_overwrite() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = dir.path().join("Workspace");
    let dialog = StubDialog::new();
    dialog.set_save(Some(PathBuf::from("plan"))); // no extension: backend appends .wsp
    let notifications: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let notified = notifications.clone();
    let confirmations: Arc<Mutex<Vec<PathBuf>>> = Arc::new(Mutex::new(Vec::new()));
    let confirmed = confirmations.clone();
    let allow_overwrite = Arc::new(AtomicBool::new(false));
    let allow = allow_overwrite.clone();
    let mut panel = HistoryPanel::open(
        std::ptr::null_mut(),
        Lang::English,
        &resources(),
        HistoryOptions::new()
            .with_workspace_dir(&workspace)
            .with_current_guid("15000000")
            .with_history(sample_history())
            .with_lookup(Box::new(sample_lookup()))
            .with_workspace_dialog(Box::new(dialog.clone()))
            .with_confirm_overwrite(move |path| {
                confirmed.lock().unwrap().push(path.to_path_buf());
                allow.load(Ordering::SeqCst)
            })
            .with_notify(move |message| notified.lock().unwrap().push(message.to_owned())),
    )
    .expect("history panel");
    assert_eq!(panel.form.listview_count("$LHHISTORYLIST"), 3);

    // $BTHSAVE: FILEDLG("Save workspace", $APPWSP, "*.wsp") then write. The
    // relative name "plan" is resolved in $APPWSP and gets ".wsp" appended.
    assert!(!click(&mut panel, "$BTHSAVE"));
    assert_eq!(
        dialog.calls(),
        vec![(true, workspace.clone(), "Save workspace".to_owned())]
    );
    let plan_wsp = ensure_workspace_extension(&workspace.join("plan"));
    assert_eq!(plan_wsp.file_name().unwrap(), "plan.wsp");
    assert_eq!(panel.last_saved_path(), Some(plan_wsp.as_path()));
    assert_eq!(
        fs::read_to_string(&plan_wsp).unwrap(),
        "[history]\r\n15000000\r\n1010052\r\n1400000001\r\n15000001\r\n"
    );
    assert_eq!(panel.last_status(), Some("Success."));
    assert_eq!(notifications.lock().unwrap().as_slice(), ["Success."]);
    assert!(confirmations.lock().unwrap().is_empty());

    // $BTHCLEAR (58571-58578): clear, reset $G_HISTORY_CURRENT and seed
    // $G_HISTORY[0] with GUICtrlRead($IGUID).
    panel.form.listview_select("$LHHISTORYLIST", 0);
    assert!(!click(&mut panel, "$BTHCLEAR"));
    assert_eq!(panel.history().entries(), &["15000000"]);
    assert_eq!(panel.history_current(), 0);
    assert_eq!(panel.form.listview_count("$LHHISTORYLIST"), 1);
    // REFRESHHISTORY keeps the previous selection index when still valid (58626).
    assert_eq!(panel.selected_row(), Some(0));
    assert_eq!(panel.selected_guid().as_deref(), Some("15000000"));

    // Clearing with an empty current GUID leaves the history empty; the
    // fixed UPDATEHISTORYBUTTONS disables Delete/Save and keeps Clear/Load.
    panel.set_current_guid("");
    assert!(!click(&mut panel, "$BTHCLEAR"));
    assert!(panel.history().is_empty());
    assert_eq!(panel.form.listview_count("$LHHISTORYLIST"), 0);
    assert!(!panel.form.is_enabled_var("$BTHDELETE"));
    assert!(panel.form.is_enabled_var("$BTHCLEAR"));
    assert!(!panel.form.is_enabled_var("$BTHSAVE"));
    assert!(panel.form.is_enabled_var("$BTHLOAD"));

    // Saving an empty history is refused (button disabled + guard).
    let calls_before = dialog.calls().len();
    assert!(!click(&mut panel, "$BTHSAVE"));
    assert_eq!(dialog.calls().len(), calls_before);

    // Seed from the current GUID, then rebuild the sample stack.
    panel.set_current_guid("1010052");
    assert!(!click(&mut panel, "$BTHCLEAR"));
    assert_eq!(panel.history().entries(), &["1010052"]);
    assert!(panel.add_guid("1400000001"));
    assert!(panel.add_guid("15000001"));
    assert!(panel.add_guid("15000000"));
    assert_eq!(
        panel.history().entries(),
        &["1010052", "1400000001", "15000001", "15000000"]
    );
    assert_eq!(panel.form.listview_count("$LHHISTORYLIST"), 3);

    // $BTHDELETE: selected row 1 is history index 1; the hidden entry
    // ("15000001", no template) is preserved (fixed defect).
    panel.form.listview_select("$LHHISTORYLIST", 1);
    assert_eq!(panel.selected_guid().as_deref(), Some("1400000001"));
    assert!(!click(&mut panel, "$BTHDELETE"));
    assert_eq!(
        panel.history().entries(),
        &["1010052", "15000001", "15000000"]
    );
    assert_eq!(panel.form.listview_count("$LHHISTORYLIST"), 2);
    assert_eq!(panel.selected_row(), None);
    assert!(panel.form.is_enabled_var("$BTHDELETE"));

    // Delete with no selection is a no-op.
    assert!(!click(&mut panel, "$BTHDELETE"));
    assert_eq!(
        panel.history().entries(),
        &["1010052", "15000001", "15000000"]
    );

    // Multi-row selection deletes every selected row.
    select_rows(&panel, &[0, 1]);
    assert_eq!(panel.delete_selected(), 2);
    assert_eq!(panel.history().entries(), &["15000001"]);
    assert_eq!(panel.form.listview_count("$LHHISTORYLIST"), 0);
    assert!(
        panel.buttons().can_save,
        "hidden entry still counts as history"
    );
    assert!(panel.form.is_enabled_var("$BTHSAVE"));

    // Save over an existing file: YESNO("", GT("Overwrite")) = No keeps the
    // file untouched and does not report success.
    assert!(!click(&mut panel, "$BTHSAVE"));
    assert_eq!(
        confirmations.lock().unwrap().as_slice(),
        std::slice::from_ref(&plan_wsp)
    );
    assert_eq!(
        fs::read_to_string(&plan_wsp).unwrap(),
        "[history]\r\n15000000\r\n1010052\r\n1400000001\r\n15000001\r\n"
    );
    assert_eq!(notifications.lock().unwrap().len(), 1);

    // Yes overwrites atomically with the current stack.
    allow_overwrite.store(true, Ordering::SeqCst);
    assert!(!click(&mut panel, "$BTHSAVE"));
    assert_eq!(confirmations.lock().unwrap().len(), 2);
    assert_eq!(
        fs::read_to_string(&plan_wsp).unwrap(),
        "[history]\r\n15000001\r\n"
    );
    assert_eq!(notifications.lock().unwrap().len(), 2);
    assert_eq!(panel.last_status(), Some("Success."));

    // ".WSP" suffix is kept as-is (case-insensitive ensure_workspace_extension).
    dialog.set_save(Some(PathBuf::from("PLAN.WSP")));
    assert!(!click(&mut panel, "$BTHSAVE"));
    let upper = workspace.join("PLAN.WSP");
    assert!(upper.is_file());
    assert!(!workspace.join("PLAN.WSP.wsp").exists());
    assert_eq!(confirmations.lock().unwrap().last(), Some(&upper));
    assert_eq!(
        fs::read_to_string(&upper).unwrap(),
        "[history]\r\n15000001\r\n"
    );

    // Cancelled Save dialog is a no-op.
    let calls_before = dialog.calls().len();
    dialog.set_save(None);
    assert!(!click(&mut panel, "$BTHSAVE"));
    assert_eq!(dialog.calls().len(), calls_before + 1);
    assert_eq!(confirmations.lock().unwrap().len(), 3);
    assert_eq!(notifications.lock().unwrap().len(), 3);

    // $BTHLOAD cancel is a no-op (deviation from the source FileOpen("")).
    dialog.set_load(None);
    assert!(!click(&mut panel, "$BTHLOAD"));
    assert_eq!(panel.history().entries(), &["15000001"]);
    assert_eq!(panel.last_status(), Some("Success."));
    assert_eq!(notifications.lock().unwrap().len(), 3);

    // $BTHLOAD read error reports STATUS and keeps the current history.
    dialog.set_load(Some(PathBuf::from("missing.wsp")));
    assert!(!click(&mut panel, "$BTHLOAD"));
    let status = panel.last_status().unwrap().to_owned();
    assert!(status.starts_with("ERROR reading from "), "{status}");
    assert!(status.contains("missing.wsp"));
    assert_eq!(panel.history().entries(), &["15000001"]);
    assert_eq!(panel.form.listview_count("$LHHISTORYLIST"), 0);
    assert_eq!(notifications.lock().unwrap().len(), 4);

    // $BTHLOAD round trip of another workspace written by the backend.
    let mut other = History::new();
    assert!(other.add("15000000"));
    assert!(other.add("1400000001"));
    let other_path = other.write_workspace(&workspace.join("other")).unwrap();
    dialog.set_load(Some(PathBuf::from("other.wsp")));
    assert!(!click(&mut panel, "$BTHLOAD"));
    assert_eq!(panel.history(), &other);
    assert_eq!(panel.last_loaded_path(), Some(other_path.as_path()));
    assert_eq!(panel.form.listview_count("$LHHISTORYLIST"), 2);
    assert_eq!(
        panel.form.listview_cells("$LHHISTORYLIST", 1, 4),
        ["My Product", "1400000001", "Product", "Colony01"]
    );
    let report = panel.last_parse().expect("workspace parse report");
    assert!(report.section_found);
    assert_eq!(
        report.entries,
        vec!["15000000".to_owned(), "1400000001".to_owned()]
    );
    assert_eq!(report.skipped_invalid, 0);
    assert_eq!(report.skipped_duplicate, 0);
    assert_eq!(report.truncated, 0);
    assert_eq!(panel.last_status(), Some("Success."));
    assert_eq!(notifications.lock().unwrap().len(), 5);
}

struct NumericLookup;

impl HistoryLookup for NumericLookup {
    fn text_for_id(&self, guid: &str) -> String {
        format!("Object {guid}")
    }

    fn template(&self, guid: &str) -> String {
        if guid.chars().all(|c| c.is_ascii_digit()) {
            "Product".to_owned()
        } else {
            String::new()
        }
    }

    fn region(&self, _guid: &str) -> String {
        "Old World".to_owned()
    }
}

#[test]
fn history_max_cap_behaviour() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = dir.path().join("Workspace");
    fs::create_dir_all(&workspace).unwrap();

    // Backend capacity is 640 ($G_HISTORY_MAX, source 38335).
    let mut full = History::new();
    for index in 1..=HISTORY_MAX {
        assert!(full.add(&index.to_string()));
    }
    assert_eq!(full.len(), HISTORY_MAX);
    assert_eq!(full.capacity(), HISTORY_MAX);
    assert!(!full.add("641"), "641st entry is rejected");

    let dialog = StubDialog::new();
    let mut panel = HistoryPanel::open(
        std::ptr::null_mut(),
        Lang::English,
        &resources(),
        HistoryOptions::new()
            .with_workspace_dir(&workspace)
            .with_lookup(Box::new(NumericLookup))
            .with_history(full)
            .with_workspace_dialog(Box::new(dialog.clone())),
    )
    .expect("history panel with 640 entries");
    assert_eq!(panel.history().len(), HISTORY_MAX);
    assert_eq!(panel.form.listview_count("$LHHISTORYLIST"), HISTORY_MAX);
    assert_eq!(panel.rows().len(), HISTORY_MAX);
    assert_eq!(
        panel
            .form
            .listview_cells("$LHHISTORYLIST", HISTORY_MAX - 1, 4),
        ["Object 640", "640", "Product", "Old World"]
    );
    assert!(!panel.add_guid("641"));
    assert!(!panel.add_guid("1"));
    assert_eq!(panel.history().len(), HISTORY_MAX);
    assert_eq!(panel.form.listview_count("$LHHISTORYLIST"), HISTORY_MAX);

    // An incoming History with a larger capacity is bounded to HISTORY_MAX.
    let mut oversized = History::with_capacity(1000);
    for index in 1..=700 {
        assert!(oversized.add(&index.to_string()));
    }
    let oversized_panel = HistoryPanel::open(
        std::ptr::null_mut(),
        Lang::English,
        &resources(),
        HistoryOptions::new()
            .with_workspace_dir(&workspace)
            .with_lookup(Box::new(NumericLookup))
            .with_history(oversized),
    )
    .expect("bounded panel");
    assert_eq!(oversized_panel.history().capacity(), HISTORY_MAX);
    assert_eq!(oversized_panel.history().len(), HISTORY_MAX);
    assert_eq!(
        oversized_panel.form.listview_count("$LHHISTORYLIST"),
        HISTORY_MAX
    );

    // Loading a workspace with 645 lines truncates at HISTORY_MAX and reports
    // the overflow (fixed CHECKHISTORY BTHLOAD overrun).
    let mut raw = String::from("[history]\r\n");
    for index in 1..=645 {
        raw.push_str(&index.to_string());
        raw.push_str("\r\n");
    }
    fs::write(workspace.join("too-many.wsp"), raw).unwrap();
    dialog.set_load(Some(PathBuf::from("too-many.wsp")));
    assert!(!click(&mut panel, "$BTHLOAD"));
    assert_eq!(panel.history().len(), HISTORY_MAX);
    assert_eq!(panel.form.listview_count("$LHHISTORYLIST"), HISTORY_MAX);
    let report = panel.last_parse().expect("parse report");
    assert_eq!(report.entries.len(), HISTORY_MAX);
    assert_eq!(report.truncated, 5);
    assert_eq!(report.skipped_invalid, 0);
    assert_eq!(report.skipped_duplicate, 0);
    assert_eq!(
        panel.history().entries().last().map(String::as_str),
        Some("640")
    );
    assert_eq!(panel.last_status(), Some("Success."));

    // Invalid, duplicate and trailing-section lines follow parse_workspace.
    let messy = "[history]\r\n1\r\nbogus\r\n1\r\n2\r\n[other]\r\n3\r\n";
    fs::write(workspace.join("messy.wsp"), messy).unwrap();
    dialog.set_load(Some(PathBuf::from("messy.wsp")));
    assert!(!click(&mut panel, "$BTHLOAD"));
    assert_eq!(panel.history().entries(), &["1", "2"]);
    assert_eq!(panel.form.listview_count("$LHHISTORYLIST"), 2);
    let report = panel.last_parse().expect("parse report");
    assert!(report.section_found);
    assert_eq!(report.skipped_invalid, 1);
    assert_eq!(report.skipped_duplicate, 1);
    assert_eq!(report.truncated, 0);
}

#[test]
fn legend_on_top_language_and_row_colours() {
    let resources = resources();
    let mut panel = HistoryPanel::open(
        std::ptr::null_mut(),
        Lang::English,
        &resources,
        HistoryOptions::new()
            .with_lookup(Box::new(sample_lookup()))
            .with_history(sample_history())
            .with_editor_rect(0, 0, 1600, 692),
    )
    .expect("history panel");
    let list = panel.form.hwnd_by_var("$LHHISTORYLIST").unwrap();

    // Initial globals: $H_LEGEND = 1, $H_ONTOP = 0 (39602-39603). The legend
    // is visible and the list uses the legend inset ($GUIH - 192 = 500).
    assert_eq!(
        panel.state(),
        HistoryUiState {
            visible: true,
            on_top: false,
            legend: true,
        }
    );
    assert_eq!(panel.list_rect(), (8, 48, 252, 500));
    assert_eq!(panel.list_rect().3, 692 - LIST_INSET_LEGEND);
    assert_eq!(relative_rect(&panel.form, list), (8, 48, 252, 500));
    for instance in LEGEND_INSTANCES {
        let hwnd = panel.form.hwnd_by_instance(instance).unwrap();
        assert_ne!(unsafe { IsWindowVisible(hwnd) }, 0, "{instance} visible");
    }

    // Legend colours: COLORCTRL (67504-67512) / ASSETTYPE (67514-67522).
    let spec = |instance: &str| {
        panel
            .form
            .specs
            .iter()
            .find(|spec| spec.instance == instance)
            .unwrap()
    };
    assert_eq!(spec(LEGEND_INSTANCES[0]).bg, COL_BACKCOLOR);
    assert_eq!(spec(LEGEND_INSTANCES[1]).bg, COL_ORGCOLOR);
    assert_eq!(spec(LEGEND_INSTANCES[2]).bg, COL_MODCOLOR);
    assert_eq!(origin_color(AssetOrigin::Original), COL_BACKCOLOR);
    assert_eq!(origin_color(AssetOrigin::Edited), COL_ORGCOLOR);
    assert_eq!(origin_color(AssetOrigin::Created), COL_MODCOLOR);
    assert_eq!(panel.row_origin(0), Some(AssetOrigin::Original));
    assert_eq!(panel.row_origin(1), Some(AssetOrigin::Edited));
    assert_eq!(panel.row_origin(2), Some(AssetOrigin::Created));
    // Per-row backgrounds are painted on the real ListView (RGB row colours
    // matching the legend / origin_color values).
    assert_eq!(
        panel.form.listview_row_color("$LHHISTORYLIST", 0),
        Some(COL_BACKCOLOR as u32)
    );
    assert_eq!(
        panel.form.listview_row_color("$LHHISTORYLIST", 1),
        Some(COL_ORGCOLOR as u32)
    );
    assert_eq!(
        panel.form.listview_row_color("$LHHISTORYLIST", 2),
        Some(COL_MODCOLOR as u32)
    );
    assert_eq!(panel.form.listview_row_color("$LHHISTORYLIST", 3), None);

    // $BTHLEGEND: hide the legend and grow the list to $GUIH - 100 = 592.
    // (Fixed: the source also toggled WinSetOnTop here and swapped the heights.)
    assert!(!click(&mut panel, "$BTHLEGEND"));
    assert!(!panel.legend());
    assert!(!panel.on_top());
    assert_eq!(panel.list_rect(), (8, 48, 252, 592));
    assert_eq!(panel.list_rect().3, 692 - LIST_INSET_DEFAULT);
    assert_eq!(relative_rect(&panel.form, list), (8, 48, 252, 592));
    let topmost = unsafe { GetWindowLongPtrW(panel.form.hwnd, GWL_EXSTYLE) } as u32;
    assert_eq!(
        topmost & WS_EX_TOPMOST,
        0,
        "legend toggle must not pin the window"
    );
    for instance in LEGEND_INSTANCES {
        let hwnd = panel.form.hwnd_by_instance(instance).unwrap();
        assert_eq!(unsafe { IsWindowVisible(hwnd) }, 0, "{instance} hidden");
    }

    // Toggling again restores the legend layout.
    assert!(!click(&mut panel, "$BTHLEGEND"));
    assert!(panel.legend());
    assert_eq!(panel.list_rect(), (8, 48, 252, 500));
    assert_eq!(relative_rect(&panel.form, list), (8, 48, 252, 500));
    for instance in LEGEND_INSTANCES {
        let hwnd = panel.form.hwnd_by_instance(instance).unwrap();
        assert_ne!(unsafe { IsWindowVisible(hwnd) }, 0, "{instance} visible");
    }

    // $BTHONTOP: WinSetOnTop($HISTORYGUI, "", 1/0).
    assert!(!click(&mut panel, "$BTHONTOP"));
    assert!(panel.on_top());
    let topmost = unsafe { GetWindowLongPtrW(panel.form.hwnd, GWL_EXSTYLE) } as u32;
    assert_ne!(topmost & WS_EX_TOPMOST, 0, "WS_EX_TOPMOST set");
    assert!(panel.legend(), "pin toggle leaves the legend alone");
    assert_eq!(panel.list_rect(), (8, 48, 252, 500));
    assert!(!click(&mut panel, "$BTHONTOP"));
    assert!(!panel.on_top());
    let topmost = unsafe { GetWindowLongPtrW(panel.form.hwnd, GWL_EXSTYLE) } as u32;
    assert_eq!(topmost & WS_EX_TOPMOST, 0);

    // Language switch (GUISWITCHLANG/RELOADAPP): rebuild in German while
    // preserving history, rows, selection, legend and window placement.
    panel.form.listview_select("$LHHISTORYLIST", 1);
    let old_hwnd = panel.form.hwnd;
    panel.set_language(Lang::German).expect("German rebuild");
    assert_eq!(panel.lang, Lang::German);
    assert_eq!(panel.form.lang, Lang::German);
    assert_eq!(unsafe { IsWindow(old_hwnd) }, 0, "old form is destroyed");
    assert_eq!(window_rect(panel.form.hwnd), (1600, 0, 300, 692));
    assert_eq!(window_text(panel.form.hwnd), "");
    assert_eq!(panel.form.text("$BTHCLOSE"), "Schließen");
    assert_eq!(
        window_text(panel.form.hwnd_by_instance(LEGEND_INSTANCES[0]).unwrap()),
        "Original-Objekt"
    );
    assert_eq!(
        window_text(panel.form.hwnd_by_instance(LEGEND_INSTANCES[1]).unwrap()),
        "Bearbeitetes Objekt"
    );
    assert_eq!(
        window_text(panel.form.hwnd_by_instance(LEGEND_INSTANCES[2]).unwrap()),
        "Neu erzeugtes Objekt"
    );
    assert_eq!(
        panel
            .form
            .specs
            .iter()
            .find(|spec| spec.var == "$BTHDELETE")
            .unwrap()
            .tooltip(Lang::German),
        "Löschen"
    );
    assert_eq!(panel.form.text("$BTHDELETE"), "");
    assert_eq!(panel.form.listview_count("$LHHISTORYLIST"), 3);
    assert_eq!(
        panel.form.listview_cells("$LHHISTORYLIST", 1, 4),
        ["Farmer Workforce", "1010052", "Workforce", "Moderate"]
    );
    let new_list = panel.form.hwnd_by_var("$LHHISTORYLIST").unwrap();
    // Row colours are repainted on the rebuilt form.
    assert_eq!(
        panel.form.listview_row_color("$LHHISTORYLIST", 0),
        Some(COL_BACKCOLOR as u32)
    );
    assert_eq!(
        panel.form.listview_row_color("$LHHISTORYLIST", 1),
        Some(COL_ORGCOLOR as u32)
    );
    assert_eq!(
        panel.form.listview_row_color("$LHHISTORYLIST", 2),
        Some(COL_MODCOLOR as u32)
    );
    let columns = listview_columns(new_list);
    assert_eq!(
        columns
            .iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>(),
        ["Name", "GUID", "Template", "Region"]
    );
    assert_eq!(
        columns.iter().map(|(_, width)| *width).collect::<Vec<_>>(),
        [126, 42, 42, 42]
    );
    assert_eq!(panel.selected_guid().as_deref(), Some("1010052"));
    assert!(panel.form.is_enabled_var("$BTHDELETE"));
    assert!(panel.form.is_enabled_var("$BTHSAVE"));
    assert_eq!(panel.list_rect(), (8, 48, 252, 500));
    assert!(panel.legend());
    assert_eq!(relative_rect(&panel.form, new_list), (8, 48, 252, 500));
    // Double-click still resolves the new list control id after the rebuild.
    assert!(double_click(&mut panel));
    assert_eq!(panel.take_load_request().as_deref(), Some("1010052"));
    panel.acknowledge();

    // Toggle the legend off, then switch back to English: state survives.
    assert!(!click(&mut panel, "$BTHLEGEND"));
    assert!(!panel.legend());
    panel.set_language(Lang::English).expect("English rebuild");
    assert_eq!(panel.lang, Lang::English);
    assert_eq!(panel.form.text("$BTHCLOSE"), "Close");
    assert_eq!(
        window_text(panel.form.hwnd_by_instance(LEGEND_INSTANCES[0]).unwrap()),
        "Original object"
    );
    assert!(!panel.legend());
    assert_eq!(panel.list_rect(), (8, 48, 252, 592));
    let final_list = panel.form.hwnd_by_var("$LHHISTORYLIST").unwrap();
    assert_eq!(relative_rect(&panel.form, final_list), (8, 48, 252, 592));
    for instance in LEGEND_INSTANCES {
        let hwnd = panel.form.hwnd_by_instance(instance).unwrap();
        assert_eq!(unsafe { IsWindowVisible(hwnd) }, 0, "{instance} hidden");
    }
    assert_eq!(panel.selected_guid().as_deref(), Some("1010052"));
    assert_eq!(
        panel
            .form
            .specs
            .iter()
            .find(|spec| spec.var == "$BTHSAVE")
            .unwrap()
            .tooltip(Lang::English),
        "Save"
    );
    assert_eq!(panel.toggle_language().unwrap(), ());
    assert_eq!(panel.lang, Lang::German);
    // Unrelated events are ignored.
    assert!(!panel.handle_event(UiEvent::Command {
        window: 0,
        id: 0,
        code: 0,
    }));
}

#[test]
fn blocking_open_history_modal_loop_cancel_and_confirm() {
    let resources = resources();
    let parent_window = WindowSpec {
        title: "parent",
        width: 200,
        height: 100,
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
            position: Some((0, 0)),
            owner: None,
            manual_guid: false,
            hidden: false,
            initial_text: &[],
            owner_offset: None,
        },
    )
    .expect("parent window");
    let parent_hwnd = parent_form.hwnd;

    // Cancelled session: the hook observes the disabled parent, then posts a
    // real WM_CLOSE to the panel; open_history pumps it and returns None.
    let disabled_in_hook = Arc::new(AtomicBool::new(false));
    let flag = disabled_in_hook.clone();
    let options = HistoryOptions::new()
        .with_history(sample_history())
        .with_lookup(Box::new(sample_lookup()))
        .with_editor_rect(0, 0, 1600, 692)
        .with_on_opened(move |panel| {
            flag.store(
                unsafe { IsWindowEnabled(parent_hwnd) == 0 },
                Ordering::SeqCst,
            );
            assert_eq!(window_rect(panel.form.hwnd), (1600, 0, 300, 692));
            assert_eq!(panel.rows().len(), 3);
            assert!(panel.is_visible());
            close_window(panel.form.hwnd);
        });
    let result = open_history(parent_form.hwnd, Lang::English, &resources, options);
    assert!(result.is_none(), "closed panel is cancelled");
    assert!(
        disabled_in_hook.load(Ordering::SeqCst),
        "parent is disabled while the modal loop runs"
    );
    assert!(
        unsafe { IsWindowEnabled(parent_form.hwnd) != 0 },
        "parent is re-enabled after the panel closes"
    );

    // Confirmed session: the editor rect defaults to the parent rect (200x100
    // at 0,0 → panel opens at (200, 0), height clamped to 240). The hook
    // selects row 2 and confirms with a double-click; the result carries the
    // LOADOBJECT GUID and the final history state.
    let confirmed = Arc::new(AtomicBool::new(false));
    let was_disabled = confirmed.clone();
    let options = HistoryOptions::new()
        .with_history(sample_history())
        .with_lookup(Box::new(sample_lookup()))
        .with_on_opened(move |panel| {
            was_disabled.store(
                unsafe { IsWindowEnabled(parent_hwnd) == 0 },
                Ordering::SeqCst,
            );
            assert_eq!(window_rect(panel.form.hwnd), (200, 0, 300, 240));
            assert_eq!(panel.list_rect(), (8, 48, 252, 240 - LIST_INSET_LEGEND));
            panel.form.listview_select("$LHHISTORYLIST", 2);
            assert!(double_click(panel));
        });
    let result = open_history(parent_form.hwnd, Lang::English, &resources, options)
        .expect("confirmed row is returned");
    assert!(confirmed.load(Ordering::SeqCst));
    assert_eq!(result.load_guid, "1400000001");
    assert_eq!(
        result.history.entries(),
        &["15000000", "1010052", "1400000001", "15000001"]
    );
    assert_eq!(result.history_current, 0);
    assert_eq!(
        result.ui,
        HistoryUiState {
            visible: true,
            on_top: false,
            legend: true,
        }
    );
    assert!(unsafe { IsWindowEnabled(parent_form.hwnd) != 0 });
}
