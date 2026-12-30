//! AutoIt GUID-manager / used-GUID cache backend port (full-port wave 7).
//!
//! Source file: `_research/autoit/AssetEditor.decoded.au3` (SHA-256
//! `0D2723C6…EF22F716`); line ranges below refer to that file. The
//! identification/allocation primitives (`ISFREEGUID`, `GETFREEGUID`,
//! `ADDUSEDGUID`, `GETUSEDGUIDS` reservations) are already implemented by
//! `modtool-mods::guid::GuidRegistry`; this module ports the remaining
//! GUID-manager functions on top of that registry.
//!
//! | AutoIt function | Lines | Port |
//! |---|---|---|
//! | `ISFREEGUID` | 57394-57400 | [`is_free_guid`] |
//! | `ADDUSEDGUID` | 57411-57415 | [`add_used_guid`] |
//! | `GETUSEDGUIDS` | 57429-57458 | [`default_workforce_catalog`] + [`load_used_guids`] |
//! | `GETUSEDGUIDSFROMCACHE` | 57416-57428 | [`GuidCache`], [`load_used_guids`] |
//! | `CONVERTGUID` | 57732-57764 | [`convert_guid`], [`Region`], [`PARTICIPANTS`] |
//! | `VALIDGUID` | 64915-64922 | [`valid_guid`] |
//! | `GUIDCHECK` | 56219-56237 | [`guid_check`] |
//! | `RELEASEUNUSEDGUIDS_XMLGET` | 47921-47947 | [`release_unused_guids`] |
//! | `RELEASEUNUSEDGUIDS` | 47948-47996 | [`release_unused_guids`] |
//! | `REPLACESTRINGINFILE` | 67976-67992 | [`replace_guid_references`] (XML-aware) |
//! | `FIXDOUBLEGUIDS` | 67993-68017 | [`fix_double_guids`] |
//! | `SCANDOUBLEGUIDS` | 68018-68053 | [`scan_double_guids`] |
//! | `REFRESHGUIDLISTVIEW` / `CREATEGUIDMGR` | 67813-67975 | GUI-only: ported in `modtool-gui::guid_ui` (this module supplies the data backend) |
//! | `ISSEPMOD` / `SORTER` helpers | 63590-63615, 67472-67476 | [`is_sep_mod`], [`resolve_mod_folder`] |
//!
//! # Fixed original defects
//!
//! * `REPLACESTRINGINFILE` was a line-by-line case-insensitive text replace
//!   through a single temp file (`$APPTEMP\guid.tmp`) with `FileDelete` +
//!   `FileMove`; it could corrupt XML (replaced inside comments/CDATA),
//!   silently drop a file without a trailing newline, and two saves could
//!   collide on the shared temp name. GUID repair now parses the XML with the
//!   tolerant Rust DOM, replaces only exact GUID text/attribute values
//!   (`replace_guid_references`) and writes atomically.
//! * `SCANDOUBLEGUIDS` and `FIXDOUBLEGUIDS` disagreed about `ISSEPMOD` folders
//!   and `"->"` was used as a field separator, so mod folders containing
//!   `"->"` produced bogus records. Both now use the same structured scan and
//!   skip separator folders consistently.
//! * `FIXDOUBLEGUIDS` allocated one GUID per *reported* duplicate even when
//!   the duplicate was in the same mod as the original, then replaced every
//!   occurrence in that mod with the same new GUID (leaving it duplicated).
//!   Cross-mod duplicates rename all references of the later mod; a repeated
//!   GUID inside one mod keeps the first occurrence and renumbers each later
//!   occurrence.
//! * `REPLACESTRINGINFILE` touched only the 11 hard-coded language files.
//!   Repair now updates every `texts_*.xml` present in the mod.
//! * `RELEASEUNUSEDGUIDS` rebuilt the used list from disk only, dropping the
//!   hard-coded reserved GUIDs (`GETUSEDGUIDS`), so a later allocation could
//!   hand out IDs the original code deliberately reserved. Reserved GUIDs are
//!   always retained. Its `GGTARGET & "\" & SORTER() & name` join could double
//!   a `_` prefix; [`resolve_mod_folder`] probes both spellings.
//! * `GETUSEDGUIDSFROMCACHE` trusted every line of `guids.cache` (duplicates,
//!   blanks, garbage). [`GuidCache`] validates, de-duplicates and sorts.
//! * `VALIDGUID` returned the raw string when its numeric value was in range
//!   (keeping whitespace/leading zeros). [`valid_guid`] returns the canonical
//!   decimal spelling.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::{Document, NodeId};
use modtool_mods::guid::{
    DEFAULT_BASE_GUID, GUID_RANGE_HIGH, GUID_RANGE_LOW, Guid, GuidError, GuidRegistry,
};

/// `$G_GUID_MIN` (source 38600) = `$G_BASEGUIDLOWEST` (38958).
pub const GUID_MIN: u32 = GUID_RANGE_LOW;
/// `$G_GUID_MAX` (source 38601).
pub const GUID_MAX: u32 = GUID_RANGE_HIGH;
/// Exclusive upper bound of `VALIDGUID` (`Int($GUID) < 2147483647`).
pub const VALID_GUID_MAX_EXCLUSIVE: u32 = 2_147_483_647;
/// Name of the AutoIt/CreateCache used-GUID cache (`$APPTEMP & "guids.cache"`).
pub const CACHE_FILE_NAME: &str = "guids.cache";
/// `SORTER()` returns `"_"` when `$G_MODTOOL_FIRST = 1` (default, source 38564 /
/// 67472-67476), otherwise an empty string.
pub const MOD_FOLDER_PREFIX: &str = "_";
/// Archive-relative asset definition path used by every AutoIt scan.
pub const ASSETS_XML_RELATIVE: &str = "data/config/export/main/asset/assets.xml";
/// Localized text folder inside a mod.
pub const GUI_TEXTS_RELATIVE: &str = "data/config/gui";
/// `$G_LANGUAGE_TEXTFILES` (source 38954).
pub const LANGUAGE_TEXT_FILES: [&str; 11] = [
    "texts_english.xml",
    "texts_german.xml",
    "texts_french.xml",
    "texts_italian.xml",
    "texts_chinese.xml",
    "texts_japanese.xml",
    "texts_korean.xml",
    "texts_polish.xml",
    "texts_russian.xml",
    "texts_spanish.xml",
    "texts_taiwanese.xml",
];

/// Errors from GUID-manager file operations.
#[derive(Debug, thiserror::Error)]
pub enum GuidManagerError {
    #[error("I/O error for {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("XML error in {path}: {source}")]
    Xml {
        path: PathBuf,
        #[source]
        source: modtool_core::asset_xml::XmlError,
    },
    #[error("GUID allocation failed: {0}")]
    Guid(#[from] GuidError),
}

// ---------------------------------------------------------------------------
// GUID validation and free-GUID helpers
// ---------------------------------------------------------------------------

/// `VALIDGUID` (64915-64922): return the canonical GUID when its numeric value
/// is in `[$G_BASEGUIDLOWEST, 2147483647)`, otherwise the base GUID.
pub fn valid_guid(raw: &str) -> String {
    valid_guid_with_base(raw, DEFAULT_BASE_GUID)
}

/// [`valid_guid`] with the configured base GUID (`$G_BASEGUIDLOWEST`).
pub fn valid_guid_with_base(raw: &str, base: u32) -> String {
    match parse_decimal(raw.trim()) {
        Some(value) if value >= base && value < VALID_GUID_MAX_EXCLUSIVE => value.to_string(),
        _ => base.to_string(),
    }
}

/// `ISFREEGUID` (57394-57400): the GUID is at or above the base and not used.
pub fn is_free_guid(guid: u32, registry: &GuidRegistry) -> bool {
    registry.is_free(Guid::new(guid))
}

/// `ADDUSEDGUID` (57411-57415): record GUIDs at or above `$G_BASEGUIDLOWEST`.
///
/// Returns `true` when the GUID was new to the registry. Both this function
/// and [`is_free_guid`] use the registry's configured base, fixing the 5.5
/// mismatch where a customised `$G_BASEGUID` changed `ISFREEGUID` but
/// `ADDUSEDGUID` kept comparing against the fixed `$G_BASEGUIDLOWEST`.
pub fn add_used_guid(guid: u32, registry: &mut GuidRegistry) -> bool {
    if guid < registry.base() {
        return false;
    }
    registry.insert(Guid::new(guid), "used")
}

fn parse_decimal(raw: &str) -> Option<u32> {
    if raw.is_empty() || !raw.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    raw.parse::<u32>().ok()
}

// ---------------------------------------------------------------------------
// Participant / region tables (CONVERTGUID)
// ---------------------------------------------------------------------------

/// Region groups used by `UPDATEPARTICIPANT` (source 48293-48302) and
/// `CONVERTGUID` (57732-57764).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Region {
    Moderate,
    Colony01,
    Arctic,
    Africa,
}

impl Region {
    /// Exact region token used in the editor state (`$REGION = "Moderate"` …).
    pub const fn as_str(self) -> &'static str {
        match self {
            Region::Moderate => "Moderate",
            Region::Colony01 => "Colony01",
            Region::Arctic => "Arctic",
            Region::Africa => "Africa",
        }
    }

    /// Parse the exact `$REGION` token; `CONVERTGUID` only matches these four
    /// spellings.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "Moderate" => Some(Region::Moderate),
            "Colony01" => Some(Region::Colony01),
            "Arctic" => Some(Region::Arctic),
            "Africa" => Some(Region::Africa),
            _ => None,
        }
    }

    /// Default participant index `UPDATEPARTICIPANT` is called with by
    /// `CONVERTGUID`: `$ARRPARTICIPANTS[0]`, `[5]`, `[7]`, `[9]`.
    pub const fn default_participant(self) -> usize {
        match self {
            Region::Moderate => 0,
            Region::Colony01 => 5,
            Region::Arctic => 7,
            Region::Africa => 9,
        }
    }

    /// Participant indices whose workforce belongs to this region (from the
    /// `Switch` in `UPDATEPARTICIPANT`, 48293-48302).
    pub const fn participant_indices(self) -> &'static [usize] {
        match self {
            Region::Moderate => &[0, 1, 2, 3, 4, 11],
            Region::Colony01 => &[5, 6],
            Region::Arctic => &[7, 8],
            Region::Africa => &[9, 10],
        }
    }

    /// `$ARRWF_<REGION>` workforce GUID lists (source 38948-38951).
    pub const fn workforce(self) -> &'static [u32] {
        match self {
            Region::Moderate => &[
                1_010_052, 1_010_115, 1_010_116, 1_010_117, 1_010_128, 124_478,
            ],
            Region::Colony01 => &[1_010_366, 1_010_367],
            Region::Arctic => &[112_653, 112_654],
            Region::Africa => &[114_340, 114_341],
        }
    }
}

/// One participant row from the AutoIt globals at source 39253-39258.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Participant {
    /// `$ARRPARTICIPANTS` / `$ARRPARTICIPANTSGIF` value.
    pub name: &'static str,
    /// `$ARRPARTICIPANTSFRIENDLY` English label.
    pub friendly_en: &'static str,
    /// `$ARRPARTICIPANTSFRIENDLY_GER` German label.
    pub friendly_de: &'static str,
    /// `$ARRPARTICIPANTSWORKFORCE` GUID.
    pub workforce: u32,
    /// `$ARRPARTICIPANTSRESIDENTS` GUID.
    pub resident: u32,
    /// Region group from `UPDATEPARTICIPANT`.
    pub region: Region,
}

/// The 12 participants (source 39253-39258) in participant-index order.
pub const PARTICIPANTS: [Participant; 12] = [
    Participant {
        name: "Resident_tier01_atWork",
        friendly_en: "Farmer",
        friendly_de: "Bauer",
        workforce: 1_010_052,
        resident: 15_000_000,
        region: Region::Moderate,
    },
    Participant {
        name: "Resident_tier02_atWork",
        friendly_en: "Worker",
        friendly_de: "Arbeiter",
        workforce: 1_010_115,
        resident: 15_000_001,
        region: Region::Moderate,
    },
    Participant {
        name: "Resident_tier03_atWork",
        friendly_en: "Artisan",
        friendly_de: "Handwerker",
        workforce: 1_010_116,
        resident: 15_000_002,
        region: Region::Moderate,
    },
    Participant {
        name: "Resident_tier04_atWork",
        friendly_en: "Engineer",
        friendly_de: "Ingenieur",
        workforce: 1_010_117,
        resident: 15_000_003,
        region: Region::Moderate,
    },
    Participant {
        name: "Resident_tier05_atWork",
        friendly_en: "Investor",
        friendly_de: "Investor",
        workforce: 1_010_128,
        resident: 15_000_004,
        region: Region::Moderate,
    },
    Participant {
        name: "SA_Resident_tier01_atWork",
        friendly_en: "Journalero",
        friendly_de: "Journalero",
        workforce: 1_010_366,
        resident: 15_000_005,
        region: Region::Colony01,
    },
    Participant {
        name: "SA_Resident_tier02_atWork",
        friendly_en: "Obrero",
        friendly_de: "Obrero",
        workforce: 1_010_367,
        resident: 15_000_006,
        region: Region::Colony01,
    },
    Participant {
        name: "Arctic_Resident_tier01_atWork",
        friendly_en: "Explorer",
        friendly_de: "Entdecker",
        workforce: 112_653,
        resident: 112_642,
        region: Region::Arctic,
    },
    Participant {
        name: "Arctic_Resident_tier02_atWork",
        friendly_en: "Technician",
        friendly_de: "Techniker",
        workforce: 112_654,
        resident: 112_643,
        region: Region::Arctic,
    },
    Participant {
        name: "Africa_Resident_tier01",
        friendly_en: "Shepherd",
        friendly_de: "Hirte",
        workforce: 114_340,
        resident: 114_329,
        region: Region::Africa,
    },
    Participant {
        name: "Africa_Resident_tier02",
        friendly_en: "Elder",
        friendly_de: "Älteste",
        workforce: 114_341,
        resident: 114_330,
        region: Region::Africa,
    },
    Participant {
        name: "Africa_Resident_tier03",
        friendly_en: "Scholar",
        friendly_de: "Gelehrte",
        workforce: 124_478,
        resident: 118_745,
        region: Region::Moderate,
    },
];

/// All workforce GUIDs from the participant table (`$ARRPARTICIPANTSWORKFORCE`).
pub fn default_workforce_catalog() -> Vec<u32> {
    PARTICIPANTS
        .iter()
        .map(|participant| participant.workforce)
        .collect()
}

/// All resident GUIDs from the participant table (`$ARRPARTICIPANTSRESIDENTS`).
pub fn default_resident_catalog() -> Vec<u32> {
    PARTICIPANTS
        .iter()
        .map(|participant| participant.resident)
        .collect()
}

/// Result of `CONVERTGUID` (57732-57764).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConvertedGuid {
    /// The GUID to store in the maintenance field (`""` clears the field).
    pub guid: String,
    /// `true` when the input was a workforce GUID outside the asset's region
    /// and was replaced by the region's default participant workforce.
    pub converted: bool,
    /// Participant index the original selects with
    /// `_GUICtrlComboBox_SetCurSel` when it converts (`Some` only then).
    pub selected_participant: Option<usize>,
}

/// `CONVERTGUID($GUID, $REGION, $ARRWORKFORCE)` (57732-57764).
///
/// * Only workforce GUIDs (`workforce_catalog`, the `_lWorkforce` list) are
///   inspected.
/// * A multi-region asset (`$REGION` contains `;`) clears the field (`""`).
/// * For `Moderate`, `Colony01`, `Arctic`, `Africa`, a workforce GUID that is
///   not in that region's `$ARRWF_*` list is replaced by the region's default
///   participant's workforce and the participant index is returned.
/// * Everything else is returned unchanged.
pub fn convert_guid(guid: &str, region: &str, workforce_catalog: &[u32]) -> ConvertedGuid {
    let trimmed = guid.trim();
    let Ok(value) = trimmed.parse::<u32>() else {
        return unchanged(guid);
    };
    if !workforce_catalog.contains(&value) {
        return unchanged(guid);
    }
    if region.contains(';') {
        return ConvertedGuid {
            guid: String::new(),
            converted: false,
            selected_participant: None,
        };
    }
    let Some(region) = Region::parse(region) else {
        return unchanged(guid);
    };
    if region.workforce().contains(&value) {
        return unchanged(guid);
    }
    let selected = region.default_participant();
    ConvertedGuid {
        guid: region.workforce()[0].to_string(),
        converted: true,
        selected_participant: Some(selected),
    }
}

fn unchanged(guid: &str) -> ConvertedGuid {
    ConvertedGuid {
        guid: guid.to_owned(),
        converted: false,
        selected_participant: None,
    }
}

/// Read the GUIDs of an `EditorFiles\<list>` folder the way `FOLDERTOARRAY`
/// (source 658? -> 47472 `_ASSETLISTTOARRAY`) does: read `xml.list` when
/// present, otherwise list `*.xml`, and take the leading integer of each
/// entry (`String(Int($ARR[$T]))`).
///
/// Used for the real `EditorFiles\_lWorkforce\xml.list`, whose lines look like
/// `1010052 [Bauern-Arbeitskaft].xml`.
pub fn read_xml_list_guids(folder: &Path) -> Result<Vec<u32>, GuidManagerError> {
    let mut entries: Vec<String> = Vec::new();
    let list_path = find_ci(folder, "xml.list");
    if let Some(list_path) = list_path {
        let bytes = fs::read(&list_path).map_err(|source| GuidManagerError::Io {
            path: list_path.clone(),
            source,
        })?;
        let text = String::from_utf8_lossy(&bytes);
        for line in text.lines() {
            let line = line.trim();
            if !line.is_empty() {
                entries.push(line.to_owned());
            }
        }
    } else {
        let mut files: Vec<PathBuf> = fs::read_dir(folder)
            .map_err(|source| GuidManagerError::Io {
                path: folder.to_path_buf(),
                source,
            })?
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.is_file())
            .collect();
        files.sort();
        for path in files {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned());
            if let Some(name) = name
                && name.to_ascii_lowercase().ends_with(".xml")
            {
                entries.push(name);
            }
        }
    }
    let mut guids = Vec::new();
    for entry in entries {
        if let Some(value) = leading_decimal(&entry)
            && !guids.contains(&value)
        {
            guids.push(value);
        }
    }
    Ok(guids)
}

fn leading_decimal(raw: &str) -> Option<u32> {
    let digits: String = raw
        .trim_start()
        .chars()
        .take_while(|ch| ch.is_ascii_digit())
        .collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse::<u32>().ok()
    }
}

fn find_ci(folder: &Path, name: &str) -> Option<PathBuf> {
    let wanted = name.to_ascii_lowercase();
    let direct = folder.join(name);
    if direct.is_file() {
        return Some(direct);
    }
    let entries = fs::read_dir(folder).ok()?;
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if path.is_file() && entry.file_name().to_string_lossy().to_ascii_lowercase() == wanted {
            return Some(path);
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Used-GUID cache
// ---------------------------------------------------------------------------

/// `guids.cache`: one decimal GUID per line, written by `CreateCache.exe`
/// (`File.WriteAllLines("..\Temp\guids.cache", guidsCache)`) and read by
/// `GETUSEDGUIDSFROMCACHE` (57416-57428).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GuidCache {
    guids: BTreeSet<u32>,
}

impl GuidCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.guids.len()
    }

    pub fn is_empty(&self) -> bool {
        self.guids.is_empty()
    }

    pub fn contains(&self, guid: u32) -> bool {
        self.guids.contains(&guid)
    }

    pub fn iter(&self) -> impl Iterator<Item = u32> + '_ {
        self.guids.iter().copied()
    }

    /// Insert a GUID; returns `true` when it was new. IDs outside the positive
    /// 32-bit range are ignored.
    pub fn insert(&mut self, guid: u32) -> bool {
        guid != 0 && self.guids.insert(guid)
    }

    /// Parse cache text. Invalid and blank lines are skipped and counted.
    pub fn parse(text: &str) -> (Self, usize) {
        let mut cache = Self::new();
        let mut skipped = 0usize;
        for line in text.lines() {
            let line = line.trim().trim_start_matches('\u{feff}');
            if line.is_empty() {
                continue;
            }
            match parse_decimal(line) {
                Some(value) if value != 0 => {
                    if !cache.insert(value) {
                        skipped += 1;
                    }
                }
                _ => skipped += 1,
            }
        }
        (cache, skipped)
    }

    /// Parse cache bytes as written by `CreateCache` (auto-detects UTF-8 BOM).
    pub fn from_text(text: &str) -> Self {
        Self::parse(text).0
    }

    /// Serialize sorted, one GUID per line, CRLF like `File.WriteAllLines`.
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        for guid in &self.guids {
            out.push_str(&guid.to_string());
            out.push_str("\r\n");
        }
        out
    }

    /// Load a cache file. `Ok(None)` when the file does not exist.
    pub fn load(path: &Path) -> Result<Option<(Self, usize)>, GuidManagerError> {
        if !path.is_file() {
            return Ok(None);
        }
        let bytes = fs::read(path).map_err(|source| GuidManagerError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let text = String::from_utf8_lossy(&bytes);
        Ok(Some(Self::parse(&text)))
    }

    /// Write the cache atomically (LF or CRLF is normalised to CRLF).
    pub fn save(&self, path: &Path) -> Result<(), GuidManagerError> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|source| GuidManagerError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        atomic_write(path, self.to_text().as_bytes()).map_err(|source| GuidManagerError::Io {
            path: path.to_path_buf(),
            source,
        })
    }

    /// Build a fresh registry seeded with every cached GUID.
    pub fn to_registry(&self) -> GuidRegistry {
        let mut registry = GuidRegistry::with_legacy_reservations();
        for guid in &self.guids {
            registry.insert(Guid::new(*guid), "guids.cache");
        }
        registry
    }
}

/// Where the used-GUID list came from (`GETUSEDGUIDSFROMCACHE` fallback).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsedGuidsSource {
    /// `guids.cache` existed and contributed at least one GUID.
    Cache,
    /// No usable cache; the hard-coded reservations (and Docklands texts) were
    /// used, like `GETUSEDGUIDS`.
    Seeded,
}

/// Result of [`load_used_guids`].
#[derive(Debug, Clone)]
pub struct UsedGuidsReport {
    pub source: UsedGuidsSource,
    pub registry: GuidRegistry,
    /// Number of valid GUIDs loaded from `guids.cache`.
    pub cache_entries: usize,
    /// Number of hard-coded reservation GUIDs (`GETUSEDGUIDS`).
    pub reserved: usize,
    /// Number of GUIDs added from the Docklands text file.
    pub docklands_guids: usize,
    /// Invalid cache lines skipped.
    pub skipped_cache_lines: usize,
}

/// `GETUSEDGUIDSFROMCACHE` (57416-57428) + `GETUSEDGUIDS` (57429-57458) +
/// `ADDUSEDGUID`.
///
/// Unlike the original, the hard-coded reserved GUIDs and the Docklands text
/// GUIDs are always added, even when a cache exists (the original replaced the
/// whole list with the cache contents and could hand out reserved IDs after a
/// cache hit).
pub fn load_used_guids(
    cache_path: &Path,
    docklands_texts: Option<&Path>,
    base: u32,
) -> UsedGuidsReport {
    let mut registry = GuidRegistry::with_range(base, u32::MAX);
    let reserved = registry.reserve_legacy_builtin_guids();
    let docklands_guids = match docklands_texts {
        Some(path) => add_guids_from_texts_file(&mut registry, path, base).unwrap_or(0),
        None => 0,
    };
    let mut report = UsedGuidsReport {
        source: UsedGuidsSource::Seeded,
        registry,
        cache_entries: 0,
        reserved,
        docklands_guids,
        skipped_cache_lines: 0,
    };
    if let Ok(Some((cache, skipped))) = GuidCache::load(cache_path) {
        report.skipped_cache_lines = skipped;
        if !cache.is_empty() {
            for guid in cache.iter() {
                report.registry.insert(Guid::new(guid), "guids.cache");
            }
            report.cache_entries = cache.len();
            report.source = UsedGuidsSource::Cache;
        }
    }
    report
}

/// Add GUIDs from a localized texts file (`Docklands\data\config\gui\texts_*.xml`)
/// exactly like the tail of `GETUSEDGUIDS` (57449-57458): every
/// `//Text/GUID` value at or above `min`.
pub fn add_guids_from_texts_file(
    registry: &mut GuidRegistry,
    path: &Path,
    min: u32,
) -> Result<usize, GuidManagerError> {
    let doc = parse_document(path)?;
    let mut added = 0usize;
    let guids = text_guids(&doc);
    for value in guids {
        if value >= min && registry.insert(Guid::new(value), path.display().to_string()) {
            added += 1;
        }
    }
    Ok(added)
}

fn text_guids(doc: &Document) -> Vec<u32> {
    let mut out = Vec::new();
    let root = doc.root();
    for node in doc.descendants_named(root, "GUID") {
        let parent_name = doc
            .parent(node)
            .and_then(|parent| doc.name(parent))
            .unwrap_or("");
        if parent_name != "Text" {
            continue;
        }
        if let Some(text) = doc.text_content(node)
            && let Some(value) = parse_decimal(text.trim())
        {
            out.push(value);
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Duplicate-GUID scan and repair
// ---------------------------------------------------------------------------

/// Which `Standard` field a GUID value came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GuidField {
    /// `//Standard/GUID`.
    StandardGuid,
    /// `//Standard/InfoDescription`.
    InfoDescription,
}

impl GuidField {
    pub const fn element_name(self) -> &'static str {
        match self {
            GuidField::StandardGuid => "GUID",
            GuidField::InfoDescription => "InfoDescription",
        }
    }
}

/// One duplicate GUID occurrence (`SCANDOUBLEGUIDS` record).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateGuid {
    /// The duplicated GUID value.
    pub guid: u32,
    /// Mod folder containing the duplicate occurrence.
    pub mod_name: String,
    /// Mod folder that contained the first occurrence.
    pub first_mod: String,
    /// Field of the duplicate occurrence.
    pub field: GuidField,
    /// Field of the first occurrence.
    pub first_field: GuidField,
    /// `true` when both occurrences are in the same mod folder.
    pub same_mod: bool,
}

/// Result of [`scan_double_guids`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DoubleGuidScan {
    /// Mod folders whose `assets.xml` was parsed.
    pub mods_scanned: usize,
    pub duplicate_guids: Vec<DuplicateGuid>,
    /// Separator folders skipped because of [`is_sep_mod`].
    pub skipped_sep_mods: Vec<String>,
    pub warnings: Vec<String>,
}

/// `ISSEPMOD($MODFOLDER)` (63590-63615): recognizes the special output folders
/// (`_yard_*`, `0fert_*`, `trade_*`, `lst_*`, `pub_*`, `dock_*`, `res_*`,
/// `0pop_*`, `field_*`, ignoring leading underscores) that are not mods.
pub fn is_sep_mod(folder_name: &str) -> Option<&'static str> {
    let stripped = folder_name.trim_start_matches('_');
    if stripped.starts_with("yard_") {
        Some("Ship yard")
    } else if stripped.starts_with("0fert_") {
        Some("Fertility")
    } else if stripped.starts_with("trade_") {
        Some("Trade route")
    } else if stripped.starts_with("lst_") {
        Some("Effect list")
    } else if stripped.starts_with("pub_") {
        Some("Global")
    } else if stripped.starts_with("dock_") {
        Some("Docklands, Trade")
    } else if stripped.starts_with("res_") {
        Some("Research")
    } else if stripped.starts_with("0pop_") {
        Some("Population")
    } else if stripped.starts_with("field_") {
        Some("Farm Field")
    } else {
        None
    }
}

/// Resolve a mod folder under `root` the way `RELEASEUNUSEDGUIDS` intends
/// (47957-47989): either `root/<name>` or, when `$G_MODTOOL_FIRST = 1`,
/// `root/_<name>`. Both spellings are probed so a list that already includes
/// the `_` prefix no longer becomes `__name`.
pub fn resolve_mod_folder(root: &Path, name: &str, prefix: &str) -> Option<PathBuf> {
    let direct = root.join(name);
    if direct.is_dir() {
        return Some(direct);
    }
    if !prefix.is_empty() && !name.starts_with(prefix) {
        let prefixed = root.join(format!("{prefix}{name}"));
        if prefixed.is_dir() {
            return Some(prefixed);
        }
    }
    None
}

/// `SCANDOUBLEGUIDS($FOLDER)` (68018-68053): find GUIDs (in
/// `$G_GUID_MIN..=$G_GUID_MAX`) that appear more than once across the mods in
/// `folder`, looking at `//Standard/GUID` and `//Standard/InfoDescription`.
pub fn scan_double_guids(folder: &Path) -> DoubleGuidScan {
    let mut scan = DoubleGuidScan::default();
    let mods = match list_mod_folders(folder) {
        Ok(mods) => mods,
        Err(message) => {
            scan.warnings.push(message);
            return scan;
        }
    };
    let mut first: BTreeMap<u32, (String, GuidField)> = BTreeMap::new();
    for (name, _root, assets) in mods {
        if let Some(kind) = is_sep_mod(&name) {
            scan.skipped_sep_mods.push(format!("{name} ({kind})"));
            continue;
        }
        if !assets.is_file() {
            continue;
        }
        let doc = match parse_document(&assets) {
            Ok(doc) => doc,
            Err(error) => {
                scan.warnings.push(error.to_string());
                continue;
            }
        };
        if !doc.is_well_formed() {
            scan.warnings.push(format!(
                "{}: XML is not well-formed; skipped",
                assets.display()
            ));
            continue;
        }
        scan.mods_scanned += 1;
        for (guid, field, _node) in standard_occurrences(&doc) {
            if let Some((first_mod, first_field)) = first.get(&guid) {
                scan.duplicate_guids.push(DuplicateGuid {
                    guid,
                    mod_name: name.clone(),
                    first_mod: first_mod.clone(),
                    field,
                    first_field: *first_field,
                    same_mod: first_mod == &name,
                });
            } else {
                first.insert(guid, (name.clone(), field));
            }
        }
    }
    scan
}

/// What [`fix_double_guids`] changed for one GUID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FixScope {
    /// Cross-mod duplicate: the later mod's references to the old GUID were
    /// all replaced by the new GUID (assets XML and localized texts).
    WholeMod,
    /// Same-mod duplicate: only this later occurrence was renumbered; the
    /// first occurrence keeps the GUID.
    LaterOccurrence,
}

/// One GUID rewrite performed by [`fix_double_guids`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuidAssignment {
    pub old_guid: u32,
    pub new_guid: u32,
    pub mod_name: String,
    pub fields: Vec<GuidField>,
    pub scope: FixScope,
    /// Number of XML text/attribute values replaced by this assignment.
    pub references: usize,
    /// Number of duplicate occurrences covered by this assignment.
    pub occurrences: usize,
}

/// Result of [`fix_double_guids`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FixReport {
    pub assignments: Vec<GuidAssignment>,
    /// Mod folders whose `assets.xml` was rewritten.
    pub rewritten_assets: Vec<String>,
    /// Localized text files rewritten (paths relative to the mod folder).
    pub rewritten_texts: Vec<String>,
    pub warnings: Vec<String>,
    pub scan: DoubleGuidScan,
}

/// `FIXDOUBLEGUIDS($FOLDER)` (67993-68017) with the defects listed in the
/// module docs fixed.
///
/// New GUIDs are allocated from `registry` (which is updated). `folder` holds
/// one sub-folder per mod, each with `data/config/export/main/asset/assets.xml`
/// and optionally `data/config/gui/texts_*.xml`.
pub fn fix_double_guids(
    folder: &Path,
    registry: &mut GuidRegistry,
) -> Result<FixReport, GuidManagerError> {
    let scan = scan_double_guids(folder);
    let mut report = FixReport {
        scan: scan.clone(),
        warnings: scan.warnings.clone(),
        ..FixReport::default()
    };
    let mods = list_mod_folders(folder).map_err(|_| GuidManagerError::Io {
        path: folder.to_path_buf(),
        source: io::Error::new(io::ErrorKind::NotFound, "mod folder is not readable"),
    })?;

    struct ModDoc {
        name: String,
        root: PathBuf,
        assets_path: PathBuf,
        doc: Document,
        occurrences: Vec<(u32, GuidField, NodeId)>,
    }

    let mut docs: Vec<ModDoc> = Vec::new();
    for (name, root, assets_path) in &mods {
        if is_sep_mod(name).is_some() {
            continue;
        }
        if !assets_path.is_file() {
            continue;
        }
        let doc = match parse_document(assets_path) {
            Ok(doc) => doc,
            Err(error) => {
                report.warnings.push(error.to_string());
                continue;
            }
        };
        if !doc.is_well_formed() {
            report.warnings.push(format!(
                "{}: XML is not well-formed; left unchanged",
                assets_path.display()
            ));
            continue;
        }
        let occurrences = standard_occurrences(&doc);
        docs.push(ModDoc {
            name: name.clone(),
            root: root.clone(),
            assets_path: assets_path.clone(),
            doc,
            occurrences,
        });
    }

    // First occurrence per GUID in sorted-mod / document order.
    let mut first: BTreeMap<u32, (String, GuidField)> = BTreeMap::new();
    for doc in &docs {
        for (guid, field, _node) in &doc.occurrences {
            first
                .entry(*guid)
                .or_insert_with(|| (doc.name.clone(), *field));
        }
    }

    let mut changed_assets = vec![false; docs.len()];
    let mut whole_renames: Vec<Vec<(u32, u32)>> = vec![Vec::new(); docs.len()];

    for index in 0..docs.len() {
        let mod_name = docs[index].name.clone();
        let occurrences = docs[index].occurrences.clone();
        let mut by_guid: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
        for (position, (guid, _field, _node)) in occurrences.iter().enumerate() {
            by_guid.entry(*guid).or_default().push(position);
        }
        for (guid, indices) in by_guid {
            let Some((first_mod, _first_field)) = first.get(&guid) else {
                continue;
            };
            let first_mod = first_mod.clone();
            if first_mod != mod_name {
                let new_guid = registry
                    .allocate_for(format!("fix-double-guid:{mod_name}:{guid}"))
                    .map_err(GuidManagerError::Guid)?
                    .value();
                let references = replace_guid_references(
                    &mut docs[index].doc,
                    &guid.to_string(),
                    &new_guid.to_string(),
                );
                let fields: Vec<GuidField> = indices
                    .iter()
                    .map(|&position| occurrences[position].1)
                    .collect();
                report.assignments.push(GuidAssignment {
                    old_guid: guid,
                    new_guid,
                    mod_name: mod_name.clone(),
                    fields,
                    scope: FixScope::WholeMod,
                    references,
                    occurrences: indices.len(),
                });
                whole_renames[index].push((guid, new_guid));
                changed_assets[index] = true;
            } else if indices.len() > 1 {
                // Keep the first occurrence in this mod; renumber later ones.
                for &position in indices.iter().skip(1) {
                    let (old, field, node) = occurrences[position];
                    let new_guid = registry
                        .allocate_for(format!("fix-double-guid:{mod_name}:{old}:later"))
                        .map_err(GuidManagerError::Guid)?
                        .value();
                    docs[index]
                        .doc
                        .set_text_content(node, &new_guid.to_string())
                        .map_err(|source| GuidManagerError::Xml {
                            path: docs[index].assets_path.clone(),
                            source,
                        })?;
                    report.assignments.push(GuidAssignment {
                        old_guid: old,
                        new_guid,
                        mod_name: mod_name.clone(),
                        fields: vec![field],
                        scope: FixScope::LaterOccurrence,
                        references: 1,
                        occurrences: 1,
                    });
                    changed_assets[index] = true;
                }
            }
        }
    }

    for index in 0..docs.len() {
        if !changed_assets[index] {
            continue;
        }
        let bytes = docs[index].doc.to_bytes();
        atomic_write(&docs[index].assets_path, &bytes).map_err(|source| GuidManagerError::Io {
            path: docs[index].assets_path.clone(),
            source,
        })?;
        report.rewritten_assets.push(docs[index].name.clone());
        // Update localized texts for cross-mod renames.
        let renames = whole_renames[index].clone();
        if renames.is_empty() {
            continue;
        }
        let gui_dir = docs[index].root.join(GUI_TEXTS_RELATIVE);
        for texts_path in gui_texts_files(&gui_dir) {
            let mut doc = match parse_document(&texts_path) {
                Ok(doc) => doc,
                Err(error) => {
                    report.warnings.push(error.to_string());
                    continue;
                }
            };
            if !doc.is_well_formed() {
                report.warnings.push(format!(
                    "{}: XML is not well-formed; left unchanged",
                    texts_path.display()
                ));
                continue;
            }
            let mut changed = 0usize;
            for &(old, new) in &renames {
                changed += replace_guid_references(&mut doc, &old.to_string(), &new.to_string());
            }
            if changed > 0 {
                atomic_write(&texts_path, &doc.to_bytes()).map_err(|source| {
                    GuidManagerError::Io {
                        path: texts_path.clone(),
                        source,
                    }
                })?;
                let relative = texts_path
                    .strip_prefix(&docs[index].root)
                    .map(|path| path.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_else(|_| texts_path.display().to_string());
                if !report
                    .rewritten_texts
                    .contains(&format!("{}/{}", docs[index].name, relative))
                {
                    report
                        .rewritten_texts
                        .push(format!("{}/{}", docs[index].name, relative));
                }
            }
        }
    }

    Ok(report)
}

/// Replace exact GUID references in a DOM document: text/CDATA nodes whose
/// trimmed content equals `old`, and attribute values whose trimmed value
/// equals `old`, are set to `new`. Comments and unrelated text are untouched.
///
/// This is the XML-aware replacement for `REPLACESTRINGINFILE` (67976-67992).
/// Returns the number of replaced text/attribute values.
pub fn replace_guid_references(doc: &mut Document, old: &str, new: &str) -> usize {
    let root = doc.root();
    let nodes: Vec<NodeId> = doc.descendants(root).collect();
    let mut replaced = 0usize;
    for node in nodes {
        match doc.node_kind(node) {
            Some(modtool_core::asset_xml::NodeKind::Text)
            | Some(modtool_core::asset_xml::NodeKind::CData) => {
                let matches = doc
                    .text_content(node)
                    .map(|text| text.trim() == old)
                    .unwrap_or(false);
                if matches && doc.set_text_content(node, new).is_ok() {
                    replaced += 1;
                }
            }
            Some(modtool_core::asset_xml::NodeKind::Element) => {
                let attributes: Vec<String> = doc
                    .attrs(node)
                    .iter()
                    .map(|attribute| attribute.name().to_owned())
                    .collect();
                for name in attributes {
                    let matches = doc
                        .attr(node, &name)
                        .map(|value| value.trim() == old)
                        .unwrap_or(false);
                    if matches && doc.set_attr(node, &name, new).is_ok() {
                        replaced += 1;
                    }
                }
            }
            _ => {}
        }
    }
    replaced
}

/// `GUIDCHECK($CHECKARR)` (56219-56237, dead in 5.5): scan each mod folder in
/// `target_root` for `//Values/Standard/GUID` values contained in `check` and
/// report the matching mods.
pub fn guid_check(target_root: &Path, check: &[u32]) -> GuidCheckReport {
    let mut report = GuidCheckReport::default();
    let wanted: BTreeSet<u32> = check.iter().copied().collect();
    let mods = match list_mod_folders(target_root) {
        Ok(mods) => mods,
        Err(message) => {
            report.warnings.push(message);
            return report;
        }
    };
    for (name, _root, assets) in mods {
        if !assets.is_file() {
            continue;
        }
        let doc = match parse_document(&assets) {
            Ok(doc) => doc,
            Err(error) => {
                report.warnings.push(error.to_string());
                continue;
            }
        };
        if !doc.is_well_formed() {
            report.warnings.push(format!(
                "{}: XML is not well-formed; skipped",
                assets.display()
            ));
            continue;
        }
        report.scanned += 1;
        let mut seen: BTreeSet<u32> = BTreeSet::new();
        for guid in values_standard_guids(&doc) {
            if wanted.contains(&guid) && seen.insert(guid) {
                report.matches.push(GuidCheckMatch {
                    guid,
                    mod_name: name.clone(),
                });
            }
        }
    }
    report
}

/// One `GUIDCHECK` match.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuidCheckMatch {
    pub guid: u32,
    pub mod_name: String,
}

/// Result of [`guid_check`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GuidCheckReport {
    pub matches: Vec<GuidCheckMatch>,
    pub scanned: usize,
    pub warnings: Vec<String>,
}

// ---------------------------------------------------------------------------
// Release unused GUIDs
// ---------------------------------------------------------------------------

/// Folders scanned by `RELEASEUNUSEDGUIDS` (47948-47996).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReleaseRoots {
    /// `$APPSOURCE & "_tAll"` (`EditorFiles\_tAll`): files matching
    /// `*_MOD].xml`.
    pub modtool_xml_dir: Option<PathBuf>,
    /// `$GGANNOPATH & "\mods"`: one folder per mod.
    pub game_mods_dir: Option<PathBuf>,
    /// `$GGTARGET` (`new_mods`): one folder per mod.
    pub target_mods_dir: Option<PathBuf>,
    /// `SORTER()` prefix for target mod folders (`"_"` when
    /// `$G_MODTOOL_FIRST = 1`).
    pub target_prefix: Option<String>,
    /// Locale file inside the Docklands editor output
    /// (`$APPTEMP\Docklands\data\config\gui\texts_*.xml`).
    pub docklands_texts: Option<PathBuf>,
}

/// Result of [`release_unused_guids`].
#[derive(Debug, Clone)]
pub struct ReleaseReport {
    /// Mod-range GUIDs that were in `previous` and are no longer found.
    pub released: Vec<u32>,
    /// Mod-range GUIDs newly discovered by the rescan.
    pub added: Vec<u32>,
    /// Files parsed during the rescan.
    pub scanned_files: usize,
    pub warnings: Vec<String>,
    /// The rebuilt registry (reserved GUIDs and non-mod GUIDs preserved).
    pub registry: GuidRegistry,
}

/// `RELEASEUNUSEDGUIDS($VERBOSE = 1)` (47948-47996): rebuild the used-GUID list
/// from the mod files and return the GUIDs that are no longer used.
///
/// Sources, matching the original order:
/// 1. `EditorFiles\_tAll\*_MOD].xml` (skipping names starting with `.`/`-`),
/// 2. `<game>\mods\<mod>\data\config\export\main\asset\assets.xml`,
/// 3. `<target>\<mod>\data\config\export\main\asset\assets.xml`
///    (`<mod>` may carry the `_` prefix from [`ReleaseRoots::target_prefix`]).
///
/// Each file contributes `//Standard/GUID`, `//Standard/InfoDescription`,
/// `//Skin/SkinName` and `//Skin/SkinDescription` values at or above the
/// registry base (`RELEASEUNUSEDGUIDS_XMLGET`). Hard-coded reservations and
/// Docklands text GUIDs are preserved (defect fix).
pub fn release_unused_guids(previous: &GuidRegistry, roots: &ReleaseRoots) -> ReleaseReport {
    let base = previous.base();
    let mut registry = GuidRegistry::with_range(base, previous.max());
    registry.reserve_legacy_builtin_guids();
    // Keep known non-mod GUIDs (full collision information from catalog scans).
    for guid in previous.guids() {
        if guid.value() < base {
            registry.insert(guid, "previous");
        }
    }
    let mut report = ReleaseReport {
        released: Vec::new(),
        added: Vec::new(),
        scanned_files: 0,
        warnings: Vec::new(),
        registry,
    };

    // 1. EditorFiles\_tAll\*_MOD].xml
    if let Some(dir) = &roots.modtool_xml_dir {
        match fs::read_dir(dir) {
            Ok(entries) => {
                let mut files: Vec<PathBuf> = entries
                    .filter_map(Result::ok)
                    .map(|entry| entry.path())
                    .filter(|path| path.is_file())
                    .collect();
                files.sort();
                for path in files {
                    let name = path
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    if name.starts_with('.') || name.starts_with('-') {
                        continue;
                    }
                    if !name.to_ascii_lowercase().ends_with("_mod].xml") {
                        continue;
                    }
                    report.scanned_files += 1;
                    match parse_document(&path) {
                        Ok(doc) if doc.is_well_formed() => {
                            collect_release_guids(&doc, &mut report.registry, base, &path)
                        }
                        Ok(_) => report.warnings.push(format!(
                            "{}: XML is not well-formed; skipped",
                            path.display()
                        )),
                        Err(error) => report.warnings.push(error.to_string()),
                    }
                }
            }
            Err(error) => report.warnings.push(format!("{}: {error}", dir.display())),
        }
    }

    // 2. <game>\mods\<mod>\...
    if let Some(dir) = &roots.game_mods_dir {
        match list_mod_folders(dir) {
            Ok(mods) => {
                for (_name, _root, assets) in mods {
                    if !assets.is_file() {
                        continue;
                    }
                    report.scanned_files += 1;
                    match parse_document(&assets) {
                        Ok(doc) if doc.is_well_formed() => {
                            collect_release_guids(&doc, &mut report.registry, base, &assets)
                        }
                        Ok(_) => report.warnings.push(format!(
                            "{}: XML is not well-formed; skipped",
                            assets.display()
                        )),
                        Err(error) => report.warnings.push(error.to_string()),
                    }
                }
            }
            Err(message) => report.warnings.push(message),
        }
    }

    // 3. <target>\<SORTER()><mod>\...
    if let Some(dir) = &roots.target_mods_dir {
        match fs::read_dir(dir) {
            Ok(entries) => {
                let mut children: Vec<(String, PathBuf)> = entries
                    .filter_map(Result::ok)
                    .filter(|entry| entry.path().is_dir())
                    .map(|entry| {
                        (
                            entry.file_name().to_string_lossy().into_owned(),
                            entry.path(),
                        )
                    })
                    .collect();
                children.sort_by_key(|child| child.0.to_ascii_lowercase());
                let prefix = roots.target_prefix.as_deref().unwrap_or("");
                for (name, child) in children {
                    if name.starts_with('.') || name.starts_with('-') {
                        continue;
                    }
                    let root = resolve_mod_folder(dir, &name, prefix).unwrap_or(child);
                    let assets = root.join(ASSETS_XML_RELATIVE);
                    if !assets.is_file() {
                        continue;
                    }
                    report.scanned_files += 1;
                    match parse_document(&assets) {
                        Ok(doc) if doc.is_well_formed() => {
                            collect_release_guids(&doc, &mut report.registry, base, &assets)
                        }
                        Ok(_) => report.warnings.push(format!(
                            "{}: XML is not well-formed; skipped",
                            assets.display()
                        )),
                        Err(error) => report.warnings.push(error.to_string()),
                    }
                }
            }
            Err(error) => report.warnings.push(format!("{}: {error}", dir.display())),
        }
    }

    if let Some(path) = &roots.docklands_texts {
        match add_guids_from_texts_file(&mut report.registry, path, base) {
            Ok(_) => {}
            Err(error) => report.warnings.push(error.to_string()),
        }
    }

    let contains = |guid: u32| report.registry.contains(Guid::new(guid));
    report.released = previous
        .guids()
        .map(|guid| guid.value())
        .filter(|value| *value >= base && !contains(*value))
        .collect();
    report.added = report
        .registry
        .guids()
        .map(|guid| guid.value())
        .filter(|value| *value >= base && !previous.contains(Guid::new(*value)))
        .collect();
    report
}

fn collect_release_guids(doc: &Document, registry: &mut GuidRegistry, base: u32, source: &Path) {
    let label = source.display().to_string();
    for value in release_guids(doc) {
        if value >= base {
            registry.insert(Guid::new(value), label.clone());
        }
    }
}

// ---------------------------------------------------------------------------
// XML helpers
// ---------------------------------------------------------------------------

fn parse_document(path: &Path) -> Result<Document, GuidManagerError> {
    let bytes = fs::read(path).map_err(|source| GuidManagerError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    Document::parse_bytes(&bytes).map_err(|source| GuidManagerError::Xml {
        path: path.to_path_buf(),
        source,
    })
}

/// `//Standard/GUID` and `//Standard/InfoDescription` under any `Standard`
/// element, in document order.
fn standard_occurrences(doc: &Document) -> Vec<(u32, GuidField, NodeId)> {
    let mut out = Vec::new();
    let root = doc.root();
    for standard in doc.descendants_named(root, "Standard") {
        for child in doc.child_elements(standard) {
            let Some(name) = doc.name(child) else {
                continue;
            };
            let field = match name {
                "GUID" => GuidField::StandardGuid,
                "InfoDescription" => GuidField::InfoDescription,
                _ => continue,
            };
            let Some(text) = doc.text_content(child) else {
                continue;
            };
            let Some(value) = parse_decimal(text.trim()) else {
                continue;
            };
            if (GUID_MIN..=GUID_MAX).contains(&value) {
                out.push((value, field, child));
            }
        }
    }
    out
}

/// `//Values/Standard/GUID` (`GUIDCHECK`).
fn values_standard_guids(doc: &Document) -> Vec<u32> {
    let mut out = Vec::new();
    let root = doc.root();
    for values in doc.descendants_named(root, "Values") {
        for standard in doc.child_elements(values) {
            if doc.name(standard) != Some("Standard") {
                continue;
            }
            for child in doc.child_elements(standard) {
                if doc.name(child) != Some("GUID") {
                    continue;
                }
                if let Some(text) = doc.text_content(child)
                    && let Some(value) = parse_decimal(text.trim())
                {
                    out.push(value);
                }
            }
        }
    }
    out
}

/// `RELEASEUNUSEDGUIDS_XMLGET` (47921-47947): `//Standard/GUID`,
/// `//Standard/InfoDescription`, `//Skin/SkinName`, `//Skin/SkinDescription`.
fn release_guids(doc: &Document) -> Vec<u32> {
    let mut out = Vec::new();
    let root = doc.root();
    for parent_name in ["Standard", "Skin"] {
        for parent in doc.descendants_named(root, parent_name) {
            for child in doc.child_elements(parent) {
                let Some(name) = doc.name(child) else {
                    continue;
                };
                let wanted = matches!(
                    (parent_name, name),
                    ("Standard", "GUID")
                        | ("Standard", "InfoDescription")
                        | ("Skin", "SkinName")
                        | ("Skin", "SkinDescription")
                );
                if !wanted {
                    continue;
                }
                if let Some(text) = doc.text_content(child)
                    && let Some(value) = parse_decimal(text.trim())
                {
                    out.push(value);
                }
            }
        }
    }
    out
}

/// Sorted mod folders under `folder`: `(name, root, assets.xml path)`.
fn list_mod_folders(folder: &Path) -> Result<Vec<(String, PathBuf, PathBuf)>, String> {
    let entries = fs::read_dir(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    let mut mods: Vec<(String, PathBuf)> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir())
        .map(|entry| {
            (
                entry.file_name().to_string_lossy().into_owned(),
                entry.path(),
            )
        })
        .collect();
    mods.sort_by_key(|module| module.0.to_ascii_lowercase());
    Ok(mods
        .into_iter()
        .map(|(name, root)| {
            let assets = root.join(ASSETS_XML_RELATIVE);
            (name, root, assets)
        })
        .collect())
}

/// Existing `texts_*.xml` files in `gui_dir` (hard-coded language list plus any
/// other matching file), sorted.
fn gui_texts_files(gui_dir: &Path) -> Vec<PathBuf> {
    if !gui_dir.is_dir() {
        return Vec::new();
    }
    let mut found: Vec<PathBuf> = Vec::new();
    for name in LANGUAGE_TEXT_FILES {
        let path = gui_dir.join(name);
        if path.is_file() {
            found.push(path);
        }
    }
    if let Ok(entries) = fs::read_dir(gui_dir) {
        let mut extra: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.is_file())
            .filter(|path| {
                let name = path
                    .file_name()
                    .map(|name| name.to_string_lossy().to_ascii_lowercase())
                    .unwrap_or_default();
                name.starts_with("texts_") && name.ends_with(".xml")
            })
            .collect();
        extra.sort();
        for path in extra {
            if !found.iter().any(|existing| existing == &path) {
                found.push(path);
            }
        }
    }
    found
}

fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_owned());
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
    fn valid_guid_canonicalises_and_clamps() {
        assert_eq!(valid_guid("1400000001"), "1400000001");
        assert_eq!(valid_guid(" 001400000001 "), "1400000001");
        assert_eq!(valid_guid("15000000"), "1400000000");
        assert_eq!(valid_guid("2147483647"), "1400000000");
        assert_eq!(valid_guid("2147483646"), "2147483646");
        assert_eq!(valid_guid("garbage"), "1400000000");
        assert_eq!(
            valid_guid_with_base("1399999999", 1_000_000_000),
            "1399999999"
        );
    }

    #[test]
    fn participant_tables_match_source_literals() {
        assert_eq!(PARTICIPANTS.len(), 12);
        assert_eq!(PARTICIPANTS[0].workforce, 1_010_052);
        assert_eq!(PARTICIPANTS[9].workforce, 114_340);
        assert_eq!(PARTICIPANTS[9].resident, 114_329);
        assert_eq!(PARTICIPANTS[11].workforce, 124_478);
        assert_eq!(default_workforce_catalog().len(), 12);
        assert_eq!(Region::Moderate.participant_indices(), &[0, 1, 2, 3, 4, 11]);
        assert_eq!(Region::Colony01.default_participant(), 5);
        assert_eq!(Region::Arctic.workforce(), &[112_653, 112_654]);
        assert_eq!(Region::Africa.workforce(), &[114_340, 114_341]);
    }

    #[test]
    fn sep_mod_prefixes_follow_issepmod() {
        assert_eq!(is_sep_mod("_yard_ships"), Some("Ship yard"));
        assert_eq!(is_sep_mod("__trade_route"), Some("Trade route"));
        assert_eq!(is_sep_mod("0fert_x"), Some("Fertility"));
        assert_eq!(is_sep_mod("_field_x"), Some("Farm Field"));
        assert_eq!(is_sep_mod("_my_mod"), None);
        assert_eq!(is_sep_mod("yard"), None);
    }
}
