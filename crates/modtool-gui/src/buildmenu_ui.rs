//! The windows for the user's own submenus (`CREATENEWMENU` 75666–76042, form
//! F58) and production chains (`CREATENEWPRODCHAIN` 76111–76494, form F59).
//! Both are saved in the mods `0Menus` and `0Chains`.
//!
//! The viewer `CREATEBUILDMENUGUI` (78249) has no counterpart: its menu entry
//! only exists while the script is not compiled (65898).

use std::collections::VecDeque;
use std::path::Path;

use modtool_anno::splitter::serialize_asset_xml;
use modtool_features::buildmenu::{
    self, AssetFiles, BuildMenuLayout, ChainMode, CustomAssetKind, IconTable, InsertMode,
    MENU_EDITOR_ENTRIES, NewMenuWrite, NewProdChainWrite, TierSlots,
};
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetCapture, GetKeyState, VK_CONTROL};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, HWND_BOTTOM, PostQuitMessage, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SetForegroundWindow, SetWindowPos, WindowFromPoint,
};

use crate::choice::{QuickChoice, QuickChoiceParams};
use crate::dialogs::{GetUserValueOptions, YesNoOptions, YesNoResult, get_user_value, yes_no};
use crate::form::translate;
use crate::form_data_extra;
use crate::guid_allocator::{GuidAllocator, free_guid_with_extra};
use crate::icon_ui::open_image_file_dialog;
use crate::infomsg_ui::InfoMsgOptions;
use crate::iteminfo_ui::resolve_icon_path;
use crate::loader::LoadedCatalog;
use crate::menu_panel::{add_custom_names, menu_layout};
use crate::native::{
    CreateOptions, ModalParentGuard, NativeForm, UiEvent, pump_modal_messages, test_popup_ms,
};
use crate::object_icon::{DEFAULT_BACKDROP, IconContext};
use crate::quickload::{QuickRequest, quick_load};
use crate::resources::Resources;
use crate::save_tools::{ExportTriggers, append_export_triggers};
use crate::texts::GameTexts;
use crate::trigger_state::TriggerState;

const LIST: &str = "$LNEWMENUS";
const NM_CLICK: u32 = (-2i32) as u32;
/// `$COL_MODCOLOR`, `$COL_BACKCOLOR`, `$COL_GREEN`, `$COL_BLUE`
const MOD_COLOR: u32 = 13_693_136;
const COLOR_BACK: u32 = 14_340_007;
const COLOR_GREEN: u32 = 65_280;
const COLOR_BLUE: u32 = 16_711_680;
/// Objects for `$BTMENUADD` and the parts of a chain.
const OBJECT_FILTER: &str = "_tFarmsAll;_tFarmsMODs;_tFactoriesAll;_tFactoriesMODs;\
    _tPublicAll;_tPublicMODs;_sShipsAll;_sShipsMODs";
/// Objects for a menu tile (75291).
const TILE_FILTER: &str = "_tFarmsAll;_tFarmsMODs;_tFactoriesAll;_lResidents;_tFactoriesMODs;\
    _tPublicAll;_tPublicMODs;_sShipsAll;_sShipsMODs";

/// Names, icons, GUIDs and object files for the build-menu windows.
pub struct BuildMenuContext<'a> {
    pub objects: IconContext<'a>,
    loaded: &'a LoadedCatalog,
    allocator: Option<&'a GuidAllocator>,
    pub(crate) layout: BuildMenuLayout,
    assets: AssetFiles,
    /// Names and icons given in these windows.
    names: GameTexts,
    pub(crate) icons: IconTable,
    given: Vec<u32>,
}

impl<'a> BuildMenuContext<'a> {
    /// `None` while the game's objects are still being read.
    pub fn new(objects: IconContext<'a>, allocator: Option<&'a GuidAllocator>) -> Option<Self> {
        Self::with_layout(objects, allocator, menu_layout(objects.resources))
    }

    pub fn with_layout(
        objects: IconContext<'a>,
        allocator: Option<&'a GuidAllocator>,
        layout: BuildMenuLayout,
    ) -> Option<Self> {
        let mut names = GameTexts::default();
        add_custom_names(&mut names, &layout, objects.lang);
        let given = CustomAssetKind::ALL
            .iter()
            .filter_map(|kind| buildmenu::custom_assets(&layout, *kind).ok())
            .flatten()
            .filter_map(|entry| entry.guid.parse().ok())
            .collect();
        Some(Self {
            loaded: objects.loaded?,
            allocator,
            assets: AssetFiles::new([layout.menu_mods_dir(), layout.chain_mods_dir()])
                .with_prefer_mods(true),
            layout,
            names,
            icons: IconTable::new(),
            given,
            objects,
        })
    }

    /// `TEXTFORID`
    pub fn text(&self, guid: &str) -> String {
        if self.names.contains(guid) {
            self.names.text_for_id(guid)
        } else {
            self.objects.texts.text_for_id(guid)
        }
    }

    /// `ICONFORID`: an `IconFilename` or a file; empty without one.
    pub fn icon(&self, guid: &str) -> String {
        self.icons
            .raw(guid)
            .map(str::to_owned)
            .or_else(|| self.objects.icon_name(guid))
            .or_else(|| self.assets.icon_filename(guid).ok().flatten())
            .unwrap_or_default()
    }

    /// Give a new object its name and icon (`$ODICTIONARY`, `$ODICTICONS`).
    pub fn set_object(&mut self, guid: &str, name: &str, icon: &str) {
        self.names.insert(guid, name);
        // The file is needed for the copy in the mod.
        let file = resolve_icon_path(self.objects.resources, icon).map_or_else(
            || icon.to_owned(),
            |file| file.to_string_lossy().into_owned(),
        );
        self.icons.insert(guid, file);
    }

    /// `GETFREEGUID` (57401)
    pub fn next_guid(&mut self) -> String {
        let guid = free_guid_with_extra(self.loaded, self.allocator, &self.given);
        self.given.extend(guid.parse::<u32>());
        guid
    }

    /// The object files, with `guid` in them if the game or a mod has it.
    pub fn object(&mut self, guid: &str) -> &AssetFiles {
        if self.assets.resolve(guid).is_none()
            && let Some(node) = self.loaded.index.first_node_for_guid(guid)
            && let Ok(asset) = serialize_asset_xml(&self.loaded.document, node)
        {
            self.assets.insert_object(guid, asset);
        }
        &self.assets
    }
}

/// Answers given in advance to the questions of a window (tests).
#[derive(Default)]
pub struct Answers(VecDeque<Option<String>>);

impl Answers {
    /// `None` cancels the question.
    pub fn push(&mut self, answer: Option<&str>) {
        self.0.push_back(answer.map(str::to_owned));
    }

    pub(crate) fn or_ask(&mut self, ask: impl FnOnce() -> Option<String>) -> Option<String> {
        self.0.pop_front().unwrap_or_else(ask)
    }

    /// `QUICKLOAD`; a prepared answer holds the GUIDs separated by `;`.
    pub(crate) fn pick(
        &mut self,
        parent: HWND,
        objects: &IconContext<'_>,
        request: &QuickRequest<'_>,
    ) -> Vec<String> {
        match self.0.pop_front() {
            Some(answer) => answer
                .iter()
                .flat_map(|guids| guids.split(';'))
                .map(str::to_owned)
                .collect(),
            None => quick_load(
                parent,
                objects.lang,
                objects.resources,
                objects.loaded,
                objects.texts,
                request,
            ),
        }
    }
}

/// What the windows take from the editor.
pub struct CustomWindowOptions {
    pub kind: CustomAssetKind,
    /// `$HOSTMENU`, `$HOSTITEM`: menu and object selected in the preview.
    pub host_menu: String,
    pub host_item: String,
    /// `$FORCEGUID`: start with this object.
    pub force_guid: Option<String>,
    /// `$NEW`: there are no own menus or chains yet.
    pub new: bool,
    /// `$IGUID`, `$INAME`, `$CURRENTICON`
    pub current_guid: String,
    pub current_name: String,
    pub current_icon: String,
    /// `$LBFRESHPRODCHAIN` of the Factory editor.
    pub chain: Option<String>,
    /// `$G_MENUBUTTONSTART + $LASTBUTTONPRESSED`
    pub fallback_position: usize,
    /// `$CMENUPOSITION`
    pub insert_mode: InsertMode,
    /// The editor's trigger settings also unlock a new chain (54791).
    pub triggers: TriggerState,
}

/// Open the window for own menus or chains. Returns whether the build menus
/// have to be made again.
pub(crate) fn open_custom_window(
    objects: IconContext<'_>,
    allocator: Option<&GuidAllocator>,
    parent: HWND,
    options: CustomWindowOptions,
) -> bool {
    let Some(context) = BuildMenuContext::new(objects, allocator) else {
        return false;
    };
    match CustomWindow::open(context, parent, options) {
        Ok(Some(mut window)) => {
            window.run(parent);
            window.changed
        }
        Ok(None) => {
            let text = translate(objects.lang, "Export mod first.");
            show_message(parent, objects.resources, "ModTool", &text, 0, COLOR_BACK);
            false
        }
        Err(error) => {
            eprintln!("warning: {error}");
            false
        }
    }
}

/// `SHOWINFOMSG($HEADER, $TEXT, $CLOSE, $COLOR)`; 0 ms waits for OK.
fn show_message(
    parent: HWND,
    resources: &Resources,
    header: &str,
    text: &str,
    ms: u32,
    color: u32,
) {
    let options = InfoMsgOptions {
        header: header.to_owned(),
        text: text.to_owned(),
        close_ms: match ms {
            0 => test_popup_ms().unwrap_or(0),
            _ => ms,
        },
        color,
        parent: Some(parent),
        ..Default::default()
    };
    crate::dialogs::run_info_msg(parent, &options, resources);
}

/// The form in the middle of the editor, still hidden.
fn create_form(id: &str, parent: HWND, objects: &IconContext<'_>) -> Result<NativeForm, String> {
    let spec = form_data_extra::form(id).ok_or_else(|| format!("{id} form is missing"))?;
    let window = &spec.window;
    let options = CreateOptions {
        owner: Some(parent),
        hidden: true,
        owner_offset: Some(((1600 - window.width) / 2, (692 - window.height) / 2)),
        ..Default::default()
    };
    NativeForm::create(
        window,
        spec.controls,
        spec.menus,
        objects.resources,
        objects.lang,
        options,
    )
}

/// Control name of menu tile `number` (1-based).
pub fn tile_button(number: usize) -> String {
    format!("F58-I{:04}", 24 + number)
}

fn tile_number(name: &str) -> Option<usize> {
    let number: usize = name.strip_prefix("F58-I")?.parse().ok()?;
    let number = number.checked_sub(24)?;
    (1..=MENU_EDITOR_ENTRIES)
        .contains(&number)
        .then_some(number)
}

fn ctrl_down() -> bool {
    unsafe { GetKeyState(i32::from(VK_CONTROL)) < 0 }
}

pub struct CustomWindow<'a> {
    pub form: NativeForm,
    context: BuildMenuContext<'a>,
    options: CustomWindowOptions,
    /// `$CGUID` with its name and icon.
    guid: String,
    name: String,
    icon: String,
    /// `$MENUBTN` of a menu
    tiles: Vec<String>,
    /// `$TIER0` to `$TIER3` of a chain
    tiers: TierSlots,
    /// The tile on which the mouse button went down.
    pressed: Option<usize>,
    /// `$HASCHANGED`
    changed: bool,
    finished: bool,
    pub answers: Answers,
}

impl<'a> CustomWindow<'a> {
    /// `None` when the object to start with was not exported yet.
    pub fn open(
        context: BuildMenuContext<'a>,
        parent: HWND,
        options: CustomWindowOptions,
    ) -> Result<Option<Self>, String> {
        buildmenu::create_custom_mod(&context.layout, options.kind)
            .map_err(|error| error.to_string())?;
        let id = match options.kind {
            CustomAssetKind::Menu => "F58",
            CustomAssetKind::Chain => "F59",
        };
        let mut window = Self {
            form: create_form(id, parent, &context.objects)?,
            context,
            options,
            guid: String::new(),
            name: String::new(),
            icon: String::new(),
            tiles: vec![String::new(); MENU_EDITOR_ENTRIES],
            tiers: TierSlots::default(),
            pressed: None,
            changed: false,
            finished: false,
            answers: Answers::default(),
        };
        window.prepare(id);
        if window.options.new {
            window.name = window.gt("New menu");
            window.icon = window.default_icon();
            let item = window.options.host_item.clone();
            let mode = buildmenu::get_prodchain_mode(window.context.object(&item), &item);
            window.tiers = TierSlots::new(mode.unwrap_or(ChainMode::Binary));
        } else if !window.load_start() {
            return Ok(None);
        }
        window.fill_list();
        if window.options.force_guid.is_none() {
            window.form.listview_select(LIST, 0);
            window.row_chosen();
        }
        // The shown object is the start of a new one (75874).
        window.guid = window.context.next_guid();
        window.draw();
        Ok(Some(window))
    }

    pub fn guid(&self) -> &str {
        &self.guid
    }

    pub fn tiles(&self) -> &[String] {
        &self.tiles
    }

    pub fn tiers(&self) -> &TierSlots {
        &self.tiers
    }

    /// Whether the build menus have to be made again.
    pub fn changed(&self) -> bool {
        self.changed
    }

    fn gt(&self, text: &str) -> String {
        translate(self.context.objects.lang, text)
    }

    /// Pictures and list columns that never change.
    fn prepare(&self, id: &str) {
        // The source creates name and GUID in two branches; one is used.
        for number in [15, 16] {
            self.form.set_visible(&format!("{id}-I{number:04}"), false);
        }
        let objects = &self.context.objects;
        objects.control_set_image(&self.form, "$P1", "mb_left.png");
        objects.control_set_image(&self.form, "$P2", "mb_right.png");
        self.form.listview_set_column_width(LIST, 0, 200);
        self.form.listview_set_column_width(LIST, 1, 100);
        // The picture of the tree is behind its buttons.
        if let Some(back) = self.form.hwnd_by_var("$BMPBACK") {
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            unsafe { SetWindowPos(back, HWND_BOTTOM, 0, 0, 0, 0, flags) };
        }
    }

    /// The object of the editor or of the preview (75757, 76236–76262).
    fn load_start(&mut self) -> bool {
        let current = self.options.current_guid.clone();
        let object = self.options.force_guid.clone().unwrap_or(current.clone());
        let is_chain = self.options.kind == CustomAssetKind::Chain;
        let mut found = match (&self.options.force_guid, self.options.chain.clone()) {
            (None, Some(chain)) if is_chain => self.load(&chain),
            _ => self.load(&object),
        };
        if !found && is_chain && self.options.force_guid.is_none() {
            self.load(&current);
            found = true;
        }
        // An object that is not a menu or chain becomes its first entry.
        if self.tiles[0].is_empty() {
            self.tiles[0] = object.clone();
        }
        if self.tiers.tier0.is_empty() {
            self.tiers.tier0 = object;
        }
        if self.name.is_empty() {
            self.name = self.options.current_name.clone();
            self.icon = self.options.current_icon.clone();
        }
        found
    }

    /// `NEWMENUBTN_LOAD` (75315) / `NEWPRODCHAIN_LOAD` (75354)
    fn load(&mut self, guid: &str) -> bool {
        let objects = self.context.object(guid);
        let found = match self.options.kind {
            CustomAssetKind::Menu => buildmenu::new_menu_btn_load(objects, guid, &mut self.tiles)
                .is_ok_and(|menu| menu.loaded_guid.is_some()),
            CustomAssetKind::Chain => match buildmenu::new_prodchain_load(objects, guid) {
                Ok(chain) if chain.loaded_guid.is_some() => {
                    self.tiers = chain.slots;
                    true
                }
                _ => false,
            },
        };
        if found {
            self.guid = guid.to_owned();
            self.name = self.context.text(guid);
            self.icon = self.context.icon(guid);
        }
        found
    }

    /// `NEWMENU_GETMODS` (76548) / `NEWPRODCHAINS_GETMODS` (76644)
    fn fill_list(&self) {
        let entries =
            buildmenu::custom_assets(&self.context.layout, self.options.kind).unwrap_or_default();
        self.form.listview_clear(LIST);
        for entry in &entries {
            let folder = self.options.kind.folder().to_owned();
            let row = [self.context.text(&entry.guid), entry.guid.clone(), folder];
            self.form.listview_add_row(LIST, &row);
        }
        // The list sorts its rows, so they get their colour afterwards.
        for row in 0..entries.len() {
            let guid = self.form.listview_cell(LIST, row, 1);
            if entries.iter().any(|entry| entry.used && entry.guid == guid) {
                self.form.listview_set_row_color(LIST, row, MOD_COLOR);
            }
        }
        self.enable_buttons();
    }

    /// GUIDs of the selected rows.
    fn selected(&self) -> Vec<String> {
        let rows = self.form.listview_selected_rows(LIST);
        let guid = |row| self.form.listview_cell(LIST, row, 1);
        rows.into_iter().map(guid).collect()
    }

    fn hosts(&self, guid: &str) -> Vec<String> {
        let file = self.context.layout.custom_assets_path(self.options.kind);
        buildmenu::host_menus(&file, guid).unwrap_or_default()
    }

    /// Buttons for the selected row (75817–75838).
    fn enable_buttons(&self) {
        let selected = self.selected();
        let used = selected
            .first()
            .is_some_and(|guid| !self.hosts(guid).is_empty());
        for (var, picture, enabled) in [
            ("$BTMENUDEL", "bt_delete", !selected.is_empty()),
            ("$BTMENUUNHOOK", "bt_unhook", !selected.is_empty()),
            ("$BTMENUSAVE", "bt_save", used),
        ] {
            let file = format!("{picture}{}.bmp", if enabled { "" } else { "_d" });
            self.form
                .set_image(var, self.context.objects.resources, &file);
            self.form.set_enabled_var(var, enabled);
        }
    }

    fn row_chosen(&mut self) {
        self.enable_buttons();
        if let Some(guid) = self.selected().first()
            && self.load(guid)
        {
            self.draw();
        }
    }

    // -- Drawing ------------------------------------------------------------

    fn draw(&self) {
        self.draw_head();
        match self.options.kind {
            CustomAssetKind::Menu => self.draw_tiles(),
            CustomAssetKind::Chain => self.draw_tiers(),
        }
    }

    /// Name, GUID and icon.
    fn draw_head(&self) {
        self.form.set_text("$IMENUNAME", &self.name);
        self.form.set_text("$BTMENUGUID", &self.guid);
        self.form.set_bk_color_var("$BTMENUGUID", Some(MOD_COLOR));
        let objects = &self.context.objects;
        objects.set_icon_file(&self.form, "$BTMENUICON", &self.icon, DEFAULT_BACKDROP);
        self.draw_tip("$BTMENUICON", &self.name, &self.guid);
    }

    /// Tooltip of `GUICTRLPUREPNG` (49280)
    fn draw_tip(&self, button: &str, name: &str, guid: &str) {
        let tip = if guid.is_empty() {
            String::new()
        } else {
            format!("Name: {name}\r\nGUID: {guid}\r\n")
        };
        self.form.update_tip(button, &tip);
    }

    fn draw_object(&self, button: &str, guid: &str) {
        let objects = &self.context.objects;
        if guid.is_empty() {
            objects.set_res_png(&self.form, button, "bt_default48.bmp");
        } else {
            let icon = self.context.icon(guid);
            objects.set_icon_file(&self.form, button, &icon, DEFAULT_BACKDROP);
        }
        self.draw_tip(button, &self.context.text(guid), guid);
    }

    /// `NEWMENUUPDATE` (75206)
    fn draw_tiles(&self) {
        for (index, guid) in self.tiles.iter().enumerate() {
            self.draw_object(&tile_button(index + 1), guid);
        }
    }

    /// `PRODCHAINSWITCHMODE` (76043) and `NEWPRODCHAINUPDATE` (75216)
    fn draw_tiers(&self) {
        let tiers = &self.tiers;
        // Position of the first button, distance and size.
        let (picture, places) = match tiers.mode {
            ChainMode::Binary => (
                "back_chain.bmp",
                [
                    (337, 200, 0, 96),
                    (257, 152, 128, 64),
                    (193, 128, 64, 48),
                    (145, 120, 32, 32),
                ],
            ),
            ChainMode::Ternary => (
                "back_chain2.bmp",
                [
                    (337, 200, 0, 96),
                    (257, 144, 80, 48),
                    (185, 132, 40, 32),
                    (145, 120, 32, 32),
                ],
            ),
        };
        let objects = [
            std::slice::from_ref(&tiers.tier0),
            tiers.tier1_active(),
            tiers.tier2_active(),
            tiers.tier3_active(),
        ];
        for (tier, ((x, y, step, size), objects)) in places.into_iter().zip(objects).enumerate() {
            for index in 0..8 {
                let button = format!("$TIER{tier}[{}]", index + 1);
                let object = objects.get(index);
                self.form.set_visible_var(&button, object.is_some());
                if let Some(object) = object
                    && let Some(hwnd) = self.form.hwnd_by_var(&button)
                {
                    self.form
                        .set_rect(hwnd, x, y + step * index as i32, size, size);
                    self.draw_object(&button, object);
                }
            }
        }
        self.form
            .set_image("$BMPBACK", self.context.objects.resources, picture);
    }

    // -- Mouse --------------------------------------------------------------

    /// The object of tier button `$TIERn[m]`.
    fn tier_slot(&mut self, button: &str) -> Option<&mut String> {
        let (tier, number) = button
            .strip_prefix("$TIER")?
            .strip_suffix(']')?
            .split_once('[')?;
        let index = number.parse::<usize>().ok()?.checked_sub(1)?;
        match tier {
            "0" => Some(&mut self.tiers.tier0),
            "1" => self.tiers.tier1.get_mut(index),
            "2" => self.tiers.tier2.get_mut(index),
            _ => self.tiers.tier3.get_mut(index),
        }
    }

    /// Right click or Ctrl+click: remove the object of a tile or tier.
    pub fn remove_object(&mut self, button: &str) {
        if let Some(tile) = tile_number(button) {
            buildmenu::new_menu_btn_delete(&mut self.tiles, tile);
            self.draw_tiles();
        } else if let Some(slot) = self.tier_slot(button) {
            slot.clear();
            self.draw_tiers();
        }
    }

    /// Drag a tile to another one.
    pub fn move_tile(&mut self, from: usize, to: usize) {
        if buildmenu::new_menu_btn_move(&mut self.tiles, from, to) {
            self.draw_tiles();
        }
    }

    /// Put a chosen object on a tile or tier.
    fn choose_object(&mut self, button: &str) {
        if let Some(tile) = tile_number(button) {
            if let Some(guid) = self.pick(&QuickRequest::new(TILE_FILTER, 1)).first() {
                buildmenu::new_menu_btn_insert(&mut self.tiles, tile, guid);
                self.draw_tiles();
            }
        } else if self.tier_slot(button).is_some()
            && let Some(guid) = self.pick(&QuickRequest::new(OBJECT_FILTER, 1)).pop()
            && let Some(slot) = self.tier_slot(button)
        {
            *slot = guid;
            self.draw_tiers();
        }
    }

    /// The tile under `hwnd`.
    fn tile_at(&self, hwnd: HWND) -> Option<usize> {
        (1..=MENU_EDITOR_ENTRIES)
            .find(|number| self.form.hwnd_by_var(&tile_button(*number)) == Some(hwnd))
    }

    // -- Buttons ------------------------------------------------------------

    pub fn click(&mut self, button: &str) {
        self.pressed = None;
        match button {
            "$IMENUNAME" => {
                let name = self.name.clone();
                if let Some(name) = self.ask("Menu Name", &name, false) {
                    self.name = name;
                    self.draw_head();
                }
            }
            "$BTMENUGUID" => {
                self.guid = self.context.next_guid();
                self.draw_head();
            }
            "$BTMENUICON" => self.choose_icon(),
            "$BTMENUADD" => {
                let chosen = self.pick(&QuickRequest::new(OBJECT_FILTER, 1).multi());
                let free = self.tiles.iter_mut().skip_while(|tile| !tile.is_empty());
                for (tile, guid) in free.zip(chosen) {
                    *tile = guid;
                }
                self.draw_tiles();
            }
            "$BTSAVE" => {
                if self.write(false) {
                    self.fill_list();
                    self.message("Success.", 500, COLOR_BACK);
                }
            }
            "$BTINSERT" => {
                let host = self.options.host_menu.clone();
                self.unhook(&self.guid, &host);
                if self.write(true) {
                    self.changed = true;
                    self.finished = true;
                }
            }
            "$BTMENUDEL" => self.delete_selected(),
            "$BTMENUUNHOOK" => self.unhook_selected(),
            "$BTMENUSAVE" => self.export_selected(),
            "$BTMENUKILL" => self.delete_all(),
            "$BTCLOSE" => self.finished = true,
            _ if ctrl_down() => self.remove_object(button),
            _ => self.choose_object(button),
        }
    }

    fn pick(&mut self, request: &QuickRequest<'_>) -> Vec<String> {
        self.answers
            .pick(self.form.hwnd, &self.context.objects, request)
    }

    /// `GETUSERVALUE`; `None` for no text.
    fn ask(&mut self, info: &str, default: &str, clean: bool) -> Option<String> {
        let IconContext {
            resources, lang, ..
        } = self.context.objects;
        let parent = self.form.hwnd;
        let options = GetUserValueOptions {
            info,
            default,
            clean,
            ..Default::default()
        };
        self.answers
            .or_ask(|| {
                let value = get_user_value(parent, lang, resources, &options)?;
                value.single().map(str::to_owned)
            })
            .filter(|text| !text.is_empty())
    }

    fn message(&self, text: &str, ms: u32, color: u32) {
        let resources = self.context.objects.resources;
        show_message(self.form.hwnd, resources, "", &self.gt(text), ms, color);
    }

    /// `icon_item.png`, copied to where the pictures of the mods are: an icon
    /// has to be below `modgraphics` to get into the mod.
    fn default_icon(&self) -> String {
        let resources = self.context.objects.resources;
        let icon = resources
            .res_file("icon_item.png")
            .and_then(|file| self.copy_icon(&file));
        icon.unwrap_or_default()
    }

    fn copy_icon(&self, source: &Path) -> Option<String> {
        let modgraphics = self.context.layout.modgraphics_dir();
        let folder = modgraphics.join(r"data\modgraphics\icons");
        let icon = folder.join(source.file_name()?);
        if icon != source {
            let copied = std::fs::create_dir_all(&folder)
                .and_then(|()| std::fs::copy(source, &icon).map(|_| ()));
            if let Err(error) = copied {
                eprintln!("warning: {}: {error}", icon.display());
                return None;
            }
        }
        Some(icon.to_string_lossy().into_owned())
    }

    /// `$BTMENUICON` (75958)
    fn choose_icon(&mut self) {
        let modgraphics = self.context.layout.modgraphics_dir();
        let parent = self.form.hwnd;
        let file = self.answers.or_ask(|| {
            let folder = modgraphics.join(r"data\ui\2kimages\main\3dicons");
            let filter = "PNG images (*.png)\0*.png\0\0";
            open_image_file_dialog(parent, &folder, "Choose image", filter)
                .map(|file| file.to_string_lossy().into_owned())
        });
        if let Some(icon) = file.and_then(|file| self.copy_icon(Path::new(&file))) {
            self.icon = icon;
            self.draw_head();
        }
    }

    /// `NEWMENUWRITEFILE` (76495) / `NEWPRODCHAINWRITEFILE` (76518)
    fn write(&mut self, insert: bool) -> bool {
        self.context.set_object(&self.guid, &self.name, &self.icon);
        let options = &self.options;
        let insert_menu = insert.then_some(options.host_menu.as_str());
        let layout = &self.context.layout;
        let icons = &self.context.icons;
        let written = match options.kind {
            CustomAssetKind::Menu => {
                let menu = NewMenuWrite {
                    id: &self.guid,
                    name: &self.name,
                    insert_menu,
                    position_id: &options.host_item,
                    fallback_position: options.fallback_position as i64,
                    insert_mode: options.insert_mode,
                    items: &self.tiles,
                };
                buildmenu::new_menu_write_file(layout, &menu, icons).map(|done| done.t_all_written)
            }
            CustomAssetKind::Chain => {
                let triggers = self.trigger_modops();
                let chain = NewProdChainWrite {
                    id: &self.guid,
                    name: &self.name,
                    insert_menu,
                    position_id: &options.host_item,
                    fallback_position: options.fallback_position as i64,
                    insert_mode: options.insert_mode,
                    slots: &self.tiers,
                    triggers_xml: triggers.as_deref(),
                };
                buildmenu::new_prodchain_write_file(layout, &chain, icons)
                    .map(|done| done.t_all_written)
            }
        };
        written.unwrap_or_else(|error| {
            crate::native::message_box(self.form.hwnd, &error.to_string(), "ModTool", 0x10);
            false
        })
    }

    /// `OUTPUTTRIGGERS($APPTEMP & "temp_trigger.xml", $ID, "")` (76532)
    fn trigger_modops(&self) -> Option<String> {
        let IconContext {
            loaded,
            resources,
            texts,
            ..
        } = self.context.objects;
        let texts = texts.clone();
        texts.insert(&self.guid, &self.name);
        let triggers = ExportTriggers {
            guid: &self.guid,
            extra_guids: &[],
            state: &self.options.triggers,
            chain_guid: None,
            reset: false,
        };
        match append_export_triggers("<ModOps></ModOps>", &triggers, &texts, loaded, resources) {
            Ok((modops, ..)) => Some(modops),
            Err(error) => {
                eprintln!("warning: {error}");
                None
            }
        }
    }

    /// Take `guid` out of `host`; returns whether it was there.
    fn unhook(&self, guid: &str, host: &str) -> bool {
        let file = self.context.layout.custom_assets_path(self.options.kind);
        buildmenu::unhook_menu(&file, guid, Some(host)).is_ok_and(|report| report.changed)
    }

    /// `$BTMENUUNHOOK` (75926 / 76416)
    fn unhook_selected(&mut self) {
        let mut unhooked = false;
        for guid in self.selected() {
            let hosts = self.hosts(&guid);
            if hosts.is_empty() {
                self.message("This submenu is currently not in use", 0, COLOR_BLUE);
                continue;
            }
            let chosen = self.choose_hosts(&hosts);
            for host in chosen.iter().flat_map(|hosts| hosts.split('|')) {
                unhooked |= self.unhook(&guid, host);
            }
        }
        if unhooked {
            self.fill_list();
            self.changed = true;
            let text = match self.options.kind {
                CustomAssetKind::Menu => "Sub menu unhooked from menus.",
                CustomAssetKind::Chain => "Production chain unhooked from menus.",
            };
            self.message(text, 1000, COLOR_GREEN);
        }
    }

    /// `QUICKCHOICE` of `UNHOOKMENU` (75612)
    fn choose_hosts(&mut self, hosts: &[String]) -> Option<String> {
        let IconContext {
            resources,
            texts,
            lang,
            ..
        } = self.context.objects;
        let parent = self.form.hwnd;
        self.answers.or_ask(|| {
            let params = QuickChoiceParams {
                parent,
                lang,
                title0: "Remove from these menus",
                title1: &translate(lang, "Choose"),
                choices: hosts,
                numsel: 9999,
                checkboxes: 1,
                width: 400,
                height: 300,
                sort: true,
                single: 0,
                show_regions: false,
                region_of: None,
                texts,
            };
            QuickChoice::open(params, resources).ok()?.run(parent)
        })
    }

    /// `$BTMENUDEL` (75941 / 76385)
    fn delete_selected(&mut self) {
        let selected = self.selected();
        if selected.is_empty() {
            return;
        }
        for guid in &selected {
            let deleted =
                buildmenu::delete_custom_asset(&self.context.layout, self.options.kind, guid);
            if let Err(error) = deleted {
                eprintln!("warning: {error}");
            }
        }
        self.form.listview_delete_selected(LIST);
        self.enable_buttons();
        self.changed = true;
    }

    /// `$BTMENUSAVE` (75891 / 76358): copy the selected objects into a mod.
    fn export_selected(&mut self) {
        let suffix = match self.options.kind {
            CustomAssetKind::Menu => "Menu",
            CustomAssetKind::Chain => "ProdChain",
        };
        let name = format!("{} {suffix}", self.name);
        let Some(name) = self.ask(&self.gt("Mod name"), &name, true) else {
            return;
        };
        let guids = self.selected();
        let layout = &self.context.layout;
        match buildmenu::export_custom_assets(layout, self.options.kind, &guids, &name) {
            Ok(_) => self.message("Success.", 800, COLOR_GREEN),
            Err(error) => {
                crate::native::message_box(self.form.hwnd, &error.to_string(), "ModTool", 0x10);
            }
        }
    }

    /// `$BTMENUKILL` (75917 / 76407)
    fn delete_all(&mut self) {
        let IconContext {
            resources, lang, ..
        } = self.context.objects;
        let text = self.gt(match self.options.kind {
            CustomAssetKind::Menu => "Really delete ALL custom submenus?",
            CustomAssetKind::Chain => "Really delete ALL custom production chains?",
        });
        let parent = self.form.hwnd;
        let answer = self.answers.or_ask(|| {
            let options = YesNoOptions {
                text: &text,
                ..Default::default()
            };
            (yes_no(parent, lang, resources, &options) == YesNoResult::Yes).then(String::new)
        });
        if answer.is_none() {
            return;
        }
        let deleted = buildmenu::remove_all_custom_assets(&self.context.layout, self.options.kind);
        if let Err(error) = deleted {
            eprintln!("warning: {error}");
        }
        self.changed = true;
        self.finished = true;
    }

    // -- Window -------------------------------------------------------------

    /// Show the window and wait until it is finished. Esc and Alt+F4 do
    /// nothing, like in the original's loop.
    fn run(&mut self, parent: HWND) {
        let guard = ModalParentGuard::disable(parent);
        self.form.show();
        self.form.foreground();
        while !self.finished {
            let (keep_going, events) = pump_modal_messages(self.form.hwnd, &[], 15);
            for event in events {
                self.handle_event(event);
                if self.finished {
                    break;
                }
            }
            if !keep_going {
                unsafe { PostQuitMessage(0) };
                break;
            }
            self.find_dragged_tile();
        }
        // The parent has to be enabled before this window disappears.
        drop(guard);
        self.form.hide();
        unsafe { SetForegroundWindow(parent) };
    }

    fn handle_event(&mut self, event: UiEvent) {
        if event.window() != self.form.hwnd as isize {
            return;
        }
        let name = |var: &'static str, instance: &'static str| {
            if var.is_empty() { instance } else { var }
        };
        match event {
            UiEvent::Command { id, code: 0, .. } => {
                if let Some(var) = self.form.var_by_control_id(id)
                    && let Some(instance) = self.form.instance_by_control_id(id)
                {
                    self.click(name(var, instance));
                }
            }
            UiEvent::ContextMenu { target, .. } => {
                let target = target as HWND;
                if let Some(tile) = self.tile_at(target) {
                    self.remove_object(&tile_button(tile));
                } else if let Some(var) = self.form.var_by_hwnd(target) {
                    self.remove_object(var);
                }
            }
            UiEvent::Notify {
                id, code: NM_CLICK, ..
            } if self.form.var_by_control_id(id) == Some(LIST) => self.row_chosen(),
            _ => {}
        }
    }

    /// A tile that was pressed and released over another one was dragged
    /// (75853–75872).
    fn find_dragged_tile(&mut self) {
        let holder = unsafe { GetCapture() };
        if !holder.is_null() {
            self.pressed = self.tile_at(holder);
            return;
        }
        let Some(from) = self.pressed.take() else {
            return;
        };
        let mut pointer = POINT { x: 0, y: 0 };
        let target = unsafe {
            GetCursorPos(&mut pointer);
            WindowFromPoint(pointer)
        };
        match self.tile_at(target) {
            Some(to) if ctrl_down() => self.remove_object(&tile_button(to)),
            Some(to) if to != from => self.move_tile(from, to),
            _ => {}
        }
    }
}
