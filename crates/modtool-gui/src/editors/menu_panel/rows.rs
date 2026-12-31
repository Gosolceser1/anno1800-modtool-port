//! Menus an object stands in, and the rows of the list `$LBUILDMENULIST`.

use super::*;

/// One `$LBUILDMENULIST` row: menu name, mode label, object name, menu GUID,
/// position GUID, mode flag, fallback position.
pub type MenuRow = [String; 7];

pub(super) fn buildings_of(
    document: &Document,
    asset: modtool_core::asset_xml::NodeId,
) -> Vec<String> {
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

/// `(GUID, buildings)` of every menu in the catalog. `game_only` leaves out
/// menus of mods, for a baseline taken from the game.
fn catalog_menus_of(
    loaded: &LoadedCatalog,
    game_only: bool,
) -> impl Iterator<Item = (&str, Vec<String>)> + '_ {
    loaded
        .catalog
        .assets
        .iter()
        .enumerate()
        .filter(move |(record, asset)| {
            asset.template == "ConstructionCategory"
                && (!game_only || !loaded.is_mod_record(*record))
        })
        .filter_map(|(record, asset)| {
            let node = loaded.index.node_for_record(record, asset)?;
            Some((asset.guid.as_str(), buildings_of(&loaded.document, node)))
        })
}

pub(super) fn catalog_menus(loaded: &LoadedCatalog) -> impl Iterator<Item = (&str, Vec<String>)> {
    catalog_menus_of(loaded, false)
}

/// The menu's buildings in the merged database (`000000 BuildMenus.xml`).
pub(super) fn database_entries(editor_files: Option<&Path>, guid: &str) -> Vec<String> {
    let Some(contents) = editor_files.and_then(|dir| {
        modtool_core::autoit::read_text(dir.join("_lGlobalBuildMenu").join("000000 BuildMenus.xml"))
            .ok()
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
    guid.trim()
        .parse::<u64>()
        .is_ok_and(|value| value >= MOD_GUID_BASE)
}

/// `MODGETTEMPLATE` (66930).
pub(crate) fn template_of(icons: &IconContext<'_>, guid: &str) -> String {
    icons
        .loaded
        .and_then(|loaded| Some(&loaded.catalog.assets[loaded.find_object(guid)?]))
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
    let home = crate::program::paths::home(resources);
    let first = Settings::load(&home).map_or(true, |load| load.settings.modtool_first);
    BuildMenuLayout::new(home, crate::program::paths::game_mods_dir(resources))
        .with_modtool_first(first)
}

/// Production chains that end in building `guid` (`GETPRODCHAIN`). `game_only`
/// leaves out chains of mods.
fn chains_of_records(loaded: &LoadedCatalog, guid: &str, game_only: bool) -> Vec<String> {
    loaded
        .catalog
        .assets
        .iter()
        .enumerate()
        .filter(move |(record, asset)| {
            asset.template == "ProductionChain" && (!game_only || !loaded.is_mod_record(*record))
        })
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

/// Production chains of the game that end in building `guid`.
pub(crate) fn game_chains(loaded: &LoadedCatalog, guid: &str) -> Vec<String> {
    chains_of_records(loaded, guid, true)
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
    menu_use_impl(loaded, editor_files, guid, by_chain, texts, lang, false)
}

/// [`menu_use`] of the game's own record, without chains or menus of mods.
pub(crate) fn menu_use_game(
    loaded: &LoadedCatalog,
    editor_files: Option<&Path>,
    guid: &str,
    by_chain: bool,
    texts: &GameTexts,
    lang: Lang,
) -> MenuUse {
    let guid = guid.trim();
    if guid.is_empty()
        || loaded
            .record_of(guid, false)
            .is_none_or(|record| loaded.is_mod_record(record))
    {
        return MenuUse::default();
    }
    menu_use_impl(loaded, editor_files, guid, by_chain, texts, lang, true)
}

fn menu_use_impl(
    loaded: &LoadedCatalog,
    editor_files: Option<&Path>,
    guid: &str,
    by_chain: bool,
    texts: &GameTexts,
    lang: Lang,
    game_only: bool,
) -> MenuUse {
    let guid = guid.trim();
    let mut found = MenuUse::default();
    if guid.is_empty() {
        return found;
    }
    // The files of `ProductionChain` come in the order of their names.
    let mut wanted = chains_of_records(loaded, guid, game_only);
    wanted.sort();
    wanted.dedup();
    if wanted.is_empty() {
        wanted.push(guid.to_owned());
    }
    let mut menus: Vec<(&str, Vec<String>)> = catalog_menus_of(loaded, game_only).collect();
    let listed = construction_menus(editor_files);
    if !listed.is_empty() {
        let position = |menu: &str| listed.iter().position(|entry| entry == menu);
        menus.retain(|(menu, _)| position(menu).is_some());
        menus.sort_by_key(|(menu, _)| position(menu));
    }
    // Chain by chain (47601): the last row decides which chain is edited.
    for searched in &wanted {
        for (menu, entries) in &menus {
            let first = entries.iter().find(|entry| wanted.contains(entry));
            let listed = found.rows.iter().any(|row| row[3] == *menu);
            let (Some(chain), true, false) = (first, entries.contains(searched), listed) else {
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
    }
    found
}

/// Menu GUIDs in `_lMenuAll\xml.List`.
pub(super) fn construction_menus(editor_files: Option<&Path>) -> Vec<String> {
    editor_files
        .and_then(|dir| {
            modtool_core::autoit::read_text(dir.join("_lMenuAll").join("xml.List")).ok()
        })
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

pub(crate) fn row(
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

/// The rows of the list.
pub(crate) fn rows(form: &NativeForm) -> Vec<MenuRow> {
    (0..form.listview_count(LIST))
        .map(|index| list_row(form, index))
        .collect()
}

pub(super) fn list_row(form: &NativeForm, index: usize) -> MenuRow {
    std::array::from_fn(|column| form.listview_cell(LIST, index, column))
}

/// Replace the rows of the list.
pub(crate) fn show_rows(form: &NativeForm, rows: &[MenuRow]) {
    form.listview_clear(LIST);
    for row in rows {
        form.listview_add_row(LIST, row);
    }
    column_correct(form);
}

/// `BUILDMENUCOLUMNCORRECT` (62941): the column of the mode stays hidden.
pub(super) fn column_correct(form: &NativeForm) {
    for (column, width) in [120, 62, 132, 84, 70, 0, 80].into_iter().enumerate() {
        form.listview_set_column_width(LIST, column, width);
    }
}

/// `SETBUILDMENUENTRIES` (60595): give every row the same mode.
pub(crate) fn set_rows_mode(form: &NativeForm, mode: InsertMode, lang: Lang) {
    for index in 0..form.listview_count(LIST) {
        form.listview_set_cell(LIST, index, 1, &mode_label(mode, lang));
        form.listview_set_cell(LIST, index, 5, &mode.flag().to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `MENUSUSING` (47590): the chains in the order of their file names, the
    /// menus of each chain below it (chocolate factory 1010341).
    #[test]
    fn menus_are_listed_chain_by_chain() {
        let asset = |template: &str, guid: &str, values: &str| {
            format!(
                "<Asset><Template>{template}</Template><Values><Standard><GUID>{guid}</GUID>\
                 </Standard>{values}</Values></Asset>"
            )
        };
        let menu = |guid: &str, chain: &str| {
            let list = format!(
                "<ConstructionCategory><BuildingList><Item><Building>{chain}</Building></Item>\
                 </BuildingList></ConstructionCategory>"
            );
            asset("ConstructionCategory", guid, &list)
        };
        let chain = |guid: &str| {
            let building = "<ProductionChain><Building>7</Building></ProductionChain>";
            asset("ProductionChain", guid, building)
        };
        let xml = format!(
            "<AssetList><Groups><Group><Assets>{}{}{}{}{}</Assets></Group></Groups></AssetList>",
            chain("500909"),
            chain("500014"),
            menu("25000194", "500909"),
            menu("500447", "500014"),
            menu("500950", "500909"),
        );
        let loaded =
            LoadedCatalog::from_document("assets.xml".into(), Document::parse(&xml).unwrap());
        let texts = GameTexts::default();
        let used = |by_chain| menu_use(&loaded, None, "7", by_chain, &texts, Lang::English);
        let pairs = |found: &MenuUse| -> Vec<String> {
            let pair = |row: &MenuRow| format!("{} {}", row[3], row[4]);
            found.rows.iter().map(pair).collect()
        };
        let factory = used(true);
        assert_eq!(
            pairs(&factory),
            ["500447 500014", "25000194 500909", "500950 500909"]
        );
        assert_eq!(factory.chain.as_deref(), Some("500909"));
        assert_eq!(pairs(&used(false)), ["500447 7", "25000194 7", "500950 7"]);
    }
}
