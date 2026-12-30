//! Writing the mod, import and export.

use super::*;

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

impl DocklandsController {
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
