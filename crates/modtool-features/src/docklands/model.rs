//! The data of contracts, traders and modules.

use super::*;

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
    pub(super) fn level_and_trigger(&self, slot: usize) -> (TradeLevel, Guid) {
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

    /// The five rarities in XML order.
    pub const ALL: [TradeRarity; 5] = [
        Self::Common,
        Self::Uncommon,
        Self::Rare,
        Self::Epic,
        Self::Legendary,
    ];

    /// `back_<quality>.bmp`.
    pub fn backdrop_file(self) -> String {
        format!("back_{}.bmp", self.as_str().to_ascii_lowercase())
    }

    /// Index in XML order `0..=4`.
    pub const fn index(self) -> usize {
        match self {
            Self::Common => 0,
            Self::Uncommon => 1,
            Self::Rare => 2,
            Self::Epic => 3,
            Self::Legendary => 4,
        }
    }

    /// Parse an index `0..=4`.
    pub const fn from_index(index: usize) -> Option<Self> {
        match index {
            0 => Some(Self::Common),
            1 => Some(Self::Uncommon),
            2 => Some(Self::Rare),
            3 => Some(Self::Epic),
            4 => Some(Self::Legendary),
            _ => None,
        }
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
