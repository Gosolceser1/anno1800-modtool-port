//! Saving (`SAVEFARM` 54004, `SAVEFACTORY7` 53413).

use super::*;

/// What the save window needs.
pub(super) struct BuildingExportBundle {
    pub(super) model: BuildingModel,
    pub(super) output: String,
    pub(super) modtool_data: ModToolData,
    pub(super) author: String,
    /// `$GGUIDCOLLECTOR`
    pub(super) collector: String,
    /// `$CHAINGUID`, when a chain was written
    pub(super) chain_guid: Option<String>,
    pub(super) notes: Vec<String>,
}

impl BuildingApp {
    /// `SAVEFARM` (54004) and `SAVEFACTORY7` (53413) with the `CREATEMOD`
    /// window.
    pub(super) fn export(&mut self) {
        self.read_form();
        self.fix_main_factory();
        if !self.save_checks() {
            return;
        }
        let text = if self.is_factory() {
            "preparing asset..."
        } else {
            "Saving..."
        };
        status(&translate(self.lang, text), 0);
        let busy = (self.is_factory() && self.opts.auto_save.is_none())
            .then(|| {
                // 53418
                let text = translate(self.lang, "Preparing...");
                self.tools().busy(&text, crate::ui::form::COL_BLUE)
            })
            .flatten();
        let wait = WaitCursor::new();
        let built = self.build_export_bundle().and_then(|bundle| {
            let request = self.create_mod_request_from_bundle(&bundle)?;
            Ok((bundle, request))
        });
        drop(wait);
        drop(busy);
        let (bundle, request) = match built {
            Ok(built) => built,
            Err(error) => {
                status("", 0);
                if self.opts.auto_save.is_none() {
                    self.warn(&format!("Export failed: {error}"));
                }
                return;
            }
        };
        self.last_create_request = Some(request.clone());
        if let Some(path) = self.opts.auto_save.clone() {
            let result = std::fs::write(&path, bundle.output.as_bytes());
            let outcome = match result {
                Ok(()) => format!(
                    "export_ok: true\nexport_is_new: {}\nexport_notes: {:?}\n",
                    is_own(&bundle.model.guid),
                    bundle.notes
                ),
                Err(error) => format!("export_ok: false\nexport_error: {error}\n"),
            };
            self.export_status = Some(format!("export_path: {}\n{outcome}", path.display()));
            return;
        }
        let Some(result) = crate::windows::createmod_ui::open_create_mod(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &request,
        ) else {
            status("", 0);
            self.export_status = Some("createmod_cancelled: true\nexport_ok: false\n".to_owned());
            return;
        };
        self.export_status = Some(crate::data::mod_export::create_mod_export_status(&result));
        let app_root = request.export.layout.app_dir().to_path_buf();
        let model = &bundle.model;
        let kind = self.editor_kind();
        save_tools::after_save(
            self.lang,
            &self.resources,
            &app_root,
            self.loaded.as_mut(),
            &self.texts,
            &result,
            &SavedMod {
                kind,
                guid: &model.guid,
                name: &model.name,
                description_guid: model.saved_description_guid(),
                description: &model.description,
            },
        );
        // 53482: a chain has the name of its good.
        if let Some(chain) = &bundle.chain_guid {
            self.texts.insert(chain, &model.output_name);
        }
        self.chain_index = None;
        if self.form.listview_count("$LBUILDMENULIST") > 0 {
            self.form.listview_select("$LBUILDMENULIST", 0);
        }
        self.with_panel(|panel, host| panel.reload(host));
    }

    /// `PERFORMSAVECHECKS` (55944–55974), and a farm needs a model (54011).
    pub(super) fn save_checks(&mut self) -> bool {
        let Some(model) = self.model.as_mut() else {
            return false;
        };
        if save_tools::fill_empty_triggers(&mut model.trigger, &self.texts) {
            crate::editors::trigger_panel::show(&self.form, &self.resources, &model.trigger);
        }
        if self.opts.auto_save.is_none()
            && !save_tools::check_consistency(
                self.form.hwnd,
                self.lang,
                &self.resources,
                [&model.maintenance[0].guid, &model.maintenance[1].guid],
                &model.region_string(),
            )
        {
            return false;
        }
        if !self.is_factory() && matches!(self.form.text("$IMODELGUID").trim(), "" | "0") {
            let text = translate(self.lang, "Please choose a model!");
            self.tools().info(&text, 0, crate::ui::form::COL_BACKCOLOR);
            return false;
        }
        true
    }

    /// The `CREATEMOD` request of the current building, without its window.
    #[doc(hidden)]
    pub fn build_create_mod_request(&mut self) -> Result<CreateModRequest, String> {
        self.read_form();
        let bundle = self.build_export_bundle()?;
        let request = self.create_mod_request_from_bundle(&bundle)?;
        self.last_create_request = Some(request.clone());
        Ok(request)
    }

    #[doc(hidden)]
    pub fn test_last_create_request(&self) -> Option<&CreateModRequest> {
        self.last_create_request.as_ref()
    }

    /// GUIDs a mod needs besides the one of the object: a text GUID for a
    /// changed description (54020) and one for the production chain (53478).
    /// They stay in the window, so saving again uses them again.
    pub(super) fn allocate_export_guids(&mut self) {
        let Some(model) = self.model.as_ref() else {
            return;
        };
        let chain = autoit_int(&model.chain_guid);
        let new_chain = model.writes_production_chain(self.kind)
            && (chain == 0 || chain == autoit_int(&model.guid));
        let new_text =
            model.description != model.baseline_description && !model.description_guid_allocated;
        let guid = model.guid.clone();
        if new_chain && let Some(free) = self.free_guid(&[&guid, &model.description_guid]) {
            self.show_chain_guid(&free);
        }
        let chain = self.form.text("$LBFRESHPRODCHAIN");
        if new_text && let Some(free) = self.free_guid(&[&guid, &chain]) {
            self.form.set_text("$IGUID_D", &free);
        }
        if let Some(model) = self.model.as_mut() {
            model.description_guid_allocated |= new_text;
        }
        self.read_form();
    }

    pub(super) fn build_export_bundle(&mut self) -> Result<BuildingExportBundle, String> {
        self.allocate_export_guids();
        let model = self
            .model
            .clone()
            .ok_or_else(|| "No building is loaded.".to_owned())?;
        let loaded = self
            .loaded
            .as_ref()
            .ok_or_else(|| "assets.xml is not loaded".to_owned())?;
        let app_root = crate::data::mod_export::export_app_root(
            &self.resources,
            self.export_root_override.as_deref(),
        );
        let first = Settings::load(&app_root).map_or(true, |load| load.settings.modtool_first);
        let mut layout = BuildMenuLayout::new(
            app_root,
            crate::program::paths::game_mods_dir(&self.resources),
        )
        .with_modtool_first(first);
        if let Some(res) = &self.resources.res_dir {
            layout = layout.with_res_dir(res);
        }
        let outputs = building_outputs(self.kind, &model, &layout, &self.texts)?;
        let author = modtool_author(&self.resources);
        let source = read_current_asset(&self.resources);
        let asset = building_asset(&model, source, loaded)?;
        let mut output = modops_wrapper(self.kind, &model.guid, &author, &asset);
        let append = |output: &mut String, xml: &str| {
            if let Some(end) = output.rfind("</ModOps>") {
                output.insert_str(end, xml);
            }
        };
        // Factory: chain, target lists, menu, triggers (53478); Farm: triggers,
        // target lists, menu (54073).
        if self.is_factory() {
            append(&mut output, &outputs.xml);
        }
        let mut collector = String::new();
        if let Some(chain) = &outputs.chain_guid {
            collector.push_str(&format!("{chain} (production chain);"));
        }
        let chosen = save_tools::trigger_chosen(&model.trigger, &self.game_trigger);
        let extra_guids: Vec<&str> = if outputs.chain_guid.is_some() {
            vec![model.description_guid.as_str(), model.chain_guid.as_str()]
        } else {
            vec![model.description_guid.as_str()]
        };
        let (xml, mut notes, trigger_guids) = save_tools::append_export_triggers(
            &output,
            &ExportTriggers {
                guid: &model.guid,
                extra_guids: &extra_guids,
                state: &model.trigger,
                chain_guid: outputs.chain_guid.as_deref(),
                reset: self.is_factory(),
                for_game_objects: chosen,
            },
            &self.texts,
            Some(loaded),
            &self.resources,
        )?;
        output = xml;
        collector.push_str(&trigger_guids);
        if !self.is_factory() {
            append(&mut output, &outputs.xml);
            // 54087
            output = save_tools::append_reset_trigger(output, Some(loaded), &self.resources)?;
        }
        let boosted = boosted_by_the_game(self.resources.editor_files.as_deref(), &model.guid);
        append(
            &mut output,
            &building_extras(self.kind, &model, loaded, boosted)?,
        );

        let mut modtool_data = ModToolData {
            regions: Some(model.region_string()),
            effect_lists: model
                .effect_rows
                .iter()
                .map(|row| row[1].trim().to_owned())
                .filter(|guid| !guid.is_empty())
                .collect(),
            menu_string: outputs.menu_string,
            ..base_modtool_data(&author, trigger_output_state_from_ui(&model.trigger))
        };
        if self.is_factory() {
            // 48734, 48802
            let tier = |guid: &String| match guid.as_str() {
                "" => "0".to_owned(),
                guid => guid.to_owned(),
            };
            modtool_data.tiers = Some(model.tiers.iter().map(tier).collect());
            let existing_chain = model.chain_baseline.as_ref().is_some_and(|baseline| {
                baseline.had_chain
                    && model.guid == baseline.guid
                    && model.chain_guid == baseline.chain_guid
            });
            let saved_chain = match &outputs.chain_guid {
                Some(chain) => chain,
                None if existing_chain => &model.chain_guid,
                None => &model.guid,
            };
            modtool_data.production_chain = Some(saved_chain.clone());
        }
        crate::data::modtool_data::save(
            &mut output,
            self.legacy_editor(),
            &modtool_data,
            &author,
            &mut notes,
        );
        notes.extend(crate::data::packaging::validate_export_modops(&output)?);
        Ok(BuildingExportBundle {
            model,
            output,
            modtool_data,
            author,
            collector,
            chain_guid: outputs.chain_guid,
            notes,
        })
    }

    pub(super) fn legacy_editor(&self) -> LegacyEditor {
        match self.kind {
            BuildingKind::Farm => LegacyEditor::Farm,
            BuildingKind::Factory => LegacyEditor::Factory,
        }
    }

    pub(super) fn create_mod_request_from_bundle(
        &self,
        bundle: &BuildingExportBundle,
    ) -> Result<CreateModRequest, String> {
        let app_root = crate::data::mod_export::export_app_root(
            &self.resources,
            self.export_root_override.as_deref(),
        );
        crate::data::mod_export::ensure_export_resources(&self.resources, &app_root)?;
        let model = &bundle.model;
        let mut languages = LanguagesRequest::new(GameTextDictionary::new());
        if let Some(chain) = &bundle.chain_guid {
            // 53914: the text of a chain is the name of its good.
            languages.chain_guid.clone_from(chain);
            languages.output_guid.clone_from(&model.output.guid);
            languages
                .dictionary
                .add_text(&model.output.guid, &model.output_name);
        }
        if !self.is_factory() && is_own(&model.module_guid) {
            // 54364
            let name = self.text_for(&model.module_guid);
            languages
                .extra_entries
                .push((model.module_guid.clone(), name));
        }
        let mut export = ExportRequest::new(
            crate::data::mod_export::export_layout(&app_root, &bundle.author),
            self.legacy_editor(),
            model.display_name().to_owned(),
            model.guid.clone(),
        )
        .with_description(model.description.clone(), model.saved_description_guid())
        .with_region(model.region_string())
        .with_save_xml(bundle.output.clone())
        .with_languages(languages);
        export.modtool = bundle.modtool_data.clone();
        export.icon_source = self
            .current_icon_path()
            .map(PathBuf::from)
            .filter(|path| crate::program::game_files::fetch(path));
        let mut request = CreateModRequest::new(export);
        request.collector.clone_from(&bundle.collector);
        crate::data::mod_export::apply_create_mod_install_defaults(
            &mut request,
            &self.resources,
            &app_root,
        );
        crate::data::mod_export::attach_export_model(
            &mut request,
            &app_root,
            model.terrain_index > 0,
        );
        Ok(request)
    }
}
