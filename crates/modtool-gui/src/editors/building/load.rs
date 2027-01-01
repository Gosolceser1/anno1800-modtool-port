//! Loading a building with everything the original loads next to it.

use super::*;

impl BuildingApp {
    /// `LOADFARMXML` (51257) and `LOADFACTORYXML` (50800); `quiet` at the start
    /// of the program.
    pub(super) fn load_record(&mut self, record: usize, quiet: bool) {
        let _wait = WaitCursor::new();
        let editor_files = self.resources.editor_files.clone();
        let files = editor_files.as_deref();
        let Some(loaded) = self.loaded.as_ref() else {
            return;
        };
        let mut model =
            match BuildingModel::load(loaded, record, self.kind, files, &self.texts, self.lang) {
                Ok(model) => model,
                Err(error) => {
                    if !quiet {
                        let guid = loaded
                            .catalog
                            .assets
                            .get(record)
                            .map_or("", |asset| &asset.guid);
                        let text = format!("FileNameFromID: {guid}\n{error}");
                        message_box(self.form.hwnd, &text, "ERROR", 0x30);
                    }
                    return;
                }
            };
        let menus = menu_use(
            loaded,
            files,
            &model.guid,
            self.kind == BuildingKind::Factory,
            &self.texts,
            self.lang,
        );
        if let Ok(xml) = serialize_asset_xml(&loaded.document, model.node) {
            write_current_asset(&self.resources, &model.guid, &xml);
        }
        model.build_menu_rows = menus.rows;
        if let Some(chain) = menus.chain {
            model.chain_guid = chain;
        }
        if self.is_factory() && autoit_int(&model.chain_guid) == 0 {
            let used = [model.guid.as_str(), &model.description_guid];
            model.chain_guid = self.free_guid(&used).unwrap_or_default();
            model.chain_provisional = true;
            if let Some(base) = &mut model.chain_baseline {
                base.provisional_chain_guid.clone_from(&model.chain_guid);
            }
        }
        let guid = model.guid.clone();
        let home = crate::program::paths::uses_home();
        model.trigger.bind = crate::editors::trigger_panel::bound();
        if !self.is_factory() {
            let start = crate::editors::trigger_panel::before_search(&self.form);
            if model.trigger.mode == TriggerMode::Always {
                model.trigger = start;
            }
        }
        if home
            && let Some(trigger) = save_tools::find_triggers(
                self.form.hwnd,
                self.lang,
                &self.resources,
                &self.texts,
                &guid,
                &model.trigger,
                AssetPoolScope::Default,
                false,
            )
        {
            model.trigger = trigger;
        }
        self.game_trigger = model.trigger.clone();
        self.current_icon = None;
        self.last_guid.clone_from(&guid);
        let participant = model.participant_index;
        self.model = Some(model);
        self.create_tiers();
        self.update_chain_baseline_tiers();
        if let Some(participant) = participant {
            self.quick_edit(participant);
        }
        self.load_modtool_data(files, &guid);
        self.sync_form_from_model();
        self.menu_panel = MenuPanel::default();
        let rows = menu_panel::rows(&self.form);
        self.with_panel(|panel, host| panel.object_loaded(host, &rows));
        if home {
            let folder = crate::program::paths::home(&self.resources);
            save_tools::remember_last_object(&folder, self.editor_kind(), &guid);
        }
        self.load_quick_state();
        self.bound_once = true;
        if self.opts.show_extras {
            self.show_extras();
            if let Some(tab) = self.opts.extras_tab {
                self.extras.select_tab("$TABFACTORYEXTRA", tab);
            }
        }
        // 50814, 51272
        let mode = self.appmode() as usize;
        crate::windows::model_viewer::show_object(&self.resources, &self.texts, &guid, mode);
        // LOADGENERAL (52075)
        self.form.set_focus_var("$DEFIMPORT");
        self.add_to_history(&guid);
    }

    /// `CREATETIERS` for the game's own inputs, so the baseline tiers equal
    /// what loading the game factory computes.
    fn update_chain_baseline_tiers(&mut self) {
        if !self.is_factory() {
            return;
        }
        self.chain_index();
        let Some(base) = self
            .model
            .as_ref()
            .and_then(|model| model.chain_baseline.clone())
        else {
            return;
        };
        let Some(index) = self.chain_index.as_ref() else {
            return;
        };
        let selection = modtool_features::editors::ChainSelection {
            regions: modtool_features::editors::RegionSet {
                moderate: base.regions[0],
                colony01: base.regions[1],
                arctic: base.regions[2],
                africa: base.regions[3],
            },
            participants: base.participant_index.unwrap_or(0),
        };
        let tiers = chain_tiers(
            index,
            [base.inputs[0].trim(), base.inputs[1].trim()],
            &selection,
        );
        if let Some(model) = self.model.as_mut()
            && let Some(base) = &mut model.chain_baseline
        {
            base.tiers = tiers;
        }
    }

    /// `LOADMODTOOLDATA` (48852): what ModTool wrote into its own mods.
    pub(super) fn load_modtool_data(&mut self, editor_files: Option<&Path>, guid: &str) {
        let Some(block) = save_tools::load_modtool_block(editor_files, guid) else {
            return;
        };
        save_tools::show_modtool_block(&self.form, self.lang, &block);
        let factory = self.kind == BuildingKind::Factory;
        let Some(model) = self.model.as_mut() else {
            return;
        };
        let data = &block.data;
        if factory
            && let Some(chain) = data.production_chain.as_deref().map(str::trim)
            && !chain.is_empty()
            && chain != "0"
            && chain != model.guid
        {
            model.chain_guid = chain.to_owned();
            model.chain_provisional = false;
            if super::is_own(chain) {
                model.persisted_chain = true;
            }
        }
        if data.menu_string.is_some() {
            model.build_menu_rows = block
                .menu
                .iter()
                .map(|entry| {
                    menu_panel::row(
                        &entry.menu,
                        &entry.entry,
                        InsertMode::from_flag(entry.mode),
                        entry.position.max(0) as usize,
                        &self.texts,
                        self.lang,
                    )
                })
                .collect();
            model.menu_baseline = None;
        }
        if let Some(state) = &data.trigger_state {
            model.trigger = trigger_state_from_output(state, &self.texts);
            model.trigger.bind = crate::editors::trigger_panel::bound();
        }
        if let Some(regions) = &data.regions {
            model.set_regions(regions);
        }
        if !data.effect_lists.is_empty() {
            model.effect_rows.clear();
            for list in &data.effect_lists {
                if !model.effect_rows.iter().any(|row| row[1] == *list) {
                    let name = effect_list_name(editor_files, list, &self.texts);
                    model.effect_rows.push([name, list.clone()]);
                }
            }
        }
        // 49023: a "0" keeps the calculated building.
        for (tier, saved) in model.tiers.iter_mut().zip(data.tiers.iter().flatten()) {
            if !saved.is_empty() && saved != "0" {
                tier.clone_from(saved);
            }
        }
    }
}
