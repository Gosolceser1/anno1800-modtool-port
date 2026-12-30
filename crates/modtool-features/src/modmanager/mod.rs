//! Mod folders of ModTool and the game: lists and types for the MOD Manager,
//! switching mods on and off and taking exported mods over into `EditorFiles`.
//!
//! What the original does wrong and this port does right:
//! * `GETMODTYPE` tested `yard_` twice, so trade routes had no type (47899).
//! * `MODNAMEGUID` returned the GUID in both fields (66944).
//! * `UNDERSCOREMODS` has a typo in its mode test (47999); a mod that cannot
//!   be renamed is reported and does not stop the others.
//! * Folder names and GUIDs from lists are checked before anything is deleted,
//!   and links are never followed.

use modtool_core::autoit::autoit_int;
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::Path;
use std::path::PathBuf;

use modtool_core::asset_xml::{Document, NodeId};
use modtool_core::path::SafeRelativePath;
pub use modtool_tools::common::import_node;
use modtool_tools::pretty::serialize_pretty_bytes;
use thiserror::Error;

use crate::translation::{CleanStringMode, GameTextDictionary, clean_string};

mod files;
mod lists;
mod manager;
mod pickup;
mod removal;
mod tags;

pub use files::*;
pub use lists::*;
pub use manager::*;
pub use pickup::*;
pub use removal::*;
pub use tags::*;

/// `$G_ASSETXML` relative path (38961): `\data\config\export\main\asset\assets.xml`.
pub const ASSETS_XML_RELATIVE: &str = "data/config/export/main/asset/assets.xml";
/// `modtool.tag` (`[ModTool]` header + content type line).
pub const MODTOOL_TAG_FILE: &str = "modtool.tag";
/// Optional description file edited/read by the mod manager.
pub const MODTOOL_DESC_FILE: &str = "modtool.desc";
/// Marker distinguishing new (`MOD package`) from `Old MOD Package` folders.
pub const PACKAGE_DIR_FILE: &str = "package_dir.txt";
/// Anno Mod Loader metadata file (case-insensitive on Windows; legacy
/// ModTool wrote `modinfo.Json`).
pub const MODINFO_FILE: &str = "modinfo.json";
/// `$ODICTCOMPAT` value (44370): reason returned by `MODCHECKCOMPATIBILITY`.
pub const UNSUPPORTED_REASON: &str = "Unsupported";
/// EditorFiles folder receiving mods whose type matches no switch branch.
pub const UNKNOWN_MOD_FOLDER: &str = "_uUnknownMODs";

/// Structured errors from mod-manager operations.
#[derive(Debug, Error)]
pub enum ModManagerError {
    /// A mod folder name is not a single portable path component.
    #[error("invalid mod folder name: {0:?}")]
    InvalidFolderName(String),
    /// `MODDELETE` only accepts positive decimal GUIDs.
    #[error("invalid GUID: {0:?}")]
    InvalidGuid(String),
    /// The source folder/file does not exist inside the supplied root.
    #[error("mod folder not found: {0}")]
    ModNotFound(PathBuf),
    /// A destination folder already exists and overwrite was not requested.
    #[error("destination mod folder already exists: {0}")]
    DestinationExists(String),
    /// `set_mod_active(true, ..)` was called with a name without `-`.
    #[error("not a passive mod folder (missing '-' prefix): {0:?}")]
    NotPassive(String),
    /// `set_mod_active(false, ..)` was called with a passive `-name`.
    #[error("mod folder is already passive: {0:?}")]
    AlreadyPassive(String),
    /// A symlink or Windows reparse point was encountered where a real
    /// directory/file is required.
    #[error("refusing to follow symlink/reparse point: {0}")]
    Symlink(PathBuf),
    /// A path exists but is not a directory.
    #[error("not a directory: {0}")]
    NotADirectory(PathBuf),
    /// An XML document is missing, unreadable or has no root element.
    #[error("XML document cannot be read or parsed: {0}")]
    UnreadableXml(PathBuf),
    /// I/O failure with the affected path.
    #[error("I/O error at {path}: {source}")]
    Io {
        /// Path involved.
        path: PathBuf,
        /// OS error.
        source: io::Error,
    },
}

fn io_error(path: &Path, source: io::Error) -> ModManagerError {
    ModManagerError::Io {
        path: path.to_path_buf(),
        source,
    }
}

fn is_not_found(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::NotFound
}
