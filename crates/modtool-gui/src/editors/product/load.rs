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
        crate::program::loading_screen::reveal(&self.form, welcome, self.lang, &self.resources);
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
            .or_else(|| crate::data::save_tools::last_object(&self.resources, EditorKind::Product))
            .unwrap_or_else(|| DEFAULT_PRODUCT_GUID.to_owned());
        let record_index = loaded.find_object(&requested).or_else(|| {
            loaded.catalog.assets.iter().position(|asset| {
                let is_product =
                    |template: &str| matches!(template, "Product" | "Product_Ammunition");
                is_product(&asset.template) || is_product(&asset.effective_template)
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
                model.trigger.bind = crate::editors::trigger_panel::bound();
                crate::data::save_tools::keep_working_copy(&self.resources, &model.guid);
                let home = crate::program::paths::uses_home();
                if home
                    && let Some(trigger) = crate::data::save_tools::find_triggers(
                        self.form.hwnd,
                        self.lang,
                        &self.resources,
                        &self.texts,
                        &model.guid,
                        &model.trigger,
                        crate::editors::trigger_output::AssetPoolScope::Default,
                        false,
                    )
                {
                    model.trigger = trigger;
                }
                // LOADMODTOOLDATA (48852)
                let block = crate::data::save_tools::load_modtool_block(
                    editor_files.as_deref(),
                    &model.guid,
                );
                if let Some(block) = &block {
                    crate::data::save_tools::show_modtool_block(&self.form, self.lang, block);
                    if let Some(state) = &block.data.trigger_state {
                        model.trigger = trigger_state_from_output(state, &self.texts);
                        model.trigger.bind = crate::editors::trigger_panel::bound();
                    }
                    if let Some(regions) = &block.data.regions {
                        for (index, region) in REGION_NAMES.iter().enumerate() {
                            model.regions[index] = regions.contains(region);
                        }
                    }
                    model.apply_product_lists(&block.data.product_lists, &self.texts);
                }
                if home {
                    crate::data::save_tools::remember_last_object(
                        &crate::program::paths::home(&self.resources),
                        EditorKind::Product,
                        &model.guid,
                    );
                }
                self.model = Some(model);
                self.bound_once = true;
                // 50389: nothing of the product before stays
                for index in 1..=9 {
                    self.form.set_text(&format!("$PRODPOPVALUES[{index}]"), "");
                }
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
        let temp = self.quick_folder();
        match load_object(
            self.loaded.as_mut(),
            &self.resources,
            &temp,
            guid,
            EditorKind::Product,
        ) {
            LoadTarget::Here(index) => self.load_product_record(index, guid.trim(), false),
            LoadTarget::Editor(kind) => self.request_editor(kind),
            LoadTarget::Nowhere => {}
        }
    }

    /// The folder of the quick files
    pub(super) fn quick_folder(&self) -> PathBuf {
        quick_files::temp_folder(&self.resources, self.quick_root_override.as_deref())
    }

    /// `DEFSAVE` (72056)
    pub(super) fn save_quick_state(&mut self) {
        if quick_files::enabled(&self.opts, self.quick_root_override.as_deref()) {
            let icon = self.current_icon.as_deref();
            quick_files::save(&self.form, &self.quick_folder(), EditorKind::Product, icon);
        }
    }

    /// `DEFLOAD` (72073); `true` when there was something to restore.
    pub(super) fn load_quick_state(&mut self) -> bool {
        if !quick_files::enabled(&self.opts, self.quick_root_override.as_deref()) {
            return false;
        }
        let Some(icon) =
            quick_files::restore(&self.form, &self.quick_folder(), EditorKind::Product)
        else {
            return false;
        };
        if !icon.is_empty() {
            self.icons().update_icon(
                &self.form,
                &icon,
                crate::editors::object_icon::DEFAULT_BACKDROP,
            );
            self.current_icon = Some(icon);
        }
        true
    }
}
