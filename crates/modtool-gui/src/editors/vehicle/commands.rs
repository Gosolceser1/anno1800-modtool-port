//! What the controls, keys and menus do.

use super::*;

impl VehicleApp {
    pub(super) fn dispatch(&mut self, event: UiEvent) {
        if self.history_event(&event) {
            return;
        }
        if let UiEvent::Key { vk, ctrl, .. } = event {
            if crate::editors::editor_tools::translator_shortcut(&self.form, vk, ctrl) {
                return;
            }
            self.handle_key(vk, ctrl);
            return;
        }
        if event.window() != self.form.hwnd as isize {
            return;
        }
        match event {
            UiEvent::Command { id, code, .. } => {
                if let Some(var) = self.form.var_by_control_id(id) {
                    self.handle_command(var, code);
                }
            }
            UiEvent::MenuCommand { id, .. } => self.handle_menu_command(id),
            UiEvent::ContextMenu { target, .. } => self.right_click(target),
            UiEvent::AltClick { target, .. } => {
                if let Some(guid) = alt_click(&self.form, self.loaded.as_ref(), target) {
                    self.load_search_result_guid(&guid);
                }
            }
            UiEvent::Close { .. } => {
                self.save_quick_state();
                self.quit = true;
            }
            UiEvent::Destroyed { .. } => self.quit = true,
            _ => {}
        }
    }

    /// `CHECKKEYBOARD` (52123)
    pub(super) fn handle_key(&mut self, vk: u32, ctrl: bool) {
        if !crate::editors::editor_tools::shortcut_allowed(&self.resources, vk, ctrl) {
            return;
        }
        match vk {
            0x70 /* F1 */ => self.request_editor(EditorKind::Product),
            0x71 => self.request_editor(EditorKind::Farm),
            0x72 => self.request_editor(EditorKind::Factory),
            0x73 /* F4 */ => self.request_editor(EditorKind::Item),
            0x75 /* F6 */ => self.request_editor(EditorKind::Public),
            0x76 => self.toggle_model_viewer("$IGUID"),
            0x77 => self.open_xml_search_dialog(),
            0x78 => self.import_object(),
            0x79 /* F10 */ => self.export(),
            0x4F /* O */ if ctrl => self.import_object(),
            0x53 /* S */ if ctrl => self.export(),
            _ => {}
        }
    }

    pub(super) fn right_click(&mut self, target: isize) {
        match self.form.var_by_hwnd(target as HWND) {
            Some(owner @ ("$BTFINDERCUR" | "$DEFTOOLS" | "$BTSAVETRADE")) => {
                if let Some(command) = self.form.show_menu_at(owner, true) {
                    self.handle_menu_command(command);
                }
            }
            _ => {
                right_click(
                    &self.form,
                    &self.icons(),
                    crate::editors::mouse::VEHICLE,
                    target,
                );
                self.trigger = crate::editors::trigger_panel::read(&self.form);
            }
        }
    }

    fn trigger_command(&mut self, var: &str, code: u16) -> bool {
        let guid = self.guid();
        let new = crate::editors::trigger_panel::TriggerPanel {
            form: &self.form,
            lang: self.lang,
            resources: &self.resources,
            loaded: self.loaded.as_ref(),
            texts: &self.texts,
            seam: &mut self.picker_seam,
            guid: &guid,
            scope: AssetPoolScope::Default,
        }
        .command(var, code, &self.trigger);
        let changed = new.is_some();
        if let Some(new) = new {
            self.trigger = new;
        }
        changed
    }

    pub(super) fn handle_command(&mut self, var: &'static str, code: u16) {
        if self.trigger_command(var, code) {
            return;
        }
        match code {
            0 => self.handle_click(var),
            // EN_CHANGE
            0x0300 => self.trade_field_changed(var),
            _ => {}
        }
    }

    fn handle_click(&mut self, var: &str) {
        if let Some(index) = var.strip_prefix("$TRADEROUTEPROPERTIESRESET") {
            self.reset_trade_field(&format!("$TRADEROUTEPROPERTIES{index}"));
            return;
        }
        if let Some(slot) = var.strip_prefix("$BTINGREDIENT") {
            self.pick_ingredient(slot);
            return;
        }
        if let Some(slot) = var.strip_prefix("$BTEXP") {
            self.pick_expedition(slot);
            return;
        }
        let form = &self.form;
        match var {
            "$DEFCANCEL" => {
                self.save_quick_state();
                self.quit = true;
            }
            "$DEFEXPORT" => self.export(),
            "$BTMINIMIZE" => form.minimize(),
            "$BTGETFRESHGUID" => {
                let name = form.text("$INAME");
                let name = ask_value(
                    &mut self.picker_seam,
                    self.form.hwnd,
                    self.lang,
                    &self.resources,
                    "New object:",
                    &name,
                    false,
                );
                if let Some(name) = name.filter(|name| !name.is_empty()) {
                    self.new_object(&name);
                }
            }
            "$BTSWITCHLANG" => self.switch_language(),
            "$BTRELOAD" => self.reload(),
            "$BTHELP" => self.open_help("#shipeditor"),
            "$BTHELPTRIGGER" => self.open_help("#trigger"),
            "$BTDONATE" => self.open_about_dialog(),
            "$BTTRANS" => {
                if self.tools().open_translator_dialog() {
                    self.request_editor(EditorKind::Vehicle);
                }
            }
            "$BTFINDER" => {
                if let Err(error) = open_external_xml_editor(form.hwnd, &self.resources) {
                    message_box(self.form.hwnd, &error, APP_TITLE, 0x40);
                }
            }
            "$BTFINDERCUR" => self.toggle_history(),
            "$DEFTOOLS" => {
                if let Some(command) = form.show_menu_at("$DEFTOOLS", false) {
                    self.handle_menu_command(command);
                }
            }
            "$DEFPRODUCT" => self.request_editor(EditorKind::Product),
            "$DEFFARM" => self.request_editor(EditorKind::Farm),
            "$DEFFACTORY" => self.request_editor(EditorKind::Factory),
            "$DEFITEM" => self.request_editor(EditorKind::Item),
            "$DEFPUBLIC" => self.request_editor(EditorKind::Public),
            "$DEFDOCKLANDS" => self.request_editor(EditorKind::Docklands),
            "$DEFRESEARCH" => self.request_editor(EditorKind::Research),
            "$DEFXMLSEARCH" => self.open_xml_search_dialog(),
            "$DEFIMPORT" => self.import_object(),
            "$BTSHOWMYITEMS" => self.show_items(),

            // Ship
            "$BTICON" => self.open_icon_chooser_dialog(),
            "$CSPECIALMOVEMENTTYPE" => {
                // 73718: "---" and "Air", or "OnWaterSlope" and "Water"
                let choice = usize::from(!form.is_checked(var));
                form.combo_select("$CMESHPLACEMENT", choice);
                form.combo_select("$CPATHPLANNERLAYER", choice);
            }
            form::CAN_BE_ATTACKED => {
                // 73700; an empty button counts as 0
                let attacked = autoit_int(&form.text(var)) == 0;
                form.set_text(var, if attacked { "1" } else { "0" });
                form::show_can_be_attacked(form);
            }
            "$BTMODEL" => {
                if let Some(guid) = self.quick_load(&QuickRequest::models()).pop() {
                    form::show_model(&self.form, &self.texts, &guid);
                }
            }
            "$BTMODELDEF" => {
                // 73727: the model of the loaded object
                if let Some(ship) = &self.ship {
                    form::show_model(form, &self.texts, &ship.source_guid);
                }
            }
            "$BTMODELVIEW" => self.toggle_model_viewer("$IMODELGUID"),
            "$BTFIXEDCARGO" => self.pick_fixed_cargo(),
            "$BTSHIPYARDTYPE" => self.pick_shipyard(),

            // Skins
            "$BTADDSKIN" => self.pick_skins(),
            "$BTCLONESKIN" => self.clone_skin_dialog(),
            "$BTDELSKIN" => form.listview_delete_selected("$LSKINS"),
            "$BTCLEARSKIN" => form.listview_clear("$LSKINS"),

            // Settings of the game
            "$AUTOSHIPCARGO" => self.switch_auto_cargo(),
            "$BTHARBOURRANGERESET" => self.reset_trade_field("$IHARBOURRANGE"),
            "$BTRESTORECOST" => self.reset_trade_field("$TRADERREROLLCOSTBASE"),
            "$BTRESTOREINCREASE" => self.reset_trade_field("$TRADERREROLLCOSTINCREASE"),
            "$BTRESTORETRADE" => self.reset_trade(),
            "$BTLOADTRADE" => self.load_trade(true),
            "$BTSAVETRADE" => self.save_trade_dialog(),
            "$BTSESSIONEDITOR" => crate::editors::worldmap_app::open(form.hwnd, &self.opts),
            "$BTSTARTOPTIONS" => self.tools().open_global_settings_dialog(),
            _ => {}
        }
    }

    pub(super) fn handle_menu_command(&mut self, id: u32) {
        let Some(var) = self.form.menu_var_by_id(id) else {
            return;
        };
        match var {
            // Menu of `$BTSAVETRADE` (73755)
            "$IDADDLOADED" => self.edit_yard(true),
            "$IDDEL" => self.edit_yard(false),
            "$M_HIST_DEL" => self.clear_history(),
            "$M_HIST_SHOW" => self.choose_from_history(),
            "$M_DEFCOMPOSE" | "$M_DEFMODMAN" => {
                let mods = self.tools().open_mod_tools_dialog(var == "$M_DEFMODMAN");
                save_tools::pick_up_mods(
                    &self.resources,
                    self.lang,
                    &mods,
                    self.loaded.as_mut(),
                    &self.texts,
                );
            }
            "$M_DEFFERTILITY" => self.tools().open_fertility_dialog(),
            "$M_DEFGLOBAL" => self.tools().open_global_settings_dialog(),
            "$M_DEFWORLDMAPPER" => crate::editors::worldmap_app::open(self.form.hwnd, &self.opts),
            "$M_DEFGUIDMGR" => self.tools().open_guid_manager_dialog(),
            "$M_DEFEMERGENCY" => self.tools().open_emergency_dialog(),
            "$M_IGNOREMODS" => drop(self.tools().open_ignore_mods()),
            "$M_DEFSPLITTER" => self.tools().open_splitter_dialog(),
            "$M_DEFICONLIB" => self.tools().open_icon_library_dialog(),
            "$M_DEFSETTINGS" => self.open_about_dialog(),
            _ => {}
        }
    }

    /// Add this ship to the shipyard list or remove it.
    pub(super) fn edit_yard(&mut self, add: bool) {
        let guid = self.guid();
        if let Some(yard) = self.yard.as_mut() {
            yard.ships.retain(|ship| *ship != guid);
            if add {
                yard.ships.push(guid);
            }
        }
    }
}
