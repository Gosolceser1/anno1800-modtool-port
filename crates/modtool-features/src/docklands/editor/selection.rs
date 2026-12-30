//! What the window shows of the chosen trader and trigger.

use super::*;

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

impl DocklandsController {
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
    pub(super) fn trigger_info_or_default(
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
    pub(super) fn refresh_trigger_button_state(&mut self) {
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
}
