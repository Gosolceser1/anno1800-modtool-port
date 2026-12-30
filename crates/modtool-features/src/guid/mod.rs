//! GUIDs of mods: the list of used GUIDs (`GETUSEDGUIDS` 57429,
//! `RELEASEUNUSEDGUIDS` 47948), GUIDs used by two mods (`SCANDOUBLEGUIDS`
//! 68018, `FIXDOUBLEGUIDS` 67993) and changing a GUID (67947).
//!
//! Different from the original on purpose: the reserved GUIDs always stay
//! reserved, a GUID that one mod uses twice gets a new number only from the
//! second time on, and files are replaced only after they were written.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::{Document, NodeId};
use modtool_core::files::atomic_write;
use modtool_mods::guid::{GUID_RANGE_HIGH, GUID_RANGE_LOW, Guid, GuidError, GuidRegistry};

/// `$G_GUID_MIN` (source 38600) = `$G_BASEGUIDLOWEST` (38958).
pub const GUID_MIN: u32 = GUID_RANGE_LOW;
/// `$G_GUID_MAX` (source 38601).
pub const GUID_MAX: u32 = GUID_RANGE_HIGH;
/// Exclusive upper bound of `VALIDGUID` (`Int($GUID) < 2147483647`).
pub const VALID_GUID_MAX_EXCLUSIVE: u32 = 2_147_483_647;
/// Name of the AutoIt/CreateCache used-GUID cache (`$APPTEMP & "guids.cache"`).
pub const CACHE_FILE_NAME: &str = "guids.cache";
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

impl From<modtool_core::xml::XmlFileError> for GuidManagerError {
    fn from(error: modtool_core::xml::XmlFileError) -> Self {
        match error {
            modtool_core::xml::XmlFileError::Io { path, source } => Self::Io { path, source },
            modtool_core::xml::XmlFileError::Xml { path, source } => Self::Xml { path, source },
        }
    }
}

mod double;
mod regions;
mod release;
mod used;
mod xml;

pub use double::*;
pub use regions::*;
pub use release::*;
pub use used::*;
use xml::*;

/// `ADDUSEDGUID` (57411-57415): record GUIDs at or above `$G_BASEGUIDLOWEST`.
///
/// Returns `true` when the GUID was new to the registry. Both this function
/// uses the registry's configured base, fixing the 5.5
/// mismatch where a customised `$G_BASEGUID` changed `ISFREEGUID` but
/// `ADDUSEDGUID` kept comparing against the fixed `$G_BASEGUIDLOWEST`.
pub fn add_used_guid(guid: u32, registry: &mut GuidRegistry) -> bool {
    if guid < registry.base() {
        return false;
    }
    registry.insert(Guid::new(guid), "used")
}
