//! Saving an item as a mod (`SAVEITEM`, 56331).

use modtool_features::export::standard_guids_in_document;

use super::*;

pub(super) struct ExportBundle {
    model: ItemModel,
    name: String,
    description_guid: String,
    description: String,
    output: String,
    modtool: ModToolData,
    author: String,
    collector: String,
    /// Own effect lists that go into the mod, with their names.
    list_names: Vec<(String, String)>,
    notes: Vec<String>,
}

impl ItemApp {
    /// `SAVEITEM` (56331)
    pub(super) fn export(&mut self) {
        if self.form.text("$BTTEMPLATE").trim().is_empty() || self.item.is_none() {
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
            status(&translate(self.lang, "Cancel"), 1000);
            self.export_status = Some("createmod_cancelled: true\nexport_ok: false\n".to_owned());
            return;
        };
        self.export_status = Some(crate::data::mod_export::create_mod_export_status(&result));
        let app_root = request.export.layout.app_dir().to_path_buf();
        save_tools::after_save(
            self.lang,
            &self.resources,
            &app_root,
            self.loaded.as_mut(),
            &self.texts,
            &result,
            &SavedMod {
                kind: EditorKind::Item,
                guid: &bundle.model.guid,
                name: &bundle.name,
                description_guid: &bundle.description_guid,
                description: &bundle.description,
            },
        );
        if let Some(item) = self.item.as_mut() {
            item.source_guid = bundle.model.guid;
        }
    }

    /// 56357: a changed description gets a text GUID of its own, so the text
    /// of the source object stays as it is.
    pub(super) fn description_for_export(&mut self) -> String {
        let text = self.form.text("$IDESC");
        let current = self.form.text("$IGUID_D").trim().to_owned();
        let changed = self.item.as_ref().is_some_and(|item| {
            text != item.loaded_description && !item.own_texts.contains(&current)
        });
        if changed {
            let new = self.free_guid(&[&self.guid()]);
            self.form.set_text("$IGUID_D", &new);
            if let Some(item) = self.item.as_mut() {
                item.own_texts.push(new);
            }
        }
        text
    }

    pub(super) fn build_export(&mut self) -> Result<ExportBundle, String> {
        let description = self.description_for_export();
        // PERFORMSAVECHECKS (55944)
        if save_tools::fill_empty_triggers(&mut self.trigger, &self.texts) {
            crate::editors::trigger_panel::show(&self.form, &self.resources, &self.trigger);
        }
        let mut model = self.read_form().ok_or("no item loaded")?;
        let item = self.item.as_ref().ok_or("no item loaded")?;
        form::fill_missing(&self.form, &mut model);
        let guid = model.guid.clone();
        let name = self.form.text("$INAME");
        let description_guid = self.form.text("$IGUID_D").trim().to_owned();
        model.follow_changes(&item.loaded);
        model.standard.name = Some(name.clone());
        for origin in &mut model.origins {
            origin.weight = self.origin_weight(&origin.list_type, origin.weight.as_deref());
        }
        if self.icon_file().is_some() {
            model.standard.icon_filename = Some(product_icon_filename(&name));
        }
        // 56371: with the changes that were made in the text editor
        let source = read_current_asset(&self.resources);
        let source = source.as_deref().unwrap_or(&item.asset_xml);
        let author = modtool_author(&self.resources);
        let xml = modops_wrapper_after(ITEM_ANCHOR_GUID, &author, &guid, source);
        let (xml, mut notes, triggers) = save_tools::append_export_triggers(
            &xml,
            &ExportTriggers {
                guid: &guid,
                extra_guids: &[&description_guid],
                state: &self.trigger,
                chain_guid: None,
                reset: false,
                for_game_objects: false,
            },
            &self.texts,
            self.loaded.as_ref(),
            &self.resources,
        )?;
        let mut collector = format!("{guid} (object name);{description_guid} (description text);");
        collector.push_str(&triggers);
        let mut document = Document::parse(&xml).map_err(|error| error.to_string())?;
        let mut pool = String::new();
        if model.has_trade_pool() {
            // 57069: after the triggers
            let mut used = standard_guids_in_document(&document);
            used.extend([guid.clone(), description_guid.clone()]);
            let used: Vec<&str> = used.iter().map(String::as_str).collect();
            pool = self.free_guid(&used);
            collector.push_str(&format!("{pool} (tradelist);"));
        }
        model
            .write(&mut document, &pool)
            .and_then(|()| model.write_lists(&mut document, &pool, &|list| self.template_of(list)))
            .map_err(|error| error.to_string())?;
        let mut output = document.to_string();

        // SAVEMODTOOLDATA (57226)
        let goods = model.passive_trade.pool_items.iter();
        let modtool = ModToolData {
            item_harbour_activity: goods.filter_map(|good| good.item_link.clone()).collect(),
            item_origins: model
                .origins
                .iter()
                .map(|row| {
                    let weight = row.weight.clone().unwrap_or_default();
                    (row.list_type.clone(), weight)
                })
                .collect(),
            item_craftable: Some((model.nate_trelawney, model.nate_arctic)),
            ..base_modtool_data(&author, trigger_output_state_from_ui(&self.trigger))
        };
        crate::data::modtool_data::save(
            &mut output,
            LegacyEditor::Item,
            &modtool,
            &author,
            &mut notes,
        );
        let list_names = self.add_effect_lists(&mut output, &model.item_effect.targets)?;
        notes.extend(crate::data::packaging::validate_export_modops(&output)?);
        Ok(ExportBundle {
            model,
            name,
            description_guid,
            description,
            output,
            modtool,
            author,
            collector,
            list_names,
            notes,
        })
    }

    /// 57232-57249: own effect lists go into the mod, so it works without the
    /// mod of the list. Returns their numbers and names.
    pub(super) fn add_effect_lists(
        &self,
        output: &mut String,
        targets: &[String],
    ) -> Result<Vec<(String, String)>, String> {
        let Some(files) = self.resources.editor_files.as_deref() else {
            return Ok(Vec::new());
        };
        let mut names = Vec::new();
        let mut document = None;
        for guid in targets.iter().filter(|guid| is_mod_guid(guid)) {
            let folder = files.join("_lEffectsMODs");
            let Some(file) = modtool_features::object_files::find_by_id(&folder, guid, false)
            else {
                continue;
            };
            let bytes = fs::read(&file).map_err(|error| format!("{}: {error}", file.display()))?;
            let list = Document::parse_bytes(&bytes)
                .map_err(|error| format!("{}: {error}", file.display()))?;
            let base = match &mut document {
                Some(base) => base,
                None => {
                    document.insert(Document::parse(output).map_err(|error| error.to_string())?)
                }
            };
            add_file_documents(base, &list).map_err(|error| error.to_string())?;
            names.push((guid.clone(), self.text_for(guid)));
        }
        if let Some(document) = document {
            *output = document.to_string();
        }
        Ok(names)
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
        let guid = &bundle.model.guid;
        let name = match bundle.name.trim() {
            "" => guid,
            _ => &bundle.name,
        };
        let mut export = ExportRequest::new(
            crate::data::mod_export::export_layout(&app_root, &bundle.author),
            LegacyEditor::Item,
            name.clone(),
            guid.clone(),
        )
        .with_description(bundle.description.clone(), bundle.description_guid.clone())
        .with_region("")
        .with_save_xml(bundle.output.clone());
        export.modtool = bundle.modtool.clone();
        export.icon_source = self.icon_file();
        if !bundle.list_names.is_empty() {
            export
                .languages
                .get_or_insert_default()
                .extra_entries
                .clone_from(&bundle.list_names);
        }
        let mut request = crate::windows::createmod_ui::CreateModRequest::new(export);
        request.collector = bundle.collector.clone();
        crate::data::mod_export::apply_create_mod_install_defaults(
            &mut request,
            &self.resources,
            &app_root,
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

    pub(super) fn build_report(&self) -> String {
        format!(
            "editor: Item (Item)\nassets_loaded: {}\ntexts_entries: {}\nmain_child_windows: {}\nmodel: {:?}\n{}",
            self.loaded.is_some(),
            self.texts.len(),
            crate::ui::native::inspect::children(self.form.hwnd).len(),
            self.read_form(),
            self.export_status.as_deref().unwrap_or(""),
        )
    }

    pub(super) fn write_report(&mut self) {
        if !std::mem::replace(&mut self.report_written, true)
            && let Some(path) = &self.opts.dump_report
            && let Err(error) = fs::write(path, self.build_report())
        {
            eprintln!("warning: {}: {error}", path.display());
        }
    }
}
