//! The start of a new game (`CREATEGLOBALGUI` 65044): money, regions and the
//! three fleets with their cargo.

use std::path::PathBuf;

use modtool_core::autoit::autoit_int;
use modtool_features::settings::{
    FleetKind, FleetRow, GLOBAL_REGION_TOGGLES, GlobalRegionToggle, GlobalSwitchState, Settings,
    TAllAssets, load_global_start, parse_cargo_string, reset_global,
};
use windows_sys::Win32::Foundation::HWND;

use crate::editors::editor_tools::{ask_value, shift_pressed};
use crate::editors::object_icon::IconContext;
use crate::ui::desaturate::ModalDesaturation;
use crate::ui::form::{COL_BACKCOLOR, translate};
use crate::ui::messages::Messages;
use crate::ui::native::{NativeForm, UiEvent, status};
use crate::ui::tool_dialog::{LVN_ITEMCHANGED, NM_CLICK, ToolDialog, create_form, run_blocking};
use crate::windows::quickload::{QuickRequest, editor_of_template, quick_load};

const SLOTS: usize = 8;
const EMPTY: &str = "bt_empty_default.bmp";
/// `$APPMODE_ITEM`
const ITEM: i32 = 4;
const GOODS: &str = "_pProductsAll;_pProductsBasics;_pProductsLuxury;_pProductsConstruction;_pProductsMODs;_iItemsGuildHouse;_iItemsHarborOffice;_iItemsTownHall;_iItemsMODs";
const FLEETS: [(FleetKind, &str, &str); 3] = [
    (FleetKind::TradeFleet, "$LTRADINGFLEET", "Trade fleet"),
    (FleetKind::WarFleet, "$LWARFLEET", "War fleet"),
    (FleetKind::OneShip, "$LONESHIP", "Flagship"),
];

/// Tools menu, `$M_DEFGLOBAL`.
pub(crate) fn edit_start_options(parent: HWND, icons: &IconContext<'_>) {
    match StartOptions::open(parent, icons) {
        Ok(window) => drop(run_blocking(
            window,
            parent,
            ModalDesaturation::block(parent),
        )),
        Err(error) => Messages::new(icons.resources, icons.lang, false).error(parent, &error),
    }
}

struct StartOptions<'a> {
    form: NativeForm,
    icons: IconContext<'a>,
    assets: TAllAssets,
    game: PathBuf,
    modtool_first: bool,
    /// `$MAXSLOT`: how much of a good one slot holds.
    max_slot: u32,
    /// `$FLEETMODE`
    fleet: usize,
    messages: Messages,
}

fn slot_var(slot: usize) -> String {
    format!("$CARGOSLOTS[{slot}]")
}

fn amount_var(slot: usize) -> String {
    format!("$CARGOAMOUNTS[{slot}]")
}

fn index_of(var: &str, name: &str) -> Option<usize> {
    var.strip_prefix(name)?.strip_suffix(']')?.parse().ok()
}

fn region_var(region: GlobalRegionToggle) -> &'static str {
    match region {
        GlobalRegionToggle::RemoveNorthern => "$REMOVE_NORTHERN",
        GlobalRegionToggle::RemoveSouthern => "$REMOVE_SOUTHERN",
        GlobalRegionToggle::EnableNewWorld => "$ENABLENEWWORLD",
        GlobalRegionToggle::EnableTrelawney => "$ENABLETRELAWNEY",
        GlobalRegionToggle::EnableArctic => "$ENABLEARCTIC",
        GlobalRegionToggle::EnableAfrica => "$ENABLEAFRICA",
    }
}

impl<'a> StartOptions<'a> {
    fn open(parent: HWND, icons: &IconContext<'a>) -> Result<Self, String> {
        let resources = icons.resources;
        let form = create_form("F43", parent, icons.lang, resources)?;
        let home = crate::program::paths::home(resources);
        let modtool_first = Settings::load(&home).is_ok_and(|loaded| loaded.settings.modtool_first);
        let game = crate::program::paths::game_dir(resources);
        let saved = load_global_start(&game, modtool_first);
        for warning in &saved.warnings {
            eprintln!("warning: {warning}");
        }
        for (_, list, _) in FLEETS {
            for (column, width) in [180, 120, 0].into_iter().enumerate() {
                form.listview_set_column_width(list, column, width);
            }
        }
        let library = crate::windows::quickload::editor_files(resources, "_tAll").join("_tAll");
        let window = Self {
            form,
            icons: *icons,
            assets: TAllAssets::from_dir(library)
                .with_prefer_mods(crate::windows::quickload::memory().prefer_mods),
            game,
            modtool_first,
            max_slot: saved.max_slot,
            fleet: 0,
            messages: Messages::new(resources, icons.lang, false),
        };
        window.show(&saved.state);
        window.select(0);
        Ok(window)
    }

    fn list(&self) -> &'static str {
        FLEETS[self.fleet].1
    }

    fn add_row(&self, list: &str, ship: &str, cargo: String) {
        let name = self.icons.texts.text_for_id(ship);
        self.form
            .listview_add_row(list, &[name, ship.to_owned(), cargo]);
    }

    /// `RESETGLOBAL` (64936) and `UPDATEGLOBAL` (64957)
    fn show(&self, state: &GlobalSwitchState) {
        let funds = &state.funds;
        for (var, amount) in [
            ("$FUNDS_EASY", funds.easy),
            ("$FUNDS_MEDIUM", funds.medium),
            ("$FUNDS_HARD", funds.hard),
        ] {
            self.form.set_text(var, &amount.to_string());
        }
        for region in GLOBAL_REGION_TOGGLES {
            self.form.set_checked(region_var(region), region.get(state));
        }
        for (kind, list, _) in FLEETS {
            self.form.listview_clear(list);
            for row in &state.fleet(kind).rows {
                self.add_row(list, &row.ship_guid, row.cargo_string());
            }
        }
        self.show_cargo();
        self.show_maintenance();
    }

    fn select(&self, row: usize) {
        self.form.listview_click(self.list(), row);
        self.show_cargo();
    }

    /// `UPDATEMAINTENANCE` (65028)
    fn show_maintenance(&self) {
        let list = self.list();
        let sum: u32 = (0..self.form.listview_count(list))
            .map(|row| self.form.listview_cell(list, row, 1))
            .filter_map(|ship| self.assets.ship_maintenance(&ship))
            .sum();
        self.form
            .set_text("$GLOBALSHIPMAINTENANCE", &sum.to_string());
    }

    fn set_slot(&self, slot: usize, good: &str, amount: &str) {
        let var = slot_var(slot);
        self.form.set_text(&var, good);
        self.form.set_text(&amount_var(slot), amount);
        if !self.icons.set_plain(&self.form, &var, good, EMPTY) {
            self.icons.show_plain_file(&self.form, &var, EMPTY); // 65159
        }
    }

    /// The cargo of the selected ship and the buttons that need one (65249).
    fn show_cargo(&self) {
        let list = self.list();
        let selected = self.form.listview_selected(list);
        let ship = selected.map(|row| self.form.listview_cell(list, row, 1));
        let slots = ship.and_then(|ship| self.assets.ship_slot_count(&ship));
        let cargo = selected.map(|row| self.form.listview_cell(list, row, 2));
        let cargo = cargo.unwrap_or_default();
        let mut goods = cargo.split(';');
        for slot in 0..SLOTS {
            let good = goods.next().unwrap_or("");
            self.set_slot(slot, good, goods.next().unwrap_or(""));
            let usable = slots.is_some_and(|count| slot < count as usize);
            self.form.set_enabled_var(&slot_var(slot), usable);
            self.form.set_enabled_var(&amount_var(slot), usable);
        }
        self.show_ship_buttons();
    }

    fn show_ship_buttons(&self) {
        let selected = self.form.listview_selected(self.list()).is_some();
        for (var, on, off) in [
            ("$BTDELSHIP", "bt_delete.bmp", "bt_delete_d.bmp"),
            ("$BTCLONESHIP", "bt_clone.bmp", "bt_clone_d.bmp"),
        ] {
            let image = if selected { on } else { off };
            self.form.set_image(var, self.icons.resources, image);
            self.form.set_enabled_var(var, selected);
        }
    }

    /// `UPDATEGLOBALLV` (64923)
    fn store_cargo(&self) {
        let Some(row) = self.form.listview_selected(self.list()) else {
            return;
        };
        let cargo: Vec<String> = (0..SLOTS)
            .map(|slot| {
                (
                    self.form.text(&slot_var(slot)),
                    self.form.text(&amount_var(slot)),
                )
            })
            .filter(|(good, amount)| !good.is_empty() && autoit_int(amount) != 0)
            .map(|(good, amount)| format!("{good};{amount}"))
            .collect();
        self.form
            .listview_set_cell(self.list(), row, 2, &cargo.join(";"));
    }

    /// How much of `good` one slot holds.
    fn limit(&self, good: &str) -> u32 {
        if editor_of_template(&self.icons.template_of(good)) == Some(ITEM) {
            self.assets.item_max_stack_size(good)
        } else {
            self.max_slot
        }
    }

    fn quick_load(&self, filter: &str, tag: i32) -> Option<String> {
        let request = QuickRequest::new(filter, tag);
        quick_load(self.form.hwnd, &self.icons, &request)
            .into_iter()
            .next()
    }

    /// 65200. With Shift the slots behind it get the same.
    fn fill_slots(&self, slot: usize, good: &str, all: bool) {
        let amount = self.limit(good).to_string();
        for slot in slot..if all { SLOTS } else { slot + 1 } {
            self.set_slot(slot, good, &amount);
        }
        self.store_cargo();
    }

    /// 65226
    fn set_amount(&self, slot: usize, input: &str) {
        let limit = i64::from(self.limit(&self.form.text(&slot_var(slot))));
        let amount = autoit_int(input).clamp(0, limit);
        self.form.set_text(&amount_var(slot), &amount.to_string());
        self.store_cargo();
    }

    fn ask_amount(&mut self, slot: usize) {
        let IconContext {
            lang, resources, ..
        } = self.icons;
        let input = ask_value(
            &mut Default::default(),
            self.form.hwnd,
            lang,
            resources,
            &translate(lang, "Enter value:"),
            &self.form.text(&amount_var(slot)),
            false,
        );
        if let Some(input) = input {
            self.set_amount(slot, &input);
        }
    }

    fn switch_fleet(&mut self) {
        self.fleet = (self.fleet + 1) % FLEETS.len();
        for (index, (_, list, label)) in FLEETS.into_iter().enumerate() {
            self.form.set_visible_var(list, index == self.fleet);
            if index == self.fleet {
                let label = translate(self.icons.lang, label);
                self.form.set_text("$LLABEL", &label);
            }
        }
        self.select(0);
        self.show_maintenance();
    }

    fn add_ship(&self, ship: &str) {
        self.add_row(self.list(), ship, String::new());
        self.show_maintenance();
    }

    fn clone_ship(&self) {
        let list = self.list();
        if let Some(row) = self.form.listview_selected(list) {
            self.form
                .listview_add_row(list, &self.form.listview_cells(list, row, 3));
            self.show_maintenance();
        }
    }

    fn delete_ship(&self) {
        let list = self.list();
        let row = self.form.listview_selected(list).unwrap_or(0);
        self.form.listview_delete_selected(list);
        let count = self.form.listview_count(list);
        self.select(row.min(count.saturating_sub(1)));
        self.show_maintenance();
    }

    fn state(&self) -> GlobalSwitchState {
        let mut state = reset_global();
        let funds = |var| autoit_int(&self.form.text(var)).clamp(0, i64::from(u32::MAX)) as u32;
        state.funds.easy = funds("$FUNDS_EASY");
        state.funds.medium = funds("$FUNDS_MEDIUM");
        state.funds.hard = funds("$FUNDS_HARD");
        for region in GLOBAL_REGION_TOGGLES {
            region.set(&mut state, self.form.is_checked(region_var(region)));
        }
        for (kind, list, _) in FLEETS {
            state.fleet_mut(kind).rows = (0..self.form.listview_count(list))
                .map(|row| {
                    let cargo = parse_cargo_string(&self.form.listview_cell(list, row, 2));
                    FleetRow::with_cargo(self.form.listview_cell(list, row, 1), cargo)
                })
                .collect();
        }
        state
    }

    fn save(&mut self) {
        let lang = self.icons.lang;
        let window = self.form.hwnd;
        status(&translate(lang, "Saving..."), 0);
        self.messages.busy(window, "Saving...", COL_BACKCOLOR);
        let written = self.state().write_mod(&self.game, self.modtool_first);
        self.messages.hide();
        match written {
            Ok(_) => {
                status(&translate(lang, "Success."), 2000);
                self.messages.info(window, "Success.", 500, COL_BACKCOLOR);
            }
            Err(error) => {
                status("", 0);
                self.messages.error(window, &error.to_string());
            }
        }
    }

    /// `true` once the window is finished.
    fn click(&mut self, var: &str) -> bool {
        match var {
            "$BTCLOSE" => return true,
            "$BTSAVE" => self.save(),
            "$BTRESET" => {
                if self.messages.ask(self.form.hwnd, "", "Are you sure?") {
                    self.show(&reset_global());
                }
            }
            "$BTSWITCHFLEET" => self.switch_fleet(),
            "$BTADDSHIP" => {
                if let Some(ship) = self.quick_load("#_sShips", -2) {
                    self.add_ship(&ship);
                }
            }
            "$BTCLONESHIP" => self.clone_ship(),
            "$BTDELSHIP" => self.delete_ship(),
            // The original forgot this button.
            "$BTHELPGLOBAL" => {
                crate::windows::help::show("#startoptions", self.icons.lang, self.icons.resources);
            }
            _ => {
                if let Some(slot) = index_of(var, "$CARGOSLOTS[") {
                    if let Some(good) = self.quick_load(GOODS, -4) {
                        self.fill_slots(slot, &good, shift_pressed());
                    }
                } else if let Some(slot) = index_of(var, "$CARGOAMOUNTS[") {
                    self.ask_amount(slot);
                }
            }
        }
        false
    }
}

impl ToolDialog for StartOptions<'_> {
    fn form(&self) -> &NativeForm {
        &self.form
    }

    /// Escape does nothing here.
    fn handle_event(&mut self, event: UiEvent) -> bool {
        match event {
            UiEvent::Close { .. } => return true,
            UiEvent::ContextMenu { target, .. } => {
                let var = self.form.var_by_hwnd(target as HWND);
                if let Some(slot) = var.and_then(|var| index_of(var, "$CARGOSLOTS[")) {
                    self.set_slot(slot, "", "");
                    self.store_cargo();
                }
            }
            UiEvent::Notify { id, code, .. }
                if self.form.var_by_control_id(id) == Some(self.list()) =>
            {
                match code {
                    NM_CLICK => self.show_cargo(),
                    LVN_ITEMCHANGED => self.show_ship_buttons(),
                    _ => {}
                }
            }
            UiEvent::Command { id, code: 0, .. } => {
                if let Some(var) = self.form.var_by_control_id(id) {
                    return self.click(var);
                }
            }
            _ => {}
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::data::texts::GameTexts;
    use crate::program::resources::Resources;
    use crate::test_drive::{Drive, then, then_choose, then_click};
    use crate::ui::form::Lang;

    #[test]
    fn money_regions_and_fleets_are_changed_and_saved() {
        let dir = tempfile::tempdir().expect("tempdir");
        let all = dir.path().join("EditorFiles/_tAll");
        fs::create_dir_all(&all).expect("folder");
        for (file, xml) in [
            (
                "101121 [Flagship].xml",
                "<Asset><Template>TradeShip</Template><Values><ItemContainer><SlotCount>3</SlotCount></ItemContainer><ShipMaintenance><Maintenance>10</Maintenance></ShipMaintenance></Values></Asset>",
            ),
            (
                "100438 [Schooner].xml",
                "<Asset><Template>TradeShip</Template><Values><ItemContainer><SlotCount>2</SlotCount></ItemContainer><ShipMaintenance><Maintenance>5</Maintenance></ShipMaintenance></Values></Asset>",
            ),
            (
                "190001 [Captain].xml",
                "<Asset><Template>GuildhouseItem</Template><Values><Item><MaxStackSize>2</MaxStackSize></Item></Values></Asset>",
            ),
        ] {
            let xml = format!("<ModOps><ModOp>{xml}</ModOp></ModOps>");
            fs::write(all.join(file), xml).expect("object");
        }
        for (list, line) in [
            ("_sShipsTrade", "100438 [Schooner].xml"),
            ("_pProductsConstruction", "190001 [Captain].xml"),
        ] {
            let folder = dir.path().join("EditorFiles").join(list);
            fs::create_dir_all(&folder).expect("folder");
            fs::write(folder.join("xml.list"), line).expect("list");
        }
        let mut resources = Resources::discover(None, None, None, None, None);
        resources.workspace_root = Some(dir.path().to_owned());
        resources.editor_files = Some(dir.path().join("EditorFiles"));
        let page = dir.path().join("html").join(Lang::English.suffix());
        fs::create_dir_all(&page).expect("folder");
        fs::write(page.join("modtool.htm"), "<html></html>").expect("page");
        let texts = GameTexts::default();
        let icons = IconContext {
            loaded: None,
            resources: &resources,
            texts: &texts,
            lang: Lang::English,
        };
        let open = || {
            let mut window = StartOptions::open(std::ptr::null_mut(), &icons).expect("window");
            window.messages = Messages::new(&resources, Lang::English, true);
            window
        };
        let mut window = open();
        let list = "$LTRADINGFLEET";
        let row_of = |window: &StartOptions, list: &str, ship: &str| {
            (0..window.form.listview_count(list))
                .find(|&row| window.form.listview_cell(list, row, 1) == ship)
                .expect("ship")
        };
        let maintenance = |window: &StartOptions| window.form.text("$GLOBALSHIPMAINTENANCE");
        assert_eq!(window.form.text("$FUNDS_EASY"), "75000");
        assert_eq!(maintenance(&window), "20");

        // Cargo: the flagship starts with three goods and has three slots.
        let flagship = row_of(&window, list, "101121");
        window.click_row(list, flagship);
        assert_eq!(window.form.text("$CARGOSLOTS[0]"), "1010196");
        assert_eq!(window.form.text("$CARGOAMOUNTS[2]"), "10");
        assert!(window.form.is_enabled_var("$CARGOSLOTS[2]"));
        assert!(!window.form.is_enabled_var("$CARGOSLOTS[3]"));
        then_choose("$QPICKLIST1", 0);
        window.click_on("$CARGOSLOTS[1]");
        assert_eq!(window.form.text("$CARGOAMOUNTS[1]"), "2");
        then(|form| {
            form.set_text("$INPUT1", "9");
            None
        });
        then_click("$_OK");
        window.click_on("$CARGOAMOUNTS[1]");
        window.set_amount(0, "70");
        window.set_amount(2, "7");
        let cargo = |window: &StartOptions| window.form.listview_cell(list, flagship, 2);
        assert_eq!(cargo(&window), "1010196;50;190001;2;1010221;7");
        let target = window.form.hwnd_by_var("$CARGOSLOTS[1]").expect("slot") as isize;
        window.handle_event(UiEvent::ContextMenu {
            window: window.form.hwnd as isize,
            target,
        });
        assert_eq!(cargo(&window), "1010196;50;1010221;7");
        window.fill_slots(1, "1010192", true);
        assert_eq!(window.form.text("$CARGOSLOTS[7]"), "1010192");

        // Ships.
        window.click_on("$BTCLONESHIP");
        assert_eq!(maintenance(&window), "30");
        then_choose("$QPICKLIST1", 0);
        window.click_on("$BTADDSHIP");
        assert_eq!(window.form.listview_count(list), 5);
        window.click_on("$BTDELSHIP");
        assert_eq!(window.form.listview_count(list), 4);
        assert_eq!(maintenance(&window), "25");
        for (list, label) in [("$LWARFLEET", "War fleet"), ("$LONESHIP", "Flagship")] {
            window.click_on("$BTSWITCHFLEET");
            assert_eq!(window.list(), list);
            assert_eq!(window.form.text("$LLABEL"), label);
        }
        window.click_on("$BTDELSHIP");
        assert_eq!(window.form.listview_count("$LONESHIP"), 0);
        assert!(!window.form.is_enabled_var("$BTDELSHIP"));

        // Everything comes back after saving.
        for (var, funds) in [
            ("$FUNDS_EASY", "1"),
            ("$FUNDS_MEDIUM", "2"),
            ("$FUNDS_HARD", "3"),
        ] {
            window.form.set_text(var, funds);
        }
        for region in GLOBAL_REGION_TOGGLES {
            window.form.set_checked(region_var(region), true);
        }
        let saved = window.state();
        window.click_on("$BTSAVE");
        assert_eq!(window.messages.last(), Some("Success."));
        assert!(window.click_on("$BTCLOSE"));
        drop(window);
        let mut window = open();
        let again = window.state();
        assert_eq!(again.funds, saved.funds);
        assert_eq!(again.trade_fleet.rows.len(), 4);
        for region in GLOBAL_REGION_TOGGLES {
            assert!(region.get(&again));
        }

        window.messages.answer(None);
        window.click_on("$BTRESET");
        assert_eq!(window.form.text("$FUNDS_HARD"), "3");
        window.click_on("$BTRESET");
        // The lists are sorted by name.
        let mut defaults = reset_global();
        for fleet in [&mut defaults.trade_fleet, &mut defaults.war_fleet] {
            fleet.rows.sort_by(|a, b| a.ship_guid.cmp(&b.ship_guid));
        }
        assert_eq!(window.state(), defaults);
        window.click_on("$BTHELPGLOBAL");
        crate::test_drive::help_shows("#startoptions");
    }
}
