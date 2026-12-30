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

// ---------------------------------------------------------------------------
// Constants recovered from the AutoIt globals and Docklands functions
// ---------------------------------------------------------------------------

/// Trigger of the first good of an empty trader (45221).
pub const DEFAULT_GOODS_TRIGGER: Guid = Guid::new(131_849);
/// Main Dockland asset GUID (`$BTTRIGGERUNLOCKPOPULATION` target in
/// `MODCREATETRIGGER(..., "601470", ...)`).
pub const DOCKLAND_MAIN_GUID: Guid = Guid::new(601_470);
/// `TradeContractFeature` asset GUID (`131764`).
pub const TRADE_CONTRACT_FEATURE_GUID: Guid = Guid::new(131_764);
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
/// UI module rows (`ADDMODULES[$T][$U]`): Legendary, Epic, Rare, Uncommon and
/// the base "Base" row (modelled as `ModuleLimits` row index 4).
pub const MODULE_ROW_NAMES: [&str; MODULE_ROWS] = ["Legendary", "Epic", "Rare", "Uncommon", "Base"];
/// Qualities for which `SAVEDOCKLANDS` writes
/// `AdditionalModuleLimitsPerExportLevel/<quality>/.../AdditionalAmount`.
pub const ADDITIONAL_LIMIT_QUALITIES: [&str; MODULE_EXPORT_LEVELS] =
    ["Legendary", "Epic", "Rare", "Uncommon"];
/// Rarities in the order of `$ARRRARITIES` (39319).
pub const RARITIES: [&str; TRADE_UPGRADE_ROWS] =
    ["Common", "Uncommon", "Rare", "Epic", "Legendary"];
/// `SAVEDOCKLANDS` trade-upgrade XML field names.
pub const TRADE_UPGRADE_FIELDS: [&str; 2] = ["Factor", "NeededAmount"];
/// `UPDATEDOCKLANDS` trade-upgrade XML field names.
pub const TRADE_UPGRADE_READ_FIELDS: [&str; 3] = ["Factor", "NeededAmount", "MaximumAllowedGoods"];
/// Trade-trigger types shown in the `$IPLAYERCOUNTER` combo in the order the
/// original populated it (`ExportedGoodAmount` is appended by `UPDATEDOCKLANDS`).
pub const TRADE_TRIGGER_TYPES: [&str; 4] = [
    "AlwaysTrue",
    "ImportedGoodAmount",
    "ActiveTradeContracts",
    "ExportedGoodAmount",
];
/// `$DOCK_EMPTY_BTN` (38555) file name; UI binds it to empty slots.
pub const DOCK_EMPTY_BUTTON_IMAGE: &str = "dock_empty_btn.bmp";
/// `$G_DEFBACKBUTTON` (38553).
pub const DEFAULT_BACK_BUTTON_IMAGE: &str = "back_common.bmp";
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
/// Prefix forced on exported Docklands mod folder names (69224).
pub const DOCKLANDS_MOD_PREFIX: &str = "dock_";
/// `modtool.tag` content type for the 0Global trade-route mod (`BTSAVETRADE`,
/// 73917).
pub const GLOBAL_SETTINGS_MOD_TYPE: &str = "Global Settings";

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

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

// ---------------------------------------------------------------------------
// Typed data model
// ---------------------------------------------------------------------------

/// Trade good quality/level (`<Level>` of a trade item; default `Common`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub enum TradeLevel {
    /// Lowest level; the XML element is omitted.
    #[default]
    Common,
    /// Uncommon quality.
    Uncommon,
    /// Rare quality.
    Rare,
    /// Epic quality.
    Epic,
    /// Legendary quality.
    Legendary,
    /// Any other modded level, preserved verbatim.
    Custom(String),
}

impl TradeLevel {
    /// Parse a `<Level>` text. Empty text is `Common` (the XML element is
    /// optional), unknown names are preserved as [`TradeLevel::Custom`].
    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "" | "Common" => Self::Common,
            "Uncommon" => Self::Uncommon,
            "Rare" => Self::Rare,
            "Epic" => Self::Epic,
            "Legendary" => Self::Legendary,
            other => Self::Custom(other.to_owned()),
        }
    }

    /// Canonical XML spelling.
    pub fn as_str(&self) -> &str {
        match self {
            Self::Common => "Common",
            Self::Uncommon => "Uncommon",
            Self::Rare => "Rare",
            Self::Epic => "Epic",
            Self::Legendary => "Legendary",
            Self::Custom(value) => value,
        }
    }

    /// `SAVETRADETRADER` (69391) omits `<Level>` for `Common`.
    pub fn needs_element(&self) -> bool {
        !matches!(self, Self::Common)
    }
}

impl std::fmt::Display for TradeLevel {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// One goods-grid slot: a good, its quality level and the unlock trigger that
/// makes it available (`$BTDOCKLANDTRADERGOODS[$P]` text `good|level|trigger`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoodsEntry {
    /// Good product GUID (`<Good>`).
    pub good: Guid,
    /// Quality level (`<Level>`, defaults to Common).
    pub level: TradeLevel,
    /// Unlock trigger definition GUID (`<Unlock>`).
    pub unlock: Guid,
}

/// The fixed 4×5 Docklands goods grid (20 slots).
///
/// The original kept `good|level|trigger` as text of the button.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoodsGrid {
    /// Exactly [`GOODS_SLOTS`] slots; index 0 is the top-left button.
    pub slots: Vec<Option<GoodsEntry>>,
}

impl Default for GoodsGrid {
    fn default() -> Self {
        Self::new()
    }
}

impl GoodsGrid {
    /// Empty 20-slot grid.
    pub fn new() -> Self {
        Self {
            slots: vec![None; GOODS_SLOTS],
        }
    }

    /// Build from a trader record's trade levels in XML order
    /// (`SELECTTRADER` 69643). Errors when the trader has more goods than the
    /// grid.
    pub fn from_record(record: &TraderRecord) -> Result<Self, DocklandsError> {
        let mut grid = Self::new();
        let mut index = 0usize;
        for level in &record.levels {
            for trade in &level.trades {
                if index >= GOODS_SLOTS {
                    return Err(DocklandsError::GoodsOverflow {
                        trader: record.guid.to_string(),
                        count: index + 1,
                        max: GOODS_SLOTS,
                    });
                }
                grid.slots[index] = Some(GoodsEntry {
                    good: trade.good,
                    level: trade.level.clone(),
                    unlock: level.unlock,
                });
                index += 1;
            }
        }
        Ok(grid)
    }

    /// Number of occupied slots.
    pub fn len(&self) -> usize {
        self.slots.iter().filter(|slot| slot.is_some()).count()
    }

    /// True when every slot is empty.
    pub fn is_empty(&self) -> bool {
        self.slots.iter().all(Option::is_none)
    }

    /// Slot value (`None` for empty or out-of-range slots).
    pub fn get(&self, slot: usize) -> Option<&GoodsEntry> {
        self.slots.get(slot).and_then(Option::as_ref)
    }

    /// Mutable slot value.
    pub fn get_mut(&mut self, slot: usize) -> Option<&mut GoodsEntry> {
        self.slots.get_mut(slot).and_then(Option::as_mut)
    }

    /// Every occupied slot needs an unlock trigger before saving.
    pub fn validate(&self) -> Result<(), DocklandsError> {
        for (slot, entry) in self.slots.iter().enumerate() {
            if let Some(entry) = entry
                && entry.unlock.value() == 0
            {
                return Err(DocklandsError::UnassignedGood {
                    slot,
                    good: entry.good.to_string(),
                });
            }
        }
        Ok(())
    }

    /// Slots whose unlock trigger equals `trigger`, in grid order.
    pub fn slots_for_trigger(&self, trigger: Guid) -> Vec<usize> {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(slot, entry)| {
                entry
                    .as_ref()
                    .filter(|entry| entry.unlock == trigger)
                    .map(|_| slot)
            })
            .collect()
    }

    /// Level and trigger for a good at `slot`: those of the good there, else of
    /// the good before it, else `Common` and the first import trigger (45214).
    fn level_and_trigger(&self, slot: usize) -> (TradeLevel, Guid) {
        self.slots[..=slot]
            .iter()
            .rev()
            .flatten()
            .next()
            .map(|entry| (entry.level.clone(), entry.unlock))
            .unwrap_or((TradeLevel::Common, DEFAULT_GOODS_TRIGGER))
    }

    /// "Move left" (45164): the good changes places with its left neighbour and
    /// joins the trigger of that place.
    pub fn move_left(&mut self, slot: usize) -> bool {
        if slot == 0 || slot >= self.slots.len() {
            return false;
        }
        self.swap_places(slot, slot - 1)
    }

    /// "Move right" (45180).
    pub fn move_right(&mut self, slot: usize) -> bool {
        if slot + 1 >= self.slots.len() {
            return false;
        }
        self.swap_places(slot, slot + 1)
    }

    fn swap_places(&mut self, from: usize, to: usize) -> bool {
        let Some(unlock) = self.get(to).map(|entry| entry.unlock) else {
            return false;
        };
        let Some(moved) = self.get_mut(from) else {
            return false;
        };
        moved.unlock = unlock;
        self.slots.swap(from, to);
        true
    }

    /// "Remove" (45200): the goods after it move one place to the left.
    pub fn remove(&mut self, slot: usize) -> bool {
        if slot >= self.slots.len() || self.slots[slot].is_none() {
            return false;
        }
        for index in slot..self.slots.len() - 1 {
            self.slots[index] = self.slots[index + 1].take();
        }
        *self.slots.last_mut().expect("grid is non-empty") = None;
        true
    }

    /// "Insert..." (45236): the goods from `slot` on move one place to the right.
    /// Only possible while the last slot is empty.
    pub fn insert(&mut self, slot: usize, entry: GoodsEntry) -> bool {
        if slot >= self.slots.len() || self.slots[self.slots.len() - 1].is_some() {
            return false;
        }
        let last_occupied = self.slots.iter().rposition(Option::is_some);
        if let Some(last) = last_occupied
            && last >= slot
        {
            for index in (slot..=last).rev() {
                self.slots[index + 1] = self.slots[index].take();
            }
        }
        self.slots[slot] = Some(entry);
        true
    }
}

/// One `<Trades><Item>` good reference inside a trade level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TradeGoodRecord {
    /// Product GUID.
    pub good: Guid,
    /// Quality level.
    pub level: TradeLevel,
}

/// One `<TradeLevels><Item>`: an unlock trigger with the goods it unlocks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TradeLevelRecord {
    /// Unlock trigger definition GUID.
    pub unlock: Guid,
    /// Goods in XML order.
    pub trades: Vec<TradeGoodRecord>,
}

/// A full `<Traders><Item>` trader record (`SELECTTRADER` 69643).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraderRecord {
    /// `TraderName` GUID.
    pub guid: Guid,
    /// `TraderDesc` GUID text (raw; empty when absent).
    pub desc: String,
    /// `TraderIcon` game path (e.g. `data/modgraphics/icons/icon_trader_x.png`).
    pub icon: Option<String>,
    /// `TraderMoodImage` game path.
    pub mood_image: Option<String>,
    /// Trade levels in XML order.
    pub levels: Vec<TradeLevelRecord>,
}

/// Trader-list row (`UPDATEDOCKLANDS` 69752): `Name | GUID | Desc`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraderListRow {
    /// `TEXTFORID(TraderName)` shown in column 0.
    pub name: String,
    /// `TraderName` GUID shown in column 1.
    pub guid: Guid,
    /// Raw `TraderDesc` value shown in column 2 (the original showed the raw
    /// GUID here, not its translated text).
    pub desc: String,
    /// Translated description for display convenience.
    pub desc_text: String,
}

/// Trader header data returned by `SELECTTRADER` for the picture/name widgets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraderDisplay {
    /// Trader GUID.
    pub guid: Guid,
    /// `TEXTFORID(TraderName)`.
    pub name: String,
    /// Raw `TraderDesc` GUID text.
    pub desc: String,
    /// `TEXTFORID(TraderDesc)`.
    pub desc_text: String,
    /// `TraderIcon` value (if any).
    pub icon: Option<String>,
    /// Resolved `<ModTool>/modgraphics/<icon>` path (if the icon value is a
    /// safe relative path).
    pub icon_path: Option<PathBuf>,
    /// Whether [`TraderDisplay::icon_path`] exists on disk.
    pub icon_exists: bool,
    /// `TraderMoodImage` value (if any).
    pub mood_image: Option<String>,
}

/// Trigger-definition list row (`UPDATETRIGGERLIST` 69840):
/// `Name | GUID`, read from `<GUID> [ImportTrader_<name>].xml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggerListRow {
    /// Display name (text between `ImportTrader_` and `]`).
    pub name: String,
    /// GUID from the file-name prefix.
    pub guid: Guid,
    /// Workspace path.
    pub path: PathBuf,
}

/// The four trade-trigger condition types plus any other text found in a file.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TradeTriggerKind {
    /// `ConditionAlwaysTrue` (no player counter).
    AlwaysTrue,
    /// `ImportedGoodAmount`.
    ImportedGoodAmount,
    /// `ExportedGoodAmount`.
    ExportedGoodAmount,
    /// `ActiveTradeContracts`.
    ActiveTradeContracts,
    /// Any unsupported or unknown condition type.
    Other(String),
}

impl TradeTriggerKind {
    /// Classify the raw `PlayerCounter` / `$TRTYPE` text.
    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "AlwaysTrue" | "" => Self::AlwaysTrue,
            "ImportedGoodAmount" => Self::ImportedGoodAmount,
            "ExportedGoodAmount" => Self::ExportedGoodAmount,
            "ActiveTradeContracts" => Self::ActiveTradeContracts,
            other => Self::Other(other.to_owned()),
        }
    }

    /// Raw spelling (`AlwaysTrue` for [`TradeTriggerKind::AlwaysTrue`]).
    pub fn as_str(&self) -> &str {
        match self {
            Self::AlwaysTrue => "AlwaysTrue",
            Self::ImportedGoodAmount => "ImportedGoodAmount",
            Self::ExportedGoodAmount => "ExportedGoodAmount",
            Self::ActiveTradeContracts => "ActiveTradeContracts",
            Self::Other(value) => value,
        }
    }

    /// True for the four types the trade-trigger editor can save.
    pub fn is_supported(&self) -> bool {
        !matches!(self, Self::Other(_))
    }

    /// Only `ImportedGoodAmount` stores a `<Context>`.
    pub fn uses_context(&self) -> bool {
        matches!(self, Self::ImportedGoodAmount)
    }

    /// `AlwaysTrue` ignores the amount field.
    pub fn uses_amount(&self) -> bool {
        !matches!(self, Self::AlwaysTrue)
    }
}

/// Raw trigger condition data read by `TRIGGERINFO` (69586) and
/// `SETTRADETRIGGER` (51921).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TradeTriggerInfo {
    /// `PlayerCounter` text; `AlwaysTrue` when no `ConditionPlayerCounter`
    /// exists (the legacy default).
    pub type_name: String,
    /// Raw `CounterAmount` text (`""` when absent or not a player counter).
    pub amount: String,
    /// Raw `Context` text (`""` when absent or not a player counter).
    pub context: String,
}

impl Default for TradeTriggerInfo {
    fn default() -> Self {
        Self {
            type_name: "AlwaysTrue".to_owned(),
            amount: String::new(),
            context: String::new(),
        }
    }
}

impl TradeTriggerInfo {
    /// Parse a trigger definition document (`TRIGGERINFO`/`SETTRADETRIGGER`).
    ///
    /// The legacy lookup path is
    /// `//Trigger/TriggerCondition/Values/ConditionPlayerCounter`. The port
    /// searches any `TriggerCondition/Values/ConditionPlayerCounter` (the
    /// original also matched through `//Asset/Values/Trigger/...`) and reads
    /// `PlayerCounter`, `CounterAmount` and `Context` only when the
    /// `ConditionPlayerCounter` element exists, matching the nested `If` of
    /// `TRIGGERINFO`.
    pub fn from_document(document: &Document) -> Self {
        let Some(root) = document.root_element() else {
            return Self::default();
        };
        let Some(counter) = counter_node(document, root) else {
            return Self::default();
        };
        let Some(type_node) = document.child(counter, "PlayerCounter") else {
            return Self::default();
        };
        let type_name = document
            .text_content(type_node)
            .map(|text| text.trim().to_owned())
            .unwrap_or_default();
        let amount = document
            .child_text(counter, "CounterAmount")
            .map(|text| text.trim().to_owned())
            .unwrap_or_default();
        let context = document
            .child_text(counter, "Context")
            .map(|text| text.trim().to_owned())
            .unwrap_or_default();
        Self {
            type_name,
            amount,
            context,
        }
    }

    /// Typed classification of [`TradeTriggerInfo::type_name`].
    pub fn kind(&self) -> TradeTriggerKind {
        TradeTriggerKind::parse(&self.type_name)
    }

    /// Parsed integer amount, when the raw text is a non-negative integer.
    pub fn amount_u32(&self) -> Option<u32> {
        parse_u32_text(&self.amount)
    }

    /// Parsed context GUID, when present and numeric.
    pub fn context_guid(&self) -> Option<Guid> {
        parse_guid_text(&self.context)
    }
}

/// Data for the `$IPLAYERCOUNTER` / `$ICOUNTERAMOUNT` / `$ICONTEXT` /
/// `$ICONTEXTTEXT` widgets of the selected trigger-definition file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TradeTriggerEditor {
    /// Selected combo/dropdown text (`$IPLAYERCOUNTER`).
    pub type_name: String,
    /// `$ICOUNTERAMOUNT` text.
    pub amount: String,
    /// `$ICONTEXT` text.
    pub context: String,
    /// `$ICONTEXTTEXT` label (`TEXTFORID(context)`).
    pub context_text: String,
    /// `$ICOUNTERAMOUNT` enabled (`UPDATETRIGGERBUTTONS`).
    pub amount_enabled: bool,
    /// `$ICONTEXTTEXT` enabled (good/context selector).
    pub context_enabled: bool,
    /// `$LBLGOOD` enabled.
    pub good_label_enabled: bool,
}

impl Default for TradeTriggerEditor {
    fn default() -> Self {
        Self {
            type_name: "AlwaysTrue".to_owned(),
            amount: String::new(),
            context: String::new(),
            context_text: String::new(),
            amount_enabled: false,
            context_enabled: false,
            good_label_enabled: false,
        }
    }
}

impl TradeTriggerEditor {
    /// `true` when the editor holds one of the four supported types.
    pub fn is_supported(&self) -> bool {
        TradeTriggerKind::parse(&self.type_name).is_supported()
    }
}

/// Trade-upgrade rarity (`TradeContractFeature/TradeUpgrades/<rarity>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TradeRarity {
    /// Common.
    Common,
    /// Uncommon.
    Uncommon,
    /// Rare.
    Rare,
    /// Epic.
    Epic,
    /// Legendary.
    Legendary,
}

impl TradeRarity {
    /// Rows in the order of `$ARRRARITIES[4 - $T]` for UI rows `T = 0..4`
    /// (Legendary, Epic, Rare, Uncommon, Common).
    pub const UI_ORDER: [TradeRarity; TRADE_UPGRADE_ROWS] = [
        TradeRarity::Legendary,
        TradeRarity::Epic,
        TradeRarity::Rare,
        TradeRarity::Uncommon,
        TradeRarity::Common,
    ];

    /// XML element name.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Common => "Common",
            Self::Uncommon => "Uncommon",
            Self::Rare => "Rare",
            Self::Epic => "Epic",
            Self::Legendary => "Legendary",
        }
    }

    /// Index in [`TradeRarity::UI_ORDER`].
    pub fn ui_index(self) -> usize {
        Self::UI_ORDER
            .iter()
            .position(|rarity| *rarity == self)
            .unwrap_or(0)
    }
}

/// One trade-upgrade rarity row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TradeUpgrade {
    /// Rarity.
    pub rarity: TradeRarity,
    /// `<Factor>` text (`None` = element absent).
    pub factor: Option<String>,
    /// `<NeededAmount>` text (`None` = element absent).
    pub needed_amount: Option<String>,
    /// `<MaximumAllowedGoods>` text (`None` = element absent).
    pub maximum_allowed_goods: Option<String>,
}

/// The five trade-upgrade rows in UI order (`TRADELEVELS[$T][$Z]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TradeUpgrades {
    /// Rows in [`TradeRarity::UI_ORDER`] order.
    pub rows: [TradeUpgrade; TRADE_UPGRADE_ROWS],
}

impl Default for TradeUpgrades {
    fn default() -> Self {
        Self {
            rows: TradeRarity::UI_ORDER.map(|rarity| TradeUpgrade {
                rarity,
                factor: None,
                needed_amount: None,
                maximum_allowed_goods: None,
            }),
        }
    }
}

impl TradeUpgrades {
    /// Row for a rarity.
    pub fn get(&self, rarity: TradeRarity) -> &TradeUpgrade {
        &self.rows[rarity.ui_index()]
    }

    /// Mutable row for a rarity.
    pub fn get_mut(&mut self, rarity: TradeRarity) -> &mut TradeUpgrade {
        let index = rarity.ui_index();
        &mut self.rows[index]
    }
}

/// Module-limit grid (`ADDMODULES[module][row]`).
///
/// Rows 0..=3 are the export levels Legendary, Epic, Rare, Uncommon and are
/// written to `Dockland/AdditionalModuleLimitsPerExportLevel/<level>/ModuleType/
/// <module>/AdditionalAmount`; row 4 is the "Base" column and is written to
/// `ModuleOwner/ModuleLimits/<module>/Limit` (`SAVEDOCKLANDS` 69548).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleLimits {
    /// `values[module][row]`, module in [`MODULE_NAMES`] order, row in
    /// [`MODULE_ROW_NAMES`] order.
    pub values: [[u32; MODULE_ROWS]; MODULE_COUNT],
}

impl Default for ModuleLimits {
    fn default() -> Self {
        Self {
            values: [[0; MODULE_ROWS]; MODULE_COUNT],
        }
    }
}

impl ModuleLimits {
    /// Additional module amount for an export level row (0..=3).
    pub fn additional(&self, module: usize, row: usize) -> u32 {
        self.values
            .get(module)
            .and_then(|values| values.get(row))
            .copied()
            .unwrap_or(0)
    }

    /// Base module limit (row 4).
    pub fn base_limit(&self, module: usize) -> u32 {
        self.additional(module, MODULE_ROWS - 1)
    }

    /// Set an additional module amount (row 0..=3).
    pub fn set_additional(&mut self, module: usize, row: usize, value: u32) -> bool {
        if module < MODULE_COUNT && row < MODULE_EXPORT_LEVELS {
            self.values[module][row] = value;
            true
        } else {
            false
        }
    }

    /// Set the base module limit (row 4).
    pub fn set_base_limit(&mut self, module: usize, value: u32) -> bool {
        if module < MODULE_COUNT {
            self.values[module][MODULE_ROWS - 1] = value;
            true
        } else {
            false
        }
    }
}

/// Trade-route global settings (`$TRADEROUTEPROPERTIES[0..4]`,
/// `$IHARBOURRANGE`, `$TRADERREROLLCOSTBASE`, `$TRADERREROLLCOSTINCREASE`,
/// `$AUTOSHIPCARGO`). The nine-field order is the `ModTool/data` string order
/// written by `SAVETRADEROUTE` (59273) and read by `LOADTRADEROUTE` (59239).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TradeRouteSettings {
    /// `$TRADEROUTEPROPERTIES[0]`: Normal/Mail max and default transfer amount,
    /// also the cargo amount forced onto ships when `auto_adjust_ship_cargo`.
    pub max_good_transfer_amount_normal: u32,
    /// `$TRADEROUTEPROPERTIES[1]`: Normal/Mail max trade actions per station.
    pub max_trade_actions_per_station_normal: u32,
    /// `$TRADEROUTEPROPERTIES[2]`: Oil max and default transfer amount.
    pub max_good_transfer_amount_oil: u32,
    /// `$TRADEROUTEPROPERTIES[3]`: Oil max trade actions per station.
    pub max_trade_actions_per_station_oil: u32,
    /// `$TRADEROUTEPROPERTIES[4]`: Charter max transfer amount, ship stack
    /// limit, and charter stack limit.
    pub max_good_transfer_amount_charter: u32,
    /// `$IHARBOURRANGE`: `BuildingBaseTiles/HarbourConstructionAreaRadius`.
    pub harbour_construction_area_radius: u32,
    /// `$TRADERREROLLCOSTBASE`: `TraderItemRerollCosts`.
    pub trader_item_reroll_cost: u32,
    /// `$TRADERREROLLCOSTINCREASE`: `TraderItemRerollCostIncrease`.
    pub trader_item_reroll_cost_increase: u32,
    /// `$AUTOSHIPCARGO`: emit the ship `StackLimit` ModOps / save flag `"1"`.
    pub auto_adjust_ship_cargo: bool,
}

impl Default for TradeRouteSettings {
    fn default() -> Self {
        // `RESETGLOBALSETTINGS` (73540) plus the default
        // `$G_AUTOSHIPCARGO = 1` (39616) that checks the checkbox at creation
        // (61614).
        Self {
            max_good_transfer_amount_normal: 50,
            max_trade_actions_per_station_normal: 8,
            max_good_transfer_amount_oil: 400,
            max_trade_actions_per_station_oil: 1,
            max_good_transfer_amount_charter: 40,
            harbour_construction_area_radius: 28,
            trader_item_reroll_cost: 5000,
            trader_item_reroll_cost_increase: 5000,
            auto_adjust_ship_cargo: true,
        }
    }
}

impl TradeRouteSettings {
    /// The nine-field `;` string stored in `<ModTool><data>` (59273).
    pub fn to_data_string(&self) -> String {
        [
            self.max_good_transfer_amount_normal.to_string(),
            self.max_trade_actions_per_station_normal.to_string(),
            self.max_good_transfer_amount_oil.to_string(),
            self.max_trade_actions_per_station_oil.to_string(),
            self.max_good_transfer_amount_charter.to_string(),
            self.harbour_construction_area_radius.to_string(),
            self.trader_item_reroll_cost.to_string(),
            self.trader_item_reroll_cost_increase.to_string(),
            if self.auto_adjust_ship_cargo {
                "1"
            } else {
                "0"
            }
            .to_owned(),
        ]
        .join(";")
    }

    /// Parse the nine-field `;` string (`LOADTRADEROUTE` 59239).
    ///
    /// Unlike the original, an unexpected field count, a non-numeric value or
    /// a flag other than `0`/`1` is a structured error instead of "No saved
    /// settings found" or a silently unchecked box.
    pub fn from_data_string(data: &str) -> Result<Self, DocklandsError> {
        let fields: Vec<&str> = data.split(';').map(str::trim).collect();
        if fields.len() != 9 {
            return Err(DocklandsError::InvalidTradeRouteData {
                field: "ModTool/data".to_owned(),
                message: format!(
                    "expected 9 semicolon-separated fields, found {} in {data:?}",
                    fields.len()
                ),
            });
        }
        let number = |index: usize, name: &str| -> Result<u32, DocklandsError> {
            parse_u32_text(fields[index]).ok_or_else(|| DocklandsError::InvalidTradeRouteData {
                field: name.to_owned(),
                message: format!("{:?} is not an unsigned integer", fields[index]),
            })
        };
        let auto_adjust_ship_cargo = match fields[8] {
            "1" => true,
            "0" => false,
            other => {
                return Err(DocklandsError::InvalidTradeRouteData {
                    field: "auto_adjust_ship_cargo".to_owned(),
                    message: format!("{other:?} is not 0 or 1"),
                });
            }
        };
        Ok(Self {
            max_good_transfer_amount_normal: number(0, "max_good_transfer_amount_normal")?,
            max_trade_actions_per_station_normal: number(
                1,
                "max_trade_actions_per_station_normal",
            )?,
            max_good_transfer_amount_oil: number(2, "max_good_transfer_amount_oil")?,
            max_trade_actions_per_station_oil: number(3, "max_trade_actions_per_station_oil")?,
            max_good_transfer_amount_charter: number(4, "max_good_transfer_amount_charter")?,
            harbour_construction_area_radius: number(5, "harbour_construction_area_radius")?,
            trader_item_reroll_cost: number(6, "trader_item_reroll_cost")?,
            trader_item_reroll_cost_increase: number(7, "trader_item_reroll_cost_increase")?,
            auto_adjust_ship_cargo,
        })
    }
}

/// Configuration of the Docklands backend paths and settings.
///
/// `new(app_root)` mirrors the original `@ScriptDir` layout. Individual paths
/// can be overridden for tests or portable installs.
#[derive(Debug, Clone)]
pub struct DocklandsConfig {
    /// `@ScriptDir\EditorFiles\TradeContractFeature` (`$G_APPDIR\TradeContractFeature`).
    pub source_dir: PathBuf,
    /// `@ScriptDir\Temp\Docklands` (`$APPTEMP\Docklands`).
    pub workspace_dir: PathBuf,
    /// `@ScriptDir\EditorFiles` (for `_tTriggers/<guid>.xml`).
    pub editor_files_dir: PathBuf,
    /// `@ScriptDir\modgraphics` (trader icons resolved by `SELECTTRADER`).
    pub graphics_dir: PathBuf,
    /// `$G_BONUS_MOD_DOCKLANDS` (true → bonus trader source is used by default).
    pub bonus_mod_docklands: bool,
    /// `$G_GAME_LANGUAGE` (default `german`, as in the 5.55 script).
    pub game_language: GameLanguage,
    /// `$G_BASEGUID` (default 1,400,000,000).
    pub base_guid: u32,
    /// `$G_CREATE_RESET_TRIGGER`.
    pub create_reset_trigger: bool,
}

impl DocklandsConfig {
    /// Build the original `@ScriptDir` layout below `app_root`.
    pub fn new(app_root: impl AsRef<Path>) -> Self {
        let app_root = app_root.as_ref();
        Self {
            source_dir: app_root.join("EditorFiles").join("TradeContractFeature"),
            workspace_dir: app_root.join("Temp").join("Docklands"),
            editor_files_dir: app_root.join("EditorFiles"),
            graphics_dir: app_root.join("modgraphics"),
            bonus_mod_docklands: true,
            game_language: GameLanguage::new("german").unwrap_or_else(|_| GameLanguage::english()),
            base_guid: modtool_mods::DEFAULT_BASE_GUID,
            create_reset_trigger: false,
        }
    }

    /// Override the `EditorFiles/TradeContractFeature` source directory.
    pub fn with_source_dir(mut self, path: impl Into<PathBuf>) -> Self {
        self.source_dir = path.into();
        self
    }

    /// Override the scratch workspace directory.
    pub fn with_workspace_dir(mut self, path: impl Into<PathBuf>) -> Self {
        self.workspace_dir = path.into();
        self
    }

    /// Override the `EditorFiles` root used for the trigger state cache.
    pub fn with_editor_files_dir(mut self, path: impl Into<PathBuf>) -> Self {
        self.editor_files_dir = path.into();
        self
    }

    /// Override the `<ModTool>/modgraphics` root.
    pub fn with_graphics_dir(mut self, path: impl Into<PathBuf>) -> Self {
        self.graphics_dir = path.into();
        self
    }

    /// Set `$G_BONUS_MOD_DOCKLANDS`.
    pub fn with_bonus_mod_docklands(mut self, bonus: bool) -> Self {
        self.bonus_mod_docklands = bonus;
        self
    }

    /// Set `$G_GAME_LANGUAGE`.
    pub fn with_game_language(mut self, language: GameLanguage) -> Self {
        self.game_language = language;
        self
    }

    /// Set `$G_BASEGUID`.
    pub fn with_base_guid(mut self, base_guid: u32) -> Self {
        self.base_guid = base_guid;
        self
    }

    /// Set `$G_CREATE_RESET_TRIGGER`.
    pub fn with_reset_trigger(mut self, create: bool) -> Self {
        self.create_reset_trigger = create;
        self
    }

    /// Workspace path of the Dockland main asset.
    pub fn dockland_main_path(&self) -> PathBuf {
        self.workspace_dir.join(DOCKLAND_MAIN_FILE)
    }

    /// Workspace path of the working trade-contract file.
    pub fn trade_contract_path(&self) -> PathBuf {
        self.workspace_dir.join(TRADE_CONTRACT_FILE)
    }

    /// Workspace path of the generated dock unlock trigger.
    pub fn docklands_trigger_path(&self) -> PathBuf {
        self.workspace_dir.join(DOCKLANDS_TRIGGER_FILE)
    }

    /// Workspace path of `data/config/gui/texts_<language>.xml`.
    pub fn workspace_texts_path(&self) -> PathBuf {
        self.workspace_dir
            .join("data")
            .join("config")
            .join("gui")
            .join(self.game_language.text_file_name())
    }
}

// ---------------------------------------------------------------------------
// Time conversions: MINTOSEC / SECTOMIN
// ---------------------------------------------------------------------------

/// `MINTOSEC` (69376): minutes and seconds may be separated by any of
/// `: . - , ;` or a blank, a single number means minutes. 0 when there is no
/// number.
pub fn min_to_sec(input: &str) -> u64 {
    let mut parts = input
        .split([':', '.', ' ', '-', ',', ';'])
        .map(|part| crate::editors::autoit_int(part).max(0) as u64);
    let minutes = parts.next().unwrap_or(0);
    let seconds = parts.next().unwrap_or(0);
    minutes.saturating_mul(60).saturating_add(seconds)
}

/// Format seconds as `M:SS` (`SECTOMIN` 69385).
///
/// Returns `""` for zero, exactly like the legacy `If Int($INPUT) <= 0 Then
/// Return ""`; the caller renders that as an empty waiting-time field.
pub fn sec_to_min(seconds: u32) -> String {
    format_min_seconds(u64::from(seconds))
}

/// `SECTOMIN($VAL[1] / 1000)` for the millisecond `TraderTransferTime`
/// (`UPDATEDOCKLANDS` 69752).
///
/// The legacy division is a floating-point division followed by `Int()`, so
/// sub-second milliseconds are truncated (`ms_to_min_text(1_200_999)` ==
/// `"20:00"`). Zero/empty yields `""`.
pub fn ms_to_min_text(milliseconds: u64) -> String {
    format_min_seconds(milliseconds / 1000)
}

fn format_min_seconds(total_seconds: u64) -> String {
    if total_seconds == 0 {
        return String::new();
    }
    format!("{}:{:02}", total_seconds / 60, total_seconds % 60)
}

// ---------------------------------------------------------------------------
// Small parsing helpers
// ---------------------------------------------------------------------------

fn parse_u32_text(raw: &str) -> Option<u32> {
    let text = raw.trim();
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse::<u32>().ok()
}

fn parse_u64_text(raw: &str) -> Option<u64> {
    let text = raw.trim();
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse::<u64>().ok()
}

/// Lenient decimal GUID parse: trims whitespace and accepts leading zeros
/// (which the canonical writer removes), but rejects signs and non-digits.
fn parse_guid_text(raw: &str) -> Option<Guid> {
    let text = raw.trim();
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse::<u32>().ok().map(Guid::new)
}

fn parse_positive_guid_text(raw: &str) -> Option<Guid> {
    parse_guid_text(raw).filter(|guid| guid.value() > 0)
}

// ---------------------------------------------------------------------------
// Filesystem helpers
// ---------------------------------------------------------------------------

fn io_error(path: impl Into<PathBuf>, source: io::Error) -> DocklandsError {
    DocklandsError::Io {
        path: path.into(),
        source,
    }
}

fn edit_error(source: XmlError) -> DocklandsError {
    DocklandsError::InvalidData {
        context: "XML edit".to_owned(),
        message: source.to_string(),
    }
}

fn read_bytes(path: &Path) -> Result<Vec<u8>, DocklandsError> {
    fs::read(path).map_err(|source| {
        if source.kind() == io::ErrorKind::NotFound {
            DocklandsError::MissingFile(path.to_path_buf())
        } else {
            io_error(path, source)
        }
    })
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn unique_sibling(path: &Path, tag: &str) -> PathBuf {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "docklands".to_owned());
    let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let unique = format!(".{name}.{tag}-{}-{counter}", std::process::id());
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(unique),
        _ => PathBuf::from(unique),
    }
}

fn write_bytes_atomic(path: &Path, bytes: &[u8]) -> Result<(), DocklandsError> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|source| io_error(parent, source))?;
    }
    let temp = unique_sibling(path, "tmp");
    fs::write(&temp, bytes).map_err(|source| io_error(&temp, source))?;
    if let Err(source) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(io_error(path, source));
    }
    Ok(())
}

fn write_xml_atomic(path: &Path, document: &Document) -> Result<(), DocklandsError> {
    write_bytes_atomic(path, &document.to_bytes())
}

/// Recursively copy `source` into `destination`, creating directories.
/// `skip` receives the path relative to `source` with `/` separators.
/// Returns the number of copied files. Symbolic links are rejected.
fn copy_tree(
    source: &Path,
    destination: &Path,
    skip: &dyn Fn(&str) -> bool,
) -> Result<usize, DocklandsError> {
    copy_tree_inner(source, destination, "", skip)
}

fn copy_tree_inner(
    source: &Path,
    destination: &Path,
    relative: &str,
    skip: &dyn Fn(&str) -> bool,
) -> Result<usize, DocklandsError> {
    let metadata = fs::symlink_metadata(source).map_err(|error| {
        if error.kind() == io::ErrorKind::NotFound {
            DocklandsError::MissingFile(source.to_path_buf())
        } else {
            io_error(source, error)
        }
    })?;
    if metadata.file_type().is_symlink() {
        return Err(DocklandsError::InvalidData {
            context: source.display().to_string(),
            message: "symbolic links are not copied".to_owned(),
        });
    }
    if metadata.is_file() {
        if skip(relative) {
            return Ok(0);
        }
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent).map_err(|error| io_error(parent, error))?;
        }
        fs::copy(source, destination).map_err(|error| io_error(source, error))?;
        return Ok(1);
    }
    if !metadata.is_dir() {
        return Ok(0);
    }
    fs::create_dir_all(destination).map_err(|error| io_error(destination, error))?;
    let mut files = 0usize;
    let entries = fs::read_dir(source).map_err(|error| io_error(source, error))?;
    let mut entries: Vec<_> = entries
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| io_error(source, error))?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        let child = entry.path();
        let child_relative = if relative.is_empty() {
            name.clone()
        } else {
            format!("{relative}/{name}")
        };
        if skip(&child_relative) {
            continue;
        }
        files += copy_tree_inner(&child, &destination.join(&name), &child_relative, skip)?;
    }
    Ok(files)
}

fn remove_dir_if_exists(path: &Path) -> Result<(), DocklandsError> {
    match fs::remove_dir_all(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(io_error(path, error)),
    }
}

/// Sorted directory listing `(file name, path)` for regular files.
fn list_files(directory: &Path) -> Result<Vec<(String, PathBuf)>, DocklandsError> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(io_error(directory, error)),
    };
    let mut result = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| io_error(directory, error))?;
        let path = entry.path();
        if path.is_file() {
            result.push((entry.file_name().to_string_lossy().into_owned(), path));
        }
    }
    result.sort_by(|left, right| left.0.cmp(&right.0));
    Ok(result)
}

fn extension_is_xml(name: &str) -> bool {
    name.len() >= 4 && name[name.len() - 4..].eq_ignore_ascii_case(".xml")
}

fn contains_ascii_case_insensitive(text: &str, needle: &str) -> bool {
    text.to_ascii_lowercase()
        .contains(&needle.to_ascii_lowercase())
}

fn is_trigger_xml_name(name: &str) -> bool {
    extension_is_xml(name) && contains_ascii_case_insensitive(name, IMPORT_TRADER_MARKER)
}

/// Validate a plain file-name component used in package markers and mod
/// folder names. Rejects empty names, separators, drive prefixes, `.`/`..`
/// and control characters.
fn validate_plain_file_name(name: &str, require_xml: bool) -> Result<String, DocklandsError> {
    let name = name.trim();
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.contains('/')
        || name.contains('\\')
        || name.contains(':')
        || name.chars().any(char::is_control)
    {
        return Err(DocklandsError::UnsafeFileName(name.to_owned()));
    }
    if require_xml && !extension_is_xml(name) {
        return Err(DocklandsError::UnsafeFileName(name.to_owned()));
    }
    Ok(name.to_owned())
}

/// Join a safe relative path (using `/` or `\` separators) below `base`,
/// rejecting `..`, absolute paths and drive prefixes.
fn safe_join(base: &Path, relative: &str) -> Option<PathBuf> {
    let normalized = relative.replace('\\', "/");
    if normalized.is_empty() || normalized.starts_with('/') {
        return None;
    }
    let mut result = base.to_path_buf();
    for component in normalized.split('/') {
        if component.is_empty() || component == "." {
            continue;
        }
        if component == ".." || component.contains(':') {
            return None;
        }
        result.push(component);
    }
    Some(result)
}

// ---------------------------------------------------------------------------
// XML helpers that preserve untouched content
// ---------------------------------------------------------------------------

fn parse_xml_bytes(bytes: &[u8], path: &Path) -> Result<Document, DocklandsError> {
    let document = Document::parse_bytes(bytes).map_err(|source| DocklandsError::Xml {
        path: path.to_path_buf(),
        source,
    })?;
    if !document.is_well_formed() {
        let details = document
            .diagnostics()
            .iter()
            .map(|diagnostic| format!("{diagnostic:?}"))
            .collect::<Vec<_>>()
            .join("; ");
        return Err(DocklandsError::MalformedXml {
            path: path.to_path_buf(),
            details,
        });
    }
    Ok(document)
}

fn read_xml_file(path: &Path) -> Result<Document, DocklandsError> {
    let bytes = read_bytes(path)?;
    parse_xml_bytes(&bytes, path)
}

fn modops_root(document: &Document, path: &Path) -> Result<NodeId, DocklandsError> {
    let root = document
        .root_element()
        .ok_or_else(|| DocklandsError::MissingNode {
            element: "ModOps".to_owned(),
            context: path.display().to_string(),
        })?;
    if document.name(root) != Some("ModOps") {
        return Err(DocklandsError::MissingNode {
            element: "ModOps".to_owned(),
            context: format!(
                "{} (found {:?})",
                path.display(),
                document.name(root).unwrap_or("")
            ),
        });
    }
    Ok(root)
}

fn element_depth(document: &Document, node: NodeId) -> usize {
    let mut depth = 0usize;
    for ancestor in document.ancestors(node) {
        if document.node_kind(ancestor) == Some(NodeKind::Element) {
            depth += 1;
        }
    }
    depth
}

fn indent_for(depth: usize) -> String {
    "  ".repeat(depth)
}

/// Append a detached node below `parent` with deterministic 2-space
/// indentation, matching the layout of the shipped Docklands files.
///
/// Untouched existing whitespace is preserved; only the newline/indent text
/// nodes around the new child are created. The parent may be empty, compact or
/// already pretty-printed.
fn append_pretty_child(
    document: &mut Document,
    parent: NodeId,
    child: NodeId,
) -> Result<(), XmlError> {
    let parent_depth = element_depth(document, parent);
    let child_indent = indent_for(parent_depth + 1);
    let parent_indent = indent_for(parent_depth);
    let has_trailing_whitespace = document.last_child(parent).is_some_and(|last| {
        document.node_kind(last) == Some(NodeKind::Text)
            && document
                .text_content(last)
                .is_some_and(|text| text.contains('\n') && text.chars().all(char::is_whitespace))
    });
    if !has_trailing_whitespace {
        document.append_text(parent, &format!("\n{child_indent}"))?;
    }
    document.append_child(parent, child)?;
    document.append_text(parent, &format!("\n{parent_indent}"))?;
    Ok(())
}

fn append_pretty_element(
    document: &mut Document,
    parent: NodeId,
    name: &str,
    value: &str,
) -> Result<NodeId, XmlError> {
    let child = document.new_element(name)?;
    if !value.is_empty() {
        document.set_text_content(child, value)?;
    }
    append_pretty_child(document, parent, child)?;
    Ok(child)
}

fn clear_children(document: &mut Document, parent: NodeId) -> Result<(), XmlError> {
    let children: Vec<NodeId> = document.children(parent).collect();
    for child in children {
        document.remove(child)?;
    }
    Ok(())
}

/// Find or create the direct-child chain `segments` starting at `start`.
fn ensure_path(
    document: &mut Document,
    start: NodeId,
    segments: &[&str],
) -> Result<NodeId, XmlError> {
    let mut current = start;
    for segment in segments {
        current = match document.child(current, segment) {
            Some(existing) => existing,
            None => {
                let created = document.new_element(segment)?;
                append_pretty_child(document, current, created)?;
                created
            }
        };
    }
    Ok(current)
}

/// Set the text of a unique direct child, creating it when missing and
/// dropping duplicate scalar children so a save never accumulates them.
/// Returns `(changed_or_created, removed_duplicates)`.
fn set_unique_child_text(
    document: &mut Document,
    parent: NodeId,
    name: &str,
    value: &str,
) -> Result<(bool, usize), XmlError> {
    let nodes: Vec<NodeId> = document.children_named(parent, name).collect();
    if nodes.is_empty() {
        append_pretty_element(document, parent, name, value)?;
        return Ok((true, 0));
    }
    let first = nodes[0];
    let current = document.text_content(first).map(|text| text.into_owned());
    let mut changed = false;
    if current.as_deref() != Some(value) {
        document.set_text_content(first, value)?;
        changed = true;
    }
    let mut removed = 0usize;
    for duplicate in nodes.into_iter().skip(1) {
        document.remove(duplicate)?;
        removed += 1;
    }
    Ok((changed, removed))
}

fn remove_children_named(
    document: &mut Document,
    parent: NodeId,
    name: &str,
) -> Result<usize, XmlError> {
    let nodes: Vec<NodeId> = document.children_named(parent, name).collect();
    let count = nodes.len();
    for node in nodes {
        document.remove(node)?;
    }
    Ok(count)
}

fn child_text_trimmed(document: &Document, parent: NodeId, name: &str) -> Option<String> {
    document
        .child_text(parent, name)
        .map(|text| text.trim().to_owned())
}

fn sanitize_comment_text(raw: &str) -> String {
    let mut text: String = raw
        .chars()
        .map(|character| match character {
            '\r' | '\n' | '\t' => ' ',
            c if (c as u32) < 0x20 => ' ',
            c => c,
        })
        .collect();
    while text.contains("--") {
        text = text.replace("--", "- -");
    }
    // An XML comment must not end with '-'; drop trailing hyphens rather than
    // appending a space that `trim_end` would remove again.
    while text.ends_with('-') {
        text.pop();
    }
    text.trim_end().to_owned()
}

fn append_comment_child(
    document: &mut Document,
    parent: NodeId,
    text: &str,
) -> Result<NodeId, XmlError> {
    let comment = document.new_comment(&sanitize_comment_text(text))?;
    append_pretty_child(document, parent, comment)?;
    Ok(comment)
}

// ---------------------------------------------------------------------------
// Trigger helpers (SETTRADETRIGGER, TRIGGERINFO, trigger file resolution)
// ---------------------------------------------------------------------------

/// Default Docklands unlock trigger state set by `RESTOREDOCKLANDS`
/// population mode, population `15000002`, unhide amount 1 and
/// unlock amount 250. Matches the shipped `DocklandsTrigger.xml` and
/// `EditorFiles/_tTriggers/601470.xml`.
pub fn default_docklands_trigger_state() -> TriggerState {
    TriggerState {
        mode: TriggerMode::Population,
        unhide_object: TriggerTarget::EMPTY,
        unlock_object: TriggerTarget::EMPTY,
        unhide_population: TriggerTarget::with_amount(
            DOCKLANDS_POPULATION_GUID,
            DOCKLANDS_UNHIDE_AMOUNT,
        ),
        unlock_population: TriggerTarget::with_amount(
            DOCKLANDS_POPULATION_GUID,
            DOCKLANDS_UNLOCK_AMOUNT,
        ),
    }
}

/// `_GETDOCKLANDSSOURCEFILE` (69882): the trader source copied by
/// `RESTORETRADERS` and `CBBONUSMODS`.
pub fn source_file_path(config: &DocklandsConfig) -> PathBuf {
    let name = if config.bonus_mod_docklands {
        TRADE_CONTRACT_BONUS_FILE
    } else {
        TRADE_CONTRACT_FILE
    };
    config.source_dir.join(name)
}

/// Find the `ConditionPlayerCounter` element of the first trigger condition.
///
/// The legacy XPath was `//Trigger/TriggerCondition/Values/
/// ConditionPlayerCounter`; `SETTRADETRIGGER` additionally
/// prefixed `Asset/Values`. The port accepts the canonical
/// `TriggerCondition/Values/ConditionPlayerCounter` path and falls back to any
/// descendant for older/modded layouts.
fn counter_node(document: &Document, root: NodeId) -> Option<NodeId> {
    for condition in document.descendants_named(root, "TriggerCondition") {
        if let Some(node) = document.find_path(condition, &["Values", "ConditionPlayerCounter"]) {
            return Some(node);
        }
    }
    document
        .descendants_named(root, "ConditionPlayerCounter")
        .next()
}

/// `TRIGGERINFO`/`SETTRADETRIGGER`: read a trigger definition file into a
/// [`TradeTriggerInfo`].
///
/// Missing files are an error here; the controller's save path treats a
/// missing trigger file as the legacy `AlwaysTrue` default with a warning.
pub fn trade_trigger_info_from_file(path: &Path) -> Result<TradeTriggerInfo, DocklandsError> {
    let document = read_xml_file(path)?;
    Ok(TradeTriggerInfo::from_document(&document))
}

/// Parse a trigger-definition file name `<GUID> [ImportTrader_<name>].xml`.
/// Returns the GUID and the display name, or `None` for any other name.
fn parse_trigger_filename(name: &str) -> Option<(Guid, String)> {
    if !extension_is_xml(name) {
        return None;
    }
    let stem = &name[..name.len() - 4];
    let (guid_text, rest) = stem.split_once(' ')?;
    let guid = parse_positive_guid_text(guid_text)?;
    let inner = rest.trim().strip_prefix('[')?.strip_suffix(']')?;
    let display = inner.strip_prefix(IMPORT_TRADER_MARKER)?;
    Some((guid, display.to_owned()))
}

/// Build the file name used for a new trigger definition
/// (`SAVENEWTRADETRIGGER` 69335: `<GUID> [ImportTrader_<clean name>].xml`).
fn trade_trigger_file_name(guid: Guid, clean_name: &str) -> String {
    format!("{guid} [{IMPORT_TRADER_MARKER}{clean_name}].xml")
}

/// `UPDATETRIGGERLIST` (69840): scan `*ImportTrader*.xml`, parse the
/// name prefix, validate that each file parses, and report duplicates.
fn scan_trigger_list(
    directory: &Path,
) -> Result<(Vec<TriggerListRow>, Vec<String>), DocklandsError> {
    let mut rows = Vec::new();
    let mut warnings = Vec::new();
    let mut by_guid: BTreeMap<Guid, Vec<String>> = BTreeMap::new();
    for (name, path) in list_files(directory)? {
        if !is_trigger_xml_name(&name) {
            continue;
        }
        let Some((guid, display_name)) = parse_trigger_filename(&name) else {
            warnings.push(format!(
                "trigger file {name:?} does not match '<GUID> [ImportTrader_<name>].xml'; skipped"
            ));
            continue;
        };
        if let Err(error) = read_xml_file(&path) {
            warnings.push(format!(
                "trigger file {name:?} could not be parsed: {error}"
            ));
        }
        by_guid.entry(guid).or_default().push(name);
        rows.push(TriggerListRow {
            name: display_name,
            guid,
            path,
        });
    }
    for (guid, files) in &by_guid {
        if files.len() > 1 {
            warnings.push(format!(
                "trigger GUID {guid} has multiple definition files: {}",
                files.join(", ")
            ));
        }
    }
    Ok((rows, warnings))
}

/// Resolve a trigger definition file by *exact* GUID.
///
/// Fixes `FILEFULLNAME($dir & $GUID & "*.xml")`: only
/// `<GUID> [ImportTrader_...].xml` files match, the GUID must be the complete
/// file-name prefix token, and multiple matches are reported instead of
/// silently picking the first one.
fn trigger_path_for_guid(directory: &Path, guid: Guid) -> Result<PathBuf, DocklandsError> {
    let mut matches = Vec::new();
    for (name, path) in list_files(directory)? {
        if !is_trigger_xml_name(&name) {
            continue;
        }
        if let Some((file_guid, _)) = parse_trigger_filename(&name)
            && file_guid == guid
        {
            matches.push((name, path));
        }
    }
    match matches.len() {
        0 => Err(DocklandsError::TriggerNotFound {
            guid: guid.to_string(),
        }),
        1 => Ok(matches.remove(0).1),
        _ => Err(DocklandsError::DuplicateTrigger {
            guid: guid.to_string(),
            files: matches.into_iter().map(|(name, _)| name).collect(),
        }),
    }
}

/// Locate the `1620000105 *` template copied by `SAVENEWTRADETRIGGER`.
fn trigger_template_path(directory: &Path) -> Result<PathBuf, DocklandsError> {
    let prefix = format!("{NEW_TRADE_TRIGGER_TEMPLATE_GUID} ");
    let mut matches: Vec<(String, PathBuf)> = list_files(directory)?
        .into_iter()
        .filter(|(name, _)| name.starts_with(&prefix) && is_trigger_xml_name(name))
        .collect();
    match matches.len() {
        0 => Err(DocklandsError::MissingFile(
            directory.join(format!("{prefix}*{IMPORT_TRADER_MARKER}*.xml")),
        )),
        1 => Ok(matches.remove(0).1),
        _ => {
            // Deterministic choice: the shipped template is
            // `1620000105 [ImportTrader_Trigger_Unlock0].xml`; if several
            // candidates exist, prefer the stable sorted first one.
            matches.sort_by(|left, right| left.0.cmp(&right.0));
            Ok(matches.remove(0).1)
        }
    }
}

// ---------------------------------------------------------------------------
// Trade-contract reading (trader list, trader records, transfer time,
// trade upgrades)
// ---------------------------------------------------------------------------

fn trade_feature_node(document: &Document, path: &Path) -> Result<NodeId, DocklandsError> {
    let root = modops_root(document, path)?;
    document
        .descendants_named(root, "TradeContractFeature")
        .next()
        .ok_or_else(|| DocklandsError::MissingNode {
            element: "TradeContractFeature".to_owned(),
            context: path.display().to_string(),
        })
}

struct RawTraderRow {
    guid: Guid,
    desc: String,
}

struct TraderListScan {
    rows: Vec<RawTraderRow>,
    warnings: Vec<String>,
    duplicates: BTreeSet<Guid>,
}

/// Lenient trader list scan (`UPDATEDOCKLANDS` 69752).
///
/// A malformed row is skipped with a warning; the list is never truncated at
/// the first malformed trader (the original `ExitLoop` on a missing
/// `TraderDesc` hid every later trader). Duplicate trader GUIDs are reported
/// and later make editing/saving that GUID fail explicitly.
fn scan_trader_list(document: &Document, path: &Path) -> Result<TraderListScan, DocklandsError> {
    let feature = trade_feature_node(document, path)?;
    let mut scan = TraderListScan {
        rows: Vec::new(),
        warnings: Vec::new(),
        duplicates: BTreeSet::new(),
    };
    let Some(traders) = document.child(feature, "Traders") else {
        scan.warnings
            .push("TradeContractFeature has no <Traders> element".to_owned());
        return Ok(scan);
    };
    let mut seen: BTreeMap<Guid, usize> = BTreeMap::new();
    for (index, item) in document.children_named(traders, "Item").enumerate() {
        let position = index + 1;
        let name_text = child_text_trimmed(document, item, "TraderName");
        let Some(guid) = name_text.as_deref().and_then(parse_positive_guid_text) else {
            scan.warnings.push(format!(
                "Traders/Item[{position}] has no valid <TraderName>; skipped (value {:?})",
                name_text.unwrap_or_default()
            ));
            continue;
        };
        let desc = child_text_trimmed(document, item, "TraderDesc").unwrap_or_default();
        if desc.is_empty() {
            scan.warnings.push(format!(
                "trader {guid} (Traders/Item[{position}]) has no <TraderDesc>; column 2 is empty"
            ));
        }
        if let Some(first) = seen.get(&guid) {
            scan.duplicates.insert(guid);
            scan.warnings.push(format!(
                "trader GUID {guid} occurs at Traders/Item[{first}] and Traders/Item[{position}]"
            ));
        } else {
            seen.insert(guid, position);
        }
        scan.rows.push(RawTraderRow { guid, desc });
    }
    Ok(scan)
}

/// Strict single-trader read (`SELECTTRADER` 69643).
///
/// Returns the typed record plus non-fatal warnings. Missing/invalid unlock
/// or good GUIDs, duplicate goods and more than 20 goods are hard errors: the
/// legacy reader would reuse a stale `$UNLOCK`, display duplicate slots or
/// silently drop goods beyond slot 19 when saving.
fn read_trader_record(
    document: &Document,
    path: &Path,
    guid: Guid,
) -> Result<(TraderRecord, Vec<String>), DocklandsError> {
    let feature = trade_feature_node(document, path)?;
    let traders =
        document
            .child(feature, "Traders")
            .ok_or_else(|| DocklandsError::MissingNode {
                element: "Traders".to_owned(),
                context: format!("TradeContractFeature ({})", path.display()),
            })?;
    let matching: Vec<NodeId> = document
        .children_named(traders, "Item")
        .filter(|item| {
            child_text_trimmed(document, *item, "TraderName")
                .as_deref()
                .and_then(parse_positive_guid_text)
                == Some(guid)
        })
        .collect();
    let item = match matching.as_slice() {
        [] => {
            return Err(DocklandsError::TraderNotFound {
                guid: guid.to_string(),
            });
        }
        [single] => *single,
        _ => {
            return Err(DocklandsError::DuplicateTrader {
                guid: guid.to_string(),
            });
        }
    };
    let mut warnings = Vec::new();
    let desc = child_text_trimmed(document, item, "TraderDesc").unwrap_or_default();
    let icon = child_text_trimmed(document, item, "TraderIcon").filter(|text| !text.is_empty());
    let mood_image =
        child_text_trimmed(document, item, "TraderMoodImage").filter(|text| !text.is_empty());
    let mut levels = Vec::new();
    let mut good_count = 0usize;
    if let Some(trade_levels) = document.child(item, "TradeLevels") {
        for (level_index, level_item) in document.children_named(trade_levels, "Item").enumerate() {
            let position = level_index + 1;
            let unlock_text = child_text_trimmed(document, level_item, "Unlock");
            let Some(unlock) = unlock_text.as_deref().and_then(parse_positive_guid_text) else {
                return Err(DocklandsError::InvalidData {
                    context: format!("trader {guid} TradeLevels/Item[{position}]/Unlock"),
                    message: format!(
                        "expected a positive GUID, found {:?}",
                        unlock_text.unwrap_or_default()
                    ),
                });
            };
            let mut trades = Vec::new();
            if let Some(trades_node) = document.child(level_item, "Trades") {
                for (trade_index, trade_item) in
                    document.children_named(trades_node, "Item").enumerate()
                {
                    let trade_position = trade_index + 1;
                    let good_text = child_text_trimmed(document, trade_item, "Good");
                    let Some(good) = good_text.as_deref().and_then(parse_positive_guid_text) else {
                        return Err(DocklandsError::InvalidData {
                            context: format!(
                                "trader {guid} TradeLevels/Item[{position}]/Trades/Item[{trade_position}]/Good"
                            ),
                            message: format!(
                                "expected a positive GUID, found {:?}",
                                good_text.unwrap_or_default()
                            ),
                        });
                    };
                    good_count += 1;
                    if good_count > MAX_GOODS_PER_TRADER {
                        return Err(DocklandsError::GoodsOverflow {
                            trader: guid.to_string(),
                            count: good_count,
                            max: MAX_GOODS_PER_TRADER,
                        });
                    }
                    let level = child_text_trimmed(document, trade_item, "Level")
                        .map(|text| TradeLevel::parse(&text))
                        .unwrap_or(TradeLevel::Common);
                    trades.push(TradeGoodRecord { good, level });
                }
            } else {
                warnings.push(format!(
                    "trader {guid} TradeLevels/Item[{position}] has no <Trades> element"
                ));
            }
            levels.push(TradeLevelRecord { unlock, trades });
        }
    } else {
        warnings.push(format!("trader {guid} has no <TradeLevels> element"));
    }
    Ok((
        TraderRecord {
            guid,
            desc,
            icon,
            mood_image,
            levels,
        },
        warnings,
    ))
}

fn read_transfer_time(document: &Document, feature: NodeId) -> (String, Vec<String>) {
    let mut warnings = Vec::new();
    match child_text_trimmed(document, feature, "TraderTransferTime") {
        Some(raw) => match parse_u64_text(&raw) {
            Some(milliseconds) => (ms_to_min_text(milliseconds), warnings),
            None => {
                warnings.push(format!(
                    "TraderTransferTime {raw:?} is not an unsigned integer; waiting time left empty"
                ));
                (String::new(), warnings)
            }
        },
        None => {
            warnings.push(
                "TradeContractFeature has no <TraderTransferTime>; waiting time left empty"
                    .to_owned(),
            );
            (String::new(), warnings)
        }
    }
}

fn read_trade_upgrades(document: &Document, feature: NodeId) -> (TradeUpgrades, Vec<String>) {
    let mut upgrades = TradeUpgrades::default();
    let mut warnings = Vec::new();
    let Some(node) = document.child(feature, "TradeUpgrades") else {
        warnings.push("TradeContractFeature has no <TradeUpgrades> element".to_owned());
        return (upgrades, warnings);
    };
    for rarity in TradeRarity::UI_ORDER {
        let row = upgrades.get_mut(rarity);
        let Some(rarity_node) = document.child(node, rarity.as_str()) else {
            continue;
        };
        let read = |field: &str| -> Option<String> {
            child_text_trimmed(document, rarity_node, field).filter(|text| !text.is_empty())
        };
        row.factor = read("Factor");
        row.needed_amount = read("NeededAmount");
        row.maximum_allowed_goods = read("MaximumAllowedGoods");
    }
    (upgrades, warnings)
}

fn normalize_factor_text(field: &str, raw: &str) -> Result<Option<String>, DocklandsError> {
    let text = raw.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let reject = |reason: &str| DocklandsError::InvalidTradeUpgrade {
        field: field.to_owned(),
        value: raw.to_owned(),
        reason: reason.to_owned(),
    };
    let normalized = text.replace(',', ".");
    if normalized.contains('.') {
        let mut parts = normalized.split('.');
        let whole = parts.next().unwrap_or("");
        let fraction = parts.next().unwrap_or("");
        if parts.next().is_some() {
            return Err(reject("more than one decimal separator"));
        }
        if whole.is_empty() && fraction.is_empty() {
            return Err(reject("no digits"));
        }
        if !whole.bytes().all(|byte| byte.is_ascii_digit())
            || !fraction.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Err(reject("expected a non-negative decimal number"));
        }
        if fraction.is_empty() {
            return Err(reject("missing digits after the decimal separator"));
        }
        if whole.is_empty() {
            Ok(Some(format!("0.{fraction}")))
        } else {
            Ok(Some(normalized))
        }
    } else {
        if !normalized.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(reject("expected a non-negative decimal number"));
        }
        Ok(Some(normalized))
    }
}

fn normalize_integer_text(
    field: &str,
    raw: &str,
    allow_negative: bool,
) -> Result<Option<String>, DocklandsError> {
    let text = raw.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let reject = |reason: &str| DocklandsError::InvalidTradeUpgrade {
        field: field.to_owned(),
        value: raw.to_owned(),
        reason: reason.to_owned(),
    };
    let value: i64 = text.parse().map_err(|_| reject("expected an integer"))?;
    if value < 0 && !allow_negative {
        return Err(reject("expected a non-negative integer"));
    }
    Ok(Some(value.to_string()))
}

/// Apply `SAVEDOCKLANDS`' trade-upgrade updates to the
/// trade-contract document.
///
/// * `Factor` and `NeededAmount` come from the two editable UI columns;
///   `MaximumAllowedGoods` is read at load time and written back unchanged
///   (the original read it into an invisible third control and never wrote
///   it, so the XML value survived; the port makes that explicit).
/// * Empty values remove the element, like `StringLen($CVAL)` false did.
/// * Factors accept a decimal comma and are written with `.`; integers are
///   validated instead of being copied verbatim.
fn apply_trade_upgrades(
    document: &mut Document,
    path: &Path,
    upgrades: &TradeUpgrades,
) -> Result<usize, DocklandsError> {
    // Validate every value before editing anything (all-or-nothing write).
    let mut normalized: Vec<(TradeRarity, [Option<String>; 3])> = Vec::new();
    for row in &upgrades.rows {
        let factor = match &row.factor {
            Some(raw) => normalize_factor_text("Factor", raw)?,
            None => None,
        };
        let needed = match &row.needed_amount {
            Some(raw) => normalize_integer_text("NeededAmount", raw, false)?,
            None => None,
        };
        let maximum = match &row.maximum_allowed_goods {
            Some(raw) => normalize_integer_text("MaximumAllowedGoods", raw, true)?,
            None => None,
        };
        normalized.push((row.rarity, [factor, needed, maximum]));
    }
    let feature = trade_feature_node(document, path)?;
    let any_value = normalized
        .iter()
        .any(|(_, values)| values.iter().any(Option::is_some));
    let upgrades_node = match document.child(feature, "TradeUpgrades") {
        Some(node) => node,
        None => {
            if !any_value {
                return Ok(0);
            }
            let node = document.new_element("TradeUpgrades").map_err(edit_error)?;
            append_pretty_child(document, feature, node).map_err(edit_error)?;
            node
        }
    };
    let mut written = 0usize;
    for (rarity, values) in normalized {
        let rarity_node = match document.child(upgrades_node, rarity.as_str()) {
            Some(node) => node,
            None => {
                if values.iter().all(Option::is_none) {
                    continue;
                }
                let node = document.new_element(rarity.as_str()).map_err(edit_error)?;
                append_pretty_child(document, upgrades_node, node).map_err(edit_error)?;
                node
            }
        };
        for (field, value) in ["Factor", "NeededAmount", "MaximumAllowedGoods"]
            .into_iter()
            .zip(values)
        {
            match value {
                Some(value) => {
                    let (changed, removed) =
                        set_unique_child_text(document, rarity_node, field, &value)
                            .map_err(edit_error)?;
                    if changed {
                        written += 1;
                    }
                    written += removed;
                }
                None => {
                    written +=
                        remove_children_named(document, rarity_node, field).map_err(edit_error)?;
                }
            }
        }
    }
    Ok(written)
}

// ---------------------------------------------------------------------------
// Module limits (UPDATEDOCKLANDS / SAVEDOCKLANDS)
// ---------------------------------------------------------------------------

fn dockland_node(document: &Document, path: &Path) -> Result<NodeId, DocklandsError> {
    let root = modops_root(document, path)?;
    document
        .descendants_named(root, "Dockland")
        .next()
        .ok_or_else(|| DocklandsError::MissingNode {
            element: "Dockland".to_owned(),
            context: path.display().to_string(),
        })
}

/// Read `ADDMODULES[module][row]` from the Dockland main asset
/// (`UPDATEDOCKLANDS` 69752).
fn read_module_limits(
    document: &Document,
    path: &Path,
) -> Result<(ModuleLimits, Vec<String>), DocklandsError> {
    let root = modops_root(document, path)?;
    let dockland = dockland_node(document, path)?;
    let mut limits = ModuleLimits::default();
    let mut warnings = Vec::new();
    for module in 0..MODULE_COUNT {
        let module_name = MODULE_NAMES[module];
        for row in 0..MODULE_EXPORT_LEVELS {
            let quality = ADDITIONAL_LIMIT_QUALITIES[row];
            let amount_path = [
                "AdditionalModuleLimitsPerExportLevel",
                quality,
                "ModuleType",
                module_name,
                "AdditionalAmount",
            ];
            if let Some(node) = document.find_path(dockland, &amount_path) {
                let raw = document
                    .text_content(node)
                    .map(|text| text.trim().to_owned())
                    .unwrap_or_default();
                match parse_u32_text(&raw) {
                    Some(value) => limits.values[module][row] = value,
                    None => {
                        warnings.push(format!(
                            "AdditionalModuleLimitsPerExportLevel/{quality}/ModuleType/{module_name}/AdditionalAmount {raw:?} is not an unsigned integer; using 0"
                        ));
                    }
                }
            }
            // Missing branches default to 0, exactly as UPDATEDOCKLANDS set
            // every empty input to 0.
        }
        let base_path = ["ModuleLimits", module_name, "Limit"];
        match document
            .descendants_named(root, "ModuleOwner")
            .next()
            .and_then(|owner| document.find_path(owner, &base_path))
        {
            Some(node) => {
                let raw = document
                    .text_content(node)
                    .map(|text| text.trim().to_owned())
                    .unwrap_or_default();
                match parse_u32_text(&raw) {
                    Some(value) => limits.values[module][MODULE_ROWS - 1] = value,
                    None => warnings.push(format!(
                        "ModuleOwner/ModuleLimits/{module_name}/Limit {raw:?} is not an unsigned integer; using 0"
                    )),
                }
            }
            None => warnings.push(format!(
                "ModuleOwner/ModuleLimits/{module_name}/Limit is missing; base limit defaults to 0"
            )),
        }
    }
    Ok((limits, warnings))
}

/// Apply `SAVEDOCKLANDS`' module updates to the Dockland main
/// document. Returns the number of changed/created/removed nodes.
///
/// Existing `<AdditionalAmount>` / `<Limit>` nodes are updated in place even
/// for zero; a missing module branch is created only when a non-zero value is
/// set, so the shipped `601470` does not gain empty Uncommon/Item and
/// Uncommon/Repair branches merely by being saved.
fn apply_module_limits(
    document: &mut Document,
    path: &Path,
    limits: &ModuleLimits,
) -> Result<usize, DocklandsError> {
    let root = modops_root(document, path)?;
    let dockland = document
        .descendants_named(root, "Dockland")
        .next()
        .ok_or_else(|| DocklandsError::MissingNode {
            element: "Dockland".to_owned(),
            context: path.display().to_string(),
        })?;
    let mut written = 0usize;
    for module in 0..MODULE_COUNT {
        let module_name = MODULE_NAMES[module];
        for row in 0..MODULE_EXPORT_LEVELS {
            let quality = ADDITIONAL_LIMIT_QUALITIES[row];
            let value = limits.values[module][row];
            let module_path = [
                "AdditionalModuleLimitsPerExportLevel",
                quality,
                "ModuleType",
                module_name,
            ];
            match document.find_path(dockland, &module_path) {
                Some(module_node) => {
                    let (changed, removed) = set_unique_child_text(
                        document,
                        module_node,
                        "AdditionalAmount",
                        &value.to_string(),
                    )
                    .map_err(edit_error)?;
                    if changed {
                        written += 1;
                    }
                    written += removed;
                }
                None if value == 0 => {}
                None => {
                    let module_node =
                        ensure_path(document, dockland, &module_path).map_err(edit_error)?;
                    append_pretty_element(
                        document,
                        module_node,
                        "AdditionalAmount",
                        &value.to_string(),
                    )
                    .map_err(edit_error)?;
                    written += 1;
                }
            }
        }
    }
    let module_owner = document.descendants_named(root, "ModuleOwner").next();
    let any_base_value = (0..MODULE_COUNT).any(|module| limits.values[module][MODULE_ROWS - 1] > 0);
    match module_owner {
        Some(owner) => {
            for module in 0..MODULE_COUNT {
                let module_name = MODULE_NAMES[module];
                let value = limits.values[module][MODULE_ROWS - 1];
                let module_path = ["ModuleLimits", module_name];
                match document.find_path(owner, &module_path) {
                    Some(module_node) => {
                        let (changed, removed) = set_unique_child_text(
                            document,
                            module_node,
                            "Limit",
                            &value.to_string(),
                        )
                        .map_err(edit_error)?;
                        if changed {
                            written += 1;
                        }
                        written += removed;
                    }
                    None if value == 0 => {}
                    None => {
                        let module_node =
                            ensure_path(document, owner, &module_path).map_err(edit_error)?;
                        append_pretty_element(document, module_node, "Limit", &value.to_string())
                            .map_err(edit_error)?;
                        written += 1;
                    }
                }
            }
        }
        None if !any_base_value => {}
        None => {
            return Err(DocklandsError::MissingNode {
                element: "ModuleOwner".to_owned(),
                context: format!("{} (needed for ModuleLimits)", path.display()),
            });
        }
    }
    Ok(written)
}

// ---------------------------------------------------------------------------
// Trade-route settings: LOADTRADEROUTE / SAVETRADEROUTE
// ---------------------------------------------------------------------------

/// Default path of the saved global trade-route settings:
/// `<mods_root>/<sorter>0Global/data/config/export/main/asset/assets.xml`
/// (`$GGTARGET & "\" & SORTER() & "0Global" & $G_ASSETXML`, 59241).
pub fn trade_route_path(mods_root: &Path, modtool_first: bool) -> PathBuf {
    mods_root
        .join(format!("{}0Global", sort_prefix(modtool_first)))
        .join(ASSETS_XML_RELATIVE_PATH)
}

fn new_modops_document() -> Result<Document, DocklandsError> {
    Document::parse("<ModOps></ModOps>").map_err(|source| DocklandsError::Xml {
        path: PathBuf::from("<generated ModOps>"),
        source,
    })
}

#[allow(clippy::too_many_arguments)]
fn add_traderoute_modop(
    document: &mut Document,
    root: NodeId,
    op_type: &str,
    guid: Option<Guid>,
    path: &str,
    children: &[(&str, &str)],
) -> Result<NodeId, DocklandsError> {
    let modop = document.new_element("ModOp").map_err(edit_error)?;
    document
        .set_attr(modop, "Type", op_type)
        .map_err(edit_error)?;
    if let Some(guid) = guid {
        document
            .set_attr(modop, "GUID", &guid.to_string())
            .map_err(edit_error)?;
    }
    document.set_attr(modop, "Path", path).map_err(edit_error)?;
    append_pretty_child(document, root, modop).map_err(edit_error)?;
    for (name, value) in children {
        append_pretty_element(document, modop, name, value).map_err(edit_error)?;
    }
    Ok(modop)
}

const TRADE_ROUTE_PATH_PREFIX: &str = "/Values/TradeRouteFeature/TransportationTypes/";
const SHIP_CONTAINER_XPATH: &str = "//Asset[./Template[contains(., 'Ship')]]/Values/ItemContainer";
const SHIP_CONTAINER_XPATH_FIXED: &str = "//Asset[./Template[contains(., 'Ship')] and (../Values/ItemContainer[FixedSlotContent>'0'])]/Values/ItemContainer";
const TRADER_PROFILE_XPATH: &str = "//Asset[./Template='Profile_3rdParty']/Values/Trader";

/// Build the `<ModOps>` document written by `SAVETRADEROUTE` (59273).
///
/// The operation order, target GUIDs and paths are the legacy ones:
///
/// 1. `140011` (`TradeRouteFeature`): Normal/Mail/Oil/Charter transfer and
///    trade-action limits, with the nine-field `ModTool/data` tool state on
///    the first operation;
/// 2. `100660`: `/Values/ItemContainer/StackLimit` ← charter limit;
/// 3. `2001241`: `/Values/BuildingBaseTiles/HarbourConstructionAreaRadius`;
/// 4. an `add` operation on `Profile_3rdParty/Values/Trader` with
///    `TraderItemRerollCosts` and `TraderItemRerollCostIncrease` (the
///    original wrote the latter name twice);
/// 5. when [`TradeRouteSettings::auto_adjust_ship_cargo`] is set, the six
///    stack-limit operations for all ships and for ships with fixed cargo.
pub fn build_traderoute_document(
    settings: &TradeRouteSettings,
) -> Result<Document, DocklandsError> {
    let mut document = new_modops_document()?;
    let root = document
        .root_element()
        .ok_or_else(|| DocklandsError::MissingNode {
            element: "ModOps".to_owned(),
            context: "generated trade-route document".to_owned(),
        })?;
    let normal_max = settings.max_good_transfer_amount_normal.to_string();
    let normal_actions = settings.max_trade_actions_per_station_normal.to_string();
    let oil_max = settings.max_good_transfer_amount_oil.to_string();
    let oil_actions = settings.max_trade_actions_per_station_oil.to_string();
    let charter_max = settings.max_good_transfer_amount_charter.to_string();
    let harbour = settings.harbour_construction_area_radius.to_string();
    let reroll_cost = settings.trader_item_reroll_cost.to_string();
    let reroll_increase = settings.trader_item_reroll_cost_increase.to_string();
    let stack_normal = normal_max.clone();
    let stack_oil = oil_max.clone();

    let replace_ops: [(&str, &str, &str); 10] = [
        (
            "Normal/MaxGoodTransferAmount",
            "MaxGoodTransferAmount",
            &normal_max,
        ),
        (
            "Normal/MaxTradeActionsPerStation",
            "MaxTradeActionsPerStation",
            &normal_actions,
        ),
        (
            "Normal/DefaultGoodTransferAmount",
            "DefaultGoodTransferAmount",
            &normal_max,
        ),
        (
            "Mail/MaxGoodTransferAmount",
            "MaxGoodTransferAmount",
            &normal_max,
        ),
        (
            "Mail/DefaultGoodTransferAmount",
            "DefaultGoodTransferAmount",
            &normal_max,
        ),
        (
            "Mail/MaxTradeActionsPerStation",
            "MaxTradeActionsPerStation",
            &normal_actions,
        ),
        (
            "Oil/MaxGoodTransferAmount",
            "MaxGoodTransferAmount",
            &oil_max,
        ),
        (
            "Oil/DefaultGoodTransferAmount",
            "DefaultGoodTransferAmount",
            &oil_max,
        ),
        (
            "Oil/MaxTradeActionsPerStation",
            "MaxTradeActionsPerStation",
            &oil_actions,
        ),
        (
            "Charter/MaxGoodTransferAmount",
            "MaxGoodTransferAmount",
            &charter_max,
        ),
    ];
    for (index, (relative_path, element, value)) in replace_ops.iter().enumerate() {
        let path = format!("{TRADE_ROUTE_PATH_PREFIX}{relative_path}");
        let modop = add_traderoute_modop(
            &mut document,
            root,
            "replace",
            Some(TRADE_ROUTE_FEATURE_GUID),
            &path,
            &[(element, value)],
        )?;
        if index == 0 {
            // `SAVETRADEROUTE` stores its own nine-field data string under
            // `<ModTool><data>` inside the first ModOp.
            let modtool = document.new_element("ModTool").map_err(edit_error)?;
            append_pretty_child(&mut document, modop, modtool).map_err(edit_error)?;
            append_pretty_element(&mut document, modtool, "data", &settings.to_data_string())
                .map_err(edit_error)?;
        }
    }

    add_traderoute_modop(
        &mut document,
        root,
        "replace",
        Some(SHIP_TO_RENT_GUID),
        "/Values/ItemContainer/StackLimit",
        &[("StackLimit", &charter_max)],
    )?;
    add_traderoute_modop(
        &mut document,
        root,
        "replace",
        Some(BUILDING_BASE_TILES_GUID),
        "/Values/BuildingBaseTiles/HarbourConstructionAreaRadius",
        &[("HarbourConstructionAreaRadius", &harbour)],
    )?;
    add_traderoute_modop(
        &mut document,
        root,
        "add",
        None,
        TRADER_PROFILE_XPATH,
        &[
            ("TraderItemRerollCosts", &reroll_cost),
            ("TraderItemRerollCostIncrease", &reroll_increase),
        ],
    )?;
    if settings.auto_adjust_ship_cargo {
        for (container_path, stack_limit) in [
            (SHIP_CONTAINER_XPATH, &stack_normal),
            (SHIP_CONTAINER_XPATH_FIXED, &stack_oil),
        ] {
            add_traderoute_modop(
                &mut document,
                root,
                "add",
                None,
                container_path,
                &[("StackLimit", "999")],
            )?;
            let remove_path = format!("{container_path}/StackLimit");
            add_traderoute_modop(&mut document, root, "remove", None, &remove_path, &[])?;
            add_traderoute_modop(
                &mut document,
                root,
                "add",
                None,
                container_path,
                &[("StackLimit", stack_limit)],
            )?;
        }
    }
    Ok(document)
}

/// `LOADTRADEROUTE` (59239): read the trade-route settings from
/// `path`.
///
/// * Missing file, or a file without a `ModTool/data` value → `Ok(None)`,
///   which the GUI reports as "No saved settings found" only when `$VERBOSE`.
/// * A `ModTool/data` value that is not nine valid fields → structured error
///   (the original silently treated it as "no saved settings").
///
/// The global working XML document is not touched (the original returned
/// early without restoring `$_XMLWORKINGFILE` on two paths).
pub fn load_traderoute(path: &Path) -> Result<Option<TradeRouteSettings>, DocklandsError> {
    if !path.is_file() {
        return Ok(None);
    }
    let document = read_xml_file(path)?;
    let root = modops_root(&document, path)?;
    let mut data = None;
    for modtool in document.descendants_named(root, "ModTool") {
        if let Some(node) = document.child(modtool, "data") {
            let text = document
                .text_content(node)
                .map(|text| text.trim().to_owned())
                .unwrap_or_default();
            if text.is_empty() {
                return Ok(None);
            }
            data = Some(text);
            break;
        }
    }
    let Some(data) = data else {
        return Ok(None);
    };
    Ok(Some(TradeRouteSettings::from_data_string(&data)?))
}

/// `SAVETRADEROUTE` (59273): write the nine settings as ModOps XML.
pub fn save_traderoute(path: &Path, settings: &TradeRouteSettings) -> Result<(), DocklandsError> {
    let document = build_traderoute_document(settings)?;
    write_xml_atomic(path, &document)
}

/// Outcome of writing the `0Global` trade-route mod.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TradeRouteSaveOutcome {
    /// Written `.../assets.xml`.
    pub assets_path: PathBuf,
    /// Written `modtool.tag`.
    pub tag_path: PathBuf,
    /// Mod folder (`<mods_root>/<sorter>0Global`).
    pub package_dir: PathBuf,
}

/// `$BTSAVETRADE` (73801): write the `0Global` mod folder with
/// `modtool.tag` (`[ModTool]` / `Global Settings`) and `assets.xml`.
///
/// The original read `$INAME` and then unconditionally replaced it with
/// `"0Global"`; this port always uses [`TRADE_ROUTE_MOD_NAME`].
pub fn save_traderoute_mod(
    mods_root: &Path,
    modtool_first: bool,
    settings: &TradeRouteSettings,
    overwrite: bool,
) -> Result<TradeRouteSaveOutcome, DocklandsError> {
    let package_dir = mods_root.join(format!(
        "{}{TRADE_ROUTE_MOD_NAME}",
        sort_prefix(modtool_first)
    ));
    if package_dir.exists() && !overwrite {
        return Err(DocklandsError::ModExists(package_dir));
    }
    fs::create_dir_all(&package_dir).map_err(|error| io_error(&package_dir, error))?;
    let tag_path = package_dir.join("modtool.tag");
    let tag = format!("[ModTool]\n{GLOBAL_SETTINGS_MOD_TYPE}\n");
    write_bytes_atomic(&tag_path, tag.as_bytes())?;
    let assets_path = package_dir.join(ASSETS_XML_RELATIVE_PATH);
    save_traderoute(&assets_path, settings)?;
    Ok(TradeRouteSaveOutcome {
        assets_path,
        tag_path,
        package_dir,
    })
}

// ---------------------------------------------------------------------------
// Mod packaging: PACKMOD / UNPACKMOD / CREATEMODTAG / SEPMODLOAD (dock filter)
// ---------------------------------------------------------------------------

/// Outcome of packing the working folder into a mod directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackOutcome {
    /// Source XML file names packed into the combined `assets.xml`.
    pub files: Vec<String>,
    /// Number of copied data files.
    pub data_files: usize,
    /// Written combined `assets.xml`.
    pub assets_path: PathBuf,
}

/// One `<ModOps>` file extracted from a combined mod `assets.xml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackedFile {
    /// Destination file name from the START marker.
    pub name: String,
    /// Complete `<ModOps>` XML for that file.
    pub xml: String,
}

/// Outcome of unpacking a mod into the workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnpackOutcome {
    /// Extracted XML file names.
    pub files: Vec<String>,
    /// Number of copied data files.
    pub data_files: usize,
}

/// Outcome of writing `modtool.tag`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModTagOutcome {
    /// Written tag file.
    pub path: PathBuf,
    /// `<Standard><GUID>` values written after `GUIDs used:`.
    pub guids: Vec<String>,
}

fn find_tag_end(text: &str, start: usize) -> Option<(usize, bool)> {
    let mut quote: Option<char> = None;
    for (offset, character) in text[start + 1..].char_indices() {
        match quote {
            Some(active) => {
                if character == active {
                    quote = None;
                }
            }
            None => match character {
                '"' | '\'' => quote = Some(character),
                '>' => {
                    let end = start + 1 + offset + 1;
                    let self_closing = text[start..end]
                        .trim_end_matches('>')
                        .trim_end()
                        .ends_with('/');
                    return Some((end, self_closing));
                }
                _ => {}
            },
        }
    }
    None
}

/// Inner XML of the root `<ModOps>` element, used by `PACKMOD` to flatten
/// each source file into the combined document.
fn root_inner_xml(document: &Document, path: &Path) -> Result<String, DocklandsError> {
    let root = modops_root(document, path)?;
    let name = document.name(root).unwrap_or("ModOps").to_owned();
    let text = document.to_string();
    let mut position = 0usize;
    loop {
        let Some(relative) = text[position..].find('<') else {
            return Err(DocklandsError::InvalidData {
                context: path.display().to_string(),
                message: "could not locate the <ModOps> start tag".to_owned(),
            });
        };
        let at = position + relative;
        let rest = &text[at..];
        if rest.starts_with("<?") {
            let Some(end) = text[at + 2..].find("?>") else {
                return Err(DocklandsError::InvalidData {
                    context: path.display().to_string(),
                    message: "unterminated processing instruction".to_owned(),
                });
            };
            position = at + 2 + end + 2;
            continue;
        }
        if rest.starts_with("<!--") {
            let Some(end) = text[at + 4..].find("-->") else {
                return Err(DocklandsError::InvalidData {
                    context: path.display().to_string(),
                    message: "unterminated comment".to_owned(),
                });
            };
            position = at + 4 + end + 3;
            continue;
        }
        if rest.starts_with("<!") || rest.starts_with("</") {
            let Some((end, _)) = find_tag_end(&text, at) else {
                return Err(DocklandsError::InvalidData {
                    context: path.display().to_string(),
                    message: "unterminated markup declaration".to_owned(),
                });
            };
            position = end;
            continue;
        }
        let tag_name_end = text[at + 1..]
            .find(|character: char| {
                character.is_whitespace() || character == '>' || character == '/'
            })
            .map(|offset| at + 1 + offset)
            .unwrap_or(text.len());
        let tag_name = &text[at + 1..tag_name_end];
        if tag_name != name {
            return Err(DocklandsError::InvalidData {
                context: path.display().to_string(),
                message: format!("first top-level element is <{tag_name}>, expected <{name}>"),
            });
        }
        let Some((start_end, self_closing)) = find_tag_end(&text, at) else {
            return Err(DocklandsError::InvalidData {
                context: path.display().to_string(),
                message: "unterminated <ModOps> start tag".to_owned(),
            });
        };
        if self_closing {
            return Ok(String::new());
        }
        let closing = format!("</{name}>");
        let Some(close_offset) = text[start_end..].rfind(&closing) else {
            return Err(DocklandsError::InvalidData {
                context: path.display().to_string(),
                message: format!("missing closing tag {closing}"),
            });
        };
        return Ok(text[start_end..start_end + close_offset].trim().to_string());
    }
}

fn packed_assets_xml(sources: &[(String, String)]) -> String {
    let mut combined = String::from("<?xml version=\"1.0\"?>\n<ModOps>\n");
    for (name, inner) in sources {
        combined.push_str(&format!("<!-- START {name} -->\n"));
        if !inner.is_empty() {
            combined.push_str(inner);
            combined.push('\n');
        }
        combined.push_str(&format!("<!-- END {name} -->\n"));
    }
    combined.push_str("</ModOps>\n");
    combined
}

/// `PACKMOD` (69462): pack the working folder into `package_dir`.
///
/// * Copies `<workspace>/data` to `<package_dir>/data`, skipping any stale
///   `data/config/export/main/asset/assets.xml` (the original copied it and
///   deleted it again before writing the combined file).
/// * Packs every top-level `*.xml` in deterministic file-name order between
///   `<!-- START name -->` / `<!-- END name -->` markers.
/// * Validates each source file and the combined output (the original did
///   neither).
pub fn pack_workspace(workspace: &Path, package_dir: &Path) -> Result<PackOutcome, DocklandsError> {
    let entries = list_files(workspace)?;
    let mut sources = Vec::new();
    for (name, path) in entries {
        if !extension_is_xml(&name) {
            continue;
        }
        let document = read_xml_file(&path)?;
        sources.push((name, root_inner_xml(&document, &path)?));
    }
    if sources.is_empty() {
        return Err(DocklandsError::EmptyPackage(workspace.to_path_buf()));
    }
    let combined = packed_assets_xml(&sources);
    let assets_path = package_dir.join(ASSETS_XML_RELATIVE_PATH);
    parse_xml_bytes(combined.as_bytes(), &assets_path).map_err(|error| {
        DocklandsError::InvalidPackageFile {
            name: "assets.xml".to_owned(),
            details: error.to_string(),
        }
    })?;
    fs::create_dir_all(package_dir).map_err(|error| io_error(package_dir, error))?;
    let data_source = workspace.join("data");
    let data_files = if data_source.is_dir() {
        copy_tree(&data_source, &package_dir.join("data"), &|relative| {
            relative.eq_ignore_ascii_case("config/export/main/asset/assets.xml")
        })?
    } else {
        0
    };
    write_bytes_atomic(&assets_path, combined.as_bytes())?;
    Ok(PackOutcome {
        files: sources.into_iter().map(|(name, _)| name).collect(),
        data_files,
        assets_path,
    })
}

/// `UNPACKMOD`'s split phase: split a combined mod
/// `assets.xml` into per-file `<ModOps>` documents.
///
/// Fixes: marker names are validated as plain `.xml` file names, duplicate or
/// nested/unterminated markers are errors, and every extracted document is
/// parsed and checked for a `<ModOps>` root before anything is returned.
pub fn split_packed_assets(xml: &str) -> Result<Vec<PackedFile>, DocklandsError> {
    let mut files: Vec<PackedFile> = Vec::new();
    let mut current: Option<(String, Vec<&str>)> = None;
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for line in xml.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("<!-- START ")
            && let Some(name) = rest.strip_suffix(" -->")
        {
            if let Some((open_name, _)) = &current {
                return Err(DocklandsError::InvalidData {
                    context: "combined assets.xml".to_owned(),
                    message: format!(
                        "START marker {name:?} appears before END marker for {open_name:?}"
                    ),
                });
            }
            let name = validate_plain_file_name(name, true)?;
            if !seen.insert(name.clone()) {
                return Err(DocklandsError::InvalidData {
                    context: "combined assets.xml".to_owned(),
                    message: format!("duplicate START marker for {name:?}"),
                });
            }
            current = Some((name, Vec::new()));
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("<!-- END ")
            && let Some(name) = rest.strip_suffix(" -->")
        {
            let name = name.trim();
            let Some((open_name, body)) = current.take() else {
                return Err(DocklandsError::InvalidData {
                    context: "combined assets.xml".to_owned(),
                    message: format!("END marker {name:?} without a START marker"),
                });
            };
            if open_name != name {
                return Err(DocklandsError::InvalidData {
                    context: "combined assets.xml".to_owned(),
                    message: format!(
                        "END marker {name:?} does not match open START marker {open_name:?}"
                    ),
                });
            }
            let body_text = body.join("\n");
            let body_trimmed = body_text.trim_matches('\n');
            let wrapped = if body_trimmed.is_empty() {
                "<?xml version=\"1.0\"?>\n<ModOps>\n</ModOps>\n".to_owned()
            } else {
                format!("<?xml version=\"1.0\"?>\n<ModOps>\n{body_trimmed}\n</ModOps>\n")
            };
            let probe = PathBuf::from(&open_name);
            let document = parse_xml_bytes(wrapped.as_bytes(), &probe).map_err(|error| {
                DocklandsError::InvalidPackageFile {
                    name: open_name.clone(),
                    details: error.to_string(),
                }
            })?;
            modops_root(&document, &probe).map_err(|error| DocklandsError::InvalidPackageFile {
                name: open_name.clone(),
                details: error.to_string(),
            })?;
            files.push(PackedFile {
                name: open_name,
                xml: wrapped,
            });
            continue;
        }
        if let Some((_, body)) = current.as_mut() {
            body.push(line);
        }
    }
    if let Some((open_name, _)) = current {
        return Err(DocklandsError::InvalidData {
            context: "combined assets.xml".to_owned(),
            message: format!("START marker for {open_name:?} has no matching END marker"),
        });
    }
    if files.is_empty() {
        return Err(DocklandsError::EmptyPackage(PathBuf::from(
            "<combined assets.xml>",
        )));
    }
    Ok(files)
}

/// `UNPACKMOD` (69493): replace `workspace` with the files of a mod. The mod must
/// contain the files `required`; a broken one leaves the workspace as it was.
pub fn unpack_mod_into(
    mod_dir: &Path,
    workspace: &Path,
    required: &[&str],
) -> Result<UnpackOutcome, DocklandsError> {
    let combined_path = mod_dir.join(ASSETS_XML_RELATIVE_PATH);
    let combined = read_xml_file(&combined_path)?;
    modops_root(&combined, &combined_path)?;
    let files = split_packed_assets(combined.source())?;
    if let Some(missing) = required.iter().find(|name| {
        !files
            .iter()
            .any(|file| file.name.eq_ignore_ascii_case(name))
    }) {
        return Err(DocklandsError::MissingFile(mod_dir.join(missing)));
    }
    let stage = unique_sibling(workspace, "stage");
    let build = || -> Result<usize, DocklandsError> {
        fs::create_dir_all(&stage).map_err(|error| io_error(&stage, error))?;
        let data = mod_dir.join("data");
        let data_files = if data.is_dir() {
            copy_tree(&data, &stage.join("data"), &|relative| {
                relative.eq_ignore_ascii_case("config/export/main/asset/assets.xml")
            })?
        } else {
            0
        };
        for file in &files {
            write_bytes_atomic(&stage.join(&file.name), file.xml.as_bytes())?;
        }
        swap_dir(&stage, workspace)?;
        Ok(data_files)
    };
    let data_files = build().inspect_err(|_| {
        let _ = remove_dir_if_exists(&stage);
    })?;
    Ok(UnpackOutcome {
        files: files.into_iter().map(|file| file.name).collect(),
        data_files,
    })
}

/// `CREATEMODTAG` (69447): write `modtool.tag` with the content type and
/// every `<Standard><GUID>` value of the combined `assets.xml`, in document
/// order.
pub fn write_modtool_tag(
    package_dir: &Path,
    mod_type: &str,
) -> Result<ModTagOutcome, DocklandsError> {
    let assets_path = package_dir.join(ASSETS_XML_RELATIVE_PATH);
    let document = read_xml_file(&assets_path)?;
    let root = modops_root(&document, &assets_path)?;
    let mut guids = Vec::new();
    for standard in document.descendants_named(root, "Standard") {
        if let Some(node) = document.child(standard, "GUID") {
            let text = document
                .text_content(node)
                .map(|text| text.trim().to_owned())
                .unwrap_or_default();
            if !text.is_empty() {
                guids.push(text);
            }
        }
    }
    let mut tag = format!("[ModTool]\r\n{mod_type}\r\n\r\nGUIDs used:\r\n");
    for guid in &guids {
        tag.push_str(guid);
        tag.push_str("\r\n");
    }
    let path = package_dir.join("modtool.tag");
    write_bytes_atomic(&path, tag.as_bytes())?;
    Ok(ModTagOutcome { path, guids })
}

/// The mod folders in `mods_root` whose names start with `prefix`
/// (`SEPMODLOAD` 58796), in the order of Windows.
pub fn list_mods(mods_root: &Path, prefix: &str) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(mods_root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| {
            name.get(..prefix.len())
                .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
        })
        .collect();
    crate::modmanager::sort_names(&mut names);
    names
}

/// Name of an exported mod (69222): `CLEANSTRING` and the prefix of its editor
/// (`dock_`, `res_`). `None` when nothing usable is left.
pub fn export_mod_name(raw: &str, prefix: &str) -> Option<String> {
    let name = clean_string(raw, CleanStringMode::Lower);
    if name.is_empty() || name.trim_matches('.').is_empty() {
        return None;
    }
    let name = if name.starts_with(prefix) {
        name
    } else {
        format!("{prefix}{name}")
    };
    validate_plain_file_name(&name, false).ok()
}

/// Write the workspace into the mod folder `target` (`PACKMOD` 69462 and
/// `CREATEMODTAG`). Other files of an older export stay, like in the original.
/// The old folder is only replaced when everything worked.
pub fn export_workspace(
    workspace: &Path,
    target: &Path,
    mod_type: &str,
) -> Result<(), DocklandsError> {
    let stage = unique_sibling(target, "stage");
    let build = || -> Result<(), DocklandsError> {
        if target.is_dir() {
            copy_tree(target, &stage, &|_| false)?;
        }
        pack_workspace(workspace, &stage)?;
        write_modtool_tag(&stage, mod_type)?;
        swap_dir(&stage, target)
    };
    build().inspect_err(|_| {
        let _ = remove_dir_if_exists(&stage);
    })
}

/// Move `stage` to `target`. A folder already there is kept until that worked.
fn swap_dir(stage: &Path, target: &Path) -> Result<(), DocklandsError> {
    let backup = unique_sibling(target, "old");
    let replaced = target.exists();
    if replaced {
        fs::rename(target, &backup).map_err(|error| io_error(target, error))?;
    }
    if let Err(error) = fs::rename(stage, target) {
        if replaced {
            let _ = fs::rename(&backup, target);
        }
        return Err(io_error(target, error));
    }
    if replaced {
        // The new folder is complete; a leftover copy does no harm.
        let _ = remove_dir_if_exists(&backup);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Controller state and outcomes
// ---------------------------------------------------------------------------

/// GUI-independent Docklands editor state.
///
/// Every field mirrors a group of controls of `CREATEDOCKLANDSGUI`; a native
/// GUI binds its widgets to these values and calls [`DocklandsController`]
/// methods for actions instead of reimplementing XML/file logic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocklandsState {
    /// Trader list rows in current (persisted) order: `Name | GUID | Desc`.
    pub traders: Vec<TraderListRow>,
    /// Trigger-definition list rows (`*ImportTrader*.xml`, sorted by file name).
    pub triggers: Vec<TriggerListRow>,
    /// Index into [`DocklandsState::traders`] of the selected trader.
    pub selected_trader: Option<usize>,
    /// Index into [`DocklandsState::triggers`] of the selected trigger.
    pub selected_trigger: Option<usize>,
    /// Picture/name/description data for the selected trader (`SELECTTRADER`).
    pub trader_display: Option<TraderDisplay>,
    /// Full record of the selected trader as loaded from XML (levels are the
    /// last loaded/saved state; [`DocklandsState::goods`] holds live edits).
    pub current_trader: Option<TraderRecord>,
    /// The 20-slot goods grid of the selected trader.
    pub goods: GoodsGrid,
    /// `$IWAITTIME` text (`M:SS` or decimal minutes).
    pub transfer_time_text: String,
    /// `ADDMODULES[module][row]`.
    pub modules: ModuleLimits,
    /// `TRADELEVELS[row][Factor/NeededAmount/MaximumAllowedGoods]`.
    pub trade_upgrades: TradeUpgrades,
    /// `$IPLAYERCOUNTER` / `$ICOUNTERAMOUNT` / `$ICONTEXT` / `$ICONTEXTTEXT`
    /// and the enable flags from `UPDATETRIGGERBUTTONS`.
    pub trigger_editor: TradeTriggerEditor,
    /// The Docklands unlock trigger state (`DocklandsTrigger.xml`, radio and
    /// population/object fields of `CREATETRIGGERGUI`).
    pub trigger_state: TriggerState,
    /// Goods selector highlight flags (`UPDATESELECTOR`), one per slot.
    pub selector: Vec<bool>,
    /// Docklands cost editor rows (`XML_GETCOSTS` / `XML_SAVECOSTS`).
    pub costs: StandaloneCosts,
    /// Non-fatal diagnostics collected by the last refresh/selection.
    pub warnings: Vec<String>,
}

impl Default for DocklandsState {
    fn default() -> Self {
        Self {
            traders: Vec::new(),
            triggers: Vec::new(),
            selected_trader: None,
            selected_trigger: None,
            trader_display: None,
            current_trader: None,
            goods: GoodsGrid::default(),
            transfer_time_text: String::new(),
            modules: ModuleLimits::default(),
            trade_upgrades: TradeUpgrades::default(),
            trigger_editor: TradeTriggerEditor::default(),
            trigger_state: TriggerState::default(),
            selector: vec![false; GOODS_SLOTS],
            costs: StandaloneCosts::default(),
            warnings: Vec::new(),
        }
    }
}

/// Summary returned by [`DocklandsController::refresh`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefreshSummary {
    /// Number of trader rows.
    pub trader_count: usize,
    /// Number of trigger definitions.
    pub trigger_count: usize,
    /// Number of goods in the selected trader's grid.
    pub goods_count: usize,
    /// Selected trader after the refresh.
    pub selected_trader: Option<Guid>,
    /// Diagnostics collected during the refresh.
    pub warnings: Vec<String>,
}

/// Result of [`DocklandsController::open`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenOutcome {
    /// The workspace was empty and was fully seeded from the source folder.
    pub restored_workspace: bool,
    /// `TradeContractFeature` was copied from source.
    pub restored_traders: bool,
    /// `*ImportTrader*.xml` trigger definitions were copied from source.
    pub restored_triggers: bool,
    /// Only `DocklandsTrigger.xml` was missing and was re-copied.
    pub restored_trigger_file: bool,
    /// The shipped/recovered `_tTriggers/601470.xml` cache restored the dock
    /// trigger state (`FINDTRIGGERS` cache branch).
    pub trigger_cache_applied: bool,
    /// Refresh result.
    pub refresh: RefreshSummary,
}

/// Result of [`DocklandsController::select_trader`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraderSelection {
    /// Selected row index.
    pub index: usize,
    /// Header/picture data for the selection.
    pub display: TraderDisplay,
    /// Number of goods loaded into the grid.
    pub goods_count: usize,
}

/// Result of [`DocklandsController::select_trigger`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggerSelection {
    /// Selected row index.
    pub index: usize,
    /// Trigger condition read from the file.
    pub info: TradeTriggerInfo,
    /// Goods slots highlighted when `update_goods_selection` was requested.
    pub highlighted_slots: Vec<usize>,
}

/// Result of [`DocklandsController::save_trade_trader`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TradeTraderSave {
    /// Saved trader GUID.
    pub trader: Guid,
    /// `TraderTransferTime` milliseconds written.
    pub transfer_time_ms: u64,
    /// Canonical `M:SS` waiting-time text.
    pub transfer_time_text: String,
    /// Number of unique unlock-trigger groups written.
    pub groups: usize,
    /// Number of goods written.
    pub goods: usize,
    /// Non-fatal warnings (for example a missing trigger file).
    pub warnings: Vec<String>,
}

/// Result of [`DocklandsController::add_trader`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraderAddition {
    /// New trader/name GUID.
    pub guid: Guid,
    /// New description GUID.
    pub desc_guid: Guid,
    /// Stored trader name.
    pub name: String,
    /// Stored description.
    pub description: String,
    /// `data/modgraphics/icons/icon_trader_<clean>.png`.
    pub icon_relative: String,
    /// `data/modgraphics/icons/bgr_trader_<clean>.png`.
    pub mood_relative: String,
    /// Row index selected after the refresh.
    pub selected_index: usize,
}

/// Result of [`DocklandsController::delete_trader`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraderDeletion {
    /// Deleted trader GUID.
    pub guid: Guid,
    /// Number of `<Item>` records removed (duplicates are all removed).
    pub removed_traders: usize,
    /// GUIDs of language-file entries actually removed (sorted; empty when the
    /// trader/description texts were not present).
    pub removed_text_guids: Vec<String>,
}

/// Result of [`DocklandsController::new_trade_trigger`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggerCreation {
    /// Allocated trigger GUID.
    pub guid: Guid,
    /// Cleaned display name.
    pub name: String,
    /// New workspace file.
    pub path: PathBuf,
}

/// Result of [`DocklandsController::save_trade_trigger`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggerSaveOutcome {
    /// Trigger GUID.
    pub guid: Guid,
    /// Edited file.
    pub path: PathBuf,
    /// Canonical condition saved.
    pub info: TradeTriggerInfo,
}

/// Result of [`DocklandsController::save_docklands`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocklandsSaveOutcome {
    /// `601470 [Speicherstadt].xml` written.
    pub dockland_path: PathBuf,
    /// Cost rows written.
    pub cost_rows: usize,
    /// Module nodes changed/created/removed.
    pub module_nodes_written: usize,
    /// Trade-contract file written for upgrades.
    pub trade_path: PathBuf,
    /// Trade-upgrade nodes changed/created/removed.
    pub upgrade_nodes_written: usize,
    /// `DocklandsTrigger.xml` written.
    pub trigger_path: PathBuf,
    /// Trigger GUIDs in the regenerated trigger file.
    pub trigger_guids: Vec<Guid>,
    /// `EditorFiles/_tTriggers/601470.xml` cache written.
    pub trigger_cache_path: PathBuf,
    /// Non-fatal warnings.
    pub warnings: Vec<String>,
}

/// Result of [`DocklandsController::save_all`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveAllOutcome {
    /// `SAVEDOCKLANDS` result.
    pub docklands: DocklandsSaveOutcome,
    /// `SAVETRADETRADER()` result; `None` when no trader was selected (the
    /// legacy function returned silently in that case).
    pub trader: Option<TradeTraderSave>,
}

/// Result of a restore operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoreOutcome {
    /// Files/directories written or removed.
    pub files: Vec<PathBuf>,
    /// Human-readable summary (English, for logs).
    pub note: String,
}

// ---------------------------------------------------------------------------
// Trigger generation helpers
// ---------------------------------------------------------------------------

fn docklands_trigger_fragments(state: &TriggerState) -> Vec<(TriggerFragment, TriggerRole)> {
    match state.mode {
        TriggerMode::AlwaysTrue | TriggerMode::Unset => {
            vec![(TriggerFragment::AlwaysTrue, TriggerRole::Unlock)]
        }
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
    }
}

// ---------------------------------------------------------------------------
// Controller
// ---------------------------------------------------------------------------

/// The Docklands editor without its window: files, lists and the state of the
/// controls. The GUIDs in use and the game texts belong to the caller, see
/// [`registry_mut`](Self::registry_mut) and [`with_names`](Self::with_names).
pub struct DocklandsController {
    config: DocklandsConfig,
    state: DocklandsState,
    names: GameTextDictionary,
    registry: GuidRegistry,
}

impl DocklandsController {
    fn registry_for_base(base: u32) -> GuidRegistry {
        let mut registry = GuidRegistry::with_base(base);
        registry.reserve_legacy_builtin_guids();
        registry
    }

    /// Create a controller with an empty text dictionary.
    pub fn new(config: DocklandsConfig) -> Self {
        let registry = Self::registry_for_base(config.base_guid);
        Self {
            config,
            state: DocklandsState::default(),
            names: GameTextDictionary::new(),
            registry,
        }
    }

    /// Create a controller with an existing game-text dictionary.
    pub fn with_names(config: DocklandsConfig, names: GameTextDictionary) -> Self {
        let mut controller = Self::new(config);
        controller.names = names;
        controller
    }

    /// Configuration in use.
    pub fn config(&self) -> &DocklandsConfig {
        &self.config
    }

    /// Mutable configuration (changing paths does not refresh automatically).
    pub fn config_mut(&mut self) -> &mut DocklandsConfig {
        &mut self.config
    }

    /// Read-only editor state.
    pub fn state(&self) -> &DocklandsState {
        &self.state
    }

    /// Mutable editor state for bound input widgets.
    ///
    /// Changes are not persisted until the corresponding
    /// [`save_trade_trader`](Self::save_trade_trader) /
    /// [`save_docklands`](Self::save_docklands) call.
    pub fn state_mut(&mut self) -> &mut DocklandsState {
        &mut self.state
    }

    /// Current `TEXTFORID` dictionary.
    pub fn names(&self) -> &GameTextDictionary {
        &self.names
    }

    /// Mutable `TEXTFORID` dictionary (for adding custom trader texts).
    pub fn names_mut(&mut self) -> &mut GameTextDictionary {
        &mut self.names
    }

    /// Replace the text dictionary (call [`refresh`](Self::refresh) afterwards
    /// to recompute displayed names).
    pub fn set_names(&mut self, names: GameTextDictionary) {
        self.names = names;
    }

    /// GUID registry used for allocations (`GETFREEGUID`).
    pub fn registry(&self) -> &GuidRegistry {
        &self.registry
    }

    /// Mutable GUID registry (the GUI may seed it with the game catalogue).
    pub fn registry_mut(&mut self) -> &mut GuidRegistry {
        &mut self.registry
    }

    // -- workspace / open ---------------------------------------------------

    /// `CREATEDOCKLANDSGUI` bootstrap + `UPDATEDOCKLANDS` + `FINDTRIGGERS`
    /// cache branch.
    ///
    /// * If `601470 [Speicherstadt].xml` is missing from the workspace, the
    ///   full `RESTOREDOCKLANDS` + `RESTORETRADERS(-1)` + `RESTORETRIGGERS(-1)`
    ///   sequence runs.
    /// * If the workspace exists but `TradeContractFeature` or
    ///   `DocklandsTrigger.xml` was deleted, those files are re-copied from
    ///   source (a robustness fix; the original crashed or showed ERR).
    /// * `refresh()` runs `UPDATEDOCKLANDS`; finally the
    ///   `EditorFiles/_tTriggers/601470.xml` cache is applied if present, as
    ///   `FINDTRIGGERS("601470")` did.
    pub fn open(&mut self) -> Result<OpenOutcome, DocklandsError> {
        let workspace = self.config.workspace_dir.clone();
        fs::create_dir_all(&workspace).map_err(|error| io_error(&workspace, error))?;
        let mut restored_workspace = false;
        let mut restored_traders = false;
        let mut restored_triggers = false;
        let mut restored_trigger_file = false;
        if !self.config.dockland_main_path().is_file() {
            self.restore_docklands()?;
            restored_workspace = true;
            self.restore_traders()?;
            restored_traders = true;
            self.restore_triggers()?;
            restored_triggers = true;
        } else {
            if !self.config.trade_contract_path().is_file() {
                self.restore_traders()?;
                restored_traders = true;
            }
            if !self.config.docklands_trigger_path().is_file() {
                let source = self.config.source_dir.join(DOCKLANDS_TRIGGER_FILE);
                if !source.is_file() {
                    return Err(DocklandsError::MissingFile(source));
                }
                fs::copy(&source, self.config.docklands_trigger_path())
                    .map_err(|error| io_error(&source, error))?;
                restored_trigger_file = true;
            }
        }
        self.collect_workspace_guids();
        let mut refresh = self.refresh()?;
        let store = TriggerCacheStore::new(&self.config.editor_files_dir)
            .with_base_guid(self.config.base_guid);
        let mut trigger_cache_applied = false;
        match store.load_state(DOCKLAND_MAIN_GUID) {
            Ok(Some(restored)) => {
                self.state.trigger_state = restored.state;
                self.state.warnings.extend(restored.warnings);
                trigger_cache_applied = true;
            }
            Ok(None) => {}
            Err(error) => self
                .state
                .warnings
                .push(format!("trigger cache could not be read: {error}")),
        }
        refresh.warnings = self.state.warnings.clone();
        Ok(OpenOutcome {
            restored_workspace,
            restored_traders,
            restored_triggers,
            restored_trigger_file,
            trigger_cache_applied,
            refresh,
        })
    }

    /// Overlay the workspace language texts into the dictionary.
    fn overlay_workspace_texts(&mut self) -> Vec<String> {
        let mut warnings = Vec::new();
        let path = self.config.workspace_texts_path();
        if path.is_file() {
            match self.names.read_mod_lang_text_file(&path) {
                Ok(read) => {
                    if read.skipped_entries > 0 {
                        warnings.push(format!(
                            "{} text entries in {} were incomplete and skipped",
                            read.skipped_entries,
                            path.display()
                        ));
                    }
                }
                Err(error) => warnings.push(format!(
                    "workspace texts {} could not be read: {error}",
                    path.display()
                )),
            }
        }
        warnings
    }

    /// Register every GUID the workspace already uses, so `GETFREEGUID`-style
    /// allocation can never collide with an existing trader or trigger.
    pub fn collect_workspace_guids(&mut self) {
        let directory = self.config.workspace_dir.clone();
        let Ok(entries) = list_files(&directory) else {
            return;
        };
        for (name, path) in &entries {
            if let Some((guid, _)) = parse_trigger_filename(name) {
                self.registry
                    .insert(guid, format!("workspace trigger {name}"));
            }
            if !extension_is_xml(name) {
                continue;
            }
            let Ok(document) = read_xml_file(path) else {
                continue;
            };
            let Some(root) = document.root_element() else {
                continue;
            };
            for standard in document.descendants_named(root, "Standard") {
                if let Some(node) = document.child(standard, "GUID")
                    && let Some(text) = document.text_content(node)
                    && let Some(guid) = parse_guid_text(&text)
                {
                    self.registry.insert(guid, format!("workspace {name}"));
                }
            }
            for modop in document.descendants_named(root, "ModOp") {
                if let Some(raw) = document.attr(modop, "GUID")
                    && let Some(guid) = parse_guid_text(&raw)
                {
                    self.registry.insert(guid, format!("workspace {name}"));
                }
            }
        }
    }

    /// `UPDATEDOCKLANDS` (69752): reload the costs, module limits,
    /// waiting time, trade upgrades, trader list, trigger list and dock
    /// trigger from the workspace and select the first trader.
    ///
    /// Missing/malformed optional pieces produce warnings; missing primary
    /// files (`601470`, `TradeContractFeature`) are errors.
    pub fn refresh(&mut self) -> Result<RefreshSummary, DocklandsError> {
        let mut warnings = self.overlay_workspace_texts();
        let main_path = self.config.dockland_main_path();
        let main_document = read_xml_file(&main_path)?;
        let costs = StandaloneCosts::from_document(&main_document);
        let (modules, module_warnings) = read_module_limits(&main_document, &main_path)?;
        warnings.extend(module_warnings);

        let trade_path = self.config.trade_contract_path();
        let trade_document = read_xml_file(&trade_path)?;
        let feature = trade_feature_node(&trade_document, &trade_path)?;
        let (transfer_time_text, transfer_warnings) = read_transfer_time(&trade_document, feature);
        warnings.extend(transfer_warnings);
        let (trade_upgrades, upgrade_warnings) = read_trade_upgrades(&trade_document, feature);
        warnings.extend(upgrade_warnings);
        let scan = scan_trader_list(&trade_document, &trade_path)?;
        warnings.extend(scan.warnings);
        let traders: Vec<TraderListRow> = scan
            .rows
            .iter()
            .map(|row| TraderListRow {
                name: self.names.text_for_id(&row.guid.to_string()),
                guid: row.guid,
                desc: row.desc.clone(),
                desc_text: self.names.text_for_id(&row.desc),
            })
            .collect();

        let (triggers, trigger_warnings) = scan_trigger_list(&self.config.workspace_dir)?;
        warnings.extend(trigger_warnings);

        let trigger_path = self.config.docklands_trigger_path();
        let mut trigger_state = TriggerState::default();
        if trigger_path.is_file() {
            match read_trigger_state_file(&trigger_path) {
                Ok(read) => read.apply_to(&mut trigger_state),
                Err(error) => warnings.push(format!(
                    "{} could not be read: {error}",
                    trigger_path.display()
                )),
            }
        } else {
            warnings.push(format!(
                "{} is missing; the dock trigger defaults to AlwaysTrue",
                trigger_path.display()
            ));
        }

        self.state.traders = traders;
        self.state.triggers = triggers;
        self.state.selected_trader = None;
        self.state.selected_trigger = None;
        self.state.trader_display = None;
        self.state.current_trader = None;
        self.state.goods = GoodsGrid::new();
        self.state.transfer_time_text = transfer_time_text;
        self.state.modules = modules;
        self.state.trade_upgrades = trade_upgrades;
        self.state.trigger_state = trigger_state;
        self.state.trigger_editor = TradeTriggerEditor::default();
        self.refresh_trigger_button_state();
        self.state.selector = vec![false; GOODS_SLOTS];
        self.state.costs = costs;
        self.state.warnings = warnings;

        let first = self.state.traders.first().map(|row| row.guid);
        let mut selected_trader = None;
        if let Some(guid) = first {
            match self.select_trader(guid) {
                Ok(selection) => selected_trader = Some(selection.display.guid),
                Err(error) => self
                    .state
                    .warnings
                    .push(format!("first trader {guid} could not be loaded: {error}")),
            }
        }
        Ok(RefreshSummary {
            trader_count: self.state.traders.len(),
            trigger_count: self.state.triggers.len(),
            goods_count: self.state.goods.len(),
            selected_trader,
            warnings: self.state.warnings.clone(),
        })
    }

    /// `UPDATETRIGGERLIST` (69840): rescan the workspace trigger files.
    /// The previous list selection is cleared.
    pub fn update_trigger_list(&mut self) -> Result<(), DocklandsError> {
        let (rows, warnings) = scan_trigger_list(&self.config.workspace_dir)?;
        self.state.triggers = rows;
        self.state.selected_trigger = None;
        self.state.warnings.extend(warnings);
        Ok(())
    }

    // -- selection / trigger editor -----------------------------------------

    fn build_trader_display(&self, record: &TraderRecord) -> TraderDisplay {
        let icon_path = record
            .icon
            .as_deref()
            .and_then(|icon| safe_join(&self.config.graphics_dir, icon));
        TraderDisplay {
            guid: record.guid,
            name: self.names.text_for_id(&record.guid.to_string()),
            desc: record.desc.clone(),
            desc_text: self.names.text_for_id(&record.desc),
            icon: record.icon.clone(),
            icon_exists: icon_path.as_ref().is_some_and(|path| path.is_file()),
            icon_path,
            mood_image: record.mood_image.clone(),
        }
    }

    /// `SELECTTRADER` (69643): load a trader record into the goods grid
    /// and header state.
    ///
    /// * Uses the explicit GUID (the original list selection was implicit).
    /// * Clears the goods selector (`UPDATESELECTOR(-1)`).
    /// * Clears stale header data even when the icon is missing.
    /// * Errors on missing/duplicate traders, malformed levels, duplicate
    ///   goods, >20 goods and unassigned goods instead of losing them.
    pub fn select_trader(&mut self, guid: Guid) -> Result<TraderSelection, DocklandsError> {
        self.update_selector(None, true);
        let path = self.config.trade_contract_path();
        let document = read_xml_file(&path)?;
        let (record, mut warnings) = read_trader_record(&document, &path, guid)?;
        let grid = GoodsGrid::from_record(&record)?;
        let matching_rows = self
            .state
            .traders
            .iter()
            .filter(|row| row.guid == guid)
            .count();
        if matching_rows > 1 {
            return Err(DocklandsError::DuplicateTrader {
                guid: guid.to_string(),
            });
        }
        let index = self
            .state
            .traders
            .iter()
            .position(|row| row.guid == guid)
            .ok_or_else(|| DocklandsError::TraderNotFound {
                guid: guid.to_string(),
            })?;
        let display = self.build_trader_display(&record);
        if let Some(icon_path) = &display.icon_path
            && !display.icon_exists
        {
            warnings.push(format!(
                "trader {} icon not found at {}",
                record.guid,
                icon_path.display()
            ));
        }
        let goods_count = grid.len();
        self.state.selected_trader = Some(index);
        self.state.trader_display = Some(display.clone());
        self.state.current_trader = Some(record);
        self.state.goods = grid;
        self.state.warnings.extend(warnings);
        Ok(TraderSelection {
            index,
            display,
            goods_count,
        })
    }

    /// `TRIGGERINFO` (69586) by GUID: read the condition of a trigger
    /// definition in the workspace.
    pub fn trigger_info(&self, guid: Guid) -> Result<TradeTriggerInfo, DocklandsError> {
        let path = trigger_path_for_guid(&self.config.workspace_dir, guid)?;
        trade_trigger_info_from_file(&path)
    }

    /// Read a trigger's info, falling back to `AlwaysTrue` with a warning when
    /// the definition file is missing (the legacy `TRIGGERINFO` behaviour).
    fn trigger_info_or_default(
        &self,
        guid: Guid,
    ) -> Result<(TradeTriggerInfo, Option<String>), DocklandsError> {
        match trigger_path_for_guid(&self.config.workspace_dir, guid) {
            Ok(path) => Ok((trade_trigger_info_from_file(&path)?, None)),
            Err(DocklandsError::TriggerNotFound { .. }) => Ok((
                TradeTriggerInfo::default(),
                Some(format!(
                    "trigger {guid} has no definition file; trade comments default to AlwaysTrue"
                )),
            )),
            Err(error) => Err(error),
        }
    }

    /// Recompute the `UPDATETRIGGERBUTTONS` enable flags from
    /// [`TradeTriggerEditor::type_name`].
    fn refresh_trigger_button_state(&mut self) {
        let editor = &mut self.state.trigger_editor;
        match TradeTriggerKind::parse(&editor.type_name) {
            TradeTriggerKind::AlwaysTrue => {
                editor.amount_enabled = false;
                editor.context_enabled = false;
                editor.good_label_enabled = false;
                editor.context_text.clear();
            }
            TradeTriggerKind::ImportedGoodAmount => {
                editor.amount_enabled = true;
                editor.context_enabled = true;
                editor.good_label_enabled = true;
                editor.context_text = self.names.text_for_id(&editor.context);
            }
            TradeTriggerKind::ExportedGoodAmount | TradeTriggerKind::ActiveTradeContracts => {
                editor.amount_enabled = true;
                editor.context_enabled = false;
                editor.good_label_enabled = false;
                editor.context_text.clear();
            }
            TradeTriggerKind::Other(_) => {
                // The legacy switch had no default branch, so a modded type
                // left whatever enable state the previous type had. Reset to
                // a deterministic state: amount editable, context disabled.
                editor.amount_enabled = true;
                editor.context_enabled = false;
                editor.good_label_enabled = false;
                editor.context_text.clear();
            }
        }
    }

    /// `UPDATETRIGGERBUTTONS` (69854): recompute enable flags (and the
    /// context label for `ImportedGoodAmount`) from the current editor type.
    pub fn update_trigger_buttons(&mut self) {
        self.refresh_trigger_button_state();
    }

    /// Simulate the `$IPLAYERCOUNTER` combo change: set the type and run
    /// `UPDATETRIGGERBUTTONS`. Also clears the context label for non-import
    /// types, which the original left stale.
    pub fn set_trade_trigger_type(&mut self, type_name: &str) {
        self.state.trigger_editor.type_name = type_name.to_owned();
        self.refresh_trigger_button_state();
    }

    /// `UPDATESELECTOR($SEL, $FRESH)` (69717): update the goods-slot
    /// highlight flags.
    ///
    /// `fresh = true` clears every other slot (`$SEL = None` clears all);
    /// `fresh = false` only sets the given slot and leaves the rest unchanged.
    /// The legacy loop went to slot 20 inclusive over a 20-slot grid; the port
    /// clamps to [`GOODS_SLOTS`].
    pub fn update_selector(&mut self, selected: Option<usize>, fresh: bool) {
        if self.state.selector.len() != GOODS_SLOTS {
            self.state.selector = vec![false; GOODS_SLOTS];
        }
        if fresh {
            for (index, flag) in self.state.selector.iter_mut().enumerate() {
                *flag = selected == Some(index);
            }
        } else if let Some(selected) = selected
            && selected < GOODS_SLOTS
        {
            self.state.selector[selected] = true;
        }
    }

    /// `SELECTTRIGGER($TRIGGER_GUID, $UPDATE)` (69612): load a trigger
    /// definition into the trade-trigger editor.
    ///
    /// Uses the explicit GUID (the original ignored it and re-read the list
    /// selection). With `update_goods_selection = true` the selector is
    /// cleared and every goods slot using this trigger is highlighted.
    pub fn select_trigger(
        &mut self,
        guid: Guid,
        update_goods_selection: bool,
    ) -> Result<TriggerSelection, DocklandsError> {
        let index = self
            .state
            .triggers
            .iter()
            .position(|row| row.guid == guid)
            .ok_or_else(|| DocklandsError::TriggerNotFound {
                guid: guid.to_string(),
            })?;
        let path = trigger_path_for_guid(&self.config.workspace_dir, guid)?;
        let info = trade_trigger_info_from_file(&path)?;
        self.state.selected_trigger = Some(index);
        self.state.trigger_editor.type_name = info.type_name.clone();
        self.state.trigger_editor.amount = info.amount.clone();
        self.state.trigger_editor.context = info.context.clone();
        self.state.trigger_editor.context_text = self.names.text_for_id(&info.context);
        self.refresh_trigger_button_state();
        let mut highlighted_slots = Vec::new();
        if update_goods_selection {
            self.update_selector(None, true);
            for slot in self.state.goods.slots_for_trigger(guid) {
                self.state.selector[slot] = true;
                highlighted_slots.push(slot);
            }
        }
        Ok(TriggerSelection {
            index,
            info,
            highlighted_slots,
        })
    }

    /// `CHECKGOODSBUTTONS` (69312): a goods button was clicked.
    ///
    /// If the slot has an unlock trigger, select that trigger definition
    /// (without resetting the selector), then mark the clicked slot selected.
    /// Nothing is selected when the slot is empty or its trigger is missing.
    pub fn check_goods_buttons(
        &mut self,
        slot: usize,
    ) -> Result<Option<TriggerSelection>, DocklandsError> {
        if slot >= GOODS_SLOTS {
            return Err(DocklandsError::InvalidSlot {
                slot,
                len: GOODS_SLOTS,
            });
        }
        let Some(entry) = self.state.goods.get(slot).cloned() else {
            return Ok(None);
        };
        // Only the clicked place is marked, also when its trigger is missing.
        self.update_selector(Some(slot), true);
        match self.select_trigger(entry.unlock, false) {
            Ok(selection) => Ok(Some(selection)),
            Err(DocklandsError::TriggerNotFound { .. }) => {
                self.state.selected_trigger = None;
                self.state.trigger_editor = TradeTriggerEditor::default();
                self.refresh_trigger_button_state();
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }

    // -- menu of a goods button (WM_COMMAND 45111-45267) ----------------------
    //
    // Every action changes the grid, saves the trader and shows it again. Each
    // returns whether something changed.

    fn edit_goods(
        &mut self,
        slot: usize,
        edit: impl FnOnce(&mut GoodsGrid) -> bool,
    ) -> Result<bool, DocklandsError> {
        if slot >= GOODS_SLOTS {
            return Err(DocklandsError::InvalidSlot {
                slot,
                len: GOODS_SLOTS,
            });
        }
        let trader = self
            .state
            .current_trader
            .as_ref()
            .map(|record| record.guid)
            .ok_or(DocklandsError::NoTraderSelected)?;
        let before = self.state.goods.clone();
        if !edit(&mut self.state.goods) {
            return Ok(false);
        }
        if let Err(error) = self.save_trade_trader() {
            self.state.goods = before;
            return Err(error);
        }
        self.select_trader(trader)?;
        Ok(true)
    }

    /// "Set level".
    pub fn set_goods_level(
        &mut self,
        slot: usize,
        level: TradeLevel,
    ) -> Result<bool, DocklandsError> {
        self.edit_goods(slot, |goods| match goods.get_mut(slot) {
            Some(entry) => {
                entry.level = level;
                true
            }
            None => false,
        })
    }

    /// A trigger dropped on a good (`WM_NOTIFY`, `LVN_BEGINDRAG`).
    pub fn set_goods_trigger(
        &mut self,
        slot: usize,
        trigger: Guid,
    ) -> Result<bool, DocklandsError> {
        self.edit_goods(slot, |goods| match goods.get_mut(slot) {
            Some(entry) => {
                entry.unlock = trigger;
                true
            }
            None => false,
        })
    }

    /// "Choose..." and "Add...": the good keeps level and trigger of its place.
    pub fn choose_goods(&mut self, slot: usize, good: Guid) -> Result<bool, DocklandsError> {
        self.edit_goods(slot, |goods| {
            let (level, unlock) = goods.level_and_trigger(slot);
            goods.slots[slot] = Some(GoodsEntry {
                good,
                level,
                unlock,
            });
            true
        })
    }

    /// "Insert...": only while the last place is free (45236).
    pub fn insert_goods(&mut self, slot: usize, good: Guid) -> Result<bool, DocklandsError> {
        self.edit_goods(slot, |goods| {
            let (level, unlock) = goods.level_and_trigger(slot);
            goods.insert(
                slot,
                GoodsEntry {
                    good,
                    level,
                    unlock,
                },
            )
        })
    }

    /// "Remove".
    pub fn remove_goods(&mut self, slot: usize) -> Result<bool, DocklandsError> {
        self.edit_goods(slot, |goods| goods.remove(slot))
    }

    /// "Move left".
    pub fn move_goods_left(&mut self, slot: usize) -> Result<bool, DocklandsError> {
        self.edit_goods(slot, |goods| goods.move_left(slot))
    }

    /// "Move right".
    pub fn move_goods_right(&mut self, slot: usize) -> Result<bool, DocklandsError> {
        self.edit_goods(slot, |goods| goods.move_right(slot))
    }

    // -- saving trader edits ------------------------------------------------

    /// `SAVETRADETRADER` (69391): the waiting time and the goods of the selected
    /// trader, grouped by trigger in the order of their first good.
    pub fn save_trade_trader(&mut self) -> Result<TradeTraderSave, DocklandsError> {
        let target = self
            .state
            .current_trader
            .as_ref()
            .map(|record| record.guid)
            .ok_or(DocklandsError::NoTraderSelected)?;
        self.state.goods.validate()?;
        let transfer_ms = min_to_sec(&self.state.transfer_time_text).saturating_mul(1000);

        // Build groups (unique triggers in first-appearance order) and trigger
        // metadata before touching the document.
        let mut order: Vec<Guid> = Vec::new();
        for entry in self.state.goods.slots.iter().flatten() {
            if !order.contains(&entry.unlock) {
                order.push(entry.unlock);
            }
        }
        let mut warnings = Vec::new();
        let mut groups: Vec<(Guid, TradeTriggerInfo, Vec<GoodsEntry>)> = Vec::new();
        for trigger in &order {
            let (info, warning) = self.trigger_info_or_default(*trigger)?;
            if let Some(warning) = warning {
                warnings.push(warning);
            }
            let trades: Vec<GoodsEntry> = self
                .state
                .goods
                .slots
                .iter()
                .flatten()
                .filter(|entry| entry.unlock == *trigger)
                .cloned()
                .collect();
            groups.push((*trigger, info, trades));
        }

        let path = self.config.trade_contract_path();
        let mut document = read_xml_file(&path)?;
        let feature = trade_feature_node(&document, &path)?;
        let traders =
            document
                .child(feature, "Traders")
                .ok_or_else(|| DocklandsError::MissingNode {
                    element: "Traders".to_owned(),
                    context: path.display().to_string(),
                })?;
        let matching: Vec<NodeId> = document
            .children_named(traders, "Item")
            .filter(|item| {
                child_text_trimmed(&document, *item, "TraderName")
                    .as_deref()
                    .and_then(parse_positive_guid_text)
                    == Some(target)
            })
            .collect();
        let trader_item = match matching.as_slice() {
            [] => {
                return Err(DocklandsError::TraderNotFound {
                    guid: target.to_string(),
                });
            }
            [single] => *single,
            _ => {
                return Err(DocklandsError::DuplicateTrader {
                    guid: target.to_string(),
                });
            }
        };

        // Waiting time: one TraderTransferTime on TradeContractFeature.
        set_unique_child_text(
            &mut document,
            feature,
            "TraderTransferTime",
            &transfer_ms.to_string(),
        )
        .map_err(edit_error)?;

        // Rebuild TradeLevels in place.
        let trade_levels = match document.child(trader_item, "TradeLevels") {
            Some(node) => {
                let extras: Vec<NodeId> = document
                    .children_named(trader_item, "TradeLevels")
                    .skip(1)
                    .collect();
                for extra in extras {
                    document.remove(extra).map_err(edit_error)?;
                }
                clear_children(&mut document, node).map_err(edit_error)?;
                node
            }
            None => {
                let node = document.new_element("TradeLevels").map_err(edit_error)?;
                append_pretty_child(&mut document, trader_item, node).map_err(edit_error)?;
                node
            }
        };
        for (trigger, info, trades) in &groups {
            let level_item = document.new_element("Item").map_err(edit_error)?;
            append_pretty_child(&mut document, trade_levels, level_item).map_err(edit_error)?;
            if !info.context.is_empty() {
                append_comment_child(
                    &mut document,
                    level_item,
                    &format!("Context: {}", self.names.text_for_id(&info.context)),
                )
                .map_err(edit_error)?;
            }
            if !info.amount.is_empty() {
                append_comment_child(
                    &mut document,
                    level_item,
                    &format!("Amount: {}", info.amount),
                )
                .map_err(edit_error)?;
            }
            if !info.type_name.is_empty() {
                append_comment_child(&mut document, level_item, &info.type_name)
                    .map_err(edit_error)?;
            }
            append_pretty_element(&mut document, level_item, "Unlock", &trigger.to_string())
                .map_err(edit_error)?;
            let trades_node = document.new_element("Trades").map_err(edit_error)?;
            append_pretty_child(&mut document, level_item, trades_node).map_err(edit_error)?;
            for entry in trades {
                let trade_item = document.new_element("Item").map_err(edit_error)?;
                append_pretty_child(&mut document, trades_node, trade_item).map_err(edit_error)?;
                append_pretty_element(&mut document, trade_item, "Good", &entry.good.to_string())
                    .map_err(edit_error)?;
                append_comment_child(
                    &mut document,
                    trade_item,
                    &self.names.text_for_id(&entry.good.to_string()),
                )
                .map_err(edit_error)?;
                if entry.level.needs_element() {
                    append_pretty_element(&mut document, trade_item, "Level", entry.level.as_str())
                        .map_err(edit_error)?;
                }
            }
        }

        write_xml_atomic(&path, &document)?;
        let transfer_time_text = ms_to_min_text(transfer_ms);
        self.state.transfer_time_text = transfer_time_text.clone();
        if let Some(record) = self.state.current_trader.as_mut() {
            record.levels = groups
                .iter()
                .map(|(trigger, _, trades)| TradeLevelRecord {
                    unlock: *trigger,
                    trades: trades
                        .iter()
                        .map(|entry| TradeGoodRecord {
                            good: entry.good,
                            level: entry.level.clone(),
                        })
                        .collect(),
                })
                .collect();
        }
        Ok(TradeTraderSave {
            trader: target,
            transfer_time_ms: transfer_ms,
            transfer_time_text,
            groups: groups.len(),
            goods: self.state.goods.len(),
            warnings,
        })
    }

    // -- add / delete trader -------------------------------------------------

    /// `ADDTRADER` (69263): create a trader with two new GUIDs, two text
    /// entries, copied default icons and a `TradeContractFeature/Traders/Item`
    /// record, then refresh and select it.
    ///
    /// The GUI's `GETUSERVALUES` "Name|Description" prompt is replaced by
    /// explicit arguments; a missing default-icon template, a missing
    /// `TradeContractFeature`, or an empty name is a structured error (the
    /// original copied nothing silently and still returned success).
    pub fn add_trader(
        &mut self,
        name: &str,
        description: &str,
    ) -> Result<TraderAddition, DocklandsError> {
        let name = name.trim();
        let description = description.trim();
        if name.is_empty() {
            return Err(DocklandsError::InvalidName {
                value: String::new(),
                reason: "trader name is empty".to_owned(),
            });
        }
        let clean = clean_string(name, CleanStringMode::Lower);
        if clean.is_empty() || clean == "." || clean == ".." || clean.trim_matches('_').is_empty() {
            return Err(DocklandsError::InvalidName {
                value: name.to_owned(),
                reason: "name is empty or only underscores after CLEANSTRING".to_owned(),
            });
        }
        let workspace = self.config.workspace_dir.clone();
        let icon_template = workspace.join(TRADER_ICON_TEMPLATE);
        let mood_template = workspace.join(TRADER_MOOD_TEMPLATE);
        for template in [&icon_template, &mood_template] {
            if !template.is_file() {
                return Err(DocklandsError::MissingFile(template.clone()));
            }
        }

        // Validate both XML documents before allocating or writing anything.
        let trade_path = self.config.trade_contract_path();
        let mut trade_document = read_xml_file(&trade_path)?;
        let feature = trade_feature_node(&trade_document, &trade_path)?;
        let text_path = self.config.workspace_texts_path();
        let mut text_document = if text_path.is_file() {
            read_xml_file(&text_path)?
        } else {
            new_modops_document()?
        };
        let text_root = modops_root(&text_document, &text_path)?;

        let icon_relative = format!("data/modgraphics/icons/icon_trader_{clean}.png");
        let mood_relative = format!("data/modgraphics/icons/bgr_trader_{clean}.png");
        let guid_name = self
            .registry
            .allocate_for(format!("Docklands trader name ({clean})"))?;
        let guid_desc = self
            .registry
            .allocate_for(format!("Docklands trader description ({clean})"))?;

        // ---- language file -------------------------------------------------
        let existing_text_modop = text_document.descendants_named(text_root, "ModOp").next();
        let text_modop = match existing_text_modop {
            Some(node) => node,
            None => {
                let node = text_document.new_element("ModOp").map_err(edit_error)?;
                text_document
                    .set_attr(node, "Type", "add")
                    .map_err(edit_error)?;
                text_document
                    .set_attr(node, "Path", "/TextExport/Texts")
                    .map_err(edit_error)?;
                append_pretty_child(&mut text_document, text_root, node).map_err(edit_error)?;
                node
            }
        };
        let stale_texts: Vec<NodeId> = text_document
            .descendants_named(text_root, "Text")
            .filter(|node| {
                text_document
                    .child_text(*node, "GUID")
                    .and_then(|text| parse_guid_text(&text))
                    .is_some_and(|guid| guid == guid_name || guid == guid_desc)
            })
            .collect();
        for stale in stale_texts {
            text_document.remove(stale).map_err(edit_error)?;
        }
        for (guid, text) in [(guid_name, name), (guid_desc, description)] {
            let entry = text_document.new_element("Text").map_err(edit_error)?;
            append_pretty_child(&mut text_document, text_modop, entry).map_err(edit_error)?;
            append_pretty_element(&mut text_document, entry, "GUID", &guid.to_string())
                .map_err(edit_error)?;
            append_pretty_element(&mut text_document, entry, "Text", text).map_err(edit_error)?;
        }

        // ---- trade-contract file ------------------------------------------
        let traders = match trade_document.child(feature, "Traders") {
            Some(node) => node,
            None => {
                let node = trade_document.new_element("Traders").map_err(edit_error)?;
                append_pretty_child(&mut trade_document, feature, node).map_err(edit_error)?;
                node
            }
        };
        let existing: Vec<NodeId> = trade_document
            .children_named(traders, "Item")
            .filter(|item| {
                child_text_trimmed(&trade_document, *item, "TraderName")
                    .as_deref()
                    .and_then(parse_positive_guid_text)
                    == Some(guid_name)
            })
            .collect();
        for stale in existing {
            trade_document.remove(stale).map_err(edit_error)?;
        }
        let item = trade_document.new_element("Item").map_err(edit_error)?;
        append_pretty_child(&mut trade_document, traders, item).map_err(edit_error)?;
        append_pretty_element(
            &mut trade_document,
            item,
            "TraderName",
            &guid_name.to_string(),
        )
        .map_err(edit_error)?;
        append_pretty_element(
            &mut trade_document,
            item,
            "TraderDesc",
            &guid_desc.to_string(),
        )
        .map_err(edit_error)?;
        append_pretty_element(&mut trade_document, item, "TraderIcon", &icon_relative)
            .map_err(edit_error)?;
        append_pretty_element(&mut trade_document, item, "TraderMoodImage", &mood_relative)
            .map_err(edit_error)?;
        let levels = trade_document
            .new_element("TradeLevels")
            .map_err(edit_error)?;
        append_pretty_child(&mut trade_document, item, levels).map_err(edit_error)?;

        // ---- icons ---------------------------------------------------------
        let destinations = [
            workspace.join(&icon_relative),
            workspace.join(&mood_relative),
            self.config.graphics_dir.join(&icon_relative),
            self.config.graphics_dir.join(&mood_relative),
        ];
        let sources = [
            &icon_template,
            &mood_template,
            &icon_template,
            &mood_template,
        ];
        for (source, destination) in sources.into_iter().zip(destinations.iter()) {
            if let Some(parent) = destination.parent() {
                fs::create_dir_all(parent).map_err(|error| io_error(parent, error))?;
            }
            fs::copy(source, destination).map_err(|error| io_error(source, error))?;
        }

        // ---- write ---------------------------------------------------------
        write_xml_atomic(&text_path, &text_document)?;
        write_xml_atomic(&trade_path, &trade_document)?;
        self.names.add_text(&guid_name.to_string(), name);
        self.names.add_text(&guid_desc.to_string(), description);
        self.refresh()?;
        let selection = self.select_trader(guid_name)?;
        Ok(TraderAddition {
            guid: guid_name,
            desc_guid: guid_desc,
            name: name.to_owned(),
            description: description.to_owned(),
            icon_relative,
            mood_relative,
            selected_index: selection.index,
        })
    }

    /// `DELETETRADER($DEL_GUID, $DEL_GUID1)` (69254): remove every
    /// trader item with this GUID, remove the text entries for the trader GUID
    /// and every `TraderDesc` GUID found in those items, then refresh.
    ///
    /// The description GUID(s) come from XML, not from the list's `Desc`
    /// column (the original trusted the column and built an unquoted XPath).
    /// Icon files are kept (shared/may be referenced elsewhere), as in the
    /// original.
    pub fn delete_trader(&mut self, guid: Guid) -> Result<TraderDeletion, DocklandsError> {
        let trade_path = self.config.trade_contract_path();
        let mut trade_document = read_xml_file(&trade_path)?;
        let feature = trade_feature_node(&trade_document, &trade_path)?;
        let traders = trade_document.child(feature, "Traders").ok_or_else(|| {
            DocklandsError::MissingNode {
                element: "Traders".to_owned(),
                context: trade_path.display().to_string(),
            }
        })?;
        let matching: Vec<NodeId> = trade_document
            .children_named(traders, "Item")
            .filter(|item| {
                child_text_trimmed(&trade_document, *item, "TraderName")
                    .as_deref()
                    .and_then(parse_positive_guid_text)
                    == Some(guid)
            })
            .collect();
        if matching.is_empty() {
            return Err(DocklandsError::TraderNotFound {
                guid: guid.to_string(),
            });
        }
        let mut text_guids: BTreeSet<String> = BTreeSet::new();
        text_guids.insert(guid.to_string());
        for item in &matching {
            if let Some(desc) = child_text_trimmed(&trade_document, *item, "TraderDesc")
                && !desc.is_empty()
            {
                // Legacy deleted the raw GUID text; accept it even if it is
                // not a canonical number.
                text_guids.insert(desc);
            }
        }
        let removed_traders = matching.len();
        for item in matching {
            trade_document.remove(item).map_err(edit_error)?;
        }
        // Parse and edit the language file before writing either file so a
        // malformed text XML cannot leave the trader deleted with its texts
        // still present.
        let text_path = self.config.workspace_texts_path();
        let mut text_update: Option<(Document, Vec<String>)> = None;
        if text_path.is_file() {
            let mut text_document = read_xml_file(&text_path)?;
            let text_root = modops_root(&text_document, &text_path)?;
            let stale: Vec<NodeId> = text_document
                .descendants_named(text_root, "Text")
                .filter(|node| {
                    text_document
                        .child_text(*node, "GUID")
                        .map(|text| text_guids.contains(text.trim()))
                        .unwrap_or(false)
                })
                .collect();
            let mut removed = Vec::new();
            if !stale.is_empty() {
                for node in stale {
                    if let Some(guid_text) = text_document.child_text(node, "GUID") {
                        removed.push(guid_text.trim().to_owned());
                    }
                    text_document.remove(node).map_err(edit_error)?;
                }
                removed.sort();
                removed.dedup();
            }
            text_update = Some((text_document, removed));
        }
        let removed_text_guids = text_update
            .as_ref()
            .map(|(_, removed)| removed.clone())
            .unwrap_or_default();
        write_xml_atomic(&trade_path, &trade_document)?;
        if let Some((text_document, _)) = text_update
            && !removed_text_guids.is_empty()
        {
            write_xml_atomic(&text_path, &text_document)?;
        }
        self.refresh()?;
        Ok(TraderDeletion {
            guid,
            removed_traders,
            removed_text_guids,
        })
    }

    // -- trigger definitions -------------------------------------------------

    /// `SAVETRADETRIGGER` (69345): write the trade-trigger editor values
    /// into the selected trigger definition file.
    ///
    /// * Only the four editor types are accepted; empty/invalid amounts and
    ///   non-numeric contexts are errors.
    /// * `ImportedGoodAmount` with an empty context uses `120008`.
    /// * The first `<Trigger>` in the file has all direct `<TriggerCondition>`
    ///   children replaced by one canonical condition; `TriggerSetup` and
    ///   unknown siblings are preserved.
    /// * `AlwaysTrue` writes `IsBaseAutoCreateAsset=1` and
    ///   `ConditionAlwaysTrue`; other types write
    ///   `Template=ConditionPlayerCounter` + `Values/ConditionPlayerCounter`.
    pub fn save_trade_trigger(&mut self, guid: Guid) -> Result<TriggerSaveOutcome, DocklandsError> {
        let editor = self.state.trigger_editor.clone();
        let kind = TradeTriggerKind::parse(&editor.type_name);
        if !kind.is_supported() {
            return Err(DocklandsError::UnsupportedTriggerType {
                value: editor.type_name.clone(),
            });
        }
        let amount: Option<u32> = if kind.uses_amount() {
            let value = parse_u32_text(&editor.amount).ok_or_else(|| {
                DocklandsError::InvalidTriggerAmount {
                    trigger_type: editor.type_name.clone(),
                    value: editor.amount.clone(),
                }
            })?;
            Some(value)
        } else {
            None
        };
        let context: Option<Guid> = if kind.uses_context() {
            let raw = editor.context.trim();
            let effective = if raw.is_empty() {
                DEFAULT_IMPORT_GOOD_CONTEXT
            } else {
                raw
            };
            let parsed = parse_positive_guid_text(effective).ok_or_else(|| {
                DocklandsError::InvalidTriggerContext {
                    value: editor.context.clone(),
                }
            })?;
            Some(parsed)
        } else {
            None
        };

        let path = trigger_path_for_guid(&self.config.workspace_dir, guid)?;
        let mut document = read_xml_file(&path)?;
        let root = modops_root(&document, &path)?;
        let trigger = document
            .descendants_named(root, "Trigger")
            .next()
            .ok_or_else(|| DocklandsError::MissingNode {
                element: "Trigger".to_owned(),
                context: path.display().to_string(),
            })?;
        let old_conditions: Vec<NodeId> = document
            .children_named(trigger, "TriggerCondition")
            .collect();
        for node in old_conditions {
            document.remove(node).map_err(edit_error)?;
        }
        let condition = document
            .new_element("TriggerCondition")
            .map_err(edit_error)?;
        append_pretty_child(&mut document, trigger, condition).map_err(edit_error)?;
        if kind == TradeTriggerKind::AlwaysTrue {
            append_pretty_element(&mut document, condition, "IsBaseAutoCreateAsset", "1")
                .map_err(edit_error)?;
            let values = document.new_element("Values").map_err(edit_error)?;
            append_pretty_child(&mut document, condition, values).map_err(edit_error)?;
            append_pretty_element(&mut document, values, "Condition", "").map_err(edit_error)?;
            append_pretty_element(&mut document, values, "ConditionAlwaysTrue", "")
                .map_err(edit_error)?;
        } else {
            append_pretty_element(
                &mut document,
                condition,
                "Template",
                "ConditionPlayerCounter",
            )
            .map_err(edit_error)?;
            let values = document.new_element("Values").map_err(edit_error)?;
            append_pretty_child(&mut document, condition, values).map_err(edit_error)?;
            append_pretty_element(&mut document, values, "Condition", "").map_err(edit_error)?;
            let counter = document
                .new_element("ConditionPlayerCounter")
                .map_err(edit_error)?;
            append_pretty_child(&mut document, values, counter).map_err(edit_error)?;
            append_pretty_element(&mut document, counter, "PlayerCounter", kind.as_str())
                .map_err(edit_error)?;
            append_pretty_element(
                &mut document,
                counter,
                "CounterAmount",
                &amount.unwrap_or(0).to_string(),
            )
            .map_err(edit_error)?;
            if let Some(context) = context {
                append_pretty_element(&mut document, counter, "Context", &context.to_string())
                    .map_err(edit_error)?;
            }
        }
        write_xml_atomic(&path, &document)?;

        let info = TradeTriggerInfo {
            type_name: kind.as_str().to_owned(),
            amount: amount.map(|value| value.to_string()).unwrap_or_default(),
            context: context.map(|value| value.to_string()).unwrap_or_default(),
        };
        self.state.trigger_editor.type_name = info.type_name.clone();
        self.state.trigger_editor.amount = info.amount.clone();
        self.state.trigger_editor.context = info.context.clone();
        self.state.trigger_editor.context_text = self.names.text_for_id(&info.context);
        self.refresh_trigger_button_state();
        if let Some(index) = self.state.triggers.iter().position(|row| row.guid == guid) {
            self.state.selected_trigger = Some(index);
        }
        Ok(TriggerSaveOutcome { guid, path, info })
    }

    /// `SAVENEWTRADETRIGGER` (69330): copy the `1620000105` template to
    /// a new `<GUID> [ImportTrader_<clean name>].xml`, replace the asset GUID,
    /// update the list and select the new trigger.
    ///
    /// The template is validated first, the name is cleaned with
    /// `CLEANSTRING` (`$LOW = 1`), and a missing template or empty name is an
    /// error instead of a silent success.
    pub fn new_trade_trigger(&mut self, name: &str) -> Result<TriggerCreation, DocklandsError> {
        let name = name.trim();
        let clean = clean_string(name, CleanStringMode::Lower);
        if clean.is_empty() || clean == "." || clean == ".." || clean.trim_matches('_').is_empty() {
            return Err(DocklandsError::InvalidName {
                value: name.to_owned(),
                reason: "trigger name is empty or only underscores after CLEANSTRING".to_owned(),
            });
        }
        let template = trigger_template_path(&self.config.workspace_dir)?;
        let mut document = read_xml_file(&template)?;
        let root = modops_root(&document, &template)?;
        let standards: Vec<NodeId> = document.descendants_named(root, "Standard").collect();
        let standard = *standards
            .first()
            .ok_or_else(|| DocklandsError::MissingNode {
                element: "Standard".to_owned(),
                context: template.display().to_string(),
            })?;
        let guid = self
            .registry
            .allocate_for(format!("ImportTrader trigger ({clean})"))?;
        set_unique_child_text(&mut document, standard, "GUID", &guid.to_string())
            .map_err(edit_error)?;
        let file_name = trade_trigger_file_name(guid, &clean);
        let path = self.config.workspace_dir.join(&file_name);
        if path.exists() {
            return Err(DocklandsError::ModExists(path));
        }
        write_xml_atomic(&path, &document)?;
        self.update_trigger_list()?;
        self.select_trigger(guid, false)?;
        Ok(TriggerCreation {
            guid,
            name: clean,
            path,
        })
    }

    // -- trigger file maintenance --------------------------------------------

    /// `DELETETRIGGER` (69909): delete the workspace trigger definition
    /// with this exact GUID and refresh the list.
    ///
    /// A missing selection/empty GUID can no longer delete an unrelated XML
    /// file: the target is resolved by exact GUID among `*ImportTrader*.xml`
    /// files only.
    pub fn delete_trigger(&mut self, guid: Guid) -> Result<(), DocklandsError> {
        let path = trigger_path_for_guid(&self.config.workspace_dir, guid)?;
        fs::remove_file(&path).map_err(|error| io_error(&path, error))?;
        self.update_trigger_list()?;
        self.state.trigger_editor = TradeTriggerEditor::default();
        self.refresh_trigger_button_state();
        Ok(())
    }

    /// `RESTORETRADERS(-1)` (69889): copy the selected source
    /// (`TradeContractFeature` or `TradeContractFeatureBonus`) over the
    /// workspace file and copy the optional `config`/`modgraphics` source
    /// folders when present.
    pub fn restore_traders(&mut self) -> Result<RestoreOutcome, DocklandsError> {
        let source = source_file_path(&self.config);
        if !source.is_file() {
            return Err(DocklandsError::MissingFile(source));
        }
        fs::create_dir_all(&self.config.workspace_dir)
            .map_err(|error| io_error(&self.config.workspace_dir, error))?;
        let destination = self.config.trade_contract_path();
        fs::copy(&source, &destination).map_err(|error| io_error(&source, error))?;
        let mut files = vec![destination];
        for subdirectory in ["config", "modgraphics"] {
            let from = self.config.source_dir.join(subdirectory);
            if from.is_dir() {
                let to = self.config.workspace_dir.join(subdirectory);
                copy_tree(&from, &to, &|_| false)?;
                files.push(to);
            }
        }
        Ok(RestoreOutcome {
            files,
            note: format!("restored traders from {}", source.display()),
        })
    }

    /// `RESTORETRIGGERS(-1)` (69897): replace every workspace
    /// `*ImportTrader*.xml` with the source folder's definitions and refresh
    /// the trigger list.
    pub fn restore_triggers(&mut self) -> Result<RestoreOutcome, DocklandsError> {
        let source = self.config.source_dir.clone();
        if !source.is_dir() {
            return Err(DocklandsError::MissingFile(source));
        }
        fs::create_dir_all(&self.config.workspace_dir)
            .map_err(|error| io_error(&self.config.workspace_dir, error))?;
        let mut removed = 0usize;
        for (name, path) in list_files(&self.config.workspace_dir)? {
            if is_trigger_xml_name(&name) {
                fs::remove_file(&path).map_err(|error| io_error(&path, error))?;
                removed += 1;
            }
        }
        let mut files = Vec::new();
        for (name, path) in list_files(&source)? {
            if !is_trigger_xml_name(&name) {
                continue;
            }
            let destination = self.config.workspace_dir.join(&name);
            fs::copy(&path, &destination).map_err(|error| io_error(&path, error))?;
            files.push(destination);
        }
        self.update_trigger_list()?;
        Ok(RestoreOutcome {
            files,
            note: format!(
                "removed {removed} workspace trigger file(s); restored definitions from {}",
                source.display()
            ),
        })
    }

    /// `RESTORETRIGGERS($NUM)` with a selected row:
    /// restore one trigger definition from the source folder by exact GUID.
    ///
    /// The legacy function used the GUI list selection and `FILEFULLNAME` with
    /// a raw `$ID`; here the GUID is explicit and must match a source
    /// `<GUID> [ImportTrader_...].xml`.
    pub fn restore_trigger(&mut self, guid: Guid) -> Result<RestoreOutcome, DocklandsError> {
        let source = self.config.source_dir.clone();
        let mut matches: Vec<(String, PathBuf)> = list_files(&source)?
            .into_iter()
            .filter(|(name, _)| {
                is_trigger_xml_name(name)
                    && parse_trigger_filename(name).is_some_and(|(file_guid, _)| file_guid == guid)
            })
            .collect();
        let (name, path) = match matches.len() {
            0 => {
                return Err(DocklandsError::TriggerNotFound {
                    guid: guid.to_string(),
                });
            }
            1 => matches.remove(0),
            _ => {
                return Err(DocklandsError::DuplicateTrigger {
                    guid: guid.to_string(),
                    files: matches.into_iter().map(|(name, _)| name).collect(),
                });
            }
        };
        fs::create_dir_all(&self.config.workspace_dir)
            .map_err(|error| io_error(&self.config.workspace_dir, error))?;
        let destination = self.config.workspace_dir.join(&name);
        fs::copy(&path, &destination).map_err(|error| io_error(&path, error))?;
        self.update_trigger_list()?;
        Ok(RestoreOutcome {
            files: vec![destination],
            note: format!("restored trigger {guid} from {}", path.display()),
        })
    }

    /// `RESTOREDOCKLANDS` (69915): reset the Docklands workspace
    /// (`601470`, `DocklandsTrigger.xml`, `data`) from the source folder and
    /// reset the dock trigger state to
    /// [`default_docklands_trigger_state`].
    pub fn restore_docklands(&mut self) -> Result<RestoreOutcome, DocklandsError> {
        let source_dir = self.config.source_dir.clone();
        let main_source = source_dir.join(DOCKLAND_MAIN_FILE);
        let trigger_source = source_dir.join(DOCKLANDS_TRIGGER_FILE);
        if !main_source.is_file() {
            return Err(DocklandsError::MissingFile(main_source));
        }
        if !trigger_source.is_file() {
            return Err(DocklandsError::MissingFile(trigger_source));
        }
        fs::create_dir_all(&self.config.workspace_dir)
            .map_err(|error| io_error(&self.config.workspace_dir, error))?;
        let main_destination = self.config.dockland_main_path();
        fs::copy(&main_source, &main_destination).map_err(|error| io_error(&main_source, error))?;
        let trigger_destination = self.config.docklands_trigger_path();
        fs::copy(&trigger_source, &trigger_destination)
            .map_err(|error| io_error(&trigger_source, error))?;
        let mut files = vec![main_destination, trigger_destination];
        let data_source = source_dir.join("data");
        if data_source.is_dir() {
            let data_destination = self.config.workspace_dir.join("data");
            copy_tree(&data_source, &data_destination, &|_| false)?;
            files.push(data_destination);
        }
        self.state.trigger_state = default_docklands_trigger_state();
        Ok(RestoreOutcome {
            files,
            note: "restored 601470, DocklandsTrigger.xml, data and the default dock trigger state"
                .to_owned(),
        })
    }

    /// `$BTTRADERRESTORE`: `RESTORETRADERS(-1)` +
    /// `RESTOREDOCKLANDS` + `UPDATEDOCKLANDS` (trigger definitions are not
    /// touched, matching the original button).
    pub fn restore_all_settings(&mut self) -> Result<RestoreOutcome, DocklandsError> {
        let traders = self.restore_traders()?;
        let docklands = self.restore_docklands()?;
        let refresh = self.refresh()?;
        let mut files = traders.files;
        files.extend(docklands.files);
        Ok(RestoreOutcome {
            files,
            note: format!(
                "{}; {}; refreshed {} trader(s) and {} trigger(s)",
                traders.note, docklands.note, refresh.trader_count, refresh.trigger_count
            ),
        })
    }

    // -- docklands save ------------------------------------------------------

    fn render_docklands_trigger(
        &mut self,
    ) -> Result<(String, Vec<Guid>, Vec<String>), DocklandsError> {
        let trigger_path = self.config.docklands_trigger_path();
        let mut warnings = Vec::new();
        let mut existing: Vec<Guid> = Vec::new();
        if trigger_path.is_file() {
            match read_trigger_state_file(&trigger_path) {
                Ok(read) => existing = read.trigger_guids,
                Err(error) => warnings.push(format!(
                    "existing {} could not be read; fresh trigger GUIDs are allocated: {error}",
                    trigger_path.display()
                )),
            }
        }
        // A malformed existing trigger file could repeat a GUID; reusing it
        // would write duplicate trigger assets. Fall back to fresh allocation
        // (and report it) instead.
        let mut seen_existing: BTreeSet<Guid> = BTreeSet::new();
        if existing
            .iter()
            .any(|guid| guid.value() == 0 || !seen_existing.insert(*guid))
        {
            warnings.push(
                "existing DocklandsTrigger.xml repeats or omits trigger GUIDs; fresh trigger GUIDs are allocated"
                    .to_owned(),
            );
            existing.clear();
        }
        let fragments = docklands_trigger_fragments(&self.state.trigger_state);
        let mut names = TriggerNames::new();
        names.insert(
            DOCKLAND_MAIN_GUID,
            self.names.text_for_id(&DOCKLAND_MAIN_GUID.to_string()),
        );
        let options = TriggerOutputOptions::default();
        let mut xml = String::from("<ModOps>\n");
        let mut guids = Vec::new();
        for (index, (fragment, _role)) in fragments.iter().enumerate() {
            let guid = match existing.get(index) {
                Some(guid) => {
                    self.registry.insert(*guid, "existing DocklandsTrigger.xml");
                    *guid
                }
                None => self
                    .registry
                    .allocate_for(format!("Docklands trigger {}", index + 1))?,
            };
            xml.push_str(&render_trigger_fragment(
                fragment,
                DOCKLAND_MAIN_GUID,
                guid,
                &options,
                &names,
            ));
            guids.push(guid);
        }
        if self.config.create_reset_trigger {
            // XML_OUTPUTTRIGGERRESET (54682)
            let guid = match existing.get(fragments.len()) {
                Some(guid) => *guid,
                None => self.registry.allocate_for("trigger reset")?,
            };
            xml.push_str(&render_trigger_reset_modop(guid, &guids));
            guids.push(guid);
        }
        xml.push_str("</ModOps>\n");
        parse_xml_bytes(xml.as_bytes(), &trigger_path)?;
        Ok((xml, guids, warnings))
    }

    /// `SAVEDOCKLANDS` (69548): write costs and module limits into
    /// `601470`, trade-upgrade fields into `TradeContractFeature`, regenerate
    /// `DocklandsTrigger.xml` (reusing existing trigger GUIDs) and write the
    /// `_tTriggers/601470.xml` cache.
    ///
    /// The trader records/transfer time are written separately by
    /// [`save_trade_trader`](Self::save_trade_trader); see
    /// [`save_all`](Self::save_all).
    pub fn save_docklands(&mut self) -> Result<DocklandsSaveOutcome, DocklandsError> {
        let main_path = self.config.dockland_main_path();
        let mut main_document = read_xml_file(&main_path)?;
        let cost_rows = self
            .state
            .costs
            .write_document(&mut main_document)?
            .items_written;
        let module_nodes_written =
            apply_module_limits(&mut main_document, &main_path, &self.state.modules)?;

        let trade_path = self.config.trade_contract_path();
        let mut trade_document = read_xml_file(&trade_path)?;
        let upgrade_nodes_written =
            apply_trade_upgrades(&mut trade_document, &trade_path, &self.state.trade_upgrades)?;

        let (trigger_xml, trigger_guids, mut warnings) = self.render_docklands_trigger()?;
        let trigger_path = self.config.docklands_trigger_path();

        write_xml_atomic(&main_path, &main_document)?;
        write_xml_atomic(&trade_path, &trade_document)?;
        write_bytes_atomic(&trigger_path, trigger_xml.as_bytes())?;

        let cache_store = TriggerCacheStore::new(&self.config.editor_files_dir)
            .with_base_guid(self.config.base_guid);
        let trigger_cache_path =
            match cache_store.save_state(DOCKLAND_MAIN_GUID, &self.state.trigger_state, true)? {
                crate::triggers::TriggerCacheSave::Saved { path } => path,
                crate::triggers::TriggerCacheSave::SkippedRetail => {
                    cache_store.cache_path(DOCKLAND_MAIN_GUID)
                }
            };
        if trigger_cache_path.parent().is_none() {
            warnings.push("trigger cache path has no parent directory".to_owned());
        }
        Ok(DocklandsSaveOutcome {
            dockland_path: main_path,
            cost_rows,
            module_nodes_written,
            trade_path,
            upgrade_nodes_written,
            trigger_path,
            trigger_guids,
            trigger_cache_path,
            warnings,
        })
    }

    /// `$BTTRADERSAVE` and `$BTCLOSE` with autosave: `SAVEDOCKLANDS()`
    /// followed by `SAVETRADETRADER()`. When no trader is selected the latter
    /// is skipped (the legacy function returned silently).
    pub fn save_all(&mut self) -> Result<SaveAllOutcome, DocklandsError> {
        let docklands = self.save_docklands()?;
        let trader = if self.state.selected_trader.is_some() && self.state.current_trader.is_some()
        {
            Some(self.save_trade_trader()?)
        } else {
            None
        };
        Ok(SaveAllOutcome { docklands, trader })
    }

    /// `$CBBONUSMODS`: switch the trader source between the
    /// normal and bonus `TradeContractFeature` files.
    ///
    /// The source file is copied over the workspace file immediately (as the
    /// original did) and the state is refreshed, so unsaved trader edits are
    /// discarded; a GUI should confirm this when edits exist.
    pub fn set_bonus_mode(&mut self, enabled: bool) -> Result<RestoreOutcome, DocklandsError> {
        self.config.bonus_mod_docklands = enabled;
        let source = source_file_path(&self.config);
        if !source.is_file() {
            return Err(DocklandsError::MissingFile(source));
        }
        fs::create_dir_all(&self.config.workspace_dir)
            .map_err(|error| io_error(&self.config.workspace_dir, error))?;
        let destination = self.config.trade_contract_path();
        fs::copy(&source, &destination).map_err(|error| io_error(&source, error))?;
        self.refresh()?;
        Ok(RestoreOutcome {
            files: vec![destination],
            note: format!(
                "bonus traders {}; copied from {}",
                if enabled { "enabled" } else { "disabled" },
                source.display()
            ),
        })
    }

    /// `LOADDOCKLANDS` (69528): replace the workspace with a mod of `new_mods`.
    pub fn import_mod(&mut self, package: &Path) -> Result<RefreshSummary, DocklandsError> {
        unpack_mod_into(
            package,
            &self.config.workspace_dir,
            &[DOCKLAND_MAIN_FILE, TRADE_CONTRACT_FILE],
        )?;
        self.collect_workspace_guids();
        self.refresh()
    }

    /// `$BTEXPORT` (69231): save everything and write the mod folder `target`.
    pub fn export_mod(&mut self, target: &Path) -> Result<SaveAllOutcome, DocklandsError> {
        let saved = self.save_all()?;
        export_workspace(&self.config.workspace_dir, target, DOCKLANDS_MOD_TYPE)?;
        Ok(saved)
    }
}
