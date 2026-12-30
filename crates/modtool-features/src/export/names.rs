//! Names of the mod and its files, kind of an object (`ASSETTYPE`).

use super::*;

/// `GET2VAL($VAL1 = 3, $VAL2 = 3)` (54408–54441): the model width and height
/// entered in the "Unknown model size" dialog.
///
/// The dialog itself is GUI-only.  The original prefilled the two inputs with
/// `3` and passed their raw strings to `FIXMODEL`, where a non-numeric value
/// silently became `0` in the `BuildBlocker` divisions.  This port parses the
/// values up front: an empty field keeps the default `3`, a positive finite
/// number is accepted, and anything else is an error so the GUI can ask again.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModelDimensions {
    /// `$IMODELWIDTH` (`GET2VAL` `$ARR[0]`).
    pub width: f64,
    /// `$IMODELHEIGHT` (`GET2VAL` `$ARR[1]`).
    pub height: f64,
}

impl Default for ModelDimensions {
    fn default() -> Self {
        Self {
            width: DEFAULT_MODEL_WIDTH,
            height: DEFAULT_MODEL_HEIGHT,
        }
    }
}

impl ModelDimensions {
    /// Build from explicit numeric values.
    pub fn new(width: f64, height: f64) -> Result<Self, ExportError> {
        for (label, value) in [("width", width), ("height", height)] {
            if !value.is_finite() || value <= 0.0 {
                return Err(ExportError::InvalidInput(format!(
                    "model {label} must be a positive number, got {value}"
                )));
            }
        }
        Ok(Self { width, height })
    }

    /// `GET2VAL` result from the dialog's two text fields.  Empty fields use
    /// the original defaults (`3`); non-numeric, zero, negative or non-finite
    /// input is rejected.
    pub fn from_dialog_inputs(width: &str, height: &str) -> Result<Self, ExportError> {
        let parse = |raw: &str, default: f64, label: &str| -> Result<f64, ExportError> {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return Ok(default);
            }
            let value: f64 = trimmed.parse().map_err(|_| {
                ExportError::InvalidInput(format!("model {label} {raw:?} is not a number"))
            })?;
            if !value.is_finite() || value <= 0.0 {
                return Err(ExportError::InvalidInput(format!(
                    "model {label} must be a positive number, got {raw:?}"
                )));
            }
            Ok(value)
        };
        let width = parse(width, DEFAULT_MODEL_WIDTH, "width")?;
        let height = parse(height, DEFAULT_MODEL_HEIGHT, "height")?;
        Ok(Self { width, height })
    }

    /// Format one dimension the way AutoIt converts the division result to a
    /// string: `1.5`, `2`, `-1.5`, `-2`.
    pub(super) fn format_value(value: f64) -> String {
        if value == 0.0 {
            "0".to_owned()
        } else {
            value.to_string()
        }
    }
}

/// Cleaned names computed by `CREATEMOD` (53164–53175): the icon name is
/// `CLEANSTRING($ONAME)`; the default mod name adds the region suffix (except
/// for `Item` and `Vehicle`) and the dialog value is cleaned the same way.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExportNames {
    /// `$ICONNAME`: `CLEANSTRING($ONAME)` without the region suffix.
    pub icon_name: String,
    /// Default value of `$IMODNAME_SAVE` (cleaned object name + suffix).
    pub default_mod_name: String,
    /// Final cleaned mod name that was or will be used.
    pub mod_name: String,
    /// Final mod folder name: `SORTER()` + `mod_name`.
    pub folder_name: String,
}

/// `GETREGIONSTRING` suffix appended to the default mod name (53169–53174):
/// `_aw` (Moderate), `_nw` (Colony01), `_ar` (Arctic), `_en` (Africa), in that
/// order and only when the region string contains the region name.
pub fn region_suffix(region: &str) -> String {
    let mut suffix = String::new();
    if region.contains("Moderate") {
        suffix.push_str("_aw");
    }
    if region.contains("Colony01") {
        suffix.push_str("_nw");
    }
    if region.contains("Arctic") {
        suffix.push_str("_ar");
    }
    if region.contains("Africa") {
        suffix.push_str("_en");
    }
    suffix
}

/// Compute the cleaned names of a mod export (`CREATEMOD` 53164–53175, 53230).
///
/// * `object_name` — `$ONAME`; `CLEANSTRING` is applied.
/// * `mod_name_override` — the dialog value (`$RESSAVE`); when `Some` it is
///   cleaned and used verbatim (the region suffix is *not* re-applied, exactly
///   like the original "Save" button, which only cleans the field value).
/// * `region` — `GETREGIONSTRING()`; the suffix is only added for editors other
///   than `Item` and `Vehicle`.
///
/// The original allowed an empty cleaned name (producing `icon_.png` and a
/// nameless folder on a crafted dialog input); the port rejects that.
pub fn derive_export_names(
    layout: &ExportLayout,
    editor: LegacyEditor,
    object_name: &str,
    mod_name_override: Option<&str>,
    region: &str,
) -> Result<ExportNames, ExportError> {
    let icon_name = buildmenu::clean_string(object_name);
    if icon_name.is_empty() {
        return Err(ExportError::InvalidInput(format!(
            "object name {object_name:?} produces an empty CLEANSTRING name"
        )));
    }
    let mut default_mod_name = icon_name.clone();
    if !matches!(editor, LegacyEditor::Item | LegacyEditor::Vehicle) {
        default_mod_name.push_str(&region_suffix(region));
    }
    let mod_name = match mod_name_override {
        Some(raw) => buildmenu::clean_string(raw),
        None => default_mod_name.clone(),
    };
    if mod_name.is_empty() {
        return Err(ExportError::InvalidInput(
            "mod name is empty after CLEANSTRING".to_owned(),
        ));
    }
    let folder_name = format!("{}{}", layout.sorter(), mod_name);
    validate_mod_name(&folder_name).map_err(|_| {
        ExportError::InvalidInput(format!("unsafe mod folder name {folder_name:?}"))
    })?;
    Ok(ExportNames {
        icon_name,
        default_mod_name,
        mod_name,
        folder_name,
    })
}

/// `ASSETTYPE` result values (67514–67522).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum AssetType {
    /// `0`: original game asset (no `_MOD].xml` wrapper and below the base GUID).
    Original = 0,
    /// `1`: original asset overridden by a ModTool `_MOD].xml` wrapper.
    ModifiedOriginal = 1,
    /// `2`: asset in the mod GUID range (`>= $G_BASEGUIDLOWEST`).
    ModAsset = 2,
}

impl AssetType {
    /// Raw AutoIt return value (`0`, `1` or `2`).
    pub const fn code(self) -> u8 {
        self as u8
    }
}

/// `ASSETTYPE($ID)` (67514–67522).
///
/// * `id` may be a GUID or an existing file path (`FILENAMEFROMID` returns the
///   path when it exists).
/// * A GUID below `$G_BASEGUIDLOWEST` is a modified original when
///   `FILENAMEFROMID($ID, True)` resolves to a wrapper whose name contains
///   `_MOD].xml`; otherwise it is an original.
/// * A GUID at or above `$G_BASEGUIDLOWEST` is always a mod asset.
///
/// `t_all_dir` is `EditorFiles/_tAll`.  When it is `None` or missing, no
/// wrapper can be found for an original GUID (returns [`AssetType::Original`]);
/// the GUI can pass `Some` once the cache exists.  Unlike the original the
/// lookup is deterministic: a sorted directory scan preferring `_MOD].xml`.
pub fn asset_type(id: &str, t_all_dir: Option<&Path>) -> AssetType {
    let raw = id.trim();
    let path = Path::new(raw);
    if path.is_file() && path.to_string_lossy().contains("_MOD].xml") {
        return AssetType::ModifiedOriginal;
    }
    let numeric = buildmenu::guid_number(raw);
    if numeric >= u64::from(BASE_GUID_LOWEST) {
        return AssetType::ModAsset;
    }
    if let Some(t_all_dir) = t_all_dir
        && let Ok(Some(wrapper)) = find_t_all_wrapper(t_all_dir, raw, true)
        && wrapper.to_string_lossy().contains("_MOD].xml")
    {
        return AssetType::ModifiedOriginal;
    }
    AssetType::Original
}

/// `FILENAMEFROMID`/`FILENAMEWILD` subset (48385–48444): resolve the
/// `EditorFiles/_tAll/<GUID> [*.xml` wrapper of an asset.
///
/// * An existing file path is returned unchanged (the original `FileExists`
///   shortcut of `FILENAMEFROMID`).
/// * Otherwise `_tAll` is scanned for files whose name starts with
///   `<normalized GUID> [`.  Empty (zero-byte) files are ignored.
/// * With `prefer_mod` the `_MOD].xml` wrapper wins over an original wrapper,
///   matching `FILENAMEFROMID(..., True)` / `FILENAMEWILD`'s `_MOD` handling.
/// * The candidates are sorted before selection so the result is
///   deterministic (the original depended on directory order).
///
/// Returns `Ok(None)` when the directory or no matching wrapper exists.
pub fn find_t_all_wrapper(
    t_all_dir: &Path,
    guid: &str,
    prefer_mod: bool,
) -> Result<Option<PathBuf>, ExportError> {
    let raw = guid.trim();
    if raw.is_empty() {
        return Ok(None);
    }
    let path = Path::new(raw);
    if path.is_file() {
        return Ok(Some(path.to_path_buf()));
    }
    let normalized = normalize_guid_text(raw);
    if normalized.is_empty() {
        return Ok(None);
    }
    let entries = match fs::read_dir(t_all_dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(io_error(t_all_dir, error)),
    };
    let prefix = format!("{normalized} [");
    let mut names: Vec<String> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| io_error(t_all_dir, error))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with(&prefix) {
            continue;
        }
        let metadata = entry
            .metadata()
            .map_err(|error| io_error(&entry.path(), error))?;
        if metadata.is_file() && metadata.len() > 0 {
            names.push(name);
        }
    }
    names.sort();
    if names.is_empty() {
        return Ok(None);
    }
    let chosen = if prefer_mod {
        names
            .iter()
            .rev()
            .find(|name| name.contains("_MOD].xml"))
            .or_else(|| names.first())
            .cloned()
    } else {
        names.first().cloned()
    };
    Ok(chosen.map(|name| t_all_dir.join(name)))
}
