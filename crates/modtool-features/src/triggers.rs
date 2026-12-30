//! AutoIt trigger system backend, ported from the recovered 5.5 source.
//!
//! Authoritative source: `_research/autoit/AssetEditor.decoded.au3`
//! (SHA-256 `0D2723C6…EF22F716`) and the `triggers-shared` area of
//! `_research/function-inventory/rust_port_matrix.tsv`. Every function in that
//! area is accounted for below; GUI-only operations are listed separately and
//! are not faked here.
//!
//! # Function map (AutoIt 5.5 line ranges)
//!
//! | AutoIt function | Lines | Rust entry points |
//! |---|---|---|
//! | `MODTRIGGERFROMFILE` | 44010–44071 | [`read_trigger_state`], [`read_trigger_state_file`], [`TriggerFileRead`], [`TriggerStateUpdate`] |
//! | `SETTRIGGERS` (dead in 5.5) | 47624–47634 | [`set_triggers_line`], [`TriggerMode::from_radio_line`] |
//! | `GETTRIGGERS` | 47635–47649 | [`get_triggers_line`], [`TriggerState::radio_line`], [`modtool_trigger_string`] |
//! | `UPDATEPARTICIPANT` | 48264–48304 | [`participant_quick_update`], [`PARTICIPANTS`], [`ParticipantBuildMenuRow`] |
//! | `GETPARTICIPANTNUMFORNAME` | 50083–50092 | [`participant_num_for_name`] |
//! | `CHECKTRIGGERRADIO` | 52188–52324 | [`trigger_guid_for_find`], [`select_trigger_object`], [`select_trigger_population`] |
//! | `XML_OUTPUTTRIGGERRESET` | 54668–54704 | [`trigger_asset_guids_in_document`], [`render_trigger_reset_modop`], [`append_trigger_reset_xml`], [`append_trigger_reset_to_file`] |
//! | `OUTPUTTRIGGERFOOTER` | 54705–54716 | [`trigger_footer_xml`] |
//! | `OUTPUTTRIGGERHEADER` | 54717–54729 | [`trigger_header_xml`] |
//! | `OUTPUTTRIGGERTRUE` | 54730–54781 | [`render_trigger_fragment`], [`generate_triggers`] |
//! | `MODCREATETRIGGER` | 54782–54790 | [`create_trigger_document`], [`create_trigger_file`] |
//! | `OUTPUTTRIGGERS` | 54791–54812 | [`generate_triggers`] |
//! | `OUTPUTTRIGGEROBJECT` | 54813–54875 | [`render_trigger_fragment`], [`generate_triggers`] |
//! | `OUTPUTTRIGGERUNLOCKED` | 54876–54936 | [`render_trigger_fragment`], [`generate_triggers`] |
//! | `OUTPUTTRIGGERPOPULATION` | 54937–54997 | [`render_trigger_fragment`], [`generate_triggers`] |
//! | `HANDLETRIGGERRADIO` | 57322–57387 | [`handle_trigger_radio`], [`TriggerRadioLayout`] |
//! | `FINDINASSETPOOL` | 63131–63159 | [`AssetPoolIndex::find_in_asset_pool`], [`AssetPoolIndex::from_legacy_cache`], [`AssetPoolIndex::from_document`] |
//! | `SAVETRIGGERS` | 63261–63312 | [`TriggerCacheStore::save_state`], [`TriggerCacheStore::load_state`] |
//! | `FINDTRIGGERS` | 63313–63482 | [`TriggerCacheStore::find_triggers`], [`TriggerCacheStore::search_trigger_definitions`] |
//! | `IMPORTTRIGGERS` | 63483–63519 | [`import_trigger_file`], [`TriggerCacheStore::import_trigger`] |
//!
//! Trigger-adjacent helpers ported here as well: `TEXTFORID` (44854–44868, as
//! [`TriggerNames`]), `GETFREEGUID` (57401–57410, through
//! [`modtool_mods::GuidRegistry`]), `IDFROMFILENAME` (63127–63130, as
//! [`TriggerDefinitionFile::trigger_id`]), `FILENAMEWILD` (48414–48445, as
//! [`TriggerCacheStore::find_trigger_definition_file`]) and the trigger part
//! of `ModToolTrigger` serialization (`SAVEMODTOOLDATA` 48733–48769 /
//! `LOAD*` 48920–48947, as [`modtool_trigger_string`] /
//! [`parse_modtool_trigger_string`]).
//!
//! # Output bytes
//!
//! [`render_trigger_fragment`], [`trigger_header_xml`] and
//! [`trigger_footer_xml`] reproduce the `OUTPUTTRIGGER*` byte shape exactly:
//! `Type="addnextSibling" GUID='130248'` (lower-case `next`, single-quoted
//! anchor), `<Name>MOD Trigger</Name>`, element order, `TEXTFORID` comments,
//! `ConditionPropsNegatable`, `AdditionalParticipants`, and the
//! `UnhideAssets`/`UnlockAssets` selection per mode. `MODCREATETRIGGER` in 5.5
//! then ran the external .NET `BeautifyXML.exe`, which only loaded and saved
//! the document (see `_research/dotnet/decompiled/BeautifyXML.exe`). That
//! helper is not used at runtime; the Rust port keeps the exact fragments and
//! wraps them as `<ModOps>\n…</ModOps>\n` (UTF-8, LF, no XML declaration).
//! Whitespace and the XML declaration therefore differ from a beautified
//! legacy file; trigger elements, attributes, values, comments and their order
//! are identical.
//!
//! # Deliberate deviations (fixed AutoIt defects)
//!
//! 1. `MODTRIGGERFROMFILE` read `ConditionUnlocked` targets from
//!    `TriggerCondition[n]/Values/ConditionEvent/UnlockNeeded`, which never
//!    exists in a trigger produced by `OUTPUTTRIGGERUNLOCKED`. The port reads
//!    `ConditionUnlocked/UnlockNeeded` first and only falls back to the legacy
//!    wrong path for compatibility with malformed legacy files. Missing
//!    `<Template>` on an auto-create condition (common in retail trigger
//!    assets) is inferred from the condition descriptor, and template text is
//!    trimmed.
//! 2. `FINDTRIGGERS` passed the *unlock* candidate list to the unhide
//!    selection dialog (line 63463), and overwrote an independently found
//!    unhide trigger whenever several unlock triggers matched. The port
//!    selects from the correct lists independently. The unrelated
//!    `ProductionChain/*.xml` early-return guard is removed (only trigger
//!    definitions matter); the dead `FeatureUnlock` loop is omitted.
//! 3. Cache restore (`FINDTRIGGERS` 63336–63392) silently dropped cached
//!    targets that did not match the saved radio type. The port restores every
//!    cached target and reports malformed cache fields as warnings instead of
//!    ignoring them.
//! 4. `IMPORTTRIGGERS` only handled `ConditionPlayerCounter`, used a
//!    line-oriented path parser, and re-resolved the chosen file by ID (which
//!    could load a different `_MOD` variant than the one selected). The port
//!    imports all four condition kinds with the tolerant DOM and imports the
//!    exact candidate file chosen by `FINDTRIGGERS`; a missing file/`Other`
//!    template is explicit (`Ok(None)`/`update: None`) instead of an empty
//!    array with no explanation.
//! 5. `FINDINASSETPOOL` compared numeric strings with `Int()` (lossy for
//!    non-numeric values) and looked up `xml.List` case-sensitively. The port
//!    uses typed GUIDs and a case-insensitive list lookup (plus `xml.list`).
//! 6. `SAVETRIGGERS` ignored write failures and stored whatever raw UI text
//!    happened to be present. The port validates/canonicalizes typed values,
//!    writes atomically, creates the cache directory when missing and always
//!    records a real trigger type. `$G_BASEGUID` becomes
//!    [`TriggerCacheStore::with_base_guid`].
//! 7. `TEXTFORID` was inserted into XML comments without escaping, so a name
//!    containing `--` or ending in `-` produced malformed XML. Comments are
//!    sanitized for XML 1.0; `&amp;` is unescaped like `TEXTFORID` did.
//! 8. `XML_OUTPUTTRIGGERRESET` reported success even when the `//ModOps` root
//!    was missing; the port returns [`TriggerError::UnsupportedRoot`]. Reset
//!    insertion preserves all untouched bytes and appends the exact reset
//!    `ModOp`; non-UTF-8 input is normalized to a valid UTF-8 declaration.
//! 9. Missing-target fallbacks to `OUTPUTTRIGGERTRUE` are preserved (they are
//!    intentional in 5.5) but surfaced as `GeneratedTrigger::fallback` instead
//!    of being silent, and amount `0`/empty still means `1`.
//! 10. Every file operation is checked and returns structured errors; cache
//!     and output writes are atomic temp-file renames.
//! 11. `IMPORTTRIGGERS`/`FINDTRIGGERS` radio selection now also covers
//!     `ConditionEvent`, `ConditionUnlocked` and `ConditionAlwaysTrue`; the
//!     legacy mode-0 "set both sides" / mode-1 "set unhide side only" binding
//!     intended for population triggers is applied uniformly.
//!
//! # GUI-only operations left for the native GUI
//!
//! These are intentionally not implemented in this backend: MSGBOX/INFOBOX
//! help; the `QUICKLOAD` asset pickers (the selection effect they used to
//! apply is available through [`select_trigger_object`] and
//! [`select_trigger_population`]); `QUICKCHOICE` dialogs (implement
//! [`TriggerChoiceResolver`] instead of the default first-candidate policy);
//! progress windows; `GUICtrlSetData`/`GUICtrlSetState` application of
//! [`TriggerRadioLayout`]; the participant image, maintenance picture and
//! build-menu listview row (rendered from [`ParticipantQuickUpdate`]); the
//! trigger-bind button bitmap toggle; the `BTIMPORTTRIGGER` file picker (call
//! [`TriggerCacheStore::find_triggers`] with the picked asset GUID); and
//! `BEAUTIFYXML.exe` formatting.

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
use serde::{Deserialize, Serialize};
use thiserror::Error;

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
}

impl TriggerMode {
    /// Legacy cache type constant (`SAVETRIGGERS` lines 63284–63293).
    pub const fn cache_type(self) -> u8 {
        match self {
            Self::AlwaysTrue => 0,
            Self::Population => 1,
            Self::Objects => 2,
            Self::Unlock => 3,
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

    /// Copy an existing target into an update (both parts are always set).
    fn from_target(target: TriggerTarget) -> Self {
        Self {
            guid: target.guid,
            amount: target.amount,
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

/// `SETTRIGGERS` (lines 47624–47634, dead in 5.5): map a line value to the
/// radio mode that `HANDLETRIGGERRADIO` would select.
pub fn set_triggers_line(line: &str) -> Option<TriggerMode> {
    TriggerMode::from_radio_line(line)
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

// ---------------------------------------------------------------------------
// Rendering: OUTPUTTRIGGERHEADER / FOOTER / TRUE / OBJECT / UNLOCKED / POPULATION
// ---------------------------------------------------------------------------

/// Options shared by all `OUTPUTTRIGGER*` renderers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerOutputOptions {
    /// `GUID='…'` attribute of the emitted `<ModOp>` (legacy: `130248`).
    pub anchor_guid: Guid,
    /// `$G_PASSIVEGUID`: when `> 0`, a passive-trade-list item is prepended.
    pub passive_guid: Option<Guid>,
    /// `$CHAINGUID`: when `> 0`, a production-chain item is appended.
    pub chain_guid: Option<Guid>,
}

impl Default for TriggerOutputOptions {
    fn default() -> Self {
        Self {
            anchor_guid: TRIGGER_ANCHOR_GUID,
            passive_guid: None,
            chain_guid: None,
        }
    }
}

impl TriggerOutputOptions {
    /// Passive GUID as emitted: `Int($G_PASSIVEGUID) > 0`.
    fn passive(&self) -> Option<Guid> {
        self.passive_guid.filter(|guid| guid.value() > 0)
    }

    /// Chain GUID as emitted: `Int($CHAINGUID) > 0`.
    fn chain(&self) -> Option<Guid> {
        self.chain_guid.filter(|guid| guid.value() > 0)
    }
}

/// One trigger to render, before GUID allocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TriggerFragment {
    /// `OUTPUTTRIGGERTRUE`: always-true trigger unlocking both sides.
    AlwaysTrue,
    /// `OUTPUTTRIGGEROBJECT`: `ConditionEvent` with `ObjectBuilt`.
    Object {
        /// Which action container (`UnhideAssets`/`UnlockAssets`) is emitted.
        role: TriggerRole,
        /// Object to build and amount; a missing/zero GUID falls back to
        /// [`TriggerFragment::AlwaysTrue`].
        target: TriggerTarget,
    },
    /// `OUTPUTTRIGGERUNLOCKED`: `ConditionUnlocked` / `UnlockNeeded`.
    Unlocked {
        /// Which action container is emitted.
        role: TriggerRole,
        /// Object that must be available; missing/zero falls back to true.
        target: TriggerTarget,
    },
    /// `OUTPUTTRIGGERPOPULATION`: `ConditionPlayerCounter`.
    Population {
        /// Which action container is emitted.
        role: TriggerRole,
        /// Population level; missing/zero falls back to true.
        target: TriggerTarget,
    },
}

impl TriggerFragment {
    /// Effective condition kind after the legacy missing-target fallback.
    pub fn output_kind(&self) -> TriggerOutputKind {
        match self {
            Self::AlwaysTrue => TriggerOutputKind::AlwaysTrue,
            Self::Object { target, .. } => {
                if target.effective_guid().is_some() {
                    TriggerOutputKind::Event
                } else {
                    TriggerOutputKind::AlwaysTrue
                }
            }
            Self::Unlocked { target, .. } => {
                if target.effective_guid().is_some() {
                    TriggerOutputKind::Unlocked
                } else {
                    TriggerOutputKind::AlwaysTrue
                }
            }
            Self::Population { target, .. } => {
                if target.effective_guid().is_some() {
                    TriggerOutputKind::Population
                } else {
                    TriggerOutputKind::AlwaysTrue
                }
            }
        }
    }

    /// Effective target after fallback; `None` for [`TriggerOutputKind::AlwaysTrue`].
    pub fn effective_target(&self) -> Option<TriggerTarget> {
        let target = match self {
            Self::AlwaysTrue => return None,
            Self::Object { target, .. }
            | Self::Unlocked { target, .. }
            | Self::Population { target, .. } => *target,
        };
        target.effective_guid().map(|_| target)
    }

    /// `true` when a missing/zero target caused the legacy `OUTPUTTRIGGERTRUE`
    /// fallback.
    pub fn is_fallback(&self) -> bool {
        !matches!(self, Self::AlwaysTrue) && self.output_kind() == TriggerOutputKind::AlwaysTrue
    }
}

/// `OUTPUTTRIGGERHEADER` (lines 54717–54729): the static trigger header with
/// the allocated trigger GUID. Returns the header text plus the GUID.
fn header(trigger_guid: Guid) -> String {
    format!(
        "<Asset>\n<Template>Trigger</Template>\n<Values>\n<Standard>\n<GUID>{trigger_guid}</GUID>\n<Name>{TRIGGER_ASSET_NAME}</Name>\n</Standard>\n<Trigger>\n<TriggerCondition>\n"
    )
}

/// `OUTPUTTRIGGERHEADER` (lines 54717–54729): header text for an explicit
/// trigger GUID. `OUTPUTTRIGGER*` allocates the GUID with `GETFREEGUID`
/// before calling this; [`generate_triggers`] does that allocation.
pub fn trigger_header_xml(trigger_guid: Guid) -> String {
    header(trigger_guid)
}

/// `OUTPUTTRIGGERFOOTER` (lines 54705–54716): closing tags emitted after the
/// action block of every trigger.
pub fn trigger_footer_xml() -> String {
    "</ActionUnlockAsset>\n</Values>\n</TriggerAction>\n</Item>\n</TriggerActions>\n</Trigger>\n<TriggerSetup/>\n</Values>\n</Asset>\n</ModOp>\n".to_owned()
}

/// Append one `<Item><Asset>…</Asset>[comment]</Item>` entry.
fn push_asset_item(out: &mut String, asset: Guid, comment: Option<&str>) {
    let _ = writeln!(out, "<Item>\n<Asset>{asset}</Asset>");
    if let Some(comment) = comment {
        let _ = writeln!(out, "<!-- {} -->", xml_comment_text(comment));
    }
    out.push_str("</Item>\n");
}

/// Action block for `OUTPUTTRIGGEROBJECT`, `OUTPUTTRIGGERUNLOCKED` and
/// `OUTPUTTRIGGERPOPULATION` (only one of `UnhideAssets`/`UnlockAssets`).
fn push_single_action(
    out: &mut String,
    role: TriggerRole,
    target: Guid,
    options: &TriggerOutputOptions,
    names: &TriggerNames,
) {
    let container = match role {
        TriggerRole::Unhide => "UnhideAssets",
        TriggerRole::Unlock => "UnlockAssets",
    };
    out.push_str("<TriggerActions>\n<Item>\n<TriggerAction>\n<Template>ActionUnlockAsset</Template>\n<Values>\n<Action/>\n<ActionUnlockAsset>\n");
    let _ = writeln!(out, "<{container}>");
    if let Some(passive) = options.passive() {
        push_asset_item(out, passive, Some("Passive trade list"));
    }
    push_asset_item(out, target, Some(&names.text_for(target)));
    if let Some(chain) = options.chain() {
        push_asset_item(out, chain, Some("Production Chain"));
    }
    let _ = writeln!(out, "</{container}>");
}

/// `OUTPUTTRIGGERTRUE` body (lines 54733–54778).
fn render_true(
    asset: Guid,
    trigger_guid: Guid,
    options: &TriggerOutputOptions,
    names: &TriggerNames,
) -> String {
    let mut out = format!(
        "<ModOp Type=\"addnextSibling\" GUID='{}'>\n",
        options.anchor_guid
    );
    out.push_str(&header(trigger_guid));
    out.push_str("<Template>ConditionAlwaysTrue</Template>\n<Values>\n<Condition/>\n</Values>\n</TriggerCondition>\n<TriggerActions>\n<Item>\n<TriggerAction>\n<Template>ActionUnlockAsset</Template>\n<Values>\n<Action/>\n<ActionUnlockAsset>\n");
    // UnhideAssets: passive (no comment) and chain (no comment) are emitted
    // here exactly as in 5.5; only the UnlockAssets items carry comments.
    out.push_str("<UnhideAssets>\n");
    if let Some(passive) = options.passive() {
        push_asset_item(&mut out, passive, None);
    }
    push_asset_item(&mut out, asset, None);
    if let Some(chain) = options.chain() {
        push_asset_item(&mut out, chain, None);
    }
    out.push_str("</UnhideAssets>\n<UnlockAssets>\n");
    if let Some(passive) = options.passive() {
        push_asset_item(&mut out, passive, None);
    }
    push_asset_item(&mut out, asset, Some(&names.text_for(asset)));
    if let Some(chain) = options.chain() {
        push_asset_item(&mut out, chain, Some("Production Chain"));
    }
    out.push_str("</UnlockAssets>\n");
    let _ = writeln!(
        out,
        "<AdditionalParticipants>{ADDITIONAL_PARTICIPANTS}</AdditionalParticipants>"
    );
    out.push_str(&trigger_footer_xml());
    out
}

/// `OUTPUTTRIGGEROBJECT` body (lines 54825–54874).
fn render_object(
    role: TriggerRole,
    target: TriggerTarget,
    asset: Guid,
    trigger_guid: Guid,
    options: &TriggerOutputOptions,
    names: &TriggerNames,
) -> String {
    let target_guid = target.effective_guid().unwrap_or(asset);
    let amount = target.resolved_amount();
    let mut out = format!(
        "<ModOp Type=\"addnextSibling\" GUID='{}'>\n",
        options.anchor_guid
    );
    out.push_str(&header(trigger_guid));
    out.push_str("<Template>ConditionEvent</Template>\n<Values>\n<Condition/>\n<ConditionEvent>\n<ConditionEvent>ObjectBuilt</ConditionEvent>\n");
    let _ = writeln!(out, "<ContextAsset>{target_guid}</ContextAsset>");
    let _ = writeln!(
        out,
        "<!-- {} -->",
        xml_comment_text(&names.text_for(target_guid))
    );
    let _ = writeln!(out, "<EventCount>{amount}</EventCount>");
    out.push_str("</ConditionEvent>\n<ConditionPropsNegatable/>\n</Values>\n</TriggerCondition>\n");
    push_single_action(&mut out, role, asset, options, names);
    out.push_str(&trigger_footer_xml());
    out
}

/// `OUTPUTTRIGGERUNLOCKED` body (lines 54888–54935).
fn render_unlocked(
    role: TriggerRole,
    target: TriggerTarget,
    asset: Guid,
    trigger_guid: Guid,
    options: &TriggerOutputOptions,
    names: &TriggerNames,
) -> String {
    let target_guid = target.effective_guid().unwrap_or(asset);
    let mut out = format!(
        "<ModOp Type=\"addnextSibling\" GUID='{}'>\n",
        options.anchor_guid
    );
    out.push_str(&header(trigger_guid));
    out.push_str(
        "<Template>ConditionUnlocked</Template>\n<Values>\n<Condition/>\n<ConditionUnlocked>\n",
    );
    let _ = writeln!(out, "<UnlockNeeded>{target_guid}</UnlockNeeded>");
    let _ = writeln!(
        out,
        "<!-- {} -->",
        xml_comment_text(&names.text_for(target_guid))
    );
    out.push_str(
        "</ConditionUnlocked>\n<ConditionPropsNegatable/>\n</Values>\n</TriggerCondition>\n",
    );
    push_single_action(&mut out, role, asset, options, names);
    out.push_str(&trigger_footer_xml());
    out
}

/// `OUTPUTTRIGGERPOPULATION` body (lines 54951–54996).
fn render_population(
    role: TriggerRole,
    target: TriggerTarget,
    asset: Guid,
    trigger_guid: Guid,
    options: &TriggerOutputOptions,
    names: &TriggerNames,
) -> String {
    let target_guid = target.effective_guid().unwrap_or(asset);
    let amount = target.resolved_amount();
    let mut out = format!(
        "<ModOp Type=\"addnextSibling\" GUID='{}'>\n",
        options.anchor_guid
    );
    out.push_str(&header(trigger_guid));
    out.push_str("<Template>ConditionPlayerCounter</Template>\n<Values>\n<Condition/>\n<ConditionPlayerCounter>\n<PlayerCounter>PopulationByLevel</PlayerCounter>\n");
    let _ = writeln!(out, "<Context>{target_guid}</Context>");
    let _ = writeln!(out, "<CounterAmount>{amount}</CounterAmount>");
    out.push_str("</ConditionPlayerCounter>\n</Values>\n</TriggerCondition>\n");
    push_single_action(&mut out, role, asset, options, names);
    out.push_str(&trigger_footer_xml());
    out
}

/// Render one trigger `ModOp` fragment with the exact `OUTPUTTRIGGER*` bytes.
///
/// * `asset` is the `$GUID` argument: the asset unlocked/unhidden by the
///   trigger (also the target of the always-true fallback and of
///   `OUTPUTTRIGGERTRUE`).
/// * `trigger_guid` is the freshly allocated trigger asset GUID
///   (`GETFREEGUID` in `OUTPUTTRIGGERHEADER`).
/// * A missing or zero target on `Object`/`Unlocked`/`Population` reproduces
///   the `Return OUTPUTTRIGGERTRUE(...)` fallback.
///
/// The returned text includes the trailing newline (the 5.5 `FileWriteLine`
/// boundary after `BEAUTIFYXML` normalization).
pub fn render_trigger_fragment(
    fragment: &TriggerFragment,
    asset: Guid,
    trigger_guid: Guid,
    options: &TriggerOutputOptions,
    names: &TriggerNames,
) -> String {
    match fragment {
        TriggerFragment::AlwaysTrue => render_true(asset, trigger_guid, options, names),
        TriggerFragment::Object { role, target } => match target.effective_guid() {
            Some(_) => render_object(*role, *target, asset, trigger_guid, options, names),
            None => render_true(asset, trigger_guid, options, names),
        },
        TriggerFragment::Unlocked { role, target } => match target.effective_guid() {
            Some(_) => render_unlocked(*role, *target, asset, trigger_guid, options, names),
            None => render_true(asset, trigger_guid, options, names),
        },
        TriggerFragment::Population { role, target } => match target.effective_guid() {
            Some(_) => render_population(*role, *target, asset, trigger_guid, options, names),
            None => render_true(asset, trigger_guid, options, names),
        },
    }
}

// ---------------------------------------------------------------------------
// OUTPUTTRIGGERS / MODCREATETRIGGER
// ---------------------------------------------------------------------------

/// One trigger emitted by `OUTPUTTRIGGERS`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeneratedTrigger {
    /// Allocated trigger asset GUID (`GETFREEGUID($G_BASEGUID)`).
    pub guid: Guid,
    /// Unhide/unlock role used for `$GGUIDCOLLECTOR`.
    pub role: TriggerRole,
    /// Effective condition emitted (after fallback).
    pub kind: TriggerOutputKind,
    /// `true` when a missing target caused the `OUTPUTTRIGGERTRUE` fallback.
    pub fallback: bool,
    /// Effective target for non-true conditions.
    pub target: Option<TriggerTarget>,
    /// Exact `OUTPUTTRIGGER*` fragment bytes.
    pub xml: String,
}

/// Result of `OUTPUTTRIGGERS` (lines 54791–54812).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerGeneration {
    /// Asset being unlocked/unhidden.
    pub asset_guid: Guid,
    /// Mode that was selected in the UI.
    pub mode: TriggerMode,
    /// Emitted triggers in file order.
    pub triggers: Vec<GeneratedTrigger>,
    /// Exact `$GGUIDCOLLECTOR` segment, e.g. `"1400000000 (trigger unhide);…"`.
    pub collector: String,
}

impl TriggerGeneration {
    /// Wrap the fragments in `<ModOps>…</ModOps>` exactly as `MODCREATETRIGGER`
    /// does before `XML_OUTPUTTRIGGERRESET`/`BEAUTIFYXML`.
    pub fn modops_xml(&self) -> String {
        let mut out = String::from("<ModOps>\n");
        for trigger in &self.triggers {
            out.push_str(&trigger.xml);
        }
        out.push_str("</ModOps>\n");
        out
    }

    /// All allocated trigger GUIDs in emission order.
    pub fn guids(&self) -> impl Iterator<Item = Guid> + '_ {
        self.triggers.iter().map(|trigger| trigger.guid)
    }
}

/// `OUTPUTTRIGGERS` (lines 54791–54812): plan and render the triggers for the
/// current state, allocating one GUID per trigger in order.
///
/// * `Objects` → `ConditionEvent` unhide then unlock.
/// * `Unlock` → `ConditionUnlocked` unhide then unlock.
/// * `Population` → `ConditionPlayerCounter` unhide then unlock.
/// * `AlwaysTrue` → one `OUTPUTTRIGGERTRUE` logged as `trigger unlock`.
///
/// A missing/zero target for either half keeps the legacy line in the
/// collector at that position and emits an always-true trigger (flagged with
/// [`GeneratedTrigger::fallback`]).
pub fn generate_triggers(
    registry: &mut GuidRegistry,
    asset: Guid,
    state: &TriggerState,
    options: &TriggerOutputOptions,
    names: &TriggerNames,
) -> Result<TriggerGeneration, TriggerError> {
    let plans: Vec<(TriggerFragment, TriggerRole)> = match state.mode {
        TriggerMode::AlwaysTrue => vec![(TriggerFragment::AlwaysTrue, TriggerRole::Unlock)],
        TriggerMode::Objects => vec![
            (
                TriggerFragment::Object {
                    role: TriggerRole::Unhide,
                    target: state.unhide_object,
                },
                TriggerRole::Unhide,
            ),
            (
                TriggerFragment::Object {
                    role: TriggerRole::Unlock,
                    target: state.unlock_object,
                },
                TriggerRole::Unlock,
            ),
        ],
        TriggerMode::Unlock => vec![
            (
                TriggerFragment::Unlocked {
                    role: TriggerRole::Unhide,
                    target: state.unhide_object,
                },
                TriggerRole::Unhide,
            ),
            (
                TriggerFragment::Unlocked {
                    role: TriggerRole::Unlock,
                    target: state.unlock_object,
                },
                TriggerRole::Unlock,
            ),
        ],
        TriggerMode::Population => vec![
            (
                TriggerFragment::Population {
                    role: TriggerRole::Unhide,
                    target: state.unhide_population,
                },
                TriggerRole::Unhide,
            ),
            (
                TriggerFragment::Population {
                    role: TriggerRole::Unlock,
                    target: state.unlock_population,
                },
                TriggerRole::Unlock,
            ),
        ],
    };

    let mut triggers = Vec::with_capacity(plans.len());
    let mut collector = String::new();
    for (fragment, role) in plans {
        let trigger_guid = registry.allocate_for(format!("trigger {}", role.collector_label()))?;
        let kind = fragment.output_kind();
        let xml = render_trigger_fragment(&fragment, asset, trigger_guid, options, names);
        let _ = write!(collector, "{trigger_guid} ({});", role.collector_label());
        triggers.push(GeneratedTrigger {
            guid: trigger_guid,
            role,
            kind,
            fallback: fragment.is_fallback(),
            target: fragment.effective_target(),
            xml,
        });
    }
    Ok(TriggerGeneration {
        asset_guid: asset,
        mode: state.mode,
        triggers,
        collector,
    })
}

/// Options for `MODCREATETRIGGER` / `create_trigger_document`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerCreateOptions {
    /// Per-fragment rendering options (anchor, passive GUID, chain GUID).
    pub output: TriggerOutputOptions,
    /// `$G_CREATE_RESET_TRIGGER`: append an `XML_OUTPUTTRIGGERRESET` register
    /// trigger referencing every trigger written to the document.
    pub create_reset_trigger: bool,
}

impl TriggerCreateOptions {
    /// Enable the reset trigger (the legacy `resettriggers=1` setting).
    pub fn with_reset_trigger(mut self, create: bool) -> Self {
        self.create_reset_trigger = create;
        self
    }
}

/// A fully composed trigger ModOps document (`MODCREATETRIGGER`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerDocument {
    /// Generated fragments, GUIDs and the collector segment.
    pub generation: TriggerGeneration,
    /// Complete `<ModOps>…</ModOps>` text (including the optional reset trigger).
    pub xml: String,
    /// GUID of the appended `ActionRegisterTrigger` reset trigger, when enabled.
    pub reset_guid: Option<Guid>,
}

/// `MODCREATETRIGGER` (lines 54782–54790): build the complete trigger
/// document in memory, optionally appending the reset trigger before
/// validation.
///
/// The result is validated with [`ModOpsDocument`] (replacing the unchecked
/// legacy file write).
pub fn create_trigger_document(
    registry: &mut GuidRegistry,
    asset: Guid,
    state: &TriggerState,
    options: &TriggerCreateOptions,
    names: &TriggerNames,
) -> Result<TriggerDocument, TriggerError> {
    let generation = generate_triggers(registry, asset, state, &options.output, names)?;
    let mut xml = generation.modops_xml();
    let mut reset_guid = None;
    if options.create_reset_trigger {
        match append_trigger_reset_xml(&xml, registry)? {
            TriggerResetOutcome::Appended {
                reset_guid: allocated,
                xml: updated,
            } => {
                reset_guid = Some(allocated);
                xml = updated;
            }
            TriggerResetOutcome::Disabled | TriggerResetOutcome::NoTriggerAssets => {}
        }
    }
    let parsed = ModOpsDocument::parse(&xml)
        .map_err(|error| TriggerError::InvalidGeneratedXml(error.to_string()))?;
    if parsed.has_errors() {
        let issues: Vec<_> = parsed.errors().cloned().collect();
        return Err(TriggerError::InvalidGeneratedXml(
            modtool_mods::summarize_issues(&issues),
        ));
    }
    Ok(TriggerDocument {
        generation,
        xml,
        reset_guid,
    })
}

/// Result of writing a trigger file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggerFileOutcome {
    /// Destination path that was written atomically.
    pub path: PathBuf,
    /// Validated document content and generation details.
    pub document: TriggerDocument,
}

/// `MODCREATETRIGGER` (lines 54782–54790): create the trigger document and
/// write it atomically (UTF-8, LF). Missing parent directories are created.
pub fn create_trigger_file(
    path: &Path,
    registry: &mut GuidRegistry,
    asset: Guid,
    state: &TriggerState,
    options: &TriggerCreateOptions,
    names: &TriggerNames,
) -> Result<TriggerFileOutcome, TriggerError> {
    let document = create_trigger_document(registry, asset, state, options, names)?;
    write_atomic(path, document.xml.as_bytes())?;
    Ok(TriggerFileOutcome {
        path: path.to_path_buf(),
        document,
    })
}

// ---------------------------------------------------------------------------
// XML_OUTPUTTRIGGERRESET
// ---------------------------------------------------------------------------

/// Collect the `Standard/GUID` of every `<Asset>` whose direct `<Template>`
/// is `Trigger`, in document order (`XML_OUTPUTTRIGGERRESET` line 54673).
///
/// Empty GUID elements are skipped; a non-empty non-numeric value is an error
/// (`InvalidValue`).
pub fn trigger_asset_guids_in_document(document: &Document) -> Result<Vec<Guid>, TriggerError> {
    let mut guids = Vec::new();
    for node in all_element_nodes(document) {
        if !is_trigger_asset_node(document, node) {
            continue;
        }
        let Some(text) = value_at_path(document, node, &["Values", "Standard", "GUID"]) else {
            continue;
        };
        let guid = parse_guid_text(&text).ok_or_else(|| TriggerError::InvalidValue {
            field: "trigger asset GUID".to_owned(),
            value: text,
        })?;
        guids.push(guid);
    }
    Ok(guids)
}

/// `XML_OUTPUTTRIGGERRESET` (lines 54677–54703): build the reset-register
/// `ModOp` that unlocks all trigger assets in `trigger_assets` through
/// `ActionRegisterTrigger` items.
///
/// The element structure and child order follow the source:
/// `ModOp[Type=addnextSibling, GUID=130248] → Asset → Template,
/// Values → Standard(GUID, Name="Register"), Trigger(TriggerCondition
/// (Template=ConditionAlwaysTrue, Values(Condition, ConditionAlwaysTrue)),
/// TriggerActions(Item*(TriggerAction(Template=ActionRegisterTrigger,
/// Values(Action, ActionRegisterTrigger(TriggerAsset*)))))), TriggerSetup`.
/// Ends with a newline.
pub fn render_trigger_reset_modop(reset_guid: Guid, trigger_assets: &[Guid]) -> String {
    let mut out = format!(
        "<ModOp Type=\"addnextSibling\" GUID=\"{}\">\n<Asset>\n<Template>Trigger</Template>\n<Values>\n<Standard>\n<GUID>{reset_guid}</GUID>\n<Name>{REGISTER_TRIGGER_NAME}</Name>\n</Standard>\n<Trigger>\n<TriggerCondition>\n<Template>ConditionAlwaysTrue</Template>\n<Values>\n<Condition/>\n<ConditionAlwaysTrue/>\n</Values>\n</TriggerCondition>\n<TriggerActions>\n",
        TRIGGER_RESET_ANCHOR_GUID
    );
    for asset in trigger_assets {
        out.push_str("<Item>\n<TriggerAction>\n<Template>ActionRegisterTrigger</Template>\n<Values>\n<Action/>\n<ActionRegisterTrigger>\n");
        let _ = writeln!(out, "<TriggerAsset>{asset}</TriggerAsset>");
        out.push_str("</ActionRegisterTrigger>\n</Values>\n</TriggerAction>\n</Item>\n");
    }
    out.push_str("</TriggerActions>\n</Trigger>\n<TriggerSetup/>\n</Values>\n</Asset>\n</ModOp>\n");
    out
}

/// Outcome of `XML_OUTPUTTRIGGERRESET` (including the `resettriggers` flag
/// check of line 54669, which the file-level API applies via `enabled`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TriggerResetOutcome {
    /// `$G_CREATE_RESET_TRIGGER = 0`: nothing was read or written.
    Disabled,
    /// The document contains no `Template=Trigger` assets: nothing was
    /// allocated or written (legacy returned `0`).
    NoTriggerAssets,
    /// A reset trigger was appended.
    Appended {
        /// GUID allocated for the register trigger (`GETFREEGUID()`).
        reset_guid: Guid,
        /// Complete updated document text.
        xml: String,
    },
}

impl TriggerResetOutcome {
    /// GUID of the reset trigger if one was appended.
    pub fn reset_guid(&self) -> Option<Guid> {
        match self {
            Self::Appended { reset_guid, .. } => Some(*reset_guid),
            Self::Disabled | Self::NoTriggerAssets => None,
        }
    }

    /// Updated document text if a reset trigger was appended.
    pub fn xml(&self) -> Option<&str> {
        match self {
            Self::Appended { xml, .. } => Some(xml),
            Self::Disabled | Self::NoTriggerAssets => None,
        }
    }
}

/// `XML_OUTPUTTRIGGERRESET` (lines 54668–54704) operating on in-memory XML.
///
/// Returns [`TriggerResetOutcome::NoTriggerAssets`] when there is nothing to
/// register (no GUID is allocated). The reset `ModOp` is appended immediately
/// before the root closing tag; every other byte of the input is preserved.
/// A non-UTF-8 XML declaration is rewritten to `encoding="utf-8"` because the
/// result is UTF-8 text. Input must be well-formed (the legacy MSXML loader
/// rejected malformed files and returned `0`).
pub fn append_trigger_reset_xml(
    xml: &str,
    registry: &mut GuidRegistry,
) -> Result<TriggerResetOutcome, TriggerError> {
    let document = parse_utf8_document(xml, "<trigger document>")?;
    append_trigger_reset_document(&document, registry)
}

/// `XML_OUTPUTTRIGGERRESET` (lines 54668–54704) on an existing file.
///
/// * `enabled` mirrors `$G_CREATE_RESET_TRIGGER != 0`; when `false` the file
///   is not even opened (line 54669).
/// * Whole-file rewriting only happens when a trigger was actually appended
///   (the content is written atomically as UTF-8; a non-UTF-8 declaration is
///   normalized).
pub fn append_trigger_reset_to_file(
    path: &Path,
    enabled: bool,
    registry: &mut GuidRegistry,
) -> Result<TriggerResetOutcome, TriggerError> {
    if !enabled {
        return Ok(TriggerResetOutcome::Disabled);
    }
    let bytes = fs::read(path).map_err(|source| TriggerError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    let source = path.display().to_string();
    let document = parse_well_formed_bytes(&bytes, &source)?;
    let outcome = append_trigger_reset_document(&document, registry)?;
    if let TriggerResetOutcome::Appended { xml, .. } = &outcome {
        write_atomic(path, xml.as_bytes())?;
    }
    Ok(outcome)
}

fn append_trigger_reset_document(
    document: &Document,
    registry: &mut GuidRegistry,
) -> Result<TriggerResetOutcome, TriggerError> {
    let root = modops_root(document)?;
    let trigger_guids = trigger_asset_guids_in_document(document)?;
    if trigger_guids.is_empty() {
        return Ok(TriggerResetOutcome::NoTriggerAssets);
    }
    let reset_guid = registry.allocate_for("trigger reset")?;
    let reset_xml = render_trigger_reset_modop(reset_guid, &trigger_guids);

    let mut text = document.to_string();
    normalize_utf8_declaration(&mut text, document);
    let close_tag = format!("</{root}>");
    let Some(close_pos) = text.rfind(&close_tag) else {
        return Err(TriggerError::MalformedXml {
            context: "<trigger document>".to_owned(),
            detail: format!("root closing tag {close_tag} not found"),
        });
    };
    let mut updated = String::with_capacity(text.len() + reset_xml.len() + 1);
    updated.push_str(&text[..close_pos]);
    if !updated.ends_with('\n') {
        updated.push('\n');
    }
    updated.push_str(&reset_xml);
    updated.push_str(&text[close_pos..]);

    // Verify the spliced document before returning it: well-formed, same root,
    // and a trigger asset with the newly allocated GUID now exists.
    let verify = Document::parse(&updated).map_err(|error| TriggerError::Xml {
        context: "<updated trigger document>".to_owned(),
        error,
    })?;
    if !verify.is_well_formed() {
        let detail = verify
            .diagnostics()
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("; ");
        return Err(TriggerError::MalformedXml {
            context: "<updated trigger document>".to_owned(),
            detail,
        });
    }
    let verify_root = verify
        .root_element()
        .and_then(|node| verify.name(node))
        .unwrap_or("")
        .to_owned();
    if verify_root != root {
        return Err(TriggerError::UnsupportedRoot { found: verify_root });
    }
    let guids_after = trigger_asset_guids_in_document(&verify)?;
    if !guids_after.contains(&reset_guid) {
        return Err(TriggerError::MalformedXml {
            context: "<updated trigger document>".to_owned(),
            detail: "reset trigger was not inserted before the root closing tag".to_owned(),
        });
    }
    Ok(TriggerResetOutcome::Appended {
        reset_guid,
        xml: updated,
    })
}

/// Rewrite a non-UTF-8 XML declaration when the output is UTF-8 text.
fn normalize_utf8_declaration(text: &mut String, document: &Document) {
    let Some(declaration) = document.xml_declaration() else {
        return;
    };
    let lowercase = declaration.to_ascii_lowercase();
    if !lowercase.contains("encoding") || lowercase.contains("utf-8") || lowercase.contains("utf8")
    {
        return;
    }
    if let Some(start) = text.find("<?xml")
        && let Some(relative_end) = text[start..].find("?>")
    {
        let end = start + relative_end + 2;
        text.replace_range(start..end, "<?xml version=\"1.0\" encoding=\"utf-8\"?>");
    }
}

// ---------------------------------------------------------------------------
// HANDLETRIGGERRADIO / CHECKTRIGGERRADIO state logic
// ---------------------------------------------------------------------------

/// One control of the trigger group (`HANDLETRIGGERRADIO`, lines 57322–57387).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TriggerRadioControl {
    /// `$LBLTRIG1`.
    Label1,
    /// `$LBLTRIG2`.
    Label2,
    /// `$BTTRIGGERUNHIDEOBJECT`.
    UnhideObjectButton,
    /// `$BTTRIGGERUNLOCKOBJECT`.
    UnlockObjectButton,
    /// `$ITRIGGERUNHIDEOBJECT`.
    UnhideObjectAmount,
    /// `$ITRIGGERUNLOCKOBJECT`.
    UnlockObjectAmount,
    /// `$BTTRIGGERUNHIDEPOPULATION`.
    UnhidePopulationButton,
    /// `$BTTRIGGERUNLOCKPOPULATION`.
    UnlockPopulationButton,
    /// `$ITRIGGERUNHIDEPOPULATION`.
    UnhidePopulationAmount,
    /// `$ITRIGGERUNLOCKPOPULATION`.
    UnlockPopulationAmount,
}

/// One `GUICtrlSetState` effect of `HANDLETRIGGERRADIO`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerRadioUpdate {
    /// Control affected.
    pub control: TriggerRadioControl,
    /// `Some(true)` = enable, `Some(false)` = disable, `None` = untouched.
    pub enabled: Option<bool>,
    /// `Some(true)` = show, `Some(false)` = hide, `None` = untouched.
    pub visible: Option<bool>,
}

/// Pure description of `HANDLETRIGGERRADIO`: which radio becomes checked and
/// the exact enabled/visible control updates. Controls that are not listed
/// keep their previous state, matching the AutoIt `Select` branches (for
/// example `AlwaysTrue` only disables controls and never changes visibility).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerRadioLayout {
    /// Radio that becomes checked.
    pub checked: TriggerMode,
    /// Control updates in a deterministic order.
    pub updates: Vec<TriggerRadioUpdate>,
}

impl TriggerRadioLayout {
    /// Final `(enabled, visible)` for a control, applying the updates in order
    /// on top of an initially all-enabled, all-visible group.
    pub fn state_of(&self, control: TriggerRadioControl) -> (bool, bool) {
        let mut enabled = true;
        let mut visible = true;
        for update in self
            .updates
            .iter()
            .filter(|update| update.control == control)
        {
            if let Some(value) = update.enabled {
                enabled = value;
            }
            if let Some(value) = update.visible {
                visible = value;
            }
        }
        (enabled, visible)
    }
}

fn radio_update(
    control: TriggerRadioControl,
    enabled: Option<bool>,
    visible: Option<bool>,
) -> TriggerRadioUpdate {
    TriggerRadioUpdate {
        control,
        enabled,
        visible,
    }
}

/// `HANDLETRIGGERRADIO` (lines 57322–57387): compute the radio and
/// button/input state for a mode.
///
/// Applying the returned updates to Win32 controls is the native GUI's job.
///
/// * `AlwaysTrue` disables every label, button and amount input; visibility is
///   left unchanged.
/// * `Objects` enables/shows the object controls and hides population controls.
/// * `Population` enables/shows population controls and hides object controls.
/// * `Unlock` enables the object controls, shows the object buttons, hides the
///   object amount inputs and hides all population controls.
pub fn handle_trigger_radio(mode: TriggerMode) -> TriggerRadioLayout {
    use TriggerRadioControl::{
        Label1, Label2, UnhideObjectAmount, UnhideObjectButton, UnhidePopulationAmount,
        UnhidePopulationButton, UnlockObjectAmount, UnlockObjectButton, UnlockPopulationAmount,
        UnlockPopulationButton,
    };
    let updates = match mode {
        TriggerMode::AlwaysTrue => vec![
            radio_update(Label1, Some(false), None),
            radio_update(Label2, Some(false), None),
            radio_update(UnhideObjectButton, Some(false), None),
            radio_update(UnlockObjectButton, Some(false), None),
            radio_update(UnhideObjectAmount, Some(false), None),
            radio_update(UnlockObjectAmount, Some(false), None),
            radio_update(UnhidePopulationAmount, Some(false), None),
            radio_update(UnlockPopulationAmount, Some(false), None),
            radio_update(UnhidePopulationButton, Some(false), None),
            radio_update(UnlockPopulationButton, Some(false), None),
        ],
        TriggerMode::Objects => vec![
            radio_update(Label1, Some(true), None),
            radio_update(Label2, Some(true), None),
            radio_update(UnhideObjectButton, Some(true), Some(true)),
            radio_update(UnlockObjectButton, Some(true), Some(true)),
            radio_update(UnhideObjectAmount, Some(true), Some(true)),
            radio_update(UnlockObjectAmount, Some(true), Some(true)),
            radio_update(UnhidePopulationAmount, None, Some(false)),
            radio_update(UnlockPopulationAmount, None, Some(false)),
            radio_update(UnhidePopulationButton, None, Some(false)),
            radio_update(UnlockPopulationButton, None, Some(false)),
        ],
        TriggerMode::Population => vec![
            radio_update(Label1, Some(true), None),
            radio_update(Label2, Some(true), None),
            radio_update(UnhideObjectButton, None, Some(false)),
            radio_update(UnlockObjectButton, None, Some(false)),
            radio_update(UnhideObjectAmount, None, Some(false)),
            radio_update(UnlockObjectAmount, None, Some(false)),
            radio_update(UnhidePopulationButton, Some(true), Some(true)),
            radio_update(UnlockPopulationButton, Some(true), Some(true)),
            radio_update(UnhidePopulationAmount, Some(true), Some(true)),
            radio_update(UnlockPopulationAmount, Some(true), Some(true)),
        ],
        TriggerMode::Unlock => vec![
            radio_update(Label1, Some(true), None),
            radio_update(Label2, Some(true), None),
            radio_update(UnhideObjectButton, Some(true), Some(true)),
            radio_update(UnlockObjectButton, Some(true), Some(true)),
            radio_update(UnhideObjectAmount, Some(true), Some(false)),
            radio_update(UnlockObjectAmount, Some(true), Some(false)),
            radio_update(UnhidePopulationAmount, None, Some(false)),
            radio_update(UnlockPopulationAmount, None, Some(false)),
            radio_update(UnhidePopulationButton, None, Some(false)),
            radio_update(UnlockPopulationButton, None, Some(false)),
        ],
    };
    TriggerRadioLayout {
        checked: mode,
        updates,
    }
}

/// Result of a `CHECKTRIGGERRADIO` asset selection applied by
/// [`select_trigger_object`] / [`select_trigger_population`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerSelectionEffect {
    /// Role whose button was clicked.
    pub role: TriggerRole,
    /// GUID selected in the `QUICKLOAD` dialog.
    pub asset: Guid,
    /// `true` when the other half was set to the same target as well.
    pub bound_other: bool,
}

/// Apply the `$BTTRIGGERUNHIDEOBJECT` / `$BTTRIGGERUNLOCKOBJECT` selection
/// logic (`CHECKTRIGGERRADIO`, lines 52262–52297).
///
/// The selected object is stored with amount `1`. The other half is set to
/// the same target when it was empty *or* `bind_triggers` (`$G_BIND_TRIGGERS`)
/// is set. `QUICKLOAD` itself is GUI-only; pass its result here.
pub fn select_trigger_object(
    state: &mut TriggerState,
    role: TriggerRole,
    asset: Guid,
    bind_triggers: bool,
) -> TriggerSelectionEffect {
    let selected = TriggerTarget::with_amount(asset, 1);
    let bound_other = match role {
        TriggerRole::Unhide => {
            let other_blank = state.unlock_object.guid.is_none();
            state.unhide_object = selected;
            let bound = other_blank || bind_triggers;
            if bound {
                state.unlock_object = selected;
            }
            bound
        }
        TriggerRole::Unlock => {
            let other_blank = state.unhide_object.guid.is_none();
            state.unlock_object = selected;
            let bound = other_blank || bind_triggers;
            if bound {
                state.unhide_object = selected;
            }
            bound
        }
    };
    TriggerSelectionEffect {
        role,
        asset,
        bound_other,
    }
}

/// Apply the `$BTTRIGGERUNHIDEPOPULATION` / `$BTTRIGGERUNLOCKPOPULATION`
/// selection logic (`CHECKTRIGGERRADIO`, lines 52298–52321).
///
/// The selected population is stored with amount `1`. The other half is set
/// to the same target only when `bind_triggers` is set; unlike object
/// selection, population selection does not auto-bind just because the other
/// field is empty. That asymmetry is intentional in 5.5 and preserved.
pub fn select_trigger_population(
    state: &mut TriggerState,
    role: TriggerRole,
    asset: Guid,
    bind_triggers: bool,
) -> TriggerSelectionEffect {
    let selected = TriggerTarget::with_amount(asset, 1);
    match role {
        TriggerRole::Unhide => {
            state.unhide_population = selected;
            if bind_triggers {
                state.unlock_population = selected;
            }
        }
        TriggerRole::Unlock => {
            state.unlock_population = selected;
            if bind_triggers {
                state.unhide_population = selected;
            }
        }
    }
    TriggerSelectionEffect {
        role,
        asset,
        bound_other: bind_triggers,
    }
}

/// Parent editor for `CHECKTRIGGERRADIO`'s `$BTFINDTRIGGER` handling
/// (lines 52201–52209).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TriggerParent {
    /// Product/Farm/Factory/Item/Ship/Public editor: uses the current `$IGUID`.
    Generic,
    /// Research editor: fixed GUID `118940`, `FORCE = 1`.
    Research,
    /// Docklands editor: fixed GUID `601470`, `FORCE = 1`.
    Docklands,
}

/// `$BTFINDTRIGGER` target mapping (`CHECKTRIGGERRADIO` lines 52201–52209).
/// The legacy find button always calls `FINDTRIGGERS(..., 1)`; pass
/// `force = true` to [`TriggerCacheStore::find_triggers`].
pub fn trigger_guid_for_find(parent: TriggerParent, current_guid: Option<Guid>) -> Option<Guid> {
    match parent {
        TriggerParent::Research => Some(RESEARCH_TRIGGER_ASSET_GUID),
        TriggerParent::Docklands => Some(DOCKLANDS_TRIGGER_ASSET_GUID),
        TriggerParent::Generic => current_guid,
    }
}

// ---------------------------------------------------------------------------
// Participants (UPDATEPARTICIPANT / GETPARTICIPANTNUMFORNAME)
// ---------------------------------------------------------------------------

/// Region radio selected by the participant quick-list row (`UPDATEPARTICIPANT`
/// lines 48289–48302). The strings match the AutoIt region names passed to the
/// region radio handling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParticipantRegion {
    /// `$CMODERATE` / `"Moderate"`.
    Moderate,
    /// `$CCOLONY01` / `"Colony01"`.
    Colony01,
    /// `$CARCTIC` / `"Arctic"`.
    Arctic,
    /// `$CAFRICA` / `"Africa"`.
    Africa,
}

impl ParticipantRegion {
    /// AutoIt region name.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Moderate => "Moderate",
            Self::Colony01 => "Colony01",
            Self::Arctic => "Arctic",
            Self::Africa => "Africa",
        }
    }
}

/// One row of the legacy participant tables (`$ARRPARTICIPANTS*` lines
/// 39253–39258, plus the `UPDATEPARTICIPANT` quick-list constants at lines
/// 48285–48302).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Participant {
    /// `$ARRPARTICIPANTS` key (also the `CBPARTICIPANTS` item text).
    pub key: &'static str,
    /// English friendly name (`$ARRPARTICIPANTSFRIENDLY`).
    pub friendly: &'static str,
    /// German friendly name (`$ARRPARTICIPANTSFRIENDLY_GER`).
    pub friendly_german: &'static str,
    /// `$ARRPARTICIPANTSWORKFORCE` maintenance GUID.
    pub workforce: Guid,
    /// `$ARRPARTICIPANTSRESIDENTS` population GUID written to the trigger.
    pub residents: Guid,
    /// Participant image filename in `res/` (`$ARRPARTICIPANTSGIF` + `.jpg`).
    pub image: &'static str,
    /// `$MARR[$C]`: build-menu GUID placed in the quick-list row.
    pub quick_build_menu: Guid,
    /// `$PARR[$C]`: product GUID placed in the quick-list row.
    pub quick_product: Guid,
    /// Region radio set for this participant (`$CMODERATE`, `$CCOLONY01`,
    /// `$CARCTIC`, `$CAFRICA`).
    pub quick_region: ParticipantRegion,
}

/// The 12 participant rows. The 13th sentinel `""` in the AutoIt arrays
/// terminates the loops and is represented by `None` in the Rust helpers.
pub const PARTICIPANTS: [Participant; 12] = [
    Participant {
        key: "Resident_tier01_atWork",
        friendly: "Farmer",
        friendly_german: "Bauer",
        workforce: Guid::new(1_010_052),
        residents: Guid::new(15_000_000),
        image: "Resident_tier01_atWork.jpg",
        quick_build_menu: Guid::new(25_000_189),
        quick_product: Guid::new(1_000_178),
        quick_region: ParticipantRegion::Moderate,
    },
    Participant {
        key: "Resident_tier02_atWork",
        friendly: "Worker",
        friendly_german: "Arbeiter",
        workforce: Guid::new(1_010_115),
        residents: Guid::new(15_000_001),
        image: "Resident_tier02_atWork.jpg",
        quick_build_menu: Guid::new(25_000_190),
        quick_product: Guid::new(1_010_035),
        quick_region: ParticipantRegion::Moderate,
    },
    Participant {
        key: "Resident_tier03_atWork",
        friendly: "Artisan",
        friendly_german: "Handwerker",
        workforce: Guid::new(1_010_116),
        residents: Guid::new(15_000_002),
        image: "Resident_tier03_atWork.jpg",
        quick_build_menu: Guid::new(25_000_191),
        quick_product: Guid::new(500_010),
        quick_region: ParticipantRegion::Moderate,
    },
    Participant {
        key: "Resident_tier04_atWork",
        friendly: "Engineer",
        friendly_german: "Ingenieur",
        workforce: Guid::new(1_010_117),
        residents: Guid::new(15_000_003),
        image: "Resident_tier04_atWork.jpg",
        quick_build_menu: Guid::new(25_000_192),
        quick_product: Guid::new(500_016),
        quick_region: ParticipantRegion::Moderate,
    },
    Participant {
        key: "Resident_tier05_atWork",
        friendly: "Investor",
        friendly_german: "Investor",
        workforce: Guid::new(1_010_128),
        residents: Guid::new(15_000_004),
        image: "Resident_tier05_atWork.jpg",
        quick_build_menu: Guid::new(500_447),
        quick_product: Guid::new(1_010_489),
        quick_region: ParticipantRegion::Moderate,
    },
    Participant {
        key: "SA_Resident_tier01_atWork",
        friendly: "Journalero",
        friendly_german: "Journalero",
        workforce: Guid::new(1_010_366),
        residents: Guid::new(15_000_005),
        image: "SA_Resident_tier01_atWork.jpg",
        quick_build_menu: Guid::new(25_000_193),
        quick_product: Guid::new(101_308),
        quick_region: ParticipantRegion::Colony01,
    },
    Participant {
        key: "SA_Resident_tier02_atWork",
        friendly: "Obrero",
        friendly_german: "Obrero",
        workforce: Guid::new(1_010_367),
        residents: Guid::new(15_000_006),
        image: "SA_Resident_tier02_atWork.jpg",
        quick_build_menu: Guid::new(25_000_194),
        quick_product: Guid::new(101_309),
        quick_region: ParticipantRegion::Colony01,
    },
    Participant {
        key: "Arctic_Resident_tier01_atWork",
        friendly: "Explorer",
        friendly_german: "Entdecker",
        workforce: Guid::new(112_653),
        residents: Guid::new(112_642),
        image: "Arctic_Resident_tier01_atWork.jpg",
        quick_build_menu: Guid::new(112_790),
        quick_product: Guid::new(112_113),
        quick_region: ParticipantRegion::Arctic,
    },
    Participant {
        key: "Arctic_Resident_tier02_atWork",
        friendly: "Technician",
        friendly_german: "Techniker",
        workforce: Guid::new(112_654),
        residents: Guid::new(112_643),
        image: "Arctic_Resident_tier02_atWork.jpg",
        quick_build_menu: Guid::new(112_791),
        quick_product: Guid::new(112_685),
        quick_region: ParticipantRegion::Arctic,
    },
    Participant {
        key: "Africa_Resident_tier01",
        friendly: "Shepherd",
        friendly_german: "Hirte",
        workforce: Guid::new(114_340),
        residents: Guid::new(114_329),
        image: "Africa_Resident_tier01.jpg",
        quick_build_menu: Guid::new(114_553),
        quick_product: Guid::new(114_523),
        quick_region: ParticipantRegion::Africa,
    },
    Participant {
        key: "Africa_Resident_tier02",
        friendly: "Elder",
        friendly_german: "Älteste",
        workforce: Guid::new(114_341),
        residents: Guid::new(114_330),
        image: "Africa_Resident_tier02.jpg",
        quick_build_menu: Guid::new(114_554),
        quick_product: Guid::new(119_029),
        quick_region: ParticipantRegion::Africa,
    },
    Participant {
        // Africa's third tier is the Scholar; its special building is the
        // Research Center in the Moderate region and 502107 is the
        // "moderate construction menu Scholars (tier)" (verified against
        // retail assets.xml). The `Case 0, 1, 2, 3, 4, 11` grouping in
        // UPDATEPARTICIPANT is therefore intentional, not an off-by-one.
        key: "Africa_Resident_tier03",
        friendly: "Scholar",
        friendly_german: "Gelehrte",
        workforce: Guid::new(124_478),
        residents: Guid::new(118_745),
        image: "Africa_Resident_tier03.jpg",
        quick_build_menu: Guid::new(502_107),
        quick_product: Guid::new(118_938),
        quick_region: ParticipantRegion::Moderate,
    },
];

/// `GETPARTICIPANTNUMFORNAME` (lines 50083–50092): first participant whose key
/// contains `name`, case-insensitively (`StringInStr` default). Returns `None`
/// for the legacy `-1` and for an empty name (the legacy empty-string match
/// would have selected the first row, which is never intended).
pub fn participant_num_for_name(name: &str) -> Option<usize> {
    if name.is_empty() {
        return None;
    }
    let needle = name.to_lowercase();
    PARTICIPANTS
        .iter()
        .position(|participant| participant.key.to_lowercase().contains(&needle))
}

/// Case-insensitive exact lookup used by `UPDATEPARTICIPANT`'s
/// `$LINE = $ARRPARTICIPANTS[$C]` loop (AutoIt `=` is case-insensitive).
pub fn participant_for_key(name: &str) -> Option<&'static Participant> {
    PARTICIPANTS
        .iter()
        .find(|participant| participant.key.eq_ignore_ascii_case(name))
}

/// The build-menu listview row created by `UPDATEPARTICIPANT` (line 48288):
/// `TEXTFORID($MARR[$C]) | GT("before") | TEXTFORID($PARR[$C]) | $MARR[$C] |
/// $PARR[$C] | 0 | 1`.
///
/// `position` holds the English source key `"before"`; a native GUI can
/// replace it with its translated string.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParticipantBuildMenuRow {
    /// `TEXTFORID($MARR[$C])`.
    pub maintenance_name: String,
    /// `GT("before")` (English default).
    pub position: String,
    /// `TEXTFORID($PARR[$C])`.
    pub product_name: String,
    /// `$MARR[$C]` (build-menu GUID).
    pub maintenance_guid: Option<Guid>,
    /// `$PARR[$C]` (product GUID).
    pub product_guid: Option<Guid>,
    /// Listview flag column (always `0`).
    pub flag: u8,
    /// Listview default-position column (always `1`).
    pub default_pos: u8,
}

impl ParticipantBuildMenuRow {
    /// The seven listview columns in legacy order.
    pub fn columns(&self) -> [String; 7] {
        [
            self.maintenance_name.clone(),
            self.position.clone(),
            self.product_name.clone(),
            self.maintenance_guid
                .map(|guid| guid.to_string())
                .unwrap_or_default(),
            self.product_guid
                .map(|guid| guid.to_string())
                .unwrap_or_default(),
            self.flag.to_string(),
            self.default_pos.to_string(),
        ]
    }

    /// The seven columns joined with `|` (the `GUICtrlCreateListViewItem`
    /// string).
    pub fn pipe_line(&self) -> String {
        self.columns().join("|")
    }
}

/// Non-GUI result of `UPDATEPARTICIPANT` with `$CPARTICIPANTSQUICK` checked
/// (lines 48266–48302).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ParticipantQuickUpdate {
    /// Matched participant; `None` for the sentinel index 12 (unknown name).
    pub participant: Option<Participant>,
    /// Radio set by the quick path (always [`TriggerMode::Population`]).
    pub mode: TriggerMode,
    /// State update: population radio, and when matched both population
    /// targets set to the resident GUID with amount `1`.
    pub update: TriggerStateUpdate,
    /// Maintenance GUID (`$ARRPARTICIPANTSWORKFORCE`) for the maintenance
    /// picture/field.
    pub maintenance_guid: Option<Guid>,
    /// Build-menu row created in `$LBUILDMENULIST` (always created, blank for
    /// an unknown participant).
    pub build_menu: ParticipantBuildMenuRow,
    /// Region radio for a matched participant.
    pub region: Option<ParticipantRegion>,
}

impl ParticipantQuickUpdate {
    /// Apply the trigger-state part onto the current state.
    pub fn apply_to(&self, state: &mut TriggerState) {
        self.update.apply_to(state);
    }
}

/// `UPDATEPARTICIPANT` (lines 48264–48304) quick-select path: given the
/// selected `$LINE` participant key and a name dictionary, compute the radio,
/// trigger targets, maintenance GUID and build-menu row.
///
/// GUI-only parts of the legacy function (participant image, maintenance
/// bitmap, listview insertion, `GUICtrlSetData`) are left to the native GUI.
pub fn participant_quick_update(name: &str, names: &TriggerNames) -> ParticipantQuickUpdate {
    let participant = participant_for_key(name).copied();
    let mut update = TriggerStateUpdate {
        mode: Some(TriggerMode::Population),
        ..TriggerStateUpdate::default()
    };
    if let Some(participant) = participant {
        let target = TriggerTargetUpdate {
            guid: Some(participant.residents),
            amount: Some(1),
        };
        update.unhide_population = target;
        update.unlock_population = target;
    }
    let build_menu = match participant {
        Some(participant) => ParticipantBuildMenuRow {
            maintenance_name: names.text_for(participant.quick_build_menu),
            position: "before".to_owned(),
            product_name: names.text_for(participant.quick_product),
            maintenance_guid: Some(participant.quick_build_menu),
            product_guid: Some(participant.quick_product),
            flag: 0,
            default_pos: 1,
        },
        None => ParticipantBuildMenuRow {
            maintenance_name: String::new(),
            position: "before".to_owned(),
            product_name: String::new(),
            maintenance_guid: None,
            product_guid: None,
            flag: 0,
            default_pos: 1,
        },
    };
    ParticipantQuickUpdate {
        participant,
        mode: TriggerMode::Population,
        update,
        maintenance_guid: participant.map(|participant| participant.workforce),
        build_menu,
        region: participant.map(|participant| participant.quick_region),
    }
}

// ---------------------------------------------------------------------------
// ModToolTrigger persistence (GETTRIGGERS call site)
// ---------------------------------------------------------------------------

/// Serialize the trigger part of a `ModToolTrigger` element
/// (`SAVEMODTOOLDATA`, lines 48756–48766): `GETTRIGGERS()` followed by the
/// eight fields in the order unhide-object GUI/amount, unlock-object GUI/
/// amount, unhide-population GUI/amount, unlock-population GUI/amount, joined
/// with `;` and without the trailing separator.
pub fn modtool_trigger_string(state: &TriggerState) -> String {
    [
        get_triggers_line(Some(state.mode)).to_owned(),
        option_guid_text(state.unhide_object.guid),
        option_amount_text(state.unhide_object.amount),
        option_guid_text(state.unlock_object.guid),
        option_amount_text(state.unlock_object.amount),
        option_guid_text(state.unhide_population.guid),
        option_amount_text(state.unhide_population.amount),
        option_guid_text(state.unlock_population.guid),
        option_amount_text(state.unlock_population.amount),
    ]
    .join(";")
}

/// Parse a `ModToolTrigger` element value back into a [`TriggerState`].
///
/// Mirrors the load code at lines 48920–48947 (radio `"0"`/`"3"` → always
/// true, `"1"` → objects, `"2"` → population, `"4"` → unlock; missing trailing
/// fields become empty). Unlike the legacy code, an unknown mode or a
/// non-numeric field is a structured error instead of silently leaving stale
/// UI state.
pub fn parse_modtool_trigger_string(value: &str) -> Result<TriggerState, TriggerError> {
    let fields: Vec<&str> = value.split(';').collect();
    let field = |index: usize| fields.get(index).map(|text| text.trim()).unwrap_or("");
    let mode = match field(0) {
        "0" | "3" => TriggerMode::AlwaysTrue,
        "1" => TriggerMode::Objects,
        "2" => TriggerMode::Population,
        "4" => TriggerMode::Unlock,
        other => {
            return Err(TriggerError::InvalidValue {
                field: "trigger mode".to_owned(),
                value: other.to_owned(),
            });
        }
    };
    let parse_guid = |index: usize, name: &str| -> Result<Option<Guid>, TriggerError> {
        let raw = field(index);
        if raw.is_empty() {
            return Ok(None);
        }
        parse_guid_text(raw)
            .map(Some)
            .ok_or_else(|| TriggerError::InvalidValue {
                field: name.to_owned(),
                value: raw.to_owned(),
            })
    };
    let parse_amount = |index: usize, name: &str| -> Result<Option<u32>, TriggerError> {
        let raw = field(index);
        if raw.is_empty() {
            return Ok(None);
        }
        parse_u32_text(raw)
            .map(Some)
            .ok_or_else(|| TriggerError::InvalidValue {
                field: name.to_owned(),
                value: raw.to_owned(),
            })
    };
    Ok(TriggerState {
        mode,
        unhide_object: TriggerTarget {
            guid: parse_guid(1, "unhide object GUID")?,
            amount: parse_amount(2, "unhide object amount")?,
        },
        unlock_object: TriggerTarget {
            guid: parse_guid(3, "unlock object GUID")?,
            amount: parse_amount(4, "unlock object amount")?,
        },
        unhide_population: TriggerTarget {
            guid: parse_guid(5, "unhide population GUID")?,
            amount: parse_amount(6, "unhide population amount")?,
        },
        unlock_population: TriggerTarget {
            guid: parse_guid(7, "unlock population GUID")?,
            amount: parse_amount(8, "unlock population amount")?,
        },
    })
}

// ---------------------------------------------------------------------------
// Trigger asset reading (real retail assets, trigger definitions)
// ---------------------------------------------------------------------------

/// One `<TriggerCondition>` from a trigger asset or generated trigger.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerConditionRecord {
    /// Explicit `<Template>` text, `None` for an auto-create condition
    /// (`<IsBaseAutoCreateAsset>1</IsBaseAutoCreateAsset>`).
    pub template: Option<String>,
    /// Parsed condition kind and values.
    pub condition: TriggerCondition,
}

impl TriggerConditionRecord {
    /// Explicit template, or the canonical name inferred from the condition
    /// descriptor (or an explicit other template).
    pub fn effective_template(&self) -> Option<String> {
        if let Some(template) = &self.template
            && !template.is_empty()
        {
            return Some(template.clone());
        }
        match &self.condition {
            TriggerCondition::AlwaysTrue => Some("ConditionAlwaysTrue".to_owned()),
            TriggerCondition::Event { .. } => Some("ConditionEvent".to_owned()),
            TriggerCondition::Unlocked { .. } => Some("ConditionUnlocked".to_owned()),
            TriggerCondition::PlayerCounter { .. } => Some("ConditionPlayerCounter".to_owned()),
            TriggerCondition::Other { template } if !template.is_empty() => Some(template.clone()),
            TriggerCondition::Other { .. } => None,
        }
    }
}

/// Parsed trigger condition (`TriggerCondition/Values`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TriggerCondition {
    /// `ConditionAlwaysTrue` (empty descriptor, or `<ConditionAlwaysTrue/>`).
    AlwaysTrue,
    /// `ConditionEvent`; values may be absent for other event types (for
    /// example `NewspaperMinIntervalEnded`).
    Event {
        /// Inner `<ConditionEvent>` event name (e.g. `ObjectBuilt`).
        event: Option<String>,
        /// `ContextAsset` GUID.
        context_asset: Option<Guid>,
        /// `EventCount`.
        event_count: Option<u32>,
    },
    /// `ConditionUnlocked`; `UnlockNeeded` is the object that must be
    /// available.
    Unlocked {
        /// `UnlockNeeded` GUID.
        unlock_needed: Option<Guid>,
    },
    /// `ConditionPlayerCounter`; `Context` is a population GUID.
    PlayerCounter {
        /// `PlayerCounter` (e.g. `PopulationByLevel`).
        player_counter: Option<String>,
        /// `Context` population GUID.
        context: Option<Guid>,
        /// `CounterAmount`.
        counter_amount: Option<u32>,
    },
    /// Any other condition template (for example `ConditionIsDLCActive`).
    Other {
        /// Explicit template name, or empty when an auto-create condition had
        /// no recognized descriptor.
        template: String,
    },
}

/// One `<TriggerAction>` of a trigger asset.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerActionRecord {
    /// `<Template>` of the action.
    pub template: Option<String>,
    /// `ActionUnlockAsset/UnlockAssets/Item/Asset` GUIDs, in order.
    pub unlock_assets: Vec<Guid>,
    /// `ActionUnlockAsset/UnhideAssets/Item/Asset` GUIDs, in order.
    pub unhide_assets: Vec<Guid>,
    /// `ActionUnlockAsset/UnlockGroups/Item/Group` raw values (they may be
    /// signed 32-bit group IDs).
    pub unlock_groups: Vec<String>,
    /// `ActionRegisterTrigger/TriggerAsset` GUIDs, in order.
    pub register_trigger_assets: Vec<Guid>,
}

/// Parsed `<Asset><Template>Trigger</Template>…</Asset>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerAssetRecord {
    /// `Values/Standard/GUID`.
    pub guid: Option<Guid>,
    /// `Values/Standard/Name`.
    pub name: Option<String>,
    /// `Values/Standard/IconFilename`.
    pub icon_filename: Option<String>,
    /// All trigger conditions in document order.
    pub conditions: Vec<TriggerConditionRecord>,
    /// All trigger actions (`TriggerActions/Item/TriggerAction`) in order.
    pub actions: Vec<TriggerActionRecord>,
    /// `<Trigger><ResetTrigger>` is present (retail triggers usually have it;
    /// generated triggers do not).
    pub has_reset_trigger: bool,
    /// `<Values><TriggerSetup>` is present.
    pub has_trigger_setup: bool,
}

impl TriggerAssetRecord {
    /// First condition, if any (the one `MODTRIGGERFROMFILE` dispatches on and
    /// `IMPORTTRIGGERS` reads).
    pub fn primary_condition(&self) -> Option<&TriggerConditionRecord> {
        self.conditions.first()
    }

    /// All asset GUIDs unlocked by `ActionUnlockAsset` actions.
    pub fn unlock_assets(&self) -> Vec<Guid> {
        let mut assets = Vec::new();
        for action in &self.actions {
            assets.extend(action.unlock_assets.iter().copied());
        }
        assets
    }

    /// All asset GUIDs unhidden by `ActionUnlockAsset` actions.
    pub fn unhide_assets(&self) -> Vec<Guid> {
        let mut assets = Vec::new();
        for action in &self.actions {
            assets.extend(action.unhide_assets.iter().copied());
        }
        assets
    }
}

/// True for an `<Asset>` whose direct `<Template>` child is `Trigger`
/// (`//Asset[Template="Trigger"]`).
fn is_trigger_asset_node(document: &Document, node: NodeId) -> bool {
    document.name(node) == Some("Asset")
        && document
            .child_text(node, "Template")
            .is_some_and(|template| template.trim() == TRIGGER_TEMPLATE)
}

/// Every element node of the document (including all top-level roots), in
/// document order.
fn all_element_nodes(document: &Document) -> Vec<NodeId> {
    let mut nodes = Vec::new();
    for root in document.root_elements() {
        if document.name(root).is_some() {
            nodes.push(root);
        }
        nodes.extend(
            document
                .descendants(root)
                .filter(|&node| document.name(node).is_some()),
        );
    }
    nodes
}

/// Trimmed, non-empty text at a direct-child path.
fn value_at_path(document: &Document, node: NodeId, path: &[&str]) -> Option<String> {
    let text = document.path_text(node, path)?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

/// Tolerant GUID parse at a path (invalid values become `None`).
fn guid_text_at(document: &Document, node: NodeId, path: &[&str]) -> Option<Guid> {
    value_at_path(document, node, path).and_then(|text| parse_guid_text(&text))
}

/// Tolerant amount parse at a path (invalid values become `None`).
fn u32_text_at(document: &Document, node: NodeId, path: &[&str]) -> Option<u32> {
    value_at_path(document, node, path).and_then(|text| parse_u32_text(&text))
}

fn event_values(document: &Document, node: NodeId) -> TriggerCondition {
    TriggerCondition::Event {
        event: value_at_path(
            document,
            node,
            &["Values", "ConditionEvent", "ConditionEvent"],
        ),
        context_asset: guid_text_at(
            document,
            node,
            &["Values", "ConditionEvent", "ContextAsset"],
        ),
        event_count: u32_text_at(document, node, &["Values", "ConditionEvent", "EventCount"]),
    }
}

fn player_counter_values(document: &Document, node: NodeId) -> TriggerCondition {
    TriggerCondition::PlayerCounter {
        player_counter: value_at_path(
            document,
            node,
            &["Values", "ConditionPlayerCounter", "PlayerCounter"],
        ),
        context: guid_text_at(
            document,
            node,
            &["Values", "ConditionPlayerCounter", "Context"],
        ),
        counter_amount: u32_text_at(
            document,
            node,
            &["Values", "ConditionPlayerCounter", "CounterAmount"],
        ),
    }
}

fn unlocked_values(document: &Document, node: NodeId) -> TriggerCondition {
    TriggerCondition::Unlocked {
        unlock_needed: guid_text_at(
            document,
            node,
            &["Values", "ConditionUnlocked", "UnlockNeeded"],
        ),
    }
}

fn infer_condition(document: &Document, node: NodeId) -> TriggerCondition {
    for descendant in document.descendants(node) {
        if document.name(descendant).is_none() {
            continue;
        }
        match document.name(descendant) {
            Some("ConditionAlwaysTrue") => return TriggerCondition::AlwaysTrue,
            Some("ConditionEvent") => return event_values(document, node),
            Some("ConditionUnlocked") => return unlocked_values(document, node),
            Some("ConditionPlayerCounter") => return player_counter_values(document, node),
            _ => {}
        }
    }
    TriggerCondition::Other {
        template: String::new(),
    }
}

/// Parse one `<TriggerCondition>` element.
fn trigger_condition_record(document: &Document, node: NodeId) -> TriggerConditionRecord {
    let template = value_at_path(document, node, &["Template"]);
    let condition = match template.as_deref() {
        Some("ConditionAlwaysTrue") => TriggerCondition::AlwaysTrue,
        Some("ConditionEvent") => event_values(document, node),
        Some("ConditionUnlocked") => unlocked_values(document, node),
        Some("ConditionPlayerCounter") => player_counter_values(document, node),
        Some(other) => TriggerCondition::Other {
            template: other.to_owned(),
        },
        None => infer_condition(document, node),
    };
    TriggerConditionRecord {
        template,
        condition,
    }
}

/// Collect `Item/<value>` GUIDs under `container`.
fn collect_item_guids(document: &Document, container: NodeId) -> Vec<Guid> {
    let mut guids = Vec::new();
    for item in document.children_named(container, "Item") {
        for value in document.children_named(item, "Asset") {
            if let Some(guid) = document
                .text_content(value)
                .and_then(|text| parse_guid_text(text.trim()))
            {
                guids.push(guid);
            }
        }
    }
    guids
}

/// Collect `Item/<value>` raw text values under `container`.
fn collect_item_texts(document: &Document, container: NodeId, value_name: &str) -> Vec<String> {
    let mut values = Vec::new();
    for item in document.children_named(container, "Item") {
        for value in document.children_named(item, value_name) {
            if let Some(text) = document.text_content(value) {
                let text = text.trim();
                if !text.is_empty() {
                    values.push(text.to_owned());
                }
            }
        }
    }
    values
}

fn read_trigger_action(document: &Document, action: NodeId) -> TriggerActionRecord {
    let template = value_at_path(document, action, &["Template"]);
    let values = document.child(action, "Values");
    let action_unlock = values.and_then(|values| document.child(values, "ActionUnlockAsset"));
    let mut unlock_assets = Vec::new();
    let mut unhide_assets = Vec::new();
    let mut unlock_groups = Vec::new();
    if let Some(action_unlock) = action_unlock {
        if let Some(container) = document.child(action_unlock, "UnlockAssets") {
            unlock_assets.extend(collect_item_guids(document, container));
        }
        if let Some(container) = document.child(action_unlock, "UnhideAssets") {
            unhide_assets.extend(collect_item_guids(document, container));
        }
        if let Some(container) = document.child(action_unlock, "UnlockGroups") {
            unlock_groups.extend(collect_item_texts(document, container, "Group"));
        }
    }
    let mut register_trigger_assets = Vec::new();
    if let Some(register) =
        values.and_then(|values| document.child(values, "ActionRegisterTrigger"))
    {
        for value in document.children_named(register, "TriggerAsset") {
            if let Some(guid) = document
                .text_content(value)
                .and_then(|text| parse_guid_text(text.trim()))
            {
                register_trigger_assets.push(guid);
            }
        }
    }
    TriggerActionRecord {
        template,
        unlock_assets,
        unhide_assets,
        unlock_groups,
        register_trigger_assets,
    }
}

/// Read a trigger asset from an `Asset` node. Tolerant: missing or
/// non-numeric values become `None`/are skipped; the caller decides whether a
/// value is required.
pub fn read_trigger_asset(document: &Document, asset_node: NodeId) -> TriggerAssetRecord {
    let guid = guid_text_at(document, asset_node, &["Values", "Standard", "GUID"]);
    let name = value_at_path(document, asset_node, &["Values", "Standard", "Name"]);
    let icon_filename = value_at_path(
        document,
        asset_node,
        &["Values", "Standard", "IconFilename"],
    );
    let mut conditions = Vec::new();
    let mut actions = Vec::new();
    let mut has_reset_trigger = false;
    if let Some(trigger) = document.find_path(asset_node, &["Values", "Trigger"]) {
        for node in document.descendants_named(trigger, "TriggerCondition") {
            conditions.push(trigger_condition_record(document, node));
        }
        has_reset_trigger = document.child(trigger, "ResetTrigger").is_some();
        if let Some(trigger_actions) = document.child(trigger, "TriggerActions") {
            for item in document.children_named(trigger_actions, "Item") {
                for action in document.children_named(item, "TriggerAction") {
                    actions.push(read_trigger_action(document, action));
                }
            }
        }
    }
    let has_trigger_setup = document
        .find_path(asset_node, &["Values", "TriggerSetup"])
        .is_some();
    TriggerAssetRecord {
        guid,
        name,
        icon_filename,
        conditions,
        actions,
        has_reset_trigger,
        has_trigger_setup,
    }
}

/// Collect every `<Asset><Template>Trigger</Template>…</Asset>` in document
/// order (used for real retail validation and trigger definition search).
pub fn collect_trigger_assets(document: &Document) -> Vec<TriggerAssetRecord> {
    all_element_nodes(document)
        .into_iter()
        .filter(|&node| is_trigger_asset_node(document, node))
        .map(|node| read_trigger_asset(document, node))
        .collect()
}

// ---------------------------------------------------------------------------
// MODTRIGGERFROMFILE
// ---------------------------------------------------------------------------

/// Result of `MODTRIGGERFROMFILE` (lines 44010–44071): the trigger template
/// that was recognized and the partial state update it defines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerFileRead {
    /// Effective template of the first trigger condition (explicit, or
    /// inferred from the condition descriptor when `<Template>` is absent).
    pub template: Option<String>,
    /// Explicit `<Template>` text of the first trigger condition, if present.
    pub explicit_template: Option<String>,
    /// Partial state update; `None` when the file has no recognized trigger
    /// condition.
    pub update: Option<TriggerStateUpdate>,
    /// Number of `<TriggerCondition>` elements in the document.
    pub condition_count: usize,
    /// `Standard/GUID` of the first `Template=Trigger` asset, when present.
    pub trigger_guid: Option<Guid>,
    /// All `Template=Trigger` asset GUIDs in the document.
    pub trigger_guids: Vec<Guid>,
}

impl TriggerFileRead {
    /// Apply the parsed update onto an existing state (the legacy function
    /// only assigns fields that exist in the file).
    pub fn apply_to(&self, state: &mut TriggerState) {
        if let Some(update) = &self.update {
            update.apply_to(state);
        }
    }
}

fn condition_nodes(document: &Document) -> Vec<NodeId> {
    all_element_nodes(document)
        .into_iter()
        .filter(|&node| document.name(node) == Some("TriggerCondition"))
        .collect()
}

fn error_guid(field: &str, value: &str) -> TriggerError {
    TriggerError::InvalidValue {
        field: field.to_owned(),
        value: value.to_owned(),
    }
}

fn error_amount(field: &str, value: &str) -> TriggerError {
    TriggerError::InvalidValue {
        field: field.to_owned(),
        value: value.to_owned(),
    }
}

fn required_guid_at(
    document: &Document,
    node: NodeId,
    path: &[&str],
    field: &str,
) -> Result<Option<Guid>, TriggerError> {
    match value_at_path(document, node, path) {
        Some(text) => parse_guid_text(&text)
            .map(Some)
            .ok_or_else(|| error_guid(field, &text)),
        None => Ok(None),
    }
}

fn required_amount_at(
    document: &Document,
    node: NodeId,
    path: &[&str],
    field: &str,
) -> Result<Option<u32>, TriggerError> {
    match value_at_path(document, node, path) {
        Some(text) => parse_u32_text(&text)
            .map(Some)
            .ok_or_else(|| error_amount(field, &text)),
        None => Ok(None),
    }
}

/// Event target of one condition: `ContextAsset` and `EventCount`.
fn apply_event_target(
    document: &Document,
    node: NodeId,
    target: &mut TriggerTargetUpdate,
) -> Result<(), TriggerError> {
    target.guid = required_guid_at(
        document,
        node,
        &["Values", "ConditionEvent", "ContextAsset"],
        "ContextAsset",
    )?;
    target.amount = required_amount_at(
        document,
        node,
        &["Values", "ConditionEvent", "EventCount"],
        "EventCount",
    )?;
    Ok(())
}

/// Unlock target of one condition. The canonical `ConditionUnlocked` path is
/// authoritative (fixing the 5.5 `ConditionEvent` path bug); the legacy path
/// is accepted as a fallback for files written against the buggy reader.
fn apply_unlocked_target(
    document: &Document,
    node: NodeId,
    target: &mut TriggerTargetUpdate,
) -> Result<(), TriggerError> {
    let value = value_at_path(
        document,
        node,
        &["Values", "ConditionUnlocked", "UnlockNeeded"],
    )
    .or_else(|| {
        value_at_path(
            document,
            node,
            &["Values", "ConditionEvent", "UnlockNeeded"],
        )
    });
    target.guid = match value {
        Some(text) => {
            Some(parse_guid_text(&text).ok_or_else(|| error_guid("UnlockNeeded", &text))?)
        }
        None => None,
    };
    Ok(())
}

/// Population target of one condition: `Context` and `CounterAmount`.
fn apply_population_target(
    document: &Document,
    node: NodeId,
    target: &mut TriggerTargetUpdate,
) -> Result<(), TriggerError> {
    target.guid = required_guid_at(
        document,
        node,
        &["Values", "ConditionPlayerCounter", "Context"],
        "Context",
    )?;
    target.amount = required_amount_at(
        document,
        node,
        &["Values", "ConditionPlayerCounter", "CounterAmount"],
        "CounterAmount",
    )?;
    Ok(())
}

fn read_trigger_state_document(document: &Document) -> Result<TriggerFileRead, TriggerError> {
    let nodes = condition_nodes(document);
    let records: Vec<TriggerConditionRecord> = nodes
        .iter()
        .map(|&node| trigger_condition_record(document, node))
        .collect();
    let assets = collect_trigger_assets(document);
    let trigger_guids: Vec<Guid> = assets.iter().filter_map(|asset| asset.guid).collect();
    let mut read = TriggerFileRead {
        template: None,
        explicit_template: None,
        update: None,
        condition_count: nodes.len(),
        trigger_guid: trigger_guids.first().copied(),
        trigger_guids,
    };
    let Some(first) = records.first() else {
        return Ok(read);
    };
    read.template = first.effective_template();
    read.explicit_template = first.template.clone();
    let second = nodes.get(1).copied();

    let update = match &first.condition {
        TriggerCondition::AlwaysTrue => Some(TriggerStateUpdate {
            mode: Some(TriggerMode::AlwaysTrue),
            ..TriggerStateUpdate::default()
        }),
        TriggerCondition::Event { .. } => {
            let mut update = TriggerStateUpdate {
                mode: Some(TriggerMode::Objects),
                ..TriggerStateUpdate::default()
            };
            apply_event_target(document, nodes[0], &mut update.unhide_object)?;
            if let Some(second) = second {
                apply_event_target(document, second, &mut update.unlock_object)?;
            }
            Some(update)
        }
        TriggerCondition::Unlocked { .. } => {
            let mut update = TriggerStateUpdate {
                mode: Some(TriggerMode::Unlock),
                ..TriggerStateUpdate::default()
            };
            apply_unlocked_target(document, nodes[0], &mut update.unhide_object)?;
            if let Some(second) = second {
                apply_unlocked_target(document, second, &mut update.unlock_object)?;
            }
            Some(update)
        }
        TriggerCondition::PlayerCounter { .. } => {
            let mut update = TriggerStateUpdate {
                mode: Some(TriggerMode::Population),
                ..TriggerStateUpdate::default()
            };
            apply_population_target(document, nodes[0], &mut update.unhide_population)?;
            if let Some(second) = second {
                apply_population_target(document, second, &mut update.unlock_population)?;
            }
            Some(update)
        }
        TriggerCondition::Other { .. } => None,
    };
    read.update = update;
    Ok(read)
}

/// `MODTRIGGERFROMFILE` (lines 44010–44071) on in-memory XML.
///
/// Reads the first `TriggerCondition` to choose the mode and the first two
/// conditions for the unhide/unlock pair:
///
/// * `ConditionAlwaysTrue` → [`TriggerMode::AlwaysTrue`].
/// * `ConditionEvent` → [`TriggerMode::Objects`], `ContextAsset`/`EventCount`
///   of conditions 1 and 2 → unhide/unlock object targets.
/// * `ConditionUnlocked` → [`TriggerMode::Unlock`], `UnlockNeeded` of
///   conditions 1 and 2 → unhide/unlock object targets (fixed path).
/// * `ConditionPlayerCounter` → [`TriggerMode::Population`],
///   `Context`/`CounterAmount` → unhide/unlock population targets.
///
/// Anything else (or a file without any `TriggerCondition`) yields
/// `update: None` and leaves the caller's state untouched, like the legacy
/// no-op switch branch. Malformed XML and non-numeric values are errors.
pub fn read_trigger_state(xml: &str) -> Result<TriggerFileRead, TriggerError> {
    let document = parse_utf8_document(xml, "<trigger state>")?;
    read_trigger_state_document(&document)
}

/// `MODTRIGGERFROMFILE` (lines 44010–44071) reading a file. Encoding is
/// detected by the tolerant DOM (UTF-8, UTF-16, Windows-1252); MSXML-level
/// well-formedness is required, as in the legacy loader.
pub fn read_trigger_state_file(path: &Path) -> Result<TriggerFileRead, TriggerError> {
    let bytes = fs::read(path).map_err(|source| TriggerError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    let source = path.display().to_string();
    let document = parse_well_formed_bytes(&bytes, &source)?;
    read_trigger_state_document(&document)
}

// ---------------------------------------------------------------------------
// IMPORTTRIGGERS
// ---------------------------------------------------------------------------

/// Legacy `$TRIGGERINFO` result of `IMPORTTRIGGERS` for population triggers:
/// `[G_TRIGGER_TYPE_POPULATION, G_TRIGGER_ACTION_UNHIDE|UNLOCK, amount,
/// population GUID]` (lines 63502–63516). Other condition kinds have richer
/// state in [`TriggerImport::update`] and leave `info` as `None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportedTriggerInfo {
    /// `$G_TRIGGER_TYPE_POPULATION` (always [`TriggerMode::Population`] here).
    pub trigger_type: TriggerMode,
    /// `$G_TRIGGER_ACTION_UNHIDE` (5) for role `Unhide`, `…_UNLOCK` (4) for
    /// role `Unlock`.
    pub action_code: u8,
    /// `CounterAmount`.
    pub amount: u32,
    /// `Context` population GUID.
    pub population_guid: Guid,
}

/// Result of `IMPORTTRIGGERS` (lines 63483–63519) for one trigger definition
/// file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerImport {
    /// Role passed to the import: `Unlock` = legacy mode 0 (sets both sides),
    /// `Unhide` = legacy mode 1 (sets the unhide side only).
    pub role: TriggerRole,
    /// Trigger definition file that was imported.
    pub file: PathBuf,
    /// `Standard/GUID` of the first trigger asset in the file, when present.
    pub trigger_guid: Option<Guid>,
    /// Effective template of the first condition.
    pub template: Option<String>,
    /// State update; `None` when the file has no supported condition.
    pub update: Option<TriggerStateUpdate>,
    /// Legacy four-field population info, when applicable.
    pub info: Option<ImportedTriggerInfo>,
}

impl TriggerImport {
    /// Apply the imported state update onto the current state.
    pub fn apply_to(&self, state: &mut TriggerState) {
        if let Some(update) = &self.update {
            update.apply_to(state);
        }
    }
}

fn import_from_read(read: &TriggerFileRead, path: &Path, role: TriggerRole) -> TriggerImport {
    let base = TriggerImport {
        role,
        file: path.to_path_buf(),
        trigger_guid: read.trigger_guid,
        template: read.template.clone(),
        update: None,
        info: None,
    };
    let Some(update) = &read.update else {
        return base;
    };
    let Some(mode) = update.mode else {
        return base;
    };
    let mut imported = TriggerStateUpdate {
        mode: Some(mode),
        ..TriggerStateUpdate::default()
    };
    let mut info = None;
    match mode {
        TriggerMode::AlwaysTrue => {}
        TriggerMode::Objects | TriggerMode::Unlock => {
            // The first condition describes the target; mode 0 binds both
            // halves, mode 1 only overrides the unhide half.
            let target = TriggerTargetUpdate::from_target(TriggerTarget {
                guid: update.unhide_object.guid,
                amount: update.unhide_object.amount,
            });
            imported.unhide_object = target;
            if role == TriggerRole::Unlock {
                imported.unlock_object = target;
            }
        }
        TriggerMode::Population => {
            let target = TriggerTargetUpdate::from_target(TriggerTarget {
                guid: update.unhide_population.guid,
                amount: update.unhide_population.amount,
            });
            imported.unhide_population = target;
            if role == TriggerRole::Unlock {
                imported.unlock_population = target;
            }
            if let (Some(population_guid), Some(amount)) = (target.guid, target.amount) {
                info = Some(ImportedTriggerInfo {
                    trigger_type: TriggerMode::Population,
                    action_code: role.cache_action_code(),
                    amount,
                    population_guid,
                });
            }
        }
    }
    TriggerImport {
        update: Some(imported),
        info,
        ..base
    }
}

/// `IMPORTTRIGGERS` (lines 63483–63519) for an explicit trigger definition
/// file.
///
/// The legacy function only imported `ConditionPlayerCounter` from the first
/// condition; the port imports all supported kinds:
///
/// * `Unlock` (mode 0): sets both unhide and unlock targets from the first
///   condition (legacy bind semantics).
/// * `Unhide` (mode 1): sets only the unhide target.
/// * `AlwaysTrue`: sets the mode only.
/// * Unsupported/`Other` templates: `update: None`, `template` still reported.
///
/// The radio is always set for a recognized condition, even if some values
/// are missing (matching the legacy `HANDLETRIGGERRADIO` call before the
/// value checks). The line-oriented `GETVALUEXML` parser is replaced by the
/// tolerant DOM, so single-line XML and wrapped `<ModOps>` files work.
pub fn import_trigger_file(path: &Path, role: TriggerRole) -> Result<TriggerImport, TriggerError> {
    let read = read_trigger_state_file(path)?;
    Ok(import_from_read(&read, path, role))
}

// ---------------------------------------------------------------------------
// FINDINASSETPOOL
// ---------------------------------------------------------------------------

/// Which legacy asset-pool list `FINDINASSETPOOL` uses (line 63135–63139).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetPoolScope {
    /// `_lAssets` (buildings, ships, public buildings, …).
    Default,
    /// `_lAssets_Items` (`$APPMODE_ITEM`).
    Items,
}

impl AssetPoolScope {
    /// Directory name under `EditorFiles`.
    pub const fn directory(self) -> &'static str {
        match self {
            Self::Default => "_lAssets",
            Self::Items => "_lAssets_Items",
        }
    }
}

/// One asset-pool asset and the GUIDs it lists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetPoolEntry {
    /// Pool asset GUID (legacy: `IDFROMFILENAME` of the pool file; retail
    /// document: `Standard/GUID`).
    pub id: Guid,
    /// `Standard/Name` when the source asset has one.
    pub name: Option<String>,
    /// Legacy `xml.list` filename, when loaded from a legacy cache.
    pub source_file: Option<String>,
    /// Assets listed in `AssetPool/AssetList/Item/Asset`.
    pub members: Vec<Guid>,
}

/// Result of `FINDINASSETPOOL($GUID, …)`: the requested GUID first (in
/// [`reachable_guids`](Self::reachable_guids)) followed by the pool IDs that
/// contain it, in list/document order, deduplicated like `_ARRAYADDNEW`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetPoolMatches {
    /// GUID that was searched for.
    pub requested: Guid,
    /// IDs of pools whose `AssetList` contains [`requested`](Self::requested).
    pub pool_ids: Vec<Guid>,
}

impl AssetPoolMatches {
    /// The legacy return array: `[requested, pool…]`, deduplicated.
    pub fn reachable_guids(&self) -> Vec<Guid> {
        let mut guids = vec![self.requested];
        for pool in &self.pool_ids {
            if !guids.contains(pool) {
                guids.push(*pool);
            }
        }
        guids
    }
}

/// In-memory asset-pool index replacing the legacy `_lAssets/xml.List` +
/// `_tAll` + MSXML scan (`FINDINASSETPOOL`, lines 63131–63159).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetPoolIndex {
    pools: Vec<AssetPoolEntry>,
    warnings: Vec<String>,
}

impl AssetPoolIndex {
    /// Load the index from an `assets.xml`-style document (the new engine
    /// equivalent of scanning every `_tAll` pool file): every asset with
    /// `Values/AssetPool/AssetList/Item/Asset` becomes a pool, keyed by its
    /// `Standard/GUID`. Non-numeric members are skipped with a warning.
    pub fn from_document(document: &Document) -> Self {
        let mut index = Self::default();
        for asset in asset_definition_nodes(document) {
            let Some(pool_node) = document.find_path(asset, &["Values", "AssetPool"]) else {
                continue;
            };
            let name = value_at_path(document, asset, &["Values", "Standard", "Name"]);
            let Some(id) = guid_text_at(document, asset, &["Values", "Standard", "GUID"]) else {
                index.warnings.push(format!(
                    "asset pool {:?} without a valid Standard/GUID skipped",
                    name.as_deref().unwrap_or("(unnamed)")
                ));
                continue;
            };
            let members = collect_pool_members(document, pool_node, &mut index.warnings);
            index.pools.push(AssetPoolEntry {
                id,
                name,
                source_file: None,
                members,
            });
        }
        index
    }

    /// Load the index from the legacy `EditorFiles` cache layout:
    /// `<root>/<_lAssets|_lAssets_Items>/xml.list` names files under
    /// `<root>/_tAll/`; each pool file's `Values/AssetPool/AssetList/Item/Asset`
    /// values are indexed under `IDFROMFILENAME` (first space-separated token).
    ///
    /// A missing list file is [`TriggerError::MissingFile`]; individual
    /// unreadable/malformed pool files are skipped with a warning, like the
    /// legacy `_XMLGETVALUEFILE` failure path.
    pub fn from_legacy_cache(
        editor_files_root: &Path,
        scope: AssetPoolScope,
    ) -> Result<Self, TriggerError> {
        Self::from_legacy_cache_with(editor_files_root, scope, &mut |_, _| {})
    }

    /// Like [`Self::from_legacy_cache`]; `progress` gets the percentage and the
    /// name of every file (`_PROGRESSSET` in 63131).
    pub fn from_legacy_cache_with(
        editor_files_root: &Path,
        scope: AssetPoolScope,
        progress: &mut dyn FnMut(usize, &str),
    ) -> Result<Self, TriggerError> {
        let directory = editor_files_root.join(scope.directory());
        let list_path = find_cache_list(&directory)?;
        let list_bytes = fs::read(&list_path).map_err(|source| TriggerError::Read {
            path: list_path.clone(),
            source,
        })?;
        let list_text = decode_legacy_text(&list_bytes);
        let all_dir = editor_files_root.join("_tAll");
        let mut index = Self::default();
        let count = list_text.lines().count().max(1);
        for (line_index, line) in list_text.lines().enumerate() {
            let name = line.trim();
            if name.is_empty() {
                continue;
            }
            progress(100 * (line_index + 1) / count, name);
            if name.contains('/') || name.contains('\\') || name == "." || name == ".." {
                index
                    .warnings
                    .push(format!("unsafe asset-pool filename {name:?} skipped"));
                continue;
            }
            let Some(prefix) = name.split(' ').next() else {
                continue;
            };
            let Some(id) = parse_guid_text(prefix) else {
                index.warnings.push(format!(
                    "asset-pool file {name:?} has no numeric IDFROMFILENAME prefix; skipped"
                ));
                continue;
            };
            let pool_path = all_dir.join(name);
            let bytes = match fs::read(&pool_path) {
                Ok(bytes) => bytes,
                Err(error) => {
                    index.warnings.push(format!(
                        "asset-pool file {} could not be read: {error}",
                        pool_path.display()
                    ));
                    continue;
                }
            };
            let source = pool_path.display().to_string();
            let document = match parse_well_formed_bytes(&bytes, &source) {
                Ok(document) => document,
                Err(error) => {
                    index
                        .warnings
                        .push(format!("asset-pool file {source} skipped: {error}"));
                    continue;
                }
            };
            let mut members = Vec::new();
            for pool_node in all_element_nodes(&document)
                .into_iter()
                .filter(|&node| document.name(node) == Some("AssetPool"))
            {
                members.extend(collect_pool_members(
                    &document,
                    pool_node,
                    &mut index.warnings,
                ));
            }
            let asset_name = first_standard_name(&document);
            index.pools.push(AssetPoolEntry {
                id,
                name: asset_name,
                source_file: Some(name.to_owned()),
                members,
            });
        }
        Ok(index)
    }

    /// Pools in scan order.
    pub fn pools(&self) -> &[AssetPoolEntry] {
        &self.pools
    }

    /// Diagnostics collected while loading the index.
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    /// `FINDINASSETPOOL` (lines 63131–63159): all pools whose `AssetList`
    /// contains `guid`, in scan order. The caller can prepend the requested
    /// GUID via [`AssetPoolMatches::reachable_guids`].
    pub fn find_in_asset_pool(&self, guid: Guid) -> AssetPoolMatches {
        let mut pool_ids: Vec<Guid> = Vec::new();
        for pool in &self.pools {
            if pool.members.contains(&guid) && !pool_ids.contains(&pool.id) {
                pool_ids.push(pool.id);
            }
        }
        AssetPoolMatches {
            requested: guid,
            pool_ids,
        }
    }
}

/// `collect_pool_members` for an `<AssetPool>` node: its
/// `AssetList/Item/Asset` values.
fn collect_pool_members(
    document: &Document,
    pool_node: NodeId,
    warnings: &mut Vec<String>,
) -> Vec<Guid> {
    let mut members = Vec::new();
    let Some(asset_list) = document.child(pool_node, "AssetList") else {
        return members;
    };
    for item in document.children_named(asset_list, "Item") {
        for asset in document.children_named(item, "Asset") {
            if let Some(text) = document.text_content(asset) {
                let text = text.trim();
                if text.is_empty() {
                    continue;
                }
                match parse_guid_text(text) {
                    Some(guid) => members.push(guid),
                    None => warnings.push(format!(
                        "asset-pool member {text:?} is not a numeric GUID; skipped"
                    )),
                }
            }
        }
    }
    members
}

fn first_standard_name(document: &Document) -> Option<String> {
    for node in all_element_nodes(document) {
        if document.name(node) == Some("Asset")
            && let Some(name) = value_at_path(document, node, &["Values", "Standard", "Name"])
        {
            return Some(name);
        }
    }
    None
}

/// Locate `<directory>/xml.list`, tolerating `xml.List` and any case on
/// case-sensitive filesystems.
fn find_cache_list(directory: &Path) -> Result<PathBuf, TriggerError> {
    let direct = directory.join("xml.list");
    if direct.is_file() {
        return Ok(direct);
    }
    let alternate = directory.join("xml.List");
    if alternate.is_file() {
        return Ok(alternate);
    }
    let entries = fs::read_dir(directory).map_err(|source| TriggerError::Read {
        path: directory.to_path_buf(),
        source,
    })?;
    for entry in entries {
        let entry = entry.map_err(|source| TriggerError::Read {
            path: directory.to_path_buf(),
            source,
        })?;
        let path = entry.path();
        if path.is_file()
            && entry
                .file_name()
                .to_string_lossy()
                .eq_ignore_ascii_case("xml.list")
        {
            return Ok(path);
        }
    }
    Err(TriggerError::MissingFile(directory.join("xml.list")))
}

// ---------------------------------------------------------------------------
// SAVETRIGGERS / FINDTRIGGERS / IMPORTTRIGGERS cache store
// ---------------------------------------------------------------------------

/// Trigger definition file discovered by `FINDTRIGGERS`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerDefinitionFile {
    /// Path of the definition file under `EditorFiles/Trigger`.
    pub path: PathBuf,
    /// `IDFROMFILENAME` (first space-separated token of the file name), when
    /// it is numeric.
    pub trigger_id: Option<Guid>,
    /// `Standard/GUID` of the first `Template=Trigger` asset.
    pub trigger_guid: Option<Guid>,
    /// `Standard/Name` of the first `Template=Trigger` asset.
    pub name: Option<String>,
}

/// A trigger definition file that was skipped during the search (read/parse
/// failure), reported instead of being silently ignored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerSearchProblem {
    /// File that failed.
    pub path: PathBuf,
    /// Human-readable error.
    pub message: String,
}

/// Result of searching `EditorFiles/Trigger` for triggers that unlock or
/// unhide an asset (`FINDTRIGGERS`, lines 63396–63443).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerSearch {
    /// Asset GUID that was searched for.
    pub requested_guid: Guid,
    /// Legacy `$RET` array: requested GUID + pool IDs containing it.
    pub reachable_guids: Vec<Guid>,
    /// Trigger definitions that unlock the asset (or a pool containing it).
    pub unlock: Vec<TriggerDefinitionFile>,
    /// Trigger definitions that unhide the asset (or a pool containing it).
    pub unhide: Vec<TriggerDefinitionFile>,
    /// Files skipped because they could not be read or parsed.
    pub skipped: Vec<TriggerSearchProblem>,
    /// Number of `*.xml` files considered (`0` = no trigger definitions).
    pub searched_files: usize,
}

/// Outcome of saving a trigger state cache (`SAVETRIGGERS`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TriggerCacheSave {
    /// `$GUID < $G_BASEGUID` with `FORCE = 0`: nothing was written.
    SkippedRetail,
    /// Cache file written atomically.
    Saved {
        /// Destination path.
        path: PathBuf,
    },
}

impl TriggerCacheSave {
    /// Written path, if any.
    pub fn saved_path(&self) -> Option<&Path> {
        match self {
            Self::Saved { path } => Some(path),
            Self::SkippedRetail => None,
        }
    }
}

/// Result of loading a trigger state cache (`FINDTRIGGERS` cache branch,
/// lines 63334–63393).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerCacheRestore {
    /// Restored state. All cached target fields are restored; the mode is
    /// derived from the saved unlock trigger type and target presence, exactly
    /// like the legacy switch, falling back to `AlwaysTrue`.
    pub state: TriggerState,
    /// Diagnostics for missing/corrupt cache fields (the legacy code silently
    /// ignored them).
    pub warnings: Vec<String>,
}

/// Choice resolver for multiple matching trigger definitions, replacing the
/// GUI-only `QUICKCHOICE` dialogs (lines 63446–63469).
///
/// Return `Some(index)` to choose a candidate; `None` or an out-of-range
/// index falls back to the first candidate, matching the legacy
/// cancel/`""` behavior. The unhide choice now receives the unhide candidate
/// list (the 5.5 code passed the unlock list by mistake).
pub trait TriggerChoiceResolver {
    /// Choose among `candidates` for `role` (`Unlock` = unlock trigger list,
    /// `Unhide` = unhide trigger list).
    fn choose(&mut self, role: TriggerRole, candidates: &[TriggerDefinitionFile]) -> Option<usize> {
        let _ = (role, candidates);
        None
    }
}

impl<F> TriggerChoiceResolver for F
where
    F: FnMut(TriggerRole, &[TriggerDefinitionFile]) -> Option<usize>,
{
    fn choose(&mut self, role: TriggerRole, candidates: &[TriggerDefinitionFile]) -> Option<usize> {
        self(role, candidates)
    }
}

/// Default resolver: always picks the first candidate (the legacy fallback
/// when no choice is made).
#[derive(Debug, Clone, Copy, Default)]
pub struct FirstCandidate;

impl TriggerChoiceResolver for FirstCandidate {}

/// Outcome of `FINDTRIGGERS` (lines 63313–63482).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TriggerFindOutcome {
    /// An existing cache was restored; no trigger definitions were scanned
    /// and the cache was not rewritten.
    Cached {
        /// Restored state.
        state: TriggerState,
        /// Diagnostics from cache parsing.
        warnings: Vec<String>,
    },
    /// `EditorFiles/Trigger` contains no `*.xml` files; nothing was found and
    /// no cache was written (the force-delete still happened).
    NoTriggerDefinitions,
    /// Trigger definitions were selected and imported; the state cache was
    /// written with `FORCE = 1`.
    Resolved {
        /// Final state after imports (initial state + unlock import + unhide import).
        state: TriggerState,
        /// Selected unlock trigger, if any.
        unlock: Option<TriggerDefinitionFile>,
        /// Selected unhide trigger, if any.
        unhide: Option<TriggerDefinitionFile>,
        /// Imports in application order (unlock first, then unhide).
        imports: Vec<TriggerImport>,
        /// Cache file that was written.
        cache_path: PathBuf,
        /// Full search result including skipped files.
        search: TriggerSearch,
    },
    /// Trigger definitions exist but none matched (or none produced an
    /// update); the radio is set to `AlwaysTrue` and the cache is written.
    AlwaysTrue {
        /// Final state (`mode` forced to `AlwaysTrue`).
        state: TriggerState,
        /// Cache file that was written.
        cache_path: PathBuf,
        /// Full search result including skipped files.
        search: TriggerSearch,
    },
}

impl TriggerFindOutcome {
    /// Final state for outcomes that produce or restore one.
    pub fn state(&self) -> Option<&TriggerState> {
        match self {
            Self::Cached { state, .. }
            | Self::Resolved { state, .. }
            | Self::AlwaysTrue { state, .. } => Some(state),
            Self::NoTriggerDefinitions => None,
        }
    }

    /// Cache file written/restored, if any.
    pub fn cache_path(&self) -> Option<&Path> {
        match self {
            Self::Resolved { cache_path, .. } | Self::AlwaysTrue { cache_path, .. } => {
                Some(cache_path)
            }
            Self::Cached { .. } | Self::NoTriggerDefinitions => None,
        }
    }
}

fn option_guid_text(guid: Option<Guid>) -> String {
    guid.map(|guid| guid.to_string()).unwrap_or_default()
}

fn option_amount_text(amount: Option<u32>) -> String {
    amount.map(|amount| amount.to_string()).unwrap_or_default()
}

fn trigger_id_from_path(path: &Path) -> Option<Guid> {
    let name = path.file_name()?.to_str()?;
    let prefix = name.split(' ').next()?;
    parse_guid_text(prefix)
}

fn is_nonempty_file(path: &Path) -> bool {
    fs::metadata(path)
        .map(|metadata| metadata.is_file() && metadata.len() > 0)
        .unwrap_or(false)
}

fn read_dir_optional(directory: &Path) -> Result<Vec<(String, PathBuf)>, TriggerError> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => {
            return Err(TriggerError::Read {
                path: directory.to_path_buf(),
                source,
            });
        }
    };
    let mut result = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|source| TriggerError::Read {
            path: directory.to_path_buf(),
            source,
        })?;
        result.push((
            entry.file_name().to_string_lossy().into_owned(),
            entry.path(),
        ));
    }
    result.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(result)
}

fn xml_files_in(directory: &Path) -> Result<Vec<PathBuf>, TriggerError> {
    let mut files: Vec<PathBuf> = read_dir_optional(directory)?
        .into_iter()
        .filter(|(name, _)| name.to_ascii_lowercase().ends_with(".xml"))
        .map(|(_, path)| path)
        .filter(|path| path.is_file())
        .collect();
    files.sort();
    Ok(files)
}

fn pick_trigger(
    chooser: &mut dyn TriggerChoiceResolver,
    role: TriggerRole,
    candidates: &[TriggerDefinitionFile],
) -> Option<TriggerDefinitionFile> {
    match candidates.len() {
        0 => None,
        1 => Some(candidates[0].clone()),
        _ => {
            let index = match chooser.choose(role, candidates) {
                Some(index) if index < candidates.len() => index,
                _ => 0,
            };
            Some(candidates[index].clone())
        }
    }
}

/// Store for the legacy `EditorFiles` trigger layout:
/// `_tTriggers/<GUID>.xml` state caches, `Trigger/*.xml` definitions,
/// `_tAll/*` fallback definitions and (with [`AssetPoolIndex`]) asset pools.
///
/// `root` is the `EditorFiles` directory; `base_guid` mirrors `$G_BASEGUID`
/// for the `SAVETRIGGERS` retail skip rule; `prefer_mods` mirrors
/// `$G_PREFER_MODS` for `FILENAMEWILD` (`_MOD` variant preference).
#[derive(Debug, Clone)]
pub struct TriggerCacheStore {
    root: PathBuf,
    base_guid: u32,
    prefer_mods: bool,
}

impl TriggerCacheStore {
    /// Create a store rooted at an explicit `EditorFiles` directory.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            base_guid: modtool_mods::DEFAULT_BASE_GUID,
            prefer_mods: false,
        }
    }

    /// Root directory (`EditorFiles`).
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Configure `$G_BASEGUID` (`SAVETRIGGERS` skip threshold).
    pub fn with_base_guid(mut self, base_guid: u32) -> Self {
        self.base_guid = base_guid;
        self
    }

    /// Configure `$G_PREFER_MODS`.
    pub fn with_prefer_mods(mut self, prefer_mods: bool) -> Self {
        self.prefer_mods = prefer_mods;
        self
    }

    /// `$G_PREFER_MODS` value.
    pub fn prefer_mods(&self) -> bool {
        self.prefer_mods
    }

    /// `_tTriggers` directory.
    pub fn cache_dir(&self) -> PathBuf {
        self.root.join(TRIGGER_CACHE_DIR)
    }

    /// `EditorFiles/Trigger` definition directory.
    pub fn definitions_dir(&self) -> PathBuf {
        self.root.join(TRIGGER_DEFINITIONS_DIR)
    }

    /// `_tTriggers/<GUID>.xml` cache path.
    pub fn cache_path(&self, guid: Guid) -> PathBuf {
        self.cache_dir().join(format!("{guid}.xml"))
    }

    /// All `Trigger/*.xml` definition files in deterministic file-name order.
    pub fn trigger_definition_files(&self) -> Result<Vec<PathBuf>, TriggerError> {
        xml_files_in(&self.definitions_dir())
    }

    /// `SAVETRIGGERS` (lines 63261–63312): write the 12-line CRLF cache file
    /// `_tTriggers/<GUID>.xml`.
    ///
    /// * `$GUID < $G_BASEGUID` with `force == false` writes nothing
    ///   ([`TriggerCacheSave::SkippedRetail`]).
    /// * Lines: unhide `[type, 5, pop amount, pop GUID]`, unlock
    ///   `[type, 4, pop amount, pop GUID]`, unhide object `[amount, GUID]`,
    ///   unlock object `[amount, GUID]`. Values are canonical decimal text or
    ///   empty. `type` and action codes always reflect the real mode.
    /// * The `_tTriggers` directory is created when missing and the file is
    ///   written atomically (UTF-8/ASCII, CRLF, no BOM — identical bytes to
    ///   the legacy cache for canonical values).
    pub fn save_state(
        &self,
        guid: Guid,
        state: &TriggerState,
        force: bool,
    ) -> Result<TriggerCacheSave, TriggerError> {
        if guid.value() < self.base_guid && !force {
            return Ok(TriggerCacheSave::SkippedRetail);
        }
        let mode = state.mode.cache_type().to_string();
        let lines = [
            mode.clone(),
            TRIGGER_ACTION_UNHIDE.to_string(),
            option_amount_text(state.unhide_population.amount),
            option_guid_text(state.unhide_population.guid),
            mode,
            TRIGGER_ACTION_UNLOCK.to_string(),
            option_amount_text(state.unlock_population.amount),
            option_guid_text(state.unlock_population.guid),
            option_amount_text(state.unhide_object.amount),
            option_guid_text(state.unhide_object.guid),
            option_amount_text(state.unlock_object.amount),
            option_guid_text(state.unlock_object.guid),
        ];
        let mut text = String::new();
        for line in &lines {
            text.push_str(line);
            text.push_str("\r\n");
        }
        let path = self.cache_path(guid);
        write_atomic(&path, text.as_bytes())?;
        Ok(TriggerCacheSave::Saved { path })
    }

    /// Load `_tTriggers/<GUID>.xml` (`FINDTRIGGERS` cache branch, lines
    /// 63334–63393). Returns `Ok(None)` when no cache exists.
    ///
    /// All eight fields are restored into the state. The mode is derived from
    /// the saved unlock trigger type and the presence of its required target
    /// (population: context + amount; objects/unlock: object GUID + amount),
    /// falling back to `AlwaysTrue` exactly like the legacy switch. Malformed
    /// fields produce warnings instead of being dropped silently.
    pub fn load_state(&self, guid: Guid) -> Result<Option<TriggerCacheRestore>, TriggerError> {
        let path = self.cache_path(guid);
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(source) => return Err(TriggerError::Read { path, source }),
        };
        let bytes = bytes
            .strip_prefix(&[0xEF, 0xBB, 0xBF][..])
            .unwrap_or(&bytes);
        let mut warnings = Vec::new();
        let decoded: Cow<'_, str> = match std::str::from_utf8(bytes) {
            Ok(text) => Cow::Borrowed(text),
            Err(_) => {
                warnings.push(
                    "trigger cache is not valid UTF-8; invalid bytes were replaced".to_owned(),
                );
                Cow::Owned(String::from_utf8_lossy(bytes).into_owned())
            }
        };
        let mut lines: Vec<&str> = decoded
            .split('\n')
            .map(|line| line.strip_suffix('\r').unwrap_or(line))
            .collect();
        if decoded.ends_with('\n') {
            lines.pop();
        }
        if lines.len() < TRIGGER_CACHE_LINE_COUNT {
            warnings.push(format!(
                "trigger cache has {} of {TRIGGER_CACHE_LINE_COUNT} expected lines; missing fields are empty",
                lines.len()
            ));
        } else if lines.len() > TRIGGER_CACHE_LINE_COUNT {
            warnings.push(format!(
                "trigger cache has {} lines; extra lines are ignored",
                lines.len()
            ));
        }
        let field = |index: usize| -> &str { lines.get(index).copied().unwrap_or("").trim() };

        let unhide_type = cache_type_field(field(0), 0, &mut warnings);
        let unlock_type = cache_type_field(field(4), 4, &mut warnings);
        if let (Some(unhide), Some(unlock)) = (unhide_type, unlock_type)
            && unhide != unlock
        {
            warnings.push(format!(
                "trigger cache stores different unhide/unlock trigger types ({unhide:?} vs {unlock:?}); the unlock type decides the mode"
            ));
        }
        check_cache_action(field(1), 1, TRIGGER_ACTION_UNHIDE, &mut warnings);
        check_cache_action(field(5), 5, TRIGGER_ACTION_UNLOCK, &mut warnings);

        let unhide_population = TriggerTarget {
            guid: cache_guid_field(field(3), 3, &mut warnings),
            amount: cache_amount_field(field(2), 2, &mut warnings),
        };
        let unlock_population = TriggerTarget {
            guid: cache_guid_field(field(7), 7, &mut warnings),
            amount: cache_amount_field(field(6), 6, &mut warnings),
        };
        let unhide_object = TriggerTarget {
            guid: cache_guid_field(field(9), 9, &mut warnings),
            amount: cache_amount_field(field(8), 8, &mut warnings),
        };
        let unlock_object = TriggerTarget {
            guid: cache_guid_field(field(11), 11, &mut warnings),
            amount: cache_amount_field(field(10), 10, &mut warnings),
        };

        let mode = match unlock_type {
            Some(TriggerMode::Population)
                if unlock_population.guid.is_some() && unlock_population.amount.is_some() =>
            {
                TriggerMode::Population
            }
            Some(TriggerMode::Objects)
                if unlock_object.guid.is_some() && unlock_object.amount.is_some() =>
            {
                TriggerMode::Objects
            }
            Some(TriggerMode::Unlock)
                if unlock_object.guid.is_some() && unlock_object.amount.is_some() =>
            {
                TriggerMode::Unlock
            }
            _ => TriggerMode::AlwaysTrue,
        };
        Ok(Some(TriggerCacheRestore {
            state: TriggerState {
                mode,
                unhide_object,
                unlock_object,
                unhide_population,
                unlock_population,
            },
            warnings,
        }))
    }

    /// Resolve `FILENAMEWILD(@ScriptDir & "\\EditorFiles\\Trigger\\" & $GUID)`
    /// (lines 63489–63490): find a trigger definition by numeric ID prefix.
    ///
    /// The lookup scans file names (no glob metacharacters are interpreted, so
    /// a hostile ID cannot widen the match), skips `_MOD].xml` variants unless
    /// only mod variants exist, searches `_tAll/<ID>*` when nothing in
    /// `Trigger/` matches (the second `FileFindFirstFile` of `FILENAMEWILD`),
    /// falls back to `_tAll/<name>` when the selected `Trigger/` file is
    /// missing/empty, and applies `$G_PREFER_MODS` by preferring the
    /// `_MOD].xml` sibling when it exists.
    pub fn find_trigger_definition_file(
        &self,
        trigger_id: &str,
    ) -> Result<Option<PathBuf>, TriggerError> {
        if trigger_id.is_empty() || !trigger_id.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(TriggerError::InvalidTriggerId(trigger_id.to_owned()));
        }
        let mut candidates: Vec<(String, PathBuf)> = read_dir_optional(&self.definitions_dir())?
            .into_iter()
            .filter(|(name, _)| name.starts_with(trigger_id))
            .collect();
        let mut from_all = false;
        if candidates.is_empty() {
            from_all = true;
            candidates = read_dir_optional(&self.root.join("_tAll"))?
                .into_iter()
                .filter(|(name, _)| name.starts_with(trigger_id))
                .collect();
        }
        candidates.sort_by(|a, b| a.0.cmp(&b.0));
        let Some((file_name, mut chosen)) = candidates
            .iter()
            .find(|(name, _)| !name.contains("_MOD].xml"))
            .or_else(|| candidates.last())
            .cloned()
        else {
            return Ok(None);
        };
        if from_all {
            chosen = self.root.join("_tAll").join(&file_name);
            if !is_nonempty_file(&chosen) {
                return Ok(None);
            }
        } else if !is_nonempty_file(&chosen) {
            // Legacy: an empty/missing Trigger/<name> is retried at
            // _tAll/<name> (FileGetSize = 0 / Not FileExists fallback).
            let candidate = self.root.join("_tAll").join(&file_name);
            if is_nonempty_file(&candidate) {
                chosen = candidate;
            } else {
                return Ok(None);
            }
        }
        if self.prefer_mods
            && let Some(file_name) = chosen.file_name().and_then(|name| name.to_str())
            && file_name.contains("].xml")
        {
            let mod_name = file_name.replace("].xml", "_MOD].xml");
            let mod_path = chosen.with_file_name(mod_name);
            if mod_path.is_file() {
                chosen = mod_path;
            }
        }
        Ok(Some(chosen))
    }

    /// `IMPORTTRIGGERS($GUID, $MODE)` (lines 63483–63519) by numeric ID:
    /// resolve the definition file with
    /// [`find_trigger_definition_file`](Self::find_trigger_definition_file)
    /// and import it. `Ok(None)` when no file matches.
    pub fn import_trigger(
        &self,
        trigger_id: &str,
        role: TriggerRole,
    ) -> Result<Option<TriggerImport>, TriggerError> {
        let Some(path) = self.find_trigger_definition_file(trigger_id)? else {
            return Ok(None);
        };
        import_trigger_file(&path, role).map(Some)
    }

    /// `FINDTRIGGERS` search phase (lines 63396–63443): scan every
    /// `Trigger/*.xml`, match `ActionUnlockAsset` `UnlockAssets`/`UnhideAssets`
    /// entries against the requested GUID and every asset pool containing it.
    ///
    /// The unrelated `ProductionChain` guard and dead `FeatureUnlock` loop are
    /// omitted; malformed definition files are reported in
    /// [`TriggerSearch::skipped`].
    pub fn search_trigger_definitions(
        &self,
        pools: &AssetPoolIndex,
        guid: Guid,
    ) -> Result<TriggerSearch, TriggerError> {
        let reachable = pools.find_in_asset_pool(guid).reachable_guids();
        let files = self.trigger_definition_files()?;
        let mut search = TriggerSearch {
            requested_guid: guid,
            reachable_guids: reachable.clone(),
            unlock: Vec::new(),
            unhide: Vec::new(),
            skipped: Vec::new(),
            searched_files: files.len(),
        };
        for path in files {
            let bytes = match fs::read(&path) {
                Ok(bytes) => bytes,
                Err(error) => {
                    search.skipped.push(TriggerSearchProblem {
                        path,
                        message: format!("read failed: {error}"),
                    });
                    continue;
                }
            };
            let source = path.display().to_string();
            let document = match parse_well_formed_bytes(&bytes, &source) {
                Ok(document) => document,
                Err(error) => {
                    search.skipped.push(TriggerSearchProblem {
                        path,
                        message: error.to_string(),
                    });
                    continue;
                }
            };
            let assets = collect_trigger_assets(&document);
            if assets.is_empty() {
                continue;
            }
            let mut unlock_targets: Vec<Guid> = Vec::new();
            let mut unhide_targets: Vec<Guid> = Vec::new();
            for asset in &assets {
                for action in &asset.actions {
                    unlock_targets.extend(action.unlock_assets.iter().copied());
                    unhide_targets.extend(action.unhide_assets.iter().copied());
                }
            }
            let matched_unlock = unlock_targets
                .iter()
                .any(|target| reachable.contains(target));
            let matched_unhide = unhide_targets
                .iter()
                .any(|target| reachable.contains(target));
            if !matched_unlock && !matched_unhide {
                continue;
            }
            let first = assets.first();
            let definition = TriggerDefinitionFile {
                trigger_id: trigger_id_from_path(&path),
                trigger_guid: first.and_then(|asset| asset.guid),
                name: first.and_then(|asset| asset.name.clone()),
                path: path.clone(),
            };
            if matched_unlock {
                search.unlock.push(definition.clone());
            }
            if matched_unhide {
                search.unhide.push(definition);
            }
        }
        Ok(search)
    }

    /// `FINDTRIGGERS` (lines 63313–63482): restore a cached state or find,
    /// choose and import trigger definitions, then save the cache.
    ///
    /// Flow:
    /// 1. If `force`, delete any existing cache (`$FORCE > 0`, line 63335).
    /// 2. If a cache exists, restore it and return
    ///    [`TriggerFindOutcome::Cached`].
    /// 3. If `EditorFiles/Trigger` has no XML files, return
    ///    [`TriggerFindOutcome::NoTriggerDefinitions`].
    /// 4. Search definitions; `chooser` resolves several unlock candidates, and
    ///    several unhide candidates when there is at most one to unlock.
    /// 5. Apply the unlock import (mode 0) and then the unhide import (mode 1)
    ///    to a copy of `initial_state`; if nothing matched, set
    ///    `AlwaysTrue` (legacy `HANDLETRIGGERRADIO($CTRIGGERTRUE)`).
    /// 6. Save the resulting state with `force = true` (legacy
    ///    `SAVETRIGGERS($GUID, 1)`).
    ///
    /// Imports use the exact candidate paths rather than re-resolving
    /// `IDFROMFILENAME` through `FILENAMEWILD`, so the `_MOD` preference cannot
    /// substitute a different file than the one that was selected.
    pub fn find_triggers(
        &self,
        pools: &AssetPoolIndex,
        guid: Guid,
        force: bool,
        initial_state: &TriggerState,
        chooser: &mut dyn TriggerChoiceResolver,
    ) -> Result<TriggerFindOutcome, TriggerError> {
        let cache_path = self.cache_path(guid);
        if force {
            match fs::remove_file(&cache_path) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(source) => {
                    return Err(TriggerError::Remove {
                        path: cache_path,
                        source,
                    });
                }
            }
        }
        if let Some(restored) = self.load_state(guid)? {
            return Ok(TriggerFindOutcome::Cached {
                state: restored.state,
                warnings: restored.warnings,
            });
        }
        let search = self.search_trigger_definitions(pools, guid)?;
        if search.searched_files == 0 {
            return Ok(TriggerFindOutcome::NoTriggerDefinitions);
        }
        let unlock_choice = pick_trigger(chooser, TriggerRole::Unlock, &search.unlock);
        // 63440: the trigger chosen from several gives both conditions.
        let unhide_choice = if search.unlock.len() > 1 {
            unlock_choice.clone()
        } else {
            pick_trigger(chooser, TriggerRole::Unhide, &search.unhide)
        };
        let mut state = *initial_state;
        let mut imports = Vec::new();
        if let Some(candidate) = &unlock_choice {
            let import = import_trigger_file(&candidate.path, TriggerRole::Unlock)?;
            import.apply_to(&mut state);
            imports.push(import);
        }
        if let Some(candidate) = &unhide_choice {
            let import = import_trigger_file(&candidate.path, TriggerRole::Unhide)?;
            import.apply_to(&mut state);
            imports.push(import);
        }
        let matched = unlock_choice.is_some() || unhide_choice.is_some();
        if !matched {
            state.mode = TriggerMode::AlwaysTrue;
        }
        let saved_path = match self.save_state(guid, &state, true)? {
            TriggerCacheSave::Saved { path } => path,
            TriggerCacheSave::SkippedRetail => cache_path,
        };
        if matched {
            Ok(TriggerFindOutcome::Resolved {
                state,
                unlock: unlock_choice,
                unhide: unhide_choice,
                imports,
                cache_path: saved_path,
                search,
            })
        } else {
            Ok(TriggerFindOutcome::AlwaysTrue {
                state,
                cache_path: saved_path,
                search,
            })
        }
    }
}

fn cache_type_field(raw: &str, index: usize, warnings: &mut Vec<String>) -> Option<TriggerMode> {
    if raw.is_empty() {
        return None;
    }
    match raw.parse::<u8>() {
        Ok(value) => match TriggerMode::from_cache_type(value) {
            Some(mode) => Some(mode),
            None => {
                warnings.push(format!(
                    "trigger cache line {} ({}): unknown trigger type {raw:?}; treated as empty",
                    index + 1,
                    CACHE_FIELD_NAMES[index]
                ));
                None
            }
        },
        Err(_) => {
            warnings.push(format!(
                "trigger cache line {} ({}): invalid trigger type {raw:?}; treated as empty",
                index + 1,
                CACHE_FIELD_NAMES[index]
            ));
            None
        }
    }
}

fn check_cache_action(raw: &str, index: usize, expected: u8, warnings: &mut Vec<String>) {
    if raw.is_empty() {
        return;
    }
    match raw.parse::<u8>() {
        Ok(value) if value == expected => {}
        _ => warnings.push(format!(
            "trigger cache line {} ({}): expected action code {expected}, found {raw:?}",
            index + 1,
            CACHE_FIELD_NAMES[index]
        )),
    }
}

fn cache_guid_field(raw: &str, index: usize, warnings: &mut Vec<String>) -> Option<Guid> {
    if raw.is_empty() {
        return None;
    }
    match parse_guid_text(raw) {
        Some(guid) => Some(guid),
        None => {
            warnings.push(format!(
                "trigger cache line {} ({}): invalid GUID {raw:?}; treated as empty",
                index + 1,
                CACHE_FIELD_NAMES[index]
            ));
            None
        }
    }
}

fn cache_amount_field(raw: &str, index: usize, warnings: &mut Vec<String>) -> Option<u32> {
    if raw.is_empty() {
        return None;
    }
    match parse_u32_text(raw) {
        Some(amount) => Some(amount),
        None => {
            warnings.push(format!(
                "trigger cache line {} ({}): invalid amount {raw:?}; treated as empty",
                index + 1,
                CACHE_FIELD_NAMES[index]
            ));
            None
        }
    }
}

// ---------------------------------------------------------------------------
// Parsing / filesystem helpers
// ---------------------------------------------------------------------------

/// Lenient numeric GUID text to [`Guid`]: surrounding whitespace and leading
/// zeros are accepted and canonicalized; signs are rejected. Empty/invalid
/// text returns `None`.
fn parse_guid_text(raw: &str) -> Option<Guid> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with('+') {
        return None;
    }
    trimmed.parse::<u32>().ok().map(Guid::new)
}

/// Lenient numeric amount text to `u32` (trimmed; signs rejected).
fn parse_u32_text(raw: &str) -> Option<u32> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with('+') {
        return None;
    }
    trimmed.parse::<u32>().ok()
}

/// Decode legacy text files (asset pool lists): UTF-8 when valid, otherwise
/// Windows-1252/ISO-8859-1 byte mapping so non-ASCII file names survive.
fn decode_legacy_text(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(_) => bytes.iter().map(|&byte| cp1252_char(byte)).collect(),
    }
}

fn cp1252_char(byte: u8) -> char {
    const HIGH: [char; 32] = [
        '\u{20AC}', '\u{0081}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}',
        '\u{2021}', '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{008D}',
        '\u{017D}', '\u{008F}', '\u{0090}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}',
        '\u{2022}', '\u{2013}', '\u{2014}', '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}',
        '\u{0153}', '\u{009D}', '\u{017E}', '\u{0178}',
    ];
    if (0x80..=0x9F).contains(&byte) {
        HIGH[(byte - 0x80) as usize]
    } else {
        char::from(byte)
    }
}

/// Parse UTF-8 text while ignoring a legacy `encoding="…"` declaration (the
/// bytes are already Unicode) and require MSXML-level well-formedness.
fn parse_utf8_document(xml: &str, source: &str) -> Result<Document, TriggerError> {
    let xml = xml.strip_prefix('\u{feff}').unwrap_or(xml);
    let options = ParseOptions::tolerant()
        .with_encoding(EncodingPolicy::Force(Encoding::Utf8 { bom: false }));
    let document = Document::parse_bytes_with(xml.as_bytes(), &options).map_err(|error| {
        TriggerError::Xml {
            context: source.to_owned(),
            error,
        }
    })?;
    ensure_well_formed(document, source)
}

/// Parse raw bytes with detected encoding and require well-formedness.
fn parse_well_formed_bytes(bytes: &[u8], source: &str) -> Result<Document, TriggerError> {
    let document = Document::parse_bytes(bytes).map_err(|error| TriggerError::Xml {
        context: source.to_owned(),
        error,
    })?;
    ensure_well_formed(document, source)
}

fn ensure_well_formed(document: Document, source: &str) -> Result<Document, TriggerError> {
    if document.is_well_formed() {
        Ok(document)
    } else {
        let detail = document
            .diagnostics()
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("; ");
        Err(TriggerError::MalformedXml {
            context: source.to_owned(),
            detail,
        })
    }
}

/// First root element name for the reset implementation; anything other than
/// `<ModOps>` is [`TriggerError::UnsupportedRoot`].
fn modops_root(document: &Document) -> Result<String, TriggerError> {
    let Some(root) = document.root_element() else {
        return Err(TriggerError::UnsupportedRoot {
            found: "(none)".to_owned(),
        });
    };
    let name = document.name(root).unwrap_or("").to_owned();
    if name == "ModOps" {
        Ok(name)
    } else {
        Err(TriggerError::UnsupportedRoot { found: name })
    }
}

static NEXT_TEMP_FILE: AtomicU64 = AtomicU64::new(0);

/// Write `bytes` to `path` atomically: create parent directories, write and
/// fsync a temporary sibling, then rename it over the target. The target's
/// existing directory check prevents replacing a directory; a symlink target
/// is replaced as a link, never followed.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), TriggerError> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|source| TriggerError::Write {
        path: path.to_path_buf(),
        source,
    })?;
    if let Ok(metadata) = fs::symlink_metadata(path)
        && metadata.is_dir()
    {
        return Err(TriggerError::Write {
            path: path.to_path_buf(),
            source: std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "output path is a directory",
            ),
        });
    }
    let file_stem = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "triggers".to_owned());
    let (temporary, mut file) = loop {
        let sequence = NEXT_TEMP_FILE.fetch_add(1, Ordering::Relaxed);
        let temporary = parent.join(format!(
            ".{file_stem}.{}.{}.tmp",
            std::process::id(),
            sequence
        ));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
        {
            Ok(file) => break (temporary, file),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(source) => {
                return Err(TriggerError::Write {
                    path: path.to_path_buf(),
                    source,
                });
            }
        }
    };
    let result = (|| -> std::io::Result<()> {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, path)
    })();
    if let Err(source) = result {
        let _ = fs::remove_file(&temporary);
        return Err(TriggerError::Write {
            path: path.to_path_buf(),
            source,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comment_sanitizer_removes_invalid_sequences() {
        assert_eq!(xml_comment_text("Plain Name"), "Plain Name");
        assert_eq!(xml_comment_text("A -- B"), "A - B");
        assert_eq!(xml_comment_text("Trailing-"), "Trailing");
        assert_eq!(xml_comment_text("multi\nline\tname"), "multi line name");
        assert_eq!(xml_comment_text("bad\u{0}\u{1}name"), "badname");
        assert_eq!(xml_comment_text("---"), "");
    }

    #[test]
    fn numeric_text_helpers_are_lenient_but_typed() {
        assert_eq!(parse_guid_text(" 015000002 "), Some(Guid::new(15_000_002)));
        assert_eq!(parse_guid_text("0"), Some(Guid::new(0)));
        assert_eq!(parse_guid_text("-1"), None);
        assert_eq!(parse_guid_text("abc"), None);
        assert_eq!(parse_u32_text(" 007 "), Some(7));
        assert_eq!(parse_u32_text("+7"), None);
        assert_eq!(parse_u32_text(""), None);
    }

    #[test]
    fn trigger_mode_line_and_cache_mappings_cover_all_modes() {
        for mode in [
            TriggerMode::AlwaysTrue,
            TriggerMode::Population,
            TriggerMode::Objects,
            TriggerMode::Unlock,
        ] {
            assert_eq!(TriggerMode::from_radio_line(mode.radio_line()), Some(mode));
            assert_eq!(TriggerMode::from_cache_type(mode.cache_type()), Some(mode));
        }
        assert_eq!(get_triggers_line(None), "0");
        assert_eq!(set_triggers_line("0"), None);
        assert_eq!(set_triggers_line("9"), None);
    }
}
