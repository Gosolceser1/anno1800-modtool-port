//! The Docklands window (`CREATEDOCKLANDSGUI` 68911-69253, form F51): modules,
//! trade levels, the traders with their goods and the triggers unlocking them.
//! The files are edited by `modtool_features::docklands`.

use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::UI::Controls::{UDM_SETBUDDY, UDM_SETRANGE32};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, HMENU, MF_POPUP, MF_SEPARATOR,
    MF_STRING, SendMessageW, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu,
};

use modtool_features::docklands::{
    DocklandsConfig, DocklandsController, DocklandsError, GOODS_SLOTS, MODULE_COUNT, MODULE_ROWS,
    TRADE_TRIGGER_TYPES, TRADE_UPGRADE_ROWS, TradeLevel,
};
use modtool_features::editors::autoit_int;
use modtool_mods::Guid;

use crate::editors::feature_window::{
    self, BACK_COMMON, Feature, FeatureEditor, FeatureWindow, Speaker, index_of,
};
use crate::program::app::{EditorKind, LaunchOptions};
use crate::ui::form::{COL_GREEN, translate};
use crate::ui::messages::Messages;
use crate::ui::native::{NativeForm, UiEvent};
use crate::ui::tool_dialog::{LVN_BEGINDRAG, LVN_ITEMCHANGED, NM_CLICK, RowDrag};
use crate::{data::guids, program::paths};

const FEATURE: Feature = Feature {
    form: "F51",
    guid: "601470",
    prefix: "dock_",
    name: "Docklands",
    // The captain: the game's "Export Captain Portrait".
    speaker: Speaker {
        var: "$PICCAPTAIN",
        still: "captain_docks.jpg",
        portrait: 132_104,
        wall: 2..20,
        zoom: 1.04,
        lower: 0.1,
    },
};
const TRADERS: &str = "$LTRADERLIST";
const TRIGGERS: &str = "$LTRIGGERLIST";
const TRIGGER_TYPE: &str = "$IPLAYERCOUNTER";
const SLOT: &str = "$BTDOCKLANDTRADERGOODS";
const BN_CLICKED: u16 = 0;
const CBN_SELCHANGE: u16 = 1;
const CBN_EDITCHANGE: u16 = 5;

/// The menu of a goods button.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GoodsAction {
    /// "Choose..." or "Add..."
    Choose,
    Insert,
    MoveLeft,
    MoveRight,
    Level(TradeLevel),
    Remove,
}

pub struct DocklandsApp {
    window: FeatureWindow,
    controller: DocklandsController,
    drag: RowDrag,
}

impl DocklandsApp {
    pub fn new(opts: LaunchOptions) -> Result<Self, String> {
        let resources = FeatureWindow::resources(&opts);
        let home = paths::home(&resources);
        let settings = modtool_features::settings::Settings::load(&home)
            .map(|load| load.settings)
            .unwrap_or_default();
        let source = resources
            .editor_files
            .clone()
            .unwrap_or_else(|| home.join("EditorFiles"))
            .join("TradeContractFeature");
        let config = DocklandsConfig::new(&home)
            .with_source_dir(source)
            .with_bonus_mod_docklands(settings.docklands_bonus)
            .with_game_language(settings.game_language.clone())
            .with_base_guid(settings.base_guid)
            .with_reset_trigger(settings.create_reset_triggers);
        let main_file = config.dockland_main_path();
        let shipped = config
            .source_dir
            .join(main_file.file_name().unwrap_or_default());
        let window = FeatureWindow::new(FEATURE, opts, resources, (main_file, shipped))?;
        let controller = DocklandsController::with_names(config, window.texts.dictionary());
        let mut app = Self {
            window,
            controller,
            drag: RowDrag::default(),
        };
        app.prepare_controls(settings.docklands_bonus, settings.docklands_autosave);
        if app.window.no_load() {
            app.show_all();
        } else {
            app.open();
        }
        app.window.reveal();
        Ok(app)
    }

    pub fn run_loop(&mut self) -> Option<EditorKind> {
        feature_window::run_loop(self);
        None
    }

    fn prepare_controls(&self, bonus: bool, autosave: bool) {
        let form = &self.window.form;
        for module in 0..MODULE_COUNT {
            for row in 0..MODULE_ROWS {
                attach_updown(
                    form,
                    &format!("$BTADDMODULES_INC[{module}][{row}]"),
                    &format!("$ADDMODULES[{module}][{row}]"),
                );
            }
        }
        form.combo_set_items(
            TRIGGER_TYPE,
            &TRADE_TRIGGER_TYPES.map(str::to_owned),
            Some(0),
        );
        form.set_checked("$CBBONUSMODS", bonus);
        form.set_checked("$CBAUTOSAVE", autosave);
        // The original shows the names of these texts unless there is a
        // translation.
        for (var, key, tip) in [
            (
                "$BTTRIGGERSAVEAS",
                "dock_new_trigger",
                "Create a new trigger",
            ),
            (
                "$BTTRIGGERSAVE",
                "dock_save_trigger",
                "Save the selected trigger",
            ),
            (
                "$BTTRIGGERREMOVE",
                "dock_delete_trigger",
                "Delete the selected trigger",
            ),
            (
                "$BTTRIGGERRESTORE",
                "dock_restore_trigger",
                "Restore the selected trigger",
            ),
            (
                "$BTTRIGGERRESTOREALL",
                "dock_restore_all_trigger",
                "Restore all triggers",
            ),
        ] {
            if translate(self.window.lang, key) == key {
                form.update_tip(var, tip);
            }
        }
    }

    fn open(&mut self) {
        match self.with_guids(DocklandsController::open) {
            Ok(outcome) => {
                self.show_all();
                if !outcome.trigger_cache_applied {
                    self.window.find_trigger();
                }
            }
            Err(error) => {
                self.show_all();
                self.window.error(&error.to_string());
            }
        }
        self.window.show_costs(&self.controller.state().costs);
    }

    /// Run an action with the program's list of used GUIDs.
    fn with_guids<T>(&mut self, action: impl FnOnce(&mut DocklandsController) -> T) -> T {
        let controller = &mut self.controller;
        guids::with_registry(&self.window.resources, |used| {
            std::mem::swap(used, controller.registry_mut());
            controller.collect_workspace_guids();
            let result = action(controller);
            std::mem::swap(used, controller.registry_mut());
            result
        })
    }

    // State -> window ---------------------------------------------------------

    /// `UPDATEDOCKLANDS` (69752); the costs are shown separately.
    fn show_all(&mut self) {
        self.show_modules();
        let form = &self.window.form;
        let state = self.controller.state();
        for (row, upgrade) in state.trade_upgrades.rows.iter().enumerate() {
            for (column, value) in [&upgrade.factor, &upgrade.needed_amount]
                .into_iter()
                .enumerate()
            {
                form.set_text(
                    &format!("$TRADELEVELS[{row}][{column}]"),
                    value.as_deref().unwrap_or_default(),
                );
            }
        }
        form.set_text("$IWAITTIME", &state.transfer_time_text);
        form.listview_clear(TRADERS);
        for row in &state.traders {
            form.listview_add_row(
                TRADERS,
                &[row.name.clone(), row.guid.to_string(), row.desc.clone()],
            );
        }
        if let Some(row) = state.selected_trader {
            form.listview_select(TRADERS, row);
        }
        self.show_triggers();
        self.show_trader();
        let trigger = self.controller.state().trigger_state;
        self.window.show_trigger(&trigger);
    }

    fn show_modules(&self) {
        for (module, rows) in self.controller.state().modules.values.iter().enumerate() {
            for (row, value) in rows.iter().enumerate() {
                self.window
                    .form
                    .set_text(&format!("$ADDMODULES[{module}][{row}]"), &value.to_string());
            }
        }
    }

    fn show_triggers(&self) {
        let form = &self.window.form;
        form.listview_clear(TRIGGERS);
        for row in &self.controller.state().triggers {
            form.listview_add_row(TRIGGERS, &[row.name.clone(), row.guid.to_string()]);
        }
        self.show_trigger_editor();
    }

    /// The selected trigger and `UPDATETRIGGERBUTTONS` (69854).
    fn show_trigger_editor(&self) {
        let form = &self.window.form;
        let state = self.controller.state();
        match state.selected_trigger {
            Some(row) => form.listview_select(TRIGGERS, row),
            None => form.listview_deselect(TRIGGERS),
        }
        let editor = &state.trigger_editor;
        match TRADE_TRIGGER_TYPES
            .iter()
            .position(|name| *name == editor.type_name)
        {
            Some(index) => form.combo_select(TRIGGER_TYPE, index),
            None => form.set_text(TRIGGER_TYPE, &editor.type_name),
        }
        form.set_text("$ICOUNTERAMOUNT", &editor.amount);
        form.set_text("$ICONTEXT", &editor.context);
        form.set_text("$ICONTEXTTEXT", &editor.context_text);
        form.set_enabled_var("$ICOUNTERAMOUNT", editor.amount_enabled);
        form.set_enabled_var("$LBLAMOUNT", editor.amount_enabled);
        form.set_enabled_var("$ICONTEXTTEXT", editor.context_enabled);
        form.set_enabled_var("$LBLGOOD", editor.good_label_enabled);
        self.show_marks();
    }

    /// `UPDATESELECTOR` (69717)
    fn show_marks(&self) {
        for (slot, marked) in self.controller.state().selector.iter().enumerate() {
            self.window.form.set_image(
                &format!("$BTDOCKLANDTRADERGOODSSELECTED[{slot}]"),
                &self.window.resources,
                if *marked {
                    "bt_res_selected.bmp"
                } else {
                    "bt_res_deselected.bmp"
                },
            );
        }
    }

    /// `SELECTTRADER` (69643)
    fn show_trader(&self) {
        let form = &self.window.form;
        let icons = self.window.icons();
        let state = self.controller.state();
        let trader = state.trader_display.as_ref();
        form.set_text(
            "$LBTRADER",
            trader
                .map(|trader| trader.name.as_str())
                .unwrap_or_default(),
        );
        match trader.and_then(|trader| trader.icon_path.as_ref()) {
            Some(icon) => icons.set_icon_file(
                form,
                "$PICTRADER",
                &icon.to_string_lossy(),
                "backbig_factory.bmp",
            ),
            None => form.set_image(
                "$PICTRADER",
                &self.window.resources,
                "bt_res_deselected.bmp",
            ),
        }
        for slot in 0..GOODS_SLOTS {
            let button = format!("{SLOT}[{slot}]");
            match state.goods.get(slot) {
                Some(entry) => {
                    let guid = entry.good.to_string();
                    let back = match entry.level {
                        TradeLevel::Common => BACK_COMMON.to_owned(),
                        _ => format!("back_{}.bmp", entry.level),
                    };
                    icons.set_pure_png(form, &button, &guid, &back);
                    let name = self.window.texts.text_for_id(&guid);
                    form.update_tip(&button, &format!("{name} [{guid}]"));
                }
                None => {
                    form.set_image(&button, &self.window.resources, "dock_empty_btn.bmp");
                    form.update_tip(&button, "");
                }
            }
        }
        self.show_marks();
    }

    // Window -> state ---------------------------------------------------------

    fn read_fields(&mut self) {
        let form = &self.window.form;
        let state = self.controller.state_mut();
        for (module, rows) in state.modules.values.iter_mut().enumerate() {
            for (row, value) in rows.iter_mut().enumerate() {
                let typed = autoit_int(&form.text(&format!("$ADDMODULES[{module}][{row}]")));
                *value = u32::try_from(typed.max(0)).unwrap_or(u32::MAX);
            }
        }
        debug_assert_eq!(state.trade_upgrades.rows.len(), TRADE_UPGRADE_ROWS);
        for (row, upgrade) in state.trade_upgrades.rows.iter_mut().enumerate() {
            upgrade.factor = Some(form.text(&format!("$TRADELEVELS[{row}][0]")));
            upgrade.needed_amount = Some(form.text(&format!("$TRADELEVELS[{row}][1]")));
        }
        state.transfer_time_text = form.text("$IWAITTIME");
        state.costs = self.window.costs();
        state.trigger_state = self.window.trigger_state();
    }

    fn read_trigger_editor(&mut self) {
        let type_name = self.trigger_type();
        let form = &self.window.form;
        let editor = &mut self.controller.state_mut().trigger_editor;
        editor.type_name = type_name;
        editor.amount = form.text("$ICOUNTERAMOUNT");
        editor.context = form.text("$ICONTEXT");
    }

    fn trigger_type(&self) -> String {
        match self.window.form.combo_selected(TRIGGER_TYPE) {
            Some(index) if index < TRADE_TRIGGER_TYPES.len() => {
                TRADE_TRIGGER_TYPES[index].to_owned()
            }
            _ => self.window.form.text(TRIGGER_TYPE),
        }
    }

    fn selected_guid(&self, list: &str) -> Option<Guid> {
        let form = &self.window.form;
        let row = form.listview_selected(list)?;
        form.listview_cell(list, row, 1).trim().parse().ok()
    }

    fn selected_trader(&self) -> Option<Guid> {
        let state = self.controller.state();
        Some(state.traders.get(state.selected_trader?)?.guid)
    }

    fn selected_trigger(&self) -> Option<Guid> {
        let state = self.controller.state();
        Some(state.triggers.get(state.selected_trigger?)?.guid)
    }

    /// Report a failed action.
    fn check<T>(&mut self, result: Result<T, DocklandsError>) -> Option<T> {
        result
            .map_err(|error| self.window.error(&error.to_string()))
            .ok()
    }

    // Actions -------------------------------------------------------------------

    /// `SAVEDOCKLANDS` and `SAVETRADETRADER`
    fn save(&mut self) -> Result<(), DocklandsError> {
        self.read_fields();
        self.with_guids(DocklandsController::save_all).map(|_| ())
    }

    fn save_clicked(&mut self) {
        self.window.busy("Saving...");
        let saved = self.save();
        if self.window.done(saved) {
            self.show_modules();
            if let Some(trader) = self.selected_trader() {
                self.choose_trader(trader);
            }
        }
    }

    fn choose_trader(&mut self, guid: Guid) {
        // The waiting time is not part of the trader.
        let selected = self.controller.select_trader(guid);
        self.check(selected);
        self.show_trader();
    }

    /// A click on a trigger marks the goods that use it.
    fn choose_trigger(&mut self, guid: Guid) {
        let selected = self.controller.select_trigger(guid, true);
        self.check(selected);
        self.show_trigger_editor();
    }

    /// `CHECKGOODSBUTTONS` (69312)
    fn goods_clicked(&mut self, slot: usize) {
        let result = self.controller.check_goods_buttons(slot);
        self.check(result);
        self.show_trigger_editor();
    }

    /// Popup menu of a goods button (69095).
    fn goods_menu(&self, slot: usize) -> Option<GoodsAction> {
        use GoodsAction::{Choose, Insert, Level, MoveLeft, MoveRight, Remove};
        let levels = [
            TradeLevel::Common,
            TradeLevel::Uncommon,
            TradeLevel::Rare,
            TradeLevel::Epic,
            TradeLevel::Legendary,
        ];
        let lang = self.window.lang;
        let mut actions = Vec::new();
        let mut add = |menu: HMENU, text: &str, action: GoodsAction| {
            actions.push(action);
            append(menu, MF_STRING, actions.len(), &translate(lang, text));
        };
        let command = unsafe {
            let menu = CreatePopupMenu();
            if self.controller.state().goods.get(slot).is_some() {
                add(menu, "Choose...", Choose);
                add(menu, "Insert...", Insert);
                append(menu, MF_SEPARATOR, 0, "");
                add(menu, "Move left", MoveLeft);
                add(menu, "Move right", MoveRight);
                append(menu, MF_SEPARATOR, 0, "");
                let sub = CreatePopupMenu();
                for level in levels {
                    let name = level.to_string();
                    add(sub, &name, Level(level));
                }
                append(menu, MF_POPUP, sub as usize, &translate(lang, "Set level"));
                append(menu, MF_SEPARATOR, 0, "");
                add(menu, "Remove", Remove);
            } else {
                add(menu, "Add...", Choose);
            }
            let mut at = POINT { x: 0, y: 0 };
            GetCursorPos(&mut at);
            let command = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                at.x,
                at.y,
                0,
                self.window.form.hwnd,
                std::ptr::null(),
            );
            DestroyMenu(menu);
            command
        };
        actions
            .into_iter()
            .nth(usize::try_from(command).ok()?.checked_sub(1)?)
    }

    /// Carry out a menu command (`WM_COMMAND` 45111-45267).
    pub fn goods_action(&mut self, slot: usize, action: GoodsAction) {
        let filter = match action {
            GoodsAction::Choose => Some("#_pProducts"),
            // There must be a free place for the last good.
            GoodsAction::Insert if self.controller.state().goods.get(GOODS_SLOTS - 1).is_some() => {
                return;
            }
            GoodsAction::Insert => Some("_pProductsAll"),
            _ => None,
        };
        let mut good = Guid::new(0);
        if let Some(filter) = filter {
            let Some(picked) = self
                .window
                .pick(filter, 0)
                .and_then(|guid| guid.trim().parse().ok())
            else {
                return;
            };
            good = picked;
        }
        self.read_fields();
        let controller = &mut self.controller;
        let result = match action {
            GoodsAction::Choose => controller.choose_goods(slot, good),
            GoodsAction::Insert => controller.insert_goods(slot, good),
            GoodsAction::MoveLeft => controller.move_goods_left(slot),
            GoodsAction::MoveRight => controller.move_goods_right(slot),
            GoodsAction::Level(level) => controller.set_goods_level(slot, level),
            GoodsAction::Remove => controller.remove_goods(slot),
        };
        self.check(result);
        self.show_trader();
    }

    /// The selected trigger was dropped on a good (69129).
    pub fn assign_trigger(&mut self, slot: usize) {
        let Some(trigger) = self.selected_guid(TRIGGERS) else {
            return;
        };
        self.read_fields();
        let result = self.controller.set_goods_trigger(slot, trigger);
        let assigned = self.check(result);
        self.show_trader();
        if assigned == Some(true) {
            self.window
                .messages
                .info(self.window.form.hwnd, "Trigger assigned.", 1000, COL_GREEN);
        }
    }

    fn delete_trader(&mut self) {
        let Some(guid) = self.selected_trader() else {
            return;
        };
        if self.window.ask("Really delete this trader?") {
            let deleted = self.controller.delete_trader(guid);
            self.check(deleted);
            self.show_all();
        }
    }

    /// `ADDTRADER` (69263)
    fn add_trader(&mut self) {
        let Some((name, description)) = self.window.messages.prompt_two(
            self.window.form.hwnd,
            "New Trader Name",
            "Ye olde Shoppe",
        ) else {
            return;
        };
        let added = self.with_guids(|controller| controller.add_trader(&name, &description));
        self.check(added);
        self.show_all();
        let last = self.controller.state().traders.last().map(|row| row.guid);
        if let Some(guid) = last {
            let row = self.controller.state().traders.len() - 1;
            self.window.form.listview_select(TRADERS, row);
            self.choose_trader(guid);
        }
    }

    fn new_trigger(&mut self) {
        let Some(name) = self.window.messages.prompt(
            self.window.form.hwnd,
            "New Trigger Name:",
            "Trigger",
            false,
        ) else {
            return;
        };
        let created = self.with_guids(|controller| controller.new_trade_trigger(&name));
        let created = self.check(created);
        self.show_triggers();
        if let Some(created) = created {
            self.choose_trigger(created.guid);
        }
    }

    fn save_trigger(&mut self) {
        let Some(guid) = self.selected_trigger() else {
            return;
        };
        self.read_trigger_editor();
        let saved = self.controller.save_trade_trigger(guid).map(|_| ());
        self.window.done(saved);
    }

    fn delete_trigger(&mut self) {
        if let Some(guid) = self.selected_trigger() {
            let deleted = self.controller.delete_trigger(guid);
            self.check(deleted);
            self.show_triggers();
        }
    }

    fn restore_trigger(&mut self) {
        let Some(guid) = self.selected_trigger() else {
            return;
        };
        self.window.busy("Restoring...");
        let restored = self.controller.restore_trigger(guid).map(|_| ());
        self.show_triggers();
        if self.window.done(restored) {
            self.choose_trigger(guid);
        }
    }

    fn restore_triggers(&mut self) {
        if self.window.ask("Really restore all triggers?") {
            self.window.busy("Restoring...");
            let restored = self.controller.restore_triggers().map(|_| ());
            self.show_triggers();
            self.window.done(restored);
        }
    }

    fn restore(&mut self) {
        if self.window.ask("Really restore all settings?") {
            self.window.busy("Restoring...");
            let restored = self.controller.restore_all_settings().map(|_| ());
            self.show_all();
            self.window.show_costs(&self.controller.state().costs);
            self.window.done(restored);
        }
    }

    /// `LOADDOCKLANDS` (69528)
    fn import(&mut self) {
        if let Some(package) = self.window.choose_mod() {
            let imported = self.with_guids(|controller| controller.import_mod(&package));
            self.show_all();
            self.window.show_costs(&self.controller.state().costs);
            self.window.done(imported.map(|_| ()));
        }
    }

    fn export(&mut self) {
        let Some(folder) = self.window.ask_export() else {
            return;
        };
        self.read_fields();
        let exported = self.with_guids(|controller| controller.export_mod(&folder));
        match exported {
            Ok(_) => {
                self.show_modules();
                self.window.exported(&folder);
            }
            Err(error) => self.window.error(&error.to_string()),
        }
    }

    fn bonus_clicked(&mut self) {
        let bonus = self.window.form.is_checked("$CBBONUSMODS");
        self.window
            .change_settings(|settings| settings.docklands_bonus = bonus);
        let changed = self.controller.set_bonus_mode(bonus);
        self.check(changed);
        self.show_all();
    }

    fn pick_context(&mut self) {
        if let Some(guid) = self.window.pick("_pProductsAll;_pProductsMODs", 0) {
            let name = self.window.texts.text_for_id(&guid);
            self.window.form.set_text("$ICONTEXT", &guid);
            self.window.form.set_text("$ICONTEXTTEXT", &name);
        }
    }

    // For the window tests --------------------------------------------------------

    pub fn form(&self) -> &NativeForm {
        &self.window.form
    }

    pub fn messages(&mut self) -> &mut Messages {
        &mut self.window.messages
    }

    pub fn controller(&self) -> &DocklandsController {
        &self.controller
    }

    /// The object the next selection window returns.
    pub fn pick_next(&mut self, guid: &str) {
        self.window.seam.picked = Some(guid.to_owned());
    }

    pub fn is_closed(&self) -> bool {
        self.window.is_closed()
    }

    pub fn handle(&mut self, event: UiEvent) {
        feature_window::dispatch(self, event);
    }
}

impl FeatureEditor for DocklandsApp {
    fn window(&mut self) -> &mut FeatureWindow {
        &mut self.window
    }

    fn command(&mut self, var: &'static str, code: u16) {
        if var == TRIGGER_TYPE {
            if code == CBN_SELCHANGE || code == CBN_EDITCHANGE {
                self.read_trigger_editor();
                self.controller.update_trigger_buttons();
                if code == CBN_SELCHANGE {
                    self.show_trigger_editor();
                }
            }
            return;
        }
        if code != BN_CLICKED {
            return;
        }
        if let Some(slot) = index_of(var, SLOT) {
            self.goods_clicked(slot);
            return;
        }
        match var {
            "$BTHELPDOCKLANDS" => self.window.show_help("#docklands"),
            "$CBBONUSMODS" => self.bonus_clicked(),
            "$BTADDNEWTRADER" => self.add_trader(),
            "$BTDELETETRADER" => self.delete_trader(),
            "$BTTRIGGERSAVEAS" => self.new_trigger(),
            "$BTTRIGGERSAVE" => self.save_trigger(),
            "$BTTRIGGERREMOVE" => self.delete_trigger(),
            "$BTTRIGGERRESTORE" => self.restore_trigger(),
            "$BTTRIGGERRESTOREALL" => self.restore_triggers(),
            "$ICONTEXTTEXT" => self.pick_context(),
            "$BTTRADERLOAD" => self.import(),
            "$BTTRADERSAVE" => self.save_clicked(),
            "$BTTRADERRESTORE" => self.restore(),
            "$BTEXPORT" => self.export(),
            "$BTCLOSE" => self.close(),
            _ => {}
        }
    }

    fn notify(&mut self, var: &'static str, code: u32) {
        if var == TRIGGERS && code == LVN_BEGINDRAG {
            self.drag.begin(TRIGGERS);
            return;
        }
        let clicked = code == NM_CLICK;
        if !clicked && code != LVN_ITEMCHANGED {
            return;
        }
        let Some(guid) = self.selected_guid(var) else {
            return;
        };
        match var {
            TRADERS if clicked || Some(guid) != self.selected_trader() => self.choose_trader(guid),
            TRIGGERS if clicked || Some(guid) != self.selected_trigger() => {
                self.choose_trigger(guid);
            }
            _ => {}
        }
    }

    fn right_click(&mut self, var: &'static str) {
        if let Some(slot) = index_of(var, SLOT)
            && let Some(action) = self.goods_menu(slot)
        {
            self.goods_action(slot, action);
        }
    }

    fn show_pictures(&mut self) {
        self.show_trader();
        self.window.show_costs(&self.window.costs());
    }

    /// Saves without a question, but only with "Autosave" (69212).
    fn close(&mut self) {
        let autosave = self.window.form.is_checked("$CBAUTOSAVE");
        self.window
            .change_settings(|settings| settings.docklands_autosave = autosave);
        if autosave {
            self.window.busy("Saving...");
            if let Err(error) = self.save() {
                self.window.error(&error.to_string());
                return;
            }
            self.window.messages.hide();
        }
        self.window.quit();
    }

    fn idle(&mut self) {
        if let Some((_, target)) = self.drag.finish(&self.window.form)
            && let Some(slot) = index_of(target, SLOT)
        {
            self.assign_trigger(slot);
        }
    }
}

/// The form data does not say which field an up-down control belongs to.
fn attach_updown(form: &NativeForm, updown: &str, field: &str) {
    if let (Some(updown), Some(field)) = (form.hwnd_by_var(updown), form.hwnd_by_var(field)) {
        let field: HWND = field;
        unsafe {
            SendMessageW(updown, UDM_SETBUDDY, field as usize, 0);
            SendMessageW(updown, UDM_SETRANGE32, -32767_i32 as usize, 32767);
        }
    }
}

fn append(menu: HMENU, flags: u32, id: usize, text: &str) {
    let text: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    unsafe { AppendMenuW(menu, flags, id, text.as_ptr()) };
}
