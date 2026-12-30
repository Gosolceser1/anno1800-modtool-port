//! What happens when a control, key or menu entry is used (71512-71760).

use super::*;

impl ProductApp {
    pub(super) fn dispatch(&mut self, event: UiEvent) {
        if let Some(panel) = self.demand_preview.as_mut() {
            if panel.is_panel_event(&event) {
                let done = panel.handle_event(event);
                if done || panel.done() {
                    self.demand_preview = None;
                }
                return;
            }
        }
        self.dispatch_main(event);
    }

    pub(super) fn dispatch_main(&mut self, event: UiEvent) {
        if self.history_event(&event) {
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
            UiEvent::Wheel { steps, x, y, .. } => self.wheel(steps, x, y),
            UiEvent::Close { .. } => {
                self.save_quick_state();
                self.quit = true;
            }
            UiEvent::Destroyed { .. } => self.quit = true,
            UiEvent::MenuCommand { id, .. } => self.handle_menu_command(id),
            UiEvent::ContextMenu { target, .. } => self.right_click(target),
            UiEvent::AltClick { target, .. } => {
                let guid = match self.warehouse_slot(target) {
                    Some(guid) => Some(guid),
                    None => alt_click(&self.form, self.loaded.as_ref(), target),
                };
                if let Some(guid) = guid {
                    self.load_search_result_guid(&guid);
                }
            }
            UiEvent::Command { id, code, .. } => self.handle_command(id, code),
            UiEvent::Notify { id, code, .. } => self.handle_notify(id, code),
            UiEvent::Key { .. } => {}
        }
    }

    /// Mouse wheel over the grid scrolls by one row (71519-71541).
    pub(super) fn wheel(&mut self, steps: i32, x: i32, y: i32) {
        // 71543: over the consumption rate
        if (548..612).contains(&x) && (450..474).contains(&y) {
            let shift = shift_pressed();
            let amount = self
                .demand
                .as_mut()
                .and_then(|demand| demand.apply_wheel(steps, shift));
            if let Some(amount) = amount {
                self.form.set_text("$PRODPOPVALUES[1]", &amount);
                self.save_demand_values();
            }
            return;
        }
        if !(1137..1400).contains(&x) || !(125..360).contains(&y) {
            return;
        }
        let count = self.warehouse.products.len() as i32;
        let offset = if steps > 0 {
            if self.warehouse_offset <= 0 {
                return;
            }
            (self.warehouse_offset - 5).max(0)
        } else {
            if self.warehouse_offset + 5 >= count {
                return;
            }
            self.warehouse_offset + 5
        };
        self.update_warehouse(offset);
    }

    /// `GUIHANDLERCLICK` (52394), and the menu of the history button.
    pub(super) fn right_click(&mut self, target: isize) {
        if self.form.var_by_hwnd(target as HWND) == Some("$BTFINDERCUR") {
            if let Some(command) = self.form.show_menu_at("$BTFINDERCUR", true) {
                self.handle_menu_command(command);
            }
        } else if !right_click(&self.form, &self.icons(), crate::mouse::PRODUCT, target).is_empty()
        {
            self.read_form();
        }
    }

    pub(super) fn handle_notify(&mut self, id: u32, code: u32) {
        const NM_CLICK: i32 = -2;
        const NM_DBLCLK: i32 = -3;
        match self.form.var_by_control_id(id) {
            // 71639: a click or a new selection
            Some("$LPRODUCTLISTS") if matches!(code as i32, -2 | -101) => {
                self.select_warehouse_row();
            }
            // 45096: only a click shows the values
            Some("$PRODPOP_LRESIDENTSLIST") => match code as i32 {
                NM_CLICK => self.select_demand_row_from_list(),
                NM_DBLCLK => self.ask_residents_max(),
                _ => {}
            },
            _ => {}
        }
    }

    pub(super) fn handle_key(&mut self, vk: u32, ctrl: bool) {
        // CHECKKEYBOARD 52123-52187.
        if !crate::settings_ui::shortcut_allowed(&self.resources, vk, ctrl) {
            return;
        }
        match vk {
            0x70 /* F1 */ => { /* Product editor: already active */ }
            0x71 /* F2 */ => self.request_editor(EditorKind::Farm),
            0x72 /* F3 */ => self.request_editor(EditorKind::Factory),
            0x73 /* F4 */ => self.request_editor(EditorKind::Item),
            0x74 /* F5 */ => self.request_editor(EditorKind::Vehicle),
            0x75 /* F6 */ => self.request_editor(EditorKind::Public),
            0x76 /* F7 */ => crate::model_viewer::toggle(
                self.lang,
                &self.resources,
                &self.texts,
                &self.form.text("$IGUID"),
                1,
            ),
            0x77 /* F8 */ => self.open_xml_search_dialog(),
            0x78 /* F9 */ => self.import_object(),
            0x79 /* F10 */ => self.export_product(),
            0x4F /* O */ if ctrl => self.import_object(),
            0x53 /* S */ if ctrl => self.export_product(),
            _ => {}
        }
    }

    pub(super) fn handle_command(&mut self, id: u32, code: u16) {
        let Some(var) = self.form.var_by_control_id(id) else {
            return;
        };
        if self.trigger_command(var, code) {
            return;
        }
        match var {
            "$INAME" | "$IDESC" | "$IPRICE" | "$IEXPBASEMORALE" | "$IEXP1" | "$IEXP2"
            | "$IEXP3" | "$IEXP4" | "$IEXP5" | "$IEXP6" => {
                if code == 0x0300 {
                    self.commit_var(var);
                }
                return;
            }
            "$PRODPOPVALUES[1]" | "$PRODPOPVALUES[2]" | "$PRODPOPVALUES[3]"
            | "$PRODPOPVALUES[4]" | "$PRODPOPVALUES[5]" | "$PRODPOPVALUES[6]"
            | "$PRODPOPVALUES[7]" | "$PRODPOPVALUES[8]" | "$PRODPOPVALUES[9]" => {
                if code == 0x0300 {
                    self.commit_demand_value(var);
                }
                return;
            }
            "$CBCATEGORYPRODUCT" | "$CBCIVLEVEL" => {
                if code == 1 {
                    self.commit_var(var);
                }
                return;
            }
            "$CMODERATE" | "$CCOLONY01" | "$CARCTIC" | "$CAFRICA" | "$CMODERATEPROD"
            | "$CCOLONY01PROD" | "$CARCTICPROD" | "$CAFRICAPROD" | "$CLOGRAIL" | "$CLOGSTREET"
            | "$CLOGSTRATEGIC" | "$CISABSTRACT" => {
                if code == 0 {
                    self.commit_var(var);
                    if var == "$CISABSTRACT" {
                        self.demand_set_current();
                        self.render_demand_values();
                    }
                }
                return;
            }
            _ => {}
        }
        if code != 0 {
            return;
        }
        match var {
            "$DEFCANCEL" => {
                self.save_quick_state();
                self.quit = true;
            }
            "$BTMINIMIZE" => self.form.minimize(),
            "$BTGETFRESHGUID" => self.new_object(),
            "$BTSWITCHLANG" => self.switch_language(),
            "$BTRELOAD" => self.reload_current(),
            "$BTHELP" => self.open_help("#producteditor"),
            "$BTHELPTRIGGER" => self.open_help("#trigger"),
            "$PRODPOP_BTHELP" => self.open_help("#demands"),
            "$BTDONATE" => self.open_about_dialog(),
            "$BTTRANS" => {
                if self.tools().open_translator_dialog() {
                    self.reopen();
                }
            }
            "$BTFINDER" => {
                if let Err(error) = open_external_xml_editor(self.form.hwnd, &self.resources) {
                    message_box(self.form.hwnd, &error, APP_TITLE, 0x40);
                }
            }
            "$BTFINDERCUR" => self.toggle_history(),
            "$DEFTOOLS" => {
                if let Some(command) = self.form.show_menu_at("$DEFTOOLS", false) {
                    self.handle_menu_command(command);
                }
            }
            "$DEFPRODUCT" => { /* current editor */ }
            "$DEFFARM" => self.request_editor(EditorKind::Farm),
            "$DEFFACTORY" => self.request_editor(EditorKind::Factory),
            "$DEFITEM" => self.request_editor(EditorKind::Item),
            "$DEFVEHICLE" => self.request_editor(EditorKind::Vehicle),
            "$DEFPUBLIC" => self.request_editor(EditorKind::Public),
            "$DEFDOCKLANDS" => self.request_editor(EditorKind::Docklands),
            "$DEFRESEARCH" => self.request_editor(EditorKind::Research),
            "$DEFXMLSEARCH" => self.open_xml_search_dialog(),
            "$DEFIMPORT" => self.import_object(),
            "$DEFEXPORT" => self.export_product(),
            "$BTICON" => self.open_icon_chooser_dialog(),
            "$BTOBJID" => self.pick_object_id_cache(),
            "$ISTORAGELEVEL" => self.choose_storage_level(),
            "$BTFINDPRODUCER" => self.find_product_relations(true),
            "$BTFINDCONSUMER" => self.find_product_relations(false),
            "$DEFPOPULATION" => self.open_demand_preview(),
            "$PRODPOP_BTADDCONSUMER" => self.add_demand_consumers(),
            "$PRODPOP_BTDELCONSUMER" => self.delete_demand_consumer(),
            "$PRODPOP_BTRESETCONSUMER" => self.reset_demand_consumer(),
            "$PRODPOP_BTRATEDOWN2"
            | "$PRODPOP_BTRATEDOWN1"
            | "$PRODPOP_BTRATEUP1"
            | "$PRODPOP_BTRATEUP2" => self.change_demand_amount(var),
            "$BTEXP1" => self.pick_expedition(1),
            "$BTEXP2" => self.pick_expedition(2),
            "$BTEXP3" => self.pick_expedition(3),
            "$BTEXP4" => self.pick_expedition(4),
            "$BTEXP5" => self.pick_expedition(5),
            "$BTEXP6" => self.pick_expedition(6),
            "$BTCONSUMER" => self.warehouse_show_list("_lListConsumer"),
            "$BTCONSTRUCTION" => self.warehouse_show_list("_lListConstruction"),
            "$BTRAW" => self.warehouse_show_list("_lListRaw"),
            "$BTINTERMEDIATE" => self.warehouse_show_list("_lListProcess"),
            "$BTAGRI" => self.warehouse_show_list("_lListAgricultural"),
            "$BTPRODUCTSOLDWORLD" => self.warehouse_show_list("_lListModerate"),
            "$BTPRODUCTSNEWWORLD" => self.warehouse_show_list("_lListColony01"),
            "$BTPRODUCTSARCTIC" => self.warehouse_show_list("_lListArctic"),
            "$BTPRODUCTSENBESA" => self.warehouse_show_list("_lListAfrica"),
            "$BTADDPRODUCTLIST" => self.add_product_list(),
            "$BTIMPORTPRODUCTLIST" => self.import_product_lists(),
            "$BTREMOVEPRODUCTLIST" => self.warehouse_delete_selected(),
            "$BTCLEARPRODUCTLIST" => self.warehouse_clear(),
            other if other.starts_with("$MENUARR[") => {
                if let Some(slot) = other
                    .strip_prefix("$MENUARR[")
                    .and_then(|rest| rest.strip_suffix(']'))
                    .and_then(|slot| slot.parse().ok())
                {
                    self.click_warehouse_slot(slot);
                }
            }
            _ => {}
        }
    }

    /// The trigger panel; `false` when `var` is not part of it.
    pub(super) fn trigger_command(&mut self, var: &str, code: u16) -> bool {
        let guid = self.form.text("$IGUID");
        let state = self
            .model
            .as_ref()
            .map(|model| model.trigger.clone())
            .unwrap_or_else(|| self.empty_trigger());
        let new = crate::trigger_panel::TriggerPanel {
            form: &self.form,
            lang: self.lang,
            resources: &self.resources,
            loaded: self.loaded.as_ref(),
            texts: &self.texts,
            seam: &mut self.picker_seam,
            guid: &guid,
            scope: crate::trigger_output::AssetPoolScope::Default,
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

    pub(super) fn handle_menu_command(&mut self, id: u32) {
        let Some(var) = self.form.menu_var_by_id(id) else {
            return;
        };
        match var {
            "$M_HIST_DEL" => self.clear_history(),
            "$M_HIST_SHOW" => self.choose_from_history(),
            "$M_DEFCOMPOSE" | "$M_DEFMODMAN" => {
                let mods = self.tools().open_mod_tools_dialog(var == "$M_DEFMODMAN");
                crate::save_tools::pick_up_mods(
                    &self.resources,
                    self.lang,
                    &mods,
                    self.loaded.as_mut(),
                    &mut self.texts,
                );
            }
            "$M_DEFFERTILITY" => self.tools().open_fertility_dialog(),
            "$M_DEFGLOBAL" => self.tools().open_global_settings_dialog(),
            "$M_DEFWORLDMAPPER" => crate::worldmap_app::open(self.form.hwnd, &self.opts),
            "$M_DEFGUIDMGR" => self.tools().open_guid_manager_dialog(),
            "$M_DEFEMERGENCY" => self.tools().open_emergency_dialog(),
            "$M_IGNOREMODS" => drop(self.tools().open_ignore_mods()),
            "$M_DEFSPLITTER" => self.tools().open_splitter_dialog(),
            "$M_DEFICONLIB" => self.tools().open_icon_library_dialog(),
            "$M_DEFSETTINGS" => self.open_about_dialog(),
            _ => {}
        }
    }

    /// `$BTGETFRESHGUID` (71746-71751): go on with a copy under a new GUID.
    pub(super) fn new_object(&mut self) {
        let name = self.form.text("$INAME");
        let Some(name) = self.ask("New object:", &name, false) else {
            return;
        };
        let (Some(loaded), Some(model)) = (self.loaded.as_ref(), self.model.as_mut()) else {
            return;
        };
        let guid = free_guid_with(loaded, self.allocator.as_ref());
        let source = std::mem::replace(&mut model.guid, guid.clone());
        self.form.set_text("$INAME", &name);
        model.name = name;
        crate::load_helpers::show_guid(&self.form, &guid);
        // The original keeps the listed consumers, but exports them without
        // their values.
        if let Some(demand) = self.demand.as_ref()
            && let Err(error) = demand.copy_product(&source, &guid)
        {
            message_box(self.form.hwnd, &error, APP_TITLE, 0x30);
        }
        self.refresh_demand_panel();
    }

    /// `SETEXPEDITION` (49320) for the button `$BTEXP<number>`.
    pub(super) fn pick_expedition(&mut self, number: usize) {
        let picked = self.quick_load(&QuickRequest::new("#_lExpedition", 0));
        let (Some(guid), Some(model)) = (picked.first(), self.model.as_mut()) else {
            return;
        };
        let slot = &mut model.expedition[number - 1];
        slot.label = self.texts.text_for_id(guid);
        let name = expedition_attribute_for_guid(self.resources.editor_files.as_deref(), guid);
        let perk = name
            .as_ref()
            .is_some_and(|name| name.to_ascii_lowercase().contains("perk"));
        slot.amount = if perk { "1" } else { "15" }.to_owned();
        if let Some(name) = name {
            slot.attribute = name;
        }
        let slot = slot.clone();
        self.form.set_text(&format!("$BTEXP{number}"), &slot.label);
        self.form
            .set_text(&format!("$IEXPGUID{number}"), &slot.attribute);
        self.form.set_text(&format!("$IEXP{number}"), &slot.amount);
    }

    /// Tools menu `$M_DEFSETTINGS`: native `CREATEABOUTGUI` (F44, 65472–65743).
    pub(super) fn open_about_dialog(&mut self) {
        let app_dir = crate::settings_ui::settings_app_root(&self.resources);
        let options = crate::settings_ui::AboutOptions::new(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &app_dir,
        );
        match crate::settings_ui::open_about(options) {
            Ok(outcome) => {
                let hwnd = self.form.hwnd;
                if apply_about_outcome(&self.resources, &outcome, |notice| {
                    message_box(hwnd, notice, APP_TITLE, 0x30);
                }) {
                    self.quit = true;
                    self.next_editor = None;
                }
            }
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Could not open the configuration: {error}"),
                    APP_TITLE,
                    0x30,
                );
            }
        }
    }

    /// Tools menu `$DEFXMLSEARCH` / F8: native `FILTERXML` (F54, 70818–71286).
    /// Preset files are writable copies under `<settings-app-root>/filterxml/`
    /// seeded from the shipped `res/filter_all.txt` / `filter_all.Backup`.
    pub(super) fn open_xml_search_dialog(&mut self) {
        let dir = self.tools().tool_sandbox_root().join("filterxml");
        let presets = dir.join("filter_all.txt");
        let backup = dir.join("filter_all.Backup");
        let result = {
            let options = crate::search_ui::FilterXmlOptions::new(
                &presets,
                &backup,
                self.loaded.as_ref(),
                &self.texts,
            );
            crate::search_ui::filter_xml(self.form.hwnd, self.lang, &self.resources, &options)
        };
        match result {
            crate::search_ui::FilterXmlResult::OpenAsset(guid) => {
                self.load_search_result_guid(&guid);
            }
            crate::search_ui::FilterXmlResult::ImportObject => {
                self.import_object();
            }
            crate::search_ui::FilterXmlResult::Cancelled => {}
        }
    }

    /// `$BTOBJID` (PRODUCT_EDITOR 71689–71693): `QUICKCHOICE("ID",
    /// GT("Choose"), $ARRPRODUCTIDS, …)` over `res/cache/product_ids.cache`.
    pub(super) fn pick_object_id_cache(&mut self) {
        let title1 = translate(self.lang, "Choose");
        let Some(value) = pick_id_cache(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            "ID",
            &title1,
            "product_ids.cache",
            400,
            300,
        ) else {
            return;
        };
        self.form.set_text("$BTOBJID", &value);
        if let Some(model) = self.model.as_mut() {
            model.object_id = value;
        }
    }

    /// 71694-71697
    fn choose_storage_level(&mut self) {
        let choices = ["Building", "Area"].map(str::to_owned);
        let params = QuickChoiceParams {
            parent: self.form.hwnd,
            lang: self.lang,
            title0: "Set",
            title1: "Storage",
            choices: &choices,
            numsel: 1,
            checkboxes: 0,
            width: 400,
            height: 300,
            sort: true,
            single: 0,
            show_regions: false,
            region_of: None,
            texts: &self.texts,
        };
        let level = match QuickChoice::open(params, &self.resources) {
            Ok(choice) => choice.run(self.form.hwnd).unwrap_or_default(),
            Err(error) => {
                eprintln!("warning: QUICKCHOICE: {error}");
                return;
            }
        };
        if !level.is_empty() {
            self.form.set_text("$ISTORAGELEVEL", &level);
            if let Some(model) = self.model.as_mut() {
                model.storage_level = level;
            }
        }
    }

    /// `$BTFINDPRODUCER` / `$BTFINDCONSUMER` (71667-71670).
    pub(super) fn find_product_relations(&mut self, producer: bool) {
        let (Some(model), Some(loaded)) = (self.model.as_ref(), self.loaded.as_ref()) else {
            return;
        };
        let relation = if producer {
            Relation::Producers {
                abstract_good: model.abstract_good,
            }
        } else {
            Relation::Consumers
        };
        if let Some(chosen) = crate::related::choose(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            loaded,
            &self.texts,
            &model.guid,
            relation,
        ) {
            self.load_search_result_guid(&chosen);
        }
    }

    /// Current `$CURRENTICON`: the last icon chosen in this session, else the
    /// loaded object's `<Standard><IconFilename>` under the shipped
    /// `modgraphics` folder (`@ScriptDir & "\modgraphics\" & IconFilename`).
    pub(super) fn current_icon_path(&self) -> Option<String> {
        if let Some(icon) = &self.current_icon {
            return Some(icon.clone());
        }
        let model = self.model.as_ref()?;
        let icon = model.icon_filename.trim();
        if icon.is_empty() {
            return None;
        }
        if let Some(file) = crate::iteminfo_ui::resolve_icon_path(&self.resources, icon) {
            return Some(file.to_string_lossy().into_owned());
        }
        let root = crate::icon_ui::resolve_modgraphics_dir(&self.resources)?;
        Some(
            root.join(icon.replace('/', "\\"))
                .to_string_lossy()
                .into_owned(),
        )
    }

    /// `$BTICON`: `GETITEMIMAGE` + `UPDATEICON` (43645–43665, 43721–43740,
    /// 71755–71756 / 71975–71976 / 72471–72472 / 73442–73443 / 73739–73740 /
    /// 74242–74243). Converted icons go to the writable
    /// `<settings-app-root>/modgraphics` sandbox (deviation: the shipped
    /// `ModTool_5.5/ModTool/modgraphics` is never written).
    pub(super) fn open_icon_chooser_dialog(&mut self) {
        let chosen = {
            let modgraphics = self.tools().tool_sandbox_root().join("modgraphics");
            let current = self.current_icon_path();
            let options = crate::icon_ui::IconChooserOptions {
                current_icon: current.as_deref(),
                ctrl_pressed: unsafe {
                    (windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState(
                        windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_CONTROL as i32,
                    ) as i16)
                        < 0
                },
                modgraphics_dir: Some(modgraphics.as_path()),
                pick_file: None,
                background: None,
            };
            crate::icon_ui::get_item_image(self.form.hwnd, self.lang, &self.resources, &options)
        };
        if let Some(path) = chosen {
            let icon = path.replace('/', "\\");
            self.current_icon = Some(icon.clone());
            self.icons()
                .update_icon(&self.form, &icon, "back_factory.bmp");
        }
    }

    /// Close this window and open the same editor again.
    pub(super) fn reopen(&mut self) {
        self.save_quick_state();
        self.next_editor = Some(EditorKind::Product);
        self.quit = true;
    }

    /// Switch to another editor (the outer `run` loop creates its form).
    pub(super) fn request_editor(&mut self, editor: EditorKind) {
        // `CHECKGLOBALSWITCH` 52058 / `CHECKDEFBUTTONS` 72204–72240: DEFSAVE
        // before switching editors.
        self.save_quick_state();
        self.next_editor = Some(editor);
        self.quit = true;
    }

    /// `INFOBOX` (68268)
    pub(super) fn open_help(&self, chapter: &str) {
        crate::help::show(chapter, self.lang, &self.resources);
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

    /// `$BTRELOAD` (72197): forget the quick files and open the editor again.
    pub(super) fn reload_current(&mut self) {
        clear_quick_sandbox(&self.resources);
        self.next_editor = Some(EditorKind::Product);
        self.quit = true;
    }

    /// `$BTSWITCHLANG` (72187): ModTool starts again in the chosen language.
    pub(super) fn switch_language(&mut self) {
        let chosen =
            crate::language_ui::choose_language(self.form.hwnd, self.lang, &self.resources);
        if let Some(lang) = chosen {
            self.lang = lang;
            self.next_editor = None;
            self.quit = true;
        }
    }
}
