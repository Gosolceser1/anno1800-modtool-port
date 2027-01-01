//! Research editor: costs and working times of research objects, the
//! population of the institute and its trigger (`LOADRESEARCH` 69535-69547,
//! `CREATERESEARCHGUI` 69989-70245, `SAVERESEARCH` 70246-70331,
//! `UPDATERESEARCH` 70332-70431).
//!
//! The files are copies of `EditorFiles\Godlike*`, `ProgressBalancing` and
//! `ResearchFeature` in `Temp\Research`; an export packs them into one mod.

pub use modtool_core::autoit::autoit_int;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::{Document, NodeId, NodeKind};
use modtool_mods::{Guid, GuidRegistry};
use modtool_tools::beautify::write_modops;
use modtool_tools::common::{csharp_inner_text, find_prefixed_xml, read_document};
use modtool_tools::xpath;

use crate::buildmenu::NameTable;
use crate::docklands::{
    DocklandsError, export_workspace, min_to_sec, ms_to_min_text, unpack_mod_into,
};
use crate::triggers::{
    TriggerCacheStore, TriggerCreateOptions, TriggerError, TriggerMode, TriggerNames, TriggerState,
    TriggerTarget, create_trigger_file, read_trigger_state_file,
};

mod editor;
mod files;
mod godlike;
mod load;
mod save;
mod values;

pub use editor::*;
pub use files::*;
pub use godlike::*;
pub use load::*;
pub use save::*;
pub use values::*;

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

/// The reserved `CraftingCostBalancing` GUIDs (`$GODLIKEBALANCEGUIDS`, source
/// 38625). `SAVERESEARCH` forces these into the matching Godlike copies; the
/// working copy carries the values of the balancing asset of the game object.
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
const RESEARCH_CENTER: u32 = 118_940;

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
    /// Packing or unpacking a mod failed.
    #[error(transparent)]
    Package(#[from] DocklandsError),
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
