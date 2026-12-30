//! Build-menu panel of the Farm and Factory editors: the 15-button menu
//! preview and the rows of `$LBUILDMENULIST` (`CHECKBUILDMENU` 67523–67689,
//! `UPDATEMENUPREVIEW` 67215–67414, `MENUSUSING` / `GETPRODCHAIN`
//! 47548–47623).
//!
//! Menus come from the loaded `assets.xml`; the shipped `EditorFiles` menu
//! cache is only the fallback for menus the catalog does not contain.

use std::path::Path;

use modtool_core::asset_xml::Document;
use modtool_features::buildmenu::InsertMode;

use crate::building::BuildingKind;
use crate::form::{Lang, translate};
use crate::loader::LoadedCatalog;
use crate::native::NativeForm;
use crate::object_icon::{DEFAULT_BACKDROP, IconContext, MOD_BACKDROP};
use crate::product::MOD_GUID_BASE;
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

/// `LOADMENU` (66902–66915): the objects of menu `guid`. Objects without an
/// icon stay in the list, so positions match the game's list.
fn menu_entries(
    loaded: Option<&LoadedCatalog>,
    editor_files: Option<&Path>,
    guid: &str,
) -> Vec<String> {
    let guid = guid.trim();
    if guid.is_empty() {
        return Vec::new();
    }
    if let Some((_, entries)) = loaded
        .and_then(|loaded| catalog_menus(loaded).find(|(menu, _)| *menu == guid))
        .filter(|(_, entries)| !entries.is_empty())
    {
        return entries;
    }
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
/// `guid` or its production chain.
pub fn menu_use(
    loaded: &LoadedCatalog,
    guid: &str,
    kind: BuildingKind,
    texts: &GameTexts,
    lang: Lang,
) -> MenuUse {
    if guid.trim().is_empty() {
        return MenuUse::default();
    }
    let chains = chains_of(loaded, guid);
    let mut found = MenuUse::default();
    for (menu, entries) in catalog_menus(loaded) {
        let hit = entries
            .iter()
            .position(|entry| chains.contains(entry))
            .or_else(|| entries.iter().position(|entry| entry == guid));
        let Some(index) = hit else { continue };
        // The Farm editor always refers to the farm itself (51609), so an
        // unchanged farm does not replace its own menu entry.
        let position = match kind {
            BuildingKind::Factory => entries[index].clone(),
            BuildingKind::Farm => guid.to_owned(),
        };
        if kind == BuildingKind::Factory && found.chain.is_none() && chains.contains(&position) {
            found.chain = Some(position.clone());
        }
        found.rows.push(row(
            menu,
            &position,
            InsertMode::Replace,
            index + 1,
            texts,
            lang,
        ));
    }
    if kind == BuildingKind::Factory && found.chain.is_none() {
        found.chain = chains.first().cloned();
    }
    found
}

fn mode_label(mode: InsertMode, lang: Lang) -> String {
    translate(
        lang,
        match mode {
            InsertMode::Before => "before",
            InsertMode::After => "after",
            InsertMode::Replace => "replace",
        },
    )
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
    pub guid: &'a str,
    pub template: &'a str,
    /// `$CURRENTICON`, drawn for the object itself.
    pub icon: &'a str,
}

/// Preview state (`$IBUILDMENUGUID`, `$G_LOADEDMENU`, `$VMENUPOS`,
/// `$LASTBUTTONPRESSED`, `$CMENUPOSITION`, `$CBUILDMENUMODE`).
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
            mode: InsertMode::Replace,
            show_object: false,
        }
    }
}

impl MenuPanel {
    /// Default menu of the selected region (67239–67249).
    pub fn default_menu(regions: &[bool; 4]) -> &'static str {
        match regions.iter().position(|region| *region) {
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

    /// Show `menu`, selecting `search` when the menu contains it, otherwise
    /// the entry at the 1-based `fallback` position.
    pub fn load(
        &mut self,
        loaded: Option<&LoadedCatalog>,
        editor_files: Option<&Path>,
        menu: &str,
        search: Option<&str>,
        fallback: Option<usize>,
    ) {
        self.menu = menu.trim().to_owned();
        self.entries = menu_entries(loaded, editor_files, &self.menu);
        self.selected = search
            .and_then(|guid| self.entries.iter().position(|entry| entry == guid))
            .or_else(|| {
                fallback
                    .and_then(|position| position.checked_sub(1))
                    .filter(|index| *index < self.entries.len())
            });
        self.scroll = match self.selected {
            Some(index) if index >= BUTTONS => {
                (index - BUTTONS / 2).min(self.entries.len().saturating_sub(BUTTONS))
            }
            _ => 0,
        };
    }

    /// Read the same menu again (`$BTREFRESHMENU`).
    pub fn reload(&mut self, loaded: Option<&LoadedCatalog>, editor_files: Option<&Path>) {
        let menu = self.menu.clone();
        let search = self.selected_guid().map(str::to_owned);
        self.load(loaded, editor_files, &menu, search.as_deref(), None);
    }

    pub fn set_mode(&mut self, mode: InsertMode) {
        self.mode = mode;
    }

    /// Before → after → replace (`$PICMENUMODE`, 67652–67666).
    pub fn next_mode(&mut self) {
        self.mode = match self.mode {
            InsertMode::Before => InsertMode::After,
            InsertMode::After => InsertMode::Replace,
            InsertMode::Replace => InsertMode::Before,
        };
    }

    pub fn set_show_object(&mut self, show: bool) {
        self.show_object = show;
    }

    pub fn scroll_by(&mut self, step: isize) {
        let max = self.entries.len().saturating_sub(BUTTONS);
        self.scroll = self.scroll.saturating_add_signed(step).min(max);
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
        let marker = self.selected.map(|index| match self.mode {
            InsertMode::After => index + 1,
            _ => index,
        });
        let mut entries = self.entries.clone();
        if let Some(marker) = marker.filter(|_| self.show_object && !current.is_empty()) {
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

    /// `UPDATEMENUPREVIEW`: buttons, markers, arrows and mode controls.
    pub fn render(
        &self,
        form: &NativeForm,
        resources: &Resources,
        texts: &GameTexts,
        lang: Lang,
        loaded: Option<&LoadedCatalog>,
        current: CurrentObject<'_>,
    ) {
        let icons = IconContext {
            loaded,
            resources,
            texts,
            lang,
        };
        icons.control_set_image(form, "$MOUSEPIC", "mb_right.png");
        let (page, marker) = self.page(current.guid);
        for (slot, guid) in page.iter().enumerate() {
            let number = slot + 1;
            let button = format!("$MENUARR[{number}]");
            let guid = guid.as_deref().unwrap_or("");
            let template = if guid.is_empty() {
                ""
            } else if guid == current.guid {
                current.template
            } else {
                loaded
                    .and_then(|loaded| {
                        loaded
                            .catalog
                            .assets
                            .iter()
                            .find(|asset| asset.guid == guid)
                    })
                    .map_or("", |asset| asset.template.as_str())
            };
            let is_mod = guid
                .parse::<u64>()
                .is_ok_and(|value| value >= MOD_GUID_BASE);
            // 67350-67364: GUICTRLPUREPNG; the object itself uses $CURRENTICON.
            if guid.is_empty() {
                form.set_image(&button, resources, "back_button48.bmp");
            } else if guid == current.guid {
                icons.set_icon_file(form, &button, current.icon, MOD_BACKDROP);
            } else {
                let backdrop = if is_mod {
                    MOD_BACKDROP
                } else {
                    DEFAULT_BACKDROP
                };
                icons.set_pure_png(form, &button, guid, backdrop);
            }
            form.set_text(&button, guid);
            let tip = if guid.is_empty() {
                String::new()
            } else {
                format!(
                    "{}\r\n{template}\r\n{guid} ({})",
                    texts.text_for_id(guid),
                    if is_mod { "Mod" } else { "Original" }
                )
            };
            form.update_tip(&button, &tip);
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
            if self.scroll + BUTTONS < self.entries.len() {
                "bt_arr_right.bmp"
            } else {
                "bt_arr_right_d.bmp"
            },
        );
        icons.set_res_png(
            form,
            "$PICMENUMODE",
            match self.mode {
                InsertMode::Before => "bt_menu_prev.bmp",
                InsertMode::After => "bt_menu_next.bmp",
                InsertMode::Replace => "bt_menu_replace.bmp",
            },
        );
        form.set_text("$CMENUPOSITION", &mode_label(self.mode, lang));
        form.set_check_state("$CMENUPOSITION", self.mode.flag() as u8);
        form.set_text("$IBUILDMENUGUID", &self.menu);
        form.set_text("$BTBUILDMENU", &texts.text_for_id(&self.menu));
        form.set_text("$HLASTBUTTON", self.selected_guid().unwrap_or(""));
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
}
