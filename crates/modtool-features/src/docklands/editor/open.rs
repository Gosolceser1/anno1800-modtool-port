//! Reading the workspace: traders, triggers and used GUIDs.

use modtool_mods::guid_list;

use super::*;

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

impl DocklandsController {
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
                if let Some(raw) = document.attr(modop, "GUID") {
                    for token in guid_list(&raw) {
                        if let Some(guid) = parse_guid_text(token) {
                            self.registry.insert(guid, format!("workspace {name}"));
                        }
                    }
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
        let feature = required_descendant(&trade_document, &trade_path, "TradeContractFeature")?;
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
}
