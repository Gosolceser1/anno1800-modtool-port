//! Production chain, participants and region conversion.

use modtool_core::asset_xml::Document;
use modtool_core::autoit::read_text;

use super::*;

impl BuildingApp {
    /// Who makes and needs which good: the lists of the start (44448-44477)
    /// and the buildings of the mods (`SCANOBJECTIO` 44783).
    pub(super) fn chain_index(&mut self) -> Option<&FactoryIndex> {
        if self.chain_index.is_none() {
            let temp = crate::program::paths::home(&self.resources).join("Temp");
            let read = |name| {
                if crate::program::paths::uses_home() {
                    read_text(temp.join(name)).unwrap_or_default()
                } else {
                    String::new()
                }
            };
            let mut index = FactoryIndex::from_cache_text(
                &read("inputs.cache"),
                &read("outputs.cache"),
                &read("regions.cache"),
            );
            if index.outputs.is_empty() {
                // no caches yet
                index = FactoryIndex::from_document(&self.loaded.as_ref()?.document);
            }
            let files = self.resources.editor_files.iter();
            for folder in files.flat_map(|files| {
                ["_tFarmsMODs", "_tFactoriesMODs"].map(|folder| files.join(folder))
            }) {
                for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
                    if let Ok(text) = read_text(entry.path())
                        && let Ok(document) = Document::parse(&text)
                    {
                        index.insert_assets_from_document(&document);
                    }
                }
            }
            // MODCHECKCOMPATIBILITY (44680): what the tool does not support makes nothing.
            let compatible = self.resources.compatibility();
            index.keep_supported(|guid| compatible.is_compatible(guid));
            self.chain_index = Some(index);
        }
        self.chain_index.as_ref()
    }

    /// `CREATETIERS` (49040): find the buildings again.
    pub(super) fn create_tiers(&mut self) {
        if !self.is_factory() {
            return;
        }
        self.chain_index();
        if let (Some(index), Some(model)) = (self.chain_index.as_ref(), self.model.as_mut()) {
            let inputs = [model.inputs[0].guid.trim(), model.inputs[1].guid.trim()];
            model.tiers = chain_tiers(index, inputs, &chain_selection(model));
        }
    }

    pub(super) fn draw_tiers(&self) {
        let Some(model) = self.model.as_ref().filter(|_| self.is_factory()) else {
            return;
        };
        for (position, (var, building)) in TIER_VARS.iter().zip(&model.tiers).enumerate() {
            let backdrop = match (position % 7, building.is_empty()) {
                (0, true) => DEFAULT_BACKDROP,
                (0, false) => "back_uncommon.bmp",
                (1 | 4, false) => DEFAULT_BACKDROP,
                _ => "back_factory_d.bmp",
            };
            if !building.is_empty() {
                self.icons().set_png(&self.form, var, building, backdrop);
                continue;
            }
            // Nobody makes it: tier 1 shows the good, which is no building.
            let good = match position % 7 {
                0 => model.inputs[position / 7].guid.as_str(),
                _ => "",
            };
            self.icons().set_png(&self.form, var, good, backdrop);
            self.form.set_text(var, "");
            self.form.update_tip(var, "");
        }
    }

    /// `PC_CHOOSE_DOUBLE` (72273–72297) and its use in `FACTORY7_EDITOR`
    /// (72480, 72496, 72509): another building that makes the same good.
    pub(super) fn choose_producer(&mut self, var: &str) {
        let building = self.form.text(var).trim().to_owned();
        let producers = self
            .chain_index()
            .and_then(|index| {
                index
                    .outputs
                    .values()
                    .find(|producers| producers.contains(&building))
            })
            .filter(|producers| producers.len() > 1)
            .cloned();
        let Some(producers) = producers else {
            return;
        };
        let mut picked = self.picker_seam.picked.take();
        if picked.is_none() {
            // QUICKLOAD "#_tChoose" shows two folders with the same buildings.
            let root = crate::program::paths::home(&self.resources).join("EditorFiles");
            let list: String = producers
                .iter()
                .map(|guid| format!("{guid} [{}].xml\r\n", self.texts.text_for_id(guid)))
                .collect();
            for folder in ["_tChooseOriginal", "_tChooseMODs"] {
                let folder = root.join(folder);
                if let Err(error) = std::fs::create_dir_all(&folder)
                    .and_then(|()| std::fs::write(folder.join("xml.List"), &list))
                {
                    self.warn(&format!("{}: {error}", folder.display()));
                    return;
                }
            }
            let request = QuickRequest::new("#_tChoose", 1);
            picked = self.quick_load(&request).into_iter().next();
        }
        if let Some(picked) = picked {
            self.icons()
                .set_png(&self.form, var, &picked, DEFAULT_BACKDROP);
        }
    }

    /// `FIXMAINFACTORY` (49303)
    pub(super) fn fix_main_factory(&mut self) {
        let handle = self.handles_main_factory();
        self.chain_index();
        let (Some(index), Some(model)) = (self.chain_index.as_ref(), self.model.as_mut()) else {
            return;
        };
        // Back to the good it had when it was loaded: the mark of then.
        let (output, main) = &model.loaded_main_factory;
        let loaded = (handle && *output == model.output.guid).then_some(*main);
        let fixed = fix_main_factory(&model.output.guid, &model.guid, index, handle);
        if let Some(main) = fixed.or(loaded) {
            model.main_factory = main;
            self.form.set_checked("$MAINFACTORYCHECK", main);
        }
    }

    /// `UPDATEPARTICIPANT` (48264) with `$CPARTICIPANTSQUICK`: triggers,
    /// workforce, menu and region of the participant. Changes the model only.
    pub(super) fn quick_edit(&mut self, index: usize) {
        if !self.form.is_checked("$CPARTICIPANTSQUICK") {
            return;
        }
        let (Some(model), Some(participant)) = (self.model.as_mut(), PARTICIPANTS.get(index))
        else {
            return;
        };
        let residents = participant.residents.to_string();
        let target = TriggerTarget {
            label: self.texts.text_for_id(&residents),
            amount: "1".to_owned(),
            guid: residents,
        };
        model.trigger.mode = TriggerMode::Population;
        model.trigger.unhide_population = target.clone();
        model.trigger.unlock_population = target;
        model.maintenance[1].guid = participant.workforce.to_string();
        model.build_menu_rows = vec![menu_panel::row(
            &participant.quick_build_menu.to_string(),
            &participant.quick_product.to_string(),
            InsertMode::Before,
            1,
            &self.texts,
            self.lang,
        )];
        model.regions = [false; 4];
        model.regions[participant.quick_region as usize] = true;
    }

    /// `CONVERTREGION` (57765): workforce and goods of the ticked region. The
    /// button does nothing in the original Farm editor, because an empty case
    /// stands before it (71889).
    pub(super) fn convert_region(&mut self) {
        let Some(model) = self.model.as_mut() else {
            return;
        };
        let region = model.region_string();
        if self.kind == BuildingKind::Farm {
            model.convert_farm_buildings(&region);
        }
        let mut shown = None;
        for slot in 0..2 {
            let Some(model) = self.model.as_mut() else {
                return;
            };
            let upkeep = &model.maintenance[slot];
            let old = (upkeep.guid.clone(), upkeep.amount.clone());
            let ((guid, amount), participant) =
                (model.parked_workforce).convert(slot, old.clone(), &region);
            if let Some(index) = participant {
                self.quick_edit(index);
                shown = Some(index);
            }
            let Some(model) = self.model.as_mut() else {
                return;
            };
            if participant.is_some() && guid != old.0 {
                model.participant_index = participant;
            }
            model.maintenance[slot].guid = guid;
            model.maintenance[slot].amount = amount;
        }
        if let Some(model) = self.model.as_mut() {
            model.convert_materials();
        }
        self.create_tiers();
        self.sync_form_from_model();
        if let Some(index) = shown {
            self.show_participant(index);
        }
    }
}
