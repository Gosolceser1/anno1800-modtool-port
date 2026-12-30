//! Triggers of mods: reading (`MODTRIGGERFROMFILE` 44010), finding them in the
//! trigger lists of `EditorFiles` (`FINDTRIGGERS` 63313, cache `SAVETRIGGERS`
//! 63261), and writing them (`OUTPUTTRIGGERS` 54791, `XML_OUTPUTTRIGGERRESET`
//! 54668). The choice between several triggers is a callback.

mod cache;
mod files;
mod import;
mod panel;
mod read;
mod render;
#[cfg(test)]
mod tests;

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use modtool_anno::cache::EditorCache;
use modtool_anno::catalog::asset_definition_nodes;
use modtool_core::asset_xml::{Document, Encoding, EncodingPolicy, NodeId, ParseOptions, XmlError};
use modtool_mods::{Guid, GuidError, GuidRegistry, ModOpsDocument};
use modtool_tools::beautify::beautify_modops;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use cache::*;
use files::*;
pub use import::*;
pub use panel::*;
pub use read::*;
pub use render::*;

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Anchor GUID used by `OUTPUTTRIGGER*`: `<ModOp Type="addnextSibling" GUID='130248'>`.
pub const TRIGGER_ANCHOR_GUID: Guid = Guid::new(130_248);
/// Anchor GUID used by `XML_OUTPUTTRIGGERRESET` (`GUID="130248"`).
pub const TRIGGER_RESET_ANCHOR_GUID: Guid = Guid::new(130_248);
/// Fixed participant suffix list written by `OUTPUTTRIGGERTRUE` (line 54777).
pub const ADDITIONAL_PARTICIPANTS: &str = "Third_party_02_Blake;Third_party_03_Pirate_Harlow;Third_party_04_Pirate_LaFortune;Third_party_05_Sarmento;Third_party_07_Jailor_Bleakworth;Third_party_08_Kahina";
/// Research editor's trigger target (`CHECKTRIGGERRADIO` 52201–52203).
pub const RESEARCH_TRIGGER_ASSET_GUID: Guid = Guid::new(118_940);
/// Docklands editor's trigger target (`CHECKTRIGGERRADIO` 52204–52206).
pub const DOCKLANDS_TRIGGER_ASSET_GUID: Guid = Guid::new(601_470);
/// `$G_TRIGGER_ACTION_UNLOCK` (line 38877).
pub const TRIGGER_ACTION_UNLOCK: u8 = 4;
/// `$G_TRIGGER_ACTION_UNHIDE` (line 38878).
pub const TRIGGER_ACTION_UNHIDE: u8 = 5;
/// Number of lines in one `EditorFiles/_tTriggers/<GUID>.xml` cache file.
pub const TRIGGER_CACHE_LINE_COUNT: usize = 12;
/// Name of the trigger definition directory relative to `EditorFiles`.
pub const TRIGGER_DEFINITIONS_DIR: &str = "Trigger";
/// Name of the trigger state cache directory relative to `EditorFiles`.
pub const TRIGGER_CACHE_DIR: &str = "_tTriggers";

const TRIGGER_TEMPLATE: &str = "Trigger";
const TRIGGER_ASSET_NAME: &str = "MOD Trigger";
const REGISTER_TRIGGER_NAME: &str = "Register";
const CACHE_FIELD_NAMES: [&str; TRIGGER_CACHE_LINE_COUNT] = [
    "unhide trigger type",
    "unhide action code",
    "unhide population amount",
    "unhide population GUID",
    "unlock trigger type",
    "unlock action code",
    "unlock population amount",
    "unlock population GUID",
    "unhide object amount",
    "unhide object GUID",
    "unlock object amount",
    "unlock object GUID",
];

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// Structured errors returned by the trigger backend.
#[derive(Debug, Error)]
pub enum TriggerError {
    /// Reading an input file failed.
    #[error("failed to read {path}: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    /// Creating or renaming an output file failed.
    #[error("failed to write {path}: {source}")]
    Write {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    /// Deleting a stale cache file failed.
    #[error("failed to delete {path}: {source}")]
    Remove {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    /// A required directory or file is absent (for example `xml.list`).
    #[error("required file not found: {0}")]
    MissingFile(PathBuf),
    /// The tolerant parser refused the input (for example a DTD).
    #[error("XML parse error in {context}: {error}")]
    Xml {
        context: String,
        #[source]
        error: XmlError,
    },
    /// The input was not well-formed XML (the legacy MSXML loader also
    /// rejected such files).
    #[error("malformed XML in {context}: {detail}")]
    MalformedXml { context: String, detail: String },
    /// `XML_OUTPUTTRIGGERRESET` needs a `<ModOps>` root.
    #[error("expected a <ModOps> root element, found {found:?}")]
    UnsupportedRoot { found: String },
    /// A numeric field (`GUID`, amount, trigger type) was not parseable.
    #[error("invalid {field} value {value:?}")]
    InvalidValue { field: String, value: String },
    /// GUID allocation failed.
    #[error(transparent)]
    Guid(#[from] GuidError),
    /// An `IMPORTTRIGGERS`/`FINDTRIGGERS` trigger ID was not a safe digit
    /// prefix (this also prevents glob/path injection into the file lookup).
    #[error("invalid trigger id {0:?}: expected a non-empty ASCII digit prefix")]
    InvalidTriggerId(String),
    /// The generated trigger document failed ModOps validation.
    #[error("generated trigger document is not valid ModOps XML: {0}")]
    InvalidGeneratedXml(String),
}

// ---------------------------------------------------------------------------
// Modes and roles
// ---------------------------------------------------------------------------

/// The four trigger radio modes (`$CTRIGGEROBJECT`, `$CTRIGGERPOPULATION`,
/// `$CTRIGGERTRUE`, `$CTRIGGERUNLOCK`).
///
/// The variant order mirrors the on-disk cache type constants
/// (`$G_TRIGGER_TYPE_ALWAYS` = 0, `…_POPULATION` = 1, `…_OBJECTS` = 2,
/// `…_UNLOCK` = 3, lines 38873–38876), not the radio order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TriggerMode {
    /// `$CTRIGGERTRUE`: always available, no condition.
    AlwaysTrue,
    /// `$CTRIGGERPOPULATION`: population level reached.
    Population,
    /// `$CTRIGGEROBJECT`: a number of the chosen object was built.
    Objects,
    /// `$CTRIGGERUNLOCK`: the chosen object becomes available.
    Unlock,
    /// No radio button is checked. Farm and Public show this after opening an
    /// object whose trigger is not about the population (63494). It is written
    /// like [`Self::AlwaysTrue`].
    Unset,
}

impl TriggerMode {
    /// Legacy cache type constant (`SAVETRIGGERS` lines 63284–63293).
    pub const fn cache_type(self) -> &'static str {
        match self {
            Self::AlwaysTrue => "0",
            Self::Population => "1",
            Self::Objects => "2",
            Self::Unlock => "3",
            Self::Unset => "",
        }
    }

    /// Parse a legacy cache type constant.
    pub const fn from_cache_type(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::AlwaysTrue),
            1 => Some(Self::Population),
            2 => Some(Self::Objects),
            3 => Some(Self::Unlock),
            _ => None,
        }
    }

    /// `GETTRIGGERS` line value: objects `"1"`, population `"2"`, always true
    /// `"3"`, unlock `"4"` (lines 47637–47647).
    pub const fn radio_line(self) -> &'static str {
        match self {
            Self::Objects => "1",
            Self::Population => "2",
            Self::AlwaysTrue => "3",
            Self::Unlock => "4",
            Self::Unset => "0",
        }
    }

    /// `SETTRIGGERS` line mapping (lines 47624–47634). `"0"` and unknown
    /// values select no mode, mirroring the AutoIt `ElseIf` chain.
    pub fn from_radio_line(line: &str) -> Option<Self> {
        match line {
            "1" => Some(Self::Objects),
            "2" => Some(Self::Population),
            "3" => Some(Self::AlwaysTrue),
            "4" => Some(Self::Unlock),
            _ => None,
        }
    }
}

/// Which half of the trigger pair is being produced/handled: the *unhide*
/// action (`OUTPUTTRIGGER*` mode 0, cache action 5) or the *unlock* action
/// (mode 1, cache action 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TriggerRole {
    /// `UnhideAssets` / action 5 / import mode 1.
    Unhide,
    /// `UnlockAssets` / action 4 / import mode 0.
    Unlock,
}

impl TriggerRole {
    /// `IMPORTTRIGGERS($GUID, $MODE)`: `MODE > 0` is the unhide trigger,
    /// everything else the unlock trigger.
    pub const fn from_legacy_import_mode(mode: i32) -> Self {
        if mode > 0 { Self::Unhide } else { Self::Unlock }
    }

    /// Legacy `IMPORTTRIGGERS` mode (0 = unlock trigger, 1 = unhide trigger).
    pub const fn legacy_import_mode(self) -> i32 {
        match self {
            Self::Unhide => 1,
            Self::Unlock => 0,
        }
    }

    /// Cache action constant (`$G_TRIGGER_ACTION_UNHIDE` = 5,
    /// `$G_TRIGGER_ACTION_UNLOCK` = 4).
    pub const fn cache_action_code(self) -> u8 {
        match self {
            Self::Unhide => TRIGGER_ACTION_UNHIDE,
            Self::Unlock => TRIGGER_ACTION_UNLOCK,
        }
    }

    /// `$GGUIDCOLLECTOR` suffix used by `OUTPUTTRIGGERS` (lines 54795–54810).
    pub const fn collector_label(self) -> &'static str {
        match self {
            Self::Unhide => "trigger unhide",
            Self::Unlock => "trigger unlock",
        }
    }
}

impl std::fmt::Display for TriggerRole {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Unhide => "unhide",
            Self::Unlock => "unlock",
        })
    }
}

/// Effective condition emitted by `render_trigger_fragment` after missing
/// target fallback.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TriggerOutputKind {
    /// `ConditionAlwaysTrue` (`OUTPUTTRIGGERTRUE`).
    AlwaysTrue,
    /// `ConditionEvent` / `ObjectBuilt` (`OUTPUTTRIGGEROBJECT`).
    Event,
    /// `ConditionUnlocked` (`OUTPUTTRIGGERUNLOCKED`).
    Unlocked,
    /// `ConditionPlayerCounter` / `PopulationByLevel` (`OUTPUTTRIGGERPOPULATION`).
    Population,
}

// ---------------------------------------------------------------------------
// State model
// ---------------------------------------------------------------------------

/// One object/population selection as stored by the legacy UI: optional
/// decimal GUID and optional amount (editable as text).
///
/// `None` is the empty edit field. `Some(0)` is preserved because the AutoIt
/// code distinguishes a non-empty `"0"` from an empty string in a few places;
/// generation treats both as "unset" (`= 0` fallback / amount defaults to 1).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerTarget {
    /// Selected GUID (`None` = empty field).
    pub guid: Option<Guid>,
    /// Amount text (`None` = empty field; `Some(0)` is kept as `"0"`).
    pub amount: Option<u32>,
}

impl TriggerTarget {
    /// Empty target.
    pub const EMPTY: Self = Self {
        guid: None,
        amount: None,
    };

    /// Build a target from optional parts.
    pub const fn new(guid: Option<Guid>, amount: Option<u32>) -> Self {
        Self { guid, amount }
    }

    /// Build a target with an explicit amount.
    pub const fn with_amount(guid: Guid, amount: u32) -> Self {
        Self {
            guid: Some(guid),
            amount: Some(amount),
        }
    }

    /// The GUID if it would pass the legacy `If $OBJECTGUID = 0` check:
    /// empty and `0` are both absent.
    pub fn effective_guid(&self) -> Option<Guid> {
        self.guid.filter(|guid| guid.value() != 0)
    }

    /// The amount emitted by `OUTPUTTRIGGER*`: `0` and empty become `1`.
    pub fn resolved_amount(&self) -> u32 {
        match self.amount {
            Some(0) | None => 1,
            Some(amount) => amount,
        }
    }
}

/// Partial update of [`TriggerState`] (`MODTRIGGERFROMFILE` only assigns
/// fields that exist in the file).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerTargetUpdate {
    /// New GUID, when present in the source.
    pub guid: Option<Guid>,
    /// New amount, when present in the source.
    pub amount: Option<u32>,
}

impl TriggerTargetUpdate {
    /// `true` when this update changes nothing.
    pub const fn is_empty(&self) -> bool {
        self.guid.is_none() && self.amount.is_none()
    }

    /// Apply only the present fields.
    pub fn apply_to(&self, target: &mut TriggerTarget) {
        if let Some(guid) = self.guid {
            target.guid = Some(guid);
        }
        if let Some(amount) = self.amount {
            target.amount = Some(amount);
        }
    }
}

/// Partial update of the trigger state; result of `MODTRIGGERFROMFILE` and
/// `IMPORTTRIGGERS` after the documented fixes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerStateUpdate {
    /// Radio mode change.
    pub mode: Option<TriggerMode>,
    /// Unhide object target update.
    pub unhide_object: TriggerTargetUpdate,
    /// Unlock object target update.
    pub unlock_object: TriggerTargetUpdate,
    /// Unhide population target update.
    pub unhide_population: TriggerTargetUpdate,
    /// Unlock population target update.
    pub unlock_population: TriggerTargetUpdate,
}

impl TriggerStateUpdate {
    /// `true` when no field is set.
    pub fn is_empty(&self) -> bool {
        self.mode.is_none()
            && self.unhide_object.is_empty()
            && self.unlock_object.is_empty()
            && self.unhide_population.is_empty()
            && self.unlock_population.is_empty()
    }

    /// Apply this update onto the current GUI state.
    pub fn apply_to(&self, state: &mut TriggerState) {
        if let Some(mode) = self.mode {
            state.mode = mode;
        }
        self.unhide_object.apply_to(&mut state.unhide_object);
        self.unlock_object.apply_to(&mut state.unlock_object);
        self.unhide_population
            .apply_to(&mut state.unhide_population);
        self.unlock_population
            .apply_to(&mut state.unlock_population);
    }

    /// Apply onto a fresh default state (`AlwaysTrue`, all targets empty).
    pub fn into_state(self) -> TriggerState {
        let mut state = TriggerState::default();
        self.apply_to(&mut state);
        state
    }
}

/// Full trigger editor state: radio mode plus the eight editable fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerState {
    /// Selected radio mode.
    pub mode: TriggerMode,
    /// `$ITRIGGERUNHIDEOBJECTGUID` / `$ITRIGGERUNHIDEOBJECT`.
    pub unhide_object: TriggerTarget,
    /// `$ITRIGGERUNLOCKOBJECTGUID` / `$ITRIGGERUNLOCKOBJECT`.
    pub unlock_object: TriggerTarget,
    /// `$ITRIGGERUNHIDEPOPULATIONGUID` / `$ITRIGGERUNHIDEPOPULATION`.
    pub unhide_population: TriggerTarget,
    /// `$ITRIGGERUNLOCKPOPULATIONGUID` / `$ITRIGGERUNLOCKPOPULATION`.
    pub unlock_population: TriggerTarget,
}

impl Default for TriggerState {
    fn default() -> Self {
        Self::new(TriggerMode::AlwaysTrue)
    }
}

impl TriggerState {
    /// Fresh state with `mode` selected and all target fields empty.
    pub const fn new(mode: TriggerMode) -> Self {
        Self {
            mode,
            unhide_object: TriggerTarget::EMPTY,
            unlock_object: TriggerTarget::EMPTY,
            unhide_population: TriggerTarget::EMPTY,
            unlock_population: TriggerTarget::EMPTY,
        }
    }

    /// `GETTRIGGERS`: the radio line for this state (always `"1"`–`"4"`).
    pub const fn radio_line(&self) -> &'static str {
        self.mode.radio_line()
    }
}

/// `GETTRIGGERS` (lines 47635–47649): radio line for an optional mode;
/// `"0"` means none of the four radios is checked.
pub fn get_triggers_line(mode: Option<TriggerMode>) -> &'static str {
    mode.map_or("0", TriggerMode::radio_line)
}

/// `TEXTFORID` (lines 44854–44868) name dictionary used for XML comments and
/// participant rows.
///
/// Unknown IDs fall back to the ID text (`"0"` becomes empty), `&amp;` is
/// unescaped exactly like `TEXTFORID`, and callers sanitize values before
/// embedding them in XML comments. With an empty dictionary (the default) the
/// resolver is the identity function, matching a loaded dictionary that has no
/// translation for the ID.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TriggerNames {
    names: BTreeMap<u32, String>,
}

impl TriggerNames {
    /// Empty dictionary (identity fallback).
    pub fn new() -> Self {
        Self::default()
    }

    /// Insert or replace one ID → name mapping.
    pub fn insert(&mut self, guid: Guid, name: impl Into<String>) {
        self.names.insert(guid.value(), name.into());
    }

    /// Build from the `EditorCache::global_lang` dictionary used by the
    /// legacy lookup. Non-numeric keys are ignored.
    pub fn from_global_lang(global_lang: &std::collections::HashMap<String, String>) -> Self {
        let mut names = Self::new();
        for (key, value) in global_lang {
            if let Ok(value_id) = key.trim().parse::<u32>() {
                names.names.insert(value_id, value.clone());
            }
        }
        names
    }

    /// Build from a ported [`EditorCache`] (`global_lang`).
    pub fn from_editor_cache(cache: &EditorCache) -> Self {
        Self::from_global_lang(&cache.global_lang)
    }

    /// `TEXTFORID($ITEMID)`: dictionary lookup, `&amp;` unescape, else raw ID;
    /// `"0"` becomes empty when unknown.
    pub fn text_for_id(&self, raw: &str) -> String {
        if let Ok(value) = raw.parse::<u32>()
            && let Some(name) = self.names.get(&value)
        {
            return name.replace("&amp;", "&");
        }
        if raw == "0" {
            String::new()
        } else {
            raw.to_owned()
        }
    }

    /// Convenience wrapper for a typed GUID.
    pub fn text_for(&self, guid: Guid) -> String {
        self.text_for_id(&guid.to_string())
    }

    /// Number of loaded names.
    pub fn len(&self) -> usize {
        self.names.len()
    }

    /// `true` when no names are loaded.
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
}

/// Sanitize a name for an XML 1.0 comment: drop XML-invalid control
/// characters, collapse line breaks/tabs to spaces, remove `--` sequences and
/// trailing `-` (the legacy `TEXTFORID` insertion produced malformed XML for
/// such names).
fn xml_comment_text(raw: &str) -> String {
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
