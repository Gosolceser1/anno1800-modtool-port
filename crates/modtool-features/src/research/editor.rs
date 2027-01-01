//! The state behind the Research window.

use super::*;

/// Result of toggling the "Bonus Mods" checkbox.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BonusToggleReport {
    /// `$G_BONUS_MOD_RESEARCH` after the toggle.
    pub enabled: bool,
    /// Bonus files copied into the working directory (when enabling).
    pub copied_files: Vec<PathBuf>,
    /// Files deleted from the working directory (when disabling).
    pub removed_files: Vec<PathBuf>,
    /// Number of list rows after the refresh.
    pub list_rows: usize,
    /// Non-fatal problems.
    pub warnings: Vec<String>,
}

/// The Research editor without its window.
#[derive(Debug, Clone)]
pub struct ResearchEditor {
    pub layout: ResearchLayout,
    pub data: ResearchData,
    /// Names of the research objects.
    pub names: NameTable,
    /// `$G_BONUS_MOD_RESEARCH`
    pub bonus_mods: bool,
    /// The five input fields and their ticks.
    pub form: GodlikeForm,
    pub checks: GodlikeChecks,
    /// GUIDs in use, for the trigger of the institute.
    pub registry: GuidRegistry,
    pub trigger_options: TriggerCreateOptions,
    pub trigger_names: TriggerNames,
    /// The `EditorFiles` folder that remembers the trigger (`SAVETRIGGERS`).
    pub trigger_cache: PathBuf,
}

impl ResearchEditor {
    pub fn new(layout: ResearchLayout, names: NameTable, bonus_mods: bool) -> Self {
        Self {
            trigger_cache: layout.app_dir().join("EditorFiles"),
            layout,
            data: ResearchData::default(),
            names,
            bonus_mods,
            form: GodlikeForm::default(),
            checks: GodlikeChecks::ALL,
            registry: GuidRegistry::new(),
            trigger_options: TriggerCreateOptions::default(),
            trigger_names: TriggerNames::new(),
        }
    }

    /// Copy missing files (`RESTORERESEARCH(0)`) and load all.
    pub fn open(&mut self) -> Result<UpdateReport, ResearchError> {
        restore_research(&self.layout, self.bonus_mods, false)?;
        self.reload()
    }

    /// `UPDATERESEARCH` (70332). The remembered trigger is only looked up when
    /// the window opens (`FINDTRIGGERS`), so that a restore shows the defaults.
    pub fn reload(&mut self) -> Result<UpdateReport, ResearchError> {
        self.form = GodlikeForm::default();
        update_research_state(&self.layout, self.bonus_mods, &mut self.data)
    }

    /// `REFRESHGODLIKES`: list rows for the current dictionary and bonus flag.
    pub fn refresh_godlikes(&self) -> Vec<GodlikeListRow> {
        refresh_godlikes(&self.names, self.bonus_mods)
    }

    /// `UPDATEONERESEARCH`: select a list target and return its form data.
    pub fn select(&mut self, target: &GodlikeTarget) -> Result<GodlikeSelection, ResearchError> {
        let selection = update_one_research(&self.data, target, &self.names)?;
        self.form = selection.form.clone();
        Ok(selection)
    }

    /// `SAVEONERESEARCH` for one target using the current form/checkbox state.
    pub fn save_one(
        &mut self,
        target: &GodlikeTarget,
        update: bool,
    ) -> Result<SavedGodlike, ResearchError> {
        let saved = save_one_research(&mut self.data, target, &self.form, self.checks, update)?;
        self.form = saved.form.clone();
        Ok(saved)
    }

    /// The "Save to selected" / auto-save handler (source 70138–70154): apply
    /// the current form to every ticked row, in list order.
    ///
    /// Targets are validated before any row is modified, so an unknown GUID
    /// cannot leave a half-applied batch.
    pub fn save_selected(
        &mut self,
        targets: &[GodlikeTarget],
        auto_mode: bool,
    ) -> Result<Vec<SavedGodlike>, ResearchError> {
        for target in targets {
            if self.data.target_cost(target).is_none() {
                return Err(ResearchError::UnknownTarget(target.key()));
            }
        }
        let update = !auto_mode;
        let mut saved = Vec::with_capacity(targets.len());
        for target in targets {
            saved.push(self.save_one(target, update)?);
        }
        Ok(saved)
    }

    /// `LOADRESEARCH` (69535): replace the work with a mod of `new_mods`.
    pub fn import_mod(&mut self, package: &Path) -> Result<UpdateReport, ResearchError> {
        self.layout.validate_work_dir()?;
        unpack_mod_into(package, self.layout.work_dir(), &[RESEARCH_FEATURE_FILE])?;
        self.data = ResearchData::default();
        self.reload()
    }

    /// `$BTEXPORTRESEARCH` (70224): save and write the mod folder `target`.
    pub fn export_mod(&mut self, target: &Path) -> Result<SaveReport, ResearchError> {
        let report = self.save_research()?;
        export_workspace(self.layout.work_dir(), target, "Research settings")?;
        Ok(report)
    }

    /// `BTRESTORERESEARCH` handler (source 70190–70200): force-restore the
    /// working set, reset the trigger defaults and reload.
    pub fn restore(&mut self) -> Result<(RestoreReport, UpdateReport), ResearchError> {
        let restore = restore_research(&self.layout, self.bonus_mods, true)?;
        self.data = ResearchData::default();
        let update = self.reload()?;
        Ok((restore, update))
    }

    /// "Bonus Mods" checkbox handler (source 70158–70167): enable copies
    /// `GodlikeBonus/2000006*.xml` into the working directory, disable removes
    /// the matching working files, then UPDATERESEARCH/REFRESHGODLIKES.
    pub fn toggle_bonus_mods(&mut self, enabled: bool) -> Result<BonusToggleReport, ResearchError> {
        self.bonus_mods = enabled;
        let mut report = BonusToggleReport {
            enabled,
            ..BonusToggleReport::default()
        };
        if enabled {
            let source_dir = self.layout.editor_files().join("GodlikeBonus");
            if source_dir.is_dir() {
                fs::create_dir_all(self.layout.work_dir())
                    .map_err(|source| io_error(self.layout.work_dir(), source))?;
                let mut files: Vec<PathBuf> = fs::read_dir(&source_dir)
                    .map_err(|source| io_error(&source_dir, source))?
                    .filter_map(Result::ok)
                    .filter(modtool_core::files::is_file)
                    .map(|entry| entry.path())
                    .filter(|path| {
                        path.file_name()
                            .and_then(|name| name.to_str())
                            .is_some_and(|name| {
                                name.starts_with(BONUS_MOD_FILE_PREFIX)
                                    && name.to_ascii_lowercase().ends_with(".xml")
                            })
                    })
                    .collect();
                files.sort_by_cached_key(|path| {
                    modtool_core::files::windows_order_key(
                        &path.file_name().unwrap_or_default().to_string_lossy(),
                    )
                });
                for file in files {
                    let Some(name) = file.file_name() else {
                        continue;
                    };
                    let destination = self.layout.work_dir().join(name);
                    if destination.exists() {
                        // FileCopy default (no overwrite) behaviour.
                        continue;
                    }
                    fs::copy(&file, &destination)
                        .map_err(|source| io_error(&destination, source))?;
                    report.copied_files.push(destination);
                }
            } else {
                report.warnings.push(format!(
                    "GodlikeBonus directory not found: {}",
                    source_dir.display()
                ));
            }
        } else {
            let work_dir = self.layout.work_dir().to_path_buf();
            if work_dir.is_dir() {
                let mut files: Vec<PathBuf> = fs::read_dir(&work_dir)
                    .map_err(|source| io_error(&work_dir, source))?
                    .filter_map(Result::ok)
                    .filter(modtool_core::files::is_file)
                    .map(|entry| entry.path())
                    .filter(|path| {
                        path.file_name()
                            .and_then(|name| name.to_str())
                            .is_some_and(|name| {
                                name.starts_with(BONUS_MOD_FILE_PREFIX)
                                    && name.to_ascii_lowercase().ends_with(".xml")
                            })
                    })
                    .collect();
                files.sort_by_cached_key(|path| {
                    modtool_core::files::windows_order_key(
                        &path.file_name().unwrap_or_default().to_string_lossy(),
                    )
                });
                for file in files {
                    fs::remove_file(&file).map_err(|source| io_error(&file, source))?;
                    report.removed_files.push(file);
                }
            }
        }
        prepare_godlike_balance_copies(&self.layout)?;
        let update = self.reload()?;
        report.warnings.extend(update.warnings);
        report.list_rows = self.refresh_godlikes().len();
        Ok(report)
    }

    /// Write one population GUID into the `ResearchFeature` asset
    /// (`ResearchPopulation` or `ItemCraftingWorkforce`).
    fn set_research_feature_guid(
        &mut self,
        element: &str,
        guid: &str,
    ) -> Result<bool, ResearchError> {
        if guid.is_empty() {
            return Ok(false);
        }
        let feature_file = find_research_feature_file(&self.layout)?.ok_or_else(|| {
            ResearchError::MissingFile(self.layout.work_dir().join(RESEARCH_FEATURE_FILE))
        })?;
        let mut document = read_document(&feature_file)?;
        let parents = xpath_nodes(&document, "//ResearchFeature")?;
        if parents.is_empty() {
            return Err(ResearchError::NoMatch {
                xpath: "//ResearchFeature".to_owned(),
            });
        }
        xml_delete_nodes(&mut document, &format!("//ResearchFeature/{element}"))?;
        for parent in parents {
            let node = document.new_element(element)?;
            document.set_text_content(node, guid)?;
            document.append_child(parent, node)?;
        }
        write_modops(&feature_file, &document.to_string())?;
        Ok(true)
    }

    /// `$BTRESEARCHPOPULATION` quick-load result handler (source 70170–70179):
    /// write `ResearchFeature/ResearchPopulation`.
    pub fn set_research_population(&mut self, guid: &str) -> Result<bool, ResearchError> {
        if !self.set_research_feature_guid("ResearchPopulation", guid)? {
            return Ok(false);
        }
        self.data.research_population = guid.to_owned();
        Ok(true)
    }

    /// `$BTCRAFTINGPOPULATION` quick-load result handler (source 70180–70189):
    /// write `ResearchFeature/ItemCraftingWorkforce`.
    pub fn set_crafting_population(&mut self, guid: &str) -> Result<bool, ResearchError> {
        if !self.set_research_feature_guid("ItemCraftingWorkforce", guid)? {
            return Ok(false);
        }
        self.data.item_crafting_workforce = guid.to_owned();
        Ok(true)
    }

    /// `SAVERESEARCH` (70246) with the trigger of the institute.
    pub fn save_research(&mut self) -> Result<SaveReport, ResearchError> {
        let mut report = save_research_data(&self.layout, &mut self.data)?;
        let path = self.layout.work_dir().join(RESEARCH_TRIGGER_FILE);
        self.release_trigger_guids(&path);
        let asset = Guid::new(RESEARCH_CENTER);
        create_trigger_file(
            &path,
            &mut self.registry,
            asset,
            &self.data.trigger_state,
            &self.trigger_options,
            &self.trigger_names,
        )?;
        report.trigger_file = Some(path);
        TriggerCacheStore::new(&self.trigger_cache).save_state(
            asset,
            &self.data.trigger_state,
            true,
        )?;
        Ok(report)
    }

    /// The trigger file is written again; its old GUIDs are free for that.
    fn release_trigger_guids(&mut self, path: &Path) {
        let Ok(old) = read_trigger_state_file(path) else {
            return;
        };
        let mut registry = GuidRegistry::with_range(self.registry.base(), self.registry.max());
        for guid in self.registry.guids() {
            if !old.trigger_guids.contains(&guid) {
                registry.insert(guid, "used");
            }
        }
        self.registry = registry;
    }
}
