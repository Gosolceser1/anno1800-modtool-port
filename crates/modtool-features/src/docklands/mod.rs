//! Docklands / Trading Options (`CREATEDOCKLANDSGUI` 68911) without its
//! window: traders and their 20 goods, unlock triggers, module limits, trade
//! levels, costs, and the trade-route settings of the vehicle editor.
//!
//! The editor works on copies in `Temp\Docklands`, seeded from
//! `EditorFiles\TradeContractFeature`:
//!
//! | File | Content |
//! |---|---|
//! | `131764 [TradeContractFeature].xml` | traders, goods, waiting time, trade levels |
//! | `601470 [Speicherstadt].xml` | costs and module limits |
//! | `DocklandsTrigger.xml` | when the Docklands become available |
//! | `<GUID> [ImportTrader_<name>].xml` | when a group of goods becomes available |
//! | `data/config/gui/texts_<language>.xml` | names of the traders |
//!
//! [`pack_workspace`], [`unpack_mod_into`] and [`write_modtool_tag`]
//! (`PACKMOD`, `UNPACKMOD`, `CREATEMODTAG`) are shared with Research.
//!
//! Defects of the original that are not repeated:
//! * An empty selection matched the first XML file of the folder, so deleting,
//!   saving or restoring a trigger could hit a wrong file. Triggers are found by
//!   their exact GUID.
//! * Goods without a trigger and goods after the twentieth were lost when
//!   saving; both are errors now.
//! * A trader without `TraderDesc` hid all traders after it.
//! * Module branches missing in the shipped file were not written.
//! * Each save gave the trigger of the Docklands new GUIDs.
//! * Importing a broken mod destroyed the current work.
//! * `TraderItemRerollCosts` was written with the wrong element name.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use modtool_core::asset_xml::{Document, NodeId, NodeKind, XmlError};
pub(crate) use modtool_core::xml::child_text_trimmed;
use modtool_mods::{ASSETS_XML_RELATIVE_PATH, Guid, GuidError, GuidRegistry};
use thiserror::Error;

use crate::costs::{CostError, StandaloneCosts};
use crate::translation::{
    CleanStringMode, GameLanguage, GameTextDictionary, clean_string, sort_prefix,
};
use crate::triggers::{
    TriggerCacheStore, TriggerError, TriggerFragment, TriggerMode, TriggerNames,
    TriggerOutputOptions, TriggerRole, TriggerState, TriggerTarget, read_trigger_state_file,
    render_trigger_fragment, render_trigger_reset_modop,
};

mod contracts;
mod editor;
mod model;
mod modules;
mod packages;
mod parts;
mod routes;
mod triggers;

use contracts::*;
pub use editor::*;
pub use model::*;
use modules::*;
pub use packages::*;
pub use parts::*;
pub use routes::*;
pub use triggers::*;

/// Trigger of the first good of an empty trader (45221).
pub const DEFAULT_GOODS_TRIGGER: Guid = Guid::new(131_849);
/// Main Dockland asset GUID (`$BTTRIGGERUNLOCKPOPULATION` target in
/// `MODCREATETRIGGER(..., "601470", ...)`).
pub const DOCKLAND_MAIN_GUID: Guid = Guid::new(601_470);
/// `TradeRouteFeature` balancing asset GUID (first `SAVETRADEROUTE` target).
pub const TRADE_ROUTE_FEATURE_GUID: Guid = Guid::new(140_011);
/// `ShipToRent` asset GUID whose `ItemContainer/StackLimit` is changed.
pub const SHIP_TO_RENT_GUID: Guid = Guid::new(100_660);
/// `BuildingBaseTiles` asset GUID whose `HarbourConstructionAreaRadius` is changed.
pub const BUILDING_BASE_TILES_GUID: Guid = Guid::new(2_001_241);
/// Trigger template GUID copied by `SAVENEWTRADETRIGGER` (`1620000105 *`).
pub const NEW_TRADE_TRIGGER_TEMPLATE_GUID: Guid = Guid::new(1_620_000_105);
/// Default population GUID set by `RESTOREDOCKLANDS` (`15000002`).
pub const DOCKLANDS_POPULATION_GUID: Guid = Guid::new(15_000_002);
/// Default unhide amount set by `RESTOREDOCKLANDS`.
pub const DOCKLANDS_UNHIDE_AMOUNT: u32 = 1;
/// Default unlock amount set by `RESTOREDOCKLANDS`.
pub const DOCKLANDS_UNLOCK_AMOUNT: u32 = 250;
/// Default `Context` for an `ImportedGoodAmount` trigger when the field is empty
/// (`SAVETRADETRIGGER` 69345).
pub const DEFAULT_IMPORT_GOOD_CONTEXT: &str = "120008";
/// Goods grid geometry (`For $U = 0 To 3` × `For $T = 0 To 4`).
pub const GOODS_ROWS: usize = 4;
/// Goods grid geometry.
pub const GOODS_COLUMNS: usize = 5;
/// Number of goods slots (20; the AutoIt controls array was 64 but only 20
/// buttons were created).
pub const GOODS_SLOTS: usize = GOODS_ROWS * GOODS_COLUMNS;
/// Number of module columns in the Docklands grid.
pub const MODULE_COUNT: usize = 6;
/// Number of rows in the module grid (4 export levels + base limit).
pub const MODULE_ROWS: usize = 5;
/// Number of export-level rows stored as `AdditionalAmount` (Legendary, Epic,
/// Rare, Uncommon).
pub const MODULE_EXPORT_LEVELS: usize = 4;
/// Number of rarity rows in the trade-upgrade table.
pub const TRADE_UPGRADE_ROWS: usize = 5;
/// Maximum number of goods a trader can have in the UI grid.
pub const MAX_GOODS_PER_TRADER: usize = GOODS_SLOTS;

/// Module names in the order used by `$SMODULE` (`SAVEDOCKLANDS`,
/// `UPDATEDOCKLANDS`): Export, Depot/Storage, Pier, Speed, Repair,
/// Office/Item.
pub const MODULE_NAMES: [&str; MODULE_COUNT] = [
    "DocklandModuleExport",
    "DocklandModuleStorage",
    "DocklandModulePier",
    "DocklandModuleSpeed",
    "DocklandModuleRepair",
    "DocklandModuleItem",
];
/// Qualities for which `SAVEDOCKLANDS` writes
/// `AdditionalModuleLimitsPerExportLevel/<quality>/.../AdditionalAmount`.
pub const ADDITIONAL_LIMIT_QUALITIES: [&str; MODULE_EXPORT_LEVELS] =
    ["Legendary", "Epic", "Rare", "Uncommon"];
/// Rarities in the order of `$ARRRARITIES` (39319).
pub const RARITIES: [&str; TRADE_UPGRADE_ROWS] =
    ["Common", "Uncommon", "Rare", "Epic", "Legendary"];
/// Trade-trigger types shown in the `$IPLAYERCOUNTER` combo in the order the
/// original populated it (`ExportedGoodAmount` is appended by `UPDATEDOCKLANDS`).
pub const TRADE_TRIGGER_TYPES: [&str; 4] = [
    "AlwaysTrue",
    "ImportedGoodAmount",
    "ActiveTradeContracts",
    "ExportedGoodAmount",
];
/// Trader icon template copied by `ADDTRADER` (69263).
pub const TRADER_ICON_TEMPLATE: &str = "data/modgraphics/icons/icon_trader_00.png";
/// Trader banner template copied by `ADDTRADER`.
pub const TRADER_MOOD_TEMPLATE: &str = "data/modgraphics/icons/bgr_trader_00.png";

/// Docklands workspace file names (`$APPTEMP & "Docklands\..."`).
pub const TRADE_CONTRACT_FILE: &str = "131764 [TradeContractFeature].xml";
/// Docklands bonus trader source name.
pub const TRADE_CONTRACT_BONUS_FILE: &str = "131764 [TradeContractFeatureBonus].xml";
/// Docklands main asset workspace file name.
pub const DOCKLAND_MAIN_FILE: &str = "601470 [Speicherstadt].xml";
/// Docklands unlock trigger file name.
pub const DOCKLANDS_TRIGGER_FILE: &str = "DocklandsTrigger.xml";
/// Substring that identifies an ImportTrader trigger definition in a file name.
pub const IMPORT_TRADER_MARKER: &str = "ImportTrader_";
/// Name of the mod folder used by `SAVETRADEROUTE` callers (`BTSAVETRADE`).
pub const TRADE_ROUTE_MOD_NAME: &str = "0Global";
/// `modtool.tag` content type written for exported Docklands mods
/// (`CREATEMODTAG` 69447).
pub const DOCKLANDS_MOD_TYPE: &str = "Docklands, Trades, Triggers";
/// `modtool.tag` content type for the 0Global trade-route mod (`BTSAVETRADE`,
/// 73917).
pub const GLOBAL_SETTINGS_MOD_TYPE: &str = "Global Settings";

/// Structured errors returned by the Docklands backend.
#[derive(Debug, Error)]
pub enum DocklandsError {
    /// A filesystem operation failed.
    #[error("I/O error at {path}: {source}")]
    Io {
        /// Path being accessed.
        path: PathBuf,
        /// Underlying error.
        #[source]
        source: io::Error,
    },
    /// The tolerant parser refused the document.
    #[error("XML parse error in {path}: {source}")]
    Xml {
        /// Path being parsed.
        path: PathBuf,
        /// Underlying parser error.
        #[source]
        source: XmlError,
    },
    /// The document parsed but is not well-formed XML (MSXML rejected it too).
    #[error("malformed XML in {path}: {details}")]
    MalformedXml {
        /// Path of the malformed file.
        path: PathBuf,
        /// Diagnostic summary.
        details: String,
    },
    /// A required file does not exist.
    #[error("required file not found: {0}")]
    MissingFile(PathBuf),
    /// A required element is not present at the expected location.
    #[error("expected element <{element}> under {context}")]
    MissingNode {
        /// Missing element name.
        element: String,
        /// Human-readable location.
        context: String,
    },
    /// An element or attribute has an unusable value.
    #[error("invalid data in {context}: {message}")]
    InvalidData {
        /// Where the problem was found.
        context: String,
        /// What is wrong.
        message: String,
    },
    /// A trader GUID is not present in the trade-contract document.
    #[error("trader {guid} was not found in the Docklands trade-contract XML")]
    TraderNotFound {
        /// Requested GUID.
        guid: String,
    },
    /// A trader GUID occurs more than once in the trade-contract document.
    #[error("trader {guid} occurs more than once in the Docklands trade-contract XML")]
    DuplicateTrader {
        /// Duplicated GUID.
        guid: String,
    },
    /// A trigger GUID is not present in the workspace.
    #[error("trigger {guid} was not found in the Docklands workspace")]
    TriggerNotFound {
        /// Requested GUID.
        guid: String,
    },
    /// More than one file matches a trigger GUID.
    #[error("trigger {guid} is ambiguous; matching files: {files:?}")]
    DuplicateTrigger {
        /// Requested GUID.
        guid: String,
        /// Matching file names.
        files: Vec<String>,
    },
    /// A trader has more goods than the 20-slot editor grid can hold.
    #[error("trader {trader} contains {count} goods, but the editor grid holds only {max}")]
    GoodsOverflow {
        /// Trader GUID.
        trader: String,
        /// Number of goods in XML.
        count: usize,
        /// Grid capacity.
        max: usize,
    },
    /// No trader is selected.
    #[error("no trader is selected")]
    NoTraderSelected,
    /// A good has no unlock trigger and would be dropped by the legacy writer.
    #[error("goods slot {slot} ({good}) has no unlock trigger")]
    UnassignedGood {
        /// Slot index.
        slot: usize,
        /// Good GUID.
        good: String,
    },
    /// The trade-trigger type in the editor is not one of the four supported types.
    #[error(
        "unsupported trade-trigger type {value:?}; expected one of AlwaysTrue, ImportedGoodAmount, ExportedGoodAmount, ActiveTradeContracts"
    )]
    UnsupportedTriggerType {
        /// Raw type text.
        value: String,
    },
    /// The trade-trigger amount is missing or not an unsigned integer.
    #[error("invalid trade-trigger amount {value:?} for type {trigger_type}")]
    InvalidTriggerAmount {
        /// Trigger type.
        trigger_type: String,
        /// Raw amount text.
        value: String,
    },
    /// The trade-trigger context is not a valid GUID.
    #[error("invalid trade-trigger context {value:?}")]
    InvalidTriggerContext {
        /// Raw context text.
        value: String,
    },
    /// A trade-upgrade field is not valid for its XML type.
    #[error("invalid trade upgrade {field} value {value:?}: {reason}")]
    InvalidTradeUpgrade {
        /// XML field name.
        field: String,
        /// Raw value.
        value: String,
        /// Why it was rejected.
        reason: String,
    },
    /// Saved trade-route data is malformed.
    #[error("invalid trade-route setting {field}: {message}")]
    InvalidTradeRouteData {
        /// Field name or index.
        field: String,
        /// What is wrong.
        message: String,
    },
    /// A goods slot index is outside the grid.
    #[error("invalid slot {slot} (expected 0..{len})")]
    InvalidSlot {
        /// Requested slot.
        slot: usize,
        /// Number of slots.
        len: usize,
    },
    /// A user-supplied name cannot be used safely.
    #[error("invalid name {value:?}: {reason}")]
    InvalidName {
        /// Raw value.
        value: String,
        /// Why it was rejected.
        reason: String,
    },
    /// The target mod folder already exists and overwrite was not requested.
    #[error("mod folder already exists: {0}")]
    ModExists(PathBuf),
    /// The mod package contains no `<!-- START ... -->` sections.
    #[error("the mod package has no packed files: {0}")]
    EmptyPackage(PathBuf),
    /// A package marker uses a name that is not a plain `.xml` file name.
    #[error("unsafe file name {0:?} in mod package")]
    UnsafeFileName(String),
    /// An extracted package file is not well-formed ModOps XML.
    #[error("packed file {name} is not valid ModOps XML: {details}")]
    InvalidPackageFile {
        /// File name from the START marker.
        name: String,
        /// Parser/well-formedness details.
        details: String,
    },
    /// GUID allocation failed.
    #[error(transparent)]
    Guid(#[from] GuidError),
    /// A shared trigger helper failed.
    #[error(transparent)]
    Trigger(#[from] TriggerError),
    /// The costs could not be read or written.
    #[error(transparent)]
    Costs(#[from] CostError),
}
