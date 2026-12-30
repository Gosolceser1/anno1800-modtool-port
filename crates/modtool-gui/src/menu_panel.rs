//! Build-menu panel of the Farm, Factory and Public editors: the 15-button
//! menu preview, the rows of `$LBUILDMENULIST` (`CHECKBUILDMENU` 67523–67689,
//! `UPDATEMENUPREVIEW` 67215–67414, `MENUSUSING` / `GETPRODCHAIN`
//! 47548–47623) and its right-click menu (`GUIHANDLERCLICK` 52412–52500,
//! `CHECKCUSTOMMENU` 71764–71795).
//!
//! The shown menus come from the merged database that `UPDATEBUILDMENUS`
//! writes; the loaded `assets.xml` is the fallback.

use std::path::Path;
use std::time::{Duration, Instant};

use modtool_core::asset_xml::Document;
use modtool_features::buildmenu::{
    self, BuildMenuLayout, CustomAssetKind, InsertMode, UpdateBuildMenusOptions,
};
use modtool_features::settings::Settings;

use crate::custommenu_ui::{CustomWindowOptions, open_custom_window};
use crate::form::{Lang, translate};
use crate::loader::LoadedCatalog;
use crate::native::NativeForm;
use crate::object_icon::{DEFAULT_BACKDROP, IconContext, MOD_BACKDROP};
use crate::product::{GuidAllocator, MOD_GUID_BASE, TriggerState};
use crate::resources::Resources;
use crate::texts::GameTexts;

/// Buttons on one preview page (`$MENUARR[1..15]`).
const BUTTONS: usize = 15;
/// `QUICKLOAD` filter of `$BTBUILDMENU` (67679).
pub const HOST_MENU_FILTER: &str =
    "_lMenuAll;_lMenuConsumable;_lMenuGoods;_lMenuResidents;_lMenuTown";

/// One `$LBUILDMENULIST` row: menu name, mode label, object name, menu GUID,
/// position GUID, mode flag, fallback position.
pub type MenuRow = [String; 7];

fn buildings_of(document: &Document, asset: modtool_core::asset_xml::NodeId) -> Vec<String> {
    document
        .find_path(asset, &["Values", "ConstructionCategory", "BuildingList"])
        .map(|list| {
            document
                .children_named(list, "Item")
                .filter_map(|item| document.child_text(item, "Building"))
                .map(|text| text.trim().to_owned())
                .filter(|text| !text.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// `(GUID, buildings)` of every menu in the catalog.
fn catalog_menus(loaded: &LoadedCatalog) -> impl Iterator<Item = (&str, Vec<String>)> {
    loaded
        .catalog
        .assets
        .iter()
        .enumerate()
        .filter(|(_, asset)| asset.template == "ConstructionCategory")
        .filter_map(|(record, asset)| {
            let node = loaded.index.node_for_record(record, asset)?;
            Some((asset.guid.as_str(), buildings_of(&loaded.document, node)))
        })
}

/// The menu's buildings in the merged database (`000000 BuildMenus.xml`).
fn database_entries(editor_files: Option<&Path>, guid: &str) -> Vec<String> {
    let Some(contents) = editor_files.and_then(|dir| {
        std::fs::read_to_string(dir.join("_lGlobalBuildMenu").join("000000 BuildMenus.xml")).ok()
    }) else {
        return Vec::new();
    };
    let Ok(document) = Document::parse(&contents) else {
        return Vec::new();
    };
    document
        .descendants_named(document.root(), "Asset")
        .find(|asset| {
            document
                .path_text(*asset, &["Values", "Standard", "GUID"])
                .is_some_and(|text| text.trim() == guid)
        })
        .map(|asset| buildings_of(&document, asset))
        .unwrap_or_default()
}

/// `LOADMENU` (66902–66915): the objects of menu `guid`; like the original,
/// objects without an icon are left out.
pub(crate) fn menu_entries(icons: &IconContext<'_>, guid: &str) -> Vec<String> {
    let guid = guid.trim();
    if guid.is_empty() {
        return Vec::new();
    }
    let mut entries = database_entries(icons.resources.editor_files.as_deref(), guid);
    if entries.is_empty() {
        entries = icons
            .loaded
            .and_then(|loaded| catalog_menus(loaded).find(|(menu, _)| *menu == guid))
            .map(|(_, entries)| entries)
            .unwrap_or_default();
    }
    if icons.loaded.is_some() {
        entries.retain(|entry| icons.icon_name(entry).is_some());
    }
    entries
}

pub(crate) fn is_mod(guid: &str) -> bool {
    guid.parse::<u64>().is_ok_and(|value| value >= MOD_GUID_BASE)
}

/// `MODGETTEMPLATE` (66930).
pub(crate) fn template_of(icons: &IconContext<'_>, guid: &str) -> String {
    icons
        .loaded
        .and_then(|loaded| {
            let mut assets = loaded.catalog.assets.iter();
            assets.find(|asset| asset.guid == guid)
        })
        .map(|asset| asset.template.clone())
        .unwrap_or_default()
}

/// `GETTIP` (67202): name, template and GUID of a menu object.
pub(crate) fn object_tip(name: &str, template: &str, guid: &str) -> String {
    let origin = if is_mod(guid) { "Mod" } else { "Original" };
    format!("{name}\r\n{template}\r\n{guid} ({origin})")
}

/// The user's folders for build menus: home folder, game mods and the mod
/// folder prefix (`SORTER`, 67472).
pub(crate) fn menu_layout(resources: &Resources) -> BuildMenuLayout {
    let home = crate::paths::home(resources);
    let first = Settings::load(&home).map_or(true, |load| load.settings.modtool_first);
    BuildMenuLayout::new(home, crate::paths::game_mods_dir(resources)).with_modtool_first(first)
}

/// `UPDATEBUILDMENUS` (74393): rebuild the merged menu database from the
/// original menus and the installed mods.
pub(crate) fn update_build_menus(lang: Lang, resources: &Resources) {
    use crate::dialogs::{YesNoOptions, YesNoResult, yes_no};
    use crate::infomsg_ui::{ProgressOptions, ProgressOverlay};
    let parent = crate::native::editor_window();
    let layout = menu_layout(resources);
    if !layout.build_menu_original_path().is_file() {
        return;
    }
    let use_global_menu =
        Settings::load(&layout.app_dir).map_or(true, |load| load.settings.use_global_menu);
    let ignore_mods =
        crate::ignore_ui::load_ignore_cache(&layout.temp_dir().join("ignore.cache"));
    let title = translate(lang, "Updating construction menu");
    let mut overlay: Option<ProgressOverlay> = None;
    let started = Instant::now();
    let mut open_ignore_list = false;
    let result = buildmenu::update_build_menus_with(
        &layout,
        &UpdateBuildMenusOptions {
            use_global_menu,
            ignore_mods: &ignore_mods,
            ..Default::default()
        },
        &mut |number, total, name| {
            if overlay.is_none() {
                overlay = ProgressOverlay::open(
                    &ProgressOptions {
                        parent: Some(parent),
                        ..ProgressOptions::main(title.clone(), "")
                    },
                    resources,
                )
                .ok();
            }
            if let Some(overlay) = overlay.as_mut() {
                overlay.set_progress((100 * number / total.max(1)) as i32, &title, name);
            }
            // 74463: asked once per session.
            static ASKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            if started.elapsed() > Duration::from_secs(5)
                && !ASKED.swap(true, std::sync::atomic::Ordering::Relaxed)
            {
                let text = translate(
                    lang,
                    "This takes a long time... Disable problem mods from scanning?",
                );
                let options = YesNoOptions {
                    text: &text,
                    ..Default::default()
                };
                open_ignore_list = yes_no(parent, lang, resources, &options) == YesNoResult::Yes;
            }
            !open_ignore_list
        },
    );
    if let Some(mut overlay) = overlay {
        overlay.close();
    }
    if let Err(error) = result {
        eprintln!("warning: build menus: {error}");
    }
    if open_ignore_list {
        // OK in this window updates the menus itself (58462).
        let options = crate::ignore_ui::IgnoreModsOptions::sandbox(parent, lang, resources);
        crate::ignore_ui::create_ignore_gui(options, resources);
    }
}

/// Names of the user's own menus and chains for `TEXTFORID`.
pub(crate) fn add_custom_names(texts: &mut GameTexts, layout: &BuildMenuLayout, lang: Lang) {
    for kind in CustomAssetKind::ALL {
        let path = layout.custom_text_dir(kind).join(lang.text_file_name());
        if path.is_file()
            && let Err(error) = texts.overlay(&path)
        {
            eprintln!("warning: {error}");
        }
    }
}

/// Make the user's own menus and chains known to a running editor after they
/// were changed, and build the menus again (67583).
pub(crate) fn custom_menus_changed(
    lang: Lang,
    resources: &Resources,
    loaded: Option<&mut LoadedCatalog>,
    texts: &mut GameTexts,
) {
    let layout = menu_layout(resources);
    if let Some(loaded) = loaded {
        loaded.add_mod_folder(&layout.menu_mods_dir());
        loaded.add_mod_folder(&layout.chain_mods_dir());
    }
    add_custom_names(texts, &layout, lang);
    update_build_menus(lang, resources);
}

/// Production chains that end in building `guid` (`GETPRODCHAIN`).
fn chains_of(loaded: &LoadedCatalog, guid: &str) -> Vec<String> {
    loaded
        .catalog
        .assets
        .iter()
        .enumerate()
        .filter(|(_, asset)| asset.template == "ProductionChain")
        .filter(|(record, asset)| {
            loaded
                .index
                .node_for_record(*record, asset)
                .and_then(|node| {
                    loaded
                        .document
                        .path_text(node, &["Values", "ProductionChain", "Building"])
                })
                .is_some_and(|text| text.trim() == guid)
        })
        .map(|(_, asset)| asset.guid.clone())
        .collect()
}

/// Where an object is already used in the game's build menus.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MenuUse {
    pub rows: Vec<MenuRow>,
    /// The Factory's existing production chain, if any.
    pub chain: Option<String>,
}

/// `MENUSUSING` + `GETPRODCHAIN`: "replace" rows for every menu that shows
/// the object's production chains, or the object itself when it has none
/// (47594–47600). Only the Factory editor refers to the chain (51014–51033);
/// Farm (51602) and Public (60321) always refer to the object.
pub fn menu_use(
    loaded: &LoadedCatalog,
    editor_files: Option<&Path>,
    guid: &str,
    by_chain: bool,
    texts: &GameTexts,
    lang: Lang,
) -> MenuUse {
    let guid = guid.trim();
    let mut found = MenuUse::default();
    if guid.is_empty() {
        return found;
    }
    let mut wanted = chains_of(loaded, guid);
    if wanted.is_empty() {
        wanted.push(guid.to_owned());
    }
    let mut menus: Vec<(&str, Vec<String>)> = catalog_menus(loaded).collect();
    let listed = construction_menus(editor_files);
    if !listed.is_empty() {
        let position = |menu: &str| listed.iter().position(|entry| entry == menu);
        menus.retain(|(menu, _)| position(menu).is_some());
        menus.sort_by_key(|(menu, _)| position(menu));
    }
    for (menu, entries) in menus {
        let Some(chain) = wanted.iter().find(|wanted| entries.contains(wanted)) else {
            continue;
        };
        let position = if by_chain {
            found.chain = Some(chain.clone());
            chain
        } else {
            guid
        };
        found
            .rows
            .push(row(menu, position, InsertMode::Replace, 1, texts, lang));
    }
    found
}

/// Menu GUIDs in `_lMenuAll\xml.List`.
fn construction_menus(editor_files: Option<&Path>) -> Vec<String> {
    editor_files
        .and_then(|dir| std::fs::read_to_string(dir.join("_lMenuAll").join("xml.List")).ok())
        .unwrap_or_default()
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .map(str::to_owned)
        .collect()
}

pub(crate) fn mode_label(mode: InsertMode, lang: Lang) -> String {
    translate(
        lang,
        match mode {
            InsertMode::Before => "before",
            InsertMode::After => "after",
            InsertMode::Replace => "replace",
        },
    )
}

/// Picture of the before/after/replace button.
pub(crate) fn mode_picture(mode: InsertMode) -> &'static str {
    match mode {
        InsertMode::Before => "bt_menu_prev.bmp",
        InsertMode::After => "bt_menu_next.bmp",
        InsertMode::Replace => "bt_menu_replace.bmp",
    }
}

fn row(
    menu: &str,
    position: &str,
    mode: InsertMode,
    fallback: usize,
    texts: &GameTexts,
    lang: Lang,
) -> MenuRow {
    [
        texts.text_for_id(menu),
        mode_label(mode, lang),
        texts.text_for_id(position),
        menu.to_owned(),
        position.to_owned(),
        mode.flag().to_string(),
        fallback.to_string(),
    ]
}

/// `SETBUILDMENUENTRIES` (60595–60618): give every row the same mode.
pub fn set_rows_mode(rows: &mut [MenuRow], mode: InsertMode, lang: Lang) {
    for row in rows {
        row[1] = mode_label(mode, lang);
        row[5] = mode.flag().to_string();
    }
}

/// The object being edited, as shown in the preview.
pub struct CurrentObject<'a> {
    /// Farm GUID, or the production chain of a factory (67364–67368).
    pub guid: &'a str,
    /// `$CURRENTICON`
    pub icon: &'a str,
}

/// Preview state (`$IBUILDMENUGUID`, `$G_LOADEDMENU`, `$VMENUPOS`,
/// `$LASTBUTTONPRESSED`, `$CMENUPOSITION`, `$G_MENUMODE`).
#[derive(Debug, Clone)]
pub struct MenuPanel {
    menu: String,
    entries: Vec<String>,
    scroll: usize,
    selected: Option<usize>,
    mode: InsertMode,
    show_object: bool,
}

impl Default for MenuPanel {
    fn default() -> Self {
        Self {
            menu: String::new(),
            entries: Vec::new(),
            scroll: 0,
            selected: None,
            mode: InsertMode::After,
            show_object: false,
        }
    }
}

impl MenuPanel {
    /// Default menu of the selected region (67239–67249); with several
    /// regions the last one counts (`GETREGIONNUM`, 48245).
    pub fn default_menu(regions: &[bool; 4]) -> &'static str {
        match regions.iter().rposition(|region| *region) {
            Some(1) => "25000193",
            Some(2) => "112790",
            Some(3) => "114553",
            _ => "25000189",
        }
    }

    pub fn menu(&self) -> &str {
        &self.menu
    }

    pub fn mode(&self) -> InsertMode {
        self.mode
    }

    /// Show `menu`, selecting `search` when the menu contains it.
    pub fn load(&mut self, icons: &IconContext<'_>, menu: &str, search: Option<&str>) {
        self.menu = menu.trim().to_owned();
        self.entries = menu_entries(icons, &self.menu);
        self.selected =
            search.and_then(|guid| self.entries.iter().position(|entry| entry == guid));
        self.show_selected();
    }

    /// `MENUSHOWSELECTED` (67176): scroll so that a selection beyond the first
    /// page is in the middle of the buttons.
    fn show_selected(&mut self) {
        self.scroll = match self.selected {
            Some(index) if index >= BUTTONS => (index - BUTTONS / 2).min(self.last_page()),
            _ => 0,
        };
    }

    fn last_page(&self) -> usize {
        self.entries.len().saturating_sub(BUTTONS)
    }

    pub fn set_mode(&mut self, mode: InsertMode) {
        self.mode = mode;
    }

    /// Before → after → replace (`$PICMENUMODE`, 67652–67666).
    pub fn next_mode(&mut self) {
        self.mode = self.mode.next();
    }

    pub fn set_show_object(&mut self, show: bool) {
        self.show_object = show;
    }

    pub fn scroll_by(&mut self, step: isize) {
        self.scroll = self
            .scroll
            .saturating_add_signed(step)
            .min(self.last_page());
    }

    /// Select the clicked preview object. Returns `false` when it is not part
    /// of the menu (the inserted object or an empty button).
    pub fn select(&mut self, guid: &str) -> bool {
        let position = self.entries.iter().position(|entry| entry == guid);
        if position.is_some() {
            self.selected = position;
        }
        position.is_some()
    }

    pub fn selected_guid(&self) -> Option<&str> {
        self.selected
            .and_then(|index| self.entries.get(index))
            .map(String::as_str)
    }

    /// 1-based position of the selected object in its menu
    /// (`$LASTBUTTONPRESSED + $G_MENUBUTTONSTART`).
    pub fn selected_position(&self) -> usize {
        self.selected.map_or(0, |index| index + 1)
    }

    /// Whether "Add" is possible (67369): something at or right of the first
    /// button is selected.
    fn can_add(&self) -> bool {
        self.selected.is_some_and(|index| index >= self.scroll)
    }

    /// Put the selected position into `rows`; a menu has at most one row
    /// (`$BTADDBUILDMENU`, 67609–67638). Returns the new row's index.
    pub fn add_row(&self, rows: &mut Vec<MenuRow>, texts: &GameTexts, lang: Lang) -> Option<usize> {
        let index = self.selected?;
        let position = self.entries.get(index)?;
        if self.menu.is_empty() || !texts.contains(position) {
            return None;
        }
        rows.retain(|row| row[3] != self.menu);
        rows.push(row(&self.menu, position, self.mode, index + 1, texts, lang));
        Some(rows.len() - 1)
    }

    /// Objects on the current page, plus the button that carries the marker.
    fn page(&self, current: &str) -> (Vec<Option<String>>, Option<usize>) {
        let show = self.show_object && !current.is_empty();
        let marker = self.selected.and_then(|index| match self.mode {
            InsertMode::After => Some(index + 1),
            // Without the object the marker points to the button before the gap.
            InsertMode::Before if !show => index.checked_sub(1),
            _ => Some(index),
        });
        let mut entries = self.entries.clone();
        if let Some(marker) = marker.filter(|_| show) {
            match self.mode {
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

    /// `UPDATEMENUPREVIEWFAST` (67199): only the pictures, while an arrow is
    /// held down; the markers are hidden meanwhile (67541).
    pub fn render_fast(
        &self,
        form: &NativeForm,
        icons: &IconContext<'_>,
        current: &CurrentObject<'_>,
    ) {
        let (page, _) = self.page(current.guid);
        for (slot, guid) in page.iter().enumerate() {
            let number = slot + 1;
            for marker in ["PRODCHAINMARKERARR", "CONSTRUCTIONMARKERARR", "MENUMARKERARR"] {
                form.set_visible_var(&format!("${marker}[{number}]"), false);
            }
            self.draw_button(form, icons, number, guid.as_deref(), current);
        }
    }

    fn draw_button(
        &self,
        form: &NativeForm,
        icons: &IconContext<'_>,
        number: usize,
        guid: Option<&str>,
        current: &CurrentObject<'_>,
    ) {
        let button = format!("$MENUARR[{number}]");
        match guid {
            None => {
                form.set_image(&button, icons.resources, "back_button48.bmp");
            }
            // 67373: the object itself always uses $CURRENTICON.
            Some(guid) if guid == current.guid => {
                icons.set_icon_file(form, &button, current.icon, MOD_BACKDROP);
            }
            Some(guid) => {
                let backdrop = if is_mod(guid) { MOD_BACKDROP } else { DEFAULT_BACKDROP };
                let icon = icons.icon_name(guid).unwrap_or_default();
                icons.set_icon_file(form, &button, &icon, backdrop);
            }
        }
        form.set_text(&button, guid.unwrap_or(""));
    }

    /// `UPDATEMENUPREVIEW`: buttons, markers, arrows and mode controls.
    pub fn render(&self, form: &NativeForm, icons: &IconContext<'_>, current: &CurrentObject<'_>) {
        let IconContext {
            resources,
            texts,
            lang,
            ..
        } = *icons;
        icons.control_set_image(form, "$MOUSEPIC", "mb_right.png");
        let (page, marker) = self.page(current.guid);
        for (slot, guid) in page.iter().enumerate() {
            let number = slot + 1;
            self.draw_button(form, icons, number, guid.as_deref(), current);
            let (template, tip) = match guid.as_deref() {
                Some(guid) => {
                    let template = template_of(icons, guid);
                    let tip = object_tip(&texts.text_for_id(guid), &template, guid);
                    (template, tip)
                }
                None => Default::default(),
            };
            form.update_tip(&format!("$MENUARR[{number}]"), &tip);
            form.set_visible_var(
                &format!("$PRODCHAINMARKERARR[{number}]"),
                template == "ProductionChain",
            );
            form.set_visible_var(
                &format!("$CONSTRUCTIONMARKERARR[{number}]"),
                template == "ConstructionCategory",
            );
            form.set_visible_var(&format!("$MENUMARKERARR[{number}]"), marker == Some(slot));
        }
        form.set_image(
            "$BTPREVMENU",
            resources,
            if self.scroll > 0 {
                "bt_arr_left.bmp"
            } else {
                "bt_arr_left_d.bmp"
            },
        );
        form.set_image(
            "$BTNEXTMENU",
            resources,
            if self.scroll < self.last_page() {
                "bt_arr_right.bmp"
            } else {
                "bt_arr_right_d.bmp"
            },
        );
        icons.set_res_png(form, "$PICMENUMODE", mode_picture(self.mode));
        form.set_enabled_var("$BTADDBUILDMENU", self.can_add());
        form.set_text("$CMENUPOSITION", &mode_label(self.mode, lang));
        form.set_check_state("$CMENUPOSITION", self.mode.flag() as u8);
        form.set_text("$IBUILDMENUGUID", &self.menu);
        form.set_text("$BTBUILDMENU", &texts.text_for_id(&self.menu));
        form.update_tip("$BTBUILDMENU", &self.menu);
        form.set_text("$HLASTBUTTON", self.selected_guid().unwrap_or(""));
    }
}

/// Repeated steps while a scroll arrow is held down, with the timing of the
/// build-menu window (78380–78440): one step at once, the next after half a
/// second, then faster and faster.
#[derive(Debug, Default)]
pub struct HoldScroll {
    /// Direction, start and last step.
    pressed: Option<(isize, Instant, Instant)>,
}

/// What [`HoldScroll::poll`] asks the window to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoldStep {
    Idle,
    Scroll(isize),
    Released,
}

impl HoldScroll {
    /// Call this when an arrow is clicked and has scrolled one step; the click
    /// on a picture arrives while the button is still down. Returns whether
    /// it is held, so that quick drawing is enough until it is released.
    pub fn press(&mut self, direction: isize) -> bool {
        let now = Instant::now();
        self.pressed = left_button_down().then_some((direction, now, now));
        self.pressed.is_some()
    }

    /// Call this in the window's message loop.
    pub fn poll(&mut self) -> HoldStep {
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

/// The editor's side of the custom-menu windows.
pub struct MenuCommandHost<'a> {
    pub form: &'a NativeForm,
    pub icons: IconContext<'a>,
    pub allocator: Option<&'a GuidAllocator>,
    pub panel: &'a MenuPanel,
    pub guid: &'a str,
    pub name: &'a str,
    /// `$CURRENTICON`
    pub icon: &'a str,
    /// `$LBFRESHPRODCHAIN` in the Factory editor.
    pub chain: Option<&'a str>,
    /// A new chain is unlocked like the edited object (54791).
    pub triggers: &'a TriggerState,
}

impl MenuCommandHost<'_> {
    /// Right-click on a menu button: captions of the menu (52412–52500), then
    /// the chosen command id.
    pub fn show_context_menu(&self) -> Option<u32> {
        let IconContext {
            resources,
            texts,
            lang,
            ..
        } = self.icons;
        let layout = menu_layout(resources);
        let selected = self.panel.selected_guid().unwrap_or("");
        let selected_name = texts.text_for_id(selected);
        let template = template_of(&self.icons, selected);
        let is_menu = matches!(template.as_str(), "ProductionChain" | "ConstructionCategory");
        let gt = |text: &str| translate(lang, text);
        let set = |var: &str, text: &str, enabled: bool| {
            self.form
                .set_menu_item("$MBUILDMENUCONTEXT", var, text, enabled);
        };
        let mut pictures = crate::native::global_menu_bitmap_pairs(
            resources,
            self.form,
            &crate::native::BUILD_MENU_BITMAP_FILES,
            32,
            32,
        );
        if is_menu {
            let text = format!("{}\"{selected_name}\"", gt("Clone and edit menu object "));
            set("$M_BM_EDITMENU", &text, true);
            let icon = self
                .icons
                .icon_file(selected)
                .and_then(|path| crate::native::scale_file_to_hbitmap(&path, 32, 32));
            if let (Some(icon), Some(id)) = (icon, self.form.menu_items.get("$M_BM_EDITMENU")) {
                pictures.push((*id, icon));
            }
        } else {
            let text = gt("Cloning is available for menu entries only");
            set("$M_BM_EDITMENU", &text, false);
        }
        if is_menu && buildmenu::is_custom_menu(&layout, selected).unwrap_or(false) {
            let text = format!("{} \"{selected_name}\"", gt("Unhook custom menu:"));
            set("$M_BM_DELCUSTOMMENU", &text, true);
        } else {
            let text = gt("You can only unhook custom menus");
            set("$M_BM_DELCUSTOMMENU", &text, false);
        }
        let mode = mode_label(self.panel.mode, lang);
        for (var, kind) in [
            ("$M_BM_ADDSUBMENU", "as submenu, "),
            ("$M_BM_ADDPRODCHAIN", "as production chain, "),
        ] {
            let text = format!(
                "{}{}\" {}{mode} \"{selected_name}\"",
                gt("Insert \""),
                self.name,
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
        self.form
            .show_menu_var_with_bitmaps("$MBUILDMENUCONTEXT", true, &pictures)
    }

    /// `CHECKCUSTOMMENU` (71764–71795): run a command of that menu. After
    /// `true` the editor calls [`custom_menus_changed`].
    pub fn run(&self, command: &str) -> bool {
        use CustomAssetKind::{Chain, Menu};
        let layout = menu_layout(self.icons.resources);
        let selected = self.panel.selected_guid().unwrap_or("");
        let open = |kind, force: Option<&str>| {
            let options = CustomWindowOptions {
                kind,
                host_menu: self.panel.menu.clone(),
                host_item: selected.to_owned(),
                force_guid: force.map(str::to_owned),
                new: force.is_none() && custom_count(&layout, kind) == 0,
                current_guid: self.guid.to_owned(),
                current_name: self.name.to_owned(),
                current_icon: self.icon.to_owned(),
                chain: self.chain.map(str::to_owned),
                fallback_position: self.panel.selected_position(),
                insert_mode: self.panel.mode,
                triggers: self.triggers.clone(),
            };
            open_custom_window(self.icons, self.allocator, self.form.hwnd, options)
        };
        match command {
            "$M_BM_ADDSUBMENU" => open(Menu, Some(self.guid)),
            "$M_BM_ADDPRODCHAIN" => open(Chain, Some(self.guid)),
            "$M_BM_EDITMENU" => match template_of(&self.icons, selected).as_str() {
                "ProductionChain" => open(Chain, Some(selected)),
                "ConstructionCategory" => open(Menu, Some(selected)),
                _ => false,
            },
            "$M_BM_SUBMENUS" => open(Menu, None),
            "$M_BM_PRODCHAINS" => open(Chain, None),
            "$M_BM_DELCUSTOMMENU" => {
                buildmenu::delete_custom_menu(&layout, &self.panel.menu, selected)
                    .is_ok_and(|report| report.chains_updated || report.menus_updated)
            }
            _ => false,
        }
    }
}

/// Number of the user's own menus or chains.
fn custom_count(layout: &BuildMenuLayout, kind: CustomAssetKind) -> usize {
    buildmenu::custom_assets(layout, kind).map_or(0, |list| list.len())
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
            show_object: true,
            ..Default::default()
        }
    }

    #[test]
    fn preview_places_the_object_by_mode() {
        let first = |mode| {
            let (page, marker) = panel(3, Some(1), mode).page("99");
            let text: Vec<String> = page.into_iter().flatten().collect();
            (text.join(","), marker)
        };
        assert_eq!(first(InsertMode::Before), ("1,99,2,3".to_owned(), Some(1)));
        assert_eq!(first(InsertMode::After), ("1,2,99,3".to_owned(), Some(2)));
        assert_eq!(first(InsertMode::Replace), ("1,99,3".to_owned(), Some(1)));
        // Without the object the marker shows the gap before the selection.
        let mut hidden = panel(3, Some(1), InsertMode::Before);
        hidden.show_object = false;
        assert_eq!(hidden.page("99").1, Some(0));
        hidden.selected = Some(0);
        assert_eq!(hidden.page("99").1, None);
        assert!(hidden.can_add());
        // After the last entry.
        let (page, marker) = panel(3, Some(2), InsertMode::After).page("99");
        assert_eq!(page[3].as_deref(), Some("99"));
        assert_eq!(marker, Some(3));
    }

    #[test]
    fn scrolling_stays_on_full_pages() {
        let mut panel = panel(20, None, InsertMode::Before);
        panel.scroll_by(-1);
        assert_eq!(panel.scroll, 0);
        panel.scroll_by(50);
        assert_eq!(panel.scroll, 5);
        let mut short = self::panel(3, None, InsertMode::Before);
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
        assert_eq!(MenuPanel::default_menu(&[true, false, false, true]), "114553");
        assert_eq!(MenuPanel::default_menu(&[false; 4]), "25000189");
    }
}
