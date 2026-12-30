//! Direct Rust port of `WatchDog.exe` — the persistent MOD Composer/Manager
//! backend (ILSpy: `_research/extracted/ilspy/WatchDog/WatchDog.decompiled.cs`,
//! 761 lines). The 5.55-only `SortList` command is ported from the official
//! 5.55 distribution binary
//! (`_research/official/5.55/ModTool/bin/Watchdog.exe`), whose decompiled
//! `App.SortList` (lines 331-362) and `Process` case (lines 520-522) are absent
//! from the 5.5 source. The 5.55 `Compose` also reads `..\temp\pack7z` instead
//! of `..\new_mods`; the port takes an explicit `mods_dir`, so both layouts are
//! supported.
//!
//! # C# function -> Rust mapping
//!
//! | C# function | C# lines | Rust |
//! |---|---|---|
//! | template group fields `g_all*` | 44-60 | [`G_ALL_SKINS`], [`G_ALL_PRODUCTS`], [`G_ALL_FARMS`], [`G_ALL_FACTORIES`], [`G_ALL_ITEMS`], [`G_ALL_VEHICLES`], [`G_ALL_PUBLIC`] |
//! | `LongHelp` | 64-72 | [`WATCHDOG_HELP`], [`WatchDog::open_from_args`] |
//! | `FindByTarget` | 74-93 | [`WatchDog::find_by_target`] |
//! | `getNodeList` | 95-111 | [`WatchDog::get_node_list`] |
//! | `Copy` / `CopyAll` | 113-148 | [`WatchDog::copy`] / [`WatchDog::copy_all`] (via [`crate::common::copy_tree`]) |
//! | `listByValue` | 150-164 | [`WatchDog::list_by_value`] |
//! | `CreateCollection` | 166-184 | [`WatchDog::create_collection`] |
//! | `ShowAll` | 186-215 | [`WatchDog::show_all`] |
//! | `Compose` | 217-314 | [`WatchDog::compose`] |
//! | `AddAsset` | 316-330 | [`WatchDog::add_asset`] |
//! | `SortList` (5.55) | 331-362 | [`WatchDog::sort_list`] |
//! | `CreateResult` | 332-424 | [`WatchDog::create_result`] |
//! | `CreateIconLib` | 426-428 | [`WatchDog::create_icon_lib`] (empty in C#; documented no-op) |
//! | `SetFieldSize` | 430-432 | [`WatchDog::set_field_size`] (empty in C#; documented no-op) |
//! | `AddModToPck` | 434-482 | [`WatchDog::add_mod_to_pck`] |
//! | `Process` | 484-599 | [`WatchDog::process`] |
//! | `readSplines` | 601-616 | [`WatchDog::read_splines`] / [`crate::worldmap::write_read_splines`] |
//! | `replaceSplines` | 618-698 | [`WatchDog::replace_splines`] (`SplineVariant::WatchDog`) |
//! | `Main` | 700-738 | [`WatchDog::open`] / [`WatchDog::open_from_args`] (the file-IPC polling loop is replaced by explicit `process` calls; see below) |
//! | `ReadDictionary` | 740-751 | [`read_dictionary`] (shared) |
//! | `translate` | 753-760 | [`WatchDog::translate`] |
//!
//! # Deliberate deviations (bug fixes)
//!
//! The original tool is a bag of file-IPC workarounds and UI-state
//! assumptions. The port keeps every generated filename/content contract but
//! fixes the defects that crashed, wedged or corrupted data:
//!
//! * **No `WD.*` polling loop, `WD.ready`, `WD.go`, `WD.cmd`, `WD.exit`**:
//!   startup is [`WatchDog::open`], commands are [`WatchDog::process`] calls,
//!   and results are returned as typed reports. The handlers still write the
//!   legacy data files (`WD.result`, `WD.result1`, `WD.result2`, `splines.txt`,
//!   `collection.xml`, `_outtraders1.xml`) to explicit paths, and write the
//!   `WD.finish` completion marker.
//! * **Hang bugs fixed**: the C# handlers for `field_factor`,
//!   `create_icon_lib`, invalid `show_all` XPath, unknown commands and
//!   exceptions never created `WD.finish`, so AutoIt waited forever.
//!   [`WatchDog::process`] always creates `WD.finish` (success or error) and
//!   returns a structured error; `field_factor`/`create_icon_lib` remain
//!   no-ops but now signal completion. Direct typed methods do not write the
//!   marker on errors (there is no waiter).
//! * **Stale collection fixed**: `CreateCollection` in C# rewrote
//!   `collection.xml` but did not reload `assets_collection`/`cRoot`, so
//!   subsequent searches used stale data. [`WatchDog::create_collection`]
//!   reloads the in-memory collection after saving.
//! * **`CreateCollection` only imported the first ModOp per file**: C# used
//!   `SelectSingleNode("//ModOp")`, silently dropping all later operations in
//!   a multi-operation `_tAll` file. The port imports every `//ModOp` in each
//!   file (the original per-asset files contain one ModOp, so normal output is
//!   unchanged; multi-op files no longer lose data).
//! * **`CreateResult` defects fixed**: C# duplicated an asset once per matching
//!   node, let `int.Parse` failures retain a previous match flag, evaluated
//!   "does not contain"/"is not equal to" existentially over nodes, and
//!   silently ignored unknown operators. The port adds each asset at most
//!   once, ignores unparseable numeric nodes, treats negative operators
//!   universally (no non-empty node may satisfy the positive condition;
//!   an asset without the selected nodes therefore matches), and returns
//!   [`ToolsError::InvalidComparison`] for unknown operators.
//! * **`find_items_by_target` translation fallback fixed**: C# produced
//!   `GUID [].xml` when a text GUID had no translation; the port uses the
//!   same `"name"` fallback as `CreateResult`.
//! * **Path traversal fixed**: `Compose` concatenated package names and
//!   `SortList` interpolated trader names into XPath. Package names are now
//!   validated as a single safe path component and skipped with a warning
//!   (still listed in `WD.result`); `SortList` matches TraderName with direct
//!   DOM comparisons, so quotes/brackets are safe.
//! * **`Compose` safety and atomicity**: C# recursively deleted the target
//!   directory before validating any input, swallowed copy/language errors,
//!   and could leave a partial package. The port validates the target (not a
//!   filesystem root, CWD/ancestor, input root or ancestor of an input),
//!   pre-reads every mod's `assets.xml` and language files, builds all output
//!   documents in memory, and only then replaces the target. Missing or
//!   malformed language files are reported as warnings instead of being
//!   swallowed; malformed package lines are warned and skipped while still
//!   appearing in `WD.result` as C# did.
//! * **`AddModToPck` removal**: C# removed the parent of the first matching
//!   node without verifying it was a child of the destination root, and
//!   could remove the wrong node. The port verifies the selected existing node
//!   is a direct child of the destination root before removing it, reports
//!   ERR1/ERR2 exactly as before, and never writes `ERR*` when saving the
//!   destination fails.
//! * **`AddAsset` duplicate handling**: C# removed only the first ModOp
//!   containing the GUID. The port removes every matching `Asset` (keeping
//!   unrelated assets in the same ModOp and removing a now-empty ModOp),
//!   preventing duplicate GUIDs. Inputs without `//ModOp`/GUID are reported
//!   instead of null-referencing.
//! * **`getNodeList`** compares template text directly instead of building
//!   `Template='...'` XPath; duplicate/empty values and quotes are safe.
//!   Empty value lists are rejected (C# generated invalid XPath).
//! * **`FindByTarget`** sorts `_lEffects/*.xml` case-insensitively instead of
//!   relying on filesystem order; malformed files are errors with paths
//!   instead of terminating the process silently.
//! * **`SortList`** (5.55) validates source XML; missing traders are recorded
//!   as warnings instead of throwing inside a `catch {}`; the backup
//!   `_outtraders1.xml` and the rewritten TradeContractFeature file have
//!   explicit paths. (Empty `<Traders>` is serialized as `<Traders />`
//!   instead of C#'s two-line empty element; semantically identical.)
//! * **Encoding**: collection/assets/ModOps outputs preserve the source
//!   document encoding/BOM and are written atomically (see [`crate::pretty`]).
//! * **`CopyAll`** records copy failures instead of swallowing them, and
//!   refuses to copy a directory into its own subtree (C# recursed forever).
//! * **Spline helpers**: structured errors instead of null-reference /
//!   `IndexOutOfRange` crashes; XPath is only used for the caller-supplied
//!   `ReadSplines` selector. WatchDog's reversed `ApproximationPoints` loop
//!   order differs from AssetFix and is preserved explicitly via
//!   [`crate::worldmap::SplineVariant::WatchDog`].
//!
//! Behaviour intentionally preserved:
//! * Template lists, the `*` group concatenation order
//!   (Product, Farm, Factory, Item, Vehicle, Public, Skin) and template
//!   matching by exact `Template` text.
//! * `CreateResult` filename format `GUID [translatedName].xml` with `"name"`
//!   fallback; `WD.result` line format and CRLF endings.
//! * `CreateCollection` merges all `//ModOp` operations from each
//!   `_tAll/*.xml` file (see the fix above). `_tAll` and `_lEffects` files are
//!   processed in sorted, case-insensitive filename order instead of
//!   filesystem order.
//! * `Compose` output layout: `modtool.tag`, `package_dir.txt`,
//!   `package_info.txt`, 11 empty `texts_*.xml` (english, german, french,
//!   italian, chinese, japanese, korean, polish, russian, spanish, taiwanese),
//!   `data/config/export/main/asset/assets.xml`, copied non-`config` data
//!   directories, top-level files not overwritten while nested files are.
//!   Newer game locales found in retail (`brazilian`, `portuguese`, ...) are
//!   not in the recovered C# list and are left out; this is listed as a gap.
//! * `AddModToPck` destination fallback (`<ModOps>` when loading fails) and
//!   `OK`/`ERR1`/`ERR2` result strings.
//! * `find_items_by_target` direct-vs-indirect precedence and result1/result2
//!   ordering.
//! * `SortList` backup content, subset/reordering semantics and duplicate
//!   trader names.
//! * `SetFieldSize` and `CreateIconLib` are empty in C#; they stay no-ops and
//!   are not faked.
//!
//! # Parsing and matching details
//!
//! * `CreateResult`'s `greater than`/`lesser than` use trimmed invariant
//!   decimal `i32` parsing. C# used `int.Parse` with the current culture
//!   (thousands separators, culture digits); game data is plain ASCII
//!   integers. Unparseable values are ignored for that node instead of
//!   throwing into the old `catch {}` (which had retained a previous flag).
//! * `CreateResult` matches template groups with a direct-child text compare
//!   (`Template`), which is the only `getNodeList` call in the original.
//!   `get_node_list` treats `element` as a direct child element name, matching
//!   every recovered call; it is not a general XPath builder.
//! * `ShowAll` and `CreateResult` use the XPath subset in [`crate::xpath`].
//!   Every expression reachable from the recovered AutoIt callers and
//!   `res/filter_all.txt` is covered by tests; unsupported expressions return
//!   a structured error (and `process` still writes `WD.finish`).
//!
//! # Remaining UI-only / dead state
//!
//! `assets_collection`/`cRoot` statics become [`WatchDog::collection`]; the
//! `FileWatcher`/`FileWatcher_Updating`/`cmdline` fields and the `WD.*`
//! polling loop are not carried over because they only served the AutoIt
//! process handshake. `CreateIconLib` and `SetFieldSize` are empty in the
//! original (the icon library / field scaling features were never implemented
//! there); this port does not invent them.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::{Document, NodeId, NodeKind};
use modtool_core::path::SafeRelativePath;
use serde::Serialize;

use crate::common::{
    CopyReport, ToolsError, all_elements, append_csharp_lines, copy_tree, csharp_inner_text,
    find_prefixed_xml, import_node, is_dangerous_deletion_target, path_is_within,
    read_dictionary_file, read_document, require_well_formed, write_atomic, write_csharp_lines,
};
use crate::pretty::{empty_document_bytes, save_pretty, serialize_pretty_bytes};
use crate::worldmap::{self, ReplaceSplinesReport, SplineVariant, watchdog_world_map_path};

// ---------------------------------------------------------------------------
// Constants (C# fields 44-60 and Compose's language list 224-235)
// ---------------------------------------------------------------------------

pub const G_ALL_SKINS: &[&str] = &["Skin"];
pub const G_ALL_PRODUCTS: &[&str] = &["Product"];
pub const G_ALL_FARMS: &[&str] = &[
    "FarmBuilding",
    "FreeAreaBuilding",
    "HeavyFreeAreaBuilding",
    "FreeAreaRecipeBuilding",
    "FarmBuilding_Arctic",
    "HeavyFreeAreaBuilding_Arctic",
    "FreeAreaBuilding_Arctic",
];
pub const G_ALL_FACTORIES: &[&str] = &[
    "FactoryBuilding7",
    "FactoryBuilding7_Arctic",
    "HeavyFactoryBuilding",
    "SlotFactoryBuilding7",
    "SlotFactoryBuilding7_Arctic",
    "FactoryBuilding7_BuildPermit",
];
pub const G_ALL_ITEMS: &[&str] = &[
    "GuildhouseItem",
    "HarborOfficeItem",
    "ShipSpecialist",
    "TownhallItem",
    "VehicleItem",
    "CultureItem",
    "QuestItem",
    "ItemSpecialAction",
];
pub const G_ALL_VEHICLES: &[&str] = &["TradeShip", "AirShip", "TradeShipPermit", "WarShip"];
pub const G_ALL_PUBLIC: &[&str] = &[
    "PowerplantBuilding",
    "PublicServiceBuilding",
    "PublicServiceBuildingWithBus",
    "CityInstitutionBuilding",
    "CityInstitutionBuilding_Africa",
    "CultureBuilding",
    "HarborDepot",
    "HarborLandingStage7",
    "HarborLandingStage7_BuildPermit",
    "DocklandStorageModule",
    "HarborWarehouse7",
    "Warehouse",
    "Guildhouse",
    "Heater_Arctic",
    "Market",
];

/// The eleven language files `Compose` creates (C# lines 224-235), in order.
pub const COMPOSE_LANGUAGES: [&str; 11] = [
    "english",
    "german",
    "french",
    "italian",
    "chinese",
    "japanese",
    "korean",
    "polish",
    "russian",
    "spanish",
    "taiwanese",
];

/// C# `LongHelp` banner (lines 64-72).
pub const WATCHDOG_HELP: &str = "\n+----------------------------------------------------------------+\n| WatchDog is part of the ModTool Collection (c) 2022 Pogobuckel |\n+----------------------------------------------------------------+\n\n";

/// Header used by `AssetFix -w` and WatchDog's `ReadSplines`/`ReplaceSplines`
/// differ; re-exported for callers constructing spline requests.
pub use crate::worldmap::WATCHDOG_WORLD_MAP_RELATIVE;

// ---------------------------------------------------------------------------
// Layout and reports
// ---------------------------------------------------------------------------

/// Explicit filesystem layout replacing the C# CWD/`..\` assumptions.
#[derive(Debug, Clone)]
pub struct WatchDogLayout {
    /// `..\source_xml` (`texts_<lang>.xml` for `ReadDictionary`).
    pub source_xml_dir: PathBuf,
    /// `..\EditorFiles` (`_tAll` for CreateCollection, `_lEffects` for FindByTarget).
    pub editor_files_dir: PathBuf,
    /// `CWD\collection.xml`.
    pub collection_path: PathBuf,
    /// `..\new_mods` (5.5) or `..\temp\pack7z` (5.55): Compose package sources.
    pub mods_dir: PathBuf,
    /// `CWD\splines.txt`.
    pub splines_path: PathBuf,
    /// `CWD\WD.result`.
    pub result_path: PathBuf,
    /// `CWD\WD.result1`.
    pub result1_path: PathBuf,
    /// `CWD\WD.result2`.
    pub result2_path: PathBuf,
    /// `CWD\WD.finish`.
    pub finish_path: PathBuf,
    /// `<AnnoMods>\[Map] 000\...\world_map_01.xml` for the direct spline methods.
    pub world_map_path: PathBuf,
    /// `..\Temp\Docklands\131764 [TradeContractFeature].xml` (5.55 SortList).
    pub docklands_trade_contract_path: PathBuf,
    /// `CWD\_outtraders1.xml` (SortList backup).
    pub traders_backup_path: PathBuf,
}

impl WatchDogLayout {
    /// Map the legacy `ModTool\bin` layout onto an explicit ModTool root and
    /// game `mods` folder. Uses the 5.5 `..\new_mods` source tree; callers
    /// emulating 5.55 should point [`Self::mods_dir`] at `Temp\pack7z`.
    pub fn from_modtool_root(modtool_root: &Path, anno_mods: &Path) -> Self {
        let bin = modtool_root.join("bin");
        Self {
            source_xml_dir: modtool_root.join("source_xml"),
            editor_files_dir: modtool_root.join("EditorFiles"),
            collection_path: bin.join("collection.xml"),
            mods_dir: modtool_root.join("new_mods"),
            splines_path: bin.join("splines.txt"),
            result_path: bin.join("WD.result"),
            result1_path: bin.join("WD.result1"),
            result2_path: bin.join("WD.result2"),
            finish_path: bin.join("WD.finish"),
            world_map_path: watchdog_world_map_path(anno_mods),
            docklands_trade_contract_path: modtool_root
                .join("Temp")
                .join("Docklands")
                .join("131764 [TradeContractFeature].xml"),
            traders_backup_path: bin.join("_outtraders1.xml"),
        }
    }

    /// Override the Compose source directory (for example `Temp\pack7z` in
    /// 5.55).
    pub fn with_mods_dir(mut self, mods_dir: impl Into<PathBuf>) -> Self {
        self.mods_dir = mods_dir.into();
        self
    }
}

/// Startup report (`WatchDog::open`).
#[derive(Debug, Clone, Serialize)]
pub struct OpenReport {
    pub language: String,
    /// `collection.xml` was created by `CreateCollection` during startup.
    pub collection_created: bool,
    pub collection_path: PathBuf,
    pub collection_assets: usize,
    pub translator_entries: usize,
}

/// `AddModToPck` protocol status (C# `WD.result` values).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum PackStatus {
    Ok,
    Err1,
    Err2,
}

impl PackStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "OK",
            Self::Err1 => "ERR1",
            Self::Err2 => "ERR2",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AddModToPckReport {
    pub status: PackStatus,
    pub source: PathBuf,
    pub dest: PathBuf,
    pub xpath: String,
    pub dest_created: bool,
    pub result_path: PathBuf,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CreateCollectionReport {
    pub directory: PathBuf,
    pub collection_path: PathBuf,
    pub files: usize,
    pub modops_imported: usize,
    pub in_memory_reloaded: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ShowAllReport {
    pub xpath: String,
    pub matched_nodes: usize,
    pub values: Vec<String>,
    pub result_path: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
pub struct CreateResultReport {
    pub command: String,
    pub xpath: String,
    pub value: String,
    pub comparison: String,
    pub assets_considered: usize,
    pub matched_assets: usize,
    pub result_lines: Vec<String>,
    pub result_path: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
pub struct AddAssetReport {
    pub file: PathBuf,
    pub guid: String,
    pub removed_assets: usize,
    pub removed_modops: usize,
    pub collection_path: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
pub struct FindItemsByTargetReport {
    pub targets: Vec<String>,
    pub effect_files: Vec<String>,
    /// Items affecting a target indirectly through an effect file
    /// (`WD.result1`, C# `list2`).
    pub indirect: Vec<String>,
    /// Items directly targeting one of the requested GUIDs (`WD.result2`,
    /// C# `list3`).
    pub direct: Vec<String>,
    pub result1_path: PathBuf,
    pub result2_path: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
pub struct SortListReport {
    pub source: PathBuf,
    pub backup: PathBuf,
    pub requested: usize,
    pub traders_written: usize,
    pub missing: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LanguageComposeReport {
    pub language: String,
    pub modops: usize,
    pub output: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
pub struct ComposeReport {
    pub target_dir: PathBuf,
    /// Original package lines (written to `WD.result`); includes skipped lines.
    pub result_lines: Vec<String>,
    pub packages_valid: usize,
    pub packages_skipped: usize,
    pub assets_modops: usize,
    pub languages: Vec<LanguageComposeReport>,
    pub data_dirs_copied: usize,
    pub files_copied: usize,
    pub result_path: PathBuf,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct NoOpReport {
    pub command: &'static str,
    pub implemented: bool,
    pub note: &'static str,
}

/// `Process` outcome. `finish_written` is always `true` on success; the field
/// exists to document the fixed handshake behaviour.
#[derive(Debug, Clone, Serialize)]
pub struct ProcessOutcome {
    pub command: String,
    pub finish_written: bool,
    pub artifacts: Vec<PathBuf>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

/// Result of the WatchDog spline helpers.
#[derive(Debug, Clone, Serialize)]
pub struct WatchDogSplinesReport {
    pub world_map: PathBuf,
    pub splines_path: PathBuf,
    pub result_path: PathBuf,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub read: Option<worldmap::ReadSplinesReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replace: Option<ReplaceSplinesReport>,
}

// ---------------------------------------------------------------------------
// WatchDog session
// ---------------------------------------------------------------------------

/// Persistent WatchDog state: translator + the loaded `collection.xml` DOM.
#[derive(Debug, Clone)]
pub struct WatchDog {
    layout: WatchDogLayout,
    language: String,
    translator: HashMap<String, String>,
    collection: Document,
}

impl WatchDog {
    /// C# `Main` bootstrap (lines 700-738), minus the file-IPC loop:
    /// read the language dictionary, create `collection.xml` from `_tAll` if
    /// it does not exist, load it, and return the ready session.
    pub fn open(layout: WatchDogLayout, language: &str) -> Result<(Self, OpenReport), ToolsError> {
        let texts_path = layout.source_xml_dir.join(format!("texts_{language}.xml"));
        Self::open_with_texts(layout, &texts_path, language)
    }

    /// Like [`Self::open`] but with an explicit texts XML path (for callers
    /// whose language file lives elsewhere).
    pub fn open_with_texts(
        layout: WatchDogLayout,
        texts_path: &Path,
        language: &str,
    ) -> Result<(Self, OpenReport), ToolsError> {
        if !texts_path.is_file() {
            return Err(ToolsError::MissingInput(texts_path.to_path_buf()));
        }
        let translator = read_dictionary_file(texts_path)?;
        let mut collection_created = false;
        if !layout.collection_path.exists() {
            create_collection_at(&layout)?;
            collection_created = true;
        }
        let collection = read_document(&layout.collection_path)?;
        require_well_formed(&layout.collection_path, &collection)?;
        let report = OpenReport {
            language: language.to_owned(),
            collection_created,
            collection_path: layout.collection_path.clone(),
            collection_assets: count_assets(&collection),
            translator_entries: translator.len(),
        };
        Ok((
            Self {
                layout,
                language: language.to_owned(),
                translator,
                collection,
            },
            report,
        ))
    }

    /// C# `Main` argument validation (`-h` banner, missing language).
    /// Returns the session/report or [`ToolsError::Help`] /
    /// [`ToolsError::InvalidArguments`].
    pub fn open_from_args(
        layout: WatchDogLayout,
        args: &[String],
    ) -> Result<(Self, OpenReport), ToolsError> {
        if args.len() == 1 && args[0] == "-h" {
            return Err(ToolsError::Help(WATCHDOG_HELP));
        }
        if args.is_empty() {
            return Err(ToolsError::InvalidArguments(
                "Syntax: watchdog <LANGUAGE>".to_owned(),
            ));
        }
        Self::open(layout, &args[0])
    }

    pub fn layout(&self) -> &WatchDogLayout {
        &self.layout
    }

    pub fn language(&self) -> &str {
        &self.language
    }

    /// C# `assets_collection` / `cRoot` (document root element accessible via
    /// [`Document::root_element`]).
    pub fn collection(&self) -> &Document {
        &self.collection
    }

    /// C# `translate(guid)`: translated text or `""`.
    pub fn translate(&self, guid: &str) -> &str {
        self.translator.get(guid).map(String::as_str).unwrap_or("")
    }

    /// Reload `collection.xml` from disk (extension; see `CreateCollection`
    /// bug fix).
    pub fn reload_collection(&mut self) -> Result<(), ToolsError> {
        self.collection = read_document(&self.layout.collection_path)?;
        Ok(())
    }

    // -- GetNodeList / listByValue -----------------------------------------

    /// C# `getNodeList(element, values)` (lines 95-111): all `<Asset>` elements
    /// in document order whose direct child `element` has text equal to one of
    /// the (plain, unquoted) values.
    pub fn get_node_list(&self, element: &str, values: &[&str]) -> Result<Vec<NodeId>, ToolsError> {
        if values.is_empty() {
            return Err(ToolsError::InvalidArguments(format!(
                "getNodeList({element:?}) called with no values (C# generated invalid XPath)"
            )));
        }
        if self.collection.root_element().is_none() {
            return Err(ToolsError::missing_element(
                "collection.xml",
                "root element",
            ));
        }
        let wanted: HashSet<&str> = values.iter().copied().collect();
        let mut nodes = Vec::new();
        for asset in all_elements(&self.collection) {
            if self.collection.name(asset) != Some("Asset") {
                continue;
            }
            let matches = self
                .collection
                .children_named(asset, element)
                .any(|child| wanted.contains(csharp_inner_text(&self.collection, child).as_str()));
            if matches {
                nodes.push(asset);
            }
        }
        Ok(nodes)
    }

    /// C# `listByValue(element, values)` (lines 150-164): GUIDs of the selected
    /// assets (duplicates preserved; assets without `Values/Standard/GUID`
    /// skipped).
    pub fn list_by_value(&self, element: &str, values: &[&str]) -> Result<Vec<String>, ToolsError> {
        let nodes = self.get_node_list(element, values)?;
        let mut guids = Vec::new();
        for node in nodes {
            if let Some(guid) = self
                .collection
                .find_path(node, &["Values", "Standard", "GUID"])
            {
                guids.push(csharp_inner_text(&self.collection, guid));
            }
        }
        Ok(guids)
    }

    // -- FindByTarget / find_items_by_target --------------------------------

    /// C# `FindByTarget(targets)` (lines 74-93): scan `_lEffects/*.xml` for
    /// `//EffectTargetGUIDs/Item/GUID` matching a target and return the file
    /// name prefix before the first space. Deterministic (sorted) file order.
    pub fn find_by_target(&self, targets: &[String]) -> Result<Vec<String>, ToolsError> {
        let effects_dir = self.layout.editor_files_dir.join("_lEffects");
        if !effects_dir.is_dir() {
            return Err(ToolsError::MissingDirectory(effects_dir));
        }
        let files = find_prefixed_xml(&effects_dir, "")?;
        let target_set: HashSet<&str> = targets.iter().map(String::as_str).collect();
        let mut found = Vec::new();
        for file in files {
            let document = read_document(&file)?;
            require_well_formed(&file, &document)?;
            let root = document.root_element().ok_or_else(|| {
                ToolsError::missing_element(file.display().to_string(), "root element")
            })?;
            let guids =
                crate::xpath::select_nodes(&document, root, "//EffectTargetGUIDs/Item/GUID")?;
            let matched = guids
                .iter()
                .any(|&guid| target_set.contains(csharp_inner_text(&document, guid).as_str()));
            if matched {
                let name = file
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let prefix = name.split(' ').next().unwrap_or(&name).to_owned();
                found.push(prefix);
            }
        }
        Ok(found)
    }

    /// C# `Process` case `find_items_by_target` (lines 551-594): direct and
    /// indirect effect-target matches among item templates.
    pub fn find_items_by_target(
        &mut self,
        targets: &[String],
    ) -> Result<FindItemsByTargetReport, ToolsError> {
        let effects = self.find_by_target(targets)?;
        // C#: list = raw targets + effect names.
        let mut lookup: HashSet<String> = targets.iter().cloned().collect();
        lookup.extend(effects.iter().cloned());
        let target_set: HashSet<&str> = targets.iter().map(String::as_str).collect();
        let nodes = self.get_node_list("Template", G_ALL_ITEMS)?;
        let mut indirect = Vec::new();
        let mut direct = Vec::new();
        for node in nodes {
            let guid = self
                .collection
                .find_path(node, &["Values", "Standard", "GUID"])
                .map(|n| csharp_inner_text(&self.collection, n))
                .ok_or_else(|| ToolsError::missing_element("item asset", "Values/Standard/GUID"))?;
            let effect_guids = crate::xpath::select_nodes(
                &self.collection,
                node,
                "Values/ItemEffect/EffectTargets/Item/GUID",
            )?;
            for effect_guid in effect_guids {
                let text = csharp_inner_text(&self.collection, effect_guid);
                if target_set.contains(text.as_str()) {
                    direct.push(self.match_filename(&guid));
                    break;
                }
                if lookup.contains(&text) {
                    indirect.push(self.match_filename(&guid));
                    break;
                }
            }
        }
        write_csharp_lines(&self.layout.result1_path, &indirect)?;
        write_csharp_lines(&self.layout.result2_path, &direct)?;
        self.write_finish()?;
        Ok(FindItemsByTargetReport {
            targets: targets.to_vec(),
            effect_files: effects,
            indirect,
            direct,
            result1_path: self.layout.result1_path.clone(),
            result2_path: self.layout.result2_path.clone(),
        })
    }

    // -- CreateCollection ----------------------------------------------------

    /// C# `CreateCollection()` (lines 166-184) + bug fix: reload the in-memory
    /// collection so subsequent queries are not stale.
    pub fn create_collection(&mut self) -> Result<CreateCollectionReport, ToolsError> {
        let report = create_collection_at(&self.layout)?;
        self.collection = read_document(&self.layout.collection_path)?;
        Ok(CreateCollectionReport {
            in_memory_reloaded: true,
            ..report
        })
    }

    // -- ShowAll -------------------------------------------------------------

    /// C# `ShowAll(cmd)` (lines 186-215): unique `InnerText` values of the XPath
    /// result, in first-seen order, written to `WD.result`. Invalid XPath is a
    /// structured error (C# printed and then never wrote `WD.finish`).
    pub fn show_all(&self, xpath: &str) -> Result<ShowAllReport, ToolsError> {
        let root = self
            .collection
            .root_element()
            .ok_or_else(|| ToolsError::missing_element("collection.xml", "root element"))?;
        let nodes = crate::xpath::select_nodes(&self.collection, root, xpath)?;
        let mut seen = HashSet::new();
        let mut values = Vec::new();
        for node in &nodes {
            let value = xpath_inner_text(&self.collection, *node);
            if seen.insert(value.clone()) {
                values.push(value);
            }
        }
        write_csharp_lines(&self.layout.result_path, &values)?;
        self.write_finish()?;
        Ok(ShowAllReport {
            xpath: xpath.to_owned(),
            matched_nodes: nodes.len(),
            values,
            result_path: self.layout.result_path.clone(),
        })
    }

    // -- CreateResult ---------------------------------------------------------

    /// C# `CreateResult(nodeList, cmd)` (lines 332-424), with the bug fixes
    /// documented in the module docs. `command` is the `Process` command token
    /// (`*`, `;Product`, `;Farm`, ...) selecting the template group.
    pub fn create_result(
        &mut self,
        command: &str,
        xpath: &str,
        value: &str,
        comparison: &str,
    ) -> Result<CreateResultReport, ToolsError> {
        let group = group_templates(command)
            .ok_or_else(|| ToolsError::UnknownCommand(command.to_owned()))?;
        let nodes = self.get_node_list("Template", &group)?;
        let report = self.create_result_for_nodes(command, &nodes, xpath, value, comparison)?;
        Ok(report)
    }

    /// Low-level `CreateResult` over an explicit node list (C# `nodeList`).
    pub fn create_result_for_nodes(
        &mut self,
        command: &str,
        nodes: &[NodeId],
        xpath: &str,
        value: &str,
        comparison: &str,
    ) -> Result<CreateResultReport, ToolsError> {
        let comparison_kind = parse_comparison(comparison)?;
        let needle = value.to_lowercase();
        let mut results = Vec::new();
        let mut matched_assets = 0usize;
        for node in nodes {
            let guid = self
                .collection
                .find_path(*node, &["Values", "Standard", "GUID"])
                .map(|n| csharp_inner_text(&self.collection, n))
                .ok_or_else(|| ToolsError::missing_element("asset", "Values/Standard/GUID"))?;
            // C# reads //Template as a dead value (forcing its presence).
            if self.collection.child(*node, "Template").is_none() {
                return Err(ToolsError::missing_element("asset", "Template"));
            }
            let selected = crate::xpath::select_nodes(&self.collection, *node, xpath)?;
            let mut positive_match = false;
            let mut negative_violation = false;
            for item in selected {
                let inner = xpath_inner_text(&self.collection, item);
                if inner.is_empty() {
                    continue;
                }
                match comparison_kind {
                    Comparison::IsTrue => {
                        if inner == "1" {
                            positive_match = true;
                        }
                    }
                    Comparison::IsFalse => {
                        if inner == "0" {
                            positive_match = true;
                        }
                    }
                    Comparison::Contains => {
                        if inner.to_lowercase().contains(&needle) {
                            positive_match = true;
                        }
                    }
                    Comparison::DoesNotContain => {
                        if inner.to_lowercase().contains(&needle) {
                            negative_violation = true;
                        }
                    }
                    Comparison::IsEqualTo => {
                        if inner.to_lowercase() == needle {
                            positive_match = true;
                        }
                    }
                    Comparison::IsNotEqualTo => {
                        if inner.to_lowercase() == needle {
                            negative_violation = true;
                        }
                    }
                    Comparison::GreaterThan => {
                        if let (Ok(left), Ok(right)) =
                            (inner.trim().parse::<i32>(), value.trim().parse::<i32>())
                            && left > right
                        {
                            positive_match = true;
                        }
                    }
                    Comparison::LesserThan => {
                        if let (Ok(left), Ok(right)) =
                            (inner.trim().parse::<i32>(), value.trim().parse::<i32>())
                            && left < right
                        {
                            positive_match = true;
                        }
                    }
                }
            }
            let matched = if comparison_kind.is_negative() {
                !negative_violation
            } else {
                positive_match
            };
            if matched {
                matched_assets += 1;
                results.push(self.match_filename(&guid));
            }
        }
        write_csharp_lines(&self.layout.result_path, &results)?;
        self.write_finish()?;
        Ok(CreateResultReport {
            command: command.to_owned(),
            xpath: xpath.to_owned(),
            value: value.to_owned(),
            comparison: comparison.to_owned(),
            assets_considered: nodes.len(),
            matched_assets,
            result_lines: results,
            result_path: self.layout.result_path.clone(),
        })
    }

    /// `GUID [translatedName].xml` with the shared `"name"` fallback (fixed
    /// for `find_items_by_target`, matching `CreateResult`).
    fn match_filename(&self, guid: &str) -> String {
        let mut name = self.translate(guid).to_owned();
        if name.is_empty() {
            name = "name".to_owned();
        }
        format!("{guid} [{name}].xml")
    }

    // -- AddAsset -------------------------------------------------------------

    /// C# `AddAsset(cmd)` (lines 316-330), with all duplicate-GUID assets
    /// removed instead of only the first.
    pub fn add_asset(&mut self, file: &Path) -> Result<AddAssetReport, ToolsError> {
        let input = read_document(file)?;
        require_well_formed(file, &input)?;
        input.root_element().ok_or_else(|| {
            ToolsError::missing_element(file.display().to_string(), "root element")
        })?;
        let mod_op = all_elements(&input)
            .into_iter()
            .find(|&node| input.name(node) == Some("ModOp"))
            .ok_or_else(|| ToolsError::missing_element(file.display().to_string(), "//ModOp"))?;
        let guid_node = input
            .find_path(mod_op, &["Asset", "Values", "Standard", "GUID"])
            .ok_or_else(|| {
                ToolsError::missing_element(
                    file.display().to_string(),
                    "//ModOp/Asset/Values/Standard/GUID",
                )
            })?;
        let guid = csharp_inner_text(&input, guid_node);
        let collection_root = self
            .collection
            .root_element()
            .ok_or_else(|| ToolsError::missing_element("collection.xml", "root element"))?;
        if self.collection.name(collection_root) != Some("ModOps") {
            return Err(ToolsError::data(
                Some(self.layout.collection_path.clone()),
                "collection root is not <ModOps> (C# SelectSingleNode(\"/ModOps\") returned null)",
            ));
        }
        // Collect every matching Asset first (snapshot).
        let existing: Vec<NodeId> = all_elements(&self.collection)
            .into_iter()
            .filter(|&node| {
                self.collection.name(node) == Some("Asset")
                    && self
                        .collection
                        .find_path(node, &["Values", "Standard", "GUID"])
                        .is_some_and(|guid_node| {
                            csharp_inner_text(&self.collection, guid_node) == guid
                        })
            })
            .collect();
        let mut removed_assets = 0usize;
        let mut removed_modops = 0usize;
        for asset in existing {
            let Some(parent) = self.collection.parent(asset) else {
                continue;
            };
            if self.collection.parent(asset).is_some() {
                self.collection.remove(asset)?;
                removed_assets += 1;
            }
            if self.collection.name(parent) == Some("ModOp")
                && self.collection.parent(parent).is_some()
                && self
                    .collection
                    .children_named(parent, "Asset")
                    .next()
                    .is_none()
            {
                self.collection.remove(parent)?;
                removed_modops += 1;
            }
        }
        let imported = import_node(&mut self.collection, &input, mod_op)?
            .ok_or_else(|| ToolsError::data(Some(file.to_path_buf()), "could not import ModOp"))?;
        self.collection.append_child(collection_root, imported)?;
        save_pretty(&self.collection, &self.layout.collection_path)?;
        self.write_finish()?;
        Ok(AddAssetReport {
            file: file.to_path_buf(),
            guid,
            removed_assets,
            removed_modops,
            collection_path: self.layout.collection_path.clone(),
        })
    }

    // -- AddModToPck ----------------------------------------------------------

    /// C# `AddModToPck(cmd)` (lines 434-482): transplant the node selected by
    /// `xpath` from `source` into `dest`, replacing any node selected by the
    /// same XPath. `WD.result` receives `OK`, `ERR1` (source load failure) or
    /// `ERR2` (source XPath selected nothing); `WD.finish` is always written.
    pub fn add_mod_to_pck(
        &mut self,
        source: &Path,
        dest: &Path,
        xpath: &str,
    ) -> Result<AddModToPckReport, ToolsError> {
        let warnings = Vec::new();
        // Preflight guard against pathological self-overwrite: source and dest
        // may legitimately be the same file in C#, but writing dest == source
        // is only safe after source is fully loaded; we load before writing.
        let source_document = match read_document(source) {
            Ok(document) if document.root_element().is_some() && document.is_well_formed() => {
                document
            }
            _ => {
                let report = AddModToPckReport {
                    status: PackStatus::Err1,
                    source: source.to_path_buf(),
                    dest: dest.to_path_buf(),
                    xpath: xpath.to_owned(),
                    dest_created: false,
                    result_path: self.layout.result_path.clone(),
                    warnings,
                };
                self.write_result_text("ERR1")?;
                self.write_finish()?;
                return Ok(report);
            }
        };
        let (mut dest_document, dest_created) = match read_document(dest) {
            Ok(document) if document.root_element().is_some() && document.is_well_formed() => {
                (document, false)
            }
            _ => (Document::parse("<ModOps></ModOps>")?, true),
        };
        let dest_root = dest_document.root_element().ok_or_else(|| {
            ToolsError::missing_element(dest.display().to_string(), "root element")
        })?;
        // C# evaluates the XPath with `xmlDocument.SelectSingleNode(xpath)`
        // (document-node context), so relative paths such as
        // `ModOps/ModOp[...]` also work; use the document node here.
        let source_context = source_document.root();
        let selected = crate::xpath::select_single(&source_document, source_context, xpath)?;
        let Some(selected) = selected else {
            let report = AddModToPckReport {
                status: PackStatus::Err2,
                source: source.to_path_buf(),
                dest: dest.to_path_buf(),
                xpath: xpath.to_owned(),
                dest_created,
                result_path: self.layout.result_path.clone(),
                warnings,
            };
            self.write_result_text("ERR2")?;
            self.write_finish()?;
            return Ok(report);
        };
        // C# selected the destination node with the same XPath and called
        // documentElement.RemoveChild(node); a node deeper than the root threw.
        if let Some(existing) =
            crate::xpath::select_single(&dest_document, dest_document.root(), xpath)?
        {
            if dest_document.parent(existing) != Some(dest_root) {
                return Err(ToolsError::data(
                    Some(dest.to_path_buf()),
                    format!(
                        "XPath {xpath:?} selected a destination node that is not a direct child of the root; C# RemoveChild would have thrown"
                    ),
                ));
            }
            dest_document.remove(existing)?;
        }
        let imported =
            import_node(&mut dest_document, &source_document, selected)?.ok_or_else(|| {
                ToolsError::data(
                    Some(source.to_path_buf()),
                    "selected source node could not be imported",
                )
            })?;
        dest_document.append_child(dest_root, imported)?;
        save_pretty(&dest_document, dest)?;
        self.write_result_text("OK")?;
        self.write_finish()?;
        Ok(AddModToPckReport {
            status: PackStatus::Ok,
            source: source.to_path_buf(),
            dest: dest.to_path_buf(),
            xpath: xpath.to_owned(),
            dest_created,
            result_path: self.layout.result_path.clone(),
            warnings,
        })
    }

    // -- Compose --------------------------------------------------------------

    /// C# `Compose(cmd)` (lines 217-314), with the safety/atomicity fixes
    /// documented in the module docs. `package_lines` are the `<mod>*<type>`
    /// lines after the target directory.
    pub fn compose(
        &mut self,
        target_dir: &Path,
        package_lines: &[String],
    ) -> Result<ComposeReport, ToolsError> {
        let mut warnings = Vec::new();
        validate_compose_target(&self.layout, target_dir)?;
        if target_dir.exists() && !target_dir.is_dir() {
            return Err(ToolsError::UnsafePath(format!(
                "compose target {} exists and is not a directory",
                target_dir.display()
            )));
        }

        // ---- preflight / build in memory ---------------------------------
        struct PackagePlan {
            name: String,
            kind: String,
            copy_dirs: Vec<(String, PathBuf)>,
            assets_doc: Document,
            texts: Vec<Option<Document>>,
        }
        let mut plans: Vec<PackagePlan> = Vec::new();
        let mut skipped = 0usize;
        for line in package_lines {
            let parts: Vec<&str> = line.split('*').collect();
            if parts.len() != 2 {
                skipped += 1;
                warnings.push(format!(
                    "package line {line:?} does not split into exactly two '*' fields; skipped (still written to WD.result)"
                ));
                continue;
            }
            let (name, kind) = (parts[0], parts[1]);
            let valid_name = SafeRelativePath::parse(name)
                .map(|path| path.components().len() == 1)
                .unwrap_or(false);
            if !valid_name {
                skipped += 1;
                warnings.push(format!(
                    "package name {name:?} is not a safe single folder name; package skipped"
                ));
                continue;
            }
            let mod_dir = self.layout.mods_dir.join(name);
            let data_dir = mod_dir.join("data");
            if !data_dir.is_dir() {
                return Err(ToolsError::Compose(format!(
                    "mod {name:?}: data directory is missing: {}",
                    data_dir.display()
                )));
            }
            let assets_path = data_dir
                .join("config")
                .join("export")
                .join("main")
                .join("asset")
                .join("assets.xml");
            let assets_doc = read_document(&assets_path).map_err(|error| {
                ToolsError::Compose(format!(
                    "mod {name:?}: cannot load {}: {error}",
                    assets_path.display()
                ))
            })?;
            require_well_formed(&assets_path, &assets_doc)
                .map_err(|error| ToolsError::Compose(format!("mod {name:?}: {error}")))?;
            if assets_doc.root_element().is_none() {
                return Err(ToolsError::Compose(format!(
                    "mod {name:?}: {} has no root element",
                    assets_path.display()
                )));
            }
            let mut copy_dirs = Vec::new();
            for entry in
                fs::read_dir(&data_dir).map_err(|error| ToolsError::io(&data_dir, error))?
            {
                let entry = entry.map_err(|error| ToolsError::io(&data_dir, error))?;
                let file_type = entry
                    .file_type()
                    .map_err(|error| ToolsError::io(entry.path(), error))?;
                if !file_type.is_dir() {
                    continue;
                }
                let dir_name = entry.file_name().to_string_lossy().into_owned();
                if dir_name == "config" {
                    continue;
                }
                let valid = SafeRelativePath::parse(&dir_name)
                    .map(|path| path.components().len() == 1)
                    .unwrap_or(false);
                if !valid {
                    warnings.push(format!(
                        "mod {name:?}: data subfolder {dir_name:?} is not a safe single folder name; not copied"
                    ));
                    continue;
                }
                copy_dirs.push((dir_name, entry.path()));
            }
            copy_dirs.sort_by(|left, right| left.0.cmp(&right.0));
            let mut texts = Vec::with_capacity(COMPOSE_LANGUAGES.len());
            for language in COMPOSE_LANGUAGES {
                let texts_path = data_dir
                    .join("config")
                    .join("gui")
                    .join(format!("texts_{language}.xml"));
                if !texts_path.is_file() {
                    // C# swallowed the load exception; a missing language file
                    // is an ordinary state for a mod.
                    texts.push(None);
                    continue;
                }
                match read_document(&texts_path) {
                    Ok(document)
                        if document.root_element().is_some() && document.is_well_formed() =>
                    {
                        texts.push(Some(document))
                    }
                    Ok(_) => {
                        warnings.push(format!(
                            "mod {name:?}: language file {} has no root element or is malformed; skipped",
                            texts_path.display()
                        ));
                        texts.push(None);
                    }
                    Err(error) => {
                        warnings.push(format!(
                            "mod {name:?}: language file {} could not be loaded ({error}); skipped",
                            texts_path.display()
                        ));
                        texts.push(None);
                    }
                }
            }
            plans.push(PackagePlan {
                name: name.to_owned(),
                kind: kind.to_owned(),
                copy_dirs,
                assets_doc,
                texts,
            });
        }

        let mut assets_doc = Document::parse("<ModOps></ModOps>")?;
        let assets_root = assets_doc
            .root_element()
            .ok_or_else(|| ToolsError::data(None, "compose assets root missing"))?;
        let mut assets_modops = 0usize;
        let mut language_docs: Vec<Document> = Vec::with_capacity(COMPOSE_LANGUAGES.len());
        let mut language_modops: Vec<usize> = vec![0; COMPOSE_LANGUAGES.len()];
        for _ in COMPOSE_LANGUAGES {
            language_docs.push(Document::parse("<ModOps></ModOps>")?);
        }
        for plan in &plans {
            for modop in all_elements(&plan.assets_doc)
                .into_iter()
                .filter(|&node| plan.assets_doc.name(node) == Some("ModOp"))
            {
                if let Some(imported) = import_node(&mut assets_doc, &plan.assets_doc, modop)? {
                    assets_doc.append_child(assets_root, imported)?;
                    assets_modops += 1;
                }
            }
            for (index, texts) in plan.texts.iter().enumerate() {
                let Some(texts) = texts else {
                    continue;
                };
                let target_root = language_docs[index]
                    .root_element()
                    .ok_or_else(|| ToolsError::data(None, "compose language root missing"))?;
                for modop in all_elements(texts)
                    .into_iter()
                    .filter(|&node| texts.name(node) == Some("ModOp"))
                {
                    if let Some(imported) = import_node(&mut language_docs[index], texts, modop)? {
                        language_docs[index].append_child(target_root, imported)?;
                        language_modops[index] += 1;
                    }
                }
            }
        }

        // ---- replace target and write files ------------------------------
        if target_dir.exists() {
            fs::remove_dir_all(target_dir).map_err(|error| ToolsError::io(target_dir, error))?;
        }
        let assets_dir = target_dir
            .join("data")
            .join("config")
            .join("export")
            .join("main")
            .join("asset");
        let gui_dir = target_dir.join("data").join("config").join("gui");
        fs::create_dir_all(&assets_dir).map_err(|error| ToolsError::io(&assets_dir, error))?;
        fs::create_dir_all(&gui_dir).map_err(|error| ToolsError::io(&gui_dir, error))?;

        // Empty language files first (CreateDirectory + Save); final content
        // is written below from the in-memory documents.
        write_atomic(
            &target_dir.join("modtool.tag"),
            "[ModTool]\r\nMOD package".as_bytes(),
        )?;

        let mut files_copied = 0usize;
        let mut data_dirs_copied = 0usize;
        for plan in &plans {
            for (dir_name, source_dir) in &plan.copy_dirs {
                let target_subdir = target_dir.join("data").join(dir_name);
                let report = copy_tree(source_dir, &target_subdir, false, false)?;
                files_copied += report.files_copied;
                data_dirs_copied += 1;
                warnings.extend(report.warnings);
            }
            append_csharp_lines(
                &target_dir.join("package_dir.txt"),
                std::slice::from_ref(&plan.name),
            )?;
            append_csharp_lines(
                &target_dir.join("package_info.txt"),
                &[format!("{} ({})", plan.name, plan.kind)],
            )?;
        }

        let assets_bytes = if has_visible_children(&assets_doc, assets_root) {
            serialize_pretty_bytes(&assets_doc)
        } else {
            empty_document_bytes("ModOps")
        };
        write_atomic(&assets_dir.join("assets.xml"), &assets_bytes)?;

        let mut language_reports = Vec::with_capacity(COMPOSE_LANGUAGES.len());
        for (index, language) in COMPOSE_LANGUAGES.iter().enumerate() {
            let output = gui_dir.join(format!("texts_{language}.xml"));
            let root = language_docs[index]
                .root_element()
                .ok_or_else(|| ToolsError::data(None, "compose language root missing"))?;
            let bytes = if has_visible_children(&language_docs[index], root) {
                serialize_pretty_bytes(&language_docs[index])
            } else {
                empty_document_bytes("ModOps")
            };
            write_atomic(&output, &bytes)?;
            language_reports.push(LanguageComposeReport {
                language: (*language).to_owned(),
                modops: language_modops[index],
                output,
            });
        }

        write_csharp_lines(&self.layout.result_path, package_lines)?;
        self.write_finish()?;
        Ok(ComposeReport {
            target_dir: target_dir.to_path_buf(),
            result_lines: package_lines.to_vec(),
            packages_valid: plans.len(),
            packages_skipped: skipped,
            assets_modops,
            languages: language_reports,
            data_dirs_copied,
            files_copied,
            result_path: self.layout.result_path.clone(),
            warnings,
        })
    }

    // -- SortList (5.55) ------------------------------------------------------

    /// Port of the 5.55 `SortList(string[] cmd)` (official 5.55 Watchdog,
    /// decompiled lines 331-362): reorder/select `<Traders><Item>` entries in
    /// the TradeContractFeature XML according to the supplied `TraderName`
    /// list, preserving the original order in `_outtraders1.xml`.
    pub fn sort_list(&mut self, trader_names: &[String]) -> Result<SortListReport, ToolsError> {
        let source_path = self.layout.docklands_trade_contract_path.clone();
        let mut source_document = read_document(&source_path)?;
        require_well_formed(&source_path, &source_document)?;
        let source_root = source_document.root_element().ok_or_else(|| {
            ToolsError::missing_element(source_path.display().to_string(), "root element")
        })?;
        let _ = source_root;
        let mod_op = all_elements(&source_document)
            .into_iter()
            .find(|&node| source_document.name(node) == Some("ModOp"))
            .ok_or_else(|| {
                ToolsError::missing_element(source_path.display().to_string(), "//ModOp")
            })?;
        let traders = all_elements(&source_document)
            .into_iter()
            .find(|&node| source_document.name(node) == Some("Traders"))
            .ok_or_else(|| {
                ToolsError::missing_element(
                    format!("{} (//ModOp//Traders)", source_path.display()),
                    "Traders",
                )
            })?;
        let _ = mod_op;

        // Backup: <root><Traders>original children</Traders></root>.
        let mut backup_document = Document::parse("<root></root>")?;
        let backup_root = backup_document
            .root_element()
            .ok_or_else(|| ToolsError::data(None, "backup root missing"))?;
        let copied_traders = import_node(&mut backup_document, &source_document, traders)?
            .ok_or_else(|| ToolsError::data(None, "Traders could not be imported"))?;
        backup_document.append_child(backup_root, copied_traders)?;
        // C# xmlNode3.RemoveAll(): clear every child of the original Traders.
        let children: Vec<NodeId> = source_document.children(traders).collect();
        for child in children {
            if source_document.parent(child).is_some() {
                source_document.remove(child)?;
            }
        }
        // C# deletes the backup file before saving.
        if self.layout.traders_backup_path.exists() {
            fs::remove_file(&self.layout.traders_backup_path)
                .map_err(|error| ToolsError::io(&self.layout.traders_backup_path, error))?;
        }
        save_pretty(&backup_document, &self.layout.traders_backup_path)?;

        let mut missing = Vec::new();
        let mut warnings = Vec::new();
        let mut written = 0usize;
        for name in trader_names {
            let item = backup_document
                .children_named(copied_traders, "Item")
                .find(|&item| {
                    backup_document
                        .children_named(item, "TraderName")
                        .any(|trader| csharp_inner_text(&backup_document, trader) == *name)
                });
            let Some(item) = item else {
                // C# ImportNode(null) threw inside catch {}; record instead.
                missing.push(name.clone());
                continue;
            };
            let imported = import_node(&mut source_document, &backup_document, item)?
                .ok_or_else(|| ToolsError::data(None, "trader item could not be imported"))?;
            source_document.append_child(traders, imported)?;
            written += 1;
        }
        if trader_names.is_empty() {
            warnings.push(
                "SortList called with no trader names; the Traders block was cleared (C# did the same)"
                    .to_owned(),
            );
        }
        save_pretty(&source_document, &source_path)?;
        self.write_finish()?;
        Ok(SortListReport {
            source: source_path,
            backup: self.layout.traders_backup_path.clone(),
            requested: trader_names.len(),
            traders_written: written,
            missing,
            warnings,
        })
    }

    // -- Copy -------------------------------------------------------------------

    /// C# `Copy(sourceDirectory, targetDirectory, verbose, force)`.
    pub fn copy(
        &self,
        source_directory: &Path,
        target_directory: &Path,
        verbose: bool,
        force: bool,
    ) -> Result<CopyReport, ToolsError> {
        copy_tree(source_directory, target_directory, verbose, force)
    }

    /// C# `CopyAll(source, target, verbose, force)` — same directory-tree copy
    /// with the original force rules (top-level files follow `force`; nested
    /// files are always overwritten).
    pub fn copy_all(
        &self,
        source_directory: &Path,
        target_directory: &Path,
        verbose: bool,
        force: bool,
    ) -> Result<CopyReport, ToolsError> {
        copy_tree(source_directory, target_directory, verbose, force)
    }

    // -- Splines / no-op commands ----------------------------------------------

    /// WatchDog `ReadSplines`: uses the configured [`WatchDogLayout::world_map_path`],
    /// writes `splines.txt`, sets `WD.result = OK` and `WD.finish`.
    pub fn read_splines(&mut self, xpath: &str) -> Result<WatchDogSplinesReport, ToolsError> {
        let world_map = self.layout.world_map_path.clone();
        self.read_splines_at(&world_map, xpath)
    }

    fn read_splines_at(
        &mut self,
        world_map: &Path,
        xpath: &str,
    ) -> Result<WatchDogSplinesReport, ToolsError> {
        let read = worldmap::write_read_splines(world_map, xpath, &self.layout.splines_path)?;
        self.write_result_text("OK")?;
        self.write_finish()?;
        Ok(WatchDogSplinesReport {
            world_map: world_map.to_path_buf(),
            splines_path: self.layout.splines_path.clone(),
            result_path: self.layout.result_path.clone(),
            read: Some(read),
            replace: None,
        })
    }

    /// WatchDog `ReplaceSplines`: uses the configured world map and
    /// [`crate::worldmap::SplineVariant::WatchDog`] ordering.
    pub fn replace_splines(&mut self) -> Result<WatchDogSplinesReport, ToolsError> {
        let world_map = self.layout.world_map_path.clone();
        self.replace_splines_at(&world_map)
    }

    fn replace_splines_at(
        &mut self,
        world_map: &Path,
    ) -> Result<WatchDogSplinesReport, ToolsError> {
        let replace = worldmap::replace_splines_file(
            world_map,
            &self.layout.splines_path,
            SplineVariant::WatchDog,
        )?;
        self.write_result_text("OK")?;
        self.write_finish()?;
        Ok(WatchDogSplinesReport {
            world_map: world_map.to_path_buf(),
            splines_path: self.layout.splines_path.clone(),
            result_path: self.layout.result_path.clone(),
            read: None,
            replace: Some(replace),
        })
    }

    /// C# `SetFieldSize(float factor)` (lines 430-432) is empty. Kept as a
    /// documented no-op; the `Process` wrapper still signals completion.
    pub fn set_field_size(&mut self, factor: f32) -> NoOpReport {
        let _ = factor;
        NoOpReport {
            command: "field_factor",
            implemented: false,
            note: "C# SetFieldSize(float) has an empty body; no field scaling exists in the original tool",
        }
    }

    /// C# `CreateIconLib()` (lines 426-428) is empty. Kept as a documented
    /// no-op.
    pub fn create_icon_lib(&mut self) -> NoOpReport {
        NoOpReport {
            command: "create_icon_lib",
            implemented: false,
            note: "C# CreateIconLib() has an empty body; icon-library generation was never implemented in the original tool",
        }
    }

    // -- Process ---------------------------------------------------------------

    /// C# `Process(cmd)` (lines 484-599): dispatch one command line array.
    ///
    /// The port always writes `WD.finish` (including for no-op commands,
    /// unknown commands and errors) so a legacy waiter cannot hang, and returns
    /// a structured error instead of printing and exiting. Spline commands use
    /// `cmd[1]` as the explicit `AnnoMods` root, reproducing C#'s path
    /// derivation; the direct spline methods use
    /// [`WatchDogLayout::world_map_path`].
    pub fn process(&mut self, cmd: &[String]) -> Result<ProcessOutcome, ToolsError> {
        if cmd.is_empty() {
            let _ = self.write_finish();
            return Err(ToolsError::InvalidArguments("empty command".to_owned()));
        }
        match self.dispatch(cmd) {
            Ok(mut outcome) => {
                if !outcome.finish_written {
                    self.write_finish()?;
                    outcome.finish_written = true;
                    outcome.artifacts.push(self.layout.finish_path.clone());
                }
                Ok(outcome)
            }
            Err(error) => {
                // Fixed hang: always signal completion even on errors.
                let _ = self.write_finish();
                Err(error)
            }
        }
    }

    fn dispatch(&mut self, cmd: &[String]) -> Result<ProcessOutcome, ToolsError> {
        let command = cmd[0].clone();
        let finish = self.layout.finish_path.clone();
        match command.as_str() {
            "SortList" => {
                let report = self.sort_list(&cmd[1..])?;
                Ok(ProcessOutcome {
                    command,
                    finish_written: true,
                    artifacts: vec![report.source.clone(), report.backup.clone(), finish],
                    warnings: report.warnings,
                })
            }
            "ReplaceSplines" => {
                if cmd.len() < 2 {
                    return Err(ToolsError::InvalidArguments(
                        "ReplaceSplines requires <AnnoMods>".to_owned(),
                    ));
                }
                let world_map = watchdog_world_map_path(Path::new(&cmd[1]));
                let _report = self.replace_splines_at(&world_map)?;
                Ok(ProcessOutcome {
                    command,
                    finish_written: true,
                    artifacts: vec![
                        world_map,
                        self.layout.splines_path.clone(),
                        self.layout.result_path.clone(),
                        finish,
                    ],
                    warnings: vec![],
                })
            }
            "ReadSplines" => {
                if cmd.len() < 3 {
                    return Err(ToolsError::InvalidArguments(
                        "ReadSplines requires <AnnoMods> <XPath>".to_owned(),
                    ));
                }
                let world_map = watchdog_world_map_path(Path::new(&cmd[1]));
                let _report = self.read_splines_at(&world_map, &cmd[2])?;
                Ok(ProcessOutcome {
                    command,
                    finish_written: true,
                    artifacts: vec![
                        world_map,
                        self.layout.splines_path.clone(),
                        self.layout.result_path.clone(),
                        finish,
                    ],
                    warnings: vec![],
                })
            }
            "AddModToPck" => {
                if cmd.len() < 4 {
                    return Err(ToolsError::InvalidArguments(
                        "AddModToPck requires <srcXml> <dstXml> <xpath>".to_owned(),
                    ));
                }
                let report =
                    self.add_mod_to_pck(Path::new(&cmd[1]), Path::new(&cmd[2]), &cmd[3])?;
                let mut artifacts = vec![self.layout.result_path.clone(), finish];
                artifacts.push(report.dest.clone());
                Ok(ProcessOutcome {
                    command,
                    finish_written: true,
                    artifacts,
                    warnings: report.warnings,
                })
            }
            "field_factor" => {
                if cmd.len() < 2 {
                    return Err(ToolsError::InvalidArguments(
                        "field_factor requires <factor>".to_owned(),
                    ));
                }
                let factor = cmd[1].trim().parse::<f32>().map_err(|error| {
                    ToolsError::InvalidArguments(format!(
                        "field_factor: cannot parse {:?} as float: {error}",
                        cmd[1]
                    ))
                })?;
                let _ = self.set_field_size(factor);
                Ok(ProcessOutcome {
                    command,
                    finish_written: false,
                    artifacts: vec![],
                    warnings: vec![],
                })
            }
            "create_icon_lib" => {
                let _ = self.create_icon_lib();
                Ok(ProcessOutcome {
                    command,
                    finish_written: false,
                    artifacts: vec![],
                    warnings: vec![],
                })
            }
            "compose" => {
                if cmd.len() < 2 {
                    return Err(ToolsError::InvalidArguments(
                        "compose requires <targetDir> [<mod>*<type> ...]".to_owned(),
                    ));
                }
                let target = Path::new(&cmd[1]);
                let report = self.compose(target, &cmd[2..])?;
                Ok(ProcessOutcome {
                    command,
                    finish_written: true,
                    artifacts: vec![
                        report.target_dir.clone(),
                        report.result_path.clone(),
                        finish,
                    ],
                    warnings: report.warnings,
                })
            }
            "show_all" => {
                if cmd.len() < 2 {
                    return Err(ToolsError::InvalidArguments(
                        "show_all requires <XPath>".to_owned(),
                    ));
                }
                let report = self.show_all(&cmd[1])?;
                Ok(ProcessOutcome {
                    command,
                    finish_written: true,
                    artifacts: vec![report.result_path, finish],
                    warnings: vec![],
                })
            }
            "add_asset" => {
                if cmd.len() < 2 {
                    return Err(ToolsError::InvalidArguments(
                        "add_asset requires <file>".to_owned(),
                    ));
                }
                let report = self.add_asset(Path::new(&cmd[1]))?;
                Ok(ProcessOutcome {
                    command,
                    finish_written: true,
                    artifacts: vec![report.collection_path, finish],
                    warnings: vec![],
                })
            }
            "create_collection" => {
                let report = self.create_collection()?;
                Ok(ProcessOutcome {
                    command,
                    finish_written: false,
                    artifacts: vec![report.collection_path],
                    warnings: vec![],
                })
            }
            "*" | ";Product" | ";Farm" | ";Factory" | ";Item" | ";Vehicle" | ";Public"
            | ";Skin" => {
                if cmd.len() < 4 {
                    return Err(ToolsError::InvalidArguments(format!(
                        "{command} requires <xpath> <value> <condition>"
                    )));
                }
                let report = self.create_result(&command, &cmd[1], &cmd[2], &cmd[3])?;
                Ok(ProcessOutcome {
                    command,
                    finish_written: true,
                    artifacts: vec![report.result_path, finish],
                    warnings: vec![],
                })
            }
            "find_items_by_target" => {
                let report = self.find_items_by_target(&cmd[1..])?;
                Ok(ProcessOutcome {
                    command,
                    finish_written: true,
                    artifacts: vec![report.result1_path, report.result2_path, finish],
                    warnings: vec![],
                })
            }
            _ => Err(ToolsError::UnknownCommand(command)),
        }
    }

    // -- Artifacts -------------------------------------------------------------

    fn write_result_text(&self, text: &str) -> Result<(), ToolsError> {
        write_atomic(&self.layout.result_path, text.as_bytes())
    }

    fn write_finish(&self) -> Result<(), ToolsError> {
        write_atomic(&self.layout.finish_path, b"")
    }
}

// ---------------------------------------------------------------------------
// Free helpers
// ---------------------------------------------------------------------------

/// C# `ReadDictionary` free function.
pub fn read_dictionary(texts_path: &Path) -> Result<HashMap<String, String>, ToolsError> {
    read_dictionary_file(texts_path)
}

/// C# `translate` free function (unknown GUID → `""`).
pub fn translate(translator: &HashMap<String, String>, guid: &str) -> String {
    crate::common::translate_text(translator, guid)
}

/// Template names selected by a `Process` command (`*` or `;Product` ...).
pub fn group_templates(command: &str) -> Option<Vec<&'static str>> {
    let mut values: Vec<&'static str> = Vec::new();
    match command {
        "*" => {
            values.extend(G_ALL_PRODUCTS);
            values.extend(G_ALL_FARMS);
            values.extend(G_ALL_FACTORIES);
            values.extend(G_ALL_ITEMS);
            values.extend(G_ALL_VEHICLES);
            values.extend(G_ALL_PUBLIC);
            values.extend(G_ALL_SKINS);
        }
        ";Product" => values.extend(G_ALL_PRODUCTS),
        ";Farm" => values.extend(G_ALL_FARMS),
        ";Factory" => values.extend(G_ALL_FACTORIES),
        ";Item" => values.extend(G_ALL_ITEMS),
        ";Vehicle" => values.extend(G_ALL_VEHICLES),
        ";Public" => values.extend(G_ALL_PUBLIC),
        ";Skin" => values.extend(G_ALL_SKINS),
        _ => return None,
    }
    Some(values)
}

/// C# `getNodeList`'s generated XPath, for diagnostics. The C# arrays passed
/// quoted literals (`'Product'`); the Rust port stores plain names and emits the
/// equivalent XPath with quoted literals.
pub fn node_list_xpath(element: &str, values: &[&str]) -> String {
    let mut xpath = String::from("//Asset[");
    for (index, value) in values.iter().enumerate() {
        xpath.push_str(element);
        xpath.push('=');
        xpath.push('\'');
        xpath.push_str(&value.replace('\'', "''"));
        xpath.push('\'');
        if index + 1 < values.len() {
            xpath.push_str(" or ");
        }
    }
    xpath.push(']');
    xpath
}

/// Build `collection.xml` from `_tAll/*.xml` without touching in-memory state.
fn create_collection_at(layout: &WatchDogLayout) -> Result<CreateCollectionReport, ToolsError> {
    let directory = layout.editor_files_dir.join("_tAll");
    if !directory.is_dir() {
        return Err(ToolsError::MissingDirectory(directory));
    }
    let files = find_prefixed_xml(&directory, "")?;
    let mut collection = Document::parse("<ModOps></ModOps>")?;
    let root = collection
        .root_element()
        .ok_or_else(|| ToolsError::data(None, "collection root missing"))?;
    let mut imported_count = 0usize;
    for file in &files {
        let document = read_document(file)?;
        require_well_formed(file, &document)?;
        // Fixed: import every `//ModOp` in the file. C# used
        // `SelectSingleNode("//ModOp")` and silently ignored every ModOp after
        // the first. Normal AssetSplit `_tAll` files contain one ModOp, so
        // this only changes multi-operation files (where dropping operations
        // was a data-loss bug).
        let mod_ops: Vec<NodeId> = all_elements(&document)
            .into_iter()
            .filter(|&node| document.name(node) == Some("ModOp"))
            .collect();
        if mod_ops.is_empty() {
            return Err(ToolsError::missing_element(
                file.display().to_string(),
                "//ModOp",
            ));
        }
        for mod_op in mod_ops {
            if let Some(imported) = import_node(&mut collection, &document, mod_op)? {
                collection.append_child(root, imported)?;
                imported_count += 1;
            }
        }
    }
    let bytes = if has_visible_children(&collection, root) {
        serialize_pretty_bytes(&collection)
    } else {
        empty_document_bytes("ModOps")
    };
    write_atomic(&layout.collection_path, &bytes)?;
    Ok(CreateCollectionReport {
        directory,
        collection_path: layout.collection_path.clone(),
        files: files.len(),
        modops_imported: imported_count,
        in_memory_reloaded: false,
    })
}

fn count_assets(document: &Document) -> usize {
    all_elements(document)
        .into_iter()
        .filter(|&node| {
            document.name(node) == Some("Asset")
                && document
                    .find_path(node, &["Values", "Standard", "GUID"])
                    .is_some()
        })
        .count()
}

/// `true` when the element has any visible child (non-whitespace text,
/// element, comment, CDATA, PI, raw markup).
fn has_visible_children(document: &Document, node: NodeId) -> bool {
    document
        .children(node)
        .any(|child| match document.node_kind(child) {
            Some(NodeKind::Text) => {
                let text = document.text_content(child).unwrap_or_default();
                !crate::common::is_insignificant_whitespace(&text)
            }
            Some(NodeKind::Declaration) => false,
            Some(_) => true,
            None => false,
        })
}

/// `XmlNode.InnerText` for arbitrary XPath-selected nodes: comments and PIs
/// return their text; elements/text use the whitespace-normalised helper.
fn xpath_inner_text(document: &Document, node: NodeId) -> String {
    match document.node_kind(node) {
        Some(NodeKind::Comment) => document.comment(node).unwrap_or("").to_owned(),
        Some(NodeKind::ProcessingInstruction) => document
            .processing_instruction(node)
            .map(|(_, data)| data.to_owned())
            .unwrap_or_default(),
        _ => csharp_inner_text(document, node),
    }
}

/// Validate the Compose target before any destructive operation.
fn validate_compose_target(layout: &WatchDogLayout, target: &Path) -> Result<(), ToolsError> {
    if let Some(reason) = is_dangerous_deletion_target(target) {
        return Err(ToolsError::UnsafePath(format!(
            "refusing to compose into {}: {reason}",
            target.display()
        )));
    }
    // Target must not be inside an input tree.
    let protected_input_roots = [
        layout.editor_files_dir.as_path(),
        layout.source_xml_dir.as_path(),
        layout.mods_dir.as_path(),
    ];
    for root in protected_input_roots {
        if path_is_within(target, root) {
            return Err(ToolsError::UnsafePath(format!(
                "refusing to compose into {}: it is inside input folder {}",
                target.display(),
                root.display()
            )));
        }
    }
    // Target must not contain (or be) any input used by Compose/WatchDog.
    let protected_inputs: [&Path; 11] = [
        layout.editor_files_dir.as_path(),
        layout.source_xml_dir.as_path(),
        layout.mods_dir.as_path(),
        layout.collection_path.as_path(),
        layout.world_map_path.as_path(),
        layout.splines_path.as_path(),
        layout.docklands_trade_contract_path.as_path(),
        layout.traders_backup_path.as_path(),
        layout.result_path.as_path(),
        layout.result1_path.as_path(),
        layout.result2_path.as_path(),
    ];
    for input in protected_inputs {
        if path_is_within(input, target) {
            return Err(ToolsError::UnsafePath(format!(
                "refusing to replace {}: it contains input {}",
                target.display(),
                input.display()
            )));
        }
    }
    if path_is_within(&layout.finish_path, target) {
        return Err(ToolsError::UnsafePath(format!(
            "refusing to replace {}: it contains the WatchDog finish marker",
            target.display()
        )));
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Comparison {
    IsTrue,
    IsFalse,
    Contains,
    DoesNotContain,
    IsEqualTo,
    IsNotEqualTo,
    GreaterThan,
    LesserThan,
}

impl Comparison {
    fn is_negative(self) -> bool {
        matches!(self, Self::DoesNotContain | Self::IsNotEqualTo)
    }
}

fn parse_comparison(text: &str) -> Result<Comparison, ToolsError> {
    match text {
        "is true" => Ok(Comparison::IsTrue),
        "is false" => Ok(Comparison::IsFalse),
        "contains" => Ok(Comparison::Contains),
        "does not contain" => Ok(Comparison::DoesNotContain),
        "is equal to" => Ok(Comparison::IsEqualTo),
        "is not equal to" => Ok(Comparison::IsNotEqualTo),
        "greater than" => Ok(Comparison::GreaterThan),
        "lesser than" => Ok(Comparison::LesserThan),
        other => Err(ToolsError::InvalidComparison(other.to_owned())),
    }
}

/// Public re-export of the `Process` command list for documentation/tests.
pub const WATCHDOG_COMMANDS: &[&str] = &[
    "SortList",
    "ReplaceSplines",
    "ReadSplines",
    "AddModToPck",
    "field_factor",
    "create_icon_lib",
    "compose",
    "show_all",
    "add_asset",
    "create_collection",
    "*",
    ";Product",
    ";Farm",
    ";Factory",
    ";Item",
    ";Vehicle",
    ";Public",
    ";Skin",
    "find_items_by_target",
];

/// Type alias kept for symmetry with the other helper tools.
pub type WatchDogError = ToolsError;
