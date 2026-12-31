//! Saving a building as a mod (`SAVEPUBLIC`, 60688).

use super::*;

pub(super) struct ExportBundle {
    model: PublicModel,
    description: String,
    output: String,
    modtool: ModToolData,
    author: String,
    collector: String,
    trigger: TriggerState,
    notes: Vec<String>,
}

impl PublicApp {
    /// `SAVEPUBLIC` (60688)
    pub(super) fn export(&mut self) {
        if self.building.is_none() {
            return;
        }
        let _wait = WaitCursor::new();
        status(&translate(self.lang, "Saving..."), 0);
        let built = self.build_export().and_then(|bundle| {
            let request = self.create_mod_request(&bundle)?;
            Ok((bundle, request))
        });
        let (bundle, request) = match built {
            Ok(built) => built,
            Err(error) => {
                status("", 0);
                self.export_status = Some(format!("export_ok: false\nexport_error: {error}\n"));
                if self.opts.auto_save.is_none() {
                    self.warn(&format!("Export failed: {error}"));
                }
                return;
            }
        };
        self.last_create_request = Some(request.clone());
        if let Some(path) = self.opts.auto_save.clone() {
            status("", 0);
            self.export_status = Some(match fs::write(&path, &bundle.output) {
                Ok(()) => format!(
                    "export_ok: true\nexport_path: {}\nexport_notes: {:?}\n",
                    path.display(),
                    bundle.notes
                ),
                Err(error) => format!("export_ok: false\nexport_error: {error}\n"),
            });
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
        // 61074
        save_tools::save_triggers(&app_root, &model.guid, &bundle.trigger);
        save_tools::after_save(
            self.lang,
            &self.resources,
            &app_root,
            self.loaded.as_mut(),
            &self.texts,
            &result,
            &SavedMod {
                kind: EditorKind::Public,
                guid: &model.guid,
                name: &model.name,
                description_guid: &model.description_guid,
                description: &bundle.description,
            },
        );
        // 61071, 61082: the preview shows the menu of the first row
        if self.form.listview_count("$LBUILDMENULIST") > 0 {
            self.form.listview_select("$LBUILDMENULIST", 0);
        }
        self.with_panel(|panel, host| panel.reload(host));
    }

    /// 60698: a changed description gets a text GUID of its own, so the text
    /// of the source object stays as it is.
    pub(super) fn description_for_export(&mut self) -> String {
        let text = self.form.text("$IDESC");
        let current = self.form.text("$IGUID_D").trim().to_owned();
        let guid = self.guid();
        if let (Some(loaded), Some(building)) = (self.loaded.as_ref(), self.building.as_mut())
            && text != building.loaded_description
            && !building.own_texts.contains(&current)
        {
            let used: Vec<u32> = guid.parse().into_iter().collect();
            let new = free_guid_with_extra(loaded, self.allocator.as_ref(), &used);
            self.form.set_text("$IGUID_D", &new);
            building.own_texts.push(new);
        }
        text
    }

    pub(super) fn build_export(&mut self) -> Result<ExportBundle, String> {
        let description = self.description_for_export();
        let mut model = self.read_form().ok_or("no building loaded")?;
        let building = self.building.as_ref().ok_or("no building loaded")?;
        if self.icon_file().is_some() {
            model.icon = product_icon_filename(&model.name);
        }
        // 60723: changes made in the text editor are kept
        let source =
            read_current_asset(&self.resources).unwrap_or_else(|| building.asset_xml.clone());
        let mut document = Document::parse(&source).map_err(|error| error.to_string())?;
        let asset = document.root_element().ok_or("empty asset")?;
        let model_file = crate::data::mod_export::model_path_for_guid(
            self.loaded.as_ref(),
            self.resources.editor_files.as_deref(),
            &self.form.text("$IMODELGUID"),
        );
        const DESCRIPTION: &str = "Asset/Values/Standard/InfoDescription";
        let mut written = model.clone();
        if description.is_empty() && document.value(DESCRIPTION).is_none() {
            // A building without a description stays one.
            written.description_guid.clear();
        }
        written
            .save(&mut document, model_file.as_deref())
            .map_err(|error| error.to_string())?;
        let asset_xml = serialize_asset_xml(&document, asset).map_err(|error| error.to_string())?;

        let author = modtool_author(&self.resources);
        let mut notes = Vec::new();
        // A building of the game keeps the trigger of the game until another
        // one is chosen. The original writes "always" into every one it saves
        // (60734), which unlocks buildings that wait for a population.
        let chosen = TriggerState {
            bind: self.game_trigger.bind,
            ..self.trigger.clone()
        };
        let (mut output, lint, collector) = save_tools::append_export_triggers(
            &modops_wrapper(&author, &model.guid, &asset_xml),
            &ExportTriggers {
                guid: &model.guid,
                extra_guids: &[model.description_guid.as_str()],
                state: &self.trigger,
                chain_guid: None,
                reset: false,
                // Numbers without a chosen kind of trigger are no trigger.
                for_game_objects: chosen.mode != self.game_trigger.mode
                    || chosen.mode != TriggerMode::Unset && chosen != self.game_trigger,
            },
            &self.texts,
            self.loaded.as_ref(),
            &self.resources,
        )?;
        notes.extend(lint);

        let pools: Vec<PoolListRow> = (0..self.form.listview_count("$LTARGETLIST"))
            .map(|row| PoolListRow {
                name: self.form.listview_cell("$LTARGETLIST", row, 0),
                guid: self.form.listview_cell("$LTARGETLIST", row, 1),
            })
            .collect();
        let mut more = output_pool_lists(&pools, &model.guid).unwrap_or_default();
        let app_root = crate::data::mod_export::export_app_root(
            &self.resources,
            self.export_root_override.as_deref(),
        );
        let menu = output_build_menu(
            &crate::editors::building::build_menu_list(&menu_panel::rows(&self.form)),
            &model.guid,
            None,
            &BuildMenuLayout::new(&app_root, app_root.join("mods")),
        )
        .map_err(|error| format!("build menu: {error}"))?;
        more.push_str(&menu.xml);
        insert_modops(&mut output, &more)?;
        // 60988
        output = save_tools::append_reset_trigger(output, self.loaded.as_ref(), &self.resources)?;
        let companions: String = model
            .companion_modops()
            .iter()
            .map(|request| request.to_xml() + "\n")
            .collect();
        insert_modops(&mut output, &companions)?;

        // SAVEMODTOOLDATA (61057)
        let modtool = ModToolData {
            menu_string: Some(menu.menu_string).filter(|menu| !menu.is_empty()),
            effect_lists: pools.into_iter().map(|pool| pool.guid).collect(),
            regions: Some(model.regions.to_region_string()),
            ..base_modtool_data(&author, trigger_output_state_from_ui(&self.trigger))
        };
        crate::data::modtool_data::save(
            &mut output,
            LegacyEditor::Public,
            &modtool,
            &author,
            &mut notes,
        );
        notes.extend(crate::data::packaging::validate_export_modops(&output)?);
        Ok(ExportBundle {
            model,
            description,
            output,
            modtool,
            author,
            collector,
            trigger: self.trigger.clone(),
            notes,
        })
    }

    pub(super) fn icon_file(&self) -> Option<PathBuf> {
        self.current_icon_path()
            .map(PathBuf::from)
            .filter(|path| path.is_file())
    }

    pub(super) fn create_mod_request(
        &self,
        bundle: &ExportBundle,
    ) -> Result<crate::windows::createmod_ui::CreateModRequest, String> {
        let app_root = crate::data::mod_export::export_app_root(
            &self.resources,
            self.export_root_override.as_deref(),
        );
        crate::data::mod_export::ensure_export_resources(&self.resources, &app_root)?;
        let model = &bundle.model;
        let name = if model.name.trim().is_empty() {
            &model.guid
        } else {
            &model.name
        };
        let mut export = ExportRequest::new(
            crate::data::mod_export::export_layout(&app_root, &bundle.author),
            LegacyEditor::Public,
            name.clone(),
            model.guid.clone(),
        )
        .with_description(bundle.description.clone(), model.description_guid.clone())
        .with_region(model.regions.to_region_string())
        .with_save_xml(bundle.output.clone());
        export.modtool = bundle.modtool.clone();
        export.icon_source = self.icon_file();
        let mut request = crate::windows::createmod_ui::CreateModRequest::new(export);
        request.collector = bundle.collector.clone();
        crate::data::mod_export::apply_create_mod_install_defaults(
            &mut request,
            &self.resources,
            &app_root,
        );
        crate::data::mod_export::attach_export_model(
            &mut request,
            &app_root,
            model.terrain != TerrainType::Terrain,
        );
        Ok(request)
    }

    /// The request of the save window without opening it.
    #[doc(hidden)]
    pub fn build_create_mod_request(
        &mut self,
    ) -> Result<crate::windows::createmod_ui::CreateModRequest, String> {
        let bundle = self.build_export()?;
        let request = self.create_mod_request(&bundle)?;
        self.last_create_request = Some(request.clone());
        Ok(request)
    }
}

/// Add ModOps at the end of the document.
fn insert_modops(output: &mut String, modops: &str) -> Result<(), String> {
    let end = output
        .rfind("</ModOps>")
        .ok_or("the exported document has no <ModOps>")?;
    output.insert_str(end, modops);
    Ok(())
}
