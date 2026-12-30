//! AutoIt Research / GODLIKE editor backend, ported from the recovered 5.5
//! source (`_research/autoit/AssetEditor.decoded.au3`, SHA-256
//! `0D2723C6…EF22F716`).
//!
//! This module ports the **data, XML and controller logic** of the research
//! editor. Native Win32 widget creation, painting, message boxes and the
//! modal event loop are the GUI crate's job and are listed in
//! [GUI-only remainder](#gui-only-remainder).
//!
//! # What the original editor edits
//!
//! The Research Institute (`118940`) unlocks the *Godlike* research objects.
//! Before editing, the legacy tool copies the editor working set into
//! `Temp/Research`:
//!
//! * `EditorFiles/Godlike/*.xml` (or `GodlikeBonus/*.xml` when the bonus mod
//!   is enabled) — the twelve `Godlike` assets and the Research Center asset;
//! * `EditorFiles/ProgressBalancing/*.xml` — the `ProgressBalancing` assets
//!   referenced through `ResearchCostConfig` / `CraftingCostBalancing`;
//! * `EditorFiles/ResearchFeature/*.xml` — the `ResearchFeature` asset
//!   (`120244`), which carries the workforce amounts/times per quality;
//! * `EditorFiles/ResearchFeature/data/` — icons and texts copied into an
//!   exported research mod.
//!
//! `SAVERESEARCH` then rewrites:
//!
//! * `120244 [ResearchFeature].xml`: the four workforce fields of
//!   `ItemCraftingConfig/{Common,Uncommon,Rare,Epic,Legendary}`;
//! * each `Godlike` asset: `CraftingConfig/*` and
//!   `Godlike/CraftingCostBalancing`;
//! * the matching `ProgressBalancing` asset: `ProgressBalancing/AbsoluteLimit`;
//! * the Research Center asset `Maintenance/Maintenances` entry, which is
//!   replaced by one maintenance item for the crafting workforce product.
//!
//! # Function map (AutoIt 5.5 line ranges)
//!
//! | AutoIt function | Lines | Rust entry point |
//! |---|---|---|
//! | `LOADRESEARCH` | 69535–69547 | [`ResearchEditor::load_mod`], [`import_research_package`], [`list_research_packages`] |
//! | `RESTORERESEARCH` | 69928–69942 | [`restore_research`], [`ResearchEditor::restore`] |
//! | `_GETRESEARCHSOURCEFILE` | 69943–69949 | [`get_research_source_file`] (returns the directory; callers enumerate `*.xml`) |
//! | `REFRESHGODLIKES` | 69950–69988 | [`refresh_godlikes`] → [`GodlikeListRow`] |
//! | `CREATERESEARCHGUI` | 69989–70245 | [`ResearchEditor`] (`open`, `reload`, `select`, `save_selected`, `toggle_bonus_mods`, `set_research_population`, `set_crafting_population`, `restore`, `load_mod`, `close`, `save_research`, `research_export_name`) |
//! | `SAVERESEARCH` | 70246–70331 | [`save_research_data`], [`ResearchEditor::save_research`] |
//! | `UPDATERESEARCH` | 70332–70431 | [`update_research_state`], [`ResearchEditor::reload`] |
//! | `SAVEONERESEARCH` | 70432–70468 | [`save_one_research`], [`ResearchEditor::save_selected`] |
//! | `UPDATEONERESEARCH` | 70469–70508 | [`update_one_research`], [`ResearchEditor::select`] |
//! | `_XMLREPLACECHILDFILE` (dead in 5.5) | 70509–70520 | [`xml_replace_child_file`], [`xml_replace_child`] |
//! | `_XMLCREATECOMMENTFILE` | 70521–70532 | [`xml_create_comment_file`], [`xml_create_comment`] |
//! | `_XMLDELETENODEFILE` | 70533–70544 | [`xml_delete_nodes_file`], [`xml_delete_nodes`] |
//! | `_XMLCREATECHILDNODEFILE` | 70545–70556 | [`xml_create_child_file`], [`xml_create_child`] |
//! | `_XMLGETVALUEFILE` | 70557–70568 | [`xml_get_values_file`], [`xml_get_value_file`], [`xml_select_values`], [`xml_select_value`] |
//! | `_LVGETSELTEXT` | 70569–70577 | [`lv_get_sel_text`] |
//! | `_LVGETSELINDEX` | 70578–70585 | [`lv_get_sel_index`] |
//!
//! Related helper functions from other areas are reused: `CLEANSTRING`
//! ([`crate::buildmenu::clean_string`]), `TEXTFORID`/`ICONFORID`
//! ([`crate::buildmenu::NameTable`], [`crate::buildmenu::IconTable`]),
//! `MINTOSEC`/`SECTOMIN` ([`min_to_sec`], [`sec_to_min`]), triggers
//! ([`crate::triggers`]) and the standalone cost dialog ([`crate::costs`]).
//!
//! # Deliberate deviations (fixed AutoIt defects)
//!
//! 1. **Localized asset file names.** `SAVERESEARCH` and `UPDATERESEARCH`
//!    hard-coded `118940 [Forschungsinstitut].xml` and
//!    `120244 [ResearchFeature].xml`; other files were resolved by GUID
//!    wildcard. Both now resolve by GUID prefix, so a localized or renamed
//!    working copy is neither skipped nor restored over.
//! 2. **Sub-second workforce times.** The legacy model stored `m:ss` strings
//!    round-tripped through `SECTOMIN`/`MINTOSEC`, truncating milliseconds.
//!    [`TimeValue`] keeps the original millisecond value for unchanged fields
//!    and only reparses when the GUI text changes; the `m:ss` display is
//!    identical.
//! 3. **Clearing a workforce limit.** `SAVERESEARCH` only rewrote
//!    `AbsoluteLimit` when the value was `> 0`, so explicitly clearing "Max.
//!    points cost" left the old limit in the `ProgressBalancing` asset. A
//!    value the user explicitly changes from positive to empty/zero is tracked
//!    by [`CraftingCost::max_points_cost_cleared`] and now removes the node.
//!    An untouched empty field leaves the balancing asset alone, preserving
//!    the legacy behaviour when `SAVERESEARCH` forces a different
//!    `CraftingCostBalancing` asset.
//! 4. **Stale rows.** `UPDATERESEARCH` kept old `GODLIKEMM` values when a
//!    Godlike or quality-config file/element was missing, and
//!    `UPDATEONERESEARCH` silently left the previous form visible for an
//!    unknown GUID. Missing files now clear the row and produce a warning;
//!    unknown targets return [`ResearchError::UnknownTarget`].
//! 5. **Numeric target coercion.** `SAVEONERESEARCH`/`UPDATEONERESEARCH`
//!    compared `$ONLY_GUID <= 4` numerically, so a non-numeric GUID was
//!    treated as quality `Common`. Targets are now typed
//!    ([`GodlikeTarget`]); only list rows `0`–`4` are quality headers.
//! 6. **Malformed XML from comments.** `_XMLCREATECOMMENTFILE` passed the
//!    text straight to MSXML, which failed to save when the comment contained
//!    `--`, ended in `-`, or contained XML-invalid control characters. Such
//!    text is sanitised before insertion.
//! 7. **File-helper errors and formatting.** The file helpers do not use a
//!    global `$OBJDOC`: open/parse/`NoMatch` conditions are structured errors
//!    (the legacy functions returned `-1` and could leave the previous
//!    document active). Files are written through the project's atomic writer
//!    with `.NET XmlDocument.Save`-style formatting. Namespace arguments are
//!    accepted only as literal names; the tolerant DOM does not resolve XML
//!    namespaces.
//! 8. **`BEAUTIFYXML` wrapper.** The AutoIt wrapper deleted every line that
//!    merely *contained* `<ModOps>`, `</ModOps>` or `<?xml `, which corrupts
//!    files whose comments/text mention those strings. The port formats the
//!    parsed document in place instead.
//! 9. **Package import.** `UNPACKMOD` removed the working directory before
//!    validating the package and interpolated `<!-- START -->` names straight
//!    into paths. [`import_research_package`] parses and validates the complete
//!    package in memory first and rejects path-separator file names.
//! 10. **`GETSESSIONNAME`-style random names** are not in this module; see
//!     `worldmap`. Export packaging (`PACKMOD`, `CREATEMODTAG`, `AUTOINSTALL`)
//!     is performed by `modtool-gui::research_app` through
//!     `packaging::package_mod` and `modtool-mods::ModStore`; this module only
//!     validates/prepares the `res_...` package name ([`research_export_name`]).
//! 11. **Trigger and cost integration.** `SAVERESEARCH`'s
//!     `MODCREATETRIGGER`/`SAVETRIGGERS` half is delegated to
//!     [`crate::triggers`] through [`ResearchEditor::save_research`]
//!     (configurable via [`ResearchEditor::with_trigger_support`]); the
//!     standalone cost dialog is [`crate::costs::CostEditor`], loaded by
//!     [`ResearchEditor::reload_costs`]. `FINDTRIGGERS` full search is not
//!     invoked here; the cached `_tTriggers/118940.xml` state is restored when
//!     the generated trigger file is absent.
//! 12. **Forced balancing GUIDs.** `SAVERESEARCH` always wrote
//!     `GODLIKEBALANCEGUIDS[$Q]` into each Godlike asset, ignoring a
//!     different loaded GUID. That legacy behaviour is preserved and the
//!     in-memory model is updated to match.
//! 13. **`BEAUTIFYXML` output for the Research Center asset.** The original
//!     did not beautify `118940`; the port writes it with the same pretty
//!     serializer (formatting only, no semantic change).
//!
//! # GUI-only remainder
//!
//! The native F52 window and controller wiring are ported in
//! `modtool-gui::research_app`:
//!
//! * Widget creation/layout for `CREATERESEARCHGUI` (native F52 form),
//!   icon blending, list-view checkboxes/colours/column widths, double-click
//!   and Ctrl+S handling, button enable/disable, info overlays and confirm
//!   dialogs. [`GodlikeListRow`] carries the list rows and background colours;
//!   [`GodlikeSelection`] carries the form/icon/backdrop data
//!   `UPDATEONERESEARCH` would set.
//! * `QUICKLOAD`/`QUICKCHOICE` pickers (`picker_support`, `trigger_ui`,
//!   `quickload`) for population/workforce/cost-ingredient/trigger targets and
//!   the `LOADRESEARCH` package dialog.
//! * `GETUSERVALUE` export-name dialog, `PACKMOD`, `CREATEMODTAG` and
//!   `AUTOINSTALL` (implemented via `packaging::package_mod`,
//!   `modtool_mods::ModStore` and native confirm prompts in `research_app`).
//! * `FINDTRIGGERS` interactive candidate selection (`trigger_ui` pickers are
//!   wired in `research_app`; the search/import backend lives in
//!   [`crate::triggers`]).
//! * `XML_GETCOSTS`/`CHECKCOSTS`/`CREATECOSTGUI` widgets (data comes from
//!   [`crate::costs::CostEditor`], loaded here; the cost panel is in
//!   `research_app`).
//! * `TEXTFORID` label localisation: list labels are the English quality names;
//!   the GUI translates them as `GUI_TRANSLATE` did.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::{Document, NodeId, NodeKind};
use modtool_mods::{Guid, GuidRegistry};
use modtool_tools::common::{
    csharp_inner_text, find_prefixed_xml, read_csharp_lines, read_document, write_atomic,
};
use modtool_tools::pretty::save_pretty;
use modtool_tools::xpath;

use crate::buildmenu::{IconTable, NameTable, clean_string};
use crate::costs::{CostEditor, CostError};
use crate::triggers::{
    TriggerCacheStore, TriggerCreateOptions, TriggerError, TriggerMode, TriggerNames,
    TriggerOutputOptions, TriggerRadioLayout, TriggerState, TriggerTarget, create_trigger_file,
    handle_trigger_radio, read_trigger_state_file,
};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// The five configurable research qualities (`$SQUALITY`, source 69992/70247).
pub const QUALITIES: [&str; 5] = ["Common", "Uncommon", "Rare", "Epic", "Legendary"];

/// The twelve Godlike item GUIDs (`$GODLIKEGUIDS`, source 38624).
///
/// The final empty sentinel is omitted; iteration stops at the first missing or
/// unnamed GUID exactly like the legacy loop.
pub const GODLIKE_GUIDS: [&str; 12] = [
    "124839",
    "124840",
    "124841",
    "124842",
    "125340",
    "124843",
    "124844",
    "124846",
    "124845",
    "124849",
    "124850",
    "2000006004",
];

/// The fixed `CraftingCostBalancing` GUIDs (`$GODLIKEBALANCEGUIDS`, source
/// 38625). `SAVERESEARCH` forces these into the matching Godlike assets.
pub const GODLIKE_BALANCE_GUIDS: [&str; 12] = [
    "1700009001",
    "1700009002",
    "1700009003",
    "1700009004",
    "1700009005",
    "1700009006",
    "1700009007",
    "1700009008",
    "1700009009",
    "1700009010",
    "1700009011",
    "1700009012",
];

/// Godlike GUID that exists only in the bundled bonus mod (`2000006004`).
pub const BONUS_ONLY_GODLIKE: &str = "2000006004";

/// Prefix of the extra files copied by the "Bonus Mods" checkbox.
pub const BONUS_MOD_FILE_PREFIX: &str = "2000006";

/// GUID of the Research Institute (Research Center) asset.
pub const RESEARCH_CENTER_GUID: &str = "118940";

/// GUID of the `ResearchFeature` asset.
pub const RESEARCH_FEATURE_GUID: &str = "120244";

/// The editor working directory below `Temp`.
pub const RESEARCH_WORK_DIR_NAME: &str = "Research";

/// Generated trigger file in the working directory.
pub const RESEARCH_TRIGGER_FILE: &str = "ResearchInstituteTrigger.xml";

/// Default population context used by `RESTORERESEARCH` (source 69936–69941).
pub const RESEARCH_POPULATION_GUID: u32 = 114_330;
/// Default unlock amount (`$ITRIGGERUNLOCKPOPULATION`, source 69940).
pub const RESEARCH_TRIGGER_UNLOCK_AMOUNT: u32 = 300;
/// Default unhide amount (`$ITRIGGERUNHIDEPOPULATION`, source 69941).
pub const RESEARCH_TRIGGER_UNHIDE_AMOUNT: u32 = 200;

/// `$APPTEMP & "\Research\120244 [ResearchFeature].xml"` (source 70248).
pub const RESEARCH_FEATURE_FILE: &str = "120244 [ResearchFeature].xml";
/// `$APPTEMP & "\Research\118940 [Forschungsinstitut].xml"` (source 70254).
pub const RESEARCH_CENTER_FILE: &str = "118940 [Forschungsinstitut].xml";

/// Background colours used by `REFRESHGODLIKES` (source 69953).
///
/// These are the raw values passed to `GUICtrlSetBkColor` (AutoIt stores
/// colours as `0xBBGGRR`); the GUI converts them as needed.
pub const GODLIKE_COLORS: [u32; 4] = [15_794_160, 16_773_360, 15_790_335, 16_777_200];

/// `$G_BASEGUIDLOWEST` (source 38958).
pub const BASE_GUID_LOWEST: u32 = 1_400_000_000;

/// The twelve language suffixes the text file is copied to (source 700??).
pub const TEXT_LANGUAGES: [&str; 12] = [
    "english",
    "brazilian",
    "chinese",
    "french",
    "italian",
    "japanese",
    "korean",
    "polish",
    "portuguese",
    "spanish",
    "taiwanese",
    "russian",
];

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// Errors from the research/GODLIKE backend.
#[derive(Debug, thiserror::Error)]
pub enum ResearchError {
    /// A filesystem operation failed.
    #[error("I/O error at {path}: {source}")]
    Io {
        /// Offending path.
        path: PathBuf,
        /// Underlying error.
        #[source]
        source: io::Error,
    },
    /// A helper from `modtool-tools` (XPath, XML or file I/O) failed.
    #[error(transparent)]
    Tools(#[from] modtool_tools::common::ToolsError),
    /// The tolerant DOM rejected an edit.
    #[error(transparent)]
    Xml(#[from] modtool_core::asset_xml::XmlError),
    /// The cost-editor backend failed.
    #[error(transparent)]
    Cost(#[from] CostError),
    /// The trigger backend failed.
    #[error(transparent)]
    Trigger(#[from] TriggerError),
    /// A required file was not found.
    #[error("missing file: {0}")]
    MissingFile(PathBuf),
    /// An XPath expression matched nothing where the legacy helper needed a
    /// match (`-1` in the original).
    #[error("no node matched XPath {xpath:?}")]
    NoMatch {
        /// The expression that matched nothing.
        xpath: String,
    },
    /// A target GUID was not present in the research state.
    #[error("unknown research target: {0}")]
    UnknownTarget(String),
    /// The requested state transition is not valid.
    #[error("{0}")]
    Invalid(String),
    /// `create_xml_file` refused to overwrite an existing file without
    /// overwrite permission (the legacy code showed a MessageBox).
    #[error("file already exists: {0}")]
    AlreadyExists(PathBuf),
}

fn io_error(path: &Path, source: io::Error) -> ResearchError {
    ResearchError::Io {
        path: path.to_path_buf(),
        source,
    }
}

// ---------------------------------------------------------------------------
// Pure time helpers (MINTOSEC 69376 / SECTOMIN 69385)
// ---------------------------------------------------------------------------

/// AutoIt `Int()`-style leading-integer conversion: skip whitespace, accept an
/// optional sign and read the decimal digits; anything else is `0`.
pub fn autoit_int(text: &str) -> i64 {
    let trimmed = text.trim_start();
    let bytes = trimmed.as_bytes();
    let mut index = 0;
    let mut sign = 1i64;
    if index < bytes.len() && (bytes[index] == b'+' || bytes[index] == b'-') {
        if bytes[index] == b'-' {
            sign = -1;
        }
        index += 1;
    }
    let start = index;
    let mut value: i64 = 0;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        value = value
            .saturating_mul(10)
            .saturating_add(i64::from(bytes[index] - b'0'));
        index += 1;
    }
    if index == start {
        0
    } else {
        value.saturating_mul(sign)
    }
}

/// `MINTOSEC($INPUT)` (source 69376–69383): parse a minutes/seconds text into
/// seconds. Returns `0` for non-positive input.
///
/// The original split on any character in `":. -,;"`, multiplied the first
/// token by 60 and added the second token. This port ignores empty tokens and
/// parses each token with [`autoit_int`]; a text without a colon is minutes
/// (e.g. `"5"` → 300 seconds), a leading `-` is treated as a negative duration
/// (→ `0`), and a malformed or non-positive value is `0` instead of `""` * 1000
/// later.
pub fn min_to_sec(text: &str) -> i64 {
    // A negative duration is never meaningful; treating the leading '-' as a
    // sign also avoids the delimiter split turning "-2:00" into "+2:00".
    if text.trim_start().starts_with('-') {
        return 0;
    }
    let mut parts = text
        .split([':', '.', ' ', '-', ',', ';'])
        .filter(|part| !part.is_empty());
    let first = parts.next().map(autoit_int).unwrap_or(0);
    let second = parts.next().map(autoit_int).unwrap_or(0);
    let total = first.saturating_mul(60).saturating_add(second);
    if total > 0 { total } else { 0 }
}

/// `SECTOMIN($INPUT)` (source 69385–69390): format seconds as `m:ss`.
/// Non-positive input returns `""`; seconds are truncated to whole seconds.
pub fn sec_to_min(seconds: i64) -> String {
    if seconds <= 0 {
        return String::new();
    }
    let minutes = seconds / 60;
    let secs = seconds % 60;
    format!("{minutes}:{secs:02}")
}

/// Milliseconds shown as `m:ss` (the exact expression used by the original:
/// `SECTOMIN($VAL / 1000)`).
pub fn millis_to_minutes_text(millis: i64) -> String {
    sec_to_min(millis / 1000)
}

/// Normalise a GUI workforce-time text the way `SAVEONERESEARCH($UPDATE = 1)`
/// does: a value without `:` becomes `Int(value) & ":00"`.
pub fn normalize_time_input(text: &str) -> String {
    if text.contains(':') {
        text.to_owned()
    } else {
        format!("{}:00", autoit_int(text))
    }
}

/// A workforce duration: exact milliseconds plus the legacy `m:ss` display.
///
/// Keeping both fixes the legacy data loss where `SECTOMIN` → `MINTOSEC`
/// truncated sub-second values. The display text is always
/// `millis_to_minutes_text(millis)`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TimeValue {
    millis: i64,
    text: String,
}

impl TimeValue {
    /// Build from milliseconds; the display text is derived.
    pub fn from_millis(millis: i64) -> Self {
        Self {
            millis,
            text: millis_to_minutes_text(millis),
        }
    }

    /// Build from a `m:ss` (or minutes-only) text as `MINTOSEC * 1000`.
    pub fn from_text(text: &str) -> Self {
        Self::from_millis(min_to_sec(text).saturating_mul(1000))
    }

    /// Exact milliseconds preserved for saving.
    pub fn millis(&self) -> i64 {
        self.millis
    }

    /// Legacy `m:ss` display text (empty for non-positive values).
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Apply a GUI time text. If it equals the current display text, the exact
    /// millisecond value is kept (no truncation on unchanged fields); otherwise
    /// the text is parsed through `MINTOSEC`.
    pub fn apply_text(&mut self, text: &str) {
        let trimmed = text.trim();
        if trimmed == self.text {
            return;
        }
        let millis = min_to_sec(trimmed).saturating_mul(1000);
        *self = Self::from_millis(millis);
    }
}

// ---------------------------------------------------------------------------
// Qualities and targets
// ---------------------------------------------------------------------------

/// A research quality (`$SQUALITY` index 0–4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Quality {
    /// `Common`.
    Common,
    /// `Uncommon`.
    Uncommon,
    /// `Rare`.
    Rare,
    /// `Epic`.
    Epic,
    /// `Legendary`.
    Legendary,
}

impl Quality {
    /// All qualities in file order.
    pub const ALL: [Quality; 5] = [
        Self::Common,
        Self::Uncommon,
        Self::Rare,
        Self::Epic,
        Self::Legendary,
    ];

    /// `$SQUALITY[$Q]` (the XML element name).
    pub const fn config_name(self) -> &'static str {
        match self {
            Self::Common => "Common",
            Self::Uncommon => "Uncommon",
            Self::Rare => "Rare",
            Self::Epic => "Epic",
            Self::Legendary => "Legendary",
        }
    }

    /// `GUI_TRANSLATE($SQUALITY[$Q])` used by `UPDATEONERESEARCH` (English).
    pub const fn label(self) -> &'static str {
        self.config_name()
    }

    /// `back_<quality>.bmp` (the legacy capitalised name is lower-cased here so
    /// the path also resolves on case-sensitive filesystems; the bundled files
    /// are `back_common.bmp`, `back_uncommon.bmp`, ...).
    pub fn backdrop_file(self) -> String {
        format!("back_{}.bmp", self.config_name().to_ascii_lowercase())
    }

    /// Index in `$SQUALITY` / the header list GUID `"0"`–`"4"`.
    pub const fn index(self) -> usize {
        match self {
            Self::Common => 0,
            Self::Uncommon => 1,
            Self::Rare => 2,
            Self::Epic => 3,
            Self::Legendary => 4,
        }
    }

    /// Parse an index `0..=4`.
    pub const fn from_index(index: usize) -> Option<Self> {
        match index {
            0 => Some(Self::Common),
            1 => Some(Self::Uncommon),
            2 => Some(Self::Rare),
            3 => Some(Self::Epic),
            4 => Some(Self::Legendary),
            _ => None,
        }
    }
}

/// A row target in the Godlike list: quality header rows use GUIDs `"0"`–`"4"`;
/// every other GUID is a Godlike item.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum GodlikeTarget {
    /// One of the five quality header rows.
    Quality(Quality),
    /// One of the twelve Godlike item GUIDs.
    Item(String),
}

impl GodlikeTarget {
    /// Interpret a list-row GUID exactly as the two legacy branches did:
    /// list rows `0`–`4` select a quality, everything else looks up
    /// `$GODLIKEGUIDS`.
    pub fn from_list_guid(guid: &str) -> Self {
        let trimmed = guid.trim();
        if let Ok(index) = trimmed.parse::<usize>()
            && let Some(quality) = Quality::from_index(index)
        {
            return Self::Quality(quality);
        }
        Self::Item(trimmed.to_owned())
    }

    /// The GUID shown in the Godlike list (`"0"`–`"4"` for quality rows).
    pub fn list_guid(&self) -> String {
        match self {
            Self::Quality(quality) => quality.index().to_string(),
            Self::Item(guid) => guid.clone(),
        }
    }

    /// Stable key for logs/tests.
    pub fn key(&self) -> String {
        match self {
            Self::Quality(quality) => format!("quality:{}", quality.config_name()),
            Self::Item(guid) => format!("godlike:{guid}"),
        }
    }
}

/// The five editable Godlike form fields (`UPDATEONERESEARCH` /
/// `SAVEONERESEARCH`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GodlikeForm {
    /// `$IMINWORKFORCE`.
    pub min_workforce: String,
    /// `$IMINWORKFORCETIME`.
    pub min_time: String,
    /// `$IMAXWORKFORCE`.
    pub max_workforce: String,
    /// `$IMAXWORKFORCETIME`.
    pub max_time: String,
    /// `$IMAXPOINTS` (the `AbsoluteLimit` value).
    pub max_points_cost: String,
}

/// The five "save ticked values" checkboxes (`$CBCRAFT[0..4]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GodlikeChecks {
    /// Write `MinimumWorkforceAmount`.
    pub min_workforce: bool,
    /// Write `MinimumWorkforceTime`.
    pub min_time: bool,
    /// Write `MaximumWorkforceAmount`.
    pub max_workforce: bool,
    /// Write `MaximumWorkforceTime`.
    pub max_time: bool,
    /// Write `AbsoluteLimit`.
    pub max_points_cost: bool,
}

impl Default for GodlikeChecks {
    /// `CREATERESEARCHGUI` starts with all five checkboxes checked.
    fn default() -> Self {
        Self {
            min_workforce: true,
            min_time: true,
            max_workforce: true,
            max_time: true,
            max_points_cost: true,
        }
    }
}

impl GodlikeChecks {
    /// All five fields ticked (the initial GUI state).
    pub const ALL: Self = Self {
        min_workforce: true,
        min_time: true,
        max_workforce: true,
        max_time: true,
        max_points_cost: true,
    };

    /// No field ticked.
    pub const NONE: Self = Self {
        min_workforce: false,
        min_time: false,
        max_workforce: false,
        max_time: false,
        max_points_cost: false,
    };
}

/// One `GODLIKEMM` row: the editable cost fields plus the balancing GUID.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CraftingCost {
    /// `GODLIKEMM[row][0]`: `MinimumWorkforceAmount`.
    pub min_workforce: String,
    /// `GODLIKEMM[row][1]`: `MinimumWorkforceTime` (displayed as `m:ss`).
    pub min_time: TimeValue,
    /// `GODLIKEMM[row][2]`: `MaximumWorkforceAmount`.
    pub max_workforce: String,
    /// `GODLIKEMM[row][3]`: `MaximumWorkforceTime` (displayed as `m:ss`).
    pub max_time: TimeValue,
    /// `GODLIKEMM[row][4]`: `ResearchCostConfig` for quality rows,
    /// `CraftingCostBalancing` for Godlike item rows.
    pub balancing_guid: String,
    /// `GODLIKEMM[row][5]`: the referenced `AbsoluteLimit`.
    pub max_points_cost: String,
    /// `true` when the GUI explicitly cleared/changed a previous positive
    /// `AbsoluteLimit` to a non-positive value. Registered by
    /// [`save_one_research`] so `SAVERESEARCH` removes the node; an untouched
    /// empty value keeps the legacy "leave the balancing asset alone" rule.
    pub max_points_cost_cleared: bool,
}

impl CraftingCost {
    /// The form view of this row.
    pub fn form(&self) -> GodlikeForm {
        GodlikeForm {
            min_workforce: self.min_workforce.clone(),
            min_time: self.min_time.text().to_owned(),
            max_workforce: self.max_workforce.clone(),
            max_time: self.max_time.text().to_owned(),
            max_points_cost: self.max_points_cost.clone(),
        }
    }
}

/// One Godlike item row (`GODLIKEMM[Q + 5]`) with its GUID mapping.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GodlikeCost {
    /// `$GODLIKEGUIDS[$Q]`.
    pub guid: String,
    /// `GODLIKEMM[$Q + 5]`.
    pub cost: CraftingCost,
}

impl GodlikeCost {
    fn new(guid: &str, balancing_guid: &str) -> Self {
        Self {
            guid: guid.to_owned(),
            cost: CraftingCost {
                balancing_guid: balancing_guid.to_owned(),
                ..CraftingCost::default()
            },
        }
    }
}

/// The complete in-memory research state (`$GODLIKEMM`, the two population
/// GUIDs and the trigger radio state).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResearchData {
    /// `ResearchFeature/ResearchPopulation` (`$IRESEARCHPOPULATION`).
    pub research_population: String,
    /// `ResearchFeature/ItemCraftingWorkforce` (`$ICRAFTINGPOPULATION`).
    pub item_crafting_workforce: String,
    /// `$GODLIKEMM[0..5]` — the five quality rows.
    pub qualities: Vec<CraftingCost>,
    /// `$GODLIKEMM[5..]` — aligned with [`GODLIKE_GUIDS`].
    pub godlikes: Vec<GodlikeCost>,
    /// The trigger radio and eight target fields of the Research Institute.
    pub trigger_state: TriggerState,
}

impl Default for ResearchData {
    fn default() -> Self {
        Self {
            research_population: String::new(),
            item_crafting_workforce: String::new(),
            qualities: vec![CraftingCost::default(); QUALITIES.len()],
            godlikes: GODLIKE_GUIDS
                .iter()
                .zip(GODLIKE_BALANCE_GUIDS.iter())
                .map(|(guid, balance)| GodlikeCost::new(guid, balance))
                .collect(),
            trigger_state: default_research_trigger_state(),
        }
    }
}

impl ResearchData {
    /// Fresh state with the `RESTORERESEARCH` trigger defaults
    /// (population trigger, GUID 114330, unlock 300, unhide 200).
    pub fn new() -> Self {
        Self::default()
    }

    /// Look up a quality row.
    pub fn quality(&self, quality: Quality) -> &CraftingCost {
        &self.qualities[quality.index()]
    }

    /// Look up a quality row mutably.
    pub fn quality_mut(&mut self, quality: Quality) -> &mut CraftingCost {
        &mut self.qualities[quality.index()]
    }

    /// Look up a Godlike item row by GUID.
    pub fn godlike(&self, guid: &str) -> Option<&GodlikeCost> {
        self.godlikes.iter().find(|row| row.guid == guid)
    }

    /// Look up a Godlike item row by GUID mutably.
    pub fn godlike_mut(&mut self, guid: &str) -> Option<&mut GodlikeCost> {
        self.godlikes.iter_mut().find(|row| row.guid == guid)
    }

    /// The cost row addressed by a list target.
    pub fn target_cost(&self, target: &GodlikeTarget) -> Option<&CraftingCost> {
        match target {
            GodlikeTarget::Quality(quality) => Some(self.quality(*quality)),
            GodlikeTarget::Item(guid) => self.godlike(guid).map(|row| &row.cost),
        }
    }

    /// The cost row addressed by a list target, mutably.
    pub fn target_cost_mut(&mut self, target: &GodlikeTarget) -> Option<&mut CraftingCost> {
        match target {
            GodlikeTarget::Quality(quality) => Some(self.quality_mut(*quality)),
            GodlikeTarget::Item(guid) => self.godlike_mut(guid).map(|row| &mut row.cost),
        }
    }

    /// `UPDATEONERESEARCH` target selection as a typed error.
    pub fn require_target_mut(
        &mut self,
        target: &GodlikeTarget,
    ) -> Result<&mut CraftingCost, ResearchError> {
        let key = target.key();
        match target {
            GodlikeTarget::Quality(quality) => Ok(self.quality_mut(*quality)),
            GodlikeTarget::Item(guid) => self
                .godlike_mut(guid)
                .map(|row| &mut row.cost)
                .ok_or(ResearchError::UnknownTarget(key)),
        }
    }
}

/// The default trigger state applied by `RESTORERESEARCH`
/// (`HANDLETRIGGERRADIO($CTRIGGERPOPULATION)` + GUID 114330, unlock 300,
/// unhide 200; source 69935–69941).
pub fn default_research_trigger_state() -> TriggerState {
    let population = Some(Guid::new(RESEARCH_POPULATION_GUID));
    TriggerState {
        mode: TriggerMode::Population,
        unhide_object: TriggerTarget::EMPTY,
        unlock_object: TriggerTarget::EMPTY,
        unhide_population: TriggerTarget::new(population, Some(RESEARCH_TRIGGER_UNHIDE_AMOUNT)),
        unlock_population: TriggerTarget::new(population, Some(RESEARCH_TRIGGER_UNLOCK_AMOUNT)),
    }
}

// ---------------------------------------------------------------------------
// Godlike list rows (REFRESHGODLIKES 69950–69988)
// ---------------------------------------------------------------------------

/// Kind of a Godlike list row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GodlikeListKind {
    /// One of the five quality header rows.
    QualityHeader(Quality),
    /// A Godlike item row; the index is its position in [`GODLIKE_GUIDS`].
    Item(usize),
}

/// One row of `$LGODLIKELIST` as produced by `REFRESHGODLIKES`.
///
/// `background` is the raw AutoIt `GUICtrlSetBkColor` value from
/// [`GODLIKE_COLORS`]; `group` is the colour index `0..=3`. Header rows use
/// colour 0. Item rows use the legacy cycling group: the first four GUIDs
/// have group 1, the next four group 2, then 3, then 0, and so on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GodlikeListRow {
    /// Header or item.
    pub kind: GodlikeListKind,
    /// Display name (header label or `TEXTFORID(GUID)`).
    pub name: String,
    /// Second list column (header index `"0"`–`"4"`, or the item GUID).
    pub guid: String,
    /// Raw background colour.
    pub background: u32,
    /// Colour-group index `0..=3`.
    pub group: usize,
}

impl GodlikeListRow {
    /// `true` when this is a clickable Godlike item row (not a header).
    pub fn is_item(&self) -> bool {
        matches!(self.kind, GodlikeListKind::Item(_))
    }

    /// The target this row selects.
    pub fn target(&self) -> GodlikeTarget {
        GodlikeTarget::from_list_guid(&self.guid)
    }
}

/// `REFRESHGODLIKES` (source 69950–69988): build the quality header rows and
/// the Godlike item rows.
///
/// The legacy function first adds five rows `Common`–`Legendary` with
/// `GODLIKE_COLORS[0]`, then iterates [`GODLIKE_GUIDS`] in order. The loop
/// stops at the first GUID whose `TEXTFORID` text is empty. `2000006004` is
/// shown only while the bonus mod is enabled (otherwise it is treated as
/// hidden `"x"` without stopping the loop). The returned rows retain the
/// legacy group/colour assignment so the GUI can reproduce the list colours;
/// the English quality labels are returned untranslated.
pub fn refresh_godlikes(names: &NameTable, bonus_mods: bool) -> Vec<GodlikeListRow> {
    let mut rows = Vec::new();
    for quality in Quality::ALL {
        rows.push(GodlikeListRow {
            kind: GodlikeListKind::QualityHeader(quality),
            name: quality.label().to_owned(),
            guid: quality.index().to_string(),
            background: GODLIKE_COLORS[0],
            group: 0,
        });
    }
    let mut color_group = 0usize;
    for (index, guid) in GODLIKE_GUIDS.iter().enumerate() {
        if index % 4 == 0 {
            color_group += 1;
            if color_group > 3 {
                color_group = 0;
            }
        }
        let value = if *guid == BONUS_ONLY_GODLIKE && !bonus_mods {
            "x".to_owned()
        } else {
            names.text_for_id(guid)
        };
        if value.is_empty() {
            break;
        }
        if value != "x" {
            rows.push(GodlikeListRow {
                kind: GodlikeListKind::Item(index),
                name: names.text_for_id(guid),
                guid: (*guid).to_owned(),
                background: GODLIKE_COLORS[color_group],
                group: color_group,
            });
        }
    }
    rows
}

/// `UPDATEONERESEARCH` (source 70469–70508) as data: the label, form fields,
/// icon/backdrop choices and balancing GUID for a selected row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GodlikeSelection {
    /// Selected target.
    pub target: GodlikeTarget,
    /// Text for `$SELGODLIKE` (`TEXTFORID` or the quality label).
    pub label: String,
    /// Values to put into the five edit fields.
    pub form: GodlikeForm,
    /// Hidden balancing UUID field (`$IGUID_TR`).
    pub balancing_guid: String,
    /// `$PICICON`: `icon_item.png` for quality rows, `ICONFORID` for items.
    pub icon: String,
    /// Backdrop bitmap name (`back_<quality>.bmp` / `back_common.bmp`).
    pub backdrop: String,
    /// Quality header, if this is a quality row.
    pub quality: Option<Quality>,
}

/// `UPDATEONERESEARCH` (source 70469–70508): resolve a selected list target
/// into form values.
///
/// Unlike the original, an unknown item GUID returns
/// [`ResearchError::UnknownTarget`] instead of leaving the previous form on
/// screen. `names` provides `TEXTFORID`; `icons` provides `ICONFORID`.
pub fn update_one_research(
    data: &ResearchData,
    target: &GodlikeTarget,
    names: &NameTable,
    icons: &IconTable,
) -> Result<GodlikeSelection, ResearchError> {
    let cost = data
        .target_cost(target)
        .ok_or_else(|| ResearchError::UnknownTarget(target.key()))?;
    let (label, icon, backdrop, quality) = match target {
        GodlikeTarget::Quality(quality) => (
            quality.label().to_owned(),
            "icon_item.png".to_owned(),
            quality.backdrop_file(),
            Some(*quality),
        ),
        GodlikeTarget::Item(guid) => (
            names.text_for_id(guid),
            icons.icon_for_id(guid),
            "back_common.bmp".to_owned(),
            None,
        ),
    };
    Ok(GodlikeSelection {
        target: target.clone(),
        label,
        form: cost.form(),
        balancing_guid: cost.balancing_guid.clone(),
        icon,
        backdrop,
        quality,
    })
}

/// Result of `SAVEONERESEARCH`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedGodlike {
    /// Target whose in-memory row was updated.
    pub target: GodlikeTarget,
    /// Effective form values after the update (times may have been normalised
    /// to `m:ss`).
    pub form: GodlikeForm,
    /// `true` when at least one time field was normalised (`$UPDATE = 1` and
    /// the input had no colon).
    pub normalized_times: bool,
}

/// `SAVEONERESEARCH` (source 70432–70468): copy the ticked form fields into
/// one target row.
///
/// `update` mirrors `$UPDATE`: when `true`, time values without `:` are
/// normalised with `Int(value) & ":00"` and returned in
/// [`SavedGodlike::form`] so the GUI can update its inputs. Unknown targets
/// return [`ResearchError::UnknownTarget`]; the legacy loop silently did
/// nothing when a GUID was not in `$GODLIKEGUIDS`.
pub fn save_one_research(
    data: &mut ResearchData,
    target: &GodlikeTarget,
    form: &GodlikeForm,
    checks: GodlikeChecks,
    update: bool,
) -> Result<SavedGodlike, ResearchError> {
    let mut effective = form.clone();
    let mut normalized_times = false;
    if update {
        if !effective.min_time.contains(':') {
            effective.min_time = normalize_time_input(&effective.min_time);
            normalized_times = true;
        }
        if !effective.max_time.contains(':') {
            effective.max_time = normalize_time_input(&effective.max_time);
            normalized_times = true;
        }
    }
    let cost = data.require_target_mut(target)?;
    if checks.min_workforce {
        cost.min_workforce = effective.min_workforce.clone();
    }
    if checks.min_time {
        cost.min_time.apply_text(&effective.min_time);
    }
    if checks.max_workforce {
        cost.max_workforce = effective.max_workforce.clone();
    }
    if checks.max_time {
        cost.max_time.apply_text(&effective.max_time);
    }
    if checks.max_points_cost {
        let previous_positive = autoit_int(&cost.max_points_cost) > 0;
        let new_text = effective.max_points_cost.trim().to_owned();
        let new_positive = autoit_int(&new_text) > 0;
        if !new_positive && (previous_positive || !new_text.is_empty()) {
            cost.max_points_cost_cleared = true;
        } else if new_positive {
            cost.max_points_cost_cleared = false;
        }
        cost.max_points_cost = effective.max_points_cost.clone();
    }
    Ok(SavedGodlike {
        target: target.clone(),
        form: effective,
        normalized_times,
    })
}

// ---------------------------------------------------------------------------
// AutoIt XML file helpers (+ shared DOM helpers)
// ---------------------------------------------------------------------------

/// Escape character data for generated XML.
pub fn xml_escape_text(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Escape a double-quoted attribute value for generated XML.
pub fn xml_escape_attr(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\r' => out.push_str("&#xD;"),
            '\n' => out.push_str("&#xA;"),
            '\t' => out.push_str("&#x9;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Sanitise text for an XML comment: XML forbids `--` inside comments, a
/// comment ending in `-`, and most C0 control characters. The legacy
/// `_XMLCREATECOMMENTFILE` passed text through unchanged, which could make
/// MSXML fail to save (data loss).
pub fn xml_comment_text(raw: &str) -> String {
    let mut text = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '\t' | '\n' | '\r' => text.push(' '),
            '\u{0}'..='\u{1F}' | '\u{7F}' | '\u{FFFE}' | '\u{FFFF}' => {}
            _ => text.push(ch),
        }
    }
    while text.contains("--") {
        text = text.replace("--", "-");
    }
    while text.ends_with('-') {
        text.pop();
    }
    text
}

fn require_root(document: &Document) -> Result<NodeId, ResearchError> {
    document
        .root_element()
        .ok_or_else(|| ResearchError::Invalid("XML document has no root element".to_owned()))
}

fn xpath_nodes(document: &Document, xpath_expression: &str) -> Result<Vec<NodeId>, ResearchError> {
    let root = require_root(document)?;
    Ok(xpath::select_nodes(document, root, xpath_expression)?)
}

/// The direct text/CDATAs of a node, following the MSXML node list walk in
/// `_XMLGETVALUE` (source 36293–36326):
///
/// * a node without children yields one empty value;
/// * otherwise each direct `Text`/`CDATA` child yields one value, while
///   elements, comments and processing instructions are skipped.
fn node_direct_values(document: &Document, node: NodeId) -> Vec<String> {
    let Some(first) = document.first_child(node) else {
        return vec![String::new()];
    };
    let mut values = Vec::new();
    let mut cursor = Some(first);
    while let Some(child) = cursor {
        match document.node_kind(child) {
            Some(NodeKind::Text) | Some(NodeKind::CData) => {
                values.push(csharp_inner_text(document, child));
            }
            _ => {}
        }
        cursor = document.next_sibling(child);
    }
    values
}

/// First value of a node under the `_XMLGETVALUE` rules.
fn node_first_value(document: &Document, node: NodeId) -> String {
    node_direct_values(document, node)
        .into_iter()
        .next()
        .unwrap_or_default()
}

/// Evaluate the XPath subset and return the `_XMLGETVALUE` value array.
///
/// `None` corresponds to the legacy `-1` (no matching node); `Some(values)`
/// mirrors the AutoIt array `[count, value1, ...]` without its leading count.
/// Structured errors (malformed XPath, XML edit failure) are returned as
/// [`ResearchError`] instead of being swallowed.
pub fn xml_select_values(
    document: &Document,
    xpath_expression: &str,
) -> Result<Option<Vec<String>>, ResearchError> {
    let nodes = xpath_nodes(document, xpath_expression)?;
    if nodes.is_empty() {
        return Ok(None);
    }
    let mut values = Vec::new();
    for node in nodes {
        values.extend(node_direct_values(document, node));
    }
    Ok(Some(values))
}

/// Evaluate the XPath subset and return the first text value (`$VAL[1]` in the
/// legacy callers), or `None` when nothing matched.
pub fn xml_select_value(
    document: &Document,
    xpath_expression: &str,
) -> Result<Option<String>, ResearchError> {
    let nodes = xpath_nodes(document, xpath_expression)?;
    Ok(nodes.first().map(|node| node_first_value(document, *node)))
}

/// `_XMLDELETENODE` (source 36327–36353) on a parsed document.
///
/// Returns the number of removed nodes. Deleting a non-matching path is a
/// successful no-op (the legacy function saved the document and returned `1`).
/// Whitespace-only text children are removed from each matched node first, as
/// in the original; removing the node itself removes the rest.
pub fn xml_delete_nodes(
    document: &mut Document,
    xpath_expression: &str,
) -> Result<usize, ResearchError> {
    let nodes = xpath_nodes(document, xpath_expression)?;
    let mut removed = 0usize;
    for node in nodes {
        if document.parent(node).is_none() {
            continue;
        }
        let whitespace_texts: Vec<NodeId> = document
            .children(node)
            .filter(|&child| {
                document.node_kind(child) == Some(NodeKind::Text)
                    && document
                        .text_content(child)
                        .is_some_and(|text| text.trim().is_empty())
            })
            .collect();
        for text in whitespace_texts {
            if document.parent(text).is_some() {
                document.remove(text)?;
            }
        }
        if document.parent(node).is_some() {
            document.remove(node)?;
            removed += 1;
        }
    }
    Ok(removed)
}

/// `_XMLCREATECHILDNODE` (source 36628–36655) on a parsed document.
///
/// Appends a `<name>` element (with optional text) to every matching parent
/// node. Returns the number of elements created; no matching parent is
/// [`ResearchError::NoMatch`] (legacy `-1`). The legacy `$STRNAMESPC`
/// namespace argument is not represented: names are inserted literally.
pub fn xml_create_child(
    document: &mut Document,
    parent_xpath: &str,
    name: &str,
    data: &str,
) -> Result<usize, ResearchError> {
    let parents = xpath_nodes(document, parent_xpath)?;
    if parents.is_empty() {
        return Err(ResearchError::NoMatch {
            xpath: parent_xpath.to_owned(),
        });
    }
    for parent in &parents {
        let child = document.new_element(name)?;
        if !data.is_empty() {
            document.set_text_content(child, data)?;
        }
        document.append_child(*parent, child)?;
    }
    Ok(parents.len())
}

/// `_XMLCREATECOMMENT` (source 36526–36546) on a parsed document.
///
/// Inserts a comment before the first child of the single matched node.
/// Comment text is sanitised with [`xml_comment_text`] so the save cannot
/// produce malformed XML. No matching node is [`ResearchError::NoMatch`].
pub fn xml_create_comment(
    document: &mut Document,
    node_xpath: &str,
    comment: &str,
) -> Result<(), ResearchError> {
    let root = require_root(document)?;
    let Some(node) = xpath::select_single(document, root, node_xpath)? else {
        return Err(ResearchError::NoMatch {
            xpath: node_xpath.to_owned(),
        });
    };
    let comment_node = document.new_comment(&xml_comment_text(comment))?;
    document.prepend_child(node, comment_node)?;
    Ok(())
}

/// `_XMLREPLACECHILD` (source 36939–36978) on a parsed document.
///
/// The legacy parameters named `$OBJOLDNODE` (an XPath selecting old nodes)
/// and `$OBJNEWNODE` (the replacement *element name*). Each matched element is
/// replaced by a new element with that name, carrying over all attributes and
/// child nodes. Returns the number of replaced elements; no match is
/// [`ResearchError::NoMatch`]. The dead `_XMLREPLACECHILDFILE` wrapper only
/// reopened the last working document around this function.
pub fn xml_replace_child(
    document: &mut Document,
    old_nodes_xpath: &str,
    new_name: &str,
) -> Result<usize, ResearchError> {
    let old_nodes = xpath_nodes(document, old_nodes_xpath)?;
    if old_nodes.is_empty() {
        return Err(ResearchError::NoMatch {
            xpath: old_nodes_xpath.to_owned(),
        });
    }
    let mut replaced = 0usize;
    for old in old_nodes {
        if document.parent(old).is_none() {
            continue;
        }
        let replacement = document.new_element(new_name)?;
        let attributes: Vec<(String, String)> = document
            .attrs(old)
            .iter()
            .map(|attribute| (attribute.name().to_owned(), attribute.value().into_owned()))
            .collect();
        for (name, value) in attributes {
            document.set_attr(replacement, &name, &value)?;
        }
        let children: Vec<NodeId> = document.children(old).collect();
        for child in children {
            document.append_child(replacement, child)?;
        }
        let parent = document.parent(old).unwrap_or_else(|| document.root());
        document.insert_before(parent, old, replacement)?;
        document.remove(old)?;
        replaced += 1;
    }
    Ok(replaced)
}

/// Read an XML file for the legacy file helpers.
fn read_helper_document(path: &Path) -> Result<Document, ResearchError> {
    if !path.is_file() {
        return Err(ResearchError::MissingFile(path.to_path_buf()));
    }
    Ok(read_document(path)?)
}

fn save_helper_document(path: &Path, document: &Document) -> Result<(), ResearchError> {
    Ok(save_pretty(document, path)?)
}

/// `_XMLGETVALUEFILE` (source 70557–70568): load `file` and return the
/// `_XMLGETVALUE` array for `xpath`.
///
/// `Ok(None)` is the legacy `-1` sentinel (no matching node). A missing or
/// unreadable file is an error instead of `-1`; this is the deliberate
/// deviation documented on the module.
pub fn xml_get_values_file(
    file: &Path,
    xpath_expression: &str,
) -> Result<Option<Vec<String>>, ResearchError> {
    let document = read_helper_document(file)?;
    xml_select_values(&document, xpath_expression)
}

/// `_XMLGETVALUEFILE` first value: `None` means no matching node / legacy
/// `-1`.
pub fn xml_get_value_file(
    file: &Path,
    xpath_expression: &str,
) -> Result<Option<String>, ResearchError> {
    let document = read_helper_document(file)?;
    xml_select_value(&document, xpath_expression)
}

/// `_XMLDELETENODEFILE` (source 70533–70544): delete all nodes matching
/// `xpath` from `file`, save it and return the number removed.
pub fn xml_delete_nodes_file(file: &Path, xpath_expression: &str) -> Result<usize, ResearchError> {
    let mut document = read_helper_document(file)?;
    let removed = xml_delete_nodes(&mut document, xpath_expression)?;
    save_helper_document(file, &document)?;
    Ok(removed)
}

/// `_XMLCREATECHILDNODEFILE` (source 70545–70556): append a child element to
/// every node matching `parent_xpath` in `file`, save it and return the count.
pub fn xml_create_child_file(
    file: &Path,
    parent_xpath: &str,
    name: &str,
    data: &str,
) -> Result<usize, ResearchError> {
    let mut document = read_helper_document(file)?;
    let created = xml_create_child(&mut document, parent_xpath, name, data)?;
    save_helper_document(file, &document)?;
    Ok(created)
}

/// `_XMLCREATECOMMENTFILE` (source 70521–70532): insert a comment before the
/// first child of the node matching `node_xpath` in `file`.
pub fn xml_create_comment_file(
    file: &Path,
    node_xpath: &str,
    comment: &str,
) -> Result<(), ResearchError> {
    let mut document = read_helper_document(file)?;
    xml_create_comment(&mut document, node_xpath, comment)?;
    save_helper_document(file, &document)?;
    Ok(())
}

/// `_XMLREPLACECHILDFILE` (dead in 5.5; source 70509–70520): replace the
/// elements matched by `old_nodes_xpath` in `file` with new elements named
/// `new_name`, carrying over attributes and children.
pub fn xml_replace_child_file(
    file: &Path,
    old_nodes_xpath: &str,
    new_name: &str,
) -> Result<usize, ResearchError> {
    let mut document = read_helper_document(file)?;
    let replaced = xml_replace_child(&mut document, old_nodes_xpath, new_name)?;
    save_helper_document(file, &document)?;
    Ok(replaced)
}

/// `_XMLCREATEFILE` (source 36158–36224): create an XML file with the given
/// root element and declaration.
///
/// * When `overwrite` is false and the file exists, [`ResearchError::AlreadyExists`]
///   is returned (the original showed a MessageBox and aborted).
/// * When `overwrite` is true and the file exists, a `.old` copy is kept, as
///   the original did.
/// * The created document is `<?xml version="1.0"?>` followed by the empty root
///   element. Subsequent helpers can then add children.
pub fn create_xml_file(path: &Path, root: &str, overwrite: bool) -> Result<(), ResearchError> {
    if path.exists() {
        if !overwrite {
            return Err(ResearchError::AlreadyExists(path.to_path_buf()));
        }
        // `_XMLCREATEFILE` copies the existing file to `<path>.old` (it
        // appends the suffix; it does not replace the `.xml` extension).
        let mut old_name = path.as_os_str().to_os_string();
        old_name.push(".old");
        let old_path = PathBuf::from(old_name);
        fs::copy(path, &old_path).map_err(|source| io_error(&old_path, source))?;
    }
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|source| io_error(parent, source))?;
    }
    let bytes = format!("<?xml version=\"1.0\"?>\r\n<{root} />");
    write_atomic(path, bytes.as_bytes())?;
    Ok(())
}

/// `_LVGETSELTEXT` (source 70569–70577): text of the first selected list row
/// in column `sub`.
///
/// The legacy helper concatenated all selected indices with `|` and used the
/// first; single-selection is the only behaviour used by the callers. An
/// unselected/out-of-range row or column returns `""`.
pub fn lv_get_sel_text(row: Option<&[String]>, sub: usize) -> String {
    row.and_then(|columns| columns.get(sub))
        .cloned()
        .unwrap_or_default()
}

/// `_LVGETSELINDEX` (source 70578–70585): first selected list index.
///
/// The original returned `""` when nothing was selected; Rust returns
/// `Option<usize>`.
pub fn lv_get_sel_index(selected: Option<usize>) -> Option<usize> {
    selected
}

// ---------------------------------------------------------------------------
// Layout and file resolution
// ---------------------------------------------------------------------------

/// Paths used by the research editor.
///
/// `app_dir` is the extracted ModTool directory (the AutoIt `@ScriptDir`);
/// `work_dir` is `Temp/Research` and can be redirected for tests while the
/// read-only source tree stays in place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResearchLayout {
    app_dir: PathBuf,
    work_dir: PathBuf,
    editor_files: PathBuf,
    new_mods_dir: PathBuf,
    sorter_prefix: String,
}

impl ResearchLayout {
    /// Build the layout from an explicit working directory; sources are read
    /// from `<app_dir>/EditorFiles`.
    pub fn new(app_dir: impl Into<PathBuf>, work_dir: impl Into<PathBuf>) -> Self {
        let app_dir = app_dir.into();
        Self {
            editor_files: app_dir.join("EditorFiles"),
            new_mods_dir: app_dir.join("new_mods"),
            app_dir,
            work_dir: work_dir.into(),
            sorter_prefix: "_".to_owned(),
        }
    }

    /// Standard layout: `work_dir = <app_dir>/Temp/Research`.
    pub fn from_app_root(app_dir: impl Into<PathBuf>) -> Self {
        let app_dir = app_dir.into();
        let work_dir = app_dir.join("Temp").join(RESEARCH_WORK_DIR_NAME);
        Self::new(app_dir, work_dir)
    }

    /// Override the `EditorFiles` source directory.
    pub fn with_editor_files(mut self, editor_files: impl Into<PathBuf>) -> Self {
        self.editor_files = editor_files.into();
        self
    }

    /// Override the `new_mods` package directory.
    pub fn with_new_mods_dir(mut self, new_mods_dir: impl Into<PathBuf>) -> Self {
        self.new_mods_dir = new_mods_dir.into();
        self
    }

    /// Override `SORTER()` (`"_"` when ModTool mods sort first, else `""`).
    pub fn with_sorter(mut self, sorter_prefix: impl Into<String>) -> Self {
        self.sorter_prefix = sorter_prefix.into();
        self
    }

    /// Extracted ModTool directory (`@ScriptDir`).
    pub fn app_dir(&self) -> &Path {
        &self.app_dir
    }

    /// Working directory (`Temp/Research`).
    pub fn work_dir(&self) -> &Path {
        &self.work_dir
    }

    /// `EditorFiles` directory (`$G_APPDIR`).
    pub fn editor_files(&self) -> &Path {
        &self.editor_files
    }

    /// `new_mods` directory.
    pub fn new_mods_dir(&self) -> &Path {
        &self.new_mods_dir
    }

    /// `SORTER()` prefix.
    pub fn sorter_prefix(&self) -> &str {
        &self.sorter_prefix
    }

    /// `res/` directory (`$APPRES`).
    pub fn res_dir(&self) -> PathBuf {
        self.app_dir.join("res")
    }

    /// `Temp/Research` is safe to remove recursively only when it is a real
    /// subdirectory that does not coincide with the app/source tree.
    fn validate_work_dir(&self) -> Result<(), ResearchError> {
        if self.work_dir.as_os_str().is_empty()
            || self.work_dir.parent().is_none()
            || self.work_dir == self.app_dir
            || self.work_dir == self.editor_files
            || self.work_dir == self.new_mods_dir
        {
            return Err(ResearchError::Invalid(format!(
                "refusing to use unsafe research work directory {}",
                self.work_dir.display()
            )));
        }
        Ok(())
    }
}

/// `_GETRESEARCHSOURCEFILE` (source 69943–69949): the source *directory* whose
/// `*.xml` files `RESTORERESEARCH` copies. The legacy function returned
/// `...\Godlike\*.xml` / `...\GodlikeBonus\*.xml`; callers enumerate `*.xml`
/// here instead of embedding a wildcard in a path.
pub fn get_research_source_file(layout: &ResearchLayout, bonus_mods: bool) -> PathBuf {
    let dir = if bonus_mods {
        "GodlikeBonus"
    } else {
        "Godlike"
    };
    layout.editor_files().join(dir)
}

/// Resolve the first `<prefix>*.xml` file in `dir` (the legacy
/// `FILEFULLNAME($APPTEMP & "Research\" & $GUID & "*.xml")`). Deterministic
/// (case-insensitive name order) and `Ok(None)` when the directory is absent.
pub fn resolve_research_file(dir: &Path, prefix: &str) -> Result<Option<PathBuf>, ResearchError> {
    if !dir.is_dir() {
        return Ok(None);
    }
    let matches = find_prefixed_xml(dir, prefix)?;
    Ok(matches.into_iter().next())
}

/// Resolve the working `ResearchFeature` asset (`120244*.xml`).
pub fn find_research_feature_file(
    layout: &ResearchLayout,
) -> Result<Option<PathBuf>, ResearchError> {
    resolve_research_file(layout.work_dir(), RESEARCH_FEATURE_GUID)
}

/// Resolve the working Research Center asset (`118940*.xml`).
pub fn find_research_center_file(
    layout: &ResearchLayout,
) -> Result<Option<PathBuf>, ResearchError> {
    resolve_research_file(layout.work_dir(), RESEARCH_CENTER_GUID)
}

/// Resolve a Godlike item asset by GUID.
pub fn find_godlike_file(
    layout: &ResearchLayout,
    guid: &str,
) -> Result<Option<PathBuf>, ResearchError> {
    resolve_research_file(layout.work_dir(), guid)
}

/// Resolve a `ProgressBalancing` asset by GUID.
pub fn find_balance_file(
    layout: &ResearchLayout,
    guid: &str,
) -> Result<Option<PathBuf>, ResearchError> {
    resolve_research_file(layout.work_dir(), guid)
}

fn absolute_limit_value(document: &Document) -> Result<Option<String>, ResearchError> {
    xml_select_value(document, "//ProgressBalancing/AbsoluteLimit")
}

/// Parse a millisecond value from XML text the way AutoIt's numeric `Int`
/// conversion does; malformed text becomes `0`.
fn xml_millis(text: &str) -> i64 {
    autoit_int(text)
}

// ---------------------------------------------------------------------------
// RESTORERESEARCH (69928–69942)
// ---------------------------------------------------------------------------

/// Result of [`restore_research`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RestoreReport {
    /// `$FORCE` used.
    pub force: bool,
    /// Directory that was restored into.
    pub work_dir: PathBuf,
    /// `EditorFiles/Godlike*` directory used.
    pub source_dir: PathBuf,
    /// XML files copied (absolute destination paths).
    pub copied_files: Vec<PathBuf>,
    /// Files skipped because they already existed and `force` was false.
    pub skipped_existing: Vec<PathBuf>,
    /// Non-fatal problems (missing source directories/files).
    pub warnings: Vec<String>,
}

fn copy_xml_dir(
    source_dir: &Path,
    destination_dir: &Path,
    force: bool,
    report: &mut RestoreReport,
) -> Result<(), ResearchError> {
    if !source_dir.is_dir() {
        report.warnings.push(format!(
            "source directory not found: {}",
            source_dir.display()
        ));
        return Ok(());
    }
    fs::create_dir_all(destination_dir).map_err(|source| io_error(destination_dir, source))?;
    let mut files: Vec<PathBuf> = fs::read_dir(source_dir)
        .map_err(|source| io_error(source_dir, source))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("xml"))
        })
        .collect();
    files.sort_by_key(|path| {
        path.file_name()
            .map(|name| name.to_string_lossy().to_ascii_lowercase())
    });
    for file in files {
        let Some(name) = file.file_name() else {
            continue;
        };
        let destination = destination_dir.join(name);
        if destination.exists() && !force {
            report.skipped_existing.push(destination);
            continue;
        }
        fs::copy(&file, &destination).map_err(|source| io_error(&destination, source))?;
        report.copied_files.push(destination);
    }
    Ok(())
}

/// `RESTORERESEARCH($FORCE = 1)` (source 69928–69942): repopulate the working
/// directory from the bundled editor files.
///
/// * `force == true` removes the working directory first (like `DirRemove(...,
///   1)`), then copies `Godlike`/`GodlikeBonus/*.xml`,
///   `ProgressBalancing/*.xml`, `ResearchFeature/*.xml` and
///   `ResearchFeature/data/`.
/// * `force == false` keeps existing files (the legacy `FileCopy` overwrite
///   flag `0`); the `data/` tree is always merged/overwritten (`DirCopy(...,
///   1)` semantics).
///
/// The trigger defaults set by the AutoIt function are returned by
/// [`default_research_trigger_state`] and applied by
/// [`ResearchEditor::restore`]; this function is pure file IO.
pub fn restore_research(
    layout: &ResearchLayout,
    bonus_mods: bool,
    force: bool,
) -> Result<RestoreReport, ResearchError> {
    layout.validate_work_dir()?;
    if force && layout.work_dir().exists() {
        fs::remove_dir_all(layout.work_dir())
            .map_err(|source| io_error(layout.work_dir(), source))?;
    }
    fs::create_dir_all(layout.work_dir()).map_err(|source| io_error(layout.work_dir(), source))?;

    let source_dir = get_research_source_file(layout, bonus_mods);
    let mut report = RestoreReport {
        force,
        work_dir: layout.work_dir().to_path_buf(),
        source_dir: source_dir.clone(),
        ..RestoreReport::default()
    };
    copy_xml_dir(&source_dir, layout.work_dir(), force, &mut report)?;
    copy_xml_dir(
        &layout.editor_files().join("ProgressBalancing"),
        layout.work_dir(),
        force,
        &mut report,
    )?;
    let research_feature = layout.editor_files().join("ResearchFeature");
    copy_xml_dir(&research_feature, layout.work_dir(), force, &mut report)?;

    let data_source = research_feature.join("data");
    if data_source.is_dir() {
        let data_destination = layout.work_dir().join("data");
        let copied =
            modtool_tools::common::copy_tree(&data_source, &data_destination, false, true)?;
        report.warnings.extend(copied.warnings);
    } else {
        report.warnings.push(format!(
            "ResearchFeature/data not found: {}",
            data_source.display()
        ));
    }
    Ok(report)
}

// ---------------------------------------------------------------------------
// UPDATERESEARCH (70332–70431)
// ---------------------------------------------------------------------------

/// Result of [`update_research_state`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpdateReport {
    /// Working directory read.
    pub work_dir: PathBuf,
    /// `ResearchFeature` asset used.
    pub feature_file: PathBuf,
    /// Research Center asset, when present.
    pub center_file: Option<PathBuf>,
    /// Trigger file read, when present.
    pub trigger_file: Option<PathBuf>,
    /// `true` when UPDATERESEARCH had to call RESTORERESEARCH first because the
    /// feature file was missing.
    pub restored: bool,
    /// Godlike item assets found and loaded.
    pub loaded_godlikes: Vec<String>,
    /// Godlike item GUIDs whose asset file is missing.
    pub missing_godlikes: Vec<String>,
    /// Non-fatal problems (missing files/elements, trigger parse errors).
    pub warnings: Vec<String>,
}

fn apply_limit_from_balance_file(
    layout: &ResearchLayout,
    cost: &mut CraftingCost,
    balancing_guid: &str,
    warnings: &mut Vec<String>,
) -> Result<(), ResearchError> {
    cost.balancing_guid = balancing_guid.to_owned();
    cost.max_points_cost.clear();
    if balancing_guid.trim().is_empty() {
        return Ok(());
    }
    match find_balance_file(layout, balancing_guid)? {
        Some(path) => {
            let document = read_document(&path)?;
            cost.max_points_cost = absolute_limit_value(&document)?.unwrap_or_default();
        }
        None => warnings.push(format!(
            "ProgressBalancing asset for GUID {balancing_guid} not found in {}",
            layout.work_dir().display()
        )),
    }
    Ok(())
}

/// `UPDATERESEARCH($VERBOSE = 0)` (source 70332–70431): read the working XML
/// files into `data`.
///
/// If the `ResearchFeature` asset is missing, `RESTORERESEARCH()` is executed
/// first (with the current bonus flag), exactly like the original.
///
/// Unlike the original, a missing Godlike asset clears that row and a missing
/// `ResearchCostConfig` clears the stale balancing GUID and limit; both cases
/// are recorded in [`UpdateReport::warnings`].
pub fn update_research_state(
    layout: &ResearchLayout,
    bonus_mods: bool,
    data: &mut ResearchData,
) -> Result<UpdateReport, ResearchError> {
    let mut report = UpdateReport {
        work_dir: layout.work_dir().to_path_buf(),
        ..UpdateReport::default()
    };
    let feature_file = match find_research_feature_file(layout)? {
        Some(file) => file,
        None => {
            restore_research(layout, bonus_mods, true)?;
            report.restored = true;
            report
                .warnings
                .push("ResearchFeature asset was missing; working set restored".to_owned());
            find_research_feature_file(layout)?.ok_or_else(|| {
                ResearchError::MissingFile(layout.work_dir().join(RESEARCH_FEATURE_FILE))
            })?
        }
    };
    report.feature_file = feature_file.clone();

    let feature = read_document(&feature_file)?;
    if let Some(value) = xml_select_value(&feature, "//ResearchFeature/ResearchPopulation")? {
        data.research_population = value;
    }
    if let Some(value) = xml_select_value(&feature, "//ResearchFeature/ItemCraftingWorkforce")? {
        data.item_crafting_workforce = value;
    }

    for quality in Quality::ALL {
        let name = quality.config_name();
        let cost = data.quality_mut(quality);
        let min_amount = xml_select_value(
            &feature,
            &format!("//ItemCraftingConfig/{name}/MinimumWorkforceAmount"),
        )?;
        if let Some(value) = min_amount {
            cost.min_workforce = value;
        }
        let min_time = xml_select_value(
            &feature,
            &format!("//ItemCraftingConfig/{name}/MinimumWorkforceTime"),
        )?;
        if let Some(value) = min_time {
            cost.min_time = TimeValue::from_millis(xml_millis(&value));
        }
        let max_amount = xml_select_value(
            &feature,
            &format!("//ItemCraftingConfig/{name}/MaximumWorkforceAmount"),
        )?;
        if let Some(value) = max_amount {
            cost.max_workforce = value;
        }
        let max_time = xml_select_value(
            &feature,
            &format!("//ItemCraftingConfig/{name}/MaximumWorkforceTime"),
        )?;
        if let Some(value) = max_time {
            cost.max_time = TimeValue::from_millis(xml_millis(&value));
        }
        let research_cost = xml_select_value(
            &feature,
            &format!("//ItemCraftingConfig/{name}/ResearchCostConfig"),
        )?;
        match research_cost {
            Some(guid) => {
                cost.max_points_cost_cleared = false;
                apply_limit_from_balance_file(layout, cost, guid.trim(), &mut report.warnings)?
            }
            None => {
                // Fix: do not keep a balancing GUID/limit from a previous load.
                cost.balancing_guid.clear();
                cost.max_points_cost.clear();
                cost.max_points_cost_cleared = false;
                report.warnings.push(format!(
                    "ResearchCostConfig missing for quality {name} in {}",
                    feature_file.display()
                ));
            }
        }
    }

    for index in 0..data.godlikes.len() {
        let guid = data.godlikes[index].guid.clone();
        let Some(path) = find_godlike_file(layout, &guid)? else {
            // Fix: clear the row instead of silently keeping stale values.
            let static_balance = GODLIKE_BALANCE_GUIDS.get(index).copied().unwrap_or("");
            data.godlikes[index] = GodlikeCost::new(&guid, static_balance);
            report.missing_godlikes.push(guid.clone());
            report
                .warnings
                .push(format!("Godlike asset for GUID {guid} not found"));
            continue;
        };
        report.loaded_godlikes.push(guid.clone());
        let document = read_document(&path)?;
        let cost = &mut data.godlikes[index].cost;
        cost.max_points_cost_cleared = false;
        if let Some(value) = xml_select_value(&document, "//CraftingConfig/MinimumWorkforceAmount")?
        {
            cost.min_workforce = value;
        }
        if let Some(value) = xml_select_value(&document, "//CraftingConfig/MinimumWorkforceTime")? {
            cost.min_time = TimeValue::from_millis(xml_millis(&value));
        }
        if let Some(value) = xml_select_value(&document, "//CraftingConfig/MaximumWorkforceAmount")?
        {
            cost.max_workforce = value;
        }
        if let Some(value) = xml_select_value(&document, "//CraftingConfig/MaximumWorkforceTime")? {
            cost.max_time = TimeValue::from_millis(xml_millis(&value));
        }
        if let Some(guid) = xml_select_value(&document, "//Godlike/CraftingCostBalancing")? {
            apply_limit_from_balance_file(layout, cost, guid.trim(), &mut report.warnings)?;
        } else {
            report.warnings.push(format!(
                "CraftingCostBalancing missing in Godlike asset {guid}"
            ));
        }
    }

    let trigger_file = layout.work_dir().join(RESEARCH_TRIGGER_FILE);
    if trigger_file.is_file() {
        match read_trigger_state_file(&trigger_file) {
            Ok(parsed) => {
                parsed.apply_to(&mut data.trigger_state);
                report.trigger_file = Some(trigger_file);
            }
            Err(error) => report.warnings.push(format!(
                "could not read trigger file {}: {error}",
                trigger_file.display()
            )),
        }
    }
    report.center_file = find_research_center_file(layout)?;
    Ok(report)
}

// ---------------------------------------------------------------------------
// SAVERESEARCH (70246–70331)
// ---------------------------------------------------------------------------

/// Result of [`save_research_data`] / [`ResearchEditor::save_research`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SaveReport {
    /// Working directory written.
    pub work_dir: PathBuf,
    /// `ResearchFeature` asset updated.
    pub feature_file: PathBuf,
    /// Research Center asset updated, when present.
    pub center_file: Option<PathBuf>,
    /// Godlike assets updated.
    pub updated_godlike_files: Vec<PathBuf>,
    /// `ProgressBalancing` assets updated or cleared.
    pub updated_balance_files: Vec<PathBuf>,
    /// Number of workforce fields written into the feature asset.
    pub fields_written: usize,
    /// Generated trigger file, when trigger persistence is enabled.
    pub trigger_file: Option<PathBuf>,
    /// Trigger cache file, when trigger persistence is enabled.
    pub trigger_cache_file: Option<PathBuf>,
    /// Non-fatal problems.
    pub warnings: Vec<String>,
}

/// Write (or delete) `ProgressBalancing/AbsoluteLimit` in one balance asset.
///
/// * Positive values are written as given (AutoIt wrote the raw text).
/// * A non-positive value explicitly entered by the user
///   ([`CraftingCost::max_points_cost_cleared`]) removes every `AbsoluteLimit`
///   node. This is the documented fix for the legacy code, which left the
///   previous limit in place.
/// * An untouched empty value leaves the balancing asset completely alone,
///   preserving the legacy behavior (important when `SAVERESEARCH` forces a
///   different `CraftingCostBalancing` asset, which may carry its own limit).
///
/// Returns `true` when the file content changed and was saved.
fn update_absolute_limit(
    layout: &ResearchLayout,
    balancing_guid: &str,
    limit: &str,
    cleared: bool,
    report: &mut SaveReport,
) -> Result<(), ResearchError> {
    let guid = balancing_guid.trim();
    if guid.is_empty() {
        return Ok(());
    }
    let write_value = autoit_int(limit) > 0;
    if !write_value && !cleared {
        return Ok(());
    }
    let Some(path) = find_balance_file(layout, guid)? else {
        report.warnings.push(format!(
            "ProgressBalancing asset for GUID {guid} not found; limit {limit:?} not saved"
        ));
        return Ok(());
    };
    let mut document = read_document(&path)?;
    let parents = xpath_nodes(&document, "//ProgressBalancing")?;
    if parents.is_empty() {
        report.warnings.push(format!(
            "ProgressBalancing element missing in {}",
            path.display()
        ));
        return Ok(());
    }
    let had_limit = !xpath_nodes(&document, "//ProgressBalancing/AbsoluteLimit")?.is_empty();
    xml_delete_nodes(&mut document, "//ProgressBalancing/AbsoluteLimit")?;
    if write_value {
        for parent in parents {
            let node = document.new_element("AbsoluteLimit")?;
            document.set_text_content(node, limit.trim())?;
            document.append_child(parent, node)?;
        }
    }
    if write_value || had_limit {
        save_pretty(&document, &path)?;
        report.updated_balance_files.push(path);
    }
    Ok(())
}

fn replace_feature_quality_fields(
    document: &mut Document,
    quality: Quality,
    cost: &CraftingCost,
) -> Result<usize, ResearchError> {
    let name = quality.config_name();
    let parent_xpath = format!("//ItemCraftingConfig/{name}");
    let parents = xpath_nodes(document, &parent_xpath)?;
    if parents.is_empty() {
        return Ok(0);
    }
    let values: [(&str, String); 4] = [
        ("MinimumWorkforceAmount", cost.min_workforce.clone()),
        ("MinimumWorkforceTime", cost.min_time.millis().to_string()),
        ("MaximumWorkforceAmount", cost.max_workforce.clone()),
        ("MaximumWorkforceTime", cost.max_time.millis().to_string()),
    ];
    let mut written = 0usize;
    for (field, value) in values {
        let field_xpath = format!("{parent_xpath}/{field}");
        xml_delete_nodes(document, &field_xpath)?;
        for parent in &parents {
            let node = document.new_element(field)?;
            if !value.is_empty() {
                document.set_text_content(node, &value)?;
            }
            document.append_child(*parent, node)?;
        }
        written += 1;
    }
    Ok(written)
}

fn update_godlike_asset(
    layout: &ResearchLayout,
    data: &mut ResearchData,
    index: usize,
    report: &mut SaveReport,
) -> Result<(), ResearchError> {
    let guid = data.godlikes[index].guid.clone();
    let static_balance = GODLIKE_BALANCE_GUIDS
        .get(index)
        .copied()
        .unwrap_or_default()
        .to_owned();
    let cost = &mut data.godlikes[index].cost;
    // SAVERESEARCH wrote GODLIKEBALANCEGUIDS[$Q] unconditionally; keep the
    // in-memory row in sync with that forced value.
    cost.balancing_guid = static_balance.clone();
    if let Some(path) = find_godlike_file(layout, &guid)? {
        let mut document = read_document(&path)?;
        let godlike_parents = xpath_nodes(&document, "//Godlike")?;
        let crafting_parents = xpath_nodes(&document, "//CraftingConfig")?;
        if godlike_parents.is_empty() || crafting_parents.is_empty() {
            report.warnings.push(format!(
                "Godlike asset {guid} lacks Godlike/CraftingConfig; not updated"
            ));
        } else {
            xml_delete_nodes(&mut document, "//Godlike/CraftingCostBalancing")?;
            for parent in godlike_parents {
                let node = document.new_element("CraftingCostBalancing")?;
                document.set_text_content(node, &static_balance)?;
                document.append_child(parent, node)?;
            }
            let values: [(&str, String); 4] = [
                ("MinimumWorkforceAmount", cost.min_workforce.clone()),
                ("MinimumWorkforceTime", cost.min_time.millis().to_string()),
                ("MaximumWorkforceAmount", cost.max_workforce.clone()),
                ("MaximumWorkforceTime", cost.max_time.millis().to_string()),
            ];
            for (field, value) in values {
                xml_delete_nodes(&mut document, &format!("//CraftingConfig/{field}"))?;
                for parent in &crafting_parents {
                    let node = document.new_element(field)?;
                    if !value.is_empty() {
                        document.set_text_content(node, &value)?;
                    }
                    document.append_child(*parent, node)?;
                }
            }
            save_pretty(&document, &path)?;
            report.updated_godlike_files.push(path);
        }
    } else {
        report.warnings.push(format!(
            "Godlike asset for GUID {guid} not found; not updated"
        ));
    }
    update_absolute_limit(
        layout,
        &static_balance,
        &cost.max_points_cost,
        cost.max_points_cost_cleared,
        report,
    )
}

/// `SAVERESEARCH` (source 70246–70331): write the workforce configuration into
/// the working ResearchFeature, Godlike, ProgressBalancing and Research Center
/// assets.
///
/// The trigger half of the original (`MODCREATETRIGGER` +
/// `SAVETRIGGERS("118940", 1)`) is performed by
/// [`ResearchEditor::save_research`]; this function handles all research data
/// files. It uses the pretty serializer for every rewritten file (the original
/// ran `BEAUTIFYXML` on the feature, Godlike and limit files and saved the
/// center/feature files through MSXML).
pub fn save_research_data(
    layout: &ResearchLayout,
    data: &mut ResearchData,
) -> Result<SaveReport, ResearchError> {
    layout.validate_work_dir()?;
    fs::create_dir_all(layout.work_dir()).map_err(|source| io_error(layout.work_dir(), source))?;
    let mut report = SaveReport {
        work_dir: layout.work_dir().to_path_buf(),
        ..SaveReport::default()
    };
    let feature_file = find_research_feature_file(layout)?
        .ok_or_else(|| ResearchError::MissingFile(layout.work_dir().join(RESEARCH_FEATURE_FILE)))?;
    report.feature_file = feature_file.clone();

    // 1. Research Center maintenance item.
    if let Some(center_file) = find_research_center_file(layout)? {
        let mut document = read_document(&center_file)?;
        let maintenance_parents = xpath_nodes(&document, "//Maintenance")?;
        if maintenance_parents.is_empty() {
            report.warnings.push(format!(
                "Maintenance element missing in {}; crafting workforce maintenance not written",
                center_file.display()
            ));
        } else {
            xml_delete_nodes(&mut document, "//Maintenance/Maintenances")?;
            for parent in maintenance_parents {
                let maintenances = document.new_element("Maintenances")?;
                let item = document.new_element("Item")?;
                let product = document.new_element("Product")?;
                if !data.item_crafting_workforce.is_empty() {
                    document.set_text_content(product, &data.item_crafting_workforce)?;
                }
                document.append_child(item, product)?;
                document.append_child(maintenances, item)?;
                document.append_child(parent, maintenances)?;
            }
            save_pretty(&document, &center_file)?;
            report.center_file = Some(center_file);
        }
    } else {
        report.warnings.push(format!(
            "Research Center asset missing in {}",
            layout.work_dir().display()
        ));
    }

    // 2. ResearchFeature ItemCraftingConfig per quality.
    let mut feature = read_document(&feature_file)?;
    for quality in Quality::ALL {
        let cost = data.quality(quality).clone();
        let written = replace_feature_quality_fields(&mut feature, quality, &cost)?;
        if written == 0 {
            report.warnings.push(format!(
                "ItemCraftingConfig/{} missing in {}; quality not updated",
                quality.config_name(),
                feature_file.display()
            ));
        } else {
            report.fields_written += written;
        }
    }
    save_pretty(&feature, &feature_file)?;

    // 3. Quality limits (ResearchCostConfig -> ProgressBalancing/AbsoluteLimit).
    for quality in Quality::ALL {
        let (balancing, limit, cleared) = {
            let cost = data.quality(quality);
            (
                cost.balancing_guid.clone(),
                cost.max_points_cost.clone(),
                cost.max_points_cost_cleared,
            )
        };
        update_absolute_limit(layout, &balancing, &limit, cleared, &mut report)?;
    }

    // 4. Each Godlike item and its forced balancing asset.
    for index in 0..data.godlikes.len() {
        update_godlike_asset(layout, data, index, &mut report)?;
    }
    Ok(report)
}

// ---------------------------------------------------------------------------
// LOADRESEARCH package import (69535–69547 + SEPMODLOAD 58796 / UNPACKMOD 69493)
// ---------------------------------------------------------------------------

/// Result of [`import_research_package`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportReport {
    /// Package directory name chosen (without the `_res_` prefix).
    pub package: String,
    /// Working directory that was replaced.
    pub work_dir: PathBuf,
    /// Asset wrapper XML files recreated from the package `assets.xml`.
    pub extracted_files: Vec<String>,
    /// Non-fatal problems.
    pub warnings: Vec<String>,
}

/// List the available `res_` packages in `new_mods` (`SEPMODLOAD` source
/// 58796–58808).
///
/// Directory names are `<sorter>res_<name>`; the returned names have the
/// prefix stripped, matching the `$CHOICES` quick-choice list. Order is
/// deterministic (case-insensitive name order).
pub fn list_research_packages(layout: &ResearchLayout) -> Result<Vec<String>, ResearchError> {
    let dir = layout.new_mods_dir();
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let prefix = format!("{}res_", layout.sorter_prefix());
    let mut names: Vec<String> = fs::read_dir(dir)
        .map_err(|source| io_error(dir, source))?
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name.starts_with(&prefix))
        .map(|name| name[prefix.len()..].to_owned())
        .filter(|name| !name.is_empty())
        .collect();
    names.sort_by_key(|name| name.to_ascii_lowercase());
    Ok(names)
}

fn validate_package_file_name(name: &str) -> Result<String, ResearchError> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains(':')
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains('\0')
    {
        return Err(ResearchError::Invalid(format!(
            "invalid file name in mod package: {name:?}"
        )));
    }
    Ok(trimmed.to_owned())
}

/// Split the packaged `assets.xml` produced by `PACKMOD` into per-asset
/// wrappers (`<!-- START name -->` … `<!-- END name -->`).
///
/// Returns `(file_name, file_bytes)` pairs; the bytes are the valid
/// `<?xml version="1.0"?>` + `<ModOps>` wrapper. Malformed marker blocks are an
/// error instead of silently truncating.
fn split_packaged_assets(lines: &[String]) -> Result<Vec<(String, Vec<u8>)>, ResearchError> {
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut index = 0usize;
    while index < lines.len() {
        let line = &lines[index];
        let Some(start) = line.find("<!-- START ") else {
            index += 1;
            continue;
        };
        let rest = &line[start + "<!-- START ".len()..];
        let name_part = rest.split("-->").next().unwrap_or("");
        let name = validate_package_file_name(name_part)?;
        index += 1;
        let mut body: Vec<String> = Vec::new();
        let mut closed = false;
        while index < lines.len() {
            let current = &lines[index];
            if current.contains("<!-- END ") {
                closed = true;
                index += 1;
                break;
            }
            if !current.contains("<ModOps>")
                && !current.contains("</ModOps>")
                && !current.contains("<?xml version")
            {
                body.push(current.clone());
            }
            index += 1;
        }
        if !closed {
            return Err(ResearchError::Invalid(format!(
                "unterminated package block for {name}"
            )));
        }
        let mut content = String::new();
        content.push_str("<?xml version=\"1.0\"?>\r\n<ModOps>\r\n");
        for body_line in &body {
            content.push_str(body_line);
            content.push_str("\r\n");
        }
        content.push_str("</ModOps>\r\n");
        files.push((name, content.into_bytes()));
    }
    Ok(files)
}

/// `UNPACKMOD` (source 69493–69527) for a research package plus the
/// `LOADRESEARCH` data part: replace the working directory with the packaged
/// `data/` tree and recreate each per-asset XML wrapper from `assets.xml`.
///
/// The package is fully parsed and validated before the existing working
/// directory is touched (the legacy code removed it first, then discovered a
/// missing `assets.xml`). `assets.xml` itself is removed from the working copy,
/// as in the original.
pub fn import_research_package(
    layout: &ResearchLayout,
    package: &str,
) -> Result<ImportReport, ResearchError> {
    layout.validate_work_dir()?;
    let package_name = package.trim();
    if package_name.is_empty()
        || package_name.contains('/')
        || package_name.contains('\\')
        || package_name == "."
        || package_name == ".."
    {
        return Err(ResearchError::Invalid(format!(
            "invalid package name: {package:?}"
        )));
    }
    let package_dir = layout
        .new_mods_dir()
        .join(format!("{}res_{package_name}", layout.sorter_prefix()));
    if !package_dir.is_dir() {
        return Err(ResearchError::MissingFile(package_dir));
    }
    let package_assets = package_dir.join("data/config/export/main/asset/assets.xml");
    if !package_assets.is_file() {
        return Err(ResearchError::MissingFile(package_assets));
    }
    let package_data = package_dir.join("data");
    if !package_data.is_dir() {
        return Err(ResearchError::MissingFile(package_data));
    }
    // AutoIt `FileWriteLine` wrote packages in the Windows ANSI code page;
    // newer packages are UTF-8. Decode UTF-8 first and fall back to a
    // byte-preserving Latin-1/CP1252 approximation instead of failing on a
    // legacy package with umlauts.
    let package_bytes =
        fs::read(&package_assets).map_err(|source| io_error(&package_assets, source))?;
    let package_text = match std::str::from_utf8(&package_bytes) {
        Ok(text) => text.to_owned(),
        Err(_) => package_bytes.iter().map(|byte| char::from(*byte)).collect(),
    };
    let lines = read_csharp_lines(&package_text);
    let extracted = split_packaged_assets(&lines)?;

    // Everything is validated; now replace the working set.
    if layout.work_dir().exists() {
        fs::remove_dir_all(layout.work_dir())
            .map_err(|source| io_error(layout.work_dir(), source))?;
    }
    fs::create_dir_all(layout.work_dir()).map_err(|source| io_error(layout.work_dir(), source))?;
    let destination_data = layout.work_dir().join("data");
    let copy = modtool_tools::common::copy_tree(&package_data, &destination_data, false, true)?;

    let mut report = ImportReport {
        package: package_name.to_owned(),
        work_dir: layout.work_dir().to_path_buf(),
        extracted_files: Vec::new(),
        warnings: copy.warnings,
    };
    for (name, bytes) in extracted {
        let path = layout.work_dir().join(&name);
        // Beautify each recreated wrapper, matching UNPACKMOD's BEAUTIFYXML
        // call. Parse first so a malformed wrapper is reported rather than
        // written.
        let document = modtool_core::asset_xml::Document::parse_bytes(&bytes).map_err(|error| {
            ResearchError::Invalid(format!("invalid package XML for {name}: {error}"))
        })?;
        save_pretty(&document, &path)?;
        report.extracted_files.push(name);
    }
    let copied_assets = destination_data.join("config/export/main/asset/assets.xml");
    if copied_assets.exists() {
        fs::remove_file(&copied_assets).map_err(|source| io_error(&copied_assets, source))?;
    }
    Ok(report)
}

/// Prepare the `res_` package name used by the Research Export MOD button
/// (source 70220–70241).
///
/// `CLEANSTRING` is applied; a non-empty name without the `res_` prefix gets
/// it; an empty cleaned name returns `None` (the original showed the dialog
/// again). `PACKMOD`, `CREATEMODTAG` and `AUTOINSTALL` are performed by
/// `modtool-gui::research_app` (`packaging::package_mod` + `ModStore`).
pub fn research_export_name(raw: &str) -> Option<String> {
    let cleaned = clean_string(raw);
    if cleaned.is_empty() {
        return None;
    }
    if cleaned.starts_with("res_") {
        Some(cleaned)
    } else {
        Some(format!("res_{cleaned}"))
    }
}

// ---------------------------------------------------------------------------
// ResearchEditor controller
// ---------------------------------------------------------------------------

fn read_cached_trigger_state(
    layout: &ResearchLayout,
) -> Result<Option<TriggerState>, ResearchError> {
    let store = TriggerCacheStore::new(layout.editor_files());
    let restored = store.load_state(Guid::new(118_940))?;
    Ok(restored.map(|restore| restore.state))
}

/// Result of toggling the "Bonus Mods" checkbox.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BonusToggleReport {
    /// `$G_BONUS_MOD_RESEARCH` after the toggle.
    pub enabled: bool,
    /// Bonus files copied into the working directory (when enabling).
    pub copied_files: Vec<PathBuf>,
    /// Files deleted from the working directory (when disabling).
    pub removed_files: Vec<PathBuf>,
    /// Number of list rows after the refresh.
    pub list_rows: usize,
    /// Non-fatal problems.
    pub warnings: Vec<String>,
}

/// GUI-ready controller for the Research / GODLIKE editor.
///
/// It owns the working state modelled by `GODLIKEMM` and the `CREATERESEARCHGUI`
/// button handlers. Every method returns data or a structured error; the GUI
/// is responsible for dialogs, widget state and painting.
///
/// Typical flow:
///
/// 1. [`ResearchEditor::open`] runs `RESTORERESEARCH(0)` (copying any missing
///    working files without deleting existing ones), loads the assets, seeds
///    the default trigger state, loads `118940` costs and selects the first
///    `Common` list row as `CREATERESEARCHGUI` does.
/// 2. `refresh_godlikes(&editor.names, editor.bonus_mods)` populates the list;
///    `editor.select(target)` fills the five edit fields.
/// 3. Buttons call [`ResearchEditor::save_selected`],
///    [`ResearchEditor::toggle_bonus_mods`],
///    [`ResearchEditor::set_research_population`],
///    [`ResearchEditor::set_crafting_population`],
///    [`ResearchEditor::restore`], [`ResearchEditor::load_mod`],
///    [`ResearchEditor::save_research`] and [`ResearchEditor::close`].
#[derive(Debug, Clone)]
pub struct ResearchEditor {
    /// Paths used for source reads and working writes.
    pub layout: ResearchLayout,
    /// Working research state (`GODLIKEMM`, populations, trigger state).
    pub data: ResearchData,
    /// `TEXTFORID`/`ICONFORID` dictionary used for labels.
    pub names: NameTable,
    /// Icon dictionary used by [`ResearchEditor::select`].
    pub icons: IconTable,
    /// `$G_BONUS_MOD_RESEARCH`.
    pub bonus_mods: bool,
    /// `$CBAUTOSAVE` (checked by default in `CREATERESEARCHGUI`).
    pub autosave: bool,
    /// `$BTSAVEGODLIKEAUTO_VAL` (0 = normal save writes time updates, 1 = auto).
    pub auto_save_selected: bool,
    /// Current five edit-field values.
    pub form: GodlikeForm,
    /// Current "save ticked values" checkboxes.
    pub checks: GodlikeChecks,
    /// Last selected list target.
    pub selected: Option<GodlikeTarget>,
    /// Standalone cost dialog state for the Research Center asset.
    pub costs: CostEditor,
    /// Guid registry used when the trigger half of `SAVERESEARCH` runs.
    pub trigger_registry: GuidRegistry,
    /// Options for the generated Research Institute trigger.
    pub trigger_options: TriggerCreateOptions,
    /// `TEXTFORID` names for trigger comments.
    pub trigger_names: TriggerNames,
    /// Generate `ResearchInstituteTrigger.xml` and the trigger cache on save.
    pub persist_triggers: bool,
    /// Report of the last load/refresh.
    pub last_update: Option<UpdateReport>,
}

impl ResearchEditor {
    /// Build an editor over `layout` with the given name dictionary and bonus
    /// flag. No files are read until [`ResearchEditor::open`]/[`reload`].
    ///
    /// Trigger persistence is enabled by default with an empty
    /// [`GuidRegistry`]; use [`ResearchEditor::with_trigger_support`] to seed
    /// the registry and provide trigger names/options.
    pub fn new(layout: ResearchLayout, names: NameTable, bonus_mods: bool) -> Self {
        Self {
            layout,
            data: ResearchData::default(),
            names,
            icons: IconTable::default(),
            bonus_mods,
            autosave: true,
            auto_save_selected: false,
            form: GodlikeForm::default(),
            checks: GodlikeChecks::ALL,
            selected: None,
            costs: CostEditor::default(),
            trigger_registry: GuidRegistry::new(),
            trigger_options: TriggerCreateOptions::default(),
            trigger_names: TriggerNames::new(),
            persist_triggers: true,
            last_update: None,
        }
    }

    /// Open and load the editor.
    pub fn open(
        layout: ResearchLayout,
        names: NameTable,
        bonus_mods: bool,
    ) -> Result<Self, ResearchError> {
        let mut editor = Self::new(layout, names, bonus_mods);
        // CREATERESEARCHGUI starts with RESTORERESEARCH(0): copy any missing
        // working files from EditorFiles without deleting existing ones.
        restore_research(&editor.layout, bonus_mods, false)?;
        editor.reload()?;
        // CREATERESEARCHGUI clicks the first Godlike list row (Common) and
        // runs UPDATEONERESEARCH(0) before entering the message loop.
        let _ = editor.select(&GodlikeTarget::Quality(Quality::Common));
        Ok(editor)
    }

    /// Configure the trigger half of `SAVERESEARCH`.
    pub fn with_trigger_support(
        mut self,
        registry: GuidRegistry,
        options: TriggerCreateOptions,
        names: TriggerNames,
    ) -> Self {
        self.trigger_registry = registry;
        self.trigger_options = options;
        self.trigger_names = names;
        self.persist_triggers = true;
        self
    }

    /// Disable generation of the trigger file/cache on save (only the research
    /// XML data files are written).
    pub fn without_trigger_persistence(mut self) -> Self {
        self.persist_triggers = false;
        self
    }

    /// `UPDATERESEARCH` (and the `FINDTRIGGERS` cache branch when the generated
    /// trigger file is absent): reload the working assets into `data` and load
    /// the standalone costs for the Research Center.
    pub fn reload(&mut self) -> Result<UpdateReport, ResearchError> {
        let mut report = update_research_state(&self.layout, self.bonus_mods, &mut self.data)?;
        if report.trigger_file.is_none() {
            match read_cached_trigger_state(&self.layout) {
                Ok(Some(state)) => self.data.trigger_state = state,
                Ok(None) => {}
                Err(error) => {
                    report
                        .warnings
                        .push(format!("could not read cached trigger state: {error}"));
                }
            }
        }
        self.selected = None;
        self.form = GodlikeForm::default();
        self.reload_costs_if_possible();
        self.last_update = Some(report.clone());
        Ok(report)
    }

    fn reload_costs_if_possible(&mut self) {
        match find_research_center_file(&self.layout) {
            Ok(Some(path)) => {
                let _ = self.costs.load(&path);
            }
            _ => {
                self.costs = CostEditor::default();
            }
        }
    }

    /// `XML_GET_COSTS` (source 68856–68880): reload the standalone cost slots
    /// from the current Research Center asset.
    pub fn reload_costs(&mut self) -> Result<Option<PathBuf>, ResearchError> {
        match find_research_center_file(&self.layout)? {
            Some(path) => {
                self.costs.load(&path)?;
                Ok(Some(path))
            }
            None => {
                self.costs = CostEditor::default();
                Ok(None)
            }
        }
    }

    /// `REFRESHGODLIKES`: list rows for the current dictionary and bonus flag.
    pub fn refresh_godlikes(&self) -> Vec<GodlikeListRow> {
        refresh_godlikes(&self.names, self.bonus_mods)
    }

    /// `UPDATEONERESEARCH`: select a list target and return its form data.
    pub fn select(&mut self, target: &GodlikeTarget) -> Result<GodlikeSelection, ResearchError> {
        let selection = update_one_research(&self.data, target, &self.names, &self.icons)?;
        self.selected = Some(target.clone());
        self.form = selection.form.clone();
        Ok(selection)
    }

    /// `SAVEONERESEARCH` for one target using the current form/checkbox state.
    pub fn save_one(
        &mut self,
        target: &GodlikeTarget,
        update: bool,
    ) -> Result<SavedGodlike, ResearchError> {
        let saved = save_one_research(&mut self.data, target, &self.form, self.checks, update)?;
        self.form = saved.form.clone();
        Ok(saved)
    }

    /// The "Save to selected" / auto-save handler (source 70138–70154): apply
    /// the current form to every ticked row, in list order.
    ///
    /// Targets are validated before any row is modified, so an unknown GUID
    /// cannot leave a half-applied batch.
    pub fn save_selected(
        &mut self,
        targets: &[GodlikeTarget],
        auto_mode: bool,
    ) -> Result<Vec<SavedGodlike>, ResearchError> {
        for target in targets {
            if self.data.target_cost(target).is_none() {
                return Err(ResearchError::UnknownTarget(target.key()));
            }
        }
        let update = !auto_mode;
        let mut saved = Vec::with_capacity(targets.len());
        for target in targets {
            saved.push(self.save_one(target, update)?);
        }
        Ok(saved)
    }

    /// `SAVEONERESEARCH($GUID, 1)` followed by the `UPDATEONERESEARCH` refresh:
    /// save one row and return its updated selection. Useful for the
    /// double-click / Ctrl+S handlers.
    pub fn save_and_select(
        &mut self,
        target: &GodlikeTarget,
        update: bool,
    ) -> Result<GodlikeSelection, ResearchError> {
        self.save_one(target, update)?;
        self.select(target)
    }

    /// `LOADRESEARCH`: import a `new_mods/<sorter>res_<name>` package into
    /// `Temp/Research` and reload the state. Returns the import and update
    /// reports.
    pub fn load_mod(
        &mut self,
        package: &str,
    ) -> Result<(ImportReport, UpdateReport), ResearchError> {
        let import = import_research_package(&self.layout, package)?;
        self.data = ResearchData::default();
        let update = self.reload()?;
        Ok((import, update))
    }

    /// `BTRESTORERESEARCH` handler (source 70190–70200): force-restore the
    /// working set, reset the trigger defaults and reload.
    pub fn restore(&mut self) -> Result<(RestoreReport, UpdateReport), ResearchError> {
        let restore = restore_research(&self.layout, self.bonus_mods, true)?;
        self.data = ResearchData::default();
        let update = self.reload()?;
        Ok((restore, update))
    }

    /// "Bonus Mods" checkbox handler (source 70158–70167): enable copies
    /// `GodlikeBonus/2000006*.xml` into the working directory, disable removes
    /// the matching working files, then UPDATERESEARCH/REFRESHGODLIKES.
    pub fn toggle_bonus_mods(&mut self, enabled: bool) -> Result<BonusToggleReport, ResearchError> {
        self.bonus_mods = enabled;
        let mut report = BonusToggleReport {
            enabled,
            ..BonusToggleReport::default()
        };
        if enabled {
            let source_dir = self.layout.editor_files().join("GodlikeBonus");
            if source_dir.is_dir() {
                fs::create_dir_all(self.layout.work_dir())
                    .map_err(|source| io_error(self.layout.work_dir(), source))?;
                let mut files: Vec<PathBuf> = fs::read_dir(&source_dir)
                    .map_err(|source| io_error(&source_dir, source))?
                    .filter_map(Result::ok)
                    .map(|entry| entry.path())
                    .filter(|path| path.is_file())
                    .filter(|path| {
                        path.file_name()
                            .and_then(|name| name.to_str())
                            .is_some_and(|name| {
                                name.starts_with(BONUS_MOD_FILE_PREFIX)
                                    && name.to_ascii_lowercase().ends_with(".xml")
                            })
                    })
                    .collect();
                files.sort();
                for file in files {
                    let Some(name) = file.file_name() else {
                        continue;
                    };
                    let destination = self.layout.work_dir().join(name);
                    if destination.exists() {
                        // FileCopy default (no overwrite) behaviour.
                        continue;
                    }
                    fs::copy(&file, &destination)
                        .map_err(|source| io_error(&destination, source))?;
                    report.copied_files.push(destination);
                }
            } else {
                report.warnings.push(format!(
                    "GodlikeBonus directory not found: {}",
                    source_dir.display()
                ));
            }
        } else {
            let work_dir = self.layout.work_dir().to_path_buf();
            if work_dir.is_dir() {
                let mut files: Vec<PathBuf> = fs::read_dir(&work_dir)
                    .map_err(|source| io_error(&work_dir, source))?
                    .filter_map(Result::ok)
                    .map(|entry| entry.path())
                    .filter(|path| path.is_file())
                    .filter(|path| {
                        path.file_name()
                            .and_then(|name| name.to_str())
                            .is_some_and(|name| {
                                name.starts_with(BONUS_MOD_FILE_PREFIX)
                                    && name.to_ascii_lowercase().ends_with(".xml")
                            })
                    })
                    .collect();
                files.sort();
                for file in files {
                    fs::remove_file(&file).map_err(|source| io_error(&file, source))?;
                    report.removed_files.push(file);
                }
            }
        }
        let update = self.reload()?;
        report.warnings.extend(update.warnings);
        report.list_rows = self.refresh_godlikes().len();
        Ok(report)
    }

    /// Write one population GUID into the `ResearchFeature` asset
    /// (`ResearchPopulation` or `ItemCraftingWorkforce`).
    fn set_research_feature_guid(
        &mut self,
        element: &str,
        guid: &str,
    ) -> Result<bool, ResearchError> {
        if guid.is_empty() {
            return Ok(false);
        }
        let feature_file = find_research_feature_file(&self.layout)?.ok_or_else(|| {
            ResearchError::MissingFile(self.layout.work_dir().join(RESEARCH_FEATURE_FILE))
        })?;
        let mut document = read_document(&feature_file)?;
        let parents = xpath_nodes(&document, "//ResearchFeature")?;
        if parents.is_empty() {
            return Err(ResearchError::NoMatch {
                xpath: "//ResearchFeature".to_owned(),
            });
        }
        xml_delete_nodes(&mut document, &format!("//ResearchFeature/{element}"))?;
        for parent in parents {
            let node = document.new_element(element)?;
            document.set_text_content(node, guid)?;
            document.append_child(parent, node)?;
        }
        save_pretty(&document, &feature_file)?;
        Ok(true)
    }

    /// `$BTRESEARCHPOPULATION` quick-load result handler (source 70170–70179):
    /// write `ResearchFeature/ResearchPopulation`.
    pub fn set_research_population(&mut self, guid: &str) -> Result<bool, ResearchError> {
        if !self.set_research_feature_guid("ResearchPopulation", guid)? {
            return Ok(false);
        }
        self.data.research_population = guid.to_owned();
        Ok(true)
    }

    /// `$BTCRAFTINGPOPULATION` quick-load result handler (source 70180–70189):
    /// write `ResearchFeature/ItemCraftingWorkforce`.
    pub fn set_crafting_population(&mut self, guid: &str) -> Result<bool, ResearchError> {
        if !self.set_research_feature_guid("ItemCraftingWorkforce", guid)? {
            return Ok(false);
        }
        self.data.item_crafting_workforce = guid.to_owned();
        Ok(true)
    }

    /// `SAVERESEARCH` including `MODCREATETRIGGER` and `SAVETRIGGERS`: write
    /// the data files and, when `persist_triggers` is enabled, generate
    /// `Temp/Research/ResearchInstituteTrigger.xml` and the
    /// `EditorFiles/_tTriggers/118940.xml` cache.
    ///
    /// Trigger failures are reported as warnings on the save report (the data
    /// files are still written); the caller can inspect them or disable trigger
    /// persistence with [`ResearchEditor::without_trigger_persistence`].
    pub fn save_research(&mut self) -> Result<SaveReport, ResearchError> {
        let mut report = save_research_data(&self.layout, &mut self.data)?;
        if self.persist_triggers {
            let trigger_path = self.layout.work_dir().join(RESEARCH_TRIGGER_FILE);
            let asset = Guid::new(
                RESEARCH_CENTER_GUID
                    .parse::<u32>()
                    .expect("research center GUID is numeric"),
            );
            match create_trigger_file(
                &trigger_path,
                &mut self.trigger_registry,
                asset,
                &self.data.trigger_state,
                &self.trigger_options,
                &self.trigger_names,
            ) {
                Ok(outcome) => {
                    report.trigger_file = Some(outcome.path);
                    let store = TriggerCacheStore::new(self.layout.editor_files());
                    match store.save_state(asset, &self.data.trigger_state, true) {
                        Ok(crate::triggers::TriggerCacheSave::Saved { path }) => {
                            report.trigger_cache_file = Some(path);
                        }
                        Ok(crate::triggers::TriggerCacheSave::SkippedRetail) => {}
                        Err(error) => report
                            .warnings
                            .push(format!("could not save trigger cache: {error}")),
                    }
                }
                Err(error) => report
                    .warnings
                    .push(format!("could not generate research trigger: {error}")),
            }
        } else {
            report
                .warnings
                .push("trigger persistence disabled; trigger file not written".to_owned());
        }
        Ok(report)
    }

    /// `$BTCLOSERESEARCH` handler (source 70207–70214): when autosave is
    /// checked, run `SAVERESEARCH`; otherwise leave the working files as they
    /// are. Returns the save report when a save was performed.
    pub fn close(&mut self) -> Result<Option<SaveReport>, ResearchError> {
        if self.autosave {
            let report = self.save_research()?;
            Ok(Some(report))
        } else {
            Ok(None)
        }
    }

    /// `HANDLETRIGGERRADIO` data for the trigger state: which radio is checked
    /// and which controls become enabled/visible. The native GUI applies the
    /// updates.
    pub fn trigger_radio_layout(&self) -> TriggerRadioLayout {
        handle_trigger_radio(self.data.trigger_state.mode)
    }

    /// The `TriggerOutputOptions` currently used for research triggers (the
    /// legacy `MODCREATETRIGGER` options).
    pub fn trigger_output_options(&self) -> &TriggerOutputOptions {
        &self.trigger_options.output
    }
}

// ---------------------------------------------------------------------------
// Tests live in tests/research.rs
// ---------------------------------------------------------------------------
