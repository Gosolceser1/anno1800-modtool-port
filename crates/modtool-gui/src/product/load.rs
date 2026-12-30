//! Opening a product (`LOADPRODUCTXML` 50394, `LOADMODTOOLDATA` 48852).

use super::*;

impl ProductApp {
    pub(super) fn start_loading(&mut self) {
        if self.opts.no_load {
            return;
        }
        let Some(assets) = self.resources.assets.clone() else {
            return;
        };
        if let Err(error) = self.loader.start(assets) {
            eprintln!("warning: {error}");
        } else {
            self.form.set_text("$LBAPPTITLE", "Loading...");
        }
    }

    pub(super) fn poll_loader(&mut self) {
        for event in self.loader.poll() {
            match event {
                LoaderEvent::Progress(progress) => {
                    if !self.bound_once {
                        self.form.set_text("$LBAPPTITLE", progress.stage.label());
                    }
                }
                LoaderEvent::Finished(result) => match *result {
                    Ok(loaded) => {
                        self.loaded = Some(loaded);
                        self.texts = self.resources.load_texts(self.lang).unwrap_or_default();
                        self.bind_default_product();
                        self.form.set_text("$LBAPPTITLE", "");
                        self.reveal();
                    }
                    Err(error) => {
                        self.form.set_text("$LBAPPTITLE", "");
                        self.reveal();
                        if !self.load_error_reported {
                            self.load_error_reported = true;
                            message_box(
                                self.form.hwnd,
                                &format!("Could not load assets.xml:\n{error}"),
                                APP_TITLE,
                                0x30,
                            );
                        }
                    }
                },
            }
        }
    }

    /// Shows the editor once it has its object (`HIDEEMPTYGUI` 66000).
    pub(super) fn reveal(&mut self) {
        let welcome = std::mem::take(&mut self.opts.welcome_help);
        crate::loading_screen::reveal(&self.form, welcome, self.lang, &self.resources);
    }

    pub(super) fn bind_default_product(&mut self) {
        let Some(loaded) = self.loaded.as_ref() else {
            return;
        };
        let requested = self
            .opts
            .guid
            .clone()
            .or_else(|| std::env::var("MODTOOL_GUID").ok())
            .or_else(|| crate::save_tools::last_object(&self.resources, EditorKind::Product))
            .unwrap_or_else(|| DEFAULT_PRODUCT_GUID.to_owned());
        let record_index = loaded.find_object(&requested).or_else(|| {
            loaded.catalog.assets.iter().position(|asset| {
                asset.template == "Product" || asset.effective_template == "Product"
            })
        });
        let Some(record_index) = record_index else {
            return;
        };
        let guid = loaded.catalog.assets[record_index].guid.clone();
        self.load_product_record(record_index, &guid, true);
    }

    pub(super) fn load_product_record(
        &mut self,
        record_index: usize,
        guid: &str,
        quiet_errors: bool,
    ) {
        if let Some(loaded) = self.loaded.as_mut() {
            loaded.restore_record(record_index);
        }
        let Some(loaded) = self.loaded.as_ref() else {
            return;
        };
        let _wait = WaitCursor::new();
        let editor_files = self.resources.editor_files.clone();
        match ProductModel::load(
            loaded,
            record_index,
            editor_files.as_deref(),
            &self.texts,
            self.lang,
        ) {
            Ok(mut model) => {
                self.current_icon = None;
                model.trigger.bind = crate::trigger_panel::bound();
                crate::save_tools::keep_working_copy(&self.resources, &model.guid);
                let home = crate::paths::uses_home();
                if home
                    && let Some(trigger) = crate::save_tools::find_triggers(
                        self.form.hwnd,
                        self.lang,
                        &self.resources,
                        &self.texts,
                        &model.guid,
                        &model.trigger,
                        crate::trigger_output::AssetPoolScope::Default,
                        false,
                    )
                {
                    model.trigger = trigger;
                }
                // LOADMODTOOLDATA (48852)
                let block =
                    crate::save_tools::load_modtool_block(editor_files.as_deref(), &model.guid);
                if let Some(block) = &block {
                    crate::save_tools::show_modtool_block(&self.form, self.lang, block);
                    if let Some(state) = &block.data.trigger_state {
                        model.trigger = trigger_state_from_output(state, &self.texts);
                        model.trigger.bind = crate::trigger_panel::bound();
                    }
                    if let Some(regions) = &block.data.regions {
                        for (index, region) in REGION_NAMES.iter().enumerate() {
                            model.regions[index] = regions.contains(region);
                        }
                    }
                    model.apply_product_lists(&block.data.product_lists, &self.texts);
                }
                if home {
                    crate::save_tools::remember_last_object(
                        &crate::paths::home(&self.resources),
                        EditorKind::Product,
                        &model.guid,
                    );
                }
                self.model = Some(model);
                self.bound_once = true;
                self.sync_form_from_model();
                // DEFLOAD at the end of LOADMODTOOLDATA (49038)
                if self.load_quick_state() {
                    self.read_form();
                }
                self.refresh_demand_panel();
                self.select_first_product_list();
                self.finish_loading();
            }
            Err(error) => {
                if !quiet_errors {
                    message_box(
                        self.form.hwnd,
                        &format!("FileNameFromID: {guid}\n{error}"),
                        "ERROR",
                        0x30,
                    );
                }
            }
        }
    }

    /// `LOADGENERAL` (52075)
    pub(super) fn finish_loading(&mut self) {
        self.form.set_focus_var("$DEFIMPORT");
        let guid = self.form.text("$IGUID");
        self.add_to_history(&guid);
    }

    /// `LOADOBJECT` (72105) for a chosen GUID.
    pub(super) fn load_search_result_guid(&mut self, guid: &str) {
        let workspace = self.quick_workspace();
        match load_object(
            self.loaded.as_mut(),
            &self.resources,
            &workspace,
            guid,
            EditorKind::Product,
        ) {
            LoadTarget::Here(index) => self.load_product_record(index, guid.trim(), false),
            LoadTarget::Editor(kind) => self.request_editor(kind),
            LoadTarget::Nowhere => {}
        }
    }

    /// Writable quicksave workspace (`<settings_app_root>/quicksave`, or the
    /// test override).
    pub(super) fn quick_workspace(&self) -> crate::quicksave::QuickSaveWorkspace {
        quick_workspace(&self.resources, self.quick_root_override.as_deref())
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

    /// `DEFSAVE` (72056)
    pub(super) fn save_quick_state(&mut self) {
        if !self.quick_wiring_enabled() {
            return;
        }
        let workspace = self.quick_workspace();
        let icon = self.current_icon.clone().unwrap_or_default();
        let kind = crate::quicksave::QuickSaveKind::Product;
        if let Err(error) = save_form_quick_compat(&self.form, &workspace, kind, icon) {
            eprintln!("warning: DEFSAVE: {error}");
        }
    }

    /// `DEFLOAD` (72073); `true` when there was something to restore.
    pub(super) fn load_quick_state(&mut self) -> bool {
        if !self.quick_wiring_enabled() {
            return false;
        }
        let workspace = self.quick_workspace();
        let kind = crate::quicksave::QuickSaveKind::Product;
        let Some(report) = restore_quick(&self.form, &workspace, kind) else {
            return false;
        };
        if let Some(icon) = report.current_icon.filter(|icon| !icon.trim().is_empty()) {
            self.icons()
                .update_icon(&self.form, &icon, crate::object_icon::DEFAULT_BACKDROP);
            self.current_icon = Some(icon);
        }
        true
    }
}
