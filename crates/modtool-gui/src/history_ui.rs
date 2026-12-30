//! Native history side panel (`CREATEHISTORYGUI`, F28) on the ported
//! history / workspace backend ([`modtool_features::history`]).
//!
//! Source: `_research/autoit/AssetEditor.decoded.au3` (SHA-256
//! `0D2723C6…EF22F716`). Every line number below refers to that file.
//!
//! # AutoIt line map
//!
//! | AutoIt function / branch | Lines | Rust |
//! |---|---|---|
//! | `CREATEHISTORYGUI` | 58641-58706 | [`HistoryPanel::open`], [`history_window_spec`], [`history_controls`] |
//! | `CREATEWINDOW` chrome (`top_clear`, `back_*`) | 67711-67732 (call 58647) | F28 rows `F28-I0001`..`F28-I0008` |
//! | `SHOWHISTORY` | 58628-58635 | [`HistoryPanel::open`] / [`HistoryPanel::show`] |
//! | `HIDEHISTORY` | 58636-58640 | [`HistoryPanel::hide`], `$BTHCLOSE`, Esc, `WM_CLOSE` |
//! | `REFRESHHISTORY` | 58610-58627 | [`HistoryPanel::refresh`] |
//! | `COLORCTRL`, `ASSETTYPE` | 67504-67522 | `HistoryRow::origin`, [`origin_color`], [`HistoryPanel::row_origin`] |
//! | `CHECKHISTORY` double-click / `$GH_DBLCLK` | 58474-58480, 45012-45013 | [`HistoryPanel::handle_event`] `Notify` `NM_DBLCLK`, Enter → `LOADOBJECT` |
//! | `$BTHLEGEND` | 58482-58493 | [`HistoryPanel::handle_event`] legend toggle |
//! | `$BTHONTOP` | 58494-58503 | [`HistoryPanel::handle_event`] always-on-top toggle |
//! | `$BTHSAVE` | 58504-58529 | [`HistoryPanel::save_workspace_to`] + [`WorkspaceFileDialog`] |
//! | `$BTHLOAD` | 58530-58558 | [`HistoryPanel::load_workspace_from`] + [`WorkspaceFileDialog`] |
//! | `$BTHDELETE` | 58559-58570 | [`HistoryPanel::delete_selected`] |
//! | `$BTHCLEAR`, `$M_HIST_DEL` | 58571-58578, 58582-58589 | [`HistoryPanel::clear_history`] |
//! | `$BTHCLOSE` | 58579-58581 | close / Esc → `HIDEHISTORY` (cancelled) |
//! | `$BTFINDERCUR` | 58590-58595 | [`HistoryPanel::toggle_visible`] |
//! | `$BTFINDER` | 58596-58598 | editor-level `Run($G_EDITOR … assets.xml)` (not the panel) |
//! | `$M_HIST_SHOW` | 58599-58606 | [`HistoryPanel::choice_entries`] (editor opens `QUICKCHOICE`) |
//! | `HISTADDTHIS` | 52068-52074 | [`HistoryPanel::add_guid`] |
//! | `UPDATEHISTORYBUTTONS` | 52089-52090 | [`HistoryPanel::buttons`] / `apply_buttons` (fixed stub) |
//! | `LVTOARR` (GUID column) | 52096-52106 (call 58561) | row → history index map in `refresh` / `delete_selected` |
//! | `FILEDLG` | 45616-45680 (calls 58505, 58531) | [`NativeWorkspaceDialog`] (Win32 common dialogs) |
//! | `YESNO` overwrite prompt | 55523-55645 (call 58511) | `confirm_overwrite` (`message_box` `MB_YESNO`) |
//! | `STATUS` | 53406-53412 (calls 58518, 58528, 58534, 58558) | [`HistoryPanel::last_status`] + `notify` |
//! | `GUISWITCHLANG` / `RELOADAPP` | 52936-52953 | [`HistoryPanel::set_language`] (in-place rebuild) |
//! | `EXITAPP` → `HIDEHISTORY` | 61313-61314 | [`HistoryPanel::hide`] |
//!
//! # Entry points
//!
//! * [`HistoryPanel::open`] — the non-blocking panel, used like the original
//!   `SHOWHISTORY` window: feed [`UiEvent`]s from the editor's event loop into
//!   [`HistoryPanel::handle_event`], poll [`HistoryPanel::take_load_request`]
//!   for double-click / Enter `LOADOBJECT` requests, and call
//!   [`HistoryPanel::add_guid`] after loading an object (`HISTADDTHIS`).
//!   `handle_event` returns `true` when the current interaction finished
//!   (closed/cancelled or a row was confirmed); the panel window stays alive
//!   and [`HistoryPanel::acknowledge`] resumes it in place (the original keeps
//!   the panel visible after `LOADOBJECT`).
//! * [`open_history`] — convenience blocking (modal) loop around
//!   [`HistoryPanel::open`] that returns `Some(HistoryResult)` when a row is
//!   confirmed and `None` when the panel was closed / cancelled.
//!
//! # Fixed original defects / deviations
//!
//! 1. **Duplicate legend label** (58692-58693; table rows `F28-I0018` and
//!    `F28-I0019`): the source creates `Original object` twice and styles the
//!    second one. The port drops the first, unstyled duplicate (`F28-I0018`)
//!    and renders the three legend entries once each (backend
//!    `history.rs` module note).
//! 2. **`$BTHLEGEND` inverted branches** (58482-58493): the source wrote the
//!    `$G_GUI_H - 192` (legend shown) height into the `$H_LEGEND = 0` branch and
//!    the `- 100` height into the `$H_LEGEND = 1` branch, never hid the legend
//!    labels, and called `WinSetOnTop` from this branch (copy-paste from
//!    `$BTHONTOP`). The port shows the legend with the list at
//!    `editor_height - 192` and hides it with `editor_height - 100`
//!    (`HistoryUiState::list_inset`), and only `$BTHONTOP` changes topmost.
//! 3. **`UPDATEHISTORYBUTTONS` empty stub** (52089-52090): the port applies
//!    `History::buttons()` (Delete/Save disabled while the history is empty).
//! 4. **`$BTHDELETE` rebuilt `$G_HISTORY` from the visible list rows**
//!    (58559-58570), which silently dropped entries hidden because their
//!    template lookup was empty, and did not refresh the list/buttons. The
//!    port removes the selected entries by history index
//!    (`History::remove_indices`) and refreshes list + buttons.
//! 5. **`$BTHSAVE`** writes atomically with parent creation and a
//!    case-insensitive `.wsp` check through the backend
//!    (`History::write_workspace` / `ensure_workspace_extension`) instead of
//!    `FileDelete` + `FileOpen` (data-loss window; `StringRight(...) <> ".wsp"`
//!    was case-sensitive). Existing files still ask `Overwrite` first.
//! 6. **`$BTHLOAD` cancel** (58531-58534): the source passed an empty `FILEDLG`
//!    result to `FileOpen` and showed `ERROR reading from `. The port treats a
//!    cancelled dialog as a no-op and keeps the current history on read errors.
//! 7. **`FILEDLG`** (F08) is a separate AutoIt form; this dialog uses the real
//!    Win32 common dialogs (`GetSaveFileNameW` / `GetOpenFileNameW`). A native
//!    F08 port can be plugged in through [`WorkspaceFileDialog`].
//! 8. **Per-row background colour** (`COLORCTRL`, 67504-67512): `refresh`
//!    paints every `$LHHISTORYLIST` row with [`origin_color`] through the
//!    native ListView row-colour custom draw (`listview_set_row_color`, RGB);
//!    `HistoryRow::origin`, [`HistoryPanel::row_origin`] and the three legend
//!    labels carry the `COL_BACKCOLOR` / `COL_ORGCOLOR` / `COL_MODCOLOR`
//!    colours.
//! 9. **Language switch**: the source reloads the whole app (`RELOADAPP`,
//!    52951; the port's F44 `RELOADAPP` path is handled in-process by
//!    `app::run` via `AboutOutcome`/`prepare_restart`); [`HistoryPanel::set_language`]
//!    rebuilds the panel in place with the new [`Lang`], keeping history,
//!    selection, legend and on-top state.
//! 10. **Blocking [`open_history`]**: the original panel is non-modal
//!     (`SHOWHISTORY`, 58628). `open_history` is a convenience wrapper that
//!     runs a modal message loop (disables the parent while open, re-enables
//!     and foregrounds it on close). Editors that want 1:1 non-modal behaviour
//!     should drive [`HistoryPanel`] from their own event loop.
//! 11. **Window geometry**: the raw inventory leaves `$GUIX` / `$GUIY`
//!     unresolved (`null`); the port applies the AutoIt formulas
//!     `$GUIX = $G_GUI_X + $G_GUI_W`, `$GUIY = $G_GUI_Y + ($G_GUI_H - $GUIH)/2`,
//!     `$GUIH = $G_GUI_H` (editor rect, default 1600x692) via
//!     `HistoryUiState::window_origin`. All 21 F28 control rows resolve; the
//!     specs are rebuilt from `form_data_extra::form("F28")` with the AutoIt
//!     height formulas (`$BTHCLOSE` at `$GUIH - 40`, list `$GUIH - 100/192`,
//!     legend labels at `$GUIH - 132 - 24n`, chrome edges at `$GUIH`).
//! 12. **`$G_PREFER_MODS = 1`** (58477) is an editor-side load flag. A
//!     confirmed row is reported as a load request / [`HistoryResult`]; the
//!     editor sets its own prefer-mods flag when loading that GUID.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use modtool_features::history::{
    AssetOrigin, HISTORY_LIST_WIDTH, HISTORY_LIST_X, HISTORY_LIST_Y, HISTORY_MAX,
    HISTORY_WINDOW_WIDTH, History, HistoryButtons, HistoryLookup, HistoryRow, HistoryUiState,
    LIST_INSET_DEFAULT, WorkspaceError, WorkspaceParse, ensure_workspace_extension, workspace_dir,
};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, GetSaveFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR,
    OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows_sys::Win32::UI::Controls::{LVITEMW, LVM_SETITEMSTATE};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetWindowRect, IsChild, IsWindow, PostQuitMessage, SendMessageW, SetForegroundWindow,
};

use crate::app::APP_TITLE;
use crate::form::{ControlSpec, Kind, Lang, Rect, WindowSpec, translate};
use crate::form_data_extra::{self, ExtraFormSpec};
use crate::native::{
    CreateOptions, NativeForm, UiEvent, drain_events, message_box, pump_messages, wide,
};
use crate::resources::Resources;

/// Inventory id of the history panel (`CREATEHISTORYGUI`).
pub const HISTORY_FORM_ID: &str = "F28";

/// `$COL_BACKCOLOR` (source 38611) — window/list background and the
/// `Original` legend entry.
pub const COL_BACKCOLOR: i32 = 14_340_007;
/// `$COL_ORGCOLOR` (source 38381) — `Edited` legend entry / row colour.
pub const COL_ORGCOLOR: i32 = 15_790_288;
/// `$COL_MODCOLOR` (source 38380) — `Created` legend entry / row colour.
pub const COL_MODCOLOR: i32 = 13_693_136;
/// `$COL_YELLOW` (source 38609) — `History` title label.
pub const COL_YELLOW: i32 = 15_843_084;

/// `$G_GUI_W` / `$G_GUI_H` fallback editor rectangle when no parent/editor rect
/// is supplied (source 55252-55253: 1600x692). `$G_GUI_X`/`$G_GUI_Y` default
/// to (0, 0) in the port (the source centres the editor on the desktop).
pub const DEFAULT_EDITOR_RECT: (i32, i32, i32, i32) = (0, 0, 1600, 692);

/// Smallest editor height accepted so the legend layout stays usable.
pub const MIN_EDITOR_HEIGHT: i32 = 240;

/// The three legend label instances rendered by the port (one per
/// [`AssetOrigin`], in source order 58693, 58697, 58701). The unstyled
/// duplicate `F28-I0018` (58692) is intentionally omitted.
pub const LEGEND_INSTANCES: [&str; 3] = ["F28-I0019", "F28-I0020", "F28-I0021"];

/// `COLORCTRL($CTRL, $ID)` (67504-67512): list row / legend background colour
/// for an [`AssetOrigin`].
pub const fn origin_color(origin: AssetOrigin) -> i32 {
    match origin {
        AssetOrigin::Original => COL_BACKCOLOR,
        AssetOrigin::Edited => COL_ORGCOLOR,
        AssetOrigin::Created => COL_MODCOLOR,
    }
}

fn form_spec() -> &'static ExtraFormSpec {
    form_data_extra::form(HISTORY_FORM_ID).expect("F28 CREATEHISTORYGUI is in form_data_extra")
}

/// `GUICreate("", $GUIW, $GUIH, $GUIX, $GUIY, $WS_POPUP, $WS_EX_LAYERED |
/// $WS_EX_TOOLWINDOW, $PARENT)` (58642-58646) with `$GUIW = 300`,
/// `$GUIH = $G_GUI_H` (editor height, default 692).
pub fn history_window_spec(editor_height: i32) -> WindowSpec {
    let mut window = form_spec().window;
    window.width = HISTORY_WINDOW_WIDTH;
    window.height = editor_height.max(MIN_EDITOR_HEIGHT);
    window
}

/// Build the F28 control table for an editor height.
///
/// Starts from `form_data_extra::form("F28").controls` (all 21 inventory rows)
/// and applies the AutoIt formulas that the generator resolved for the
/// canonical 692 px editor:
///
/// * drops the unstyled duplicate `Original object` label at 58692
///   (`F28-I0018`); the styled one created at 58693 (`F28-I0019`) is kept;
/// * `CREATEWINDOW(300, $GUIH)` chrome edges (67713-67720);
/// * `$BTHCLOSE` y = `$GUIH - 40` (58654);
/// * list `(8, 48, 252, $GUIH - 100)` (58657-58659; toggled to `- 192` at
///   runtime by `$BTHLEGEND`);
/// * legend labels y = `$GUIH - 132`, `- 108`, `- 84` (58691-58704).
fn build_specs(editor_height: i32) -> Vec<ControlSpec> {
    let height = editor_height.max(MIN_EDITOR_HEIGHT);
    let width = HISTORY_WINDOW_WIDTH;
    let mut specs = Vec::with_capacity(20);
    for spec in form_spec().controls.iter().copied() {
        // 58692-58693: "Original object" is created twice; only the second one
        // (58693, F28-I0019) receives the colours/font (AutoIt "+ -1").
        if spec.line == 58692 && spec.kind == Kind::Label && spec.text_key == "Original object" {
            continue;
        }
        let mut adjusted = spec;
        match spec.instance {
            // CREATEWINDOW 67713-67720.
            "F28-I0002" => {
                adjusted.rect = Rect::new(0, 40, 4, height - 40);
            }
            "F28-I0003" => {
                adjusted.rect = Rect::new(width - 4, 40, 4, height - 40);
            }
            "F28-I0004" => {
                adjusted.rect = Rect::new(0, height - 4, width, 4);
            }
            "F28-I0005" => {
                adjusted.rect = Rect::new(0, height - 16, 16, 16);
            }
            "F28-I0006" => {
                adjusted.rect = Rect::new(width - 16, height - 16, 16, 16);
            }
            "F28-I0008" => {
                adjusted.rect = Rect::new(width - 16, 0, 16, 16);
            }
            // $BTHCLOSE = GUICtrlCreateButton(GUI_TRANSLATE("Close"),
            // ($GUIW - $ROWBTNSCOUNT * $ROWBTNSWIDTH) / ($ROWBTNSCOUNT + 1),
            // $GUIH - 40, $ROWBTNSWIDTH, 24) (58652-58654).
            "F28-I0010" => {
                adjusted.rect = Rect::new((width - 80) / 2, height - 40, 80, 24);
            }
            // $LHHISTORYLIST (58657-58659): $LW = $GUIW - 48, $LH = $GUIH - 100.
            "F28-I0011" => {
                adjusted.rect = Rect::new(
                    HISTORY_LIST_X,
                    HISTORY_LIST_Y,
                    HISTORY_LIST_WIDTH,
                    height - LIST_INSET_DEFAULT,
                );
            }
            // Legend labels ($DX = 8, $DY = $GUIH - 132, +24 each) 58690-58704.
            "F28-I0019" => {
                adjusted.rect = Rect::new(8, height - 132, HISTORY_LIST_WIDTH, 24);
            }
            "F28-I0020" => {
                adjusted.rect = Rect::new(8, height - 108, HISTORY_LIST_WIDTH, 24);
            }
            "F28-I0021" => {
                adjusted.rect = Rect::new(8, height - 84, HISTORY_LIST_WIDTH, 24);
            }
            _ => {}
        }
        specs.push(adjusted);
    }
    specs
}

/// The F28 control specs for `editor_height` (static cache for the canonical
/// 692 px editor; other heights are leaked once like `choice.rs`).
pub fn history_controls(editor_height: i32) -> &'static [ControlSpec] {
    static DEFAULT_HEIGHT: OnceLock<Vec<ControlSpec>> = OnceLock::new();
    if editor_height.max(MIN_EDITOR_HEIGHT) == 692 {
        return DEFAULT_HEIGHT.get_or_init(|| build_specs(692)).as_slice();
    }
    let specs = build_specs(editor_height);
    Box::leak(specs.into_boxed_slice())
}

// ---------------------------------------------------------------------------
// Metadata lookup
// ---------------------------------------------------------------------------

/// Empty metadata fallback: names fall back to the GUID, templates/regions are
/// empty, so `History::rows` skips every entry (like `MODGETTEMPLATE`
/// returning `""` in `REFRESHHISTORY` 58617-58619).
struct EmptyLookup;

impl HistoryLookup for EmptyLookup {
    fn text_for_id(&self, guid: &str) -> String {
        guid.to_owned()
    }

    fn template(&self, _guid: &str) -> String {
        String::new()
    }

    fn region(&self, _guid: &str) -> String {
        String::new()
    }
}

#[derive(Debug, Clone)]
struct MemoryLookupEntry {
    name: String,
    template: String,
    region: String,
    is_mod_file: bool,
}

/// Simple in-memory [`HistoryLookup`] for tests and snapshot-based callers
/// (`TEXTFORID`, `MODGETTEMPLATE`, `MODGETREGION`, `FILENAMEFROMID`).
#[derive(Debug, Clone, Default)]
pub struct MemoryLookup {
    entries: HashMap<String, MemoryLookupEntry>,
}

impl MemoryLookup {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register `guid` as an object from a normal game asset file
    /// (`is_mod_file = false`).
    pub fn insert(&mut self, guid: &str, name: &str, template: &str, region: &str) -> &mut Self {
        self.insert_with_mod_flag(guid, name, template, region, false)
    }

    /// Register `guid` with the `FILENAMEFROMID($ID, True)` contains
    /// `_MOD].xml` flag that `ASSETTYPE` (67514-67522) uses for `Edited`.
    pub fn insert_with_mod_flag(
        &mut self,
        guid: &str,
        name: &str,
        template: &str,
        region: &str,
        is_mod_file: bool,
    ) -> &mut Self {
        self.entries.insert(
            guid.trim().to_owned(),
            MemoryLookupEntry {
                name: name.to_owned(),
                template: template.to_owned(),
                region: region.to_owned(),
                is_mod_file,
            },
        );
        self
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

impl HistoryLookup for MemoryLookup {
    fn text_for_id(&self, guid: &str) -> String {
        self.entries
            .get(guid)
            .map(|entry| entry.name.clone())
            .unwrap_or_else(|| guid.to_owned())
    }

    fn template(&self, guid: &str) -> String {
        self.entries
            .get(guid)
            .map(|entry| entry.template.clone())
            .unwrap_or_default()
    }

    fn region(&self, guid: &str) -> String {
        self.entries
            .get(guid)
            .map(|entry| entry.region.clone())
            .unwrap_or_default()
    }

    fn is_mod_file(&self, guid: &str) -> bool {
        self.entries
            .get(guid)
            .is_some_and(|entry| entry.is_mod_file)
    }
}

// ---------------------------------------------------------------------------
// Workspace file dialog (FILEDLG, 45616-45680)
// ---------------------------------------------------------------------------

/// Workspace file chooser used by `$BTHSAVE` (58505) and `$BTHLOAD` (58531).
///
/// The default implementation, [`NativeWorkspaceDialog`], shows the real Win32
/// common dialogs. Tests and embedders can supply their own implementation via
/// [`HistoryOptions::with_workspace_dialog`] (for example the F08 `FILEDLG`
/// native dialog once wired).
pub trait WorkspaceFileDialog {
    /// `save == true`: `FILEDLG(title, dir, "*.wsp")`; `save == false`:
    /// `FILEDLG(title, dir, "*.wsp", 1)` (must exist). Returns the chosen path
    /// or `None` when cancelled.
    fn choose(&self, owner: HWND, save: bool, dir: &Path, title: &str) -> Option<PathBuf>;
}

/// Default [`WorkspaceFileDialog`] using `GetSaveFileNameW` /
/// `GetOpenFileNameW` with a `*.wsp` filter and initial directory `dir`.
pub struct NativeWorkspaceDialog;

impl WorkspaceFileDialog for NativeWorkspaceDialog {
    fn choose(&self, owner: HWND, save: bool, dir: &Path, title: &str) -> Option<PathBuf> {
        let mut file = [0u16; 1024];
        let filter: Vec<u16> = "Workspace (*.wsp)\0*.wsp\0\0".encode_utf16().collect();
        let title = wide(title);
        let initial_dir = wide(&dir.to_string_lossy());
        let extension = wide("wsp");
        let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = owner;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.nFilterIndex = 1;
        ofn.lpstrFile = file.as_mut_ptr();
        ofn.nMaxFile = file.len() as u32;
        ofn.lpstrInitialDir = initial_dir.as_ptr();
        ofn.lpstrTitle = title.as_ptr();
        ofn.lpstrDefExt = extension.as_ptr();
        ofn.Flags = OFN_EXPLORER
            | OFN_NOCHANGEDIR
            | OFN_PATHMUSTEXIST
            | if save { 0 } else { OFN_FILEMUSTEXIST };
        let ok = unsafe {
            if save {
                GetSaveFileNameW(&mut ofn)
            } else {
                GetOpenFileNameW(&mut ofn)
            }
        };
        if ok == 0 {
            return None;
        }
        let len = file
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(file.len());
        Some(PathBuf::from(String::from_utf16_lossy(&file[..len])))
    }
}

// ---------------------------------------------------------------------------
// Options / result
// ---------------------------------------------------------------------------

/// Overwrite confirmation callback (`YESNO("", GT("Overwrite"))`, call 58511):
/// receives the final `.wsp` path and returns `true` for Yes.
pub type ConfirmOverwriteFn = Box<dyn Fn(&Path) -> bool>;
/// `STATUS(...)` callback (calls 58518, 58528, 58534, 58558).
pub type NotifyFn = Box<dyn Fn(&str)>;
/// Hook run by [`open_history`] once after opening the panel and disabling the
/// parent (tests / embedding).
pub type OpenedHook = Box<dyn FnMut(&mut HistoryPanel)>;

/// Opening options for [`HistoryPanel::open`] / [`open_history`]. All fields
/// are optional; `HistoryOptions::default()` opens an empty panel with the
/// native workspace dialog, no lookup (empty rows) and the canonical
/// 1600x692 editor rectangle.
#[derive(Default)]
pub struct HistoryOptions {
    /// `$APPWSP` workspace directory. `None` derives it from the resources:
    /// `workspace_dir(resources.modtool_dir)` (source 38545: `@ScriptDir &
    /// "\Workspace\"`).
    pub workspace_dir: Option<PathBuf>,
    /// Current editor GUID (`GUICtrlRead($IGUID)`) re-seeded by `$BTHCLEAR` /
    /// `$M_HIST_DEL` (58576, 58587).
    pub current_guid: Option<String>,
    /// Initial `$G_HISTORY` stack (cloned); `None` starts empty. Values above
    /// [`HISTORY_MAX`] are truncated to the original capacity.
    pub history: Option<History>,
    /// `TEXTFORID` / `MODGETTEMPLATE` / `MODGETREGION` / `FILENAMEFROMID`
    /// provider. Without it templates are empty and no rows are shown.
    pub lookup: Option<Box<dyn HistoryLookup>>,
    /// Editor window rectangle `(x, y, w, h)` (`$G_GUI_X`, `$G_GUI_Y`,
    /// `$G_GUI_W`, `$G_GUI_H`). `None` reads the parent window rectangle when
    /// `parent` is non-null, else [`DEFAULT_EDITOR_RECT`].
    pub editor_rect: Option<(i32, i32, i32, i32)>,
    /// Workspace file chooser (`FILEDLG`, 45616-45680); `None` uses
    /// [`NativeWorkspaceDialog`].
    pub workspace_dialog: Option<Box<dyn WorkspaceFileDialog>>,
    /// `YESNO("", GT("Overwrite"))` confirmation (58510-58513) for an existing
    /// workspace file; `None` uses `message_box(MB_YESNO | MB_ICONQUESTION)`
    /// and accepts only `IDYES`.
    pub confirm_overwrite: Option<ConfirmOverwriteFn>,
    /// Receives `STATUS(...)` texts (58518, 58528, 58534, 58558) — success and
    /// error messages. The same text is always kept in
    /// [`HistoryPanel::last_status`].
    pub notify: Option<NotifyFn>,
    /// Test/embedding hook called by [`open_history`] once after the panel is
    /// open and the parent is disabled (before the modal message loop runs).
    pub on_opened: Option<OpenedHook>,
}

impl HistoryOptions {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_workspace_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.workspace_dir = Some(dir.into());
        self
    }

    pub fn with_current_guid(mut self, guid: impl Into<String>) -> Self {
        self.current_guid = Some(guid.into());
        self
    }

    pub fn with_history(mut self, history: History) -> Self {
        self.history = Some(history);
        self
    }

    pub fn with_lookup(mut self, lookup: Box<dyn HistoryLookup>) -> Self {
        self.lookup = Some(lookup);
        self
    }

    pub fn with_editor_rect(mut self, x: i32, y: i32, width: i32, height: i32) -> Self {
        self.editor_rect = Some((x, y, width, height));
        self
    }

    pub fn with_workspace_dialog(mut self, dialog: Box<dyn WorkspaceFileDialog>) -> Self {
        self.workspace_dialog = Some(dialog);
        self
    }

    pub fn with_confirm_overwrite(mut self, confirm: impl Fn(&Path) -> bool + 'static) -> Self {
        self.confirm_overwrite = Some(Box::new(confirm));
        self
    }

    pub fn with_notify(mut self, notify: impl Fn(&str) + 'static) -> Self {
        self.notify = Some(Box::new(notify));
        self
    }

    pub fn with_on_opened(mut self, hook: impl FnMut(&mut HistoryPanel) + 'static) -> Self {
        self.on_opened = Some(Box::new(hook));
        self
    }
}

/// Result of confirming a history row (`CHECKHISTORY` 58474-58479:
/// `LOADOBJECT($GUID)` with `$G_PREFER_MODS = 1`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryResult {
    /// GUID of the activated row (column 1 of `$LHHISTORYLIST`). The editor
    /// loads this object with prefer-mods enabled.
    pub load_guid: String,
    /// Final `$G_HISTORY` stack (delete/clear/load mutations are kept).
    pub history: History,
    /// `$G_HISTORY_CURRENT` (reset to 0 by clear; source 58575/58586).
    pub history_current: usize,
    /// Final visibility / pin / legend state (`$G_SHOW_HISTORY`, `$H_ONTOP`,
    /// `$H_LEGEND`).
    pub ui: HistoryUiState,
}

// ---------------------------------------------------------------------------
// History panel
// ---------------------------------------------------------------------------

/// Native history side panel (`CREATEHISTORYGUI`, 58641-58706): 300x692
/// frameless layered `WS_EX_TOOLWINDOW` popup with the 21 F28 inventory
/// controls (20 rendered: the duplicate legend label is dropped), a
/// `SysListView32` with `Name|GUID|Template|Region`, six bitmap buttons, the
/// three legend labels, and the ported history state.
pub struct HistoryPanel {
    pub form: NativeForm,
    pub lang: Lang,
    /// `$G_SHOW_HISTORY` / `$H_ONTOP` / `$H_LEGEND` (backend [`HistoryUiState`]).
    pub ui: HistoryUiState,
    /// Set when the interaction finished (closed/cancelled or confirmed).
    pub done: bool,
    /// `true` when finished by confirming a row, `false` when cancelled/hidden.
    pub accepted: bool,
    /// Outcome while `accepted` (taken by [`HistoryPanel::take_result`]).
    pub result: Option<HistoryResult>,

    history: History,
    history_current: usize,
    current_guid: String,
    lookup: Box<dyn HistoryLookup>,
    workspace_dir: PathBuf,
    resources: Resources,
    editor_height: i32,
    window: WindowSpec,
    window_pos: (i32, i32),
    owner: Option<HWND>,
    rows: Vec<HistoryRow>,
    /// Visible list row → index into `History::entries`.
    visible_indices: Vec<usize>,
    load_request: Option<String>,
    dialog: Option<Box<dyn WorkspaceFileDialog>>,
    confirm_overwrite: Option<ConfirmOverwriteFn>,
    notify: Option<NotifyFn>,
    last_status: Option<String>,
    last_parse: Option<WorkspaceParse>,
    last_saved_path: Option<PathBuf>,
    last_loaded_path: Option<PathBuf>,
}

impl HistoryPanel {
    /// Create and show the panel (`CREATEHISTORYGUI` 58641-58706 followed by
    /// `SHOWHISTORY` 58628-58635). The window is positioned right of the
    /// editor (`HistoryUiState::window_origin`), hidden while controls are
    /// initialised, then shown.
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        options: HistoryOptions,
    ) -> Result<Self, String> {
        let workspace_dir = options
            .workspace_dir
            .unwrap_or_else(|| default_workspace_dir(resources));
        let (editor_x, editor_y, editor_w, editor_h) = options
            .editor_rect
            .unwrap_or_else(|| editor_rect_from_parent(parent));
        let editor_height = editor_h.max(MIN_EDITOR_HEIGHT);
        let (win_x, win_y) = HistoryUiState::window_origin(editor_x, editor_y, editor_w);
        let window = history_window_spec(editor_height);
        let specs = history_controls(editor_height);
        let owner = if parent.is_null() { None } else { Some(parent) };
        let form = NativeForm::create(
            &window,
            specs,
            &[],
            resources,
            lang,
            CreateOptions {
                position: Some((win_x, win_y)),
                owner,
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: None,
            },
        )?;
        let history = options.history.map(bounded_history).unwrap_or_default();
        let mut panel = Self {
            form,
            lang,
            // Globals $H_ONTOP = 0, $H_LEGEND = 1 (source 39602-39603);
            // $G_SHOW_HISTORY starts 0 and is set after the initial refresh
            // (SHOWHISTORY 58630-58634).
            ui: HistoryUiState {
                visible: false,
                on_top: false,
                legend: true,
            },
            done: false,
            accepted: false,
            result: None,
            history,
            history_current: 0,
            current_guid: options.current_guid.unwrap_or_default(),
            lookup: options.lookup.unwrap_or_else(|| Box::new(EmptyLookup)),
            workspace_dir,
            resources: resources.clone(),
            editor_height,
            window,
            window_pos: (win_x, win_y),
            owner,
            rows: Vec::new(),
            visible_indices: Vec::new(),
            load_request: None,
            dialog: options.workspace_dialog,
            confirm_overwrite: options.confirm_overwrite,
            notify: options.notify,
            last_status: None,
            last_parse: None,
            last_saved_path: None,
            last_loaded_path: None,
        };
        panel.initialise_controls();
        panel.refresh();
        panel.ui.visible = true;
        panel.form.show();
        Ok(panel)
    }

    /// Create → RE-FRESH → SHOW setup shared with [`HistoryPanel::set_language`]:
    /// column widths (58662-58665), legend layout, state images and topmost.
    fn initialise_controls(&self) {
        let lw = HISTORY_LIST_WIDTH;
        // 58662-58665: _GUICtrlListView_SetColumnWidth:
        // col 0 = 3*$LW/6, cols 1..3 = $LW/6.
        self.form
            .listview_set_column_width("$LHHISTORYLIST", 0, 3 * lw / 6);
        self.form
            .listview_set_column_width("$LHHISTORYLIST", 1, lw / 6);
        self.form
            .listview_set_column_width("$LHHISTORYLIST", 2, lw / 6);
        self.form
            .listview_set_column_width("$LHHISTORYLIST", 3, lw / 6);
        self.apply_legend_layout();
        self.apply_on_top();
        self.apply_state_images();
    }

    /// `$BTHLEGEND` layout: list rect from [`HistoryUiState::list_rect`] and
    /// legend labels visible only while `$H_LEGEND = 1`.
    fn apply_legend_layout(&self) {
        let (x, y, w, h) = self.ui.list_rect(self.editor_height);
        if let Some(list) = self.form.hwnd_by_var("$LHHISTORYLIST") {
            self.form.set_rect(list, x, y, w, h);
        }
        for instance in LEGEND_INSTANCES {
            self.form.set_visible(instance, self.ui.legend);
        }
    }

    /// `WinSetOnTop($HISTORYGUI, "", 0/1)` (58485, 58490, 58497, 58501).
    fn apply_on_top(&self) {
        self.form.set_topmost(self.ui.on_top);
    }

    /// `$BTHLEGEND` / `$BTHONTOP` button images for the current state.
    fn apply_state_images(&self) {
        // 58484 / 58489: H_LEGEND = 1 ↔ bt_help_24.bmp, 0 ↔ bt_onlinehelp_24.bmp.
        let legend_image = if self.ui.legend {
            "bt_help_24.bmp"
        } else {
            "bt_onlinehelp_24.bmp"
        };
        self.form
            .set_image("$BTHLEGEND", &self.resources, legend_image);
        // 58496 / 58500: H_ONTOP = 1 ↔ bt_pin.bmp, 0 ↔ bt_pin_d.bmp.
        let pin_image = if self.ui.on_top {
            "bt_pin.bmp"
        } else {
            "bt_pin_d.bmp"
        };
        self.form.set_image("$BTHONTOP", &self.resources, pin_image);
    }

    /// `UPDATEHISTORYBUTTONS` replacement (52089-52090 + backend
    /// `History::buttons`): Delete/Save are disabled while `$G_HISTORY` is
    /// empty, Clear/Load stay enabled.
    fn apply_buttons(&self) {
        let buttons = self.history.buttons();
        self.form.set_enabled_var("$BTHDELETE", buttons.can_delete);
        self.form.set_enabled_var("$BTHCLEAR", buttons.can_clear);
        self.form.set_enabled_var("$BTHSAVE", buttons.can_save);
        self.form.set_enabled_var("$BTHLOAD", buttons.can_load);
    }

    /// `REFRESHHISTORY($LHHISTORYLIST)` (58610-58627): clear the list, insert
    /// `TEXTFORID(guid)|guid|MODGETTEMPLATE(guid)|MODGETREGION(guid)` rows for
    /// every entry with a non-empty template, keep the previous selection
    /// index while visible (`_GUICtrlListView_ClickItem($LV, $SEL)`, 58626),
    /// and refresh the button states.
    pub fn refresh(&mut self) {
        let previous = self.form.listview_selected("$LHHISTORYLIST");
        let rows = self.history.rows(self.lookup.as_ref());
        self.visible_indices = rows
            .iter()
            .map(|row| {
                self.history
                    .entries()
                    .iter()
                    .position(|entry| entry == &row.guid)
                    .unwrap_or(usize::MAX)
            })
            .collect();
        // `listview_clear` also drops the row colours of the previous rows.
        self.form.listview_clear("$LHHISTORYLIST");
        for (row_index, row) in rows.iter().enumerate() {
            let cells: Vec<String> = row.cells().iter().map(|cell| (*cell).to_owned()).collect();
            self.form.listview_add_row("$LHHISTORYLIST", &cells);
            // `COLORCTRL($NEWITEM, $GUID)` (67504-67512): row background
            // colour from the asset origin (RGB, same as the legend labels).
            self.form.listview_set_row_color(
                "$LHHISTORYLIST",
                row_index,
                origin_color(row.origin) as u32,
            );
        }
        self.rows = rows;
        if self.ui.visible
            && let Some(index) = previous
            && index < self.rows.len()
        {
            self.form.listview_select("$LHHISTORYLIST", index);
        }
        self.apply_buttons();
    }

    /// `SHOWHISTORY` (58628-58635): show the panel and set `$G_SHOW_HISTORY`.
    pub fn show(&mut self) {
        if !self.form.is_alive() {
            return;
        }
        self.done = false;
        self.accepted = false;
        self.result = None;
        self.ui.show();
        self.form.show();
    }

    /// `HIDEHISTORY` (58636-58640): hide the panel and clear `$G_SHOW_HISTORY`.
    pub fn hide(&mut self) {
        if self.form.is_alive() {
            self.form.hide();
        }
        self.ui.hide();
    }

    /// `$BTFINDERCUR` (58590-58595): toggle visibility, returns the new state.
    pub fn toggle_visible(&mut self) -> bool {
        if self.ui.visible {
            self.hide();
        } else {
            self.show();
        }
        self.ui.visible
    }

    /// `HISTADDTHIS` (52068-52074): add the current editor GUID
    /// (`GUICtrlRead($IGUID)`) to `$G_HISTORY` and refresh the list. Invalid,
    /// duplicate and overflow entries are rejected by `History::add`; the list
    /// is refreshed either way (source always calls `REFRESHHISTORY`).
    pub fn add_guid(&mut self, guid: &str) -> bool {
        let added = !guid.trim().is_empty() && self.history.add(guid);
        self.refresh();
        added
    }

    /// `$BTHCLEAR` (58571-58578) and `$M_HIST_DEL` (58582-58589): clear the
    /// history, reset `$G_HISTORY_CURRENT`, seed `$G_HISTORY[0]` with the
    /// current editor GUID, refresh the list and buttons.
    pub fn clear_history(&mut self) {
        self.history.clear_to(&self.current_guid);
        self.history_current = 0;
        self.refresh();
    }

    /// `$BTHDELETE` (58559-58570): delete the selected list rows from the
    /// history. Returns the number of removed entries.
    pub fn delete_selected(&mut self) -> usize {
        let selected = self.form.listview_selected_rows("$LHHISTORYLIST");
        if selected.is_empty() {
            return 0;
        }
        let indices: Vec<usize> = selected
            .iter()
            .filter_map(|row| self.visible_indices.get(*row).copied())
            .filter(|index| *index != usize::MAX)
            .collect();
        if indices.is_empty() {
            return 0;
        }
        let removed = self.history.remove_indices(&indices);
        self.clear_listview_selection();
        self.refresh();
        removed
    }

    /// `$BTHSAVE` file write (`History::write_workspace` keeps the `.wsp`
    /// extension rule and atomic replace). Used by the Save button after the
    /// file dialog and overwrite confirmation; public for direct round trips.
    pub fn save_workspace_to(&mut self, path: &Path) -> Result<PathBuf, WorkspaceError> {
        match self.history.write_workspace(path) {
            Ok(written) => {
                self.last_saved_path = Some(written.clone());
                let message = translate(self.lang, "Success.");
                self.set_status(message, 1000);
                Ok(written)
            }
            Err(error) => {
                let final_path = ensure_workspace_extension(path);
                let message = translate(
                    self.lang,
                    &format!("ERROR writing to {}", final_path.display()),
                );
                self.set_status(message, 3000);
                Err(error)
            }
        }
    }

    /// `$BTHLOAD` file read (58530-58558): replace `$G_HISTORY` with the
    /// parsed workspace (capped at [`HISTORY_MAX`], duplicates/invalid entries
    /// skipped), refresh the list. The current history is kept on I/O errors.
    pub fn load_workspace_from(&mut self, path: &Path) -> Result<WorkspaceParse, WorkspaceError> {
        match History::read_workspace(path) {
            Ok((history, report)) => {
                self.history = history;
                self.last_parse = Some(report.clone());
                self.last_loaded_path = Some(path.to_path_buf());
                self.refresh();
                let message = translate(self.lang, "Success.");
                self.set_status(message, 1000);
                Ok(report)
            }
            Err(error) => {
                let message =
                    translate(self.lang, &format!("ERROR reading from {}", path.display()));
                self.set_status(message, 3000);
                Err(error)
            }
        }
    }

    /// Rebuild the native form in `lang` (`GUISWITCHLANG` 52936-52953 rebuilds
    /// the app; the port keeps the panel state, rows, selection, legend and
    /// on-top flags).
    pub fn set_language(&mut self, lang: Lang) -> Result<(), String> {
        if lang == self.lang {
            return Ok(());
        }
        let visible = self.ui.visible;
        let selected = self.selected_guid();
        let specs = history_controls(self.editor_height);
        let form = NativeForm::create(
            &self.window,
            specs,
            &[],
            &self.resources,
            lang,
            CreateOptions {
                position: Some(self.window_pos),
                owner: self.owner,
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: None,
            },
        )?;
        let old_form = std::mem::replace(&mut self.form, form);
        drop(old_form);
        self.lang = lang;
        self.initialise_controls();
        self.refresh();
        if let Some(guid) = selected
            && let Some(row) = self.rows.iter().position(|row| row.guid == guid)
        {
            self.form.listview_select("$LHHISTORYLIST", row);
        }
        if visible {
            self.form.show();
        }
        Ok(())
    }

    /// Toggle between [`Lang::English`] and [`Lang::German`].
    pub fn toggle_language(&mut self) -> Result<(), String> {
        let next = match self.lang {
            Lang::English => Lang::German,
            _ => Lang::English,
        };
        self.set_language(next)
    }

    // ---- event handling ------------------------------------------------

    fn is_panel_window(&self, window: isize) -> bool {
        if window == 0 {
            return false;
        }
        if window == self.form.hwnd as isize {
            return true;
        }
        let hwnd = window as HWND;
        unsafe { IsWindow(hwnd) != 0 && IsChild(self.form.hwnd, hwnd) != 0 }
    }

    /// Process one UI event directed at the panel. Returns `true` when the
    /// interaction finished (`done`): the panel was closed / cancelled
    /// (`accepted == false`, window hidden) or a row was confirmed for loading
    /// (`accepted == true`, `result` / `take_load_request` hold the GUID).
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } if window == hwnd => {
                // $BTHCLOSE (58579-58581) / WM_CLOSE: HIDEHISTORY.
                self.cancel();
                true
            }
            UiEvent::Destroyed { window } if window == hwnd => {
                self.ui.hide();
                self.done = true;
                self.accepted = false;
                self.result = None;
                true
            }
            UiEvent::Key { vk, window, .. } if self.ui.visible && self.is_panel_window(window) => {
                match vk {
                    // Esc → HIDEHISTORY (cancelled).
                    0x1B => {
                        self.cancel();
                        true
                    }
                    // Enter → confirm the selected row (LOADOBJECT).
                    0x0D => {
                        let row = self.form.listview_selected("$LHHISTORYLIST");
                        self.activate_row(row)
                    }
                    _ => false,
                }
            }
            UiEvent::Command { window, id, .. } if window == hwnd => {
                if !self.ui.visible {
                    return false;
                }
                let Some(var) = self.form.var_by_control_id(id) else {
                    return false;
                };
                match var {
                    "$BTHCLOSE" => {
                        self.cancel();
                        true
                    }
                    "$BTHDELETE" => {
                        self.delete_selected();
                        false
                    }
                    "$BTHCLEAR" => {
                        self.clear_history();
                        false
                    }
                    "$BTHSAVE" => {
                        self.save_workspace_interactive();
                        false
                    }
                    "$BTHLOAD" => {
                        self.load_workspace_interactive();
                        false
                    }
                    "$BTHONTOP" => {
                        self.ui.toggle_on_top();
                        self.apply_on_top();
                        self.apply_state_images();
                        false
                    }
                    "$BTHLEGEND" => {
                        self.ui.toggle_legend();
                        self.apply_legend_layout();
                        self.apply_state_images();
                        false
                    }
                    _ => false,
                }
            }
            UiEvent::Notify { window, id, code } if window == hwnd && self.ui.visible => {
                if self.form.kind_by_control_id(id) != Some(Kind::ListView) {
                    return false;
                }
                // NM_DBLCLK (-3): $GH_DBLCLK = 1 (45012-45013), then
                // CHECKHISTORY (58474-58479) reads column 1 (GUID).
                if code as i32 == -3 {
                    let row = self.form.listview_selected("$LHHISTORYLIST");
                    self.activate_row(row)
                } else {
                    false
                }
            }
            _ => false,
        }
    }

    /// `CHECKHISTORY` `$GH_DBLCLK` branch (58474-58479): report the GUID of
    /// the selected list row as a `LOADOBJECT` request and finish accepted.
    fn activate_row(&mut self, row: Option<usize>) -> bool {
        let Some(row) = row else {
            return false;
        };
        let Some(entry) = self.rows.get(row) else {
            return false;
        };
        let guid = entry.guid.clone();
        crate::quickload::prefer_mods();
        self.load_request = Some(guid.clone());
        self.accepted = true;
        self.done = true;
        self.result = Some(HistoryResult {
            load_guid: guid,
            history: self.history.clone(),
            history_current: self.history_current,
            ui: self.ui,
        });
        true
    }

    fn cancel(&mut self) {
        self.hide();
        self.done = true;
        self.accepted = false;
        self.result = None;
    }

    // ---- workspace dialogs ---------------------------------------------

    fn choose_workspace_file(&self, save: bool, title: &str) -> Option<PathBuf> {
        match &self.dialog {
            Some(dialog) => dialog.choose(self.form.hwnd, save, &self.workspace_dir, title),
            None => NativeWorkspaceDialog.choose(self.form.hwnd, save, &self.workspace_dir, title),
        }
    }

    fn resolve_workspace_path(&self, path: PathBuf) -> PathBuf {
        if path.is_absolute() {
            path
        } else {
            self.workspace_dir.join(path)
        }
    }

    fn confirm_overwrite(&self, path: &Path) -> bool {
        match &self.confirm_overwrite {
            Some(confirm) => confirm(path),
            None => {
                // YESNO("", GT("Overwrite")) (58511): 1 = Yes (Enter/Y/J),
                // 0 = No/Cancel/Esc. Native equivalent: MB_YESNO.
                let text = translate(self.lang, "Overwrite");
                message_box(self.form.hwnd, &text, APP_TITLE, 0x24) == 6
            }
        }
    }

    /// `$BTHSAVE` branch (58504-58529).
    fn save_workspace_interactive(&mut self) {
        if !self.history.buttons().can_save {
            return;
        }
        let title = translate(self.lang, "Save workspace");
        let Some(chosen) = self.choose_workspace_file(true, &title) else {
            return;
        };
        let path = self.resolve_workspace_path(chosen);
        let final_path = ensure_workspace_extension(&path);
        if final_path.exists() && !self.confirm_overwrite(&final_path) {
            return;
        }
        let _ = self.save_workspace_to(&path);
    }

    /// `$BTHLOAD` branch (58530-58558).
    fn load_workspace_interactive(&mut self) {
        let title = translate(self.lang, "Load workspace");
        let Some(chosen) = self.choose_workspace_file(false, &title) else {
            return;
        };
        let path = self.resolve_workspace_path(chosen);
        let _ = self.load_workspace_from(&path);
    }

    fn set_status(&mut self, message: String, clear_ms: u32) {
        crate::native::status(&message, clear_ms);
        self.last_status = Some(message.clone());
        if let Some(notify) = &self.notify {
            notify(&message);
        }
    }

    fn clear_listview_selection(&self) {
        let Some(hwnd) = self.form.hwnd_by_var("$LHHISTORYLIST") else {
            return;
        };
        unsafe {
            let mut item: LVITEMW = std::mem::zeroed();
            item.stateMask = 0x2 /* LVIS_SELECTED */ | 0x8 /* LVIS_FOCUSED */;
            item.state = 0;
            SendMessageW(
                hwnd,
                LVM_SETITEMSTATE,
                usize::MAX,
                &item as *const LVITEMW as isize,
            );
        }
    }

    // ---- getters -------------------------------------------------------

    /// `true` once the current interaction finished (`handle_event` returned
    /// `true`); call [`HistoryPanel::acknowledge`] to keep using the panel.
    pub fn is_finished(&self) -> bool {
        self.done
    }

    pub fn is_accepted(&self) -> bool {
        self.accepted
    }

    pub fn is_visible(&self) -> bool {
        self.ui.visible
    }

    /// Outcome while `accepted` (cloned; does not clear it).
    pub fn result(&self) -> Option<&HistoryResult> {
        self.result.as_ref()
    }

    /// Take the outcome (leaves `done`/`accepted` untouched).
    pub fn take_result(&mut self) -> Option<HistoryResult> {
        self.result.take()
    }

    /// Take the pending `LOADOBJECT($GUID)` request from a double-click /
    /// Enter confirmation (`CHECKHISTORY` 58474-58479).
    pub fn take_load_request(&mut self) -> Option<String> {
        self.load_request.take()
    }

    /// Peek at the pending load request.
    pub fn load_request(&self) -> Option<&str> {
        self.load_request.as_deref()
    }

    /// Clear `done`/`accepted`/`result` after handling a finished interaction
    /// so the panel can continue in non-modal editor mode. A pending load
    /// request stays available to [`HistoryPanel::take_load_request`].
    pub fn acknowledge(&mut self) {
        self.done = false;
        self.accepted = false;
        self.result = None;
    }

    pub fn state(&self) -> HistoryUiState {
        self.ui
    }

    pub fn buttons(&self) -> HistoryButtons {
        self.history.buttons()
    }

    pub fn history(&self) -> &History {
        &self.history
    }

    /// `$G_HISTORY_CURRENT` (0 after clear; source 38337, 58575, 58586).
    pub fn history_current(&self) -> usize {
        self.history_current
    }

    /// Visible rows currently in `$LHHISTORYLIST` (same order).
    pub fn rows(&self) -> &[HistoryRow] {
        &self.rows
    }

    /// `ASSETTYPE` / `COLORCTRL` origin of a visible row.
    pub fn row_origin(&self, row: usize) -> Option<AssetOrigin> {
        self.rows.get(row).map(|entry| entry.origin)
    }

    /// First selected list row (`_LVGETSELINDEX`, 70578-70585).
    pub fn selected_row(&self) -> Option<usize> {
        self.form.listview_selected("$LHHISTORYLIST")
    }

    /// GUID column (column 1) of the first selected row (`_LVGETSELTEXT($LV, 1)`,
    /// 70569-70577).
    pub fn selected_guid(&self) -> Option<String> {
        let row = self.selected_row()?;
        self.rows.get(row).map(|entry| entry.guid.clone())
    }

    /// Non-empty `$G_HISTORY` entries for `$M_HIST_SHOW` (58599-58606): the
    /// editor passes them to `QUICKCHOICE(GT("History"), GT("Load object"),
    /// ..., 1, 0, 300, 400, 0)` and loads the selected GUID.
    pub fn choice_entries(&self) -> Vec<String> {
        self.history
            .entries()
            .iter()
            .filter(|entry| !entry.is_empty())
            .cloned()
            .collect()
    }

    pub fn current_guid(&self) -> &str {
        &self.current_guid
    }

    /// Update `GUICtrlRead($IGUID)` equivalent used by `$BTHCLEAR` /
    /// `$M_HIST_DEL`.
    pub fn set_current_guid(&mut self, guid: &str) {
        self.current_guid = guid.to_owned();
    }

    pub fn workspace_dir(&self) -> &Path {
        &self.workspace_dir
    }

    pub fn legend(&self) -> bool {
        self.ui.legend
    }

    pub fn on_top(&self) -> bool {
        self.ui.on_top
    }

    /// Current `$LHHISTORYLIST` rectangle `(x, y, width, height)` relative to
    /// the panel (`HistoryUiState::list_rect`).
    pub fn list_rect(&self) -> (i32, i32, i32, i32) {
        self.ui.list_rect(self.editor_height)
    }

    pub fn editor_height(&self) -> i32 {
        self.editor_height
    }

    /// Window spec used to create the panel (height = editor height).
    pub fn window(&self) -> &WindowSpec {
        &self.window
    }

    /// Screen position of the panel (`HistoryUiState::window_origin`).
    pub fn window_position(&self) -> (i32, i32) {
        self.window_pos
    }

    /// Last `STATUS(...)` text (success/error of save/load).
    pub fn last_status(&self) -> Option<&str> {
        self.last_status.as_deref()
    }

    /// Report of the last `$BTHLOAD` parse (skipped/truncated counters).
    pub fn last_parse(&self) -> Option<&WorkspaceParse> {
        self.last_parse.as_ref()
    }

    pub fn last_saved_path(&self) -> Option<&Path> {
        self.last_saved_path.as_deref()
    }

    pub fn last_loaded_path(&self) -> Option<&Path> {
        self.last_loaded_path.as_deref()
    }
}

/// Blocking (modal) convenience wrapper around [`HistoryPanel`].
///
/// The original history panel is non-modal (`SHOWHISTORY` 58628-58635, driven
/// by `CHECKHISTORY` from every editor's own event loop). This helper creates
/// the panel, disables `parent` while it runs, pumps messages until the panel
/// is closed / cancelled (returns `None`) or a row is confirmed with
/// double-click / Enter (returns `Some(HistoryResult)`), then destroys the
/// panel, re-enables `parent` and brings it back to the foreground.
pub fn open_history(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    mut options: HistoryOptions,
) -> Option<HistoryResult> {
    let mut hook = options.on_opened.take();
    let mut panel = match HistoryPanel::open(parent, lang, resources, options) {
        Ok(panel) => panel,
        Err(error) => {
            message_box(
                parent,
                &format!("Could not open the history panel: {error}"),
                APP_TITLE,
                0x30,
            );
            return None;
        }
    };
    let has_parent = !parent.is_null() && unsafe { IsWindow(parent) != 0 };
    if has_parent {
        unsafe {
            EnableWindow(parent, 0);
        }
    }
    if let Some(hook) = hook.as_mut() {
        hook(&mut panel);
    }
    while !panel.is_finished() {
        if !pump_messages(10) {
            // WM_QUIT was consumed by pump_messages; forward it to the caller.
            unsafe {
                PostQuitMessage(0);
            }
            break;
        }
        for event in drain_events() {
            if panel.handle_event(event) {
                break;
            }
        }
    }
    let result = if panel.is_accepted() {
        panel.take_result()
    } else {
        None
    };
    drop(panel);
    if has_parent {
        unsafe {
            EnableWindow(parent, 1);
            SetForegroundWindow(parent);
        }
    }
    result
}

/// `@ScriptDir & "\Workspace\"` from the resources tree.
fn default_workspace_dir(resources: &Resources) -> PathBuf {
    if let Some(dir) = &resources.modtool_dir {
        return workspace_dir(dir);
    }
    if let Some(root) = &resources.workspace_root {
        return workspace_dir(root);
    }
    workspace_dir(Path::new("."))
}

/// Editor rectangle: the parent window rect when available, else the
/// canonical 1600x692 AutoIt editor form (`$G_GUI_W`, `$G_GUI_H`).
fn editor_rect_from_parent(parent: HWND) -> (i32, i32, i32, i32) {
    if !parent.is_null() {
        let mut rect: RECT = unsafe { std::mem::zeroed() };
        if unsafe { GetWindowRect(parent, &mut rect) } != 0 {
            let width = rect.right - rect.left;
            let height = rect.bottom - rect.top;
            if width > 0 && height > 0 {
                return (rect.left, rect.top, width, height);
            }
        }
    }
    DEFAULT_EDITOR_RECT
}

/// Enforce the `$G_HISTORY_MAX` (640) bound on an incoming history snapshot.
fn bounded_history(history: History) -> History {
    if history.capacity() <= HISTORY_MAX && history.len() <= HISTORY_MAX {
        return history;
    }
    let mut bounded = History::new();
    for entry in history.entries() {
        if !bounded.add(entry) {
            break;
        }
    }
    bounded
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::form::translation_de;
    use modtool_features::history::HISTORY_COLUMNS;

    #[test]
    fn specs_follow_f28_table_and_autoit_height_formulas() {
        let table = form_spec();
        assert_eq!(table.id, "F28");
        assert_eq!(table.function, "CREATEHISTORYGUI");
        assert_eq!(table.inventory_total, 21);
        assert_eq!(table.controls.len(), 21);
        assert!(table.skipped.is_empty());
        assert!(table.menus.is_empty());
        assert_eq!(table.window.width, 300);
        assert_eq!(table.window.height, 692);
        assert_eq!(table.window.style, 0x8000_0000);
        assert_eq!(table.window.exstyle, 0x0008_0080);
        assert_eq!(table.window.color_key, 0x00FF_00FF);
        assert_eq!(table.window.source_line, 58646);

        // Canonical 692 px editor: 20 controls = all 21 rows minus the unstyled
        // duplicate "Original object" label at 58692 (F28-I0018).
        let specs = history_controls(692);
        assert_eq!(specs.len(), 20);
        assert!(!specs.iter().any(|spec| spec.instance == "F28-I0018"));
        for row in table
            .controls
            .iter()
            .filter(|row| row.instance != "F28-I0018")
        {
            let built = specs
                .iter()
                .find(|spec| spec.instance == row.instance)
                .unwrap_or_else(|| panic!("missing {}", row.instance));
            assert_eq!(built, row, "692 px table row {} is unchanged", row.instance);
        }
        let list = specs
            .iter()
            .find(|spec| spec.var == "$LHHISTORYLIST")
            .unwrap();
        assert_eq!(list.text_en, HISTORY_COLUMNS.join("|"));
        assert_eq!(HISTORY_COLUMNS, ["Name", "GUID", "Template", "Region"]);
        assert_eq!(list.rect, Rect::new(8, 48, 252, 592));
        let legend: Vec<(i32, i32)> = specs
            .iter()
            .filter(|spec| LEGEND_INSTANCES.contains(&spec.instance))
            .map(|spec| (spec.rect.y, spec.bg))
            .collect();
        assert_eq!(
            legend,
            vec![
                (560, COL_BACKCOLOR),
                (584, COL_ORGCOLOR),
                (608, COL_MODCOLOR)
            ]
        );

        // 692 px window spec.
        let window = history_window_spec(692);
        assert_eq!(window.title, "");
        assert_eq!(window.width, HISTORY_WINDOW_WIDTH);
        assert_eq!(window.height, 692);
        assert_eq!(window.function, "CREATEHISTORYGUI");

        // Non-canonical editor height 800: AutoIt formulas ($GUIH = 800).
        let tall = history_controls(800);
        let by_instance = |instance: &str| {
            tall.iter()
                .find(|spec| spec.instance == instance)
                .unwrap()
                .rect
        };
        assert_eq!(by_instance("F28-I0002"), Rect::new(0, 40, 4, 760));
        assert_eq!(by_instance("F28-I0003"), Rect::new(296, 40, 4, 760));
        assert_eq!(by_instance("F28-I0004"), Rect::new(0, 796, 300, 4));
        assert_eq!(by_instance("F28-I0005"), Rect::new(0, 784, 16, 16));
        assert_eq!(by_instance("F28-I0006"), Rect::new(284, 784, 16, 16));
        assert_eq!(by_instance("F28-I0010"), Rect::new(110, 760, 80, 24));
        assert_eq!(by_instance("F28-I0011"), Rect::new(8, 48, 252, 700));
        assert_eq!(by_instance("F28-I0019"), Rect::new(8, 668, 252, 24));
        assert_eq!(by_instance("F28-I0020"), Rect::new(8, 692, 252, 24));
        assert_eq!(by_instance("F28-I0021"), Rect::new(8, 716, 252, 24));
        assert_eq!(history_window_spec(800).height, 800);
        // Too-small heights are clamped to the usable minimum.
        assert_eq!(history_window_spec(10).height, MIN_EDITOR_HEIGHT);
        assert_eq!(
            history_controls(10)
                .iter()
                .find(|spec| spec.instance == "F28-I0011")
                .unwrap()
                .rect
                .h,
            MIN_EDITOR_HEIGHT - LIST_INSET_DEFAULT
        );
    }

    #[test]
    fn origin_colours_match_colorctrl() {
        assert_eq!(origin_color(AssetOrigin::Original), COL_BACKCOLOR);
        assert_eq!(origin_color(AssetOrigin::Edited), COL_ORGCOLOR);
        assert_eq!(origin_color(AssetOrigin::Created), COL_MODCOLOR);
        assert_eq!(COL_BACKCOLOR, 0x00DA_CFA7);
        assert_eq!(COL_ORGCOLOR, 0x00F0_F0D0);
        assert_eq!(COL_MODCOLOR, 0x00D0_F0D0);
        assert_eq!(COL_YELLOW, 0x00F1_BF0C);
    }

    #[test]
    fn memory_lookup_and_bounded_history() {
        let mut lookup = MemoryLookup::new();
        lookup
            .insert("15000000", "Cotton", "Product", "Moderate")
            .insert_with_mod_flag("1010052", "Mod Farmer", "Workforce", "Moderate", true);
        assert_eq!(lookup.len(), 2);
        assert!(!lookup.is_empty());
        assert_eq!(lookup.text_for_id("15000000"), "Cotton");
        assert_eq!(lookup.text_for_id("999"), "999");
        assert_eq!(lookup.template("1010052"), "Workforce");
        assert_eq!(lookup.region("1010052"), "Moderate");
        assert!(lookup.is_mod_file("1010052"));
        assert!(!lookup.is_mod_file("15000000"));
        assert_eq!(lookup.template("missing"), "");
        assert_eq!(lookup.region("missing"), "");
        assert!(!lookup.is_mod_file("missing"));

        let mut big = History::with_capacity(1000);
        for index in 1..=700 {
            assert!(big.add(&index.to_string()));
        }
        let bounded = bounded_history(big);
        assert_eq!(bounded.capacity(), HISTORY_MAX);
        assert_eq!(bounded.len(), HISTORY_MAX);
        let mut small = History::with_capacity(2);
        assert!(small.add("1"));
        let kept = bounded_history(small);
        assert_eq!(kept.capacity(), 2);
        assert_eq!(kept.entries(), &["1"]);
    }

    #[test]
    fn translate_overwrite_falls_back_to_english() {
        assert_eq!(translate(Lang::English, "Success."), "Success.");
        assert_eq!(translate(Lang::German, "Success."), "Erfolg.");
        assert_eq!(translation_de("Original object"), Some("Original-Objekt"));
    }
}
