//! The state behind the Docklands window.

use super::*;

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
        let trigger_xml = crate::triggers::beautify_triggers(&trigger_xml)?;
        let trigger_path = self.config.docklands_trigger_path();

        write_xml_atomic(&main_path, &main_document)?;
        write_xml_atomic(&trade_path, &trade_document)?;
        let trigger_xml = beautified(&trigger_xml, &trigger_path)?;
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
