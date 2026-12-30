//! The state behind the Docklands window.

use super::*;

mod goods;
mod open;
mod restore;
mod save;
mod selection;
mod traders;
mod triggers;

pub use open::*;
pub use restore::*;
pub use save::*;
pub use selection::*;
pub use traders::*;
pub use triggers::*;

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
}
