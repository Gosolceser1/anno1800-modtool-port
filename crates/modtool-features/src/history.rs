//! The list of opened objects (`$G_HISTORY`, 52068) and its files: workspaces
//! (`*.wsp`: `[history]`, then one GUID per line) and `Temp\history.cache`.
//!
//! Unlike the original, a list that is full stays as it is, and only GUIDs are
//! read from a file.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// `$G_HISTORY_MAX` (38335)
pub const HISTORY_MAX: usize = 640;
const WORKSPACE_SECTION: &str = "[history]";
/// `$G_BASEGUIDLOWEST` (38958): objects of mods start here.
pub const GUID_RANGE_LOW: u32 = 1_400_000_000;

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

    pub fn remove(&mut self, guid: &str) {
        self.entries.retain(|entry| entry != guid);
    }

    /// `BTHCLEAR` branch of `CHECKHISTORY` (58571-58578): clear the history
    /// and seed it with the GUID currently in the editor (`$G_HISTORY[0] =
    /// GUICtrlRead($IGUID)`). An empty or invalid current GUID leaves the
    /// history empty.
    pub fn clear_to(&mut self, current_guid: &str) {
        self.entries.clear();
        let _ = self.add(current_guid);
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

    /// Read a workspace (`BTHLOAD`, 58530).
    pub fn read_workspace(path: &Path) -> Result<Self, WorkspaceError> {
        let text = modtool_core::autoit::read_text(path).map_err(|source| WorkspaceError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        Ok(Self {
            entries: parse_workspace(&text, HISTORY_MAX).entries,
            ..Self::new()
        })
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

    /// `Temp\history.cache` (61355): the unused `$G_HISTORY_CURRENT`, then
    /// all places of the list.
    pub fn to_cache(&self) -> String {
        let empty = std::iter::repeat_n("", self.capacity - self.entries.len());
        let lines = std::iter::once("0").chain(self.entries.iter().map(String::as_str));
        lines.chain(empty).flat_map(|line| [line, "\r\n"]).collect()
    }

    /// Read `Temp\history.cache` (44441).
    pub fn from_cache(text: &str) -> Self {
        let mut history = Self::new();
        for line in text.lines().skip(1) {
            history.add(line);
        }
        history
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
