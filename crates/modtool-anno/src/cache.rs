//! Direct port of the original `CreateCache.exe` editor cache builder.
//!
//! The authoritative sources for this module are the fresh ILSpy 11.0.0.9375
//! decompilation at `_research/extracted/ilspy/CreateCache/CreateCache.decompiled.cs`
//! and the identical user-supplied `CreateCache/CreateCache.cs`. Every cache
//! list, dictionary, line format and output file name below mirrors a
//! function of that class; the C# function name is cited in the doc comment of
//! each ported function.
//!
//! # What the original program does
//!
//! `CreateCache.exe <lang> <Anno-Path> [-f]` is run from `<ModTool>/bin` and
//! derives the editor caches from data that the other tools have prepared:
//!
//! 1. `integrateAnnoLang()` reads `../source_xml/texts_<lang>.xml` and fills
//!    `textOriginalCache` and `globalLang`.
//! 2. `addInternalMods()` walks `../EditorFiles/_tAll/*.xml` (the per-asset
//!    ModOps wrappers written by `AssetSplit.exe -m -f`) and calls `integrate`.
//! 3. `addExternalMods()` scans the mod folders in `../Temp`, `../new_mods`
//!    and `<Anno>/mods`, reads their `assets.xml` and `texts_<lang>.xml`,
//!    integrates them and (for folders carrying `modtool.tag`) writes the
//!    re-authored ModOp back to `_tAll` and the `*MODs` folders.
//! 4. `CreateCollection()` merges every `_tAll/*.xml` into `collection.xml`
//!    and the `ConstructionCategory` subset into `000000 BuildMenus.xml`.
//! 5. `cleanLanguage()` re-reads `collection.xml` to build `rarity`,
//!    `models`, `modelsCFG` and the text whitelist, then filters the game
//!    texts into `textOriginalCache`/`textCache`.
//! 6. `saveCache()` expands `inCacheDict`/`outCacheDict` into human-readable
//!    lines and writes eleven `../Temp/*.cache` files with CRLF line endings.
//!
//! The original also declares `ProductIDs`, `FarmIDs`, `FactoryIDs`,
//! `ItemIDs`, `ShipIDs`, `PublicIDs`, `FreeAreaTypes`, `skinsCache`,
//! `modsModToolCache`, `modsActiveCache` and `modsProdChains` but never
//! populates or writes them (each name occurs exactly once in the ILSpy
//! output, at its declaration). The faithful [`EditorCache`] fields therefore
//! stay empty; [`FamilyIdLists`] is an explicitly marked extension that
//! derives the legacy `res/cache/*_ids.cache` lists from `collection.xml`.
//!
//! `templates.xml`, `properties.xml` and `used_templates.txt` are not read by
//! `CreateCache.exe`; they are inputs of `AssetSplit.exe`. For convenience this
//! module can reproduce the cache-relevant part of the `AssetSplit -m -f`
//! pipeline in memory when [`CacheLayout::raw_assets_xml`] is configured (see
//! [`prepare_raw_editor_files`], which ports `extract_assets`, the fixlist
//! template/property merge and the `BaseAssetGUID` fixing of
//! `AssetSplit.exe`; formatting, comments and Ingredient insertion are not
//! relevant to the caches and are left to `legacy_split`).
//!
//! # Path handling
//!
//! The C# program hard-codes `..\Temp`, `..\res`, `<Anno>\mods` and writes
//! relative to its working directory (`bin`). The Rust port takes every input
//! and output path from [`CacheLayout`]; [`CacheBuilder::build`] performs no
//! writes at all, and [`CacheBuild::write`] only writes beneath the explicit
//! layout paths supplied by the caller. Missing optional folders and files are
//! reported through [`CacheDiagnostic`]s instead of crashing the process.
//!
//! # Output file names and casing
//!
//! `saveCache()` writes eleven files into `..\Temp` in a fixed order:
//! `texts_<g_lang>.cache`, `texts_original.cache`, `regions.cache`,
//! `skins.cache`, `icons.cache`, `guids.cache`, `inputs.cache`,
//! `outputs.cache`, `rarity.cache`, `models.cache`, `modelsCFG.cache`.
//! The AutoIt launcher (`_STARTUP` 42997–43001) passed `$G_LANG_NAMES[$G_LANG]`
//! as the first argument (`English`, `German`, `French`, `Italian`, `Chinese`,
//! `Japanese`, `Korean`, `Polish`, `Russian`, `Spanish`, `Taiwanese`), and the
//! C# used `g_lang = args[0]` verbatim, so the observed cold-start run wrote
//! `Temp/texts_German.cache` (capital `G`; 483,558 B) — not
//! `texts_german.cache`. The AutoIt readers use
//! `texts_<lowercase game language>.cache` and rely on NTFS case
//! insensitivity.
//!
//! [`CacheBuilder::language`] takes the normalised lower-case game-language
//! name because that is the actual name of the `source_xml/texts_<lang>.xml`
//! and mod `texts_<lang>.xml` inputs; [`editor_cache_file_names`] maps the
//! eleven known names case-insensitively to the `$G_LANG_NAMES` spelling for
//! the output file, reproducing the observed original name. Unknown language
//! names (retail extras such as `brazilian`) are passed through verbatim,
//! exactly as the C# `g_lang` would have been. `bin/collection.xml` and
//! `EditorFiles/_lGlobalBuildMenu/org/000000 BuildMenus.xml` keep the
//! observed original names (see [`CacheLayout::from_app_root`] and
//! [`BUILD_MENU_RELATIVE_PATH`]). `CacheMode::CollectionOnly` (`-c`) exits
//! before `saveCache()` in the original, so it writes only those two files.
//!
//! # Formatting of generated XML
//!
//! Generated `_tAll`/`*MODs` ModOp files, `collection.xml` and the build-menu
//! file are serialized through the tolerant XML DOM. They are semantically
//! equivalent to the .NET `XmlDocument.Save` output but not byte-identical
//! (indentation and XML declaration handling differ). The `.cache` files are
//! byte-compatible in encoding (UTF-8 without BOM), line endings (CRLF) and
//! line contents.
//!
//! # Original defects fixed in the Rust port
//!
//! Original bugs are not carried over. The following deliberate deviations
//! from `CreateCache.exe` were made (tests cover each one):
//!
//! * Exact-token de-duplication and replacement in `inCacheDict`/`outCacheDict`
//!   ([`OrderedPairs`]): the C# `String.Contains` test dropped distinct GUIDs
//!   that happened to be substrings. A re-integrated asset (for example a mod
//!   overriding a game asset) replaces its previous input/output, icon and
//!   region entries instead of leaving stale links; all `FactoryInputs` and
//!   `FactoryOutputs` items are read (the C# used at most two inputs and only
//!   the first output).
//! * `unsupported.guid` filtering applies to the building GUID *and* to every
//!   referenced product GUID in both inputs and outputs, matching the
//!   compatibility filtering the AutoIt loaders apply; unsupported entries are
//!   dropped from the IO caches instead of leaking through one side.
//! * `findAllNodes` emits each text-bearing path once (the C# repeated paths
//!   for same-named siblings), and `FixFile` replaces the exact indexed child
//!   (`Item[2]`, ...) and creates missing index gaps correctly instead of
//!   overwriting the first sibling or losing values.
//! * `guids.cache` contains only integrated assets (GUID and non-empty
//!   Template). The C# added the GUID before checking the Template, so
//!   template-less assets polluted it. Identifiers are trimmed and empty
//!   GUID/Template values are treated as missing.
//! * Generated ModTool ModOps keep the original child order (the C# moved the
//!   asset to the end of its ModOp); `Author:`/`Autor:` comments keep
//!   everything after the first colon, and existing `unknown` authors are
//!   completed as before.
//! * Human-readable lines are clean and consistent: no dangling `"; "`, a
//!   single space after "von", every input/producer is translated, and unknown
//!   GUIDs are displayed as the GUID instead of an empty name. Rebuilding the
//!   lists is idempotent (`prepare_save_lines` no longer appends duplicates).
//! * Empty technical values are skipped instead of producing junk entries:
//!   empty GUIDs, Templates, regions, skin names/descriptions, rarity values,
//!   model filenames, product references and `ModToolProductionChain` aliases.
//!   An empty `IconFilename` falls back to `res/noicon.png` instead of the bare
//!   `modgraphics` directory. Blank lines in `used_templates.txt`,
//!   `unsupported.guid` and `include_texts.txt` are ignored (an empty used
//!   template used to select *every* asset).
//! * Text caches contain one line per GUID: duplicate game texts keep the last
//!   value (used for `globalLang` too), later mod texts replace earlier mod
//!   lines in place, and skin/game fallback texts never override mod texts or
//!   duplicate a key. `cleanLanguage` keys lines by the part before `"->"`
//!   (the C# split on `'-'`), reports malformed entries and drops them.
//! * Rarity and variation model caches are resolved from the last definition
//!   of each asset GUID in the collection; empty values are skipped and stale
//!   rarity/model entries of overridden assets are removed.
//! * `CreateCollection` merges every `ModOp` of a file (the C# imported only
//!   the first) and classifies each ModOp for the build menu independently.
//! * `CopyAll`/`copy_tree` with `-f` overwrites files at every nesting level;
//!   the C# passed the flag only to recursive calls.
//!
//! The port also deliberately differs from the executable where the C# silently
//! swallowed errors or wrote relative to its working directory:
//!
//! * All paths come from [`CacheLayout`]; there is no hard-coded `..\Temp`,
//!   `..\res`, `D:\Games` or `bin` working directory. [`CacheBuilder::build`]
//!   is pure and [`CacheBuild::write`] only writes beneath the layout paths.
//! * `statusOut` (`cc.txt`/`cc.ok` handshake, lines 466-473) is replaced by the
//!   in-memory [`BuildLog::status`] list.
//! * Missing required inputs (`res/*`, `source_xml/texts_<lang>.xml`,
//!   `_tAll` for the `_tAll`-based modes) return [`CacheError`]. Missing
//!   optional inputs (mod folders, `include_texts.txt`, `used_templates.txt`
//!   outside raw mode, a mod's `modinfo.Json`/language file) are reported as
//!   diagnostics. The C# crashes on the former and ignores the latter in
//!   `catch {}` blocks; one consequence is that a missing `..\Temp` folder
//!   makes the original skip `..\new_mods` as well, while this port scans every
//!   container independently.
//! * Malformed individual `_tAll`/mod files, malformed text entries, missing
//!   rarity/model GUIDs and unsafe generated file names are diagnosed and
//!   skipped; the original aborts the current loop/document or crashes
//!   (`CreateCollection`, `cleanLanguage`, `integrate`). Input XML is parsed in
//!   strict mode like `XmlDocument.Load`.
//! * Directory entries are sorted (case-insensitive), giving deterministic
//!   cache order instead of filesystem enumeration order.
//! * [`complete_asset`], [`node_to_modops_xml`] and [`fix_file`] are pure: the
//!   original writes `<base>.xml`/the `NodeToFile` target/`xmlTarget`
//!   implicitly. Callers write the returned documents themselves.
//! * `modtool.desc` is recorded in [`ModScan`] as extra metadata; the C# only
//!   tests for `modtool.tag`.
//! * Escaping is delegated to the XML DOM; `findAllNodes` ignores comments,
//!   CDATA and processing instructions instead of raising an XPath error.
//! * The family ID lists, `used_templates` report, `clean` report, `raw_assets`
//!   summary, diagnostics and `BuildLog` are Rust additions.
//!
//! Known legacy limitation: the original `-m:<dir>` branch appends cache files
//! (`saveCache(1)`), so repeated incremental runs can still accumulate old
//! lines on disk. Within one build all lists are duplicate-free; a full rebuild
//! is recommended instead of incremental `-m` runs (the original AutoIt
//! launcher never invokes `-m:`).

use std::collections::{HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::{Document, NodeId, NodeKind, XmlError};
use modtool_core::path::SafeRelativePath;
use serde::Serialize;
use thiserror::Error;

// ---------------------------------------------------------------------------
// Constants copied from CreateCache.exe / AssetSplit.exe
// ---------------------------------------------------------------------------

/// Directory names of the `*MODs` output folders used by `integrate`.
pub const MOD_FOLDER_PRODUCTS: &str = "_pProductsMODs";
pub const MOD_FOLDER_FARMS: &str = "_tFarmsMODs";
pub const MOD_FOLDER_FACTORIES: &str = "_tFactoriesMODs";
pub const MOD_FOLDER_ITEMS: &str = "_iItemsMODs";
pub const MOD_FOLDER_SHIPS: &str = "_sShipsMODs";
pub const MOD_FOLDER_PUBLIC: &str = "_tPublicMODs";
pub const MOD_FOLDER_SKINS: &str = "_lSkinsMODs";
pub const MOD_FOLDER_PROD_CHAIN: &str = "_lProdChainMODs";
pub const MOD_FOLDER_MENUS: &str = "_lMenuMODs";
pub const MOD_FOLDER_EFFECTS: &str = "_lEffectsMODs";
pub const MOD_FOLDER_FARMFIELDS: &str = "_tFarmfieldsMODs";

/// Relative folder of the merged global build menu file.
pub const BUILD_MENU_RELATIVE_PATH: &str = "_lGlobalBuildMenu/org/000000 BuildMenus.xml";

/// `$G_LANG_NAMES` (AutoIt line 38952) in `$G_LANG` order, excluding the
/// trailing empty sentinel. The original launcher passed these strings to
/// `CreateCache.exe` (`CreateCache.exe German "<game>"`), which used the first
/// argument verbatim as `g_lang` in `..\Temp\texts_<g_lang>.cache`.
pub const CACHE_LANGUAGE_NAMES: [&str; 11] = [
    "English",
    "German",
    "French",
    "Italian",
    "Chinese",
    "Japanese",
    "Korean",
    "Polish",
    "Russian",
    "Spanish",
    "Taiwanese",
];

/// Canonical `$G_LANG_NAMES` spelling used in the `texts_<name>.cache` file
/// name for a language argument.
///
/// The known eleven language names are matched case-insensitively and mapped
/// to their `$G_LANG_NAMES` spelling (`"german"` → `"German"`, `"English"` →
/// `"English"`); anything else (for example retail extras `"brazilian"`) is
/// returned trimmed but otherwise unchanged, mirroring the C# `g_lang =
/// args[0]`.
pub fn cache_language_name(language: &str) -> &str {
    let trimmed = language.trim();
    CACHE_LANGUAGE_NAMES
        .iter()
        .copied()
        .find(|name| name.eq_ignore_ascii_case(trimmed))
        .unwrap_or(trimmed)
}

/// The 67 template names for which `AssetSplit.exe` merges template properties
/// and `properties.xml` default values (field `fixlist` in `AssetSplit`).
pub const ASSET_SPLIT_FIXLIST: [&str; 67] = [
    "Guildhouse",
    "SlotFactoryBuilding7",
    "WarShip",
    "TradeShip",
    "CultureBuilding",
    "FactoryBuilding7",
    "StreetBuilding",
    "HarborWarehouse7",
    "Warehouse",
    "HarborLandingStage7",
    "OilPumpBuilding",
    "HarborOffice",
    "FarmBuilding",
    "QuestItem",
    "PublicServiceBuilding",
    "PowerplantBuilding",
    "HarborWarehouseStrategic",
    "HarborDepot",
    "FreeAreaBuilding",
    "HeavyFreeAreaBuilding",
    "Product",
    "HeavyFactoryBuilding",
    "PublicServiceBuildingWithBus",
    "Market",
    "CityInstitutionBuilding",
    "Shipyard",
    "HarborBuildingAttacker",
    "RepairCrane",
    "CultureBuildingColony",
    "BuildPermitBuilding",
    "BuildPermitModules",
    "ItemSpecialAction",
    "GuildhouseItem",
    "TownhallItem",
    "CultureItem",
    "ShipSpecialist",
    "DivingBellShip",
    "VehicleItem",
    "HarborOfficeItem",
    "FactoryBuilding7_Arctic",
    "FreeAreaBuilding_Arctic",
    "FarmBuilding_Arctic",
    "Monument_with_Shipyard",
    "AirShip",
    "HeavyFreeAreaBuilding_Arctic",
    "Heater_Arctic",
    "SlotFactoryBuilding7_Arctic",
    "TradeShipPermit",
    "ResearchCenter",
    "BuffFactoryModule",
    "CityInstitutionBuilding_Africa",
    "WorkAreaRiverBuilding",
    "ItemSet",
    "FactoryBuilding7_BuildPermit",
    "HarborLandingStage7_BuildPermit",
    "DocklandModuleRepair",
    "DocklandModule",
    "HarborOrnament",
    "Restaurant",
    "TowerRestaurant",
    "Multifactory",
    "FreeAreaRecipeBuilding",
    "FreeAreaBuilding_BuildPermit",
    "FarmBuilding_BuildPermit",
    "Hacienda",
    "VisitorPier",
    "VisitorPierColony",
];

/// Hard-coded whitelist prefixes in `CreateCache.cleanLanguage` (lines 497-543
/// of the decompiled source). Duplicates are preserved exactly as in the C#.
pub const CLEAN_LANGUAGE_HARDCODED_IDS: [&str; 47] = [
    "2111001",
    "2121100",
    "1340001",
    "1340003",
    "1340005",
    "1340007",
    "1340009",
    "1340011",
    "1340013",
    "1340015",
    "1340017",
    "1340018",
    "1340019",
    "1340021",
    "1340023",
    "1340025",
    "1340027",
    "1340029",
    "180025",
    "180023",
    "180045",
    "800384",
    "800385",
    "800386",
    "800387",
    "800390",
    "800432",
    "800384",
    "800385",
    "800386",
    "800387",
    "800390",
    "800432",
    "800433",
    "800703",
    "801999",
    "110934",
    "133700000",
    "1414010000",
    "1414010003",
    "1414010005",
    "1414010007",
    "112132",
    "803423",
    "803421",
    "803422",
    "2221100",
];

// ---------------------------------------------------------------------------
// Errors, diagnostics and progress
// ---------------------------------------------------------------------------

/// Error type for cache input/output operations.
#[derive(Debug, Error)]
pub enum CacheError {
    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("XML error in {path}: {source}")]
    Xml {
        path: PathBuf,
        #[source]
        source: XmlError,
    },
    #[error("XML error while building cache output: {0}")]
    XmlDocument(#[from] XmlError),
    #[error("required cache input is missing: {0}")]
    MissingInput(PathBuf),
    #[error("unsafe path or name: {0}")]
    UnsafePath(String),
    #[error("invalid cache configuration: {0}")]
    Config(String),
}

impl CacheError {
    fn io(path: &Path, source: io::Error) -> Self {
        CacheError::Io {
            path: path.to_path_buf(),
            source,
        }
    }
}

/// Severity of a [`CacheDiagnostic`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticLevel {
    Info,
    Warning,
    Error,
}

/// Structured diagnostic for missing optional inputs, skipped mods and
/// malformed individual files. The original program often swallowed such
/// failures in `catch {}` blocks; the port records them instead.
#[derive(Debug, Clone, Serialize)]
pub struct CacheDiagnostic {
    pub level: DiagnosticLevel,
    pub code: &'static str,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<PathBuf>,
}

/// One entry of the `statusOut(...)` progress protocol.
///
/// `CreateCache.exe` writes `owner|message;current;total` to `cc.txt` and
/// touches `cc.ok` so that the AutoIt launcher can display progress. The Rust
/// port records the same updates in memory instead of using handshake files
/// (`statusOut`, decompiled lines 466-473).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StatusUpdate {
    pub owner: String,
    pub message: String,
    pub current: usize,
    pub total: usize,
}

/// Accumulated side outputs of a cache build: diagnostics, progress events,
/// scanned mods, generated ModTool mod files and pending mod-graphics copies.
#[derive(Debug, Clone, Default, Serialize)]
pub struct BuildLog {
    pub diagnostics: Vec<CacheDiagnostic>,
    pub status: Vec<StatusUpdate>,
    pub mods: Vec<ModScan>,
    pub generated_mod_files: Vec<GeneratedModFile>,
    pub graphics_copies: Vec<GraphicsCopy>,
}

impl BuildLog {
    fn push(
        &mut self,
        level: DiagnosticLevel,
        code: &'static str,
        message: impl Into<String>,
        path: Option<&Path>,
    ) {
        self.diagnostics.push(CacheDiagnostic {
            level,
            code,
            message: message.into(),
            path: path.map(Path::to_path_buf),
        });
    }

    fn info(&mut self, code: &'static str, message: impl Into<String>, path: Option<&Path>) {
        self.push(DiagnosticLevel::Info, code, message, path);
    }

    fn warning(&mut self, code: &'static str, message: impl Into<String>, path: Option<&Path>) {
        self.push(DiagnosticLevel::Warning, code, message, path);
    }

    fn status(&mut self, owner: &str, message: &str, current: usize, total: usize) {
        crate::progress::report(owner, message, current, total);
        self.status.push(StatusUpdate {
            owner: owner.to_owned(),
            message: message.to_owned(),
            current,
            total,
        });
    }
}

/// A scanned mod folder (`addExternalMods`).
#[derive(Debug, Clone, Serialize)]
pub struct ModScan {
    /// Folder name inside the scanned container (e.g. `MyMod`).
    pub name: String,
    pub folder: PathBuf,
    /// Status owner string passed to `addExternalMods` (`ModTool: ` or `Anno 1800: `).
    pub info: String,
    /// Author from `modinfo.Json` (`CreatorName`), or `unknown`.
    pub author: String,
    /// Folder contains `modtool.tag`; its assets were re-emitted to `_tAll`.
    pub is_modtool: bool,
    /// `texts_<lang>.xml` loaded and integrated.
    pub has_language: bool,
    /// Number of `/ModOps/ModOp/Asset` nodes in the mod's `assets.xml`.
    pub assets: usize,
    /// Text entries integrated from the mod's language file.
    pub language_entries: usize,
    /// ModTool-authored files emitted for this mod.
    pub generated_files: usize,
    /// Subdirectories of the mod's `data` folder (excluding `config`) that
    /// are copied to `modgraphics/data/<name>`.
    pub graphics_dirs: Vec<String>,
    /// Contents of `modtool.desc`, if present (not read by the C# program;
    /// recorded as metadata for the Rust tooling).
    pub modtool_desc: Option<String>,
}

/// One ModTool-authored ModOp file produced by `integrate` for a mod that
/// carries `modtool.tag`.
#[derive(Debug, Clone, Serialize)]
pub struct GeneratedModFile {
    /// File name (invalid Windows characters removed, `_MOD].xml` suffix).
    pub filename: String,
    /// One of the `*MODs` folders below `EditorFiles`, if the template maps to
    /// one; the file is always also written to `_tAll`.
    pub mod_folder: Option<String>,
    pub guid: String,
    pub template: String,
    /// Effective author (`modinfo.Json`, comment override or existing value).
    pub author: String,
    /// Serialized `<ModOps><ModOp ...>...</ModOp></ModOps>` document.
    pub xml: String,
}

/// Pending copy of a mod's `data/<name>` folder to `modgraphics/data/<name>`.
#[derive(Debug, Clone, Serialize)]
pub struct GraphicsCopy {
    pub mod_name: String,
    pub source: PathBuf,
    /// Directory name below `data` (for example `modgraphics`).
    pub data_subdir: String,
    /// Owner string of the scanned container (for diagnostics).
    pub info: String,
}

// ---------------------------------------------------------------------------
// Layout and options
// ---------------------------------------------------------------------------

/// Explicit filesystem layout for a cache build.
///
/// `from_app_root` mirrors the original directory layout relative to the
/// ModTool root (the parent of `bin`, where `CreateCache.exe` ran):
/// `res/`, `source_xml/`, `EditorFiles/`, `modgraphics/`, `Temp/`,
/// `new_mods/`, `bin/collection.xml` and `bin/include_texts.txt`.
/// Every field is public so callers can point at extracted data in a different
/// location (for example `target/retail-current/...`).
#[derive(Debug, Clone, Serialize)]
pub struct CacheLayout {
    /// ModTool root; base for icon path strings (`<root>\res\noicon.png`,
    /// `<root>\modgraphics\...`).
    pub app_root: PathBuf,
    /// Game install folder that contains `mods/`. `None` skips game mods.
    pub anno_dir: Option<PathBuf>,
    pub res_dir: PathBuf,
    pub source_xml_dir: PathBuf,
    pub editor_files_dir: PathBuf,
    pub modgraphics_dir: PathBuf,
    /// Directory receiving the eleven `.cache` files (original `..\Temp`).
    pub cache_out_dir: PathBuf,
    /// Output path of `collection.xml` (original `bin\collection.xml`).
    pub collection_path: PathBuf,
    /// `include_texts.txt` used by `cleanLanguage`; missing files are
    /// diagnosed and treated as empty instead of crashing.
    pub include_texts_path: Option<PathBuf>,
    /// `used_templates.txt` (read by `AssetSplit`, used by the raw-asset
    /// pipeline and reported in [`CacheBuild::used_templates`]).
    pub used_templates_path: Option<PathBuf>,
    /// `new_mods` container scanned by `addExternalMods` (original `..\new_mods`).
    pub new_mods_dir: PathBuf,
    /// `Temp` container scanned as mods by `addExternalMods` (original `..\Temp`)
    /// and the default cache output directory.
    pub temp_dir: PathBuf,
    /// Compatibility input: raw game `assets.xml`. When set, [`CacheBuilder`]
    /// builds the internal assets with the cache-relevant `AssetSplit -m -f`
    /// pipeline instead of reading `EditorFiles/_tAll`.
    pub raw_assets_xml: Option<PathBuf>,
    /// Raw game `templates.xml` (required with `raw_assets_xml`).
    pub raw_templates_xml: Option<PathBuf>,
    /// Raw game `properties.xml` (required with `raw_assets_xml`).
    pub raw_properties_xml: Option<PathBuf>,
}

impl CacheLayout {
    /// Build the standard ModTool layout rooted at `app_root`.
    pub fn from_app_root(app_root: impl Into<PathBuf>) -> Self {
        let app_root = app_root.into();
        Self {
            res_dir: app_root.join("res"),
            source_xml_dir: app_root.join("source_xml"),
            editor_files_dir: app_root.join("EditorFiles"),
            modgraphics_dir: app_root.join("modgraphics"),
            cache_out_dir: app_root.join("Temp"),
            collection_path: app_root.join("bin").join("collection.xml"),
            include_texts_path: Some(app_root.join("bin").join("include_texts.txt")),
            used_templates_path: Some(app_root.join("res").join("used_templates.txt")),
            new_mods_dir: app_root.join("new_mods"),
            temp_dir: app_root.join("Temp"),
            raw_assets_xml: None,
            raw_templates_xml: None,
            raw_properties_xml: None,
            anno_dir: None,
            app_root,
        }
    }

    /// Set the game directory (enables scanning `<anno>/mods`).
    pub fn with_anno_dir(mut self, anno_dir: impl Into<PathBuf>) -> Self {
        self.anno_dir = Some(anno_dir.into());
        self
    }

    /// Configure raw game XML inputs (`assets.xml`, `templates.xml`,
    /// `properties.xml`) and bypass `EditorFiles/_tAll` for internal assets.
    pub fn with_raw_game_xml(
        mut self,
        assets: impl Into<PathBuf>,
        templates: impl Into<PathBuf>,
        properties: impl Into<PathBuf>,
    ) -> Self {
        self.raw_assets_xml = Some(assets.into());
        self.raw_templates_xml = Some(templates.into());
        self.raw_properties_xml = Some(properties.into());
        self
    }

    fn t_all_dir(&self) -> PathBuf {
        self.editor_files_dir.join("_tAll")
    }

    fn build_menu_path(&self) -> PathBuf {
        self.editor_files_dir.join(BUILD_MENU_RELATIVE_PATH)
    }
}

/// Options that mirror command-line flags of `CreateCache.exe` plus extension
/// switches. (`AssetSplit -m -f` is always emulated in raw-asset mode.)
#[derive(Debug, Clone, Serialize)]
pub struct CacheOptions {
    /// `-f` / `force_model_copy`: when copying mod `data` folders, overwrite
    /// existing files at every nesting level (defect fix: the C# only
    /// overwrote nested files).
    pub force_model_copy: bool,
    /// Extension: derive [`FamilyIdLists`] from the merged collection.
    pub derive_family_ids: bool,
}

impl Default for CacheOptions {
    fn default() -> Self {
        Self {
            force_model_copy: false,
            derive_family_ids: true,
        }
    }
}

/// Build mode corresponding to the original command lines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum CacheMode {
    /// `CreateCache.exe <lang> <Anno-Path>`: full cache build.
    Full,
    /// `CreateCache.exe -c` / `-io`: `CreateCollection()` only.
    CollectionOnly,
    /// `CreateCache.exe <lang> <Anno-Path> -m:<dir>`: integrate one mods
    /// folder, append caches and recreate the collection.
    ModsOnly { mods_dir: PathBuf },
}

// ---------------------------------------------------------------------------
// Template groups (`res/templateGroups.xml`)
// ---------------------------------------------------------------------------

/// The seven template groups from `res/templateGroups.xml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TemplateGroups {
    pub product: Vec<String>,
    pub farm: Vec<String>,
    pub factory: Vec<String>,
    pub item: Vec<String>,
    pub vehicle: Vec<String>,
    pub public: Vec<String>,
    pub skin: Vec<String>,
}

/// Template family classification used for the `*MODs` output folders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TemplateFamily {
    Product,
    Farm,
    Factory,
    Item,
    Vehicle,
    Public,
    Skin,
    ProductionChain,
    ConstructionCategory,
    ItemEffectTargetPool,
    Farmfield,
}

impl TemplateFamily {
    /// Folder below `EditorFiles` that receives a ModTool mod file, or `None`
    /// for templates that are only saved to `_tAll`.
    pub const fn mod_folder(self) -> Option<&'static str> {
        match self {
            TemplateFamily::Product => Some(MOD_FOLDER_PRODUCTS),
            TemplateFamily::Farm => Some(MOD_FOLDER_FARMS),
            TemplateFamily::Factory => Some(MOD_FOLDER_FACTORIES),
            TemplateFamily::Item => Some(MOD_FOLDER_ITEMS),
            TemplateFamily::Vehicle => Some(MOD_FOLDER_SHIPS),
            TemplateFamily::Public => Some(MOD_FOLDER_PUBLIC),
            TemplateFamily::Skin => Some(MOD_FOLDER_SKINS),
            TemplateFamily::ProductionChain => Some(MOD_FOLDER_PROD_CHAIN),
            TemplateFamily::ConstructionCategory => Some(MOD_FOLDER_MENUS),
            TemplateFamily::ItemEffectTargetPool => Some(MOD_FOLDER_EFFECTS),
            TemplateFamily::Farmfield => Some(MOD_FOLDER_FARMFIELDS),
        }
    }
}

impl TemplateGroups {
    /// Parse `templateGroups.xml` (`initTemplates`, lines 180-213).
    ///
    /// The C# XPath expressions are `/Templates/<Group>/Item`; `Item/Item` is
    /// the Item family. InnerText is used verbatim (not trimmed).
    pub fn from_document(document: &Document) -> Self {
        let mut groups = Self::default();
        let Some(root) = document.root_element() else {
            return groups;
        };
        if document.name(root) != Some("Templates") {
            return groups;
        }
        let collect = |group: &str| -> Vec<String> {
            document
                .child(root, group)
                .map(|node| {
                    document
                        .children_named(node, "Item")
                        .filter_map(|item| document.text_content(item))
                        .map(|text| text.into_owned())
                        .collect()
                })
                .unwrap_or_default()
        };
        groups.product = collect("Product");
        groups.farm = collect("Farm");
        groups.factory = collect("Factory");
        groups.item = collect("Item");
        groups.vehicle = collect("Vehicle");
        groups.public = collect("Public");
        groups.skin = collect("Skin");
        groups
    }

    /// Load and parse `templateGroups.xml` (C# throws if the file is missing).
    pub fn load(path: &Path) -> Result<Self, CacheError> {
        let document = read_document(path)?;
        Ok(Self::from_document(&document))
    }

    /// Classify a template exactly as `initTemplates` + `integrate` do.
    ///
    /// The group lists are checked first (Product, Farm, Factory, Item,
    /// Vehicle, Public, Skin), then the four hard-coded special templates.
    pub fn family_of(&self, template: &str) -> Option<TemplateFamily> {
        let has = |list: &[String]| list.iter().any(|entry| entry == template);
        if has(&self.product) {
            Some(TemplateFamily::Product)
        } else if has(&self.farm) {
            Some(TemplateFamily::Farm)
        } else if has(&self.factory) {
            Some(TemplateFamily::Factory)
        } else if has(&self.item) {
            Some(TemplateFamily::Item)
        } else if has(&self.vehicle) {
            Some(TemplateFamily::Vehicle)
        } else if has(&self.public) {
            Some(TemplateFamily::Public)
        } else if has(&self.skin) {
            Some(TemplateFamily::Skin)
        } else {
            match template {
                "ProductionChain" => Some(TemplateFamily::ProductionChain),
                "ConstructionCategory" => Some(TemplateFamily::ConstructionCategory),
                "ItemEffectTargetPool" => Some(TemplateFamily::ItemEffectTargetPool),
                "Farmfield" => Some(TemplateFamily::Farmfield),
                _ => None,
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Ordered string dictionary (`Dictionary<string, string>`)
// ---------------------------------------------------------------------------

/// Insertion-ordered `string -> string` map used for `inCacheDict` and
/// `outCacheDict`. The values are semicolon-joined GUID lists.
///
/// The original program de-duplicated list entries with `String.Contains`,
/// which drops distinct GUIDs that happen to be substrings (for example `"10"`
/// is skipped when `"100"` is already present). This implementation uses exact
/// token (set) semantics and supports replacing/removing entries so a later
/// definition of the same asset does not leave stale production links behind.
#[derive(Debug, Clone, Default, Serialize)]
pub struct OrderedPairs {
    entries: Vec<(String, String)>,
    #[serde(skip)]
    index: HashMap<String, usize>,
}

impl OrderedPairs {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.index
            .get(key)
            .map(|&position| self.entries[position].1.as_str())
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.index.contains_key(key)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Entries in insertion order.
    pub fn entries(&self) -> &[(String, String)] {
        &self.entries
    }

    /// Keys in insertion order.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|(key, _)| key.as_str())
    }

    /// Insert or replace a value.
    pub fn insert(&mut self, key: impl Into<String>, value: impl Into<String>) {
        let key = key.into();
        let value = value.into();
        if let Some(&position) = self.index.get(&key) {
            self.entries[position].1 = value;
        } else {
            self.index.insert(key.clone(), self.entries.len());
            self.entries.push((key, value));
        }
    }

    /// Append `piece` to the semicolon-separated value of `key` unless the
    /// exact token is already present. The original used `String.Contains`
    /// here (decompiled lines 843-873 for outputs and 857-890 for inputs),
    /// which mis-deduplicated substring GUIDs; the Rust port compares exact
    /// `;`-separated tokens instead.
    pub fn add_piece(&mut self, key: &str, piece: &str) {
        if let Some(&position) = self.index.get(key) {
            let value = &mut self.entries[position].1;
            if !value.split(';').any(|token| token == piece) {
                value.push(';');
                value.push_str(piece);
            }
        } else {
            self.index.insert(key.to_owned(), self.entries.len());
            self.entries.push((key.to_owned(), piece.to_owned()));
        }
    }

    /// Remove `key` and return its value.
    pub fn remove(&mut self, key: &str) -> Option<String> {
        let position = self.index.remove(key)?;
        let (_, value) = self.entries.remove(position);
        // Re-index the entries after the removed position.
        for (offset, (entry_key, _)) in self.entries.iter().enumerate().skip(position) {
            self.index.insert(entry_key.clone(), offset);
        }
        Some(value)
    }

    /// Remove the exact token `piece` from every value (used before adding the
    /// current outputs of a building, so an overridden asset does not remain a
    /// stale producer of its old products). Entries whose value becomes empty
    /// are dropped.
    pub fn remove_value_token(&mut self, piece: &str) {
        let mut changed = false;
        for (_, value) in &mut self.entries {
            let tokens: Vec<&str> = value.split(';').filter(|token| *token != piece).collect();
            let joined = tokens.join(";");
            if joined != *value || joined.is_empty() {
                *value = joined;
                changed = true;
            }
        }
        if changed {
            let removed_keys: Vec<String> = self
                .entries
                .iter()
                .filter(|(_, value)| value.is_empty())
                .map(|(key, _)| key.clone())
                .collect();
            if !removed_keys.is_empty() {
                self.entries.retain(|(key, _)| !removed_keys.contains(key));
                self.index.clear();
                for (position, (key, _)) in self.entries.iter().enumerate() {
                    self.index.insert(key.clone(), position);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// EditorCache: the ported static state of CreateCache.EXE
// ---------------------------------------------------------------------------

/// Structured editor cache: the ported static fields of `CreateCache` plus the
/// input resources it loaded.
#[derive(Debug, Clone, Default, Serialize)]
pub struct EditorCache {
    pub language: String,
    pub templates: TemplateGroups,
    pub unsupported: Vec<String>,
    /// `globalLang`: GUID -> text (game texts overridden by mod texts).
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    pub global_lang: HashMap<String, String>,
    /// `inCacheDict`: building GUID -> `;`-joined input product GUIDs.
    pub in_cache_dict: OrderedPairs,
    /// `outCacheDict`: output product GUID -> `;`-joined producer building GUIDs.
    pub out_cache_dict: OrderedPairs,
    /// `modelsCache`: asset GUID -> localized asset name when available.
    pub models_cache: Vec<String>,
    /// `modelsCFGCache`: asset GUID -> `Object/Variations/Item/Filename` value.
    pub models_cfg_cache: Vec<String>,
    /// `skinsCache`: written to `skins.cache` but never populated by the C#.
    pub skins_cache: Vec<String>,
    /// `inCache`: `inputs.cache` lines (mapping + human-readable lines).
    pub in_cache: Vec<String>,
    /// `outCache`: `outputs.cache` lines.
    pub out_cache: Vec<String>,
    pub regions_cache: Vec<String>,
    /// `textOriginalCache`: game texts filtered by `cleanLanguage`.
    pub text_original_cache: Vec<String>,
    /// `textCache`: `texts_<Lang>.cache` lines (file name uses the
    /// `$G_LANG_NAMES` spelling, e.g. `texts_German.cache`, via
    /// [`editor_cache_file_names`]).
    pub text_cache: Vec<String>,
    pub icon_cache: Vec<String>,
    pub guids_cache: Vec<String>,
    /// Declared but never populated by `CreateCache.exe`.
    pub mods_modtool_cache: Vec<String>,
    pub mods_active_cache: Vec<String>,
    pub mods_prod_chains: Vec<String>,
    /// Declared but never populated by `CreateCache.exe` (see module docs and
    /// [`FamilyIdLists`]).
    pub product_ids: Vec<String>,
    pub free_area_types: Vec<String>,
    pub farm_ids: Vec<String>,
    pub factory_ids: Vec<String>,
    pub item_ids: Vec<String>,
    pub ship_ids: Vec<String>,
    pub public_ids: Vec<String>,
    /// `rarity`: `guid->Rarity` lines built by `cleanLanguage`.
    pub rarity: Vec<String>,
    /// Internal key -> line index for `text_cache`, maintained by the cache
    /// methods. Rebuild with [`EditorCache::rebuild_indexes`] if the public
    /// lists are edited directly.
    #[serde(skip)]
    #[doc(hidden)]
    pub text_cache_index: HashMap<String, usize>,
    /// Internal key -> line index for `icon_cache`.
    #[serde(skip)]
    #[doc(hidden)]
    pub icon_cache_index: HashMap<String, usize>,
    /// Internal key -> line index for `regions_cache`.
    #[serde(skip)]
    #[doc(hidden)]
    pub regions_cache_index: HashMap<String, usize>,
    /// Internal key -> line index for `rarity`.
    #[serde(skip)]
    #[doc(hidden)]
    pub rarity_index: HashMap<String, usize>,
}

/// Report returned by [`EditorCache::init_templates`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TemplateLoadReport {
    pub unsupported: usize,
    pub product: usize,
    pub farm: usize,
    pub factory: usize,
    pub item: usize,
    pub vehicle: usize,
    pub public: usize,
    pub skin: usize,
}

/// Context for [`EditorCache::integrate`].
#[derive(Debug, Clone, Copy)]
pub struct IntegrateContext<'a> {
    /// Port of the `isModTool` parameter: emit ModTool-authored ModOp files.
    pub is_mod_tool: bool,
    /// Port of `this_author` (from `modinfo.Json` / previous value).
    pub author: &'a str,
    /// ModTool root, used for the absolute icon paths stored in `icons.cache`.
    pub app_root: &'a Path,
}

/// Counters returned by [`EditorCache::integrate`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct IntegrateReport {
    pub assets_seen: usize,
    pub assets_integrated: usize,
    pub assets_without_guid: usize,
    pub assets_without_template: usize,
    pub icon_entries: usize,
    pub text_entries: usize,
    pub region_entries: usize,
    pub input_updates: usize,
    pub output_updates: usize,
    pub generated_files: usize,
    pub skipped_unsafe_filenames: usize,
}

impl IntegrateReport {
    fn accumulate(&mut self, other: &IntegrateReport) {
        self.assets_seen += other.assets_seen;
        self.assets_integrated += other.assets_integrated;
        self.assets_without_guid += other.assets_without_guid;
        self.assets_without_template += other.assets_without_template;
        self.icon_entries += other.icon_entries;
        self.text_entries += other.text_entries;
        self.region_entries += other.region_entries;
        self.input_updates += other.input_updates;
        self.output_updates += other.output_updates;
        self.generated_files += other.generated_files;
        self.skipped_unsafe_filenames += other.skipped_unsafe_filenames;
    }
}

/// Report returned by [`EditorCache::add_internal_mods`].
#[derive(Debug, Clone, Default, Serialize)]
pub struct InternalModsReport {
    pub directory: PathBuf,
    pub files_seen: usize,
    pub files_loaded: usize,
    pub files_failed: usize,
    pub integrated: IntegrateReport,
}

/// Report returned by [`EditorCache::add_external_mods`].
#[derive(Debug, Clone, Default, Serialize)]
pub struct ExternalModsReport {
    pub folder: PathBuf,
    pub mods_scanned: usize,
    pub mods_integrated: usize,
    pub integrated: IntegrateReport,
}

/// Report returned by [`EditorCache::clean_language`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CleanReport {
    pub rarity_entries: usize,
    pub model_entries: usize,
    pub models_cfg_entries: usize,
    /// Number of entries of the C# `List<string>` whitelist (duplicates kept).
    pub whitelist_entries: usize,
    /// Number of distinct whitelist values (Rust extension for diagnostics).
    pub whitelist_unique: usize,
    pub kept_texts: usize,
    pub dropped_texts: usize,
}

impl EditorCache {
    /// Create an empty cache for `language` (`g_lang`).
    pub fn new(language: impl Into<String>) -> Self {
        Self {
            language: language.into(),
            ..Self::default()
        }
    }

    /// Port of `translate(guid)` (lines 107-114): globalLang lookup, `""` when
    /// unknown.
    pub fn translate(&self, guid: &str) -> &str {
        self.global_lang.get(guid).map(String::as_str).unwrap_or("")
    }

    /// Rebuild the internal key -> line indexes after direct edits of the
    /// public cache lists.
    pub fn rebuild_indexes(&mut self) {
        self.text_cache_index = build_line_index(&self.text_cache);
        self.icon_cache_index = build_line_index(&self.icon_cache);
        self.regions_cache_index = build_line_index(&self.regions_cache);
        self.rarity_index = build_line_index(&self.rarity);
    }

    /// Insert or replace a `key->value` line in `text_cache` (mod texts use
    /// last-write-wins so a later mod overrides an earlier one).
    fn upsert_text(&mut self, key: &str, value: &str) {
        upsert_line(
            &mut self.text_cache,
            &mut self.text_cache_index,
            key,
            format!("{key}->{value}"),
        );
    }

    /// Add a `key->value` text line only when the key is still unknown (skin
    /// names/descriptions and game texts never override mod texts or each
    /// other).
    fn push_text_fallback(&mut self, key: &str, value: &str) {
        if !self.text_cache_index.contains_key(key) {
            self.text_cache_index
                .insert(key.to_owned(), self.text_cache.len());
            self.text_cache.push(format!("{key}->{value}"));
        }
    }

    fn upsert_icon(&mut self, key: &str, icon_path: &str) {
        upsert_line(
            &mut self.icon_cache,
            &mut self.icon_cache_index,
            key,
            format!("{key}->{icon_path}"),
        );
    }

    fn upsert_region(&mut self, guid: &str, regions: &str) {
        upsert_line(
            &mut self.regions_cache,
            &mut self.regions_cache_index,
            guid,
            format!("{guid}->{regions}"),
        );
    }

    fn upsert_rarity(&mut self, guid: &str, rarity: &str) {
        upsert_line(
            &mut self.rarity,
            &mut self.rarity_index,
            guid,
            format!("{guid}->{rarity}"),
        );
    }

    fn is_unsupported(&self, guid: &str) -> bool {
        self.unsupported.iter().any(|entry| entry == guid)
    }

    /// Port of `initTemplates()` (lines 180-213): load `unsupported.guid` and
    /// `templateGroups.xml` from `res_dir`.
    pub fn init_templates(&mut self, res_dir: &Path) -> Result<TemplateLoadReport, CacheError> {
        let unsupported_path = res_dir.join("unsupported.guid");
        let unsupported_text = read_text_file(&unsupported_path)?;
        self.unsupported = split_text_lines(&unsupported_text)
            .into_iter()
            .map(|line| line.trim().to_owned())
            .filter(|line| !line.is_empty())
            .collect();

        let groups_path = res_dir.join("templateGroups.xml");
        self.templates = TemplateGroups::load(&groups_path)?;
        Ok(TemplateLoadReport {
            unsupported: self.unsupported.len(),
            product: self.templates.product.len(),
            farm: self.templates.farm.len(),
            factory: self.templates.factory.len(),
            item: self.templates.item.len(),
            vehicle: self.templates.vehicle.len(),
            public: self.templates.public.len(),
            skin: self.templates.skin.len(),
        })
    }

    /// Port of `integrateAnnoLang()` (lines 215-237): read
    /// `texts_<lang>.xml`, store every `//Texts/Text` entry in
    /// `textOriginalCache` and in `globalLang`. `<br/>` and `<br>` are removed
    /// from the text value.
    ///
    /// Defect fix: the C# appended duplicate GUIDs as separate lines while
    /// `globalLang` kept the last value. The port keeps one line per GUID
    /// (last value wins, first position preserved) and returns the number of
    /// unique entries stored by this call.
    pub fn integrate_anno_lang(
        &mut self,
        texts_path: &Path,
        log: &mut BuildLog,
    ) -> Result<usize, CacheError> {
        let document = read_document(texts_path)?;
        let collection = collect_text_entries(&document, TextEntryKind::Game);
        let total = collection.total;
        let mut local_index: HashMap<String, usize> = build_line_index(&self.text_original_cache);
        let mut unique: HashSet<String> = HashSet::new();
        for (index, (guid, text)) in collection.entries.into_iter().enumerate() {
            if index % 100 == 0 {
                log.status("", "Reading text objects...", index, total);
            }
            let guid = guid.trim().to_owned();
            if guid.is_empty() {
                continue;
            }
            upsert_line(
                &mut self.text_original_cache,
                &mut local_index,
                &guid,
                format!("{guid}->{text}"),
            );
            self.global_lang.insert(guid.clone(), text);
            unique.insert(guid);
        }
        if let Some(failure) = collection.failure {
            return Err(CacheError::Config(format!(
                "integrateAnnoLang: {} entry {} is missing a <GUID> or <Text> child",
                texts_path.display(),
                failure
            )));
        }
        log.status("", "Reading text objects...", total, total);
        Ok(unique.len())
    }

    /// Port of `integrateLanguage(lang)` (lines 705-724): read a mod's
    /// `texts_<lang>.xml` (`//ModOp/Text`), add entries to `textCache` and
    /// update `globalLang`. The C# catches failures and stops at the broken
    /// entry; this port records a warning and keeps the entries read so far.
    ///
    /// Defect fix: duplicate text GUIDs now replace the earlier line in place
    /// (last-write-wins, matching `globalLang`) instead of accumulating
    /// duplicate keys. Game texts added later by `cleanLanguage` never
    /// override mod/skin entries.
    pub fn integrate_language(&mut self, texts_path: &Path, log: &mut BuildLog) -> usize {
        let document = match read_document(texts_path) {
            Ok(document) => document,
            Err(error) => {
                log.warning(
                    "mod_texts_unreadable",
                    format!("integrateLanguage: {error}"),
                    Some(texts_path),
                );
                return 0;
            }
        };
        let collection = collect_text_entries(&document, TextEntryKind::ModOps);
        self.apply_text_entries(texts_path, collection, log)
    }

    fn apply_text_entries(
        &mut self,
        texts_path: &Path,
        collection: TextEntryCollection,
        log: &mut BuildLog,
    ) -> usize {
        let mut count = 0usize;
        for (guid, text) in collection.entries {
            let guid = guid.trim().to_owned();
            if guid.is_empty() {
                continue;
            }
            self.upsert_text(&guid, &text);
            self.global_lang.insert(guid, text);
            count += 1;
        }
        if let Some(failure) = collection.failure {
            log.warning(
                "mod_texts_incomplete",
                format!(
                    "integrateLanguage: {} entry {} is missing a <GUID> or <Text> child",
                    texts_path.display(),
                    failure
                ),
                Some(texts_path),
            );
        }
        count
    }

    /// Port of `integrate(doc, isModTool)` (lines 769-1045).
    ///
    /// Reads cache fields from every `/ModOps/ModOp/Asset` in document order.
    /// With `isModTool` the asset's ModOp is re-saved to the output list with a
    /// `ModTool/ModToolAuthor` element (and a comment `Author:`/`Autor:`
    /// override) for the `_tAll` and `*MODs` folders; the caller decides
    /// whether those files are written by calling [`CacheBuild::write`].
    ///
    /// Defect fixes over the C# are documented on the module: trimmed/validated
    /// identifiers, GUIDs cached only for integrated assets, empty field
    /// values skipped, exact-token production links with all inputs/outputs,
    /// unsupported building *and* product filtering, stale-entry replacement
    /// on re-integration, and generated ModOps that keep the source child
    /// order.
    pub fn integrate(
        &mut self,
        document: &Document,
        context: &IntegrateContext<'_>,
        log: &mut BuildLog,
    ) -> IntegrateReport {
        let mut report = IntegrateReport::default();
        let Some(root) = document.root_element() else {
            return report;
        };
        if document.name(root) != Some("ModOps") {
            // The C# SelectNodes("/ModOps/ModOp/Asset") simply yields nothing.
            log.warning(
                "integrate_unexpected_root",
                format!(
                    "integrate: expected <ModOps> root, found <{}>",
                    document.name(root).unwrap_or("?")
                ),
                None,
            );
            return report;
        }
        let assets: Vec<NodeId> = document
            .children_named(root, "ModOp")
            .flat_map(|modop| document.children_named(modop, "Asset"))
            .collect();
        let app_root = absolute_windows_path(context.app_root);
        let noicon = format!("{app_root}\\res\\noicon.png");
        let icon_list = format!("{app_root}\\res\\icon_list.png");
        let icon_pool = format!("{app_root}\\res\\icon_pool.png");
        let modgraphics = format!("{app_root}\\modgraphics");

        for asset in assets {
            report.assets_seen += 1;
            // xmlNode2.SelectSingleNode("Values/Standard/GUID")
            let Some(guid_node) = document.find_path(asset, &["Values", "Standard", "GUID"]) else {
                report.assets_without_guid += 1;
                log.warning(
                    "asset_without_guid",
                    "integrate: asset without Values/Standard/GUID skipped",
                    None,
                );
                continue;
            };
            let guid = text_trimmed(document, guid_node);
            if guid.is_empty() {
                report.assets_without_guid += 1;
                log.warning(
                    "asset_without_guid",
                    "integrate: asset with an empty Values/Standard/GUID skipped",
                    None,
                );
                continue;
            }
            // xmlNode2 = item (the asset node); then SelectSingleNode("Template").
            let Some(template_node) = document.child(asset, "Template") else {
                report.assets_without_template += 1;
                continue;
            };
            let template = text_trimmed(document, template_node);
            if template.is_empty() {
                report.assets_without_template += 1;
                continue;
            }
            // Defect fix: the C# added the GUID before checking the Template,
            // so template-less, non-integrated assets polluted guids.cache.
            if !self.guids_cache.contains(&guid) {
                self.guids_cache.push(guid.clone());
            }
            report.assets_integrated += 1;

            // Icon cache: noicon.png, icon_list.png or icon_pool.png, unless
            // Values/Standard/IconFilename exists (then modgraphics/<path>).
            let icon_path = if template == "ItemEffectTargetPool" {
                icon_list.clone()
            } else if template == "AssetPool" {
                icon_pool.clone()
            } else if let Some(icon_node) =
                document.find_path(asset, &["Values", "Standard", "IconFilename"])
            {
                let icon_name = text_trimmed(document, icon_node);
                if icon_name.is_empty() {
                    // An empty IconFilename used to produce the bare
                    // modgraphics directory path.
                    noicon.clone()
                } else {
                    format!("{modgraphics}\\{}", icon_name.replace('/', "\\"))
                }
            } else {
                noicon.clone()
            };
            self.upsert_icon(&guid, &icon_path);
            report.icon_entries += 1;
            if let Some(chain_node) =
                document.find_path(asset, &["ModTool", "ModToolProductionChain"])
            {
                let chain = text_trimmed(document, chain_node);
                if !chain.is_empty() {
                    self.upsert_icon(&chain, &icon_path);
                    report.icon_entries += 1;
                }
            }

            // Skin texts: fallback entries; mod texts (added earlier) win and
            // empty names/descriptions are skipped.
            if let Some(skin_name) = document.find_path(asset, &["Values", "Skin", "SkinName"]) {
                let key = text_trimmed(document, skin_name);
                if !key.is_empty() {
                    let translated = self.translate(&key).to_owned();
                    self.push_text_fallback(&guid, &translated);
                    report.text_entries += 1;
                }
            }
            if let Some(skin_desc) =
                document.find_path(asset, &["Values", "Skin", "SkinDescription"])
            {
                let key = text_trimmed(document, skin_desc);
                if !key.is_empty() {
                    let translated = self.translate(&key).to_owned();
                    self.push_text_fallback(&key, &translated);
                    report.text_entries += 1;
                }
            }

            // Region caches: clear stale entries for a re-integrated GUID, skip
            // empty values, and let the last non-empty source win (Building,
            // then Product).
            remove_line_key(
                &mut self.regions_cache,
                &mut self.regions_cache_index,
                &guid,
            );
            if let Some(regions) =
                document.find_path(asset, &["Values", "Building", "AssociatedRegions"])
            {
                let value = text_trimmed(document, regions);
                if !value.is_empty() {
                    self.upsert_region(&guid, &value);
                    report.region_entries += 1;
                }
            }
            if let Some(region) =
                document.find_path(asset, &["Values", "Product", "AssociatedRegion"])
            {
                let value = text_trimmed(document, region);
                if !value.is_empty() {
                    self.upsert_region(&guid, &value);
                    report.region_entries += 1;
                }
            }

            // Production links. Defect fixes over the C#:
            // * every FactoryInputs/Item and FactoryOutputs/Item is used (the
            //   C# read at most two inputs and only the first output);
            // * unsupported building *and* product GUIDs are filtered
            //   consistently (AutoIt re-checks both at load time);
            // * re-integrating a GUID replaces its old links instead of
            //   accumulating stale producers/inputs.
            let building_unsupported = self.is_unsupported(&guid);
            self.out_cache_dict.remove_value_token(&guid);
            self.in_cache_dict.remove(&guid);
            if !building_unsupported {
                for product in
                    collect_product_refs(document, asset, "FactoryOutputs", &self.unsupported)
                {
                    self.out_cache_dict.add_piece(&product, &guid);
                    report.output_updates += 1;
                }
                let inputs =
                    collect_product_refs(document, asset, "FactoryInputs", &self.unsupported);
                if !inputs.is_empty() {
                    report.input_updates += inputs.len();
                    self.in_cache_dict.insert(guid.clone(), inputs.join(";"));
                }
            }

            if context.is_mod_tool {
                self.emit_modtool_file(document, asset, context, log, &mut report);
            }
        }
        report
    }

    /// The `if (isModTool)` branch of `integrate` (lines 891-1030): build the
    /// ModTool-authored ModOp file, choose its `*MODs` folder and record it in
    /// the build log.
    fn emit_modtool_file(
        &self,
        document: &Document,
        asset: NodeId,
        context: &IntegrateContext<'_>,
        log: &mut BuildLog,
        report: &mut IntegrateReport,
    ) {
        let Some(guid_node) = document.find_path(asset, &["Values", "Standard", "GUID"]) else {
            return;
        };
        let guid = text_trimmed(document, guid_node);
        let guid = guid.as_str();
        if guid.is_empty() {
            return;
        }
        let Some(template_node) = document.child(asset, "Template") else {
            return;
        };
        let template = text_trimmed(document, template_node);
        let template = template.as_str();
        if template.is_empty() {
            return;
        }
        let Some(modop) = document.parent(asset) else {
            log.warning(
                "mod_asset_without_modop",
                format!("integrate: asset {guid} has no ModOp parent; not emitted"),
                None,
            );
            return;
        };
        // The parent ModOp is deep-copied into a new <ModOps> document in its
        // original child order (the C# removed and re-appended the asset, which
        // moved it after any siblings/comments) and the author is added.
        let mut out = match Document::parse("<ModOps></ModOps>") {
            Ok(document) => document,
            Err(error) => {
                log.warning(
                    "mod_output_document",
                    format!("integrate: cannot create ModOps document: {error}"),
                    None,
                );
                return;
            }
        };
        let Some(out_root) = out.root_element() else {
            return;
        };
        let new_modop = match out.new_element("ModOp") {
            Ok(node) => node,
            Err(error) => {
                log.warning(
                    "mod_output_document",
                    format!("integrate: cannot create ModOp element: {error}"),
                    None,
                );
                return;
            }
        };
        if let Err(error) = out.append_child(out_root, new_modop) {
            log.warning(
                "mod_output_document",
                format!("integrate: cannot append ModOp element: {error}"),
                None,
            );
            return;
        }
        for attribute in document.attrs(modop) {
            let _ = out.set_attr(new_modop, attribute.name(), &attribute.value());
        }
        for child in document.children(modop) {
            if let Err(error) = copy_subtree(document, child, &mut out, new_modop) {
                log.warning(
                    "mod_output_copy",
                    format!("integrate: cannot copy ModOp child: {error}"),
                    None,
                );
            }
        }

        // Author: default this_author, overridden by the first
        // <!-- Author: ... --> / <!-- Autor: ... --> comment in the document.
        let mut author = context.author.to_owned();
        let comments: Vec<NodeId> = out
            .descendants(out.root())
            .filter(|&node| out.node_kind(node) == Some(NodeKind::Comment))
            .collect();
        for comment_node in comments {
            let Some(value) = out.comment(comment_node) else {
                continue;
            };
            let trimmed = value.trim();
            if trimmed.starts_with("Author:") || trimmed.starts_with("Autor:") {
                // Fix: everything after the first colon belongs to the author
                // (the C# split on ':' and kept only the second field).
                author = value
                    .split_once(':')
                    .map(|(_, rest)| rest.trim().to_owned())
                    .unwrap_or_default();
                break;
            }
        }

        // Add or complete //ModTool/ModToolAuthor.
        let modtool = first_element_named(&out, "ModTool");
        let add_author = |doc: &mut Document, parent: NodeId, text: &str| -> Result<(), XmlError> {
            let child = doc.new_element("ModToolAuthor")?;
            if !text.is_empty() {
                doc.set_text_content(child, text)?;
            }
            doc.append_child(parent, child)?;
            Ok(())
        };
        match modtool {
            None => {
                if let Some(asset_node) = first_element_named(&out, "Asset") {
                    match out.new_element("ModTool") {
                        Ok(modtool_node) => {
                            if let Err(error) = out.append_child(asset_node, modtool_node) {
                                log.warning(
                                    "mod_output_author",
                                    format!("integrate: cannot append ModTool: {error}"),
                                    None,
                                );
                            } else if let Err(error) = add_author(&mut out, modtool_node, &author) {
                                log.warning(
                                    "mod_output_author",
                                    format!("integrate: cannot append ModToolAuthor: {error}"),
                                    None,
                                );
                            }
                        }
                        Err(error) => log.warning(
                            "mod_output_author",
                            format!("integrate: cannot create ModTool: {error}"),
                            None,
                        ),
                    }
                }
            }
            Some(modtool_node) => {
                let existing =
                    all_elements_named(&out, "ModToolAuthor")
                        .into_iter()
                        .find(|&node| {
                            out.parent(node).map(|parent| out.name(parent)) == Some(Some("ModTool"))
                        });
                match existing {
                    Some(node) => {
                        if out.text_content(node).as_deref() == Some("unknown")
                            && let Err(error) = out.set_text_content(node, &author)
                        {
                            log.warning(
                                "mod_output_author",
                                format!("integrate: cannot replace ModToolAuthor: {error}"),
                                None,
                            );
                        }
                    }
                    None => {
                        if let Err(error) = add_author(&mut out, modtool_node, &author) {
                            log.warning(
                                "mod_output_author",
                                format!("integrate: cannot append ModToolAuthor: {error}"),
                                None,
                            );
                        }
                    }
                }
            }
        }

        // File name: "<guid> [<translated guid or guid>_MOD].xml" with invalid
        // file name characters removed.
        let display = self
            .global_lang
            .get(guid)
            .cloned()
            .unwrap_or_else(|| guid.to_owned());
        let raw_name = format!("{guid} [{display}_MOD].xml");
        let filename = remove_invalid_chars(&raw_name);
        let safe = SafeRelativePath::parse(&filename)
            .ok()
            .filter(|path| path.components().len() == 1);
        if safe.is_none() {
            report.skipped_unsafe_filenames += 1;
            log.warning(
                "unsafe_mod_filename",
                format!("integrate: unsafe generated file name {filename:?} skipped"),
                None,
            );
            return;
        }
        let mod_folder = self
            .templates
            .family_of(template)
            .and_then(|family| family.mod_folder())
            .map(str::to_owned);
        let xml = document_to_string(&out);
        log.generated_mod_files.push(GeneratedModFile {
            filename,
            mod_folder,
            guid: guid.to_owned(),
            template: template.to_owned(),
            author,
            xml,
        });
        report.generated_files += 1;
    }

    /// Port of `addInternalMods()` (lines 586-599): read every `*.xml` in
    /// `EditorFiles/_tAll` and integrate it with `isModTool = false`.
    ///
    /// The C# aborts the whole loop on the first malformed file (the caller
    /// catches it); the port records a warning and continues.
    pub fn add_internal_mods(
        &mut self,
        editor_files_dir: &Path,
        app_root: &Path,
        log: &mut BuildLog,
    ) -> Result<InternalModsReport, CacheError> {
        let t_all = editor_files_dir.join("_tAll");
        let files = list_xml_files(&t_all)?;
        let context = IntegrateContext {
            is_mod_tool: false,
            author: "",
            app_root,
        };
        let mut report = InternalModsReport {
            directory: t_all,
            files_seen: files.len(),
            ..InternalModsReport::default()
        };
        for file in files {
            match read_document(&file) {
                Ok(document) => {
                    report.files_loaded += 1;
                    let integrated = self.integrate(&document, &context, log);
                    report.integrated.accumulate(&integrated);
                }
                Err(error) => {
                    report.files_failed += 1;
                    log.warning(
                        "internal_file_unreadable",
                        format!("addInternalMods: {error}"),
                        Some(&file),
                    );
                }
            }
        }
        Ok(report)
    }

    /// Port of `addExternalMods(folder, info)` (lines 601-666): scan the direct
    /// subdirectories of `folder` as mods (names starting with `.` or `-` are
    /// ignored), integrate their `assets.xml`/`texts_<lang>.xml`, record the
    /// `data` subfolders to copy to `modgraphics`, and collect ModTool mod
    /// files for mods carrying `modtool.tag`.
    ///
    /// The original copies the `data` subfolders immediately; the port records
    /// [`GraphicsCopy`] entries that [`CacheBuild::write`] performs.
    pub fn add_external_mods(
        &mut self,
        folder: &Path,
        info: &str,
        app_root: &Path,
        progress_total: usize,
        log: &mut BuildLog,
    ) -> ExternalModsReport {
        let mut report = ExternalModsReport {
            folder: folder.to_path_buf(),
            ..ExternalModsReport::default()
        };
        let entries = match fs::read_dir(folder) {
            Ok(entries) => entries,
            Err(error) => {
                log.push(
                    DiagnosticLevel::Warning,
                    "mods_folder_missing",
                    format!(
                        "addExternalMods: cannot scan {}{}: {error}",
                        info,
                        folder.display()
                    ),
                    Some(folder),
                );
                return report;
            }
        };
        let mut directories: Vec<(String, PathBuf)> = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || name.starts_with('-') {
                continue;
            }
            directories.push((name, path));
        }
        directories.sort_by(|left, right| {
            left.0
                .to_lowercase()
                .cmp(&right.0.to_lowercase())
                .then_with(|| left.0.cmp(&right.0))
        });
        report.mods_scanned = directories.len();

        for (name, mod_dir) in directories {
            log.status(info, &name, report.mods_integrated, progress_total);
            let author = read_mod_author(&mod_dir);
            let assets_rel = ["data", "config", "export", "main", "asset", "assets.xml"];
            let Some(assets_path) = resolve_case_insensitive(&mod_dir, &assets_rel) else {
                log.info(
                    "mod_without_assets",
                    format!("addExternalMods: {info}{name} has no assets.xml; skipped"),
                    Some(&mod_dir),
                );
                continue;
            };
            let assets_document = match read_document(&assets_path) {
                Ok(document) => document,
                Err(error) => {
                    log.info(
                        "mod_assets_unreadable",
                        format!(
                            "addExternalMods: {info}{name} assets.xml unreadable; skipped: {error}"
                        ),
                        Some(&assets_path),
                    );
                    continue;
                }
            };

            let text_name = format!("texts_{}.xml", self.language);
            let text_rel = ["data", "config", "gui", text_name.as_str()];
            let mut has_language = false;
            let mut language_entries = 0usize;
            if let Some(text_path) = resolve_case_insensitive(&mod_dir, &text_rel) {
                match read_document(&text_path) {
                    Ok(text_document) => {
                        let collection =
                            collect_text_entries(&text_document, TextEntryKind::ModOps);
                        language_entries = self.apply_text_entries(&text_path, collection, log);
                        has_language = true;
                    }
                    Err(error) => {
                        log.warning(
                            "mod_texts_unreadable",
                            format!("addExternalMods: {info}{name} language file ignored: {error}"),
                            Some(&text_path),
                        );
                    }
                }
            }

            let is_modtool = resolve_case_insensitive(&mod_dir, &["modtool.tag"]).is_some();
            let modtool_desc = resolve_case_insensitive(&mod_dir, &["modtool.desc"])
                .and_then(|path| read_text_file(&path).ok())
                .map(|text| text.trim().to_owned())
                .filter(|text| !text.is_empty());

            let generated_before = log.generated_mod_files.len();
            let context = IntegrateContext {
                is_mod_tool: is_modtool,
                author: &author,
                app_root,
            };
            let integrated = self.integrate(&assets_document, &context, log);
            let generated_files = log.generated_mod_files.len() - generated_before;
            report.integrated.accumulate(&integrated);
            report.mods_integrated += 1;

            // Copy every directory of <mod>/data except "config" to
            // <modgraphics>/data/<name> (CopyAll semantics in write()).
            let mut graphics_dirs: Vec<String> = Vec::new();
            if let Some(data_dir) = resolve_case_insensitive(&mod_dir, &["data"])
                && let Ok(entries) = fs::read_dir(&data_dir)
            {
                let mut names: Vec<(String, PathBuf)> = entries
                    .flatten()
                    .filter_map(|entry| {
                        let path = entry.path();
                        path.is_dir()
                            .then(|| (entry.file_name().to_string_lossy().into_owned(), path))
                    })
                    .filter(|(dir_name, _)| dir_name != "config")
                    .collect();
                names.sort_by(|left, right| left.0.cmp(&right.0));
                for (dir_name, source) in names {
                    match SafeRelativePath::parse(&dir_name) {
                        Ok(safe) if safe.components().len() == 1 => {
                            graphics_dirs.push(dir_name.clone());
                            log.graphics_copies.push(GraphicsCopy {
                                mod_name: name.clone(),
                                source,
                                data_subdir: dir_name,
                                info: info.to_owned(),
                            });
                        }
                        _ => log.warning(
                            "unsafe_mod_graphics_dir",
                            format!(
                                "addExternalMods: {info}{name} data folder {dir_name:?} is not a safe directory name; not copied"
                            ),
                            Some(&mod_dir),
                        ),
                    }
                }
            }

            log.mods.push(ModScan {
                name: name.clone(),
                folder: mod_dir,
                info: info.to_owned(),
                author,
                is_modtool,
                has_language,
                assets: integrated.assets_seen,
                language_entries,
                generated_files,
                graphics_dirs,
                modtool_desc,
            });
        }
        report
    }

    /// Port of `cleanLanguage()` (lines 475-584), operating on the merged
    /// collection document (the C# re-reads `collection.xml` from disk).
    ///
    /// Builds `rarity`, `modelsCache`, `modelsCFGCache`, filters
    /// `textOriginalCache` against the whitelist and appends the surviving
    /// game texts to `textCache`. `include_texts` are the lines of
    /// `include_texts.txt`; missing files are diagnosed and treated as empty.
    ///
    /// Defect fixes: key matching uses `"->"`; textCache keeps one line per
    /// GUID with mod/skin entries taking precedence; malformed text entries
    /// and empty rarity/model values are dropped; the latest definition of an
    /// asset GUID replaces earlier rarity/model entries in the collection.
    pub fn clean_language(
        &mut self,
        collection: &Document,
        include_texts: &[String],
        log: &mut BuildLog,
    ) -> CleanReport {
        let mut report = CleanReport::default();

        // Rarity + variation model caches, resolved per asset GUID in
        // collection order. Defect fixes over the C#:
        // * empty Rarity/Filename values are skipped;
        // * when a later ModOp redefines the same asset GUID, the later
        //   definition replaces the earlier rarity and model list instead of
        //   leaving stale entries;
        // * rarity keeps one line per GUID.
        let mut rarity_models: Vec<(String, Option<String>, Vec<String>)> = Vec::new();
        let mut rarity_models_index: HashMap<String, usize> = HashMap::new();
        for asset in all_elements_named(collection, "Asset") {
            let rarity = asset_rarity(collection, asset);
            let filenames = asset_model_filenames(collection, asset);
            if rarity.is_none() && filenames.is_empty() {
                continue;
            }
            let Some(guid_node) = collection.find_path(asset, &["Values", "Standard", "GUID"])
            else {
                log.warning(
                    "rarity_model_without_guid",
                    "cleanLanguage: asset with Item/Rarity or variation Filename has no Values/Standard/GUID; skipped",
                    None,
                );
                continue;
            };
            let guid = text_trimmed(collection, guid_node);
            if guid.is_empty() {
                continue;
            }
            if let Some(&position) = rarity_models_index.get(&guid) {
                rarity_models[position].1 = rarity;
                rarity_models[position].2 = filenames;
            } else {
                rarity_models_index.insert(guid.clone(), rarity_models.len());
                rarity_models.push((guid, rarity, filenames));
            }
        }
        for (guid, rarity, _) in &rarity_models {
            if let Some(rarity) = rarity {
                self.upsert_rarity(guid, rarity);
            }
        }
        report.rarity_entries = self.rarity.len();
        for (guid, _, filenames) in &rarity_models {
            let display = self
                .global_lang
                .get(guid)
                .cloned()
                .unwrap_or_else(|| guid.clone());
            for filename in filenames {
                self.models_cache.push(format!("{guid}->{display}"));
                self.models_cfg_cache.push(format!("{guid}->{filename}"));
                report.model_entries += 1;
                report.models_cfg_entries += 1;
            }
        }
        report.rarity_entries = self.rarity.len();

        // Whitelist: hard-coded IDs, all collection GUIDs, InfoDescription,
        // SkinAssetGuid, SkinName, SkinDescription, ProductCategory and
        // include_texts.txt.
        let mut whitelist: Vec<String> = CLEAN_LANGUAGE_HARDCODED_IDS
            .iter()
            .map(|entry| (*entry).to_owned())
            .collect();
        for node in nodes_at_path(collection, &["Asset", "Values", "Standard", "GUID"]) {
            whitelist.push(text_trimmed(collection, node));
        }
        for node in nodes_at_path(
            collection,
            &["Asset", "Values", "Standard", "InfoDescription"],
        ) {
            whitelist.push(text_trimmed(collection, node));
        }
        for node in nodes_at_path(
            collection,
            &[
                "Asset",
                "Values",
                "Object",
                "Skins",
                "SkinList",
                "Item",
                "SkinAssetGuid",
            ],
        ) {
            whitelist.push(text_trimmed(collection, node));
        }
        for node in nodes_at_path(collection, &["Asset", "Values", "Skin", "SkinName"]) {
            whitelist.push(text_trimmed(collection, node));
        }
        for node in nodes_at_path(collection, &["Asset", "Values", "Skin", "SkinDescription"]) {
            whitelist.push(text_trimmed(collection, node));
        }
        for node in nodes_at_path(collection, &["Product", "ProductCategory"]) {
            whitelist.push(text_trimmed(collection, node));
        }
        whitelist.extend(include_texts.iter().cloned());
        report.whitelist_entries = whitelist.len();
        let whitelist_set: HashSet<&str> = whitelist.iter().map(String::as_str).collect();
        report.whitelist_unique = whitelist_set.len();

        // Filter textOriginalCache; keep the original order. Defect fixes:
        // * the key is the part before "->" (the C# split on '-' which only
        //   works for numeric GUIDs);
        // * entries without "->" are reported and dropped;
        // * original texts never override mod/skin entries, so textCache keeps
        //   exactly one line per GUID.
        let original = std::mem::take(&mut self.text_original_cache);
        let mut kept = Vec::new();
        for entry in original {
            let Some((key, _)) = entry.split_once("->") else {
                log.warning(
                    "malformed_text_entry",
                    format!("cleanLanguage: text cache entry without '->' dropped: {entry:?}"),
                    None,
                );
                report.dropped_texts += 1;
                continue;
            };
            if whitelist_set.contains(key) {
                kept.push(entry.clone());
                if !self.text_cache_index.contains_key(key) {
                    self.text_cache_index
                        .insert(key.to_owned(), self.text_cache.len());
                    self.text_cache.push(entry);
                }
                report.kept_texts += 1;
            } else {
                report.dropped_texts += 1;
            }
        }
        self.text_original_cache = kept;
        report
    }

    /// First half of `saveCache()` (lines 116-149): rebuild `inCache` and
    /// `outCache` from `inCacheDict`/`outCacheDict`.
    ///
    /// Format (clean, consistent):
    /// `<building text> braucht <input1 text>; <input2 text>` and
    /// `<product text> wird produziert von <producer1 text>; <producer2 text>`.
    /// All inputs/producers are listed (the C# only translated the first two
    /// list items) and the trailing `"; "` emitted for single-item entries by
    /// the C# is gone. Untranslated GUIDs fall back to the GUID itself instead
    /// of producing an empty name. Calling this method again rebuilds the
    /// lists instead of appending duplicate lines.
    pub fn prepare_save_lines(&mut self) {
        self.in_cache.clear();
        self.out_cache.clear();
        for (key, value) in self.in_cache_dict.entries().to_vec() {
            let mapping = format!("{key}->{value}");
            let names = self.translated_list(&value);
            let key_text = self.display_id(&key);
            self.in_cache.push(mapping);
            let mut line = format!("{key_text} braucht");
            if !names.is_empty() {
                line.push(' ');
                line.push_str(&names);
            }
            self.in_cache.push(line);
        }
        for (key, value) in self.out_cache_dict.entries().to_vec() {
            let mapping = format!("{key}->{value}");
            let names = self.translated_list(&value);
            let key_text = self.display_id(&key);
            self.out_cache.push(mapping);
            let mut line = format!("{key_text} wird produziert von");
            if !names.is_empty() {
                line.push(' ');
                line.push_str(&names);
            }
            self.out_cache.push(line);
        }
    }

    /// Display name for a cache GUID: translated text, or the GUID itself when
    /// no translation exists.
    fn display_id(&self, guid: &str) -> String {
        let translated = self.translate(guid);
        if translated.is_empty() {
            guid.to_owned()
        } else {
            translated.to_owned()
        }
    }

    /// Join the translated names of a `;`-separated GUID list. Empty tokens
    /// are ignored; untranslated GUIDs fall back to the GUID.
    fn translated_list(&self, value: &str) -> String {
        value
            .split(';')
            .filter(|token| !token.is_empty())
            .map(|token| self.display_id(token))
            .collect::<Vec<_>>()
            .join("; ")
    }

    /// Port of `saveCache(append)` (lines 116-178): prepare the human-readable
    /// lines and write the eleven `.cache` files into `out_dir`.
    pub fn save_cache(
        &mut self,
        out_dir: &Path,
        append: bool,
    ) -> Result<CacheWriteReport, CacheError> {
        self.prepare_save_lines();
        self.write_cache_files(out_dir, append)
    }

    /// Write the eleven `Temp` cache files from the current list contents
    /// (`File.WriteAllLines` for `append = false`, `File.AppendAllLines` for
    /// `append = true`). UTF-8 without BOM, CRLF, trailing newline. File names
    /// come from [`editor_cache_file_names`]: the text cache uses the
    /// `$G_LANG_NAMES` casing of `self.language` (`texts_German.cache` for a
    /// German build), matching the observed original output.
    ///
    /// `append = true` is the legacy `-m:<dir>` mode. Lists are duplicate-free
    /// within a build, but the append itself does not merge old file content;
    /// use a full build for a clean cache directory.
    pub fn write_cache_files(
        &self,
        out_dir: &Path,
        append: bool,
    ) -> Result<CacheWriteReport, CacheError> {
        let names = editor_cache_file_names(&self.language);
        let lists: [&Vec<String>; 11] = [
            &self.text_cache,
            &self.text_original_cache,
            &self.regions_cache,
            &self.skins_cache,
            &self.icon_cache,
            &self.guids_cache,
            &self.in_cache,
            &self.out_cache,
            &self.rarity,
            &self.models_cache,
            &self.models_cfg_cache,
        ];
        fs::create_dir_all(out_dir).map_err(|source| CacheError::io(out_dir, source))?;
        let mut files = Vec::with_capacity(names.len());
        for (name, lines) in names.iter().zip(lists) {
            let path = out_dir.join(name);
            write_line_file(&path, lines, append)?;
            files.push(path);
        }
        Ok(CacheWriteReport {
            directory: out_dir.to_path_buf(),
            files,
            appended: append,
        })
    }
}

/// Report returned by [`EditorCache::write_cache_files`] and
/// [`CacheBuild::write_cache_dir`].
#[derive(Debug, Clone, Serialize)]
pub struct CacheWriteReport {
    pub directory: PathBuf,
    pub files: Vec<PathBuf>,
    pub appended: bool,
}

/// The eleven cache files written by `saveCache`, in the original order.
///
/// The first entry is `texts_<name>.cache` where `<name>` is the
/// `$G_LANG_NAMES` spelling of `language` (for example `"german"` →
/// `"texts_German.cache"`, `"english"` → `"texts_English.cache"`), matching
/// the observed original run (`Temp/texts_German.cache`). Case-insensitive
/// inputs (`"german"`, `"German"`, `"GERMAN"`) all map to the same canonical
/// spelling; unknown names pass through verbatim (see [`cache_language_name`]).
/// The remaining ten names are fixed and independent of the language.
pub fn editor_cache_file_names(language: &str) -> Vec<String> {
    let language = cache_language_name(language);
    vec![
        format!("texts_{language}.cache"),
        "texts_original.cache".to_owned(),
        "regions.cache".to_owned(),
        "skins.cache".to_owned(),
        "icons.cache".to_owned(),
        "guids.cache".to_owned(),
        "inputs.cache".to_owned(),
        "outputs.cache".to_owned(),
        "rarity.cache".to_owned(),
        "models.cache".to_owned(),
        "modelsCFG.cache".to_owned(),
    ]
}

// ---------------------------------------------------------------------------
// Language text collection (integrateAnnoLang / integrateLanguage)
// ---------------------------------------------------------------------------

enum TextEntryKind {
    /// `//Texts/Text` in `texts_<lang>.xml`.
    Game,
    /// `//ModOp/Text` in a mod's `texts_<lang>.xml`.
    ModOps,
}

struct TextEntryCollection {
    entries: Vec<(String, String)>,
    total: usize,
    failure: Option<usize>,
}

fn collect_text_entries(document: &Document, kind: TextEntryKind) -> TextEntryCollection {
    let nodes: Vec<NodeId> = match kind {
        TextEntryKind::Game => {
            let root = document.root();
            let mut texts: Vec<NodeId> = Vec::new();
            if let Some(root_element) = document.root_element()
                && document.name(root_element) == Some("Texts")
            {
                texts.push(root_element);
            }
            texts.extend(document.descendants_named(root, "Texts").filter(|&node| {
                document
                    .root_element()
                    .is_none_or(|root_element| node != root_element)
            }));
            texts
                .into_iter()
                .flat_map(|texts_node| {
                    document
                        .children_named(texts_node, "Text")
                        .collect::<Vec<_>>()
                })
                .collect()
        }
        TextEntryKind::ModOps => all_elements_named(document, "ModOp")
            .into_iter()
            .flat_map(|modop| document.children_named(modop, "Text").collect::<Vec<_>>())
            .collect(),
    };
    let total = nodes.len();
    let mut entries = Vec::with_capacity(total);
    for (index, node) in nodes.into_iter().enumerate() {
        let Some(guid) = document.child(node, "GUID") else {
            return TextEntryCollection {
                entries,
                total,
                failure: Some(index),
            };
        };
        let Some(text_node) = document.child(node, "Text") else {
            return TextEntryCollection {
                entries,
                total,
                failure: Some(index),
            };
        };
        let value = text_of(document, guid);
        let mut text = text_of(document, text_node);
        text = text.replace("<br/>", "").replace("<br>", "");
        entries.push((value, text));
    }
    TextEntryCollection {
        entries,
        total,
        failure: None,
    }
}

// ---------------------------------------------------------------------------
// CreateCollection (collection.xml + build menu)
// ---------------------------------------------------------------------------

/// Result of `CreateCollection(verbose)`.
#[derive(Debug, Clone, Serialize)]
pub struct CollectionFiles {
    /// Serialized `collection.xml`: `<ModOps>` with every imported ModOp.
    pub collection_xml: String,
    /// Serialized `_lGlobalBuildMenu/org/000000 BuildMenus.xml`: only the
    /// ModOps whose first `Asset/Template` inside that ModOp is
    /// `ConstructionCategory`.
    pub menus_xml: String,
    /// Number of `_tAll` entries imported into `collection.xml`.
    pub modop_count: usize,
    /// Number of `ConstructionCategory` ModOps imported into the build menu.
    pub menu_modop_count: usize,
}

/// In-memory equivalent of one `_tAll/*.xml` file.
#[derive(Debug, Clone)]
pub struct EditorFile {
    pub filename: String,
    pub xml: String,
}

/// Port of `CreateCollection(verbose)` (lines 1052-1087).
///
/// Reads every top-level `*.xml` of `EditorFiles/_tAll` (the C# uses
/// `GetFiles("*.xml")`, so the search is not recursive), imports every
/// `ModOp` of each file into `collection.xml` (defect fix: the C# imported only
/// the first ModOp), and imports each `ConstructionCategory` ModOp into the
/// menu document. ModOps generated from ModTool mods are overlaid by file name,
/// mirroring the files `integrate` wrote into `_tAll` before `CreateCollection`
/// ran.
///
/// Files are sorted case-insensitively by name (NTFS enumeration order); the
/// C# uses the raw filesystem order.
pub fn create_collection(
    editor_files_dir: &Path,
    generated_mod_files: &[GeneratedModFile],
    verbose: bool,
    log: &mut BuildLog,
) -> Result<CollectionFiles, CacheError> {
    let t_all = editor_files_dir.join("_tAll");
    let files = list_xml_files(&t_all)?;
    let mut entries: Vec<(String, String)> =
        Vec::with_capacity(files.len() + generated_mod_files.len());
    for file in files {
        let filename = file
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        match read_document(&file) {
            Ok(document) => entries.push((filename, document_to_string(&document))),
            Err(error) => log.warning(
                "collection_file_unreadable",
                format!("CreateCollection: {error}"),
                Some(&file),
            ),
        }
    }
    for generated in generated_mod_files {
        entries.push((generated.filename.clone(), generated.xml.clone()));
    }
    Ok(merge_collection_entries(entries, verbose, log))
}

/// Merge already-loaded `(filename, xml)` entries into the collection and menu
/// documents. Generated mod files override existing `_tAll` files with the same
/// name (case-insensitive), exactly like the C# saving over the file.
fn merge_collection_entries(
    entries: Vec<(String, String)>,
    verbose: bool,
    log: &mut BuildLog,
) -> CollectionFiles {
    let total = entries.len();
    let mut ordered: std::collections::BTreeMap<String, (String, String)> =
        std::collections::BTreeMap::new();
    for (filename, xml) in entries {
        ordered.insert(filename.to_lowercase(), (filename, xml));
    }
    let mut collection = Document::parse("<ModOps></ModOps>").expect("literal ModOps document");
    let mut menus = Document::parse("<ModOps></ModOps>").expect("literal ModOps document");
    let Some(collection_root) = collection.root_element() else {
        return empty_collection();
    };
    let Some(menus_root) = menus.root_element() else {
        return empty_collection();
    };
    let mut modop_count = 0usize;
    let mut menu_modop_count = 0usize;
    for (index, (_key, (filename, xml))) in ordered.into_iter().enumerate() {
        if verbose && index % 100 == 0 {
            log.status("", "Creating collection...", index, total);
        }
        let document = match Document::parse(&xml) {
            Ok(document) => document,
            Err(error) => {
                log.warning(
                    "collection_file_unreadable",
                    format!("CreateCollection: {filename}: {error}"),
                    None,
                );
                continue;
            }
        };
        let modops = all_elements_named(&document, "ModOp");
        if modops.is_empty() {
            log.warning(
                "collection_file_without_modop",
                format!("CreateCollection: {filename} has no ModOp; skipped"),
                None,
            );
            continue;
        }
        // Defect fix: the C# imported only the first //ModOp of a file and
        // classified the whole file by the first //Asset/Template. Every ModOp
        // is merged now and the menu classification is per ModOp.
        for modop in modops {
            if let Err(error) = copy_subtree(&document, modop, &mut collection, collection_root) {
                log.warning(
                    "collection_copy_failed",
                    format!("CreateCollection: cannot import ModOp from {filename}: {error}"),
                    None,
                );
                continue;
            }
            modop_count += 1;
            let is_menu = first_asset_template_in(&document, modop)
                .is_some_and(|template| template == "ConstructionCategory");
            if is_menu {
                match copy_subtree(&document, modop, &mut menus, menus_root) {
                    Ok(()) => menu_modop_count += 1,
                    Err(error) => log.warning(
                        "collection_menu_copy_failed",
                        format!(
                            "CreateCollection: cannot import menu ModOp from {filename}: {error}"
                        ),
                        None,
                    ),
                }
            }
        }
    }
    if verbose {
        log.status("", "Creating collection...", total, total);
    }
    CollectionFiles {
        collection_xml: document_to_string(&collection),
        menus_xml: document_to_string(&menus),
        modop_count,
        menu_modop_count,
    }
}

fn empty_collection() -> CollectionFiles {
    CollectionFiles {
        collection_xml: "<ModOps></ModOps>".to_owned(),
        menus_xml: "<ModOps></ModOps>".to_owned(),
        modop_count: 0,
        menu_modop_count: 0,
    }
}

// ---------------------------------------------------------------------------
// FamilyIdLists: explicit extension for the unused CreateCache ID lists
// ---------------------------------------------------------------------------

/// Extension lists mirroring the bundled `res/cache/*_ids.cache` resources.
///
/// `CreateCache.exe` declares `ProductIDs`, `FarmIDs`, `FactoryIDs`,
/// `ItemIDs`, `ShipIDs`, `PublicIDs` and `FreeAreaTypes` but never fills or
/// writes them (the AutoIt launcher loads the bundled files). This struct is
/// not part of the C# output; it derives the same kind of lists from
/// `collection.xml`: `Values/Standard/ID` values grouped by the template
/// groups of `templateGroups.xml`, plus every `FreeAreaProductivity/FreeAreaType`
/// value. The legacy writer prepends the `-` placeholder line found in every
/// bundled `res/cache` file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FamilyIdLists {
    pub product: Vec<String>,
    pub farm: Vec<String>,
    pub factory: Vec<String>,
    pub item: Vec<String>,
    pub ship: Vec<String>,
    pub public: Vec<String>,
    pub skin: Vec<String>,
    pub free_area_types: Vec<String>,
}

impl FamilyIdLists {
    /// Derive the lists from a merged collection document.
    pub fn derive(collection: &Document, templates: &TemplateGroups) -> Self {
        let mut lists = Self::default();
        for asset in all_elements_named(collection, "Asset") {
            let template = collection
                .child_text(asset, "Template")
                .map(|text| text.into_owned())
                .unwrap_or_default();
            let Some(id_node) = collection.find_path(asset, &["Values", "Standard", "ID"]) else {
                continue;
            };
            let id = text_of(collection, id_node);
            if id.is_empty() {
                continue;
            }
            let target = match templates.family_of(&template) {
                Some(TemplateFamily::Product) => Some(&mut lists.product),
                Some(TemplateFamily::Farm) => Some(&mut lists.farm),
                Some(TemplateFamily::Factory) => Some(&mut lists.factory),
                Some(TemplateFamily::Item) => Some(&mut lists.item),
                Some(TemplateFamily::Vehicle) => Some(&mut lists.ship),
                Some(TemplateFamily::Public) => Some(&mut lists.public),
                Some(TemplateFamily::Skin) => Some(&mut lists.skin),
                _ => None,
            };
            if let Some(list) = target
                && !list.contains(&id)
            {
                list.push(id);
            }
        }
        for node in nodes_at_path(collection, &["FreeAreaProductivity", "FreeAreaType"]) {
            let value = text_of(collection, node);
            if !value.is_empty() && !lists.free_area_types.contains(&value) {
                lists.free_area_types.push(value);
            }
        }
        lists
    }

    /// `(file name, lines)` pairs in the bundled `res/cache` naming convention,
    /// each starting with the `-` placeholder.
    pub fn legacy_file_contents(&self) -> Vec<(&'static str, Vec<String>)> {
        fn with_placeholder(values: &[String]) -> Vec<String> {
            let mut lines = Vec::with_capacity(values.len() + 1);
            lines.push("-".to_owned());
            lines.extend(values.iter().cloned());
            lines
        }
        vec![
            ("product_ids.cache", with_placeholder(&self.product)),
            ("farm_ids.cache", with_placeholder(&self.farm)),
            ("factory_ids.cache", with_placeholder(&self.factory)),
            ("item_ids.cache", with_placeholder(&self.item)),
            ("ship_ids.cache", with_placeholder(&self.ship)),
            ("public_ids.cache", with_placeholder(&self.public)),
            (
                "freeAreaTypes.cache",
                with_placeholder(&self.free_area_types),
            ),
        ]
    }

    /// Write the seven extension cache files to `out_dir` (overwriting).
    pub fn write_legacy_files(&self, out_dir: &Path) -> Result<Vec<PathBuf>, CacheError> {
        fs::create_dir_all(out_dir).map_err(|source| CacheError::io(out_dir, source))?;
        let mut written = Vec::new();
        for (name, lines) in self.legacy_file_contents() {
            let path = out_dir.join(name);
            write_line_file(&path, &lines, false)?;
            written.push(path);
        }
        Ok(written)
    }
}

// ---------------------------------------------------------------------------
// FixFile / findAllNodes / completeAsset / NodeToFile
// ---------------------------------------------------------------------------

/// Counters returned by [`fix_file`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FixReport {
    pub paths_seen: usize,
    pub elements_created: usize,
    pub paths_replaced: usize,
    pub paths_skipped: usize,
}

/// Port of `findAllNodes(node, xmlfullpath)` (lines 327-358).
///
/// Returns the XPath-like paths of every element that directly contains
/// non-whitespace text. Repeated siblings get a 1-based `[n]` suffix (`[1]` is
/// omitted, like the C#). Whitespace-only text nodes are ignored.
///
/// Defect fix: the C# implementation recursed into same-named siblings again
/// for every child, so elements such as a second `FactoryInputs/Item` produced
/// duplicate paths (`Item/Product` plus `Item[2]/Product` twice). Each path is
/// emitted exactly once, in document order; an element with direct text is
/// listed once even when that text is split by comments or child elements.
pub fn find_all_nodes(document: &Document, node: NodeId) -> Vec<String> {
    let mut paths = Vec::new();
    collect_nodes(document, node, "", &mut paths);
    paths
}

fn collect_nodes(document: &Document, node: NodeId, prefix: &str, paths: &mut Vec<String>) {
    let Some(name) = document.name(node) else {
        return;
    };
    let Some(parent) = document.parent(node) else {
        return;
    };
    let base = format!("{prefix}{name}");
    let mut number = 0usize;
    for sibling in document.children(parent) {
        if document.name(sibling) != Some(name) {
            continue;
        }
        number += 1;
        let segment = if number > 1 {
            format!("{base}[{number}]")
        } else {
            base.clone()
        };
        collect_element_paths(document, sibling, &segment, paths);
    }
}

/// Collect the paths inside one element (once). Child elements are numbered
/// among same-named element siblings; non-whitespace direct text marks the
/// element itself.
fn collect_element_paths(
    document: &Document,
    element: NodeId,
    element_path: &str,
    paths: &mut Vec<String>,
) {
    let mut has_direct_text = false;
    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut children: Vec<(NodeId, String, usize)> = Vec::new();
    for child in document.children(element) {
        match document.node_kind(child) {
            Some(NodeKind::Text) => {
                let text = document.text_content(child).unwrap_or_default();
                if !is_xml_whitespace_only(&text) {
                    has_direct_text = true;
                }
            }
            Some(NodeKind::Element) => {
                let Some(name) = document.name(child) else {
                    continue;
                };
                let count = counts.entry(name.to_owned()).or_insert(0);
                *count += 1;
                children.push((child, name.to_owned(), *count));
            }
            _ => {}
        }
    }
    if has_direct_text {
        paths.push(element_path.to_owned());
    }
    for (child, name, index) in children {
        let child_path = if index > 1 {
            format!("{element_path}/{name}[{index}]")
        } else {
            format!("{element_path}/{name}")
        };
        collect_element_paths(document, child, &child_path, paths);
    }
}

/// Port of `FixFile(baseDoc, fixDoc, xmlTarget)` (lines 360-464) without the
/// implicit save.
///
/// For every text-bearing path of the fix document's first `//Asset`:
/// 1. if the base ModOp does not have that path, create the missing element
///    chain; indexed steps (`Name[n]`) append empty siblings until that exact
///    index exists (the C# created only one element and relied on `last()`,
///    which lost data when an index was skipped);
/// 2. replace the exact indexed child at the path's final step with a new
///    element carrying the fix element's `InnerText`. The C# always replaced
///    the first same-named child, so `Item[2]/Product` overwrote `Item[1]`'s
///    value and repeated text elements were duplicated/lost.
///
/// Finally all `//Item/VectorElement` nodes are removed, the first
/// `//Standard/GUID` value is copied to the base ModOp's `GUID` attribute, and
/// the merged document is returned via mutation of `base`.
pub fn fix_file(base: &mut Document, fix: &Document) -> Result<FixReport, CacheError> {
    let base_modop = first_modops_modop(base).ok_or_else(|| {
        CacheError::Config("FixFile: base document has no //ModOps/ModOp".to_owned())
    })?;
    let fix_modop = first_modops_modop(fix).ok_or_else(|| {
        CacheError::Config("FixFile: fix document has no //ModOps/ModOp".to_owned())
    })?;
    let fix_asset = first_element_named(fix, "Asset")
        .ok_or_else(|| CacheError::Config("FixFile: fix document has no //Asset".to_owned()))?;
    let paths = find_all_nodes(fix, fix_asset);
    let mut report = FixReport {
        paths_seen: paths.len(),
        ..FixReport::default()
    };

    // First loop: create paths missing from the base document.
    for path in &paths {
        if path.is_empty() || path.contains("BaseAssetGUID") {
            continue;
        }
        if select_relative(base, base_modop, path).is_none() {
            create_missing_path(base, base_modop, path, &mut report);
        }
    }

    // Second loop: copy values (the C# catches every per-path exception).
    for path in &paths {
        let Some(fix_node) = select_relative(fix, fix_modop, path) else {
            report.paths_skipped += 1;
            continue;
        };
        let segments: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
        if segments.len() < 2 {
            report.paths_skipped += 1;
            continue;
        }
        let parent_path = segments[..segments.len() - 1].join("/");
        let Some(parent) = select_relative(base, base_modop, &parent_path) else {
            report.paths_skipped += 1;
            continue;
        };
        let Some(fix_name) = fix.name(fix_node) else {
            report.paths_skipped += 1;
            continue;
        };
        let Some((last_name, last_index)) = parse_step(segments[segments.len() - 1]) else {
            report.paths_skipped += 1;
            continue;
        };
        let Some(old) = select_child_step(base, parent, last_name, last_index) else {
            report.paths_skipped += 1;
            continue;
        };
        let new_element = base.new_element(fix_name)?;
        let fix_text = text_of(fix, fix_node);
        if !fix_text.is_empty() {
            base.set_text_content(new_element, &fix_text)?;
        }
        base.insert_before(parent, old, new_element)?;
        base.remove(old)?;
        report.paths_replaced += 1;
    }

    // foreach (XmlNode item in xmlNode8.SelectNodes("//Item/VectorElement"))
    //     item.ParentNode.RemoveChild(item);
    let vector_elements: Vec<NodeId> = base
        .descendants(base.root())
        .filter(|&node| {
            base.name(node) == Some("VectorElement")
                && base.parent(node).and_then(|parent| base.name(parent)) == Some("Item")
        })
        .collect();
    for node in vector_elements {
        let _ = base.remove(node);
    }

    // string innerText = xmlNode8.SelectSingleNode("//Standard/GUID").InnerText;
    let guid = first_guid_in_standard(base).ok_or_else(|| {
        CacheError::Config("FixFile: base document has no //Standard/GUID".to_owned())
    })?;
    let guid_text = text_of(base, guid);
    base.set_attr(base_modop, "GUID", &guid_text)?;
    Ok(report)
}

fn first_modops_modop(document: &Document) -> Option<NodeId> {
    all_elements_named(document, "ModOp")
        .into_iter()
        .find(|&node| {
            document
                .parent(node)
                .and_then(|parent| document.name(parent))
                == Some("ModOps")
        })
}

fn first_guid_in_standard(document: &Document) -> Option<NodeId> {
    all_elements_named(document, "GUID")
        .into_iter()
        .find(|&node| document.parent(node).and_then(|p| document.name(p)) == Some("Standard"))
}

fn parse_step(segment: &str) -> Option<(&str, Option<usize>)> {
    match segment.find('[') {
        None => (!segment.is_empty()).then_some((segment, None)),
        Some(open) => {
            if !segment.ends_with(']') {
                return None;
            }
            let name = &segment[..open];
            if name.is_empty() {
                return None;
            }
            let index: usize = segment[open + 1..segment.len() - 1].parse().ok()?;
            Some((name, Some(index)))
        }
    }
}

fn select_child_step(
    document: &Document,
    parent: NodeId,
    name: &str,
    index: Option<usize>,
) -> Option<NodeId> {
    match index {
        None => document.child(parent, name),
        Some(0) => None,
        Some(position) => document.children_named(parent, name).nth(position - 1),
    }
}

fn select_relative(document: &Document, start: NodeId, path: &str) -> Option<NodeId> {
    let mut current = start;
    for segment in path.split('/') {
        if segment.is_empty() {
            continue;
        }
        let (name, index) = parse_step(segment)?;
        current = select_child_step(document, current, name, index)?;
    }
    Some(current)
}

fn create_missing_path(base: &mut Document, modop: NodeId, path: &str, report: &mut FixReport) {
    let mut current = modop;
    for segment in path.split('/') {
        if segment.is_empty() {
            continue;
        }
        let Some((name, index)) = parse_step(segment) else {
            return;
        };
        let target_index = index.unwrap_or(1);
        if target_index == 0 {
            return;
        }
        let mut count = base.children_named(current, name).count();
        while count < target_index {
            let Ok(element) = base.new_element(name) else {
                return;
            };
            if base.append_child(current, element).is_err() {
                return;
            }
            report.elements_created += 1;
            count += 1;
        }
        match select_child_step(base, current, name, Some(target_index)) {
            Some(node) => current = node,
            None => return,
        }
    }
}

/// Port of `NodeToFile(node, filename)` (lines 749-767): wrap `node` into a
/// fresh `<ModOps><ModOp>...</ModOp></ModOps>` document. The C# saves it
/// immediately; the port returns the serialized XML so the caller controls
/// writes.
pub fn node_to_modops_xml(document: &Document, node: NodeId) -> Result<String, CacheError> {
    let mut out = Document::parse("<ModOps></ModOps>")?;
    let root = out
        .root_element()
        .ok_or_else(|| CacheError::Config("NodeToFile: cannot create ModOps root".to_owned()))?;
    let modop = out.new_element("ModOp")?;
    out.append_child(root, modop)?;
    copy_subtree(document, node, &mut out, modop)?;
    Ok(document_to_string(&out))
}

/// Port of `completeAsset(node)` (lines 726-747).
///
/// Finds `<BaseAssetGUID> [*.xml` in `<editor_files_dir>/_tAll`, wraps the
/// supplied asset into a fix document
/// (`<ModOp GUID='<base>' Type='AddPrevSibling'>`) and merges it over the base
/// file with [`fix_file`]. The C# writes `<base>.xml` in its working directory
/// and re-reads it; the port returns the merged `<ModOps>` document and never
/// writes implicitly. Returns `Ok(None)` when no base file exists (the C#
/// returns `null`).
pub fn complete_asset(
    editor_files_dir: &Path,
    fix_document: &Document,
    asset_node: NodeId,
    log: &mut BuildLog,
) -> Result<Option<Document>, CacheError> {
    let base_guid = fix_document
        .child_text(asset_node, "BaseAssetGUID")
        .map(|text| text.into_owned())
        .ok_or_else(|| {
            CacheError::Config(
                "completeAsset: the supplied <Asset> has no <BaseAssetGUID>".to_owned(),
            )
        })?;
    let t_all = editor_files_dir.join("_tAll");
    let files = list_xml_files(&t_all)?;
    let prefix = format!("{base_guid} [");
    let Some(base_file) = files.into_iter().find(|file| {
        file.file_name()
            .map(|name| name.to_string_lossy().starts_with(&prefix))
            .unwrap_or(false)
    }) else {
        log.info(
            "complete_asset_base_missing",
            format!("completeAsset: no <BaseAssetGUID> [{base_guid}] base file in _tAll"),
            Some(&t_all),
        );
        return Ok(None);
    };
    let mut base_document = read_document(&base_file)?;
    let mut fix = Document::parse("<ModOps></ModOps>")?;
    let root = fix
        .root_element()
        .ok_or_else(|| CacheError::Config("completeAsset: cannot create ModOps root".to_owned()))?;
    let modop = fix.new_element("ModOp")?;
    fix.set_attr(modop, "GUID", &base_guid)?;
    fix.set_attr(modop, "Type", "AddPrevSibling")?;
    fix.append_child(root, modop)?;
    copy_subtree(fix_document, asset_node, &mut fix, modop)?;
    fix_file(&mut base_document, &fix)?;
    Ok(Some(base_document))
}

// ---------------------------------------------------------------------------
// Raw-asset pipeline (cache-relevant part of AssetSplit -m -f)
// ---------------------------------------------------------------------------

/// Summary of the in-memory `AssetSplit -m -f` emulation used when
/// [`CacheLayout::raw_assets_xml`] is configured.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RawAssetSummary {
    /// `<Assets>/<Asset>` definitions in the raw file.
    pub assets_total: usize,
    /// Assets selected by `used_templates.txt` substring matching or
    /// `BaseAssetGUID` (and with a non-empty GUID).
    pub selected: usize,
    pub root_assets: usize,
    pub derived_assets: usize,
    /// Derived assets whose base was found and merged with `FixFile -f`.
    pub derived_merged: usize,
    /// Derived assets left out because the base asset was not extracted.
    pub derived_unresolved: usize,
    /// Root assets that went through the fixlist template/property merge.
    pub template_merged: usize,
    /// Wrapper files handed to `integrate`/`CreateCollection`.
    pub wrappers: usize,
}

/// Result of [`prepare_raw_editor_files`].
#[derive(Debug, Clone)]
pub struct RawEditorFiles {
    pub files: Vec<EditorFile>,
    pub summary: RawAssetSummary,
}

struct RawWrapper {
    guid: String,
    base_guid: String,
    xml: String,
}

/// In-memory equivalent of `AssetSplit <Anno> <out> <lang> -m -f`, limited to
/// what the editor caches read.
///
/// * `extract_assets`: every `<Assets>/<Asset>` whose `Template` contains a
///   value from `used_templates.txt` (substring match) or has a
///   `BaseAssetGUID` is wrapped into `<ModOps><ModOp GUID=... Type=Replace
///   Path="/"><Asset>...</Asset></ModOp></ModOps>`. Assets with
///   `BaseAssetGUID` are kept as derived wrappers.
/// * `readUsedTemplates`: the list is required.
/// * template/property merge: root assets whose template is in
///   [`ASSET_SPLIT_FIXLIST`] are completed with the template's `<Properties>`
///   from `templates.xml` and the first matching `//DefaultValues/<section>`
///   from `properties.xml`, then merged with [`fix_file`] (the asset's own
///   values win).
/// * `-f` dependency fixing: every derived wrapper is merged over the root
///   wrapper of its base GUID with [`fix_file`]; derived assets without a base
///   root wrapper are dropped, matching the fact that `BaseAssetGUID/` files
///   are never read by `CreateCache.exe`.
///
/// `formatXML` (VectorElement cleanup, comment insertion, Ingredient
/// insertion) and filename localization are not cache-relevant and are not
/// reproduced here; [`crate::legacy_split`] is the full AssetSplit port.
pub fn prepare_raw_editor_files(
    layout: &CacheLayout,
    log: &mut BuildLog,
) -> Result<RawEditorFiles, CacheError> {
    let assets_path = layout
        .raw_assets_xml
        .as_ref()
        .ok_or_else(|| CacheError::Config("raw_assets_xml is not configured".to_owned()))?;
    let templates_path = layout.raw_templates_xml.as_ref().ok_or_else(|| {
        CacheError::Config("raw_templates_xml is required with raw_assets_xml".to_owned())
    })?;
    let properties_path = layout.raw_properties_xml.as_ref().ok_or_else(|| {
        CacheError::Config("raw_properties_xml is required with raw_assets_xml".to_owned())
    })?;
    let used_path = layout.used_templates_path.as_ref().ok_or_else(|| {
        CacheError::Config("used_templates_path is required for raw assets".to_owned())
    })?;
    for required in [assets_path, templates_path, properties_path, used_path] {
        if !required.is_file() {
            return Err(CacheError::MissingInput(required.clone()));
        }
    }
    let used_templates = trimmed_lines(&read_text_file(used_path)?);
    let templates_document = read_document(templates_path)?;
    let properties_document = read_document(properties_path)?;
    let assets_document = read_document(assets_path)?;

    let asset_nodes = crate::catalog::asset_definition_nodes(&assets_document);
    let assets_total = asset_nodes.len();
    let mut roots: Vec<RawWrapper> = Vec::new();
    let mut derived: Vec<RawWrapper> = Vec::new();
    let mut selected = 0usize;
    for node in asset_nodes {
        let guid = assets_document
            .find_path(node, &["Values", "Standard", "GUID"])
            .map(|node| text_of(&assets_document, node))
            .unwrap_or_default();
        let template = assets_document
            .child_text(node, "Template")
            .map(|text| text.into_owned())
            .unwrap_or_default();
        let base_guid = assets_document
            .child_text(node, "BaseAssetGUID")
            .map(|text| text.into_owned())
            .unwrap_or_default();
        // AssetSplit: foreach (string value in templates_used) {
        //     if (!text7.Contains(value) && text8.Length <= 0) continue; ... break; }
        // The BaseAssetGUID test is inside the loop, so an empty used-template
        // list selects nothing at all.
        if !used_templates
            .iter()
            .any(|entry| template.contains(entry.as_str()) || !base_guid.is_empty())
        {
            continue;
        }
        if guid.is_empty() {
            continue;
        }
        selected += 1;
        let wrapper = wrap_asset_document(&assets_document, node, &guid)?;
        let xml = document_to_string(&wrapper);
        let wrapper = RawWrapper {
            guid,
            base_guid,
            xml,
        };
        if wrapper.base_guid.is_empty() {
            roots.push(wrapper);
        } else {
            derived.push(wrapper);
        }
    }
    let root_assets = roots.len();
    let derived_assets = derived.len();
    drop(assets_document);

    // Fixlist template + properties.xml DefaultValues merge for root files.
    let mut template_merged = 0usize;
    for wrapper in &mut roots {
        let document = Document::parse(&wrapper.xml)?;
        let Some(asset) = first_element_named(&document, "Asset") else {
            continue;
        };
        let template = document
            .child_text(asset, "Template")
            .map(|text| text.into_owned())
            .unwrap_or_default();
        if !ASSET_SPLIT_FIXLIST.contains(&template.as_str()) {
            continue;
        }
        match merge_template_defaults(
            &document,
            asset,
            &template,
            &templates_document,
            &properties_document,
        ) {
            Ok(merged) => {
                wrapper.xml = document_to_string(&merged);
                template_merged += 1;
            }
            Err(error) => log.warning(
                "raw_template_merge_failed",
                format!(
                    "AssetSplit template merge for asset {} ({template}): {error}; keeping the unmerged asset",
                    wrapper.guid
                ),
                None,
            ),
        }
    }

    // AssetSplit -f: merge derived BaseAssetGUID assets over their base file.
    let root_by_guid: HashMap<&str, &str> = roots
        .iter()
        .map(|wrapper| (wrapper.guid.as_str(), wrapper.xml.as_str()))
        .collect();
    let mut merged_derived: Vec<RawWrapper> = Vec::new();
    let mut derived_merged = 0usize;
    let mut derived_unresolved = 0usize;
    for wrapper in derived {
        let Some(base_xml) = root_by_guid.get(wrapper.base_guid.as_str()) else {
            derived_unresolved += 1;
            log.warning(
                "raw_derived_base_missing",
                format!(
                    "BaseAssetGUID {} for derived asset {} was not extracted; derived asset skipped",
                    wrapper.base_guid, wrapper.guid
                ),
                None,
            );
            continue;
        };
        let mut base_document = Document::parse(base_xml)?;
        let derived_document = Document::parse(&wrapper.xml)?;
        match fix_file(&mut base_document, &derived_document) {
            Ok(_) => {
                merged_derived.push(RawWrapper {
                    guid: wrapper.guid,
                    base_guid: String::new(),
                    xml: document_to_string(&base_document),
                });
                derived_merged += 1;
            }
            Err(error) => {
                derived_unresolved += 1;
                log.warning(
                    "raw_derived_fix_failed",
                    format!(
                        "FixFile -f for derived asset {}: {error}; derived asset skipped",
                        wrapper.guid
                    ),
                    None,
                );
            }
        }
    }
    drop(root_by_guid);
    let wrappers = roots.len() + merged_derived.len();
    let mut files: Vec<EditorFile> = roots
        .into_iter()
        .chain(merged_derived)
        .map(|wrapper| EditorFile {
            filename: format!("{} [raw].xml", wrapper.guid),
            xml: wrapper.xml,
        })
        .collect();
    files.sort_by(|left, right| {
        left.filename
            .to_lowercase()
            .cmp(&right.filename.to_lowercase())
            .then_with(|| left.filename.cmp(&right.filename))
    });
    let summary = RawAssetSummary {
        assets_total,
        selected,
        root_assets,
        derived_assets,
        derived_merged,
        derived_unresolved,
        template_merged,
        wrappers,
    };
    Ok(RawEditorFiles { files, summary })
}

fn wrap_asset_document(
    source: &Document,
    asset: NodeId,
    guid: &str,
) -> Result<Document, CacheError> {
    let mut out = Document::parse("<ModOps></ModOps>")?;
    let root = out
        .root_element()
        .ok_or_else(|| CacheError::Config("cannot create ModOps root".to_owned()))?;
    let modop = out.new_element("ModOp")?;
    out.set_attr(modop, "GUID", guid)?;
    out.set_attr(modop, "Type", "Replace")?;
    out.set_attr(modop, "Path", "/")?;
    out.append_child(root, modop)?;
    copy_subtree(source, asset, &mut out, modop)?;
    Ok(out)
}

fn find_template_properties(templates: &Document, template: &str) -> Option<NodeId> {
    for candidate in all_elements_named(templates, "Template") {
        let name = templates.child_text(candidate, "Name");
        if name.as_deref() != Some(template) {
            continue;
        }
        if let Some(properties) = templates.child(candidate, "Properties") {
            return Some(properties);
        }
    }
    None
}

fn find_default_values_section(properties: &Document, section: &str) -> Option<NodeId> {
    for defaults in all_elements_named(properties, "DefaultValues") {
        if let Some(node) = properties.child(defaults, section) {
            return Some(node);
        }
    }
    None
}

fn merge_template_defaults(
    asset_document: &Document,
    asset_node: NodeId,
    template: &str,
    templates: &Document,
    properties: &Document,
) -> Result<Document, CacheError> {
    let guid = asset_document
        .find_path(asset_node, &["Values", "Standard", "GUID"])
        .map(|node| text_of(asset_document, node))
        .unwrap_or_default();
    let Some(template_properties) = find_template_properties(templates, template) else {
        return Err(CacheError::Config(format!(
            "template {template} has no Properties in templates.xml"
        )));
    };
    let mut skeleton = Document::parse("<ModOps></ModOps>")?;
    let root = skeleton
        .root_element()
        .ok_or_else(|| CacheError::Config("cannot create ModOps root".to_owned()))?;
    let modop = skeleton.new_element("ModOp")?;
    skeleton.set_attr(modop, "GUID", &guid)?;
    skeleton.set_attr(modop, "Type", "Replace")?;
    skeleton.set_attr(modop, "Path", "/")?;
    skeleton.append_child(root, modop)?;
    let asset = skeleton.new_element("Asset")?;
    skeleton.append_child(modop, asset)?;
    let template_node = skeleton.new_element("Template")?;
    skeleton.set_text_content(template_node, template)?;
    skeleton.append_child(asset, template_node)?;
    let values = skeleton.new_element("Values")?;
    skeleton.append_child(asset, values)?;
    for child in templates.children(template_properties) {
        copy_subtree(templates, child, &mut skeleton, values)?;
    }
    // For every section of Values append the children of the first
    // //DefaultValues/<section> that are not already present (by element name).
    let sections: Vec<NodeId> = skeleton.child_elements(values).collect();
    for section in sections {
        let Some(section_name) = skeleton.name(section).map(str::to_owned) else {
            continue;
        };
        let Some(defaults) = find_default_values_section(properties, &section_name) else {
            continue;
        };
        for default_child in properties.child_elements(defaults) {
            let Some(name) = properties.name(default_child) else {
                continue;
            };
            if skeleton.child(section, name).is_none() {
                copy_subtree(properties, default_child, &mut skeleton, section)?;
            }
        }
    }
    fix_file(&mut skeleton, asset_document)?;
    Ok(skeleton)
}

// ---------------------------------------------------------------------------
// Copy helpers (Copy / CopyAll)
// ---------------------------------------------------------------------------

/// Counters returned by [`copy_tree`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CopyReport {
    pub directories_created: usize,
    pub files_copied: usize,
    pub files_skipped_existing: usize,
    pub errors: usize,
}

/// Port of `Copy(sourceDirectory, targetDirectory, verbose, force)` and
/// `CopyAll` (lines 668-703).
///
/// The target directory is created. Existing files are skipped, except when
/// `force_model_copy` (`-f`) is set, in which case every level is overwritten.
/// Defect fix: the C# passed `force_model_copy` only to recursive calls, so
/// even with `-f` top-level model files were never replaced while nested ones
/// were. Failed copies are recorded as diagnostics instead of being silently
/// swallowed; symbolic links are not followed.
pub fn copy_tree(
    source: &Path,
    target: &Path,
    force_model_copy: bool,
    diagnostics: &mut Vec<CacheDiagnostic>,
) -> CopyReport {
    let mut report = CopyReport::default();
    copy_all(
        source,
        target,
        force_model_copy,
        force_model_copy,
        &mut report,
        diagnostics,
    );
    report
}

fn copy_all(
    source: &Path,
    target: &Path,
    force_files: bool,
    force_model_copy: bool,
    report: &mut CopyReport,
    diagnostics: &mut Vec<CacheDiagnostic>,
) {
    if let Err(error) = fs::create_dir_all(target) {
        report.errors += 1;
        diagnostics.push(CacheDiagnostic {
            level: DiagnosticLevel::Warning,
            code: "copy_directory_failed",
            message: format!("CopyAll: cannot create {}: {error}", target.display()),
            path: Some(target.to_path_buf()),
        });
        return;
    }
    report.directories_created += 1;
    let entries = match fs::read_dir(source) {
        Ok(entries) => entries,
        Err(error) => {
            report.errors += 1;
            diagnostics.push(CacheDiagnostic {
                level: DiagnosticLevel::Warning,
                code: "copy_source_unreadable",
                message: format!("CopyAll: cannot read {}: {error}", source.display()),
                path: Some(source.to_path_buf()),
            });
            return;
        }
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let destination = target.join(entry.file_name());
        if file_type.is_dir() {
            copy_all(
                &path,
                &destination,
                force_model_copy,
                force_model_copy,
                report,
                diagnostics,
            );
        } else if file_type.is_file() {
            if destination.exists() && !force_files {
                report.files_skipped_existing += 1;
                continue;
            }
            match fs::copy(&path, &destination) {
                Ok(_) => report.files_copied += 1,
                Err(error) => {
                    report.errors += 1;
                    diagnostics.push(CacheDiagnostic {
                        level: DiagnosticLevel::Warning,
                        code: "copy_file_failed",
                        message: format!(
                            "CopyAll: cannot copy {} to {}: {error}",
                            path.display(),
                            destination.display()
                        ),
                        path: Some(destination.clone()),
                    });
                }
            }
        } else {
            diagnostics.push(CacheDiagnostic {
                level: DiagnosticLevel::Info,
                code: "copy_symlink_skipped",
                message: format!("CopyAll: symbolic link {} skipped", path.display()),
                path: Some(path.clone()),
            });
        }
    }
}

// ---------------------------------------------------------------------------
// CacheBuilder / CacheBuild / writer
// ---------------------------------------------------------------------------

/// Options for [`CacheBuild::write_with`].
#[derive(Debug, Clone, Serialize)]
pub struct WriteOptions {
    /// Write the eleven cache files to `layout.cache_out_dir`.
    pub cache_files: bool,
    /// Append to existing cache files instead of overwriting.
    pub append_cache_files: bool,
    /// Write `collection.xml`.
    pub collection: bool,
    /// Write the merged build-menu file.
    pub menus: bool,
    /// Write generated `_tAll` and `*MODs` files for ModTool mods.
    pub mod_files: bool,
    /// Copy mod `data` folders to `modgraphics/data`.
    pub mod_graphics: bool,
    /// Override `CacheOptions::force_model_copy` for the copies.
    pub force_model_copy: Option<bool>,
}

impl Default for WriteOptions {
    fn default() -> Self {
        Self {
            cache_files: true,
            append_cache_files: false,
            collection: true,
            menus: true,
            mod_files: true,
            mod_graphics: true,
            force_model_copy: None,
        }
    }
}

/// Report returned by [`CacheBuild::write`] / [`CacheBuild::write_with`].
#[derive(Debug, Clone, Default, Serialize)]
pub struct WriteReport {
    pub cache_files: Vec<PathBuf>,
    pub collection: Option<PathBuf>,
    pub menus: Option<PathBuf>,
    pub mod_files: Vec<PathBuf>,
    pub graphics_targets: Vec<PathBuf>,
    pub copied_files: usize,
    pub skipped_existing_files: usize,
    pub diagnostics: Vec<CacheDiagnostic>,
}

/// Complete result of a cache build. Pure: no files are written until
/// [`CacheBuild::write`] or one of the lower-level writers is called.
#[derive(Debug, Clone, Serialize)]
pub struct CacheBuild {
    pub mode: CacheMode,
    pub layout: CacheLayout,
    pub language: String,
    pub options: CacheOptions,
    pub cache: EditorCache,
    /// `None` only if collection creation failed; otherwise the merged
    /// `collection.xml` and build-menu XML.
    pub collection: Option<CollectionFiles>,
    /// Counters from `cleanLanguage`; `None` for `-c` and `-m:<dir>` builds.
    pub clean: Option<CleanReport>,
    /// Extension (not produced by `CreateCache.exe`); see [`FamilyIdLists`].
    pub family_ids: Option<FamilyIdLists>,
    /// Lines of `used_templates.txt` when available.
    pub used_templates: Vec<String>,
    /// Summary of the raw-asset pipeline when it was used.
    pub raw_assets: Option<RawAssetSummary>,
    pub log: BuildLog,
}

impl CacheBuild {
    /// Structured diagnostics collected during the build.
    pub fn diagnostics(&self) -> &[CacheDiagnostic] {
        &self.log.diagnostics
    }

    /// Write the caches and secondary outputs with mode-appropriate defaults:
    /// full builds overwrite the cache files, `-m:<dir>` builds append them
    /// (`saveCache(1)`), collection-only builds write only the ModOps outputs.
    pub fn write(&self) -> Result<WriteReport, CacheError> {
        let options = WriteOptions {
            cache_files: !matches!(self.mode, CacheMode::CollectionOnly),
            append_cache_files: matches!(self.mode, CacheMode::ModsOnly { .. }),
            ..WriteOptions::default()
        };
        self.write_with(&options)
    }

    /// Write selected outputs using the build's explicit layout paths.
    pub fn write_with(&self, options: &WriteOptions) -> Result<WriteReport, CacheError> {
        let mut report = WriteReport::default();

        // ModTool-authored mod files (`integrate` saves into _tAll and *MODs).
        if options.mod_files {
            for generated in &self.log.generated_mod_files {
                let Some(safe) = Self::safe_single_component(&generated.filename) else {
                    report.diagnostics.push(CacheDiagnostic {
                        level: DiagnosticLevel::Warning,
                        code: "unsafe_mod_filename",
                        message: format!(
                            "write: generated file name {:?} is not safe; skipped",
                            generated.filename
                        ),
                        path: None,
                    });
                    continue;
                };
                let t_all = self.layout.editor_files_dir.join("_tAll");
                let target = t_all.join(safe.as_path());
                write_bytes_file(&target, generated.xml.as_bytes())?;
                report.mod_files.push(target);
                if let Some(folder) = &generated.mod_folder {
                    let Some(folder_safe) = Self::safe_single_component(folder) else {
                        report.diagnostics.push(CacheDiagnostic {
                            level: DiagnosticLevel::Warning,
                            code: "unsafe_mod_folder",
                            message: format!(
                                "write: mod folder {folder:?} is not safe; file only written to _tAll"
                            ),
                            path: None,
                        });
                        continue;
                    };
                    let target = self
                        .layout
                        .editor_files_dir
                        .join(folder_safe.as_path())
                        .join(safe.as_path());
                    write_bytes_file(&target, generated.xml.as_bytes())?;
                    report.mod_files.push(target);
                }
            }
        }

        // Mod data folders copied to modgraphics/data/<name> (CopyAll rules).
        if options.mod_graphics {
            let force = options
                .force_model_copy
                .unwrap_or(self.options.force_model_copy);
            for copy in &self.log.graphics_copies {
                let Some(safe) = Self::safe_single_component(&copy.data_subdir) else {
                    report.diagnostics.push(CacheDiagnostic {
                        level: DiagnosticLevel::Warning,
                        code: "unsafe_mod_graphics_dir",
                        message: format!(
                            "write: data folder {:?} of mod {} is not safe; skipped",
                            copy.data_subdir, copy.mod_name
                        ),
                        path: Some(copy.source.clone()),
                    });
                    continue;
                };
                let target = self
                    .layout
                    .modgraphics_dir
                    .join("data")
                    .join(safe.as_path());
                let copy_report = copy_tree(&copy.source, &target, force, &mut report.diagnostics);
                report.copied_files += copy_report.files_copied;
                report.skipped_existing_files += copy_report.files_skipped_existing;
                report.graphics_targets.push(target);
            }
        }

        // collection.xml and the global build menu.
        if let Some(collection) = &self.collection {
            if options.collection {
                let path = &self.layout.collection_path;
                write_bytes_file(path, collection.collection_xml.as_bytes())?;
                report.collection = Some(path.clone());
            }
            if options.menus {
                let path = self.layout.build_menu_path();
                write_bytes_file(&path, collection.menus_xml.as_bytes())?;
                report.menus = Some(path);
            }
        }

        // The eleven cache files (saveCache).
        if options.cache_files {
            let cache_report = self
                .cache
                .write_cache_files(&self.layout.cache_out_dir, options.append_cache_files)?;
            report.cache_files = cache_report.files;
        }
        Ok(report)
    }

    /// Write only the eleven cache files to an explicit directory.
    pub fn write_cache_dir(
        &self,
        dir: &Path,
        append: bool,
    ) -> Result<CacheWriteReport, CacheError> {
        self.cache.write_cache_files(dir, append)
    }

    fn safe_single_component(value: &str) -> Option<SafeRelativePath> {
        SafeRelativePath::parse(value)
            .ok()
            .filter(|path| path.components().len() == 1)
    }
}

/// Builder that orchestrates the ported functions for one of the three
/// original command-line modes.
#[derive(Debug, Clone)]
pub struct CacheBuilder {
    layout: CacheLayout,
    language: String,
    options: CacheOptions,
    mode: CacheMode,
}

impl CacheBuilder {
    pub fn new(layout: CacheLayout) -> Self {
        Self {
            layout,
            language: "english".to_owned(),
            options: CacheOptions::default(),
            mode: CacheMode::Full,
        }
    }

    /// Convenience constructor using the standard layout below `app_root`.
    pub fn from_app_root(app_root: impl Into<PathBuf>) -> Self {
        Self::new(CacheLayout::from_app_root(app_root))
    }

    /// Set the language argument (`g_lang`).
    ///
    /// This is the normalised lower-case game language (`english`, `german`,
    /// …) used verbatim for the `texts_<lang>.xml` inputs. The output text
    /// cache file name is canonicalised separately by
    /// [`editor_cache_file_names`] to the original `$G_LANG_NAMES` casing
    /// (`texts_English.cache`, `texts_German.cache`, …).
    pub fn language(mut self, language: impl Into<String>) -> Self {
        self.language = language.into();
        self
    }

    pub fn options(mut self, options: CacheOptions) -> Self {
        self.options = options;
        self
    }

    pub fn mode(mut self, mode: CacheMode) -> Self {
        self.mode = mode;
        self
    }

    pub fn layout(&self) -> &CacheLayout {
        &self.layout
    }

    pub fn build(&self) -> Result<CacheBuild, CacheError> {
        match &self.mode {
            CacheMode::Full => self.build_full(),
            CacheMode::CollectionOnly => self.build_collection_only(),
            CacheMode::ModsOnly { mods_dir } => self.build_mods_only(mods_dir),
        }
    }

    /// Full build: `CreateCache.exe <lang> <Anno-Path> [-f]`.
    ///
    /// Mirrors `Main` (decompiled lines 239-325), including the call order
    /// `integrateAnnoLang` -> `addInternalMods` -> `addExternalMods(Temp)` ->
    /// `addExternalMods(new_mods)` -> `addExternalMods(<Anno>\mods)` ->
    /// `CreateCollection` -> `cleanLanguage` -> `saveCache` -> status OK.
    pub fn build_full(&self) -> Result<CacheBuild, CacheError> {
        let language = validate_language(&self.language)?;
        let mut cache = EditorCache::new(&language);
        let mut log = BuildLog::default();
        cache.init_templates(&self.layout.res_dir)?;

        let raw_prepared = if self.layout.raw_assets_xml.is_some() {
            Some(prepare_raw_editor_files(&self.layout, &mut log)?)
        } else {
            None
        };
        let used_templates = load_used_templates(&self.layout, &mut log);

        // create language
        let texts_path = self
            .layout
            .source_xml_dir
            .join(format!("texts_{language}.xml"));
        cache.integrate_anno_lang(&texts_path, &mut log)?;

        // mods in NEW_MODS / internal assets
        let app_root = self.layout.app_root.clone();
        if let Some(prepared) = &raw_prepared {
            for file in &prepared.files {
                let document = Document::parse(&file.xml)?;
                let context = IntegrateContext {
                    is_mod_tool: false,
                    author: "",
                    app_root: &app_root,
                };
                cache.integrate(&document, &context, &mut log);
            }
        } else {
            cache.add_internal_mods(&self.layout.editor_files_dir, &app_root, &mut log)?;
        }

        let task_total = count_subdirectories(Some(&self.layout.new_mods_dir))
            + count_subdirectories(
                self.layout
                    .anno_dir
                    .as_ref()
                    .map(|anno| anno.join("mods"))
                    .as_ref(),
            );

        let _ = cache.add_external_mods(
            &self.layout.temp_dir,
            "ModTool: ",
            &app_root,
            task_total,
            &mut log,
        );
        let _ = cache.add_external_mods(
            &self.layout.new_mods_dir,
            "ModTool: ",
            &app_root,
            task_total,
            &mut log,
        );
        match &self.layout.anno_dir {
            Some(anno) => {
                let _ = cache.add_external_mods(
                    &anno.join("mods"),
                    "Anno 1800: ",
                    &app_root,
                    task_total,
                    &mut log,
                );
            }
            None => log.info(
                "anno_dir_unset",
                "game mods folder not configured; Anno 1800 mods skipped",
                None,
            ),
        }

        // original assets
        let (collection, raw_summary) = if let Some(prepared) = raw_prepared {
            let summary = prepared.summary;
            let mut entries: Vec<(String, String)> = prepared
                .files
                .into_iter()
                .map(|file| (file.filename, file.xml))
                .collect();
            entries.extend(
                log.generated_mod_files
                    .iter()
                    .map(|file| (file.filename.clone(), file.xml.clone())),
            );
            (
                merge_collection_entries(entries, true, &mut log),
                Some(summary),
            )
        } else {
            (
                {
                    let generated = log.generated_mod_files.clone();
                    create_collection(&self.layout.editor_files_dir, &generated, true, &mut log)?
                },
                None,
            )
        };

        // creating collection -> cleanLanguage -> saveCache
        let collection_document = Document::parse(&collection.collection_xml)?;
        let include_texts = load_include_texts(&self.layout, &mut log);
        let clean_report = cache.clean_language(&collection_document, &include_texts, &mut log);
        cache.prepare_save_lines();
        log.status("", "OK", 100, 100);
        let family_ids = self
            .options
            .derive_family_ids
            .then(|| FamilyIdLists::derive(&collection_document, &cache.templates));

        Ok(CacheBuild {
            mode: CacheMode::Full,
            layout: self.layout.clone(),
            language,
            options: self.options.clone(),
            cache,
            collection: Some(collection),
            clean: Some(clean_report),
            family_ids,
            used_templates,
            raw_assets: raw_summary,
            log,
        })
    }

    /// `CreateCache.exe -c` / `-io`: recreate `collection.xml` and the build
    /// menu only. The C# exits before `initTemplates()` and `saveCache()`.
    pub fn build_collection_only(&self) -> Result<CacheBuild, CacheError> {
        let mut log = BuildLog::default();
        let mut cache = EditorCache::new(&self.language);
        let (collection, raw_summary) = if self.layout.raw_assets_xml.is_some() {
            let prepared = prepare_raw_editor_files(&self.layout, &mut log)?;
            let summary = prepared.summary;
            let entries: Vec<(String, String)> = prepared
                .files
                .into_iter()
                .map(|file| (file.filename, file.xml))
                .collect();
            (
                merge_collection_entries(entries, false, &mut log),
                Some(summary),
            )
        } else {
            (
                create_collection(&self.layout.editor_files_dir, &[], false, &mut log)?,
                None,
            )
        };
        cache.templates = TemplateGroups::default();
        Ok(CacheBuild {
            mode: CacheMode::CollectionOnly,
            layout: self.layout.clone(),
            language: self.language.clone(),
            options: self.options.clone(),
            cache,
            collection: Some(collection),
            clean: None,
            family_ids: None,
            used_templates: Vec::new(),
            raw_assets: raw_summary,
            log,
        })
    }

    /// `CreateCache.exe <lang> <Anno-Path> -m:<dir>`: integrate one mods
    /// folder, append the cache delta (`saveCache(1)`) and recreate the
    /// collection. `cleanLanguage` is not called in this mode.
    pub fn build_mods_only(&self, mods_dir: &Path) -> Result<CacheBuild, CacheError> {
        let language = validate_language(&self.language)?;
        let mut cache = EditorCache::new(&language);
        let mut log = BuildLog::default();
        cache.init_templates(&self.layout.res_dir)?;
        let _ = cache.add_external_mods(mods_dir, "ModTool: ", &self.layout.app_root, 0, &mut log);
        cache.prepare_save_lines();

        let t_all = self.layout.t_all_dir();
        let generated = log.generated_mod_files.clone();
        let collection = if t_all.is_dir() {
            create_collection(&self.layout.editor_files_dir, &generated, true, &mut log)?
        } else {
            log.warning(
                "t_all_missing",
                format!(
                    "CreateCollection: {} does not exist; merging generated mod files only",
                    t_all.display()
                ),
                Some(&t_all),
            );
            let entries: Vec<(String, String)> = log
                .generated_mod_files
                .iter()
                .map(|file| (file.filename.clone(), file.xml.clone()))
                .collect();
            merge_collection_entries(entries, true, &mut log)
        };
        let family_ids = if self.options.derive_family_ids {
            Document::parse(&collection.collection_xml)
                .ok()
                .map(|document| FamilyIdLists::derive(&document, &cache.templates))
        } else {
            None
        };
        Ok(CacheBuild {
            mode: CacheMode::ModsOnly {
                mods_dir: mods_dir.to_path_buf(),
            },
            layout: self.layout.clone(),
            language,
            options: self.options.clone(),
            cache,
            collection: Some(collection),
            clean: None,
            family_ids,
            used_templates: Vec::new(),
            raw_assets: None,
            log,
        })
    }
}

// ---------------------------------------------------------------------------
// Small private utilities
// ---------------------------------------------------------------------------

fn validate_language(language: &str) -> Result<String, CacheError> {
    match SafeRelativePath::parse(language) {
        Ok(safe) if safe.components().len() == 1 && safe.components()[0] == language => {
            Ok(language.to_owned())
        }
        _ => Err(CacheError::UnsafePath(format!(
            "language {language:?} must be a single safe file-name component"
        ))),
    }
}

fn load_used_templates(layout: &CacheLayout, log: &mut BuildLog) -> Vec<String> {
    match &layout.used_templates_path {
        Some(path) => match read_text_file(path) {
            Ok(text) => trimmed_lines(&text),
            Err(error) => {
                log.warning(
                    "used_templates_missing",
                    format!("used_templates.txt not loaded: {error}"),
                    Some(path),
                );
                Vec::new()
            }
        },
        None => {
            log.info(
                "used_templates_unset",
                "no used_templates.txt configured",
                None,
            );
            Vec::new()
        }
    }
}

fn load_include_texts(layout: &CacheLayout, log: &mut BuildLog) -> Vec<String> {
    match &layout.include_texts_path {
        Some(path) => match read_text_file(path) {
            Ok(text) => trimmed_lines(&text),
            Err(error) => {
                log.warning(
                    "include_texts_missing",
                    format!(
                        "include_texts.txt not loaded; cleanLanguage continues with the collection whitelist only: {error}"
                    ),
                    Some(path),
                );
                Vec::new()
            }
        },
        None => {
            log.info(
                "include_texts_unset",
                "no include_texts.txt configured; cleanLanguage continues with the collection whitelist only",
                None,
            );
            Vec::new()
        }
    }
}

fn count_subdirectories(path: Option<&PathBuf>) -> usize {
    let Some(path) = path else {
        return 0;
    };
    fs::read_dir(path)
        .map(|entries| {
            entries
                .flatten()
                .filter(|entry| entry.path().is_dir())
                .count()
        })
        .unwrap_or(0)
}

fn read_mod_author(mod_dir: &Path) -> String {
    let Some(path) = resolve_case_insensitive(mod_dir, &["modinfo.json"]) else {
        return "unknown".to_owned();
    };
    let Ok(text) = read_text_file(&path) else {
        return "unknown".to_owned();
    };
    let lines = split_text_lines(&text);
    let Some(line) = lines.iter().find(|line| line.contains("CreatorName")) else {
        return "unknown".to_owned();
    };
    let parts: Vec<&str> = line.split('"').collect();
    parts
        .get(3)
        .map(|value| (*value).to_owned())
        .unwrap_or_else(|| "unknown".to_owned())
}

/// Resolve a relative path below `base`, matching directory entries
/// case-insensitively (the original runs on Windows).
fn resolve_case_insensitive(base: &Path, segments: &[&str]) -> Option<PathBuf> {
    let mut current = base.to_path_buf();
    for segment in segments {
        let direct = current.join(segment);
        if direct.exists() {
            current = direct;
            continue;
        }
        let entries = fs::read_dir(&current).ok()?;
        let mut found = None;
        for entry in entries.flatten() {
            if entry
                .file_name()
                .to_string_lossy()
                .eq_ignore_ascii_case(segment)
            {
                found = Some(entry.path());
                break;
            }
        }
        current = found?;
    }
    Some(current)
}

fn list_xml_files(dir: &Path) -> Result<Vec<PathBuf>, CacheError> {
    if !dir.is_dir() {
        return Err(CacheError::MissingInput(dir.to_path_buf()));
    }
    let entries = fs::read_dir(dir).map_err(|source| CacheError::io(dir, source))?;
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .filter(|path| {
            path.extension()
                .map(|extension| extension.to_string_lossy().eq_ignore_ascii_case("xml"))
                .unwrap_or(false)
        })
        .collect();
    files.sort_by(|left, right| {
        let left_name = left
            .file_name()
            .map(|name| name.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let right_name = right
            .file_name()
            .map(|name| name.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        left_name.cmp(&right_name).then_with(|| left.cmp(right))
    });
    Ok(files)
}

fn read_text_file(path: &Path) -> Result<String, CacheError> {
    let bytes = fs::read(path).map_err(|source| CacheError::io(path, source))?;
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return Ok(String::from_utf8_lossy(&bytes[3..]).into_owned());
    }
    if bytes.starts_with(&[0xFF, 0xFE]) && bytes.len() % 2 == 0 {
        let units: Vec<u16> = bytes[2..]
            .chunks(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        return Ok(String::from_utf16_lossy(&units));
    }
    if bytes.starts_with(&[0xFE, 0xFF]) && bytes.len() % 2 == 0 {
        let units: Vec<u16> = bytes[2..]
            .chunks(2)
            .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
            .collect();
        return Ok(String::from_utf16_lossy(&units));
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// `File.ReadAllLines` semantics: `\r\n`, `\n` and `\r` split lines; a trailing
/// line terminator does not create a final empty line.
fn split_text_lines(text: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    let mut chars = text.chars().peekable();
    while let Some(character) = chars.next() {
        match character {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                lines.push(std::mem::take(&mut current));
            }
            '\n' => lines.push(std::mem::take(&mut current)),
            other => current.push(other),
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

/// Non-empty, trimmed lines from a list file (`used_templates.txt`,
/// `unsupported.guid`, `include_texts.txt`). Blank lines used to be able to
/// make `template.Contains("")` select every asset or add an empty whitelist
/// entry.
fn trimmed_lines(text: &str) -> Vec<String> {
    split_text_lines(text)
        .into_iter()
        .map(|line| line.trim().to_owned())
        .filter(|line| !line.is_empty())
        .collect()
}

fn read_document(path: &Path) -> Result<Document, CacheError> {
    let bytes = fs::read(path).map_err(|source| CacheError::io(path, source))?;
    // The original uses XmlDocument.Load, which rejects malformed XML; strict
    // mode matches that (Anno's `</>` closing tag is accepted in both modes).
    Document::parse_bytes_strict(&bytes).map_err(|source| CacheError::Xml {
        path: path.to_path_buf(),
        source,
    })
}

fn document_to_string(document: &Document) -> String {
    let mut out = String::new();
    document
        .write_to(&mut out)
        .expect("writing XML into a String cannot fail");
    out
}

fn text_of(document: &Document, node: NodeId) -> String {
    document
        .text_content(node)
        .map(|text| text.into_owned())
        .unwrap_or_default()
}

/// Inner text with surrounding whitespace removed; used for GUIDs, template
/// names and other identifier-like fields.
fn text_trimmed(document: &Document, node: NodeId) -> String {
    text_of(document, node).trim().to_owned()
}

/// Build a `key -> line position` index for `key->value` cache lines.
fn build_line_index(lines: &[String]) -> HashMap<String, usize> {
    let mut index = HashMap::new();
    for (position, line) in lines.iter().enumerate() {
        if let Some((key, _)) = line.split_once("->") {
            index.insert(key.to_owned(), position);
        }
    }
    index
}

/// Insert `line` or replace the line with the same `key` in place, updating
/// the index.
fn upsert_line(
    lines: &mut Vec<String>,
    index: &mut HashMap<String, usize>,
    key: &str,
    line: String,
) {
    if let Some(&position) = index.get(key) {
        lines[position] = line;
    } else {
        index.insert(key.to_owned(), lines.len());
        lines.push(line);
    }
}

/// Remove the line with `key` from an indexed cache list and re-index the
/// remaining entries. Used to clear stale region entries before re-integrating
/// an asset GUID.
fn remove_line_key(lines: &mut Vec<String>, index: &mut HashMap<String, usize>, key: &str) -> bool {
    let Some(position) = index.remove(key) else {
        return false;
    };
    lines.remove(position);
    for (offset, line) in lines.iter().enumerate().skip(position) {
        if let Some((entry_key, _)) = line.split_once("->") {
            index.insert(entry_key.to_owned(), offset);
        }
    }
    true
}

/// Last non-empty `Values/Item/Rarity` text of an asset.
fn asset_rarity(document: &Document, asset: NodeId) -> Option<String> {
    let values = document.child(asset, "Values")?;
    let mut rarity = None;
    for item in document.children_named(values, "Item") {
        for node in document.children_named(item, "Rarity") {
            let value = text_trimmed(document, node);
            if !value.is_empty() {
                rarity = Some(value);
            }
        }
    }
    rarity
}

/// All non-empty `Values/Object/Variations/Item/Filename` texts of an asset in
/// document order.
fn asset_model_filenames(document: &Document, asset: NodeId) -> Vec<String> {
    let Some(values) = document.child(asset, "Values") else {
        return Vec::new();
    };
    let mut filenames = Vec::new();
    for object in document.children_named(values, "Object") {
        for variations in document.children_named(object, "Variations") {
            for item in document.children_named(variations, "Item") {
                for node in document.children_named(item, "Filename") {
                    let filename = text_trimmed(document, node);
                    if !filename.is_empty() {
                        filenames.push(filename);
                    }
                }
            }
        }
    }
    filenames
}

/// Collect every non-empty, supported `<container>/Item/Product` value in
/// document order (all inputs/outputs, not only the first two / first one as
/// in the C#), de-duplicated by exact GUID.
fn collect_product_refs(
    document: &Document,
    asset: NodeId,
    container: &str,
    unsupported: &[String],
) -> Vec<String> {
    let Some(node) = document.find_path(asset, &["Values", "FactoryBase", container]) else {
        return Vec::new();
    };
    let mut products = Vec::new();
    for item in document.children_named(node, "Item") {
        let Some(product_node) = document.child(item, "Product") else {
            continue;
        };
        let product = text_trimmed(document, product_node);
        if product.is_empty() || unsupported.iter().any(|entry| entry == &product) {
            continue;
        }
        if !products.contains(&product) {
            products.push(product);
        }
    }
    products
}

fn first_element_named(document: &Document, name: &str) -> Option<NodeId> {
    if let Some(root) = document.root_element()
        && document.name(root) == Some(name)
    {
        return Some(root);
    }
    document
        .root_element()
        .and_then(|root| document.descendants_named(root, name).next())
}

fn all_elements_named(document: &Document, name: &str) -> Vec<NodeId> {
    let mut result = Vec::new();
    if let Some(root) = document.root_element() {
        if document.name(root) == Some(name) {
            result.push(root);
        }
        result.extend(document.descendants_named(root, name));
    }
    result
}

/// All elements whose ancestor chain matches `path` (`//A/B/C` style).
fn nodes_at_path(document: &Document, path: &[&str]) -> Vec<NodeId> {
    let Some(last) = path.last().copied() else {
        return Vec::new();
    };
    let mut candidates = Vec::new();
    if let Some(root) = document.root_element() {
        candidates.push(root);
        candidates.extend(document.descendants(root));
    }
    let mut result = Vec::new();
    for node in candidates {
        if document.node_kind(node) != Some(NodeKind::Element) || document.name(node) != Some(last)
        {
            continue;
        }
        let mut ancestors: Vec<&str> = Vec::new();
        for ancestor in document.ancestors(node) {
            if let Some(name) = document.name(ancestor) {
                ancestors.push(name);
            }
        }
        if ancestors.len() < path.len() - 1 {
            continue;
        }
        let matches = path[..path.len() - 1]
            .iter()
            .rev()
            .zip(ancestors.iter())
            .all(|(expected, actual)| expected == actual);
        if matches {
            result.push(node);
        }
    }
    result
}

/// Inner text of the first `Asset/Template` inside `scope`.
fn first_asset_template_in(document: &Document, scope: NodeId) -> Option<String> {
    let mut candidates = vec![scope];
    candidates.extend(document.descendants(scope));
    candidates.into_iter().find_map(|node| {
        let is_template = document.name(node) == Some("Template")
            && document
                .parent(node)
                .and_then(|parent| document.name(parent))
                == Some("Asset");
        is_template.then(|| text_of(document, node))
    })
}

fn copy_subtree(
    source: &Document,
    source_node: NodeId,
    target: &mut Document,
    parent: NodeId,
) -> Result<(), XmlError> {
    match source.node_kind(source_node) {
        Some(NodeKind::Element) => {
            let Some(name) = source.name(source_node) else {
                return Ok(());
            };
            let element = target.new_element(name)?;
            for attribute in source.attrs(source_node) {
                target.set_attr(element, attribute.name(), &attribute.value())?;
            }
            target.append_child(parent, element)?;
            for child in source.children(source_node) {
                copy_subtree(source, child, target, element)?;
            }
        }
        Some(NodeKind::Text) => {
            let text = source.text_content(source_node).unwrap_or_default();
            let node = target.new_text(&text);
            target.append_child(parent, node)?;
        }
        Some(NodeKind::CData) => {
            let text = source.text_content(source_node).unwrap_or_default();
            let node = target.new_cdata(&text);
            target.append_child(parent, node)?;
        }
        Some(NodeKind::Comment) => {
            let content = source.comment(source_node).unwrap_or("");
            if let Ok(node) = target.new_comment(content) {
                target.append_child(parent, node)?;
            }
        }
        // Processing instructions, declarations, recovered markup: not copied.
        _ => {}
    }
    Ok(())
}

fn is_xml_whitespace_only(text: &str) -> bool {
    text.chars()
        .all(|character| matches!(character, ' ' | '\t' | '\r' | '\n'))
}

fn absolute_windows_path(path: &Path) -> String {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let text = absolute.to_string_lossy().replace('/', "\\");
    text.trim_end_matches('\\').to_owned()
}

/// Port of `RemoveInvalidChars` (lines 1047-1050): remove every character that
/// `Path.GetInvalidFileNameChars()` rejects on Windows (`" < > | : * ? \ /` and
/// control characters U+0000..=U+001F).
pub fn remove_invalid_chars(filename: &str) -> String {
    filename
        .chars()
        .filter(|character| {
            !matches!(character, '\u{0}'..='\u{1F}')
                && !matches!(
                    character,
                    '"' | '<' | '>' | '|' | ':' | '*' | '?' | '\\' | '/'
                )
        })
        .collect()
}

fn write_line_file(path: &Path, lines: &[String], append: bool) -> Result<(), CacheError> {
    let file = if append {
        OpenOptions::new().create(true).append(true).open(path)
    } else {
        File::create(path)
    };
    let file = file.map_err(|source| CacheError::io(path, source))?;
    let mut writer = BufWriter::new(file);
    for line in lines {
        writer
            .write_all(line.as_bytes())
            .map_err(|source| CacheError::io(path, source))?;
        writer
            .write_all(b"\r\n")
            .map_err(|source| CacheError::io(path, source))?;
    }
    writer
        .flush()
        .map_err(|source| CacheError::io(path, source))
}

fn write_bytes_file(path: &Path, bytes: &[u8]) -> Result<(), CacheError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|source| CacheError::io(parent, source))?;
    }
    fs::write(path, bytes).map_err(|source| CacheError::io(path, source))
}
