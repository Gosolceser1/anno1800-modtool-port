//! What the controls, keys and menus do.

use super::*;

impl ItemApp {
    pub(super) fn dispatch(&mut self, event: UiEvent) {
        if self.history_event(&event) {
            return;
        }
        if let Some(preview) = self.preview.as_mut()
            && (event.window() == preview.form.hwnd as isize
                || matches!(event, UiEvent::Key { vk: 0x1B, .. }))
        {
            if preview.handle_event(event) {
                self.preview = None;
            }
            return;
        }
        // A key press may name the control that has the focus.
        if let UiEvent::Key { vk, ctrl, .. } = event {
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
            UiEvent::Notify { id, code, .. } => {
                if self.form.kind_by_control_id(id) == Some(Kind::Tab) {
                    let before = self.residents_shown();
                    self.form.sync_tab_from_control(id);
                    if self.residents_shown() && !before {
                        self.refresh_residents();
                    }
                } else if code as i32 == NM_DBLCLK
                    && let Some(list) = self.form.var_by_control_id(id)
                {
                    self.double_click(list);
                }
            }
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
        if vk == 0x0D {
            // 72872: Enter calculates, but it is also a line of the description.
            let focus = self.form.var_by_hwnd(unsafe { GetFocus() });
            if self.item.is_some() && focus.is_some_and(|var| var != "$IDESC") {
                self.calculate();
            }
            return;
        }
        if !crate::editors::editor_tools::shortcut_allowed(&self.resources, vk, ctrl) {
            return;
        }
        match vk {
            0x70 /* F1 */ => self.request_editor(EditorKind::Product),
            0x71 => self.request_editor(EditorKind::Farm),
            0x72 => self.request_editor(EditorKind::Factory),
            0x74 => self.request_editor(EditorKind::Vehicle),
            0x75 /* F6 */ => self.request_editor(EditorKind::Public),
            0x76 /* F7 */ => {
                let guid = self.form.text("$IGUID");
                crate::windows::model_viewer::toggle(self.lang, &self.resources, &self.texts, &guid, 4);
            }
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
            Some(owner @ ("$BTFINDERCUR" | "$DEFTOOLS")) => {
                if let Some(command) = self.form.show_menu_at(owner, true) {
                    self.handle_menu_command(command);
                }
            }
            var => {
                right_click(
                    &self.form,
                    &self.icons(),
                    crate::editors::mouse::ITEM,
                    target,
                );
                self.trigger = crate::editors::trigger_panel::read(&self.form);
                if var == Some("$ISUPPLYAMOUNT") {
                    self.calculate();
                }
            }
        }
    }

    pub(super) fn trigger_command(&mut self, var: &str, code: u16) -> bool {
        let guid = self.guid();
        let new = crate::editors::trigger_panel::TriggerPanel {
            form: &self.form,
            lang: self.lang,
            resources: &self.resources,
            loaded: self.loaded.as_ref(),
            texts: &self.texts,
            seam: &mut self.picker_seam,
            guid: &guid,
            scope: AssetPoolScope::Items,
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
        match (code, var) {
            (0, _) => self.handle_click(var),
            (1, "$CBRARITY") => self.draw_icon(),
            (1, "$IACTIONTARGET") => form::show_action_target(&self.form),
            // EN_CHANGE (72834)
            (0x0300, "$ISERVICEDISTANCE") => {
                let distance = self.form.text(var);
                self.form
                    .set_enabled_var("$IPOWERDISTANCE", !distance.is_empty());
                if !distance.is_empty() && LINKED_RANGE.get() {
                    self.form.set_text("$IPOWERDISTANCE", &distance);
                }
            }
            // EN_SETFOCUS, EN_KILLFOCUS: a changed supply calculates (72961).
            (0x0100, "$ISUPPLYAMOUNT") => self.supply_before = self.form.text(var),
            (0x0200, "$ISUPPLYAMOUNT") if self.form.text(var) != self.supply_before => {
                self.calculate();
            }
            _ => {}
        }
    }

    pub(super) fn handle_click(&mut self, var: &str) {
        if let Some(kind) = RESIDENT_LABELS.iter().position(|label| *label == var) {
            self.show_needs(kind);
            return;
        }
        if let Some((button, hidden)) = OBJECT_BUTTONS.into_iter().find(|entry| entry.0 == var) {
            self.pick_object(button, hidden);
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
                if let Some(name) = self.ask("New object:", &name, false) {
                    self.new_object(&name);
                }
            }
            "$BTSWITCHLANG" => self.switch_language(),
            "$BTRELOAD" => self.reload(),
            "$BTHELP" => self.open_help("#itemeditor"),
            "$BTHELPTRIGGER" => self.open_help("#trigger"),
            "$BTHELPTARGETLIST" => self.open_help("#targetlist"),
            "$BTHELPORIGINLIST" => self.open_help("#originlist"),
            "$BTHELPINPUT" => self.open_help("#changeinput"),
            "$BTHELPGUILDHOUSEACTIONS" => self.open_help("#addGoods"),
            "$BTHELPPASSIVELIST" => self.open_help("#harbouractivity"),
            "$BTHELPBOOST" => self.open_help("#booster"),
            "$BTDONATE" => self.open_about_dialog(),
            "$BTTRANS" => {
                if self.tools().open_translator_dialog() {
                    self.reopen();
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
            "$DEFVEHICLE" => self.request_editor(EditorKind::Vehicle),
            "$DEFPUBLIC" => self.request_editor(EditorKind::Public),
            "$DEFDOCKLANDS" => self.request_editor(EditorKind::Docklands),
            "$DEFRESEARCH" => self.request_editor(EditorKind::Research),
            "$DEFXMLSEARCH" => self.open_xml_search_dialog(),
            "$DEFIMPORT" => self.import_object(),
            "$BTICON" => self.open_icon_chooser_dialog(),
            "$CNATETRELAWNEY" | "$CNATEARCTIC" => form::show_nate_controls(form),
            "$ILINK" => {
                LINKED_RANGE.set(!LINKED_RANGE.get());
                self.show_link();
            }
            "$BTZEROALL" => {
                if self.yes_no("OK to reset all properties?", 1) == YesNoResult::Yes {
                    form::clear(&self.form, &self.resources);
                    self.preview = None;
                }
            }

            // Targets
            "$BTNEWLIST" => {
                self.new_effect_list();
                self.refresh_residents();
            }
            "$BTPEEK" => self.peek_target_list(),
            "$BTADDTARGETGROUP" => {
                let request = QuickRequest {
                    show_unsupported: true,
                    ..QuickRequest::new(
                        "_lEffects;_lEffectsMODs;_lResidents;_tShipYards;_tFarmsAll;_tFarmsMODs;\
                         _tPublicAll;_tPublicMODs;_tFactoriesAll;_tFactoriesMODs",
                        -1,
                    )
                    .multi()
                };
                let picked = self.quick_load(&request);
                if !picked.is_empty() {
                    self.add_objects("$LTARGETLIST", &picked);
                    self.refresh_residents();
                }
            }
            "$BTREMOVETARGET" => {
                form.listview_delete_selected("$LTARGETLIST");
                self.refresh_residents();
            }
            "$BTCLEARTARGET" => {
                form.listview_clear("$LTARGETLIST");
                self.refresh_residents();
            }
            "$BTDEFAULTEFFECTTARGETSGH" => self.default_targets("_lEffectsGuildhouse"),
            "$BTDEFAULTEFFECTTARGETSTH" => self.default_targets("_lEffectsTownhall"),
            "$BTDEFAULTEFFECTTARGETSVH" => self.default_targets("_lEffectsVehicle"),
            "$BTDEFAULTEFFECTTARGETSAG" => self.default_targets("_lEffectsFarms"),
            "$BTDEFAULTEFFECTTARGETSPB" => self.default_targets("_lEffectsPublic"),
            "$BTDEFAULTEFFECTTARGETSHV" => self.default_targets("_lEffectsHeavy"),

            // Origins
            "$BTTRADER" => self.fill_list("$LORIGINSLIST", &TRADERS, "", true),
            "$BTKETEMA" => self.trader(" Ketema "),
            "$BTOLDNATE" => self.trader("old nate "),
            "$BTELI" => self.trader("eli "),
            "$BTBLAKE" => self.trader("blake "),
            "$BTKAHINA" => self.trader("kahina"),
            "$BTADDORIGINGROUP" => {
                let filter = format!("_sResearch;{};RewardItemPool;RewardPool", TRADERS.join(";"));
                let request = QuickRequest {
                    ..QuickRequest::new(&filter, -1).multi()
                };
                let picked = self.quick_load(&request);
                self.add_objects("$LORIGINSLIST", &picked);
            }
            "$BTRESEARCHORIGINLIST" => self.add_research_origin(),
            "$BTREMOVEORIGIN" => form.listview_delete_selected("$LORIGINSLIST"),
            "$BTCLEARORIGIN" => form.listview_clear("$LORIGINSLIST"),

            // Production
            "$BTREPLACEADD" => {
                if let Some(cells) = self.ask_replacement("", "") {
                    self.form.listview_add_row("$LREPLACE", &cells);
                }
            }
            "$BTREPLACEDEL" => form.listview_delete_selected("$LREPLACE"),
            "$BTREPLACECLEAR" => form.listview_clear("$LREPLACE"),
            "$BTREMOVEMODE" => self.switch_remove_mode(),
            "$BTREMOVECLEAR" => {
                form.set_text("$LREMOVE", "");
                form.set_text("$LREMOVEGUID", "");
            }
            "$BTADDITIONAL" => self.add_products(),
            "$BTREMOVEACTIONLIST" => form.listview_delete_selected("$LGUILDHOUSEACTIONS"),
            "$BTCLEARACTIONLIST" => form.listview_clear("$LGUILDHOUSEACTIONS"),
            "$BTCRAFTING" => {
                if autoit_int(&form.text("$ICRAFTAMOUNT")) == 0 {
                    form.set_text("$ICRAFTAMOUNT", "15");
                }
                let amount = form.text("$ICRAFTAMOUNT");
                if let Some((object, amount)) = self.ask_percent("", &amount, false)
                    && !amount.is_empty()
                {
                    let name = self.text_for(&object);
                    self.add_row("$LCRAFTITEMS", &[&name, &amount, &object]);
                }
            }
            "$BTCRAFTREMOVE" => form.listview_delete_selected("$LCRAFTITEMS"),
            "$BTCRAFTCLEAR" => form.listview_clear("$LCRAFTITEMS"),
            "$BTADDPASSIVELIST" => {
                let picked = self.quick_load(&QuickRequest::new(PRODUCTS, 1).multi());
                self.add_objects("$LPASSIVELIST", &picked);
            }
            "$BTDELETEPASSIVELIST" => form.listview_delete_selected("$LPASSIVELIST"),
            "$BTCLEARPASSIVELIST" => form.listview_clear("$LPASSIVELIST"),

            // Residents
            "$BTBOOSTER" => self.choose_boosters(),
            "$BTCALC" => self.calculate(),
            "$BTADDRESBONUS" => {
                let request =
                    QuickRequest::new("_pProductsBasics;_pProductsLuxury;_pProductsMODs", 0);
                for good in self.quick_load(&request.multi()) {
                    self.add_bonus_good(&good);
                }
                self.refresh_residents();
            }
            "$BTDELETERESBONUS" => {
                form.listview_delete_selected("$LRESIDENTBONUS");
                self.refresh_residents();
            }
            "$BTCLEARRESBONUS" => {
                form.listview_clear("$LRESIDENTBONUS");
                self.refresh_residents();
            }
            "$BTNEEDPROVIDEADD" => {
                let percent = format!("{} %", form.text("$INEEDAMOUNT").trim());
                for good in self.quick_load(&QuickRequest::new(PRODUCTS, 3).multi()) {
                    let name = self.text_for(&good);
                    self.add_row("$LNEEDBONUS", &[&name, &percent, &good]);
                }
            }
            "$BTNEEDPROVIDEDEL" => form.listview_delete_selected("$LNEEDBONUS"),
            "$BTNEEDPROVIDECLEAR" => form.listview_clear("$LNEEDBONUS"),

            // Action
            "$BTACTIONBUFF" => {
                if let Some(buff) = self.pick_one("#_tBuff", 3) {
                    self.form.set_text("$IACTIONBUFF", &buff);
                    self.form.set_text("$BTACTIONBUFF", &self.text_for(&buff));
                    self.form.update_tip("$BTACTIONBUFF", &buff);
                    self.open_preview();
                }
            }
            "$BTACTIONBUFFPEEK" => self.open_preview(),
            _ => {}
        }
    }

    pub(super) fn show_link(&self) {
        let picture = if LINKED_RANGE.get() {
            "bt_link_6x30.bmp"
        } else {
            "bt_link_6x30_d.bmp"
        };
        self.form.set_image("$ILINK", &self.resources, picture);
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
}
