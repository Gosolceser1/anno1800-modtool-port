//! World map / session editor data (`WORLDMAPPER` 76844-77468, `REMOVESESSION`
//! 77491, `CREATESESSION` 77552, `NEWSESSIONFILL` 77867, `GETSESSIONNAME` 77987).
//!
//! The editor changes one mod, `mods/[Sessions] ModTool`:
//!
//! * `world_map_01.fc` holds one dummy per session and the route splines. Its
//!   binary `CDATA` blocks are hex-encoded while editing ([`fc_to_xml_bytes`],
//!   [`xml_to_fc_bytes`]; the original called `FileDBReader.exe`).
//! * `assets.xml`, `texts_*.xml`, `data/modgraphics` and `data/sessions/maps`
//!   hold the added sessions. New maps and pictures come from `res/Sessions`.
//!
//! The `AssetFix.exe` commands of the original (`-w`, `-d`, `-l`, `-s`) are
//! functions in [`modtool_tools::worldmap`].
//!
//! Defects of the original that are corrected here:
//!
//! * GUIDs are matched exactly; `180023` no longer matches `1800235`.
//! * Saving a route creates a missing reverse spline (`AssetFix` crashed) and
//!   refuses an empty route.
//! * Choosing a map layout does not overwrite files in `res/Sessions`.
//! * Enbesa sessions use the `SessionSouthAmerica` template.
//! * Names that lead to the same folder are refused; removing a renamed session
//!   also finds its files; texts are written to every language.
//! * "Reduce" keeps the first and the last point.
//! * Closing without saving restores every file, not only `.fc` and
//!   `assets.xml`.

#![allow(clippy::doc_lazy_continuation)]
#![allow(clippy::doc_overindented_list_items)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::{Document, NodeId};
use modtool_mods::{Guid, GuidError, GuidRegistry, guid_list, names_guid};
use modtool_tools::beautify::write_modops;
use modtool_tools::common::{
    copy_tree, csharp_inner_text, import_children, read_document, write_atomic,
};
use modtool_tools::pretty::save_pretty;
use modtool_tools::worldmap::{
    DeleteWorldMapReport, FixWorldMapReport, ReplaceSplinesReport, delete_world_map, fix_world_map,
    read_splines, replace_splines_in_document,
};
use modtool_tools::xpath;

use crate::buildmenu::{NameTable, clean_string};
use crate::research::{
    ResearchError, autoit_int, xml_comment_text, xml_delete_nodes, xml_select_value,
};
use modtool_core::xml::escape_xml_text;

mod editor;
mod geometry;
mod model;
mod picture;
mod session_file;
mod sessions;

pub use editor::*;
pub use geometry::*;
pub use model::*;
pub use picture::*;
pub use session_file::*;
pub use sessions::*;

/// Mod folder name (`[Sessions] ModTool`).
pub const SESSIONS_MOD_FOLDER: &str = "[Sessions] ModTool";
/// World-map directory relative to `[Sessions] ModTool`.
pub const WORLD_MAP_DIR_REL: &str = "data/graphics/ui/3d_objects/world_map";
/// FC text file name.
pub const WORLD_MAP_FC: &str = "world_map_01.fc";
/// Converted XML file name (created while the editor is open).
pub const WORLD_MAP_XML: &str = "world_map_01.xml";
/// Untouched copy used by "Delete ALL custom sessions".
pub const WORLD_MAP_OK: &str = "world_map_01.ok";
/// `$G_ASSETXML` relative to the session mod folder.
pub const ASSET_XML_REL: &str = "data/config/export/main/asset/assets.xml";
/// Session maps relative to the session mod folder.
pub const SESSIONS_MAPS_REL: &str = "data/sessions/maps";
/// Mod graphics relative to the session mod folder.
pub const MODGRAPHICS_REL: &str = "data/modgraphics";
/// ModTool tag marker.
pub const MODTOOL_TAG: &str = "modtool.tag";
/// `$G_BASEGUIDLOWEST`: a session GUID is custom when `>=` this value.
pub const BASE_GUID_LOWEST: u32 = 1_400_000_000;
/// First GUID tried by `GETFREEGUID("1999807000")` for new sessions.
pub const SESSION_GUID_BASE: u32 = 1_999_807_000;
/// The four map-picture coordinates used by `WMDRAW` (source 76753/76754).
pub const MAP_PICTURE_WIDTH: i32 = 1024;
/// Map picture height.
pub const MAP_PICTURE_HEIGHT: i32 = 800;
/// Map picture left offset inside the world-map window.
pub const MAP_PICTURE_OFFSET_X: i32 = 10;
/// Map picture top offset inside the world-map window.
pub const MAP_PICTURE_OFFSET_Y: i32 = 50;
/// `WorldMap.jpg` (`$APPRES & "WorldMap.jpg"`).
pub const MAP_PICTURE_FILE: &str = "WorldMap.jpg";

/// The hard-coded spline `y` used when saving a route (source 77413).
pub const SPLINE_Y: &str = "-0.181641";

/// Anchor GUID of the session asset ModOp (`Type="addNextSibling"`).
pub const SESSION_ANCHOR_GUID: &str = "180014";
/// Anchor GUID of the map-template asset ModOp and the Crown Falls replacement.
pub const MAP_TEMPLATE_ANCHOR_GUID: &str = "110933";
/// GUID of the `SessionSwitch` add ModOps (`Type="add"`).
pub const SESSION_SWITCH_ANCHOR_GUID: &str = "140011";
/// First `SessionSwitch` loaded-good ID.
pub const SESSION_SWITCH_LOADED_GOOD: &str = "535";
/// First `SessionSwitch` upgraded-good ID.
pub const SESSION_SWITCH_UPGRADED_GOOD: &str = "2524";
/// Fixed `SecondPartyMotivation` population.
pub const SECOND_PARTY_POPULATION: &str = "15000002";
/// Fixed `SecondPartyMotivation` amount.
pub const SECOND_PARTY_AMOUNT: &str = "300";
/// Fixed `SecondPartyReferenceUnlock` GUID.
pub const SECOND_PARTY_REFERENCE_UNLOCK: &str = "1010464";
/// Fixed `WorldMapSound/UIClickEvent`.
pub const WORLD_MAP_SOUND_EVENT: &str = "9818389";
/// Fixed session camera loop sequences.
pub const CAMERA_LOOP_SEQUENCE_1: &str = "11";
/// Second camera loop sequence.
pub const CAMERA_LOOP_SEQUENCE_2: &str = "10";
/// Region asset GUID for Arctic sessions.
pub const ARCTIC_REGION_GUID: &str = "160001";
/// Region asset GUID for Enbesa (`africa`) sessions.
pub const AFRICA_REGION_GUID: &str = "114327";
/// The fixed `MapTemplate/Name` is the cleaned session name; the original also
/// wrote `Name=session_name` in the session asset.
pub const SESSION_STANDARD_NAME: &str = "session_name";
/// Key-binding command prefix (`JumpToSession(<guid>)`).
pub const KEY_BINDING_COMMAND_PREFIX: &str = "TextSources.TextSourceRoots.Interface.JumpToSession";
/// Default keyboard shortcut in `GETSESSIONNAME` (source 78041).
pub const DEFAULT_SESSION_KEY: &str = "Keypad 7";
/// The first random-name entry added by the startup code (source 43068).
pub const DEFAULT_SESSION_NAME: &str = "Pogobuckel's Paradise";
/// `res/Sessions` relative to the app root.
pub const RES_SESSIONS_REL: &str = "res/Sessions";
/// `names.txt` in `res/Sessions`.
pub const SESSION_NAMES_FILE: &str = "names.txt";
/// Languages that receive copies of `texts_german.xml` (77524-77547,
/// 77825-77848).
///
/// The original copies to Brazilian and Portuguese as well (77526, 77540).
/// The game cannot show these two, so no copy is made for them; one that
/// exists is kept in step (`translation::other_text_files`).
pub const TEXT_LANGUAGES: [&str; 10] = [
    "english",
    "chinese",
    "french",
    "italian",
    "japanese",
    "korean",
    "polish",
    "spanish",
    "taiwanese",
    "russian",
];

/// The six third-party trader choices of `GETSESSIONNAME` (source 78015–78016).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TraderOption {
    /// `Third_party_*` participant ID written to `FixedPreplacedParticipants`.
    pub id: &'static str,
    /// Checkbox label.
    pub label: &'static str,
}

/// Trader checkboxes in the exact `GETSESSIONNAME` / `CREATESESSION` order.
pub const SESSION_TRADERS: [TraderOption; 6] = [
    TraderOption {
        id: "Third_party_02_Blake",
        label: "Blake",
    },
    TraderOption {
        id: "Third_party_07_Jailor_Bleakworth",
        label: "Eli",
    },
    TraderOption {
        id: "Third_party_08_Kahina",
        label: "Kahina",
    },
    TraderOption {
        id: "Third_party_06_Nate",
        label: "Nate",
    },
    TraderOption {
        id: "Third_party_03_Pirate_Harlow",
        label: "Harlow",
    },
    TraderOption {
        id: "Third_party_05_Sarmento",
        label: "Sarmento",
    },
];

/// Base-game session region fallback used for flag images
/// (`WORLDMAPPER` source 77009–77020).
pub const BASE_SESSION_REGIONS: [(&str, &str); 5] = [
    ("180023", "moderate"),
    ("110934", "moderate"),
    ("180045", "arctic"),
    ("180025", "colony01"),
    ("112132", "africa"),
];

/// `flag_*.bmp` for a lower-case region key (source 77000–77019).
pub fn flag_icon_for_region(region_key: &str) -> &'static str {
    match region_key.to_ascii_lowercase().as_str() {
        "moderate" => "flag_moderate.bmp",
        "arctic" => "flag_arctic.bmp",
        "colony01" => "flag_colony01.bmp",
        "africa" => "flag_africa.bmp",
        _ => "flag.bmp",
    }
}

/// Flag image for a session row: first `GETSESSIONREGION`, then the legacy
/// base-session fallback map, else `flag.bmp`.
pub fn flag_icon_for_session(session_guid: &str, region: Option<&str>) -> &'static str {
    if let Some(region) = region
        && !region.trim().is_empty()
    {
        let icon = flag_icon_for_region(region);
        if icon != "flag.bmp" {
            return icon;
        }
    }
    for (guid, key) in BASE_SESSION_REGIONS {
        if guid == session_guid {
            return flag_icon_for_region(key);
        }
    }
    "flag.bmp"
}

/// Errors from the world-map / Sessions backend.
#[derive(Debug, thiserror::Error)]
pub enum WorldMapError {
    /// A filesystem operation failed.
    #[error("I/O error at {path}: {source}")]
    Io {
        /// Offending path.
        path: PathBuf,
        /// Underlying error.
        #[source]
        source: io::Error,
    },
    /// `modtool-tools` failed (XML/XPath/world-map helper).
    #[error(transparent)]
    Tools(#[from] modtool_tools::common::ToolsError),
    /// The tolerant DOM rejected an edit.
    #[error(transparent)]
    Xml(#[from] modtool_core::asset_xml::XmlError),
    /// GUID allocation failed.
    #[error(transparent)]
    Guid(#[from] GuidError),
    /// A shared research XML helper failed.
    #[error(transparent)]
    Research(#[from] ResearchError),
    /// A required file or directory is missing.
    #[error("missing file: {0}")]
    MissingFile(PathBuf),
    /// A session GUID is not a custom session.
    #[error("session {0} is not a custom session (GUID below the mod range)")]
    NotCustomSession(String),
    /// A session GUID was not found in the current world map.
    #[error("session not found: {0}")]
    SessionNotFound(String),
    /// A spline name was not found in the world map.
    #[error("spline not found: {0}")]
    SplineNotFound(String),
    /// A new/renamed session would collide with an existing one.
    #[error("session name collision: {0}")]
    DuplicateSessionName(String),
    /// A map-picture coordinate lies outside the picture bounds.
    #[error("map coordinate ({x}, {z}) is outside 0..{width} x 0..{height}")]
    OutsideMap {
        /// Picture-relative x.
        x: i32,
        /// Picture-relative z.
        z: i32,
        /// Picture width.
        width: i32,
        /// Picture height.
        height: i32,
    },
    /// A coordinate could not be parsed as a number.
    #[error("invalid coordinate in {context}: {value:?}")]
    InvalidCoordinate {
        /// Field/file context.
        context: String,
        /// Raw value.
        value: String,
    },
    /// The FC `<->` XML conversion found malformed data.
    #[error("malformed FC data: {0}")]
    MalformedFc(String),
    /// A session asset file could not be created/modified.
    #[error("{0}")]
    Invalid(String),
}

fn io_error(path: &Path, source: io::Error) -> WorldMapError {
    WorldMapError::Io {
        path: path.to_path_buf(),
        source,
    }
}
