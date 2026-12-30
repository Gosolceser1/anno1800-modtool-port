//! Events of the window and the menus.

use super::*;

impl BuildingApp {
    pub(super) fn dispatch(&mut self, event: UiEvent) {
        if self.dispatch_model_viewer(event) || self.history_event(&event) {
            return;
        }
        // The window of a key event is the control with the focus.
        if let UiEvent::Key { vk, ctrl, .. } = event {
            self.handle_key(vk, ctrl);
            return;
        }
        if event.window() == self.extras.hwnd as isize {
            self.handle_extras_event(event);
            return;
        }
        if event.window() != self.form.hwnd as isize {
            return;
        }
        if self.with_panel(|panel, host| panel.event(&event, host)) {
            self.read_form();
            return;
        }
        match event {
            UiEvent::Close { .. } => {
                self.save_quick_state();
                self.quit = true;
            }
            UiEvent::Destroyed { .. } => self.quit = true,
            UiEvent::Command { id, code, .. } => self.handle_command(id, code),
            UiEvent::MenuCommand { id, .. } => self.handle_menu_command(id),
            UiEvent::ContextMenu { target, .. } => self.handle_right_click(target),
            UiEvent::AltClick { target, .. } => {
                if let Some(guid) = alt_click(&self.form, self.loaded.as_ref(), target) {
                    self.load_search_result_guid(&guid);
                }
            }
            _ => {}
        }
    }

    /// The model viewer closes with its own button or `Esc`.
    pub(super) fn dispatch_model_viewer(&mut self, event: UiEvent) -> bool {
        let Some(viewer) = self.model_viewer.as_mut() else {
            return false;
        };
        let escape = matches!(event, UiEvent::Key { vk: 0x1B, .. });
        if event.window() != viewer.hwnd() as isize && !escape {
            return false;
        }
        if viewer.handle_event(event) || viewer.is_closed() {
            self.model_viewer = None;
            self.show_viewer_button();
        }
        true
    }

    /// `INFOBOX` (68268)
    pub(super) fn open_help(&self, chapter: &str) {
        crate::help::show(chapter, self.lang, &self.resources);
    }

    /// `$FACTORYEXGUI`: incidents.
    pub(super) fn handle_extras_event(&mut self, event: UiEvent) {
        match event {
            UiEvent::Close { .. } => self.hide_extras(),
            // The tab control
            UiEvent::Notify { id, .. } if self.extras.kind_by_control_id(id) == Some(Kind::Tab) => {
                self.extras.sync_tab_from_control(id);
            }
            UiEvent::Command { id, code, .. } => match self.extras.var_by_control_id(id) {
                Some("$BTCLOSEEX") if code == 0 => self.hide_extras(),
                Some(var) if code == EN_CHANGE => {
                    let value = self.extras.text(var);
                    if let Some(model) = self.model.as_mut() {
                        model.commit_var(var, &value, false);
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }

    pub(super) fn show_extras(&mut self) {
        self.extras_block = Some(ModalDesaturation::on(self.form.hwnd, &self.resources));
        self.extras.show();
    }

    pub(super) fn hide_extras(&mut self) {
        self.extras_block = None;
        self.extras.hide();
        self.form.foreground();
    }

    /// `CHECKKEYBOARD` (52123)
    pub(super) fn handle_key(&mut self, vk: u32, ctrl: bool) {
        if !crate::settings_ui::shortcut_allowed(&self.resources, vk, ctrl) {
            return;
        }
        match vk {
            0x70 /* F1 */ => self.request_editor(EditorKind::Product),
            0x71 /* F2 */ => self.request_editor(EditorKind::Farm),
            0x72 /* F3 */ => self.request_editor(EditorKind::Factory),
            0x73 /* F4 */ => self.request_editor(EditorKind::Item),
            0x74 /* F5 */ => self.request_editor(EditorKind::Vehicle),
            0x75 /* F6 */ => self.request_editor(EditorKind::Public),
            // The key shows the building itself, the button the chosen model.
            0x76 /* F7 */ => self.toggle_model_viewer("$IGUID"),
            0x77 /* F8 */ => self.open_xml_search_dialog(),
            0x78 /* F9 */ => self.import_object(),
            0x79 /* F10 */ => self.export(),
            0x4F /* O */ if ctrl => self.import_object(),
            0x53 /* S */ if ctrl => self.export(),
            _ => {}
        }
    }

    /// `GUIHANDLERCLICK` (52394) and the menus of two buttons.
    pub(super) fn handle_right_click(&mut self, target: isize) {
        let Some(var) = self.form.var_by_hwnd(target as HWND) else {
            return;
        };
        if matches!(var, "$BTFINDERCUR" | "$DEFTOOLS") {
            if let Some(command) = self.form.show_menu_at(var, true) {
                self.handle_menu_command(command);
            }
            return;
        }
        if right_click(&self.form, &self.icons(), self.appmode(), target).is_empty() {
            return;
        }
        self.read_form();
        if var == "$BTTIER0" {
            self.draw_pictures();
        } else if var.starts_with("$BTTIER1") {
            // 72362
            self.create_tiers();
            self.draw_tiers();
        }
    }

    pub(super) fn handle_menu_command(&mut self, id: u32) {
        let Some(var) = self.form.menu_var_by_id(id) else {
            return;
        };
        match var {
            "$M_HIST_DEL" => self.clear_history(),
            "$M_HIST_SHOW" => self.choose_from_history(),
            "$M_DEFCOMPOSE" | "$M_DEFMODMAN" => {
                let mods = self.tools().open_mod_tools_dialog(var == "$M_DEFMODMAN");
                save_tools::pick_up_mods(
                    &self.resources,
                    self.lang,
                    &mods,
                    self.loaded.as_mut(),
                    &mut self.texts,
                );
                self.chain_index = None;
            }
            "$M_DEFFERTILITY" => self.tools().open_fertility_dialog(),
            "$M_DEFGLOBAL" => self.tools().open_global_settings_dialog(),
            "$M_DEFWORLDMAPPER" => crate::worldmap_app::open(self.form.hwnd, &self.opts),
            "$M_DEFGUIDMGR" => self.tools().open_guid_manager_dialog(),
            "$M_DEFEMERGENCY" => self.tools().open_emergency_dialog(),
            // 58463
            "$M_IGNOREMODS" => {
                if self.tools().open_ignore_mods() {
                    self.with_panel(|panel, host| panel.reload(host));
                }
            }
            "$M_DEFSPLITTER" => self.tools().open_splitter_dialog(),
            "$M_DEFICONLIB" => self.tools().open_icon_library_dialog(),
            "$M_DEFSETTINGS" => self.open_about_dialog(),
            _ => {}
        }
    }

    pub(super) fn handle_command(&mut self, id: u32, code: u16) {
        let Some(var) = self.form.var_by_control_id(id) else {
            return;
        };
        if self.form.kind_by_control_id(id) == Some(Kind::Tab) {
            return;
        }
        if self.trigger_command(var, code) {
            return;
        }
        match code {
            EN_CHANGE => {
                let value = self.form.text(var);
                if let Some(model) = self.model.as_mut() {
                    model.commit_var(var, &value, false);
                }
            }
            CBN_SELCHANGE => self.handle_combo(var),
            0 => self.click(var),
            _ => {}
        }
    }

    /// The trigger panel (`CHECKTRIGGERRADIO` 52262).
    pub(super) fn trigger_command(&mut self, var: &str, code: u16) -> bool {
        let guid = self.form.text("$IGUID");
        let state = crate::trigger_panel::read(&self.form);
        let new = crate::trigger_panel::TriggerPanel {
            form: &self.form,
            lang: self.lang,
            resources: &self.resources,
            loaded: self.loaded.as_ref(),
            texts: &self.texts,
            seam: &mut self.picker_seam,
            guid: &guid,
            scope: AssetPoolScope::Default,
        }
        .command(var, code, &state);
        let Some(new) = new else {
            return false;
        };
        if let Some(model) = self.model.as_mut() {
            model.trigger = new;
        }
        true
    }

    pub(super) fn handle_combo(&mut self, var: &str) {
        self.read_form();
        match var {
            "$CBPARTICIPANTS" => {
                if let Some(index) = self.form.combo_selected(var) {
                    self.quick_edit(index);
                    self.sync_form_from_model();
                }
            }
            // UPDATEFERTILITY
            "$CBFERTILITY" => {
                let index = self.form.combo_selected(var).unwrap_or(0);
                let guid = self.fertility_items.get(index).map_or("", |item| &item.0);
                self.form.set_text("$IFERTILITYGUID", guid);
                self.read_form();
            }
            // UPDATEDECALOPTION (67449)
            "$CBTERRAINTYPE" => {
                let chosen = self.form.combo_selected(var).unwrap_or(0) > 0;
                self.form.set_enabled_var("$CADDDECAL", chosen);
            }
            _ => {}
        }
    }

    /// A click on `var`: the action, then the model takes over the controls.
    pub(super) fn click(&mut self, var: &str) {
        self.read_form();
        self.handle_click(var);
        self.read_form();
    }

    pub(super) fn handle_click(&mut self, var: &str) {
        let form = &self.form;
        match var {
            "$DEFEXPORT" => self.export(),
            "$DEFCANCEL" => {
                self.save_quick_state();
                self.quit = true;
            }
            "$BTMINIMIZE" => form.minimize(),
            "$BTEXTRAS" => self.show_extras(),
            "$BTDONATE" => self.open_about_dialog(),
            "$BTTRANS" => {
                if self.tools().open_translator_dialog() {
                    self.request_editor(self.editor_kind());
                }
            }
            "$BTGETFRESHGUID" => self.new_object(),
            "$BTFRESHPRODCHAIN" => {
                if let Some(guid) = self.free_guid(&[]) {
                    self.show_chain_guid(&guid);
                }
            }
            "$BTSWITCHLANG" => self.switch_language(),
            "$BTRELOAD" => self.reload(),
            "$BTHELP" if self.is_factory() => self.open_help("#factoryeditor"),
            "$BTHELP" => self.open_help("#farmeditor"),
            "$BTHELPTRIGGER" => self.open_help("#trigger"),
            "$BTHELPTARGETLIST" => self.open_help("#targets"),
            "$BTHELPBUILDMENU" => self.open_help("#buildmenu"),
            "$BTINFOREGION" => self.open_help("#Region"),
            "$BTONLINEHELPBUILDMENU" => {
                crate::shell::open(ONLINE_BUILD_MENU_URL);
            }
            "$BTFINDER" => {
                if let Err(error) = crate::app::open_external_xml_editor(form.hwnd, &self.resources)
                {
                    self.warn(&error);
                }
            }
            "$BTFINDERCUR" => self.toggle_history(),
            "$DEFPRODUCT" => self.request_editor(EditorKind::Product),
            "$DEFFARM" => self.request_editor(EditorKind::Farm),
            "$DEFFACTORY" => self.request_editor(EditorKind::Factory),
            "$DEFITEM" => self.request_editor(EditorKind::Item),
            "$DEFVEHICLE" => self.request_editor(EditorKind::Vehicle),
            "$DEFPUBLIC" => self.request_editor(EditorKind::Public),
            "$DEFDOCKLANDS" => self.request_editor(EditorKind::Docklands),
            "$DEFRESEARCH" => self.request_editor(EditorKind::Research),
            "$DEFTOOLS" => {
                if let Some(command) = form.show_menu_at("$DEFTOOLS", false) {
                    self.handle_menu_command(command);
                }
            }
            "$DEFXMLSEARCH" => self.open_xml_search_dialog(),
            "$DEFIMPORT" => self.import_object(),
            "$BTSHOWMYITEMS" => self.show_related_items(),

            "$BTPEEK" => self.peek_target_list(),
            "$BTTARGETCLEAR" => form.listview_clear("$LTARGETLIST"),
            "$BTTARGETDEL" => form.listview_delete_selected("$LTARGETLIST"),
            "$BTTARGETDEF" => {
                let files = self.resources.editor_files.as_deref();
                let rows = effect_rows_for(files, &self.last_guid, &self.texts, self.lang);
                self.show_effects(&rows);
            }
            "$BTADDTARGETGROUP" => {
                for guid in self.quick_load(&QuickRequest::new("#_lEffects", -1).multi()) {
                    let row = [self.text_for(&guid), guid];
                    self.form.listview_add_row("$LTARGETLIST", &row);
                }
            }

            "$CHASMODULES" | "$CHASRANGE" => self.show_farm_area(),
            "$CMODERATE" | "$CCOLONY01" | "$CARCTIC" | "$CAFRICA" | "$BTCONVERTREGION" => {
                self.convert_region();
            }

            "$BTICON" => self.open_icon_chooser_dialog(),
            "$BTOBJID" => {
                let file = if self.is_factory() {
                    "factory_ids.cache"
                } else {
                    "farm_ids.cache"
                };
                self.pick_from_cache(var, "ID", file);
            }
            "$BTFREEAREATYPE" => self.pick_from_cache(var, "Type", "freeAreaTypes.cache"),
            "$BTCHOOSEINFLUENCECOSTTYPE" => self.pick_influence_cost_type(),
            "$BTMODEL" => {
                let current = form.text("$IMODELGUID");
                let picked = pick_model(
                    &mut self.picker_seam,
                    self.form.hwnd,
                    self.lang,
                    &self.resources,
                    Some(current.as_str()).filter(|guid| !guid.is_empty()),
                );
                if let Some(guid) = picked {
                    self.form.set_text("$BTMODEL", &self.text_for(&guid));
                    self.form.set_text("$IMODELGUID", &guid);
                    self.form.update_tip("$BTMODEL", &guid);
                }
            }
            "$BTMODELDEF" => {
                form.set_text("$BTMODEL", &self.text_for(&self.last_guid));
                form.set_text("$IMODELGUID", &self.last_guid);
            }
            "$BTMODELVIEW" => self.toggle_model_viewer("$IMODELGUID"),
            "$BTSOUND" => {
                if let Some(guid) = self.pick_one("#_tFarms;#_tFactories", 1) {
                    self.form.set_text("$BTSOUND", &self.text_for(&guid));
                    self.form.set_text("$ISOUNDGUID", &guid);
                }
            }
            "$BTSOUNDDEF" => {
                form.set_text("$BTSOUND", &self.text_for(&self.last_guid));
                form.set_text("$ISOUNDGUID", &self.last_guid);
            }

            "$BTBOOSTER" => self.pick_booster(),
            "$BTOBJFERTI" => {
                if ctrl_pressed() {
                    form.set_text("$BTOBJFERTI", "---");
                    form.set_text("$IOBJFERTIGUID", "");
                } else if let Some(guid) = self.pick_one("_tFertiFactory", 1) {
                    self.form.set_text("$BTOBJFERTI", &self.text_for(&guid));
                    self.form.set_text("$IOBJFERTIGUID", &guid);
                }
            }
            "$BTMODULE" => {
                if let Some(guid) = self.pick_one("#_tFarmfields", 1) {
                    self.form.set_text("$BTMODULE", &self.text_for(&guid));
                    self.form.set_text("$IMODULEGUID", &guid);
                }
            }
            "$BTCLONEFARMFIELD" => self.open_clone_farm_field_dialog(),
            "$BTFERTILITYEDITOR" => self.tools().open_fertility_dialog(),

            "$BTMAINTENANCE1" => {
                self.pick_good(
                    var,
                    "$IMAINTENANCEGUID1",
                    -5,
                    &[("$IMAINTENANCEAMOUNT1", "25")],
                );
            }
            "$BTMAINTENANCE2" => {
                self.pick_good(
                    var,
                    "$IMAINTENANCEGUID2",
                    -8,
                    &[("$IMAINTENANCEAMOUNT2", "250")],
                );
            }
            "$BTTIER0" => self.pick_output(),
            "$BTTIER1_1" | "$BTTIER1_2" => self.pick_input(var),
            _ if var.starts_with("$BTTIER") => self.choose_producer(var),
            _ => {
                if let Some(number) = var.strip_prefix("$BTINGREDIENT") {
                    let amount = format!("$IAMOUNT{number}");
                    let guid = format!("$IINGREDIENTGUID{number}");
                    self.pick_good(var, &guid, -3, &[(&amount, "10")]);
                }
            }
        }
    }
}
