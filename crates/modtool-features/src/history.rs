//! AutoIt History / workspace backend port (full-port wave 7).
//!
//! Source file: `_research/autoit/AssetEditor.decoded.au3` (SHA-256
//! `0D2723C6…EF22F716`). Line ranges below refer to that file.
//!
//! | AutoIt function | Lines | Port |
//! |---|---|---|
//! | `HISTADDTHIS` | 52068-52074 | [`History::add`] |
//! | `__ARRAYPUSH` | 52079-52088 | [`History::add`] |
//! | `UPDATEHISTORYBUTTONS` | 52089-52090 | [`History::buttons`] |
//! | `LVTOARR` | 52096-52106 | [`list_view_column`] |
//! | `CHECKHISTORY` | 58472-58609 | workspace/delete/clear/visibility methods, [`HistoryUiState`] |
//! | `REFRESHHISTORY` | 58610-58627 | [`History::rows`], [`asset_origin`] |
//! | `SHOWHISTORY` / `HIDEHISTORY` | 58628-58640 | [`HistoryUiState::show`] / [`hide`](HistoryUiState::hide) |
//! | `CREATEHISTORYGUI` | 58641-58706 | layout constants on [`HistoryUiState`] (widgets belong to `modtool-gui`) |
//!
//! `COLORCTRL` / `ASSETTYPE` (source 67504-67512 / 67514-67522) define the
//! three history row origin colours; [`AssetOrigin`] reproduces the data part
//! and `modtool-gui::history_ui` paints the rows through the native ListView
//! row-colour API.
//!
//! # Fixed original defects
//!
//! * `__ARRAYPUSH` searched slots `0..$G_HISTORY_MAX-1` and returned success
//!   even when the array was full; assigning past the end silently grew it.
//!   The new [`History`] enforces its capacity and reports `false`.
//! * `CHECKHISTORY`'s `BTHLOAD` branch cleared only `0..$G_HISTORY_MAX-1`,
//!   read an unbounded number of lines and kept collecting lines after a later
//!   `[section]` header. The parser caps at capacity, validates every entry,
//!   skips duplicates and stops at the next header.
//! * The save branch called `FileDelete` and then opened the file for writing
//!   (data loss window, no parent creation for files outside the workspace
//!   directory). [`History::write_workspace`] creates parents and replaces the
//!   file atomically.
//! * `UPDATEHISTORYBUTTONS` was an empty stub; [`History::buttons`] now derives
//!   the enabled state of the Save/Load/Delete/Clear buttons from the history.
//! * `[history]` was detected with a substring match on the lower-cased line,
//!   so a line such as `[history-backup]` also activated collection. Section
//!   headers are now matched exactly (case-insensitive, trimmed).
//! * A history window created by `CREATEHISTORYGUI` contained the
//!   `Original object` label twice (source lines 58692-58693); the GUI port is
//!   expected to render the three legend entries once each. The data model
//!   exposes the legend through [`AssetOrigin`].
//!
//! All file formats written by the original (`[history]` section followed by
//! one GUID per line, `*.wsp`) are preserved byte-for-byte for ASCII GUIDs:
//! the new writer emits CRLF line endings exactly like `FileWriteLine`.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// `$G_HISTORY_MAX` (AutoIt line 38335).
pub const HISTORY_MAX: usize = 640;
/// `$APPWSP = @ScriptDir & "\Workspace\"` (AutoIt line 38545).
pub const WORKSPACE_DIR_NAME: &str = "Workspace";
/// File extension used by the history Save/Load workspace dialogs.
pub const WORKSPACE_EXTENSION: &str = "wsp";
/// Workspace file section header written by `CHECKHISTORY`.
pub const WORKSPACE_SECTION: &str = "[history]";
/// `$APPWSP` (source 38545).
pub const WORKSPACE_FOLDER: &str = "Workspace";
/// History list column titles (`CREATEHISTORYGUI`, 58659).
pub const HISTORY_COLUMNS: [&str; 4] = ["Name", "GUID", "Template", "Region"];
/// `$G_BASEGUIDLOWEST` (source 38958) — threshold for created mod objects.
pub const GUID_RANGE_LOW: u32 = 1_400_000_000;
/// History window width (`$GUIW = 300`, 58642).
pub const HISTORY_WINDOW_WIDTH: i32 = 300;
/// History list geometry (`$LW = $GUIW - 48`, `$LH = $GUIH - 100`, 58657-58658).
pub const HISTORY_LIST_X: i32 = 8;
pub const HISTORY_LIST_Y: i32 = 48;
pub const HISTORY_LIST_WIDTH: i32 = HISTORY_WINDOW_WIDTH - 48;
/// `$G_GUI_H - 100`: list height without the legend.
pub const LIST_INSET_DEFAULT: i32 = 100;
/// `$G_GUI_H - 192`: list height while the legend is shown (`BTHLEGEND`).
pub const LIST_INSET_LEGEND: i32 = 192;

/// `ASSETTYPE` (source 67514-67522) / `COLORCTRL` row classes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AssetOrigin {
    /// `< $G_BASEGUIDLOWEST` and not from a `*_MOD].xml` file — `$COL_BACKCOLOR`.
    Original,
    /// `< $G_BASEGUIDLOWEST` but sourced from a ModTool `*_MOD].xml` file —
    /// `$COL_ORGCOLOR`.
    Edited,
    /// `>= $G_BASEGUIDLOWEST` — `$COL_MODCOLOR`.
    Created,
}

impl AssetOrigin {
    /// Original `ASSETTYPE` return value (0, 1, 2).
    pub const fn asset_type(self) -> u8 {
        match self {
            AssetOrigin::Original => 0,
            AssetOrigin::Edited => 1,
            AssetOrigin::Created => 2,
        }
    }

    /// Legend label from `CREATEHISTORYGUI` (58692-58701), English source keys.
    pub const fn legend_label(self) -> &'static str {
        match self {
            AssetOrigin::Original => "Original object",
            AssetOrigin::Edited => "Edited object",
            AssetOrigin::Created => "Created object",
        }
    }
}

/// `ASSETTYPE($ID)` (source 67514-67522).
///
/// `is_mod_file` says whether the asset is loaded from a ModTool
/// `*_MOD].xml` file (`StringInStr(FILENAMEFROMID($ID, True), "_MOD].xml")`).
pub fn asset_origin(guid: &str, is_mod_file: bool) -> AssetOrigin {
    let value = guid.parse::<i64>().unwrap_or(0);
    if value < i64::from(GUID_RANGE_LOW) && is_mod_file {
        AssetOrigin::Edited
    } else if value >= i64::from(GUID_RANGE_LOW) {
        AssetOrigin::Created
    } else {
        AssetOrigin::Original
    }
}

/// Data the history list needs from the rest of the engine
/// (`TEXTFORID`, `MODGETTEMPLATE`, `MODGETREGION`, `FILENAMEFROMID`).
pub trait HistoryLookup {
    /// Localized name of the asset GUID (`TEXTFORID`).
    fn text_for_id(&self, guid: &str) -> String;
    /// Template name of the asset GUID (`MODGETTEMPLATE`); empty when unknown.
    fn template(&self, guid: &str) -> String;
    /// Region of the asset GUID (`MODGETREGION`); empty when unknown.
    fn region(&self, guid: &str) -> String;
    /// Whether the GUID's source file is a ModTool `*_MOD].xml` file
    /// (`FILENAMEFROMID($ID, True)` contains `_MOD].xml`).
    fn is_mod_file(&self, _guid: &str) -> bool {
        false
    }
}

/// One row of the history list (`REFRESHHISTORY`, 58620).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryRow {
    pub name: String,
    pub guid: String,
    pub template: String,
    pub region: String,
    pub origin: AssetOrigin,
}

impl HistoryRow {
    /// Cells of the list view row (`Name|GUID|Template|Region`).
    pub fn cells(&self) -> [&str; 4] {
        [&self.name, &self.guid, &self.template, &self.region]
    }
}

/// Enabled state of the history window buttons. `UPDATEHISTORYBUTTONS` was an
/// empty stub in 5.5; this replaces it with the state the GUI should apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HistoryButtons {
    pub can_delete: bool,
    pub can_clear: bool,
    pub can_save: bool,
    pub can_load: bool,
    pub count: usize,
}

/// The `$G_HISTORY` GUID list with the 640-entry bound and unique entries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct History {
    capacity: usize,
    entries: Vec<String>,
}

impl Default for History {
    fn default() -> Self {
        Self::new()
    }
}

impl History {
    /// Empty history with the original capacity (`$G_HISTORY_MAX = 640`).
    pub fn new() -> Self {
        Self::with_capacity(HISTORY_MAX)
    }

    /// Empty history with an explicit capacity (at least 1; 0 behaves like an
    /// empty history that rejects every add).
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            capacity,
            entries: Vec::new(),
        }
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn entries(&self) -> &[String] {
        &self.entries
    }

    pub fn contains(&self, guid: &str) -> bool {
        self.entries.iter().any(|entry| entry == guid)
    }

    /// `HISTADDTHIS` (52068-52074) + `__ARRAYPUSH` (52079-52088).
    ///
    /// Returns `true` when the GUID was appended. Empty/non-numeric GUIDs,
    /// duplicates and a full history return `false`. Leading/trailing
    /// whitespace is trimmed before validation (the original stored it
    /// verbatim, which could create entries that `Int()` later failed to read).
    pub fn add(&mut self, guid: &str) -> bool {
        let guid = guid.trim();
        if !is_valid_guid(guid) {
            return false;
        }
        if self.contains(guid) || self.entries.len() >= self.capacity {
            return false;
        }
        self.entries.push(guid.to_owned());
        true
    }

    /// `BTHDELETE` branch of `CHECKHISTORY` (58559-58570): delete the selected
    /// rows and compact the list. Out-of-range and repeated indices are
    /// ignored; order is preserved.
    pub fn remove_indices(&mut self, indices: &[usize]) -> usize {
        let mut remove = vec![false; self.entries.len()];
        let mut removed = 0usize;
        for &index in indices {
            if let Some(slot) = remove.get_mut(index)
                && !*slot
            {
                *slot = true;
                removed += 1;
            }
        }
        if removed > 0 {
            let mut index = 0usize;
            self.entries.retain(|_| {
                let keep = !remove[index];
                index += 1;
                keep
            });
        }
        removed
    }

    /// `BTHCLEAR` branch of `CHECKHISTORY` (58571-58578): clear the history
    /// and seed it with the GUID currently in the editor (`$G_HISTORY[0] =
    /// GUICtrlRead($IGUID)`). An empty or invalid current GUID leaves the
    /// history empty.
    pub fn clear_to(&mut self, current_guid: &str) {
        self.entries.clear();
        let _ = self.add(current_guid);
    }

    /// `UPDATEHISTORYBUTTONS` replacement (state only; the GUI applies it).
    pub fn buttons(&self) -> HistoryButtons {
        HistoryButtons {
            can_delete: !self.entries.is_empty(),
            can_clear: true,
            can_save: !self.entries.is_empty(),
            can_load: true,
            count: self.entries.len(),
        }
    }

    /// `REFRESHHISTORY` row construction (58610-58627).
    ///
    /// Entries that are not positive integers or whose template is empty are
    /// skipped, exactly like the original `Int(...) > 0` + `If $TMPL <> ""`
    /// filter. Row colours are represented by [`HistoryRow::origin`].
    pub fn rows(&self, lookup: &dyn HistoryLookup) -> Vec<HistoryRow> {
        let mut rows = Vec::new();
        for guid in &self.entries {
            if !is_valid_guid(guid) {
                continue;
            }
            let template = lookup.template(guid);
            if template.is_empty() {
                continue;
            }
            rows.push(HistoryRow {
                name: lookup.text_for_id(guid),
                guid: guid.clone(),
                template,
                region: lookup.region(guid),
                origin: asset_origin(guid, lookup.is_mod_file(guid)),
            });
        }
        rows
    }

    /// Serialize as a `.wsp` workspace (`[history]` then one GUID per line,
    /// CRLF line endings, matching AutoIt `FileWriteLine`).
    pub fn to_workspace(&self) -> String {
        let mut out = String::with_capacity(self.entries.len() * 12 + 12);
        out.push_str(WORKSPACE_SECTION);
        out.push_str("\r\n");
        for entry in &self.entries {
            out.push_str(entry);
            out.push_str("\r\n");
        }
        out
    }

    /// Parse a `.wsp` workspace. See [`parse_workspace`].
    pub fn parse_workspace(text: &str) -> (Self, WorkspaceParse) {
        Self::parse_workspace_with_capacity(text, HISTORY_MAX)
    }

    /// Parse a `.wsp` workspace with an explicit capacity.
    pub fn parse_workspace_with_capacity(text: &str, capacity: usize) -> (Self, WorkspaceParse) {
        let report = parse_workspace(text, capacity);
        let history = Self {
            capacity,
            entries: report.entries.clone(),
        };
        (history, report)
    }

    /// Read a `.wsp` workspace from disk (`BTHLOAD`, 58530-58558).
    pub fn read_workspace(path: &Path) -> Result<(Self, WorkspaceParse), WorkspaceError> {
        let bytes = fs::read(path).map_err(|source| WorkspaceError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let text = String::from_utf8_lossy(&bytes);
        Ok(Self::parse_workspace(&text))
    }

    /// Save a `.wsp` workspace (`BTHSAVE`, 58504-58529).
    ///
    /// The `.wsp` extension is appended when missing (original
    /// `StringRight($NAME, 4) <> ".wsp"`), parent directories are created
    /// (`$FO_CREATEPATH`), and the file is replaced atomically. Returns the
    /// final path (with extension).
    pub fn write_workspace(&self, path: &Path) -> Result<PathBuf, WorkspaceError> {
        let final_path = ensure_workspace_extension(path);
        if let Some(parent) = final_path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|source| WorkspaceError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        atomic_write(&final_path, self.to_workspace().as_bytes()).map_err(|source| {
            WorkspaceError::Io {
                path: final_path.clone(),
                source,
            }
        })?;
        Ok(final_path)
    }

    /// Serialize the session history cache (`$APPTEMP & "history.cache"`),
    /// written by `CACHEFILES` (source 61355-61360): first line
    /// `$G_HISTORY_CURRENT`, then exactly `capacity` slots (empty when unused).
    pub fn to_cache(&self, current: usize) -> String {
        let mut out = String::new();
        out.push_str(&current.to_string());
        out.push_str("\r\n");
        for index in 0..self.capacity {
            if let Some(entry) = self.entries.get(index) {
                out.push_str(entry);
            }
            out.push_str("\r\n");
        }
        out
    }

    /// Parse the session history cache (`CREATEDICTIONARIES`, 44441-44447).
    ///
    /// The first line is `$G_HISTORY_CURRENT`; the remaining non-empty lines
    /// are history GUIDs in order. Blank slots, invalid entries and duplicates
    /// are skipped and capped at `HISTORY_MAX` (the original wrote all 640
    /// slots including trailing blanks and could overflow on a long cache).
    pub fn from_cache(text: &str) -> (Self, usize, usize) {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let mut lines = text.split('\n').map(|line| line.trim_end_matches('\r'));
        let current = lines
            .next()
            .and_then(|line| line.trim().parse::<usize>().ok())
            .unwrap_or(0);
        let mut history = Self::new();
        let mut skipped = 0usize;
        for line in lines {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            if !is_valid_guid(line) {
                skipped += 1;
                continue;
            }
            if !history.add(line) {
                skipped += 1;
            }
        }
        (history, current, skipped)
    }
}

/// Result of parsing a `.wsp` file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkspaceParse {
    pub entries: Vec<String>,
    pub section_found: bool,
    pub skipped_invalid: usize,
    pub skipped_duplicate: usize,
    pub truncated: usize,
}

/// Parse a `.wsp` workspace body into valid, unique, bounded GUIDs.
///
/// Accepts CRLF or LF endings and an optional UTF-8 BOM. Only lines after the
/// `[history]` header are read; parsing stops at the next `[section]` header.
pub fn parse_workspace(text: &str, capacity: usize) -> WorkspaceParse {
    let mut report = WorkspaceParse::default();
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut in_history = false;
    for raw in text.split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            if line.eq_ignore_ascii_case(WORKSPACE_SECTION) {
                in_history = true;
                report.section_found = true;
            } else if in_history {
                break;
            }
            continue;
        }
        if !in_history {
            continue;
        }
        if !is_valid_guid(line) {
            report.skipped_invalid += 1;
            continue;
        }
        if report.entries.iter().any(|entry| entry == line) {
            report.skipped_duplicate += 1;
            continue;
        }
        if report.entries.len() >= capacity {
            report.truncated += 1;
            continue;
        }
        report.entries.push(line.to_owned());
    }
    report
}

/// `LVTOARR($LV, $SUBITEM, $BASE = 0)` (52096-52106): collect one list-view
/// column into a vector. Missing columns read as empty strings, matching
/// `_GUICtrlListView_GetItemText`.
pub fn list_view_column(rows: &[Vec<String>], subitem: usize) -> Vec<String> {
    rows.iter()
        .map(|row| row.get(subitem).cloned().unwrap_or_default())
        .collect()
}

/// Append `.wsp` when the path does not already end with it (case-insensitive,
/// matching the original `StringRight($NAME, 4) <> ".wsp"`).
pub fn ensure_workspace_extension(path: &Path) -> PathBuf {
    let is_wsp = path
        .to_string_lossy()
        .to_ascii_lowercase()
        .ends_with(".wsp");
    if is_wsp {
        return path.to_path_buf();
    }
    let mut name: OsString = path.as_os_str().to_os_string();
    name.push(".wsp");
    PathBuf::from(name)
}

/// `@ScriptDir & "\Workspace\"`.
pub fn workspace_dir(app_dir: &Path) -> PathBuf {
    app_dir.join(WORKSPACE_DIR_NAME)
}

/// Errors from reading or writing a workspace file.
#[derive(Debug, thiserror::Error)]
pub enum WorkspaceError {
    #[error("I/O error for {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}

/// Visibility / pin / legend state of the history window (`CHECKHISTORY`
/// 58482-58503, 58579-58595; `SHOWHISTORY` 58628-58635; `HIDEHISTORY`
/// 58636-58640). The GUI owns the widgets; this struct owns the state and the
/// layout arithmetic from `CREATEHISTORYGUI`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HistoryUiState {
    pub visible: bool,
    pub on_top: bool,
    pub legend: bool,
}

impl HistoryUiState {
    pub fn show(&mut self) {
        self.visible = true;
    }

    pub fn hide(&mut self) {
        self.visible = false;
    }

    /// `$BTFINDERCUR` toggle (58590-58595): returns the new visibility.
    pub fn toggle_visible(&mut self) -> bool {
        self.visible = !self.visible;
        self.visible
    }

    /// `$BTHONTOP` toggle (58494-58503): returns the new on-top flag.
    pub fn toggle_on_top(&mut self) -> bool {
        self.on_top = !self.on_top;
        self.on_top
    }

    /// `$BTHLEGEND` toggle (58482-58493): returns the new legend flag.
    pub fn toggle_legend(&mut self) -> bool {
        self.legend = !self.legend;
        self.legend
    }

    /// Current list height inset (`$LH = $GUIH - 100`, or `- 192` with legend).
    pub fn list_inset(&self) -> i32 {
        if self.legend {
            LIST_INSET_LEGEND
        } else {
            LIST_INSET_DEFAULT
        }
    }

    /// List view rectangle `(x, y, width, height)` for an editor window of
    /// `editor_height` pixels (`$GUIH = $G_GUI_H`).
    pub fn list_rect(&self, editor_height: i32) -> (i32, i32, i32, i32) {
        (
            HISTORY_LIST_X,
            HISTORY_LIST_Y,
            HISTORY_LIST_WIDTH,
            editor_height - self.list_inset(),
        )
    }

    /// History window origin: right of the editor, aligned with its top
    /// (`$GUIX = $G_GUI_X + $G_GUI_W`, `$GUIY = $G_GUI_Y + ($G_GUI_H - $GUIH)/2`,
    /// and `$GUIH = $G_GUI_H`).
    pub fn window_origin(editor_x: i32, editor_y: i32, editor_width: i32) -> (i32, i32) {
        (editor_x + editor_width, editor_y)
    }
}

/// `$G_GUID_MIN` as a string; kept for docs/tests of valid GUID ranges.
pub const GUID_MIN_DIGITS: &str = "1400000000";

/// `Int($ID) > 0` test used by `REFRESHHISTORY`, tightened to the GUID domain:
/// a non-empty decimal integer in `1..=i32::MAX`.
fn is_valid_guid(raw: &str) -> bool {
    !raw.is_empty()
        && raw.bytes().all(|byte| byte.is_ascii_digit())
        && matches!(raw.parse::<u32>(), Ok(value) if value >= 1 && value <= i32::MAX as u32)
}

fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "workspace".to_owned());
    let unique = format!(
        ".{file_name}.{}.{}.tmp",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or(0)
    );
    let temp = parent.join(unique);
    let result = (|| -> io::Result<()> {
        fs::write(&temp, bytes)?;
        fs::rename(&temp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guid_validation_bounds() {
        assert!(is_valid_guid("15000000"));
        assert!(is_valid_guid("2147483647"));
        assert!(!is_valid_guid("0"));
        assert!(!is_valid_guid("2147483648"));
        assert!(!is_valid_guid("-5"));
        assert!(!is_valid_guid("12x"));
        assert!(!is_valid_guid(""));
    }

    #[test]
    fn origin_matches_assettype() {
        assert_eq!(asset_origin("15000000", false), AssetOrigin::Original);
        assert_eq!(asset_origin("15000000", true), AssetOrigin::Edited);
        assert_eq!(asset_origin("1400000000", false), AssetOrigin::Created);
        assert_eq!(asset_origin("not-a-guid", false), AssetOrigin::Original);
        assert_eq!(AssetOrigin::Original.asset_type(), 0);
        assert_eq!(AssetOrigin::Edited.asset_type(), 1);
        assert_eq!(AssetOrigin::Created.asset_type(), 2);
    }
}
