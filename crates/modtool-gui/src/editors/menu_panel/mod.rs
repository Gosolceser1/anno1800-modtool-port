//! Build-menu panel of the Farm, Factory and Public editors (`CHECKBUILDMENU`
//! 67523, `UPDATEMENUPREVIEW` 67215): the list of the menus an object goes
//! into, the preview of one menu on 15 buttons and its right-click menu
//! (`GUIHANDLERCLICK` 52412, `CHECKCUSTOMMENU` 71764).
//!
//! The menus come from the merged database that `UPDATEBUILDMENUS` writes; the
//! loaded assets are the fallback.

mod rows;

pub(crate) use rows::*;
pub use rows::{MenuRow, MenuUse, menu_use};

use std::cell::Cell;
use std::path::Path;
use std::time::{Duration, Instant};

use modtool_core::asset_xml::Document;
use modtool_features::buildmenu::{self, BuildMenuLayout, CustomAssetKind, InsertMode};
use modtool_features::settings::Settings;
use windows_sys::Win32::Foundation::HWND;

use crate::data::guid_allocator::{GuidAllocator, MOD_GUID_BASE};
use crate::data::loader::LoadedCatalog;
use crate::data::texts::GameTexts;
use crate::editors::editor_tools::ask_value;
use crate::editors::object_icon::{DEFAULT_BACKDROP, IconContext, MOD_BACKDROP};
use crate::editors::object_picks::{PickerSeam, pick_quick};
use crate::editors::trigger_state::TriggerState;
use crate::program::resources::Resources;
use crate::ui::form::{Lang, translate};
use crate::ui::native::{NativeForm, UiEvent};
use crate::windows::buildmenu_ui::{CustomWindowOptions, open_custom_window};
use crate::windows::quickload::QuickRequest;

/// Buttons on one preview page (`$MENUARR[1..15]`).
const BUTTONS: usize = 15;
/// The list holds the rows itself, like in the original.
const LIST: &str = "$LBUILDMENULIST";
/// `QUICKLOAD` filter of `$BTBUILDMENU` (67679).
pub(crate) const HOST_MENU_FILTER: &str =
    "_lMenuAll;_lMenuConsumable;_lMenuGoods;_lMenuResidents;_lMenuTown";

/// Pictures of the two insert commands (66127-66129).
const INSERT_PICTURES: [(&str, &str); 2] = [
    ("$M_BM_ADDSUBMENU", "bt_newmenu_cm.png"),
    ("$M_BM_ADDPRODCHAIN", "bt_newmenu_cp.png"),
];

thread_local! {
    /// `$G_MENUMODE`: "Preview currently imported object" stays as chosen
    /// until the program ends.
    static SHOW_OBJECT: Cell<bool> = const { Cell::new(false) };
}

/// The object being edited, as the panel needs it.
#[derive(Debug, Clone, Default)]
pub(crate) struct PanelObject {
    pub guid: String,
    pub name: String,
    /// `$CURRENTICON`
    pub icon: String,
    /// `$LBFRESHPRODCHAIN` in the Factory editor.
    pub chain: Option<String>,
    pub regions: [bool; 4],
    /// A new chain is unlocked like the edited object (54791).
    pub triggers: TriggerState,
}

impl PanelObject {
    /// What stands in the menu (67364): the production chain of a factory,
    /// else the object.
    fn menu_guid(&self) -> &str {
        self.chain.as_deref().unwrap_or(&self.guid)
    }
}

/// The editor's side of the panel.
pub(crate) struct PanelHost<'a> {
    pub form: &'a NativeForm,
    pub lang: Lang,
    pub resources: &'a Resources,
    pub loaded: Option<&'a mut LoadedCatalog>,
    pub texts: &'a mut GameTexts,
    pub allocator: Option<&'a GuidAllocator>,
    pub seam: &'a mut PickerSeam,
    pub object: PanelObject,
}

impl PanelHost<'_> {
    fn icons(&self) -> IconContext<'_> {
        IconContext {
            loaded: self.loaded.as_deref(),
            resources: self.resources,
            texts: &*self.texts,
            lang: self.lang,
        }
    }

    /// `UPDATEBUILDMENUS` (74393)
    fn update_menus(&self) {
        crate::data::save_tools::refresh_build_menus(
            self.resources,
            &crate::program::paths::home(self.resources),
        );
    }
}

/// Default menu of the selected region (67239); with several regions the last
/// one counts (`GETREGIONNUM`, 48245).
pub(crate) fn default_menu(regions: &[bool; 4]) -> &'static str {
    match regions.iter().rposition(|region| *region) {
        Some(1) => "25000193",
        Some(2) => "112790",
        Some(3) => "114553",
        _ => "25000189",
    }
}

fn button_var(slot: usize) -> String {
    format!("$MENUARR[{}]", slot + 1)
}

fn slot_of(var: &str) -> Option<usize> {
    let number: usize = var
        .strip_prefix("$MENUARR[")?
        .strip_suffix(']')?
        .parse()
        .ok()?;
    number.checked_sub(1).filter(|slot| *slot < BUTTONS)
}

/// The shown menu (`$IBUILDMENUGUID`, `$G_LOADEDMENU`), page (`$VMENUPOS`),
/// selected object (`$LASTBUTTONPRESSED`) and mode (`$CMENUPOSITION`).
#[derive(Debug)]
pub(crate) struct MenuPanel {
    menu: String,
    entries: Vec<String>,
    scroll: usize,
    selected: Option<usize>,
    mode: InsertMode,
    /// "After" without a selection marks the first place. Not when the menu is
    /// only read again: that passes no mode, which means "replace" (67278).
    marks_first: bool,
    /// The mode the preview shows until the first action, when it is not the
    /// one of the button.
    previewed: Option<InsertMode>,
    hold: HoldScroll,
}

impl Default for MenuPanel {
    fn default() -> Self {
        Self {
            menu: String::new(),
            entries: Vec::new(),
            scroll: 0,
            selected: None,
            mode: InsertMode::After,
            marks_first: false,
            previewed: None,
            hold: HoldScroll::default(),
        }
    }
}

impl MenuPanel {
    /// A new object with the menus it stands in (51014, 51602): the list shows
    /// them, the preview the first one. Nothing is chosen in it yet: its
    /// `UPDATEMENUPREVIEW` gets no object to search for (67538).
    pub(crate) fn object_loaded(&mut self, host: &PanelHost<'_>, rows: &[MenuRow]) {
        show_rows(host.form, rows);
        host.form
            .set_checked("$CBUILDMENUMODE", SHOW_OBJECT.with(Cell::get));
        if let Some(first) = rows.first() {
            host.form.listview_select(LIST, 0);
            self.marks_first = false;
            self.mode = InsertMode::from_flag(first[5].trim().parse().unwrap_or(0));
            self.load(&host.icons(), &first[3], None);
            self.render(host);
        } else {
            self.reload(host);
        }
    }

    /// The start of the Public editor (73890): no row is chosen and the button
    /// says "after"; the preview marks the object itself in the menu that is
    /// shown, with the mode of the first row (67229).
    pub(crate) fn public_loaded(&mut self, host: &PanelHost<'_>, rows: &[MenuRow]) {
        let Some(first) = rows.first() else {
            return self.object_loaded(host, rows);
        };
        show_rows(host.form, rows);
        host.form
            .set_checked("$CBUILDMENUMODE", SHOW_OBJECT.with(Cell::get));
        self.marks_first = false;
        self.load(&host.icons(), default_menu(&[false; 4]), None);
        self.select(&first[4]);
        self.previewed = Some(InsertMode::from_flag(first[5].trim().parse().unwrap_or(2)));
        self.render(host);
    }

    /// Take over what a quick file put into the controls (`DEFLOAD`).
    pub(crate) fn restored(&mut self, host: &PanelHost<'_>) {
        self.previewed = None;
        let form = host.form;
        self.mode = InsertMode::from_flag(form.check_state("$CMENUPOSITION").into());
        SHOW_OBJECT.with(|show| show.set(form.is_checked("$CBUILDMENUMODE")));
        let last = form.text("$HLASTBUTTON");
        self.load(&host.icons(), &form.text("$IBUILDMENUGUID"), Some(&last));
        self.reload(host);
    }

    /// `UPDATEMENUPREVIEW()`: read the shown menu again and draw it.
    pub(crate) fn reload(&mut self, host: &PanelHost<'_>) {
        self.marks_first = false;
        if self.menu.is_empty() {
            self.menu = default_menu(&host.object.regions).to_owned();
        }
        let (menu, scroll) = (self.menu.clone(), self.scroll);
        let selected = self.selected_guid().map(str::to_owned);
        self.load(&host.icons(), &menu, selected.as_deref());
        self.scroll = scroll.min(self.last_page());
        self.render(host);
    }

    /// Show `menu`, selecting `search` when the menu contains it.
    fn load(&mut self, icons: &IconContext<'_>, menu: &str, search: Option<&str>) {
        self.menu = menu.trim().to_owned();
        self.entries = menu_entries(icons, &self.menu);
        self.selected = search.and_then(|guid| self.entries.iter().position(|entry| entry == guid));
        // MENUSHOWSELECTED (67176): a selection beyond the first page comes to
        // the middle of the buttons.
        self.scroll = match self.selected {
            Some(index) if index >= BUTTONS => (index - BUTTONS / 2).min(self.last_page()),
            _ => 0,
        };
    }

    fn last_page(&self) -> usize {
        self.entries.len().saturating_sub(BUTTONS)
    }

    fn scroll_by(&mut self, step: isize) {
        self.scroll = self
            .scroll
            .saturating_add_signed(step)
            .min(self.last_page());
    }

    /// Select a clicked object. The inserted object and an empty button leave
    /// the selection as it is.
    fn select(&mut self, guid: &str) {
        if let Some(position) = self.entries.iter().position(|entry| entry == guid) {
            self.selected = Some(position);
        }
    }

    /// A right click (52415). The tile that shows the building stands for the
    /// entry below it, also when the building has its own place in the menu.
    fn choose_tile(&mut self, slot: usize, guid: &str, shown: Option<&str>) {
        if shown.is_none() || self.page(shown).1 != Some(slot) {
            self.select(guid);
        }
    }

    fn selected_guid(&self) -> Option<&str> {
        self.selected
            .and_then(|index| self.entries.get(index))
            .map(String::as_str)
    }

    fn shown_mode(&self) -> InsertMode {
        self.previewed.unwrap_or(self.mode)
    }

    /// Nothing is selected and the object would go to the first place.
    fn is_first(&self) -> bool {
        self.selected.is_none() && self.marks_first && self.mode == InsertMode::After
    }

    /// Whether "Add" is possible (67369): something at or right of the first
    /// button is selected. The original also enables it for the first place,
    /// but adds no row then.
    fn can_add(&self) -> bool {
        match self.selected {
            Some(index) => index >= self.scroll,
            None => self.is_first() && self.scroll == 0,
        }
    }

    // Events ----------------------------------------------------------------

    /// Handle an event of the editor's window; `false` when it does not belong
    /// to the panel.
    pub(crate) fn event(&mut self, event: &UiEvent, host: &mut PanelHost<'_>) -> bool {
        const LVN_ITEMCHANGED: i32 = -101;
        const NM_CLICK: i32 = -2;
        const NM_DBLCLK: i32 = -3;
        match *event {
            UiEvent::Command { id, code, .. } => host
                .form
                .var_by_control_id(id)
                .is_some_and(|var| self.command(var, code, host)),
            UiEvent::Notify { id, code, .. } if host.form.var_by_control_id(id) == Some(LIST) => {
                match code as i32 {
                    LVN_ITEMCHANGED => self.row_changed(host),
                    NM_CLICK => self.row_clicked(host),
                    NM_DBLCLK => ask_fallback(host),
                    _ => {}
                }
                true
            }
            UiEvent::ContextMenu { target, .. } => {
                let slot = host.form.var_by_hwnd(target as HWND).and_then(slot_of);
                if let Some(slot) = slot {
                    self.context_menu(slot, host);
                }
                slot.is_some()
            }
            _ => false,
        }
    }

    /// `CHECKBUILDMENU` (67523); `false` when `var` is not part of the panel.
    pub(crate) fn command(&mut self, var: &str, code: u16, host: &mut PanelHost<'_>) -> bool {
        const BN_CLICKED: u16 = 0;
        const BN_DBLCLK: u16 = 5;
        if let Some(slot) = slot_of(var) {
            match code {
                BN_CLICKED => {
                    self.select(&host.form.text(&button_var(slot)));
                    self.redraw(host);
                }
                BN_DBLCLK => self.add(host),
                _ => {}
            }
            return true;
        }
        let arrow = match var {
            "$BTPREVMENU" => -1,
            "$BTNEXTMENU" => 1,
            _ => 0,
        };
        if arrow != 0 {
            // A picture reports the press; a quick second one as double click.
            if matches!(code, 0 | 1) {
                self.scroll_by(arrow);
                if self.hold.press(arrow) {
                    self.render_fast(host);
                } else {
                    self.redraw(host);
                }
            }
            return true;
        }
        let clicked = code == BN_CLICKED;
        match var {
            "$PICMENUMODE" | "$CMENUPOSITION" if clicked => {
                self.mode = self.mode.next();
                self.redraw(host);
            }
            "$CBUILDMENUMODE" if clicked => {
                SHOW_OBJECT.with(|show| show.set(host.form.is_checked(var)));
                self.redraw(host);
            }
            "$BTADDBUILDMENU" if clicked => self.add(host),
            "$BTREMOVEALLBUILDMENU" if clicked => host.form.listview_clear(LIST),
            "$BTREMOVEBUILDMENU" if clicked => {
                host.form.listview_delete_selected(LIST);
                if host.form.listview_count(LIST) > 0 {
                    host.form.listview_select(LIST, 0);
                }
            }
            "$BTBUILDMENU" if clicked => {
                let picked = pick_quick(
                    host.seam,
                    host.form.hwnd,
                    host.lang,
                    host.resources,
                    host.loaded.as_deref(),
                    host.texts,
                    &QuickRequest::new(HOST_MENU_FILTER, 4),
                );
                if let Some(menu) = picked.first() {
                    self.load(&host.icons(), menu, None);
                    self.redraw(host);
                }
            }
            "$BTREFRESHMENU" if clicked => {
                host.update_menus();
                self.reload(host);
            }
            "$BTSHOWIGNORE" if clicked => {
                if crate::windows::ignore_ui::ignore_mods(host.form.hwnd, host.lang, host.resources)
                {
                    self.reload(host);
                }
            }
            "$PICMENUMODE"
            | "$CMENUPOSITION"
            | "$CBUILDMENUMODE"
            | "$BTADDBUILDMENU"
            | "$BTREMOVEALLBUILDMENU"
            | "$BTREMOVEBUILDMENU"
            | "$BTBUILDMENU"
            | "$BTREFRESHMENU"
            | "$BTSHOWIGNORE" => {}
            _ => return false,
        }
        true
    }

    /// Call this in the editor's message loop: an arrow that is held down goes
    /// on scrolling (67541).
    pub(crate) fn tick(&mut self, host: &PanelHost<'_>) {
        match self.hold.poll() {
            HoldStep::Idle => {}
            HoldStep::Scroll(step) => {
                self.scroll_by(step);
                self.render_fast(host);
            }
            HoldStep::Released => self.redraw(host),
        }
    }

    /// The selection changed without a click, such as after "Remove": the menu
    /// of the row, with the mode and the position as they were (67527).
    fn row_changed(&mut self, host: &PanelHost<'_>) {
        let Some(index) = host.form.listview_selected(LIST) else {
            return;
        };
        let menu = list_row(host.form, index)[3].clone();
        if self.menu != menu {
            self.entries = menu_entries(&host.icons(), &menu);
            self.menu = menu;
            self.selected = self.selected.filter(|&index| index < self.entries.len());
            self.scroll = self.scroll.min(self.last_page());
            self.redraw(host);
        } else if !self.marks_first {
            self.redraw(host);
        }
    }

    /// A clicked row shows its menu, mode and position (71897).
    fn row_clicked(&mut self, host: &PanelHost<'_>) {
        if let Some(index) = host.form.listview_selected(LIST) {
            let row = list_row(host.form, index);
            let shown = self.menu == row[3]
                && self.selected_guid() == Some(&row[4])
                && self.mode.flag().to_string() == row[5];
            if !shown {
                self.show_row(host, &row);
            }
        }
    }

    fn show_row(&mut self, host: &PanelHost<'_>, row: &MenuRow) {
        self.previewed = None;
        self.mode = InsertMode::from_flag(row[5].trim().parse().unwrap_or(0));
        self.load(&host.icons(), &row[3], Some(&row[4]));
        self.render(host);
    }

    /// `$BTADDBUILDMENU` (67604): put the selected position into the list. A
    /// menu has at most one row.
    fn add(&mut self, host: &PanelHost<'_>) {
        let Some(row) = self.new_row(host.texts, host.lang) else {
            return;
        };
        let old = rows(host.form).iter().position(|old| old[3] == row[3]);
        if let Some(old) = old {
            host.form.listview_delete_row(LIST, old);
        }
        host.form.listview_add_row(LIST, &row);
        rows::column_correct(host.form);
    }

    fn new_row(&self, texts: &GameTexts, lang: Lang) -> Option<MenuRow> {
        let index = self.selected?;
        let position = self.entries.get(index)?;
        if self.menu.is_empty() || !texts.contains(position) {
            return None;
        }
        Some(row(&self.menu, position, self.mode, index + 1, texts, lang))
    }

    // Drawing ---------------------------------------------------------------

    /// Objects on the current page and the button that carries the marker.
    /// `current` is the inserted object, if it is shown.
    fn page(&self, current: Option<&str>) -> (Vec<Option<String>>, Option<usize>) {
        let mode = self.shown_mode();
        let marker = self.selected.and_then(|index| match mode {
            InsertMode::After => Some(index + 1),
            // Without the object the marker points to the button before the gap.
            InsertMode::Before if current.is_none() => index.checked_sub(1),
            _ => Some(index),
        });
        let marker = marker.or(self.is_first().then_some(0));
        let mut entries = self.entries.clone();
        if let (Some(marker), Some(current)) = (marker, current) {
            match mode {
                InsertMode::Replace => entries[marker] = current.to_owned(),
                _ => entries.insert(marker, current.to_owned()),
            }
        }
        let page = (0..BUTTONS)
            .map(|slot| entries.get(self.scroll + slot).cloned())
            .collect();
        let button = marker
            .and_then(|marker| marker.checked_sub(self.scroll))
            .filter(|slot| *slot < BUTTONS);
        (page, button)
    }

    /// Put the current page on the buttons; returns it with its marker.
    fn draw_page(&self, host: &PanelHost<'_>) -> (Vec<Option<String>>, Option<usize>) {
        let icons = host.icons();
        let current = Some(host.object.menu_guid())
            .filter(|guid| SHOW_OBJECT.with(Cell::get) && !guid.is_empty());
        let (page, marker) = self.page(current);
        for (slot, guid) in page.iter().enumerate() {
            let button = button_var(slot);
            match guid.as_deref() {
                None => host
                    .form
                    .set_image(&button, host.resources, "back_button48.bmp"),
                // 67391: the inserted object has the icon of the editor.
                Some(_) if current.is_some() && marker == Some(slot) => {
                    icons.set_icon_file(host.form, &button, &host.object.icon, MOD_BACKDROP);
                }
                Some(guid) => {
                    let backdrop = if is_mod(guid) {
                        MOD_BACKDROP
                    } else {
                        DEFAULT_BACKDROP
                    };
                    icons.set_pure_png(host.form, &button, guid, backdrop);
                }
            }
            host.form
                .set_text(&button, guid.as_deref().unwrap_or_default());
        }
        (page, marker)
    }

    /// `UPDATEMENUPREVIEWFAST` (67199): only the pictures, while an arrow is
    /// held down; the markers are hidden meanwhile (67542).
    fn render_fast(&self, host: &PanelHost<'_>) {
        for number in 1..=BUTTONS {
            for marker in [
                "PRODCHAINMARKERARR",
                "CONSTRUCTIONMARKERARR",
                "MENUMARKERARR",
            ] {
                host.form
                    .set_visible_var(&format!("${marker}[{number}]"), false);
            }
        }
        self.draw_page(host);
    }

    /// `UPDATEMENUPREVIEW` with the mode, after an action of the user.
    fn redraw(&mut self, host: &PanelHost<'_>) {
        self.previewed = None;
        self.marks_first = true;
        self.render(host);
    }

    /// `UPDATEMENUPREVIEW`: buttons, markers, arrows and mode controls.
    pub(crate) fn render(&self, host: &PanelHost<'_>) {
        let form = host.form;
        let icons = host.icons();
        let (page, marker) = self.draw_page(host);
        for (slot, guid) in page.iter().enumerate() {
            let number = slot + 1;
            let (template, tip) = match guid.as_deref() {
                Some(guid) => {
                    let template = template_of(&icons, guid);
                    let tip = object_tip(&host.texts.text_for_id(guid), &template, guid);
                    (template, tip)
                }
                None => Default::default(),
            };
            form.update_tip(&button_var(slot), &tip);
            for (var, visible) in [
                ("PRODCHAINMARKERARR", template == "ProductionChain"),
                ("CONSTRUCTIONMARKERARR", template == "ConstructionCategory"),
                // 67409: an empty button has no marker.
                ("MENUMARKERARR", marker == Some(slot) && guid.is_some()),
            ] {
                form.set_visible_var(&format!("${var}[{number}]"), visible);
            }
        }
        let arrow = |var: &str, name: &str, active: bool| {
            let file = format!("{name}{}.bmp", if active { "" } else { "_d" });
            form.set_image(var, host.resources, &file);
        };
        arrow("$BTPREVMENU", "bt_arr_left", self.scroll > 0);
        arrow(
            "$BTNEXTMENU",
            "bt_arr_right",
            self.scroll < self.last_page(),
        );
        icons.control_set_image(form, "$MOUSEPIC", "mb_right.png");
        icons.set_res_png(form, "$PICMENUMODE", mode_picture(self.shown_mode()));
        form.set_enabled_var("$BTADDBUILDMENU", self.can_add());
        form.set_text("$CMENUPOSITION", &mode_label(self.mode, host.lang));
        form.set_check_state("$CMENUPOSITION", self.mode.flag());
        form.set_text("$IBUILDMENUGUID", &self.menu);
        form.set_text("$BTBUILDMENU", &host.texts.text_for_id(&self.menu));
        form.update_tip("$BTBUILDMENU", &self.menu);
        form.set_text("$HLASTBUTTON", self.selected_guid().unwrap_or(""));
    }

    // Right-click menu ------------------------------------------------------

    fn context_menu(&mut self, slot: usize, host: &mut PanelHost<'_>) {
        let shown = SHOW_OBJECT.with(Cell::get).then(|| host.object.menu_guid());
        self.choose_tile(slot, &host.form.text(&button_var(slot)), shown);
        self.redraw(host);
        let command = self
            .show_context_menu(slot, host)
            .and_then(|id| host.form.menu_var_by_id(id));
        if let Some(command) = command {
            self.menu_command(command, host);
        }
    }

    /// Captions (52412), then the chosen command.
    fn show_context_menu(&self, slot: usize, host: &PanelHost<'_>) -> Option<u32> {
        let (form, texts, lang) = (host.form, &*host.texts, host.lang);
        let icons = host.icons();
        let layout = menu_layout(host.resources);
        let selected = self.selected_guid().unwrap_or("");
        let selected_name = texts.text_for_id(selected);
        let template = template_of(&icons, selected);
        let is_menu = matches!(
            template.as_str(),
            "ProductionChain" | "ConstructionCategory"
        );
        let gt = |text: &str| translate(lang, text);
        let set = |var: &str, text: &str, enabled: bool| {
            form.set_menu_item("$MBUILDMENUCONTEXT", var, text, enabled);
        };
        for (item, file) in INSERT_PICTURES {
            form.set_menu_picture(item, host.resources.res_file(file).as_deref());
        }
        if is_menu {
            let text = format!("{}\"{selected_name}\"", gt("Clone and edit menu object "));
            set("$M_BM_EDITMENU", &text, true);
            form.set_menu_picture("$M_BM_EDITMENU", icons.icon_file(selected).as_deref());
        } else {
            let text = gt("Cloning is available for menu entries only");
            set("$M_BM_EDITMENU", &text, false);
            form.set_menu_picture("$M_BM_EDITMENU", None);
        }
        if is_menu && buildmenu::is_custom_menu(&layout, selected).unwrap_or(false) {
            let text = format!("{} \"{selected_name}\"", gt("Unhook custom menu:"));
            set("$M_BM_DELCUSTOMMENU", &text, true);
        } else {
            let text = gt("You can only unhook custom menus");
            set("$M_BM_DELCUSTOMMENU", &text, false);
        }
        let mode = mode_label(self.mode, lang);
        for (var, kind) in [
            ("$M_BM_ADDSUBMENU", "as submenu, "),
            ("$M_BM_ADDPRODCHAIN", "as production chain, "),
        ] {
            let text = format!(
                "{}{}\" {}{mode} \"{selected_name}\"",
                gt("Insert \""),
                host.object.name,
                gt(kind)
            );
            set(var, &text, !selected.is_empty());
        }
        for (var, kind, none, some) in [
            (
                "$M_BM_SUBMENUS",
                CustomAssetKind::Menu,
                "Create a new submenu...",
                "Edit custom submenus...",
            ),
            (
                "$M_BM_PRODCHAINS",
                CustomAssetKind::Chain,
                "Create a new production chain...",
                "Edit custom production chains...",
            ),
        ] {
            let text = match custom_count(&layout, kind) {
                0 => gt(none),
                count => format!("{} {count} {}", gt(some), gt("available")),
            };
            set(var, &text, true);
        }
        form.show_menu_var("$MBUILDMENUCONTEXT", Some(&button_var(slot)))
    }

    /// `CHECKCUSTOMMENU` (71764): run a command of that menu. Afterwards the
    /// editor knows the changed menus and chains.
    pub(crate) fn menu_command(&mut self, command: &str, host: &mut PanelHost<'_>) {
        use CustomAssetKind::{Chain, Menu};
        let layout = menu_layout(host.resources);
        let selected = self.selected_guid().unwrap_or("");
        let object = &host.object;
        let open = |kind, force: Option<&str>| {
            let options = CustomWindowOptions {
                kind,
                host_menu: self.menu.clone(),
                host_item: selected.to_owned(),
                force_guid: force.map(str::to_owned),
                new: force.is_none() && custom_count(&layout, kind) == 0,
                current_guid: object.guid.clone(),
                current_name: object.name.clone(),
                current_icon: object.icon.clone(),
                chain: object.chain.clone(),
                fallback_position: self.selected.map_or(0, |index| index + 1),
                insert_mode: self.mode,
                triggers: object.triggers.clone(),
            };
            open_custom_window(host.icons(), host.allocator, host.form.hwnd, options)
        };
        let changed = match command {
            "$M_BM_ADDSUBMENU" => open(Menu, Some(&object.guid)),
            "$M_BM_ADDPRODCHAIN" => open(Chain, Some(&object.guid)),
            "$M_BM_EDITMENU" => match template_of(&host.icons(), selected).as_str() {
                "ProductionChain" => open(Chain, Some(selected)),
                "ConstructionCategory" => open(Menu, Some(selected)),
                _ => false,
            },
            "$M_BM_SUBMENUS" => open(Menu, None),
            "$M_BM_PRODCHAINS" => open(Chain, None),
            "$M_BM_DELCUSTOMMENU" => buildmenu::delete_custom_menu(&layout, &self.menu, selected)
                .is_ok_and(|report| report.chains_updated || report.menus_updated),
            _ => false,
        };
        if changed {
            if let Some(loaded) = host.loaded.as_deref_mut() {
                loaded.refresh_mods();
            }
            host.update_menus();
            self.reload(host);
        }
    }
}

/// Double click on a row (71878): the position in the menu that is used when
/// its object does not exist.
fn ask_fallback(host: &mut PanelHost<'_>) {
    let Some(index) = host.form.listview_selected(LIST) else {
        return;
    };
    let position = host.form.listview_cell(LIST, index, 6);
    let entered = ask_value(
        host.seam,
        host.form.hwnd,
        host.lang,
        host.resources,
        "Enter fallback position",
        &position,
        true,
    );
    if let Some(entered) = entered {
        host.form.listview_set_cell(LIST, index, 6, &entered);
    }
}

/// Number of the user's own menus or chains.
fn custom_count(layout: &BuildMenuLayout, kind: CustomAssetKind) -> usize {
    buildmenu::custom_assets(layout, kind).map_or(0, |list| list.len())
}

/// Repeated steps while a scroll arrow is held down, with the timing of the
/// build-menu window (78380–78440): one step at once, the next after half a
/// second, then faster and faster.
#[derive(Debug, Default)]
struct HoldScroll {
    /// Direction, start and last step.
    pressed: Option<(isize, Instant, Instant)>,
}

/// What [`HoldScroll::poll`] asks the window to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HoldStep {
    Idle,
    Scroll(isize),
    Released,
}

impl HoldScroll {
    /// Call this when an arrow is clicked and has scrolled one step; the click
    /// on a picture arrives while the button is still down. Returns whether
    /// it is held, so that quick drawing is enough until it is released.
    fn press(&mut self, direction: isize) -> bool {
        let now = Instant::now();
        self.pressed = left_button_down().then_some((direction, now, now));
        self.pressed.is_some()
    }

    /// Call this in the window's message loop.
    fn poll(&mut self) -> HoldStep {
        self.step(left_button_down(), Instant::now())
    }

    fn step(&mut self, down: bool, now: Instant) -> HoldStep {
        let Some((direction, start, last)) = self.pressed.as_mut() else {
            return HoldStep::Idle;
        };
        if !down {
            self.pressed = None;
            return HoldStep::Released;
        }
        let pause = match (now - *start).as_millis() {
            0..500 => return HoldStep::Idle,
            500..1000 => 100,
            1000..2000 => 10,
            _ => 0,
        };
        if now - *last < Duration::from_millis(pause) {
            return HoldStep::Idle;
        }
        *last = now;
        HoldStep::Scroll(*direction)
    }
}

fn left_button_down() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON};
    unsafe {
        let swapped = GetSystemMetrics(SM_SWAPBUTTON) != 0;
        GetAsyncKeyState(i32::from(if swapped { VK_RBUTTON } else { VK_LBUTTON })) < 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn panel(count: usize, selected: Option<usize>, mode: InsertMode) -> MenuPanel {
        MenuPanel {
            menu: "25000".to_owned(),
            entries: (1..=count).map(|guid| guid.to_string()).collect(),
            selected,
            mode,
            marks_first: true,
            ..Default::default()
        }
    }

    #[test]
    fn preview_places_the_object_by_mode() {
        let first = |mode| {
            let (page, marker) = panel(3, Some(1), mode).page(Some("99"));
            let text: Vec<String> = page.into_iter().flatten().collect();
            (text.join(","), marker)
        };
        assert_eq!(first(InsertMode::Before), ("1,99,2,3".to_owned(), Some(1)));
        assert_eq!(first(InsertMode::After), ("1,2,99,3".to_owned(), Some(2)));
        assert_eq!(first(InsertMode::Replace), ("1,99,3".to_owned(), Some(1)));
        // Without the object the marker shows the gap before the selection.
        let mut hidden = panel(3, Some(1), InsertMode::Before);
        assert_eq!(hidden.page(None).1, Some(0));
        hidden.selected = Some(0);
        assert_eq!(hidden.page(None).1, None);
        assert!(hidden.can_add());
        // "After" without a selection is the first place, else there is none.
        let (page, marker) = panel(3, None, InsertMode::After).page(Some("99"));
        assert_eq!((page[0].as_deref(), marker), (Some("99"), Some(0)));
        assert!(panel(3, None, InsertMode::After).can_add());
        let mut fresh = panel(3, None, InsertMode::After);
        fresh.marks_first = false;
        assert_eq!((fresh.page(Some("99")).1, fresh.can_add()), (None, false));
        let replaced = panel(3, None, InsertMode::Replace);
        assert_eq!(
            (replaced.page(Some("99")).1, replaced.can_add()),
            (None, false)
        );
        // The start of the Public editor: the object itself is marked, the
        // button already says "after".
        let mut start = panel(3, Some(1), InsertMode::After);
        start.previewed = Some(InsertMode::Replace);
        let (page, marker) = start.page(Some("2"));
        assert_eq!((page[1].as_deref(), marker), (Some("2"), Some(1)));
        assert_eq!(page.iter().flatten().count(), 3);
        assert!(start.can_add());
        // A right click on the building that stands in for "1" means "1",
        // though the building is also the second entry.
        let mut chosen = panel(3, Some(0), InsertMode::Replace);
        chosen.choose_tile(0, "2", Some("2"));
        assert_eq!(chosen.selected_guid(), Some("1"));
        chosen.choose_tile(2, "3", Some("2"));
        assert_eq!(chosen.selected_guid(), Some("3"));
        chosen.choose_tile(1, "2", None);
        assert_eq!(chosen.selected_guid(), Some("2"));
        // After the last entry.
        let (page, marker) = panel(3, Some(2), InsertMode::After).page(Some("99"));
        assert_eq!(page[3].as_deref(), Some("99"));
        assert_eq!(marker, Some(3));
    }

    #[test]
    fn scrolling_stays_on_full_pages() {
        let mut long = panel(20, None, InsertMode::Before);
        long.scroll_by(-1);
        assert_eq!(long.scroll, 0);
        long.scroll_by(50);
        assert_eq!(long.scroll, 5);
        let mut short = panel(3, None, InsertMode::Before);
        short.scroll_by(1);
        assert_eq!(short.scroll, 0);
    }

    #[test]
    fn holding_an_arrow_scrolls_faster_and_faster() {
        let mut hold = HoldScroll::default();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        assert_eq!(hold.step(true, at(0)), HoldStep::Idle);
        hold.pressed = Some((1, start, start));
        assert_eq!(hold.step(true, at(400)), HoldStep::Idle);
        assert_eq!(hold.step(true, at(500)), HoldStep::Scroll(1));
        assert_eq!(hold.step(true, at(550)), HoldStep::Idle);
        assert_eq!(hold.step(true, at(600)), HoldStep::Scroll(1));
        assert_eq!(hold.step(true, at(1010)), HoldStep::Scroll(1));
        assert_eq!(hold.step(true, at(1020)), HoldStep::Scroll(1));
        assert_eq!(hold.step(false, at(1030)), HoldStep::Released);
        assert_eq!(hold.step(false, at(1040)), HoldStep::Idle);
    }

    #[test]
    fn the_last_region_decides_the_default_menu() {
        assert_eq!(default_menu(&[true, false, false, true]), "114553");
        assert_eq!(default_menu(&[false; 4]), "25000189");
    }

    #[test]
    fn a_new_row_keeps_position_and_mode() {
        let texts = GameTexts::default();
        texts.insert("25000", "Farmers");
        texts.insert("2", "Fishery");
        let row = panel(3, Some(1), InsertMode::Replace)
            .new_row(&texts, Lang::English)
            .unwrap();
        assert_eq!(
            row,
            ["Farmers", "replace", "Fishery", "25000", "2", "2", "2"]
        );
        // 67626: an object without a name is no position.
        let unnamed = panel(3, Some(2), InsertMode::Replace);
        assert_eq!(unnamed.new_row(&texts, Lang::English), None);
    }
}
