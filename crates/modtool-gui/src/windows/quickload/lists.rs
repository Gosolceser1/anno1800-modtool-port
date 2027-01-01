//! The object lists below `EditorFiles`: which folders a filter names, what
//! their buttons say, the rows of a folder (`QREFRESHLIST` 46973) and the
//! search by name or GUID (`FINDASSET` 70669).

use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::autoit::{autoit_int, read_text};
use modtool_features::modmanager::CompatibilityList;

use crate::data::packaging::MOD_GUID_BASE;
use crate::data::texts::GameTexts;
use crate::editors::object_icon::IconContext;
use crate::editors::product::parse_list_file_name;
use crate::ui::form::{Lang, translate};
use crate::ui::list_order::compare_names;

/// `$COL_MODCOLOR` (38380): objects of mods.
const NEW_OBJECT: u32 = 13_693_136;
/// `$COL_ORGCOLOR` (38381): game objects that a mod changes.
const CHANGED_OBJECT: u32 = 15_790_288;
/// Row colour of objects that ModTool cannot handle (43131).
const UNSUPPORTED: u32 = 14_721_184;
/// Results of a search.
pub(super) const RESULT_FOLDER: &str = "_gFilterObjects";

/// One row of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub name: String,
    pub guid: String,
    pub region: String,
    pub rarity: String,
    pub supported: bool,
}

impl Row {
    /// `StringInStr($MNAME, " (MOD)")`
    pub fn is_mod(&self) -> bool {
        contains(&self.name, " (MOD)")
    }

    pub fn color(&self) -> Option<u32> {
        if !self.supported {
            Some(UNSUPPORTED)
        } else if is_mod_guid(&self.guid) {
            Some(NEW_OBJECT)
        } else {
            self.is_mod().then_some(CHANGED_OBJECT)
        }
    }
}

fn is_mod_guid(guid: &str) -> bool {
    autoit_int(guid) >= i64::from(MOD_GUID_BASE)
}

/// `StringInStr`
pub(crate) fn contains(text: &str, part: &str) -> bool {
    text.to_lowercase().contains(&part.to_lowercase())
}

fn starts_with(text: &str, start: &str) -> bool {
    text.get(..start.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(start))
}

/// `StringRight($FOLDER, n) = $END`
fn ends_with(text: &str, end: &str) -> bool {
    text.to_lowercase().ends_with(&end.to_lowercase())
}

fn holds_mods(folder: &str) -> bool {
    ends_with(folder, "MODs")
}

/// Sub folders whose name starts with `start`.
fn folders_starting_with(editor_files: &Path, start: &str) -> Vec<String> {
    let mut found: Vec<String> = fs::read_dir(editor_files)
        .into_iter()
        .flatten()
        .flatten()
        .filter(modtool_core::files::is_dir)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| starts_with(name, start))
        .collect();
    modtool_core::files::sort_names_as_windows(&mut found);
    found
}

fn list_lines(folder: &Path) -> Option<Vec<String>> {
    let text = read_text(folder.join("xml.list")).ok()?;
    Some(text.lines().map(str::to_owned).collect())
}

/// The folders of a filter: names separated by `;`. `#x` stands for the
/// folders that start with x, without the "All" ones, `*x` for the folders
/// named in the list of x.
///
/// An "All" folder holds everything of its kind (`_iItemsAll`). The original
/// compares the last three letters without regard to case (46996) and so also
/// drops `_tBuffTownhall` and `_lEffectsTownhall`; its author got around that
/// for the items alone, with the folder `_iItemsTownhall_`.
pub(super) fn folders_of(editor_files: &Path, filter: &str) -> Vec<String> {
    let mut folders = Vec::new();
    let mut expanded = Vec::new();
    for part in filter.split(';').filter(|part| !part.is_empty()) {
        if let Some(start) = part.strip_prefix('#') {
            let mut found = folders_starting_with(editor_files, start);
            found.retain(|name| !name.ends_with("All"));
            expanded.extend(found);
        } else if let Some(start) = part.strip_prefix('*') {
            let found = list_lines(&editor_files.join(start))
                .unwrap_or_else(|| folders_starting_with(editor_files, start));
            expanded.extend(found.into_iter().filter(|name| !name.is_empty()));
        } else {
            folders.push(part.to_owned());
        }
    }
    folders.extend(expanded);
    // Moves the mod folders to the end. The next folder is skipped after each
    // move, which gives several mod folders the order of the original (47017).
    for index in 0..folders.len() {
        if index + 1 < folders.len() && contains(&folders[index], "MODs") {
            let folder = folders.remove(index);
            folders.push(folder);
        }
    }
    folders
}

/// Text and tooltip of a folder's button: `_pProductsRaw` gives "Raw" and
/// "Products".
pub(super) fn button_texts(folder: &str, lang: Lang) -> (String, String) {
    let folder = folder.rsplit('\\').next().unwrap_or(folder);
    if !folder.starts_with('_') {
        let text = translate(lang, folder);
        return (text.clone(), text);
    }
    // The type ends before the first character that is no small letter, looked
    // for from the 4th character on.
    let split = folder
        .char_indices()
        .skip(3)
        .find(|(_, character)| u32::from(*character) < 97)
        .map_or(folder.len(), |(index, _)| index);
    let after_letter = |text: &str| text.chars().skip(2).collect::<String>();
    let kind = translate(lang, &after_letter(&folder[..split]));
    let name = match &folder[split..] {
        "" => after_letter(folder),
        name => name.to_owned(),
    };
    // `_iItemsTownhall_`: the line at the end only kept the folder out of the
    // "All" rule of the original and is not part of the name.
    let name = match name.strip_suffix('_') {
        Some(plain) if !plain.is_empty() => plain.to_owned(),
        _ => name,
    };
    let text = if name.eq_ignore_ascii_case("All") {
        format!("{} {kind}", translate(lang, "All"))
    } else if name.eq_ignore_ascii_case("MODs") {
        format!("{} ({kind})", translate(lang, &name))
    } else {
        translate(lang, &name)
    };
    (text, kind)
}

/// `INITVALIDASSETS` (44265): the GUIDs of all lists and mods.
fn all_guids(editor_files: &Path) -> Vec<String> {
    let mut lines = Vec::new();
    for folder in folders_starting_with(editor_files, "") {
        lines.extend(list_lines(&editor_files.join(folder)).unwrap_or_default());
    }
    lines.extend(mod_files(editor_files));
    unique_guids(lines)
}

fn unique_guids(lines: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    lines
        .iter()
        .map(|line| autoit_int(line))
        .filter(|&guid| guid > 0 && seen.insert(guid))
        .map(|guid| guid.to_string())
        .collect()
}

/// `_tAll\*_MOD].xml`
fn mod_files(editor_files: &Path) -> Vec<String> {
    fs::read_dir(editor_files.join("_tAll"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| ends_with(name, "_MOD].xml"))
        .collect()
}

/// `FINDASSET` (70669): GUIDs whose number or name contains `text`, in the
/// folders of `filter` or, when that is empty, among all objects.
pub fn find_assets(
    editor_files: &Path,
    texts: &GameTexts,
    text: &str,
    filter: &str,
) -> Vec<String> {
    if text.chars().count() <= 1 {
        return Vec::new();
    }
    let guids = if filter.is_empty() {
        all_guids(editor_files)
    } else {
        let mut lines = Vec::new();
        for part in filter.split(';') {
            let folders = match part.strip_prefix('#') {
                Some(start) => folders_starting_with(editor_files, start),
                None => vec![part.to_owned()],
            };
            for folder in folders {
                lines.extend(list_lines(&editor_files.join(folder)).unwrap_or_default());
            }
        }
        unique_guids(lines)
    };
    let text = text.to_lowercase();
    let mut found = guids;
    found.retain(|guid| {
        guid.contains(&text) || texts.text_for_id(guid).to_lowercase().contains(&text)
    });
    found
}

/// Write search results where `QUICKLOAD("", "#_gFilter", ...)` finds them.
pub fn write_results(
    editor_files: &Path,
    texts: &GameTexts,
    guids: &[String],
) -> std::io::Result<()> {
    let folder = editor_files.join(RESULT_FOLDER);
    let lines: String = guids
        .iter()
        .map(|guid| format!("{guid} [{}].xml\r\n", texts.text_for_id(guid)))
        .collect();
    fs::create_dir_all(&folder)?;
    fs::write(folder.join("xml.list"), lines)
}

/// Reads rows and what they show about an object.
pub(super) struct Lists<'a> {
    /// Where the folders of the current filter are.
    pub editor_files: PathBuf,
    pub icons: IconContext<'a>,
    compatibility: CompatibilityList,
    /// GUIDs with a `_MOD].xml` file.
    modded: OnceCell<HashSet<String>>,
    templates: RefCell<HashMap<String, String>>,
}

impl<'a> Lists<'a> {
    pub fn new(editor_files: PathBuf, icons: IconContext<'a>) -> Self {
        let compatibility = icons
            .resources
            .res_file("unsupported.guid")
            .and_then(|path| CompatibilityList::load(&path).ok())
            .unwrap_or_default();
        Self {
            editor_files,
            icons,
            compatibility,
            modded: OnceCell::new(),
            templates: RefCell::default(),
        }
    }

    /// The `EditorFiles` with all objects.
    pub fn library(&self) -> PathBuf {
        super::editor_files(self.icons.resources, "")
    }

    /// Call after deleting mod files.
    pub fn forget_mods(&mut self) {
        self.modded = OnceCell::new();
    }

    fn is_modded(&self, guid: &str) -> bool {
        self.modded
            .get_or_init(|| {
                mod_files(&self.library())
                    .iter()
                    .filter_map(|name| Some(name.split_once(' ')?.0.to_owned()))
                    .collect()
            })
            .contains(guid)
    }

    /// `MODGETTEMPLATE` (66930)
    pub fn template(&self, guid: &str) -> String {
        if let Some(template) = self.templates.borrow().get(guid) {
            return template.clone();
        }
        let template = self.icons.template_of(guid);
        self.templates
            .borrow_mut()
            .insert(guid.to_owned(), template.clone());
        template
    }

    /// The rows of folder `tag` (counted from 1), or of all folders for 0 and
    /// for numbers above their count. `search` limits names and GUIDs.
    pub fn rows(
        &self,
        folders: &[String],
        tag: usize,
        hide_unsupported: bool,
        search: &str,
    ) -> Vec<Row> {
        let mut seen = HashSet::new();
        let mut rows = Vec::new();
        for (index, folder) in folders.iter().enumerate() {
            if tag != 0 && tag != index + 1 && tag <= folders.len() {
                continue;
            }
            for line in self.entries(folder) {
                let Some((guid, fallback)) = parse_list_file_name(&line) else {
                    continue;
                };
                let supported = self.compatibility.is_compatible(&guid);
                if hide_unsupported && !supported || !seen.insert(guid.clone()) {
                    continue;
                }
                let new = is_mod_guid(&guid);
                let modded = new || self.is_modded(&guid);
                let mods = tag != 0 && holds_mods(folder);
                if tag != 0 && !(modded && mods || !new && !mods) {
                    continue;
                }
                let mut name = self.icons.texts.text_for_id(&guid);
                if name == guid {
                    name = fallback;
                    // A file made before the port knew the game's mark for "no text" has
                    // the mark in its name: then what the object says of itself.
                    if modtool_core::game_text::is_placeholder(&name) {
                        let file = self.editor_files.join(folder).join(&line);
                        name = crate::data::load_helpers::own_name_in_file(&file)
                            .unwrap_or_else(|| guid.clone());
                    }
                }
                // Without a mod folder a changed game object looks like the
                // original.
                if new || modded && mods {
                    name.push_str(" (MOD)");
                }
                if !search.is_empty() && !contains(&name, search) && !contains(&guid, search) {
                    continue;
                }
                rows.push(Row {
                    region: self.icons.region_of(&guid),
                    rarity: self.icons.rarity_of(&guid),
                    name,
                    guid,
                    supported,
                });
            }
        }
        // _ARRAYSORT (47160)
        let key = |row: &Row| format!("{}#{}", row.name, row.guid);
        rows.sort_by(|first, second| compare_names(&key(first), &key(second)));
        rows
    }

    /// File names of a folder: its list, or its files.
    fn entries(&self, folder: &str) -> Vec<String> {
        let folder = self.editor_files.join(folder);
        list_lines(&folder).unwrap_or_else(|| {
            fs::read_dir(&folder)
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|entry| entry.file_name().into_string().ok())
                .filter(|name| ends_with(name, ".xml"))
                .collect()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::program::resources::Resources;

    fn write(editor_files: &Path, name: &str, text: &str) {
        let path = editor_files.join(name);
        fs::create_dir_all(path.parent().expect("folder")).expect("folder");
        fs::write(path, text).expect("file");
    }

    #[test]
    fn folders_starting_with_keeps_windows_folder_order() {
        let dir = tempfile::tempdir().expect("tempdir");
        for name in ["-m", "1", "a", "B1", "b10", "b9", "k", "_u"] {
            fs::create_dir_all(dir.path().join(name)).expect("folder");
        }
        assert_eq!(
            folders_starting_with(dir.path(), ""),
            ["-m", "1", "a", "B1", "b10", "b9", "k", "_u"]
        );
    }

    #[test]
    fn filters_name_folders() {
        let dir = tempfile::tempdir().expect("tempdir");
        for folder in [
            "_pProductsAll",
            "_pProductsMODs",
            "_pProductsRaw",
            "_pProductsBasics",
        ] {
            write(dir.path(), &format!("{folder}/xml.list"), "");
        }
        write(dir.path(), "_x/xml.list", "one\r\ntwo\r\n");
        let folders = |filter: &str| folders_of(dir.path(), filter);
        assert_eq!(
            folders("#_pproducts"),
            ["_pProductsBasics", "_pProductsRaw", "_pProductsMODs"]
        );
        assert_eq!(folders("*_x;_lTemp"), ["_lTemp", "one", "two"]);
        // Four mod folders end up in the order of the original.
        assert_eq!(
            folders("_aAll;_aMODs;_bAll;_bMODs;_cAll;_cMODs;_dAll;_dMODs"),
            [
                "_aAll", "_bAll", "_cAll", "_dAll", "_aMODs", "_cMODs", "_bMODs", "_dMODs"
            ]
        );
    }

    /// A `#` filter leaves out the folders that hold everything of a kind
    /// ("...All", 46996). The town hall's folders end in "all" too and must
    /// stay: the original lost them there.
    #[test]
    fn town_hall_lists_are_offered() {
        let dir = tempfile::tempdir().expect("tempdir");
        for folder in [
            "_tBuffFactory",
            "_tBuffGuildhouse",
            "_tBuffHarbourOffice",
            "_tBuffTownhall",
            "_tBuffVehicleBuff",
            "_lEffects",
            "_lEffectsFarms",
            "_lEffectsGuildhouse",
            "_lEffectsHeavy",
            "_lEffectsMODs",
            "_lEffectsPublic",
            "_lEffectsTownhall",
            "_lEffectsVehicle",
            "_iItemsAll",
            "_iItemsCulture",
            "_iItemsTownhall_",
            "_tAll",
        ] {
            write(dir.path(), &format!("{folder}/xml.list"), "");
        }
        let folders = |filter: &str| folders_of(dir.path(), filter);
        assert_eq!(
            folders("#_tBuff"),
            [
                "_tBuffFactory",
                "_tBuffGuildhouse",
                "_tBuffHarbourOffice",
                "_tBuffTownhall",
                "_tBuffVehicleBuff"
            ]
        );
        assert_eq!(
            folders("#_lEffects"),
            [
                "_lEffects",
                "_lEffectsFarms",
                "_lEffectsGuildhouse",
                "_lEffectsHeavy",
                "_lEffectsPublic",
                "_lEffectsTownhall",
                "_lEffectsVehicle",
                "_lEffectsMODs"
            ]
        );
        assert_eq!(folders("#_iItems"), ["_iItemsCulture", "_iItemsTownhall_"]);
        assert_eq!(
            folders("#_t"),
            [
                "_tBuffFactory",
                "_tBuffGuildhouse",
                "_tBuffHarbourOffice",
                "_tBuffTownhall",
                "_tBuffVehicleBuff"
            ]
        );
    }

    #[test]
    fn folder_buttons() {
        for (folder, lang, text, tip) in [
            ("_pProductsBasics", Lang::English, "Basics", "Products"),
            (
                "_pProductsMODs",
                Lang::English,
                "MODs (Products)",
                "Products",
            ),
            ("_tFarms1Moderate", Lang::English, "1Moderate", "Farms"),
            ("_iItemsTownhall_", Lang::English, "Townhall", "Items"),
            ("_iItemsTownhall_", Lang::German, "Rathaus", "Items"),
            ("_tBuffTownhall", Lang::English, "Townhall", "Buff"),
            ("_lEffectsTownhall", Lang::German, "Rathaus", "Effekte"),
            (
                "_lExpeditionAll",
                Lang::English,
                "All Expedition",
                "Expedition",
            ),
            ("_pProducts", Lang::English, "Products", "Products"),
            ("plain", Lang::English, "plain", "plain"),
            ("_pProductsRaw", Lang::German, "Rohstoffe", "Produkte"),
            (
                "_pProductsMODs",
                Lang::German,
                "MODs (Produkte)",
                "Produkte",
            ),
        ] {
            let expected = (text.to_owned(), tip.to_owned());
            assert_eq!(button_texts(folder, lang), expected, "{folder}");
        }
    }

    #[test]
    fn rows_follow_the_folder_rules() {
        let dir = tempfile::tempdir().expect("tempdir");
        let editor_files = dir.path();
        write(
            editor_files,
            "_pProductsRaw/xml.list",
            "2 [Wood].xml\r\n1 [Fish].xml\r\n1500000001 [New_MOD].xml\r\n",
        );
        write(editor_files, "_pProductsMODs/1 [Fish_MOD].xml", "");
        write(editor_files, "_pProductsMODs/1500000001 [New_MOD].xml", "");
        write(
            editor_files,
            "_tAll/1 [Fish_MOD].xml",
            "<ModOps><ModOp><Asset><Template>Product</Template><Values><Standard><GUID>1</GUID></Standard>\
             <Product><AssociatedRegion>Moderate;Arctic</AssociatedRegion></Product></Values></Asset></ModOp></ModOps>",
        );
        let texts = GameTexts::default();
        texts.insert("1", "Fish");
        texts.insert("2", "Wood");
        let mut resources = Resources::default();
        resources.editor_files = Some(editor_files.to_path_buf());
        let icons = IconContext {
            loaded: None,
            resources: &resources,
            texts: &texts,
            lang: Lang::English,
        };
        let lists = Lists::new(editor_files.to_path_buf(), icons);
        let folders = folders_of(editor_files, "#_pProducts");
        let names = |tag: usize, search: &str| -> Vec<String> {
            let rows = lists.rows(&folders, tag, false, search);
            rows.into_iter().map(|row| row.name).collect()
        };
        assert_eq!(names(1, ""), ["Fish", "Wood"], "a mod is only in MODs");
        assert_eq!(names(2, ""), ["Fish (MOD)", "New_MOD (MOD)"]);
        assert_eq!(names(0, ""), ["Fish", "New_MOD (MOD)", "Wood"]);
        assert_eq!(names(0, "foo"), [""; 0]);
        assert_eq!(names(0, "OO"), ["Wood"]);
        let mods = lists.rows(&folders, 2, false, "");
        assert_eq!(mods[0].color(), Some(CHANGED_OBJECT));
        assert_eq!(mods[1].color(), Some(NEW_OBJECT));
        assert_eq!(mods[0].rarity, "Product");
        assert!(mods[0].region.contains(", "), "{}", mods[0].region);

        assert_eq!(find_assets(editor_files, &texts, "fi", ""), ["1"]);
        assert_eq!(
            find_assets(editor_files, &texts, "15", "#_pProducts"),
            ["1500000001"]
        );
        assert_eq!(find_assets(editor_files, &texts, "1", ""), [""; 0]);
    }

    /// The game's English text file holds a mark in the place of 1,013 texts that were never
    /// written, and the files of such objects were named after the mark: a row shows what the
    /// object says of itself, and never the mark.
    #[test]
    fn a_row_never_shows_the_mark_for_a_text_never_written() {
        let dir = tempfile::tempdir().expect("tempdir");
        let editor_files = dir.path();
        let object = |guid: &str, name: &str, own: &str| {
            format!(
                "<ModOps><ModOp GUID=\"{guid}\" Type=\"Replace\" Path=\"/\"><Asset>\
                 <Template>ItemEffectTargetPool</Template><Values><Standard><GUID>{guid}</GUID>\
                 <Name>{name}</Name></Standard>{own}</Values></Asset></ModOp></ModOps>"
            )
        };
        let english = "<Text><LocaText><English><Text>Ships &amp; Boats</Text>\
                       <Status>ToBeDeleted</Status></English></LocaText></Text>";
        let mark =
            |guid: &str| format!("_lEffects/{guid} [\u{c2}\u{a7}--{guid}--\u{c2}\u{a7}].xml");
        write(
            editor_files,
            &mark("192423"),
            &object("192423", "all ships", english),
        );
        write(
            editor_files,
            &mark("192424"),
            &object("192424", "all of it", ""),
        );
        write(editor_files, &mark("192425"), "");
        write(
            editor_files,
            &mark("192426"),
            &object("192426", "mills", ""),
        );
        let texts = GameTexts::default();
        texts.insert("192426", "All Mills");
        let mut resources = Resources::default();
        resources.editor_files = Some(editor_files.to_path_buf());
        let icons = IconContext {
            loaded: None,
            resources: &resources,
            texts: &texts,
            lang: Lang::English,
        };
        let lists = Lists::new(editor_files.to_path_buf(), icons);
        let folders = folders_of(editor_files, "_lEffects");
        let mut names: Vec<String> = (lists.rows(&folders, 0, false, ""))
            .into_iter()
            .map(|row| row.name)
            .collect();
        names.sort();
        assert_eq!(names, ["192425", "All Mills", "Ships & Boats", "all of it"]);
    }

    /// `$BTACTIONBUFF` (72926) offers the buffs by kind. Those of the town
    /// hall are a kind of their own and can be found and chosen.
    #[test]
    fn town_hall_buffs_are_offered_by_the_buff_picker() {
        let dir = tempfile::tempdir().expect("tempdir");
        let editor_files = dir.path();
        write(
            editor_files,
            "_tBuffGuildhouse/xml.list",
            "110980 [Riot].xml\r\n",
        );
        write(
            editor_files,
            "_tBuffTownhall/xml.list",
            "120481 [Cordillera Park].xml\r\n110988 [Gas pipe].xml\r\n",
        );
        let texts = GameTexts::default();
        texts.insert("110980", "Riot");
        texts.insert("110988", "Gas pipe");
        texts.insert("120481", "Cordillera Park");
        let mut resources = Resources::default();
        resources.editor_files = Some(editor_files.to_path_buf());
        let icons = IconContext {
            loaded: None,
            resources: &resources,
            texts: &texts,
            lang: Lang::English,
        };
        let lists = Lists::new(editor_files.to_path_buf(), icons);
        let folders = folders_of(editor_files, "#_tBuff");
        assert_eq!(folders, ["_tBuffGuildhouse", "_tBuffTownhall"]);
        let names = |tag: usize| -> Vec<String> {
            let rows = lists.rows(&folders, tag, false, "");
            rows.into_iter().map(|row| row.name).collect()
        };
        assert_eq!(names(2), ["Cordillera Park", "Gas pipe"]);
        assert_eq!(names(0), ["Cordillera Park", "Gas pipe", "Riot"]);
        assert_eq!(
            find_assets(editor_files, &texts, "1204", "#_tBuff"),
            ["120481"]
        );
    }

    #[test]
    fn ammunition_goods_are_offered_by_the_product_picker() {
        let dir = tempfile::tempdir().expect("tempdir");
        let editor_files = dir.path();
        write(
            editor_files,
            "_tAll/846 [Bombs].xml",
            "<ModOps><ModOp GUID=\"846\" Type=\"Replace\" Path=\"/\"><Asset><Template>Product_Ammunition</Template><Values><Standard><GUID>846</GUID><Name>Bombs</Name></Standard><Product><AssociatedRegion>Colony01;Moderate</AssociatedRegion></Product></Values></Asset></ModOp></ModOps>",
        );
        write(editor_files, "_pProductsAll/xml.list", "1 [Old].xml\r\n");
        write(editor_files, "_pProductsOther/xml.list", "1 [Old].xml\r\n");
        write(editor_files, "_pProductsRaw/xml.list", "1 [Old].xml\r\n");
        modtool_anno::cache::complete_lists(editor_files).expect("complete lists");
        let texts = GameTexts::default();
        texts.insert("846", "Bombs");
        texts.insert("1", "Old");
        assert_eq!(
            find_assets(editor_files, &texts, "846", "#_pProducts"),
            ["846"]
        );
        let mut resources = Resources::default();
        resources.editor_files = Some(editor_files.to_path_buf());
        let icons = IconContext {
            loaded: None,
            resources: &resources,
            texts: &texts,
            lang: Lang::English,
        };
        let lists = Lists::new(editor_files.to_path_buf(), icons);
        let folders = folders_of(editor_files, "#_pProducts");
        let rows = lists.rows(&folders, 0, false, "");
        assert!(
            rows.iter()
                .any(|row| row.guid == "846" && row.name == "Bombs"),
            "{:?}",
            rows.iter()
                .map(|row| (&row.guid, &row.name))
                .collect::<Vec<_>>()
        );
    }
}
