//! Construction menus and production chains: the menu database, the mods
//! `0Menus` and `0Chains` of the user, and what an object writes into its own mod.
//!
//! `EditorFiles/_lGlobalBuildMenu/000000 BuildMenus.xml` holds all menus; it is
//! built from the copy in `org` and the menu operations of every mod.

mod chain_export;
mod custom;
mod demands;
mod files;
mod names;
mod patch;
mod rows;
mod slots;
mod texts;
mod update;
mod write;
mod xml;

pub use chain_export::*;
pub use custom::*;
pub use demands::*;
pub use files::*;
pub use names::*;
pub use patch::*;
pub use rows::*;
pub use slots::*;
pub use texts::*;
pub use update::*;
pub use write::*;
use xml::*;

use std::path::{Path, PathBuf};

use modtool_core::asset_xml::XmlError;
use serde::Serialize;
use thiserror::Error;

/// `$G_BASEGUIDLOWEST`: first GUID treated as a mod-created object.
pub const BASE_GUID_LOWEST: u32 = 1_400_000_000;
/// `$G_BASEGUID`: default base for `GETFREEGUID` (same as the lowest value).
pub const BASE_GUID: u32 = 1_400_000_000;
/// Number of tiles in the new-menu/new-chain editors (`$NUMENTRIES = 36`).
pub const MENU_EDITOR_ENTRIES: usize = 36;
/// Anchor GUID used by `NEWMENU*`/`NEWPRODCHAIN*` for new assets (`Type="addnextsibling"`).
pub const NEW_ASSET_ANCHOR_GUID: &str = "112790";
/// Asset wrapper path inside a mod (`$G_ASSETXML`).
pub const ASSET_RELATIVE_PATH: &str = "data/config/export/main/asset/assets.xml";
/// Working merged build-menu database (`$APPSOURCE & "_lGlobalBuildMenu\000000 BuildMenus.xml"`).
pub const BUILD_MENU_RELATIVE_PATH: &str = "_lGlobalBuildMenu/000000 BuildMenus.xml";
/// Original build-menu snapshot copied by `UPDATEBUILDMENUS`.
pub const BUILD_MENU_ORIGINAL_RELATIVE_PATH: &str = "_lGlobalBuildMenu/org/000000 BuildMenus.xml";
/// Population demand database (`$APPSOURCE & "Population\000000 [Demands].xml"`).
pub const DEMANDS_RELATIVE_PATH: &str = "Population/000000 [Demands].xml";
/// `$G_LANGUAGE_TEXTFILES`: language files written by `ADDGUITEXT`/`REMOVEGUITEXT`.
pub const TEXT_FILES: [&str; 11] = [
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
/// Folder name suffix of a custom-menu mod (`SORTER() & "0Menus"`).
pub const MENU_MOD_FOLDER: &str = "0Menus";
/// Folder name suffix of a custom-chain mod (`SORTER() & "0Chains"`).
pub const CHAIN_MOD_FOLDER: &str = "0Chains";

/// Structured errors for build-menu and production-chain operations.
#[derive(Debug, Error)]
pub enum BuildMenuError {
    /// A file could not be read or written.
    #[error("I/O error at {path}: {source}")]
    Io {
        /// Path involved.
        path: PathBuf,
        /// Underlying OS error.
        #[source]
        source: std::io::Error,
    },
    /// A file could not be parsed as XML (DTD/entity refusal or encoding error).
    #[error("XML error in {path}: {source}")]
    Xml {
        /// Path involved.
        path: PathBuf,
        /// Underlying tolerant-DOM parse error.
        #[source]
        source: XmlError,
    },
    /// A DOM edit failed.
    #[error("XML DOM operation failed: {0}")]
    Dom(#[from] XmlError),
    /// An input value is invalid (empty GUID, unsafe identifier, bad layout, ...).
    #[error("invalid input: {0}")]
    Invalid(String),
    /// A required input file or directory does not exist.
    #[error("missing required input: {0}")]
    Missing(String),
}

fn io_error(path: &Path, source: std::io::Error) -> BuildMenuError {
    BuildMenuError::Io {
        path: path.to_path_buf(),
        source,
    }
}

fn xml_error(path: &Path, source: XmlError) -> BuildMenuError {
    BuildMenuError::Xml {
        path: path.to_path_buf(),
        source,
    }
}

/// Kind of custom asset stored in the `0Menus` / `0Chains` mods.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum CustomAssetKind {
    /// A `ConstructionCategory` build menu (`0Menus`, `_lMenuMODs`).
    Menu,
    /// A `ProductionChain` (`0Chains`, `_lProdChainMODs`).
    Chain,
}

impl CustomAssetKind {
    /// Literal folder suffix (`0Menus` / `0Chains`), also used in list rows.
    pub const fn folder(self) -> &'static str {
        match self {
            Self::Menu => MENU_MOD_FOLDER,
            Self::Chain => CHAIN_MOD_FOLDER,
        }
    }

    /// Default `MODGETTEMPLATE` filter used by `NEWMENU_GETMODS` / `NEWPRODCHAINS_GETMODS`.
    pub const fn template_filter(self) -> &'static str {
        match self {
            Self::Menu => "ConstructionCategory",
            Self::Chain => "ProductionChain",
        }
    }

    /// The two custom-asset kinds in the order the original checks them
    /// (`0Chains` first in `ISCUSTOMMENU`, `0Menus` first in `DELCUSTOMMENU`).
    pub const ALL: [Self; 2] = [Self::Menu, Self::Chain];
}

/// Explicit filesystem roots and switches used by the build-menu backend.
///
/// The AutoIt code uses process-global paths (`@ScriptDir`, `$GGANNOPATH`,
/// `$GGTARGET`, `$G_MODTOOL_FIRST`) and the current working directory.  The
/// Rust port takes every path from this struct; nothing here consults the
/// current directory or a hard-coded drive.
///
/// `app_dir` is the ModTool directory (`@ScriptDir`: the folder containing
/// `EditorFiles`, `Temp`, `res`, `new_mods`).  `mods_root` is the Anno
/// `mods` directory (`$GGANNOPATH & "\mods"`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildMenuLayout {
    /// ModTool root (`@ScriptDir`).
    pub app_dir: PathBuf,
    /// Templates such as `chain_add.xml` (`$APPRES`).
    pub res_dir: PathBuf,
    /// Anno `mods` directory (may be a test directory; never created implicitly
    /// except by functions that write custom menus, which create the needed
    /// subdirectories under it).
    pub mods_root: PathBuf,
    /// `SORTER()`: `"_"` when `$G_MODTOOL_FIRST` is non-zero (default), else `""`.
    pub sorter_prefix: String,
    /// `$G_BASEGUIDLOWEST` (default [`BASE_GUID_LOWEST`]).
    pub base_guid_lowest: u32,
    /// `$G_LANGUAGE_TEXTFILES` (default [`TEXT_FILES`]).
    pub text_files: Vec<String>,
}

impl BuildMenuLayout {
    /// Create a layout with the default sorter (`"_"`), base GUID and text files.
    pub fn new(app_dir: impl Into<PathBuf>, mods_root: impl Into<PathBuf>) -> Self {
        let app_dir = app_dir.into();
        Self {
            res_dir: app_dir.join("res"),
            app_dir,
            mods_root: mods_root.into(),
            sorter_prefix: "_".to_owned(),
            base_guid_lowest: BASE_GUID_LOWEST,
            text_files: TEXT_FILES.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    /// Set the mod-folder prefix: `true` → `"_"` (`G_MODTOOL_FIRST != 0`),
    /// `false` → `""`.
    pub fn with_modtool_first(mut self, modtool_first: bool) -> Self {
        self.sorter_prefix = (if modtool_first { "_" } else { "" }).to_owned();
        self
    }

    /// Read the templates from the program's own `res` folder.
    pub fn with_res_dir(mut self, res_dir: impl Into<PathBuf>) -> Self {
        self.res_dir = res_dir.into();
        self
    }

    /// Override `$G_BASEGUIDLOWEST`.
    pub fn with_base_guid(mut self, base_guid_lowest: u32) -> Self {
        self.base_guid_lowest = base_guid_lowest;
        self
    }

    /// `$APPSOURCE`: `EditorFiles/`.
    pub fn editor_files(&self) -> PathBuf {
        self.app_dir.join("EditorFiles")
    }

    /// `$APPRES`: `res/`.
    pub fn res_dir(&self) -> PathBuf {
        self.res_dir.clone()
    }

    /// `$APPTEMP`: `Temp/`.
    pub fn temp_dir(&self) -> PathBuf {
        self.app_dir.join("Temp")
    }

    /// `$GGTARGET`: `new_mods/`.
    pub fn target_dir(&self) -> PathBuf {
        self.app_dir.join("new_mods")
    }

    /// `@ScriptDir & "\modgraphics\"`.
    pub fn modgraphics_dir(&self) -> PathBuf {
        self.app_dir.join("modgraphics")
    }

    /// `EditorFiles/_tAll/`.
    pub fn t_all_dir(&self) -> PathBuf {
        self.editor_files().join("_tAll")
    }

    /// `EditorFiles/_lMenuMODs/`.
    pub fn menu_mods_dir(&self) -> PathBuf {
        self.editor_files().join("_lMenuMODs")
    }

    /// `EditorFiles/_lProdChainMODs/`.
    pub fn chain_mods_dir(&self) -> PathBuf {
        self.editor_files().join("_lProdChainMODs")
    }

    /// `EditorFiles/_lGlobalBuildMenu/` (parent of the working database and
    /// the `org/` snapshot).
    pub fn global_build_menu_dir(&self) -> PathBuf {
        self.editor_files().join("_lGlobalBuildMenu")
    }

    /// Working merged build-menu database.
    pub fn build_menu_path(&self) -> PathBuf {
        self.editor_files().join(BUILD_MENU_RELATIVE_PATH)
    }

    /// Untouched original build-menu snapshot.
    pub fn build_menu_original_path(&self) -> PathBuf {
        self.editor_files().join(BUILD_MENU_ORIGINAL_RELATIVE_PATH)
    }

    /// Per-menu files indexed by `_lMenuAll/xml.list` (`EditorFiles/_lGlobalBuildMenu/all/`
    /// in the original distribution; `EditorFiles/_tAll/` in a configured install).
    pub fn build_menu_all_dir(&self) -> PathBuf {
        self.global_build_menu_dir().join("all")
    }

    /// `EditorFiles/_lMenuAll/xml.list` (the AutoIt path spells it `xml.List`;
    /// the shipped file is lower-case and Windows resolves either).
    pub fn menu_summary_list_path(&self) -> PathBuf {
        self.editor_files().join("_lMenuAll").join("xml.list")
    }

    /// `EditorFiles/ProductionChain/`.
    pub fn production_chain_dir(&self) -> PathBuf {
        self.editor_files().join("ProductionChain")
    }

    /// `EditorFiles/Population/000000 [Demands].xml` (source of the working
    /// population database in `Temp/Population/`).
    pub fn demands_original_path(&self) -> PathBuf {
        self.editor_files().join(DEMANDS_RELATIVE_PATH)
    }

    /// Working population database used by `UPDATEBUILDMENUS`:
    /// `Temp/Population/000000 [Demands].xml`.
    pub fn working_demands_path(&self) -> PathBuf {
        self.temp_dir()
            .join("Population")
            .join("000000 [Demands].xml")
    }

    /// `mods/<sorter><folder>` for a custom-asset kind.
    pub fn custom_mod_dir(&self, kind: CustomAssetKind) -> PathBuf {
        self.mods_root
            .join(format!("{}{}", self.sorter_prefix, kind.folder()))
    }

    /// `mods/<sorter><folder>/data/config/export/main/asset/assets.xml`.
    pub fn custom_assets_path(&self, kind: CustomAssetKind) -> PathBuf {
        self.custom_mod_dir(kind).join(ASSET_RELATIVE_PATH)
    }

    /// `mods/<sorter><folder>/data/config/gui/`.
    pub fn custom_text_dir(&self, kind: CustomAssetKind) -> PathBuf {
        self.custom_mod_dir(kind).join("data/config/gui")
    }

    /// Whether `guid` numeric value is at or above `$G_BASEGUIDLOWEST`
    /// (`Int($ID) >= Int($G_BASEGUIDLOWEST)` in the AutoIt source).
    pub fn is_mod_guid(&self, guid: &str) -> bool {
        guid_number(guid) >= u64::from(self.base_guid_lowest)
    }

    /// Default [`AssetFiles`] for `_tAll` plus the shipped `all/` folder so
    /// real distributions work without copying menu files.
    pub fn default_assets(&self) -> AssetFiles {
        AssetFiles::new([
            self.t_all_dir(),
            self.build_menu_all_dir(),
            self.production_chain_dir(),
        ])
    }
}
