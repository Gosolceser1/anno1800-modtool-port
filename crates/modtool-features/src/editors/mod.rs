//! Library of the Farm and Factory editors: production chains, farm fields,
//! fertilities, regions, and small helpers for the other editors.

pub use modtool_core::autoit::autoit_int;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::{Document, NodeId, XmlError};
use modtool_core::path::SafeRelativePath;
use modtool_mods::clone::{CloneError, CloneOptions, clone_modops_bytes};
use modtool_mods::guid::Guid;
use serde::Serialize;
use thiserror::Error;

use crate::translation::{GuiTranslations, gui_translate};

mod chains;
mod farm_field;
mod fertility;
mod regions;

pub use chains::*;
pub use farm_field::*;
pub use fertility::*;
pub use regions::*;

/// Errors from the Farm/Factory editor backend.
#[derive(Debug, Error)]
pub enum EditorError {
    /// DOM parse/serialize/edit failure.
    #[error(transparent)]
    Xml(#[from] XmlError),
    /// File system failure.
    #[error("i/o error on {path}: {source}")]
    Io {
        /// Path being read/written.
        path: PathBuf,
        /// Underlying error.
        #[source]
        source: std::io::Error,
    },
    /// The document contains no `<Asset>` element.
    #[error("no <Asset> element in document")]
    MissingAsset,
    /// The asset has no `Values/Standard/GUID`.
    #[error("asset is missing Values/Standard/GUID")]
    MissingGuid,
    /// A required wrapper element is not present.
    #[error("expected <{expected}> element, found <{found}>")]
    UnexpectedRoot {
        /// Expected element name.
        expected: &'static str,
        /// Found element name.
        found: String,
    },
    /// `CLONEFARMFIELD`/MODCLONE failure.
    #[error(transparent)]
    Clone(#[from] CloneError),
    /// A GUID argument is not a canonical decimal GUID.
    #[error("invalid GUID {0:?}")]
    InvalidGuid(String),
    /// A fertility region file has no `AllowedFertilities`.
    #[error("region document has no AllowedFertilities element")]
    MissingAllowedFertilities,
    /// Invalid argument for a helper.
    #[error("invalid argument: {0}")]
    Invalid(String),
}

fn io_error(path: &Path, source: std::io::Error) -> EditorError {
    EditorError::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// Region IDs checked by `GETREGIONSTRING` (48226–48244) in output order.
pub const REGION_NAMES: [&str; 4] = ["Moderate", "Colony01", "Arctic", "Africa"];

/// Fertility-set asset GUIDs for the four region tabs (`$RID`, 58036).
pub const FERTILITY_REGION_RIDS: [&str; 4] = ["5000000", "5000001", "160001", "114327"];

/// Farm-field GUID per fertility row (`$FERTFIELDS`, 58037; index 0 = tab 1).
/// Empty entries are fertilities that have no editable farm field.
pub const FERTILITY_FIELDS: [&str; FERTILITY_ROWS] = [
    "1010273", "100656", "1010270", "1010272", "1010334", "1010338", "1010337", "1010336",
    "1010335", "1010559", "", "", "", "1010274", "114490", "114492", "114494", "114495", "114496",
    "114488", "", "", "100657", "", "101282", "101253", "101280", "", "5464", "5815",
];

/// Fertility GUID per row (`$FERTGUIDS`, 58038; index 0 corresponds to AutoIt
/// index 1). The last two, herbs and orchids, came with a later DLC and are
/// missing in the original.
pub const FERTILITY_GUIDS: [&str; FERTILITY_ROWS] = [
    "1010569", "1010570", "1010571", "1010572", "1010573", "1010574", "1010575", "1010576",
    "1010577", "1010581", "112858", "112859", "112860", "114236", "114343", "114345", "114347",
    "114348", "114349", "114352", "115264", "118727", "120013", "120018", "120038", "120039",
    "120040", "120017", "6250", "6251",
];

/// Rows of the fertility matrix (28 in the original, 58063 / 58144).
pub const FERTILITY_ROWS: usize = 30;

/// `FIXMAINFACTORY` unconditionally auto-checks when the output is not in the
/// output index; these output GUIDs are excluded from `GETOUTPUT` for the main
/// factory relation (48545).
///
/// The first three are the buildings for build permits of 2022; the game has
/// three more of that kind now (`*_BuildPermit`: 24652, 24657, 24658).
const OUTPUT_SPECIAL_CASES: [&str; 7] = [
    "124737",
    "124738",
    "124739",
    "2000006000",
    "24652",
    "24657",
    "24658",
];

/// Coal-mine / participant special cases in `GETOUTPUT` (48554–48558).
const COAL_MINE_A: &str = "1010304";
const COAL_MINE_B: &str = "1010298";

/// Participant table used inside `GETOUTPUT` for the coal-mine swap.
const PARTICIPANTS_COAL_SWAP_LOW: usize = 2;
const PARTICIPANTS_COAL_SWAP_HIGH: usize = 5;

/// `SAVEFARM` field region list (54302).
pub const FARM_FIELD_REGIONS: &str = "Moderate;Colony01;Africa;Arctic";

/// Map of `TEXTFORID`-style ID → display text (built from game texts files or
/// `READMODLANGTEXT`).
pub type NameMap = BTreeMap<String, String>;

/// `CLEANSTRING($NAME, $LOW)` (44131).
pub fn clean_string(name: &str, low: u8) -> String {
    use crate::translation::CleanStringMode;
    let mode = match low {
        1 => CleanStringMode::Lower,
        2 => CleanStringMode::KeepCase,
        _ => CleanStringMode::Other,
    };
    crate::translation::clean_string(name, mode)
}

/// `TEXTFORID($ITEMID, $CLEAN = 0)` (44854–44868) for a borrowed name map.
///
/// Unknown IDs are returned as-is (except `"0"` → `""`) and `&amp;` in mapped
/// text is decoded once, exactly like the original.
pub fn text_for_id(names: &NameMap, id: &str) -> String {
    if id.is_empty() {
        return String::new();
    }
    if let Some(text) = names.get(id) {
        return text.replace("&amp;", "&");
    }
    if id == "0" {
        return String::new();
    }
    id.to_owned()
}

/// `CLEANSTRING`-ed ID for `TEXTFORID($ID, $CLEAN)` callers: comments in
/// `FERT*` use `$CLEAN = 2`, `FARMCREATE*`/`SAVEFARM` icon names use `$CLEAN = 1`.
pub fn text_for_id_cleaned(names: &NameMap, id: &str, low: u8) -> String {
    let text = text_for_id(names, id);
    clean_string(&text, low)
}

/// Icon path written by `SAVEFARM`/`SAVEFACTORY7` (`"data/modgraphics/icons/icon_" & $CLEANNAME & ".png"`,
/// 53514 / 54097) where `$CLEANNAME = StringLower(CLEANSTRING($ONAME))`.
pub fn mod_icon_filename(display_name: &str) -> String {
    format!(
        "data/modgraphics/icons/icon_{}.png",
        clean_string(display_name, 1)
    )
}

/// Parse an `xml.List` file (e.g. `_lFertilityAll/xml.list`,
/// `_tFarmfieldsAll/xml.list`) the way `_FILEREADTOARRAY` + `String(Int(…))`
/// does: one leading integer per line, normalised through `Int()`.
pub fn parse_list_ids(text: &str) -> Vec<String> {
    let mut ids = Vec::new();
    for line in text.lines() {
        let line = line.trim_start_matches('\u{feff}').trim();
        if line.is_empty() {
            continue;
        }
        let first = line.chars().next().unwrap_or(' ');
        if !first.is_ascii_digit() {
            continue;
        }
        ids.push(autoit_int(line).to_string());
    }
    ids
}

// -- XML helpers ------------------------------------------------------------

pub(crate) fn path_text(doc: &Document, from: NodeId, path: &[&str]) -> Option<String> {
    doc.find_path(from, path)
        .and_then(|node| doc.text_content(node))
        .map(|text| text.trim().to_owned())
}

pub(crate) fn path_node(doc: &Document, from: NodeId, path: &[&str]) -> Option<NodeId> {
    doc.find_path(from, path)
}

fn ensure_child(doc: &mut Document, parent: NodeId, name: &str) -> Result<NodeId, EditorError> {
    if let Some(existing) = doc.child(parent, name) {
        return Ok(existing);
    }
    let node = doc.new_element(name)?;
    doc.append_child(parent, node)?;
    Ok(node)
}

pub(crate) fn ensure_path(
    doc: &mut Document,
    from: NodeId,
    path: &[&str],
) -> Result<NodeId, EditorError> {
    let mut current = from;
    for name in path {
        current = ensure_child(doc, current, name)?;
    }
    Ok(current)
}

pub(crate) fn set_child_text(
    doc: &mut Document,
    parent: NodeId,
    name: &str,
    value: &str,
) -> Result<bool, EditorError> {
    if let Some(existing) = doc.child(parent, name) {
        let current = doc.text_content(existing).unwrap_or_default();
        if current.trim() == value {
            return Ok(false);
        }
        doc.set_text_content(existing, value)?;
        Ok(true)
    } else {
        let node = ensure_child(doc, parent, name)?;
        doc.set_text_content(node, value)?;
        Ok(true)
    }
}

/// Directory copy used by `FERTRESTORE` (`DirCopy(..., 1)`).
fn copy_dir_recursive(source: &Path, destination: &Path) -> Result<(), EditorError> {
    let metadata = fs::metadata(source).map_err(|error| io_error(source, error))?;
    if !metadata.is_dir() {
        return Err(EditorError::Invalid(format!(
            "{} is not a directory",
            source.display()
        )));
    }
    fs::create_dir_all(destination).map_err(|error| io_error(destination, error))?;
    let entries = fs::read_dir(source).map_err(|error| io_error(source, error))?;
    for entry in entries {
        let entry = entry.map_err(|error| io_error(source, error))?;
        let file_type = entry
            .file_type()
            .map_err(|error| io_error(&entry.path(), error))?;
        let target = destination.join(entry.file_name());
        if file_type.is_dir() {
            copy_dir_recursive(&entry.path(), &target)?;
        } else if file_type.is_file() {
            fs::copy(entry.path(), &target).map_err(|error| io_error(&entry.path(), error))?;
        }
    }
    Ok(())
}

/// The four region checkboxes (`GETREGIONSTRING` 48226–48244,
/// `SETREGIONSTRING` 47650–47671). Order of serialization is Moderate,
/// Colony01, Arctic, Africa.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct RegionSet {
    /// `$CMODERATE`
    pub moderate: bool,
    /// `$CCOLONY01`
    pub colony01: bool,
    /// `$CARCTIC`
    pub arctic: bool,
    /// `$CAFRICA`
    pub africa: bool,
}

impl RegionSet {
    /// Empty selection.
    pub const fn new() -> Self {
        Self {
            moderate: false,
            colony01: false,
            arctic: false,
            africa: false,
        }
    }

    /// `SETREGIONSTRING($LINE)` (47650–47671): substring checks, so a value
    /// like `Moderate;Colony01` sets both boxes.
    pub fn from_region_string(value: &str) -> Self {
        Self {
            moderate: value.contains("Moderate"),
            colony01: value.contains("Colony01"),
            arctic: value.contains("Arctic"),
            africa: value.contains("Africa"),
        }
    }

    /// `GETREGIONSTRING()` (48226–48244).
    pub fn to_region_string(self) -> String {
        let mut value = String::new();
        for (checked, name) in [
            (self.moderate, "Moderate"),
            (self.colony01, "Colony01"),
            (self.arctic, "Arctic"),
            (self.africa, "Africa"),
        ] {
            if checked {
                if !value.is_empty() {
                    value.push(';');
                }
                value.push_str(name);
            }
        }
        value
    }

    /// Whether no region is ticked.
    pub fn is_empty(self) -> bool {
        !(self.moderate || self.colony01 || self.arctic || self.africa)
    }

    /// `GETOUTPUT` region filter (48548): a candidate matches when its
    /// `AssociatedRegions` string contains the name of any ticked region.
    pub fn matches_object_region(self, object_region: &str) -> bool {
        (self.moderate && object_region.contains("Moderate"))
            || (self.colony01 && object_region.contains("Colony01"))
            || (self.arctic && object_region.contains("Arctic"))
            || (self.africa && object_region.contains("Africa"))
    }
}

/// `Building/TerrainType` (50926–50935, 51353–51365) and the `CBTERRAINTYPE`
/// combo order (71802–71805, 72304–72307).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TerrainType {
    /// `Terrain` (index 0, "Solid ground").
    #[default]
    Terrain,
    /// `Coast` (index 1, "Coast only").
    Coast,
    /// `Water_Excluding_Coast` (index 2, "Water only").
    WaterExcludingCoast,
    /// `Water_Including_Coast` (index 3, "Water and coast").
    WaterIncludingCoast,
}

impl TerrainType {
    /// Parse `Building/TerrainType`; unknown/missing values are `Terrain`
    /// (the loader's `Else` branch).
    pub fn from_xml(value: Option<&str>) -> Self {
        match value.map(str::trim) {
            Some("Coast") => Self::Coast,
            Some("Water_Excluding_Coast") => Self::WaterExcludingCoast,
            Some("Water_Including_Coast") => Self::WaterIncludingCoast,
            _ => Self::Terrain,
        }
    }

    /// Text written to `Building/TerrainType` by `XMLOUTPUTTERRAINTYPE`
    /// (59362–59370).
    pub const fn as_xml(self) -> &'static str {
        match self {
            Self::Terrain => "Terrain",
            Self::Coast => "Coast",
            Self::WaterExcludingCoast => "Water_Excluding_Coast",
            Self::WaterIncludingCoast => "Water_Including_Coast",
        }
    }
}

/// Chain lookup selection: region checkboxes plus `CBPARTICIPANTS` combo
/// index (used by `GETOUTPUT` 48548–48558).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct ChainSelection {
    /// `$CMODERATE` … `$CAFRICA`.
    pub regions: RegionSet,
    /// `_GUICTRLCOMBOBOX_GETCURSEL($CBPARTICIPANTS)`.
    pub participants: usize,
}

/// First `<Asset>` element in the document (the original `//Asset/...` XPaths
/// resolve to the first asset of a per-asset wrapper file).
pub fn first_asset(doc: &Document) -> Option<NodeId> {
    if let Some(root) = doc.root_element()
        && doc.name(root) == Some("Asset")
    {
        return Some(root);
    }
    doc.descendants_named(doc.root(), "Asset").next()
}

// -- Shared apply helpers ----------------------------------------------------

fn safe_comment(value: &str) -> String {
    let mut text = value.replace("--", "- -");
    if text.ends_with('-') {
        text.push(' ');
    }
    text
}
