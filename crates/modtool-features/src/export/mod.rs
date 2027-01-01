//! Saving a mod: everything `CREATEMOD` (53064) and the `SAVE...` functions of
//! the editors do between the edited asset and the finished folder in
//! `new_mods`. [`plan_export`] checks a request, [`build_mod`] writes the mod
//! as a whole and installs it. Also the backend of the asset splitter window
//! (`SPLITASSETS` 68691, `EXPORTTEMPLATES` 68539).
//!
//! Unlike the original, a mod folder is replaced only when the new one is
//! complete, and texts are escaped where they are written.

mod add_file;
mod anno1800;
mod build;
mod dependencies;
mod files;
mod joined;
mod model;
mod modinfo;
mod modtool_data;
mod names;
mod outputs;
mod request;
mod split_assets;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use modtool_anno::legacy_split::{
    self, LegacySplitError, LegacySplitOptions, LegacySplitSummary, LocalSource,
    OverwritePolicy as SplitOverwritePolicy, TemplateList,
};
use modtool_core::asset_xml::{Document, NodeId, NodeKind, XmlError};
use modtool_core::path::{SafeRelativePath, safe_file_name};
use modtool_core::xml::XmlFileError;
pub(crate) use modtool_core::xml::escape_xml_text;
use modtool_mods::compiler::LegacyEditor;
use modtool_mods::guid::{Guid, GuidError, GuidRegistry};
use modtool_mods::metadata::{MetadataError, ModMetadata};
use modtool_mods::modops::{ModOpsDocument, ModOpsError, summarize_issues};
use modtool_mods::store::{
    CollisionPolicy, InstallOutcome, InstallRequest, ModStore, StoreError, validate_mod_name,
};
use modtool_tools::beautify::beautify_modops;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::buildmenu::{
    self, BuildMenuError, BuildMenuLayout, BuildMenuList, BuildMenuOutput, ProductionChainExport,
};
pub use crate::buildmenu::{
    FactoryTierData, NameTable, PoolListRow, ProductionChainOutcome, output_build_menu,
    output_pool_lists, output_production_chain,
};
use crate::translation::{
    self, GameTextDictionary, SaveLanguageInput, SaveLanguagesReport, TranslationError,
};
use crate::triggers::{
    self, TriggerError, TriggerGeneration, TriggerNames, TriggerOutputOptions, TriggerResetOutcome,
    TriggerState,
};

pub use add_file::*;
pub use build::*;
pub use files::*;
pub use model::*;
pub use modinfo::*;
pub use modtool_data::*;
pub use names::*;
pub use outputs::*;
pub use request::*;
pub use split_assets::*;

// ---------------------------------------------------------------------------
// Constants and filesystem layout
// ---------------------------------------------------------------------------

/// Mod-relative path of the generated ModOps file (`$G_ASSETXML`, 38961).
pub const ASSETS_XML_RELATIVE_PATH: &str = "data/config/export/main/asset/assets.xml";

/// `modtool.tag` (`CREATEMODTAG` / `modtool-mods::MODTOOL_TAG_FILE`).
pub const MODTOOL_TAG_FILE: &str = "modtool.tag";

/// The `modinfo` file name written by `MAKEJSON` (68484).  The Anno mod loader
/// and the shipped mods use this exact spelling; Windows resolves it
/// case-insensitively as `modinfo.json`.  [`ModInfoRequest::file_name`] can
/// override it.
pub const MODINFO_FILE_NAME: &str = "modinfo.json";

/// `$G_BASEGUIDLOWEST` / `$G_BASEGUID` default (38957–38958).
pub const BASE_GUID_LOWEST: u32 = 1_400_000_000;

/// `GET2VAL` default width and height (`$VAL1 = 3`, `$VAL2 = 3`, 54408).
pub const DEFAULT_MODEL_WIDTH: f64 = 3.0;
/// `GET2VAL` default height.
pub const DEFAULT_MODEL_HEIGHT: f64 = 3.0;

/// Default content-type line of `modtool.tag` per editor (`CREATEMOD` callers).
pub const fn editor_tag_type(editor: LegacyEditor) -> &'static str {
    match editor {
        LegacyEditor::Product => "Product",
        LegacyEditor::Farm => "Farm",
        LegacyEditor::Factory => "Factory",
        LegacyEditor::Item => "Item",
        LegacyEditor::Vehicle => "Vehicle",
        LegacyEditor::Public => "Public",
    }
}

/// `GETREGIONSTRING()` (48226–48244) return value for a set of checked region
/// boxes: `Moderate`, `Colony01`, `Arctic`, `Africa` in that fixed order.
pub fn region_string(moderate: bool, colony01: bool, arctic: bool, africa: bool) -> String {
    let mut regions: Vec<&str> = Vec::new();
    if moderate {
        regions.push("Moderate");
    }
    if colony01 {
        regions.push("Colony01");
    }
    if arctic {
        regions.push("Arctic");
    }
    if africa {
        regions.push("Africa");
    }
    regions.join(";")
}

/// `SORTER()` (67472–67476): `_` while `modtool_first` is non-zero.
pub fn sorter_prefix(modtool_first: bool) -> &'static str {
    if modtool_first { "_" } else { "" }
}

/// Paths and global switches used by the export pipeline.
///
/// The original reads these from process globals (`@ScriptDir`, `$GGTARGET`,
/// `$G_MODTOOL_FIRST`, `$G_BASEGUIDLOWEST`, `$G_MOD_AUTHOR`, `$G_VERSION`).
/// The port takes them from this struct so tests and the GUI can use any
/// directory; nothing consults the current working directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportLayout {
    /// Shared build-menu layout: `app_dir` (`@ScriptDir`), Anno `mods_root`,
    /// `$G_MODTOOL_FIRST` prefix, base GUID and language text files.
    pub build: BuildMenuLayout,
    /// `$GGTARGET`: the ModTool `new_mods` directory.
    pub new_mods_dir: PathBuf,
    /// `$G_MOD_AUTHOR` used for `ModToolAuthor` and `CreatorName`.
    pub author: String,
    /// `$G_VERSION` written as `ModToolVersion` when non-empty.
    pub version: String,
    /// Read-only folder `FIXMODEL` takes model files from; `None` uses the
    /// layout's own `modgraphics`.
    pub model_source_dir: Option<PathBuf>,
}

impl ExportLayout {
    /// Layout rooted at the ModTool directory `app_dir` (`@ScriptDir`):
    /// `new_mods` is `app_dir/new_mods`; `res`, `EditorFiles` and `modgraphics`
    /// are resolved through [`BuildMenuLayout`].  The Anno `mods` directory of
    /// the shared layout defaults to `app_dir/mods` and is not used unless the
    /// caller supplies an [`InstallOptions::target`].
    pub fn new(app_dir: impl Into<PathBuf>) -> Self {
        let app_dir = app_dir.into();
        Self {
            build: BuildMenuLayout::new(&app_dir, app_dir.join("mods")),
            new_mods_dir: app_dir.join("new_mods"),
            author: String::new(),
            version: String::new(),
            model_source_dir: None,
        }
    }

    /// Use a different `new_mods` directory (`$GGTARGET`).
    pub fn with_new_mods_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.new_mods_dir = dir.into();
        self
    }

    /// Set `$G_MOD_AUTHOR`.
    pub fn with_author(mut self, author: impl Into<String>) -> Self {
        self.author = author.into();
        self
    }

    /// Set `$G_VERSION`.
    pub fn with_version(mut self, version: impl Into<String>) -> Self {
        self.version = version.into();
        self
    }

    /// Set `$G_MODTOOL_FIRST` (affects `SORTER()` only).
    pub fn with_modtool_first(mut self, modtool_first: bool) -> Self {
        self.build = self.build.with_modtool_first(modtool_first);
        self
    }

    /// Set `$G_BASEGUIDLOWEST`.
    pub fn with_base_guid(mut self, base_guid_lowest: u32) -> Self {
        self.build = self.build.with_base_guid(base_guid_lowest);
        self
    }

    /// `SORTER()` for this layout.
    pub fn sorter(&self) -> &str {
        &self.build.sorter_prefix
    }

    /// `@ScriptDir`.
    pub fn app_dir(&self) -> &Path {
        &self.build.app_dir
    }

    /// `EditorFiles/`.
    pub fn editor_files(&self) -> PathBuf {
        self.build.editor_files()
    }

    /// `EditorFiles/_tAll/`.
    pub fn t_all_dir(&self) -> PathBuf {
        self.build.t_all_dir()
    }

    /// `res/`.
    pub fn res_dir(&self) -> PathBuf {
        self.build.res_dir()
    }

    /// `modgraphics/`.
    pub fn modgraphics_dir(&self) -> PathBuf {
        self.build.modgraphics_dir()
    }

    /// `bin/` (`$APPBIN`).
    pub fn bin_dir(&self) -> PathBuf {
        self.app_dir().join("bin")
    }

    /// `source_xml/` (`$GGTEMPLATES` lives here).
    pub fn source_xml_dir(&self) -> PathBuf {
        self.app_dir().join("source_xml")
    }
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// Structured errors from export/output/splitter operations.
#[derive(Debug, Error)]
pub enum ExportError {
    /// A file system operation failed.
    #[error("I/O error at {path}: {source}")]
    Io {
        /// Path being accessed.
        path: PathBuf,
        /// Underlying OS error.
        #[source]
        source: std::io::Error,
    },
    /// XML could not be parsed from a named file.
    #[error("XML error in {path}: {source}")]
    Xml {
        /// Path being parsed.
        path: PathBuf,
        /// Underlying tolerant-DOM error.
        #[source]
        source: XmlError,
    },
    /// A DOM edit failed.
    #[error("XML DOM operation failed: {0}")]
    Dom(#[from] XmlError),
    /// The save document is not a valid ModOps document.
    #[error("ModOps validation failed: {0}")]
    ModOps(#[from] ModOpsError),
    /// A required input file or directory is missing.
    #[error("missing required input: {0}")]
    MissingInput(PathBuf),
    /// A caller-supplied value is invalid.
    #[error("invalid input: {0}")]
    InvalidInput(String),
    /// A generated or caller-supplied relative path is unsafe.
    #[error("unsafe relative path {path:?}: {reason}")]
    UnsafePath {
        /// The rejected path.
        path: String,
        /// Why it was rejected.
        reason: String,
    },
    /// The target mod folder exists and overwriting was not confirmed.
    #[error("mod folder already exists (overwrite was not confirmed): {0}")]
    ModExists(PathBuf),
    /// `<target>/Assets` holds something that the Asset Splitter did not write, and the user
    /// has not said that it may be replaced.
    #[error(
        "the folder holds files that the Asset Splitter did not write and is not replaced: {0}"
    )]
    ForeignFolder(PathBuf),
    /// `modtool-mods` metadata validation failed.
    #[error(transparent)]
    Metadata(#[from] MetadataError),
    /// A build-menu/production-chain helper failed.
    #[error(transparent)]
    BuildMenu(#[from] BuildMenuError),
    /// A translation helper failed.
    #[error(transparent)]
    Translation(#[from] TranslationError),
    /// A trigger helper failed.
    #[error(transparent)]
    Trigger(#[from] TriggerError),
    /// The mod install store failed.
    #[error(transparent)]
    Store(#[from] StoreError),
    /// GUID parsing or allocation failed.
    #[error(transparent)]
    Guid(#[from] GuidError),
    /// The Rust AssetSplit port failed.
    #[error(transparent)]
    Split(#[from] LegacySplitError),
    /// JSON serialization failed.
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    /// The generated `assets.xml` failed ModOps validation.
    #[error("generated assets.xml is not a valid ModOps document: {0}")]
    InvalidSaveXml(String),
}

fn io_error(path: &Path, source: std::io::Error) -> ExportError {
    ExportError::Io {
        path: path.to_path_buf(),
        source,
    }
}

impl From<XmlFileError> for ExportError {
    fn from(error: XmlFileError) -> Self {
        match error {
            XmlFileError::Io(path, source) if source.kind() == std::io::ErrorKind::NotFound => {
                Self::MissingInput(path)
            }
            XmlFileError::Io(path, source) => Self::Io { path, source },
            XmlFileError::Xml(path, source) => Self::Xml { path, source },
        }
    }
}
