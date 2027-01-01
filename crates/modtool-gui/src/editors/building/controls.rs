//! The building in the controls.

use super::*;

impl BuildingApp {
    /// Show the whole model. Controls that already have their value stay as
    /// they are.
    pub(super) fn sync_form_from_model(&mut self) {
        let Some(model) = self.model.clone() else {
            return;
        };
        let form = &self.form;
        show_guid(&self.form, &model.guid);
        form.set_text("$IGUID_D", &model.description_guid);
        form.set_text("$INAME", &model.name);
        form.set_text("$IDESC", &model.description);
        form.set_text(
            "$BTOBJID",
            // The Factory loader starts from "-" (50623).
            if model.object_id.is_empty() && self.is_factory() {
                "-"
            } else {
                &model.object_id
            },
        );
        form.set_text("$BTTEMPLATE", &model.template);
        form.update_tip("$BTTEMPLATE", &format!("Template: {}", model.template));
        let sound = if model.sound_guid == model.guid {
            model.name.clone()
        } else {
            self.text_for(&model.sound_guid)
        };
        form.set_text("$BTSOUND", &sound);
        form.set_text("$ISOUNDGUID", &model.sound_guid);
        if model.model_guid.is_empty() {
            let file = &model.model_filename;
            form.set_text("$BTMODEL", file.rsplit(['/', '\\']).next().unwrap_or(file));
            form.set_text("$IMODELGUID", file);
        } else {
            form.set_text("$BTMODEL", &self.text_for(&model.model_guid));
            form.set_text("$IMODELGUID", &model.model_guid);
        }

        match model.participant_index {
            Some(index) => {
                form.combo_select("$CBPARTICIPANTS", index);
                self.show_participant(index);
            }
            None => {
                form.combo_clear_selection("$CBPARTICIPANTS");
                self.live.borrow_mut().stop();
            }
        }
        for (var, ticked) in REGION_VARS.iter().zip(model.regions) {
            form.set_checked(var, ticked);
        }
        form.set_checked("$CADDDECAL", model.add_decal);
        // UPDATEDECALOPTION (67449)
        form.set_enabled_var("$CADDDECAL", model.terrain_index > 0);
        form.combo_select("$CBTERRAINTYPE", model.terrain_index.min(3));
        // "no_fertility" is the first entry (48507, 50632).
        let last = self.fertility_items.len().saturating_sub(1);
        form.combo_select("$CBFERTILITY", model.fertility_index.min(last));
        form.set_text("$IFERTILITYGUID", &model.fertility_guid);

        for (index, slot) in model.ingredients.iter().enumerate() {
            let number = index + 1;
            form.set_text(&format!("$IINGREDIENTGUID{number}"), &slot.guid);
            form.set_text(&format!("$IAMOUNT{number}"), &slot.amount);
        }
        for (index, slot) in model.maintenance.iter().enumerate() {
            let number = index + 1;
            form.set_text(&format!("$IMAINTENANCEGUID{number}"), &slot.guid);
            form.set_text(&format!("$IMAINTENANCEAMOUNT{number}"), &slot.amount);
        }
        form.set_text("$BTCHOOSEINFLUENCECOSTTYPE", &model.influence_cost_type);
        form.set_text("$IINFLUENCECOSTPOINTS", &model.influence_cost_points);

        form.set_checked("$MAINFACTORYCHECK", model.main_factory);
        form.set_checked("$CELECTRICITYPROFIT", model.boosted_industry);
        form.set_checked("$CELECTRICITY", model.mandatory_industry);
        form.set_checked("$CHEAT", model.heated);
        form.set_checked("$CIRRIGATION", model.irrigation);
        form.set_checked("$CIRRIGATIONPROFIT", model.irrigation_profit);
        form.set_checked("$CADDTOPRODUCTIVITYINCREASE", model.add_to_productivity);
        form.set_checked("$CRAILROAD", model.rail);

        form.set_text("$ICYCLETIME", &model.cycle_time);
        form.set_text("$IOUTPUTGUID", &model.output.guid);
        form.set_text("$IOUTPUTAMOUNT", &model.output.amount);
        form.set_text("$IOUTPUTMAX", &model.output.storage);
        for (index, slot) in model.inputs.iter().enumerate() {
            let number = index + 1;
            form.set_text(&format!("$IINPUTGUID{number}"), &slot.guid);
            form.set_text(&format!("$IINPUTAMOUNT{number}"), &slot.amount);
            form.set_text(&format!("$IINPUTMAX{number}"), &slot.storage);
        }

        // Farm: production type
        form.set_text("$IRADIUS", &model.influence_radius);
        form.set_text("$IAREA", &model.needed_area_percent);
        form.set_text("$IMAXWORKERS", &model.max_workers);
        form.set_text("$IWORKERPAUSE", &model.worker_pause);
        form.set_text("$INUMMODULES", &model.num_modules);
        form.set_text("$IFRADIUS", &model.build_radius);
        form.set_text("$IWORKERUNIT", &model.worker_unit);
        form.set_text("$IBOOSTERTYPE", &model.motorizable_type);
        form.set_text("$IBOOSTERGUID", &model.booster_guid);
        form.set_text("$IOBJFERTIGUID", &model.obj_fert_guid);
        form.set_text("$IMODULEGUID", &model.module_guid);
        form.set_text("$IHARDCONFIG", &model.hard_config);
        form.set_text("$BTFREEAREATYPE", &model.free_area_type);
        form.set_text("$BTBOOSTER", &self.text_for(&model.booster_guid));
        form.set_text("$BTOBJFERTI", &self.text_for(&model.obj_fert_guid));
        form.set_text("$BTMODULE", &self.text_for(&model.module_guid));
        form.set_checked("$CCUTTREE", model.cut_tree);

        if self.is_factory() {
            let last = crate::editors::building::WORK_AREAS.len() - 1;
            form.combo_select("$CBWORKAREAS", model.work_area_index.min(last));
        }
        // CHECKSLOTOPTIONS (66748)
        form.set_enabled_var(
            "$CBWORKAREAS",
            model.template.contains("SlotFactoryBuilding7"),
        );
        self.show_chain_guid(&model.chain_guid);
        self.show_effects(&model.effect_rows);
        for (field, value) in INCIDENT_FIELDS.iter().zip(&model.incident) {
            self.extras.set_text(field.var, value);
        }
        crate::editors::trigger_panel::show(form, &self.resources, &model.trigger);
        if menu_panel::rows(form) != model.build_menu_rows {
            menu_panel::show_rows(form, &model.build_menu_rows);
        }
        self.show_icon();
        self.draw_pictures();
        self.show_farm_area();
        // The text box has its own line ends.
        if let Some(model) = self.model.as_mut()
            && model.description == model.baseline_description
        {
            model.description = self.form.text("$IDESC");
            model.baseline_description.clone_from(&model.description);
        }
    }

    /// Take all values of the window into the model.
    pub(super) fn read_form(&mut self) {
        let factory = self.is_factory();
        let Some(model) = self.model.as_mut() else {
            return;
        };
        let form = &self.form;
        for var in FIELDS {
            if form.hwnd_by_var(var).is_some() {
                model.commit_var(var, &form.text(var), form.is_checked(var));
            }
        }
        // They can change beside an open dialog, too.
        for field in &INCIDENT_FIELDS {
            model.commit_var(field.var, &self.extras.text(field.var), false);
        }
        form.text("$IGUID").trim().clone_into(&mut model.guid);
        model.description_guid = form.text("$IGUID_D").trim().to_owned();
        model.object_id = form.text("$BTOBJID");
        model.sound_guid = form.text("$ISOUNDGUID").trim().to_owned();
        model.influence_cost_type = form.text("$BTCHOOSEINFLUENCECOSTTYPE");
        model.output_name = self.texts.text_for_id(&model.output.guid);
        // A model that belongs to no object is shown as its file name.
        let shown = form.text("$IMODELGUID").trim().to_owned();
        if shown != model.model_filename && shown != model.model_guid {
            if let Some(file) = crate::data::mod_export::model_path_for_guid(
                self.loaded.as_ref(),
                self.resources.editor_files.as_deref(),
                &shown,
            ) {
                model.model_filename = file;
            }
            model.model_guid = shown;
        }
        model.participant_index = form.combo_selected("$CBPARTICIPANTS");
        if let Some(participant) = model
            .participant_index
            .and_then(|index| PARTICIPANTS.get(index))
        {
            participant.key.clone_into(&mut model.participant);
        }
        model.terrain_index = form.combo_selected("$CBTERRAINTYPE").unwrap_or(0).min(3);
        model.fertility_index = form.combo_selected("$CBFERTILITY").unwrap_or(0);
        model.effect_rows = (0..form.listview_count("$LTARGETLIST"))
            .map(|row| [0, 1].map(|column| form.listview_cell("$LTARGETLIST", row, column)))
            .collect();
        model.build_menu_rows = menu_panel::rows(form);
        model.trigger = crate::editors::trigger_panel::read(form);
        if factory {
            model.work_area_index = form.combo_selected("$CBWORKAREAS").unwrap_or(0);
            model.tiers = TIER_VARS.map(|var| form.text(var).trim().to_owned());
        } else {
            model.free_area_type = form.text("$BTFREEAREATYPE");
            model.has_modules = form.is_checked("$CHASMODULES");
        }
    }

    /// `GUICTRLSETDATACOL($LBFRESHPRODCHAIN, …)`
    pub(super) fn show_chain_guid(&self, guid: &str) {
        self.form.set_text("$LBFRESHPRODCHAIN", guid);
        let color = if is_own(guid) { 8_450_176 } else { 15_790_208 };
        self.form.set_bk_color_var("$LBFRESHPRODCHAIN", Some(color));
    }

    pub(super) fn show_effects(&self, rows: &[[String; 2]]) {
        let list = "$LTARGETLIST";
        let shown = (0..self.form.listview_count(list))
            .map(|row| [0, 1].map(|column| self.form.listview_cell(list, row, column)));
        let sorted = |mut rows: Vec<[String; 2]>| {
            rows.sort();
            rows
        };
        // Filled again, rows with the same name would change places.
        if sorted(shown.collect()) == sorted(rows.to_vec()) {
            return;
        }
        self.form.listview_clear(list);
        for row in rows {
            self.form.listview_add_row("$LTARGETLIST", row);
        }
    }

    /// The picture of a kind of residents: their still picture at once, and
    /// from then on the game's portrait of them, alive, if it can be drawn.
    pub(super) fn show_participant(&self, index: usize) {
        const VAR: &str = "$BTPARTIMG";
        let Some(participant) = PARTICIPANTS.get(index) else {
            return;
        };
        let portrait = participant.portrait.value();
        let mut live = self.live.borrow_mut();
        if live.shows(VAR, portrait) {
            return;
        }
        let icons = self.icons();
        icons.set_portrait(&self.form, VAR, participant.image);
        let look = |size| {
            let backdrop = icons.blended(None, DEFAULT_BACKDROP, size);
            backdrop.map(crate::editors::live_portrait::Look::before)
        };
        let wanted = (portrait, participant.image);
        live.show(&self.form, &self.resources, VAR, wanted, look);
    }

    /// The next frame of the live portrait, or its still picture again.
    pub(super) fn tick_portrait(&self) {
        let still = self.live.borrow_mut().tick(&self.form);
        if let Some(still) = still {
            (self.icons()).set_portrait(&self.form, "$BTPARTIMG", still);
        }
    }

    pub(super) fn show_icon(&self) {
        let icon = match (&self.current_icon, &self.model) {
            (Some(icon), _) => icon,
            (None, Some(model)) => &model.icon_filename,
            (None, None) => return,
        };
        self.icons().update_icon(&self.form, icon, DEFAULT_BACKDROP);
    }

    /// The goods on their buttons.
    pub(super) fn draw_pictures(&self) {
        let Some(model) = self.model.as_ref() else {
            return;
        };
        let icons = self.icons();
        let form = &self.form;
        for (index, slot) in model.ingredients.iter().enumerate() {
            let var = format!("$BTINGREDIENT{}", index + 1);
            icons.set_png(form, &var, &slot.guid, DEFAULT_BACKDROP);
        }
        for (index, slot) in model.maintenance.iter().enumerate() {
            let var = format!("$BTMAINTENANCE{}", index + 1);
            icons.set_png(form, &var, &slot.guid, DEFAULT_BACKDROP);
        }
        icons.set_png(form, "$BTTIER0", &model.output.guid, DEFAULT_BACKDROP);
        self.draw_tiers();
    }

    /// `HANDLEFARMAREARADIO` (51048): the controls of a farm with fields or of
    /// one with a free area.
    pub(super) fn show_farm_area(&self) {
        let Some(model) = self.model.as_ref() else {
            return;
        };
        let form = &self.form;
        if form.hwnd_by_var("$CHASMODULES").is_none() {
            return;
        }
        form.set_checked("$CHASMODULES", model.has_modules);
        form.set_checked("$CHASRANGE", !model.has_modules);
        for var in [
            "$LBLMODULES",
            "$INUMMODULES",
            "$BTMODULE",
            "$BTBOOSTER",
            "$LBLBOOSTER",
            "$BTOBJFERTI",
            "$LBLOBJFERTI",
            "$IFRADIUS",
            "$LBLFRADIUS",
            "$BTCLONEFARMFIELD",
        ] {
            form.set_visible_var(var, model.has_modules);
        }
        for var in [
            "$LBLAREA2",
            "$LBLAREA",
            "$IAREA",
            "$LBLRADIUS",
            "$IRADIUS",
            "$LBLMAXWORKERS",
            "$IMAXWORKERS",
            "$CCUTTREE",
            "$BTFREEAREATYPE",
            "$LBLFREEAREATYPE",
        ] {
            form.set_visible_var(var, !model.has_modules);
        }
        form.set_visible_var("$BTEDITFIELDS", false);
    }
}
