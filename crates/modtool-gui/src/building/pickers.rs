//! Choice windows, model viewer and build menu.

use super::*;

impl BuildingApp {
    /// Choose a good for the button `var`. Amounts that read as 0 get a start
    /// value (66812-66874).
    pub(super) fn pick_good(
        &mut self,
        var: &str,
        guid_var: &str,
        tag: i32,
        amounts: &[(&str, &str)],
    ) -> Option<String> {
        let guid = self.pick_one("#_pProducts", tag)?;
        self.icons()
            .set_png(&self.form, var, &guid, DEFAULT_BACKDROP);
        self.form.set_text(guid_var, &guid);
        for (amount, start) in amounts {
            if autoit_int(&self.form.text(amount)) == 0 {
                self.form.set_text(amount, start);
            }
        }
        Some(guid)
    }

    /// 71978 / 72537: the building takes the icon of its good.
    pub(super) fn pick_output(&mut self) {
        let amounts = [("$IOUTPUTAMOUNT", "1"), ("$IOUTPUTMAX", "5")];
        let Some(guid) = self.pick_good("$BTTIER0", "$IOUTPUTGUID", 2, &amounts) else {
            return;
        };
        if let Some(icon) = self.icons().icon_file(&guid) {
            self.current_icon = Some(icon.to_string_lossy().into_owned());
            self.show_icon();
        }
        self.read_form();
        self.fix_main_factory();
    }

    /// 72472-72508
    pub(super) fn pick_input(&mut self, var: &str) {
        if shift_pressed() {
            self.choose_producer(var);
            return;
        }
        let number = var.trim_start_matches("$BTTIER1_");
        let picked = self.pick_good(
            var,
            &format!("$IINPUTGUID{number}"),
            1,
            &[
                (&format!("$IINPUTAMOUNT{number}"), "1"),
                (&format!("$IINPUTMAX{number}"), "5"),
            ],
        );
        if picked.is_some() {
            self.read_form();
            self.create_tiers();
            self.draw_tiers();
        }
    }

    /// 71903
    pub(super) fn pick_booster(&mut self) {
        if ctrl_pressed() {
            self.form.set_text("$IBOOSTERTYPE", "");
            self.form.set_text("$BTBOOSTER", "---");
            self.form.set_text("$IBOOSTERGUID", "");
            return;
        }
        let Some(guid) = self.pick_one("_tBuffFactory", 1) else {
            return;
        };
        let name = self.text_for(&guid);
        let lower = name.to_lowercase();
        if lower.contains("tra") {
            self.form.set_text("$IBOOSTERTYPE", "Tractor");
        } else if lower.contains("silo") {
            self.form.set_text("$IBOOSTERTYPE", "Silo");
        }
        self.form.set_text("$BTBOOSTER", &name);
        self.form.set_text("$IBOOSTERGUID", &guid);
    }

    pub(super) fn pick_from_cache(&mut self, var: &str, title: &str, file: &str) {
        let picked = pick_id_cache(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            title,
            &translate(self.lang, "Choose"),
            file,
            0,
            0,
        );
        if let Some(value) = picked {
            self.form.set_text(var, &value);
        }
    }

    pub(super) fn pick_influence_cost_type(&mut self) {
        let picked = self.picker_seam.picked.take().or_else(|| {
            self.tools()
                .choose(&Choice {
                    title: &translate(self.lang, "Influence Cost Type"),
                    subtitle: "",
                    entries: &INFLUENCE_COST_TYPES.map(str::to_owned),
                    numsel: 1,
                    checkboxes: 0,
                    width: 200,
                    height: 500,
                    sort: false,
                    regions: false,
                })?
                .into_iter()
                .next()
        });
        if let Some(value) = picked.filter(|value| !value.is_empty()) {
            self.form.set_text("$BTCHOOSEINFLUENCECOSTTYPE", &value);
        }
    }

    /// `$CURRENTICON` as a file.
    pub(super) fn current_icon_path(&self) -> Option<String> {
        let icon = match (&self.current_icon, &self.model) {
            (Some(icon), _) => icon,
            (None, Some(model)) => &model.icon_filename,
            (None, None) => return None,
        };
        crate::iteminfo_ui::resolve_icon_path(&self.resources, icon)
            .map(|path| path.to_string_lossy().into_owned())
    }

    /// `GETITEMIMAGE` (43645)
    pub(super) fn open_icon_chooser_dialog(&mut self) {
        let modgraphics = self.tools().tool_sandbox_root().join("modgraphics");
        let current = self.current_icon_path();
        let options = crate::icon_ui::IconChooserOptions {
            current_icon: current.as_deref(),
            ctrl_pressed: ctrl_pressed(),
            modgraphics_dir: Some(modgraphics.as_path()),
            pick_file: None,
            background: None,
        };
        let chosen =
            crate::icon_ui::get_item_image(self.form.hwnd, self.lang, &self.resources, &options);
        if let Some(path) = chosen {
            self.current_icon = Some(path.replace('/', "\\"));
            self.show_icon();
        }
    }

    /// `CLONEFARMFIELD` (57950)
    pub(super) fn open_clone_farm_field_dialog(&mut self) {
        let Some(editor_files) = self.resources.editor_files.clone() else {
            return;
        };
        let chosen = crate::clonefarmfield_ui::choose_farm_field(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            &editor_files,
        );
        if let Some((id, name)) = chosen {
            match self.clone_farm_field(&editor_files, &id, &name) {
                Ok(()) => {
                    let text = translate(self.lang, "Success.");
                    self.tools().info(&text, 800, COL_GREEN);
                }
                Err(error) => self.warn(&error),
            }
        }
    }

    /// `MODCLONE` (57907): the copy becomes a mod of its own, and the farm uses
    /// it.
    pub(super) fn clone_farm_field(
        &mut self,
        editor_files: &Path,
        id: &str,
        name: &str,
    ) -> Result<(), String> {
        let (Some(model), Some(guid)) = (&self.model, self.free_guid(&[])) else {
            return Ok(());
        };
        let prefer_mods = crate::quickload::quickload_memory().prefer_mods;
        let source = object_file(editor_files, id, prefer_mods)
            .ok_or_else(|| format!("{id}: not found in _tAll"))?;
        let bytes = fs::read(&source).map_err(|error| format!("{}: {error}", source.display()))?;
        let regions = chain_selection(model).regions;
        let field = clone_farm_field_wrapper(&bytes, &guid, name, regions)
            .map_err(|error| error.to_string())?;
        let root =
            crate::app::export_app_root(&self.resources, self.export_root_override.as_deref());
        let sorter = crate::app::export_layout(&root, "").sorter().to_owned();
        let folder = format!("{sorter}{}", field.mod_folder);
        write_object_mod(
            &root.join("new_mods").join(&folder),
            "Farm Field",
            &field.xml,
            &guid,
            name,
            &[],
        )?;
        self.texts.insert(&guid, name);
        save_tools::pick_up_mod(
            &self.resources,
            &root,
            self.loaded.as_mut(),
            &folder,
            &guid,
            name,
        );
        // 58013
        self.form.set_text("$BTMODULE", name);
        self.form.set_text("$IMODULEGUID", &guid);
        Ok(())
    }

    pub(super) fn viewer_options(&self, var: &str) -> ModelViewerOptions {
        let guid = self.form.text(var);
        let options =
            ModelViewerOptions::for_model_guid(self.lang, guid.trim()).with_parent(self.form.hwnd);
        match self.resources.modtool_dir.clone() {
            Some(dir) => options.with_app_dir(dir),
            None => options,
        }
    }

    pub(super) fn show_viewer_button(&self) {
        let picture = model_viewer_button_image(self.model_viewer.is_some());
        self.form
            .set_image("$BTMODELVIEW", &self.resources, picture);
    }

    /// `MODELVIEWER(…, 1)`: open or close the viewer for the GUID in `var`.
    pub(super) fn toggle_model_viewer(&mut self, var: &str) {
        if let Some(mut viewer) = self.model_viewer.take() {
            viewer.close();
        } else {
            match open_model_viewer(&self.resources, &self.viewer_options(var)) {
                Ok(viewer) => self.model_viewer = viewer,
                Err(error) => self.warn(&error.to_string()),
            }
        }
        self.show_viewer_button();
    }

    pub(super) fn with_panel<R>(
        &mut self,
        action: impl FnOnce(&mut MenuPanel, &mut PanelHost<'_>) -> R,
    ) -> R {
        let object = self.panel_object();
        action(
            &mut self.menu_panel,
            &mut PanelHost {
                form: &self.form,
                lang: self.lang,
                resources: &self.resources,
                loaded: self.loaded.as_mut(),
                texts: &mut self.texts,
                allocator: self.allocator.as_ref(),
                seam: &mut self.picker_seam,
                object,
            },
        )
    }

    pub(super) fn panel_object(&self) -> PanelObject {
        let Some(model) = self.model.as_ref() else {
            return PanelObject::default();
        };
        PanelObject {
            guid: model.guid.clone(),
            name: model.name.clone(),
            icon: self
                .current_icon
                .clone()
                .unwrap_or_else(|| model.icon_filename.clone()),
            chain: self.is_factory().then(|| model.chain_guid.clone()),
            regions: model.regions,
            triggers: model.trigger.clone(),
        }
    }
}
