//! Loading an item and keeping it between two starts.

use super::*;

impl ItemApp {
    pub(super) fn bind_default(&mut self) {
        let Some(loaded) = self.loaded.as_ref() else {
            return;
        };
        let requested = self
            .opts
            .guid
            .clone()
            .or_else(|| std::env::var("MODTOOL_GUID").ok())
            .or_else(|| save_tools::last_object(&self.resources, EditorKind::Item))
            .unwrap_or_else(|| DEFAULT_ITEM_GUID.to_owned());
        let record = loaded
            .find_object(&requested)
            .or_else(|| loaded.find_object(DEFAULT_ITEM_GUID));
        if let Some(record) = record
            && self.load_record(record)
        {
            self.load_quick_state();
        }
    }

    /// `LOADITEMXML` (49395)
    pub(super) fn load_record(&mut self, record: usize) -> bool {
        let _wait = WaitCursor::new();
        let Some(loaded) = self.loaded.as_mut() else {
            return false;
        };
        loaded.restore_record(record);
        let guid = loaded.catalog.assets[record].guid.clone();
        let read = || -> Result<(String, ItemEditor), String> {
            let (document, node) = asset_copy(loaded, &guid)?;
            let xml = serialize_asset_xml(&document, node).map_err(|error| error.to_string())?;
            let mut editor =
                ItemEditor::load_node(&document, node).map_err(|error| error.to_string())?;
            // 49732: the goods are in a pool of their own.
            let pool = editor.model.passive_trade.as_ref();
            if let Some(pool) = pool.and_then(|passive| passive.gen_pool.clone())
                && let Ok((document, node)) = asset_copy(loaded, &pool)
            {
                editor.attach_passive_pool_items(read_reward_pool_items(&document, node));
            }
            Ok((xml, editor))
        };
        match read() {
            Ok((asset_xml, editor)) => {
                self.show_item(asset_xml, editor);
                true
            }
            Err(error) => {
                message_box(self.form.hwnd, &error, "ERROR", 0x30);
                false
            }
        }
    }

    /// The lists of the game with this item: origins and the crafters of Cape
    /// Trelawney and the Arctic.
    pub(super) fn usage(&self, guid: &str) -> (Vec<OriginRow>, bool, bool) {
        let (Some(loaded), Some(files)) =
            (self.loaded.as_ref(), self.resources.editor_files.as_deref())
        else {
            return Default::default();
        };
        let find = |folder: &str, tag: &str, parent: Option<&str>| -> Vec<UsageList> {
            usage_lists(loaded, files, &self.texts, guid, folder, tag, parent)
        };
        let crafters = find("_lNate", "Item", Some("CraftableItems"));
        let crafted_by = |list: &str| crafters.iter().any(|entry| entry.guid == list);
        let origins = find("_lAllSources", "ItemLink", None)
            .into_iter()
            .map(|list| OriginRow {
                name: Some(list.name),
                weight: self.origin_weight(&list.guid, list.weight.as_deref()),
                list_type: list.guid,
            })
            .collect();
        (origins, crafted_by("77"), crafted_by("117422"))
    }

    /// The probability of an item in a list: 50 when none is given (49357).
    pub(super) fn origin_weight(&self, list: &str, weight: Option<&str>) -> Option<String> {
        let given = weight.map(str::trim).filter(|weight| !weight.is_empty());
        given
            .or_else(|| (self.template_of(list) == WEIGHTED_POOL).then_some("50"))
            .map(str::to_owned)
    }

    /// `LOADITEMXML_INTERNAL` (49437) and the steps after it.
    pub(super) fn show_item(&mut self, asset_xml: String, mut editor: ItemEditor) {
        let guid = editor.model.guid.clone();
        let editor_files = self.resources.editor_files.clone();
        write_current_asset(&self.resources, &guid, &asset_xml);
        let (origins, trelawney, arctic) = self.usage(&guid);
        editor.model.origins = origins;
        editor.model.nate_trelawney = trelawney;
        editor.model.nate_arctic = arctic;
        editor.model.craftable_flag = None;
        editor.baseline = editor.model.clone();
        let known = match is_mod_guid(&guid) {
            true => KnownOrigins::default(),
            false => KnownOrigins {
                rows: editor.model.origins.clone(),
                trelawney,
                arctic,
            },
        };

        self.trigger = TriggerState {
            bind: crate::trigger_panel::bound(),
            ..TriggerState::default()
        };
        if crate::paths::uses_home()
            && let Some(trigger) = save_tools::find_triggers(
                self.form.hwnd,
                self.lang,
                &self.resources,
                &self.texts,
                &guid,
                &self.trigger,
                AssetPoolScope::Items,
                false,
            )
        {
            self.trigger = trigger;
        }
        // LOADMODTOOLDATA (48852)
        if let Some(block) = save_tools::load_modtool_block(editor_files.as_deref(), &guid) {
            save_tools::show_modtool_block(&self.form, self.lang, &block);
            if let Some(state) = &block.data.trigger_state {
                self.trigger = trigger_state_from_output(state, &self.texts);
                self.trigger.bind = crate::trigger_panel::bound();
            }
            let mut goods = block.data.item_harbour_activity.clone();
            goods.sort();
            goods.dedup();
            if !goods.is_empty() {
                lists::set_passive_goods(&mut editor.model, &goods);
            }
            if !block.data.item_origins.is_empty() {
                let mut origins: Vec<OriginRow> = Vec::new();
                for (list, weight) in &block.data.item_origins {
                    if !origins.iter().any(|row| row.list_type == *list) {
                        origins.push(OriginRow {
                            name: None,
                            list_type: list.clone(),
                            weight: self.origin_weight(list, Some(weight)),
                        });
                    }
                }
                editor.model.origins = origins;
            }
            if let Some((trelawney, arctic)) = block.data.item_craftable {
                editor.model.nate_trelawney = trelawney;
                editor.model.nate_arctic = arctic;
            }
        }

        let name = match self.text_for(&guid) {
            name if name == guid => editor.model.standard.name.clone().unwrap_or(name),
            name => name,
        };
        let mut own_texts = Vec::new();
        let description_guid = match editor.model.standard.info_description.clone() {
            Some(description) if !description.trim().is_empty() => description,
            _ => {
                let new = self.free_guid(&[&guid]);
                self.texts.insert(&new, "");
                own_texts.push(new.clone());
                new
            }
        };
        self.close_preview();
        self.current_icon = None;
        self.residents = Residents::default();
        form::show(
            &self.form,
            &editor.model,
            &self.texts,
            &self.resources,
            editor_files.as_deref(),
        );
        show_guid(&self.form, &guid);
        self.form.set_text("$IGUID_D", &description_guid);
        self.form.set_text("$INAME", &name);
        let description = self.text_for(&description_guid);
        self.form.set_text("$IDESC", &description);
        self.item = Some(Item {
            asset_xml,
            source_guid: guid.clone(),
            editor,
            known,
            loaded_name: self.form.text("$INAME"),
            loaded_description: self.form.text("$IDESC"),
            own_texts,
        });
        self.draw_icon();
        crate::trigger_panel::show(&self.form, &self.resources, &self.trigger);
        self.form.set_text("$LBAPPTITLE", "");
        self.bound_once = true;
        if crate::paths::uses_home() {
            let home = crate::paths::home(&self.resources);
            save_tools::remember_last_object(&home, EditorKind::Item, &guid);
        }
        if self.residents_shown() {
            self.refresh_residents();
        }
        // LOADGENERAL (52075)
        self.form.set_focus_var("$DEFIMPORT");
        // The changes of the fields above are not the user's.
        let _ = drain_events();
        self.add_to_history(&guid);
    }

    /// The item as the controls show it.
    pub(super) fn read_form(&self) -> Option<ItemModel> {
        let item = self.item.as_ref()?;
        let mut model = form::read(&self.form, &item.editor.model);
        model.guid = self.guid();
        let name = self.form.text("$INAME");
        if name != item.loaded_name {
            model.standard.name = Some(name);
        }
        let description = self.form.text("$IGUID_D");
        model.standard.info_description = Some(description.trim().to_owned());
        Some(model)
    }

    /// `UPDATEICON`: the background goes with the rarity.
    pub(super) fn draw_icon(&self) {
        let rarity = self.form.combo_selected("$CBRARITY").unwrap_or(0);
        let rarity = RARITIES.get(rarity).unwrap_or(&"Common");
        let mut backdrop = format!("back_{}.bmp", rarity.to_lowercase());
        if self.resources.res_file(&backdrop).is_none() {
            backdrop = "back_factory.bmp".to_owned();
        }
        let icon = self.current_icon_path().unwrap_or_default();
        self.icons().update_icon(&self.form, &icon, &backdrop);
    }

    /// `LOADOBJECT` (72105)
    pub(super) fn load_search_result_guid(&mut self, guid: &str) {
        let workspace = self.quick_workspace();
        match load_object(
            self.loaded.as_mut(),
            &self.resources,
            &workspace,
            guid,
            EditorKind::Item,
        ) {
            LoadTarget::Here(index) => drop(self.load_record(index)),
            LoadTarget::Editor(kind) => self.request_editor(kind),
            LoadTarget::Nowhere => {}
        }
    }

    /// `IMPORTOBJECT()` (49386–49394): blocking native `QUICKLOAD("", "*", 2,
    /// 0, $PARENT)` → `LOADOBJECT($RES)`.
    pub(super) fn import_object(&mut self) {
        let outcome = pick_import_object_seam(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            self.loaded.as_ref(),
            &self.texts,
            1,
        );
        match outcome {
            Ok(Some(text)) => {
                if let Some(guid) = parse_import_guid(&text) {
                    self.load_search_result_guid(&guid);
                }
            }
            Ok(None) => {}
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Import object (IMPORTOBJECT) failed: {error}"),
                    APP_TITLE,
                    0x30,
                );
            }
        }
    }

    /// `$BTRELOAD` (72197): forget the quick files and load the object again.
    pub(super) fn reload_current(&mut self) {
        clear_quick_sandbox(&self.resources);
        let record = self
            .item
            .as_ref()
            .and_then(|item| self.loaded.as_ref()?.find_object(&item.source_guid));
        if let Some(record) = record {
            self.load_record(record);
        }
    }

    /// `DEFSAVE` (72056)
    pub(super) fn save_quick_state(&mut self) {
        ACTIVE_PAGE.set(self.form.tab_selected("$TAB1").unwrap_or(0));
        if !self.quick_wiring_enabled() || self.item.is_none() {
            return;
        }
        let workspace = self.quick_workspace();
        let icon = self.current_icon.clone().unwrap_or_default();
        let kind = crate::quicksave::QuickSaveKind::Item;
        if let Err(error) = save_form_quick_compat(&self.form, &workspace, kind, icon) {
            eprintln!("warning: DEFSAVE: {error}");
        }
    }

    /// `DEFLOAD` (72073)
    pub(super) fn load_quick_state(&mut self) {
        if !self.quick_wiring_enabled() {
            return;
        }
        let workspace = self.quick_workspace();
        let kind = crate::quicksave::QuickSaveKind::Item;
        let Some(report) = restore_quick(&self.form, &workspace, kind) else {
            return;
        };
        if let Some(icon) = report.current_icon.filter(|icon| !icon.trim().is_empty()) {
            self.current_icon = Some(icon);
        }
        self.trigger = crate::trigger_panel::read(&self.form);
        crate::trigger_panel::show(&self.form, &self.resources, &self.trigger);
        show_guid(&self.form, &self.guid());
        // The text number of a new object that was not saved yet.
        let description = self.form.text("$IGUID_D").trim().to_owned();
        if let Some(item) = self.item.as_mut()
            && !self.texts.contains(&description)
        {
            item.own_texts.push(description);
        }
        self.draw_icon();
        form::show_remove_mode(&self.form, &self.resources);
        form::show_nate_controls(&self.form);
        if self.residents_shown() {
            self.refresh_residents();
        }
        let _ = drain_events();
    }

    pub(super) fn quick_workspace(&self) -> crate::quicksave::QuickSaveWorkspace {
        crate::quick_files::quick_workspace(&self.resources, self.quick_root_override.as_deref())
    }

    /// Quick-save wiring is active for interactive launches and for tests that
    /// inject a workspace root; evidence runs keep the shared sandbox clean.
    pub(super) fn quick_wiring_enabled(&self) -> bool {
        self.quick_root_override.is_some()
            || (self.opts.auto_close_ms.is_none()
                && !self.opts.exit_after_bind
                && self.opts.dump_report.is_none()
                && self.opts.auto_save.is_none()
                && !self.opts.no_load)
    }

    /// `$BTGETFRESHGUID` (73316). The new item also gets a description of its
    /// own, so the text of the source stays as it is.
    pub(super) fn new_object(&mut self, name: &str) {
        let guid = self.free_guid(&[]);
        let description = self.free_guid(&[&guid]);
        self.form.set_text("$INAME", name);
        show_guid(&self.form, &guid);
        self.form.set_text("$IGUID_D", &description);
        if let Some(item) = self.item.as_mut() {
            item.own_texts.push(description);
        }
    }
}
