//! The object lists below `EditorFiles`: which folders a filter names, what
//! their buttons say, the rows of a folder (`QREFRESHLIST` 46973) and the
//! search by name or GUID (`FINDASSET` 70669).

use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::{Document, NodeId};
use modtool_core::autoit::autoit_int;
use modtool_features::editors_objects::default_allocation_for_template;
use modtool_features::modmanager::CompatibilityList;

use super::editor_of_template;
use crate::form::{Lang, translate};
use crate::object_icon::IconContext;
use crate::packaging::MOD_GUID_BASE;
use crate::product::parse_list_file_name;
use crate::texts::GameTexts;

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
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| starts_with(name, start))
        .collect();
    found.sort_by_key(|name| name.to_lowercase());
    found
}

fn list_lines(folder: &Path) -> Option<Vec<String>> {
    let bytes = fs::read(folder.join("xml.list")).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let lines = text.trim_start_matches('\u{feff}').lines();
    Some(lines.map(str::to_owned).collect())
}

/// The folders of a filter: names separated by `;`. `#x` stands for the
/// folders that start with x, without the "All" ones, `*x` for the folders
/// named in the list of x.
pub(super) fn folders_of(editor_files: &Path, filter: &str) -> Vec<String> {
    let mut folders = Vec::new();
    let mut expanded = Vec::new();
    for part in filter.split(';').filter(|part| !part.is_empty()) {
        if let Some(start) = part.strip_prefix('#') {
            let mut found = folders_starting_with(editor_files, start);
            found.retain(|name| !ends_with(name, "All"));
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

    /// Call after deleting mod files.
    pub fn forget_mods(&mut self) {
        self.modded = OnceCell::new();
    }

    fn is_modded(&self, guid: &str) -> bool {
        self.modded
            .get_or_init(|| {
                mod_files(&self.editor_files)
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
        let template = self
            .read(guid, |document, asset| {
                let node = document.find_path(asset, &["Template"])?;
                document.text_content(node).map(|text| text.trim().to_owned())
            })
            .unwrap_or_default();
        self.templates
            .borrow_mut()
            .insert(guid.to_owned(), template.clone());
        template
    }

    /// Read an object from the loaded data, or from its file while the data is
    /// still being loaded.
    fn read<T>(
        &self,
        guid: &str,
        read: impl Fn(&Document, NodeId) -> Option<T>,
    ) -> Option<T> {
        if let Some(loaded) = self.icons.loaded {
            let record = loaded.find_object(guid)?;
            let node = loaded
                .index
                .node_for_record(record, &loaded.catalog.assets[record])?;
            return read(&loaded.document, node);
        }
        let path = crate::item_preview::object_file(&self.editor_files, guid)?;
        let document = Document::parse_bytes(&fs::read(path).ok()?).ok()?;
        let asset = modtool_anno::catalog::asset_definition_nodes(&document)
            .into_iter()
            .next()?;
        read(&document, asset)
    }

    /// `_GETREGION_XML($ID, 1)` (47339): the regions of an object, for items
    /// where they are equipped.
    fn region(&self, guid: &str) -> String {
        let template = self.template(guid);
        let text = |path: &[&str]| {
            self.read(guid, |document, asset| {
                let node = document.find_path(asset, path)?;
                document.text_content(node).map(|text| text.trim().to_owned())
            })
            .filter(|text| !text.is_empty())
        };
        let lang = self.icons.lang;
        if editor_of_template(&template) == Some(4) {
            let allocation = text(&["Values", "Item", "Allocation"])
                .or_else(|| default_allocation_for_template(&template).map(str::to_owned));
            return translate(lang, &allocation.unwrap_or_default());
        }
        let regions = text(&["Values", "Product", "AssociatedRegion"])
            .or_else(|| text(&["Values", "Building", "AssociatedRegions"]))
            .or_else(|| contains(&template, "_arc").then(|| "Arctic".to_owned()))
            .unwrap_or_default();
        let regions: Vec<String> = regions
            .split(';')
            .map(|region| translate(lang, region))
            .collect();
        regions.join(", ")
    }

    /// `GETRARITY_INTERNAL` (47274): the rarity, or the template.
    fn rarity(&self, guid: &str) -> String {
        let rarity = self.read(guid, |document, asset| {
            let node = document.find_path(asset, &["Values", "Item", "Rarity"])?;
            document.text_content(node).map(|text| text.trim().to_owned())
        });
        let text = rarity.unwrap_or_else(|| self.template(guid));
        translate(self.icons.lang, &text)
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
                    region: self.region(&guid),
                    rarity: self.rarity(&guid),
                    name,
                    guid,
                    supported,
                });
            }
        }
        rows.sort_by_cached_key(|row| format!("{}#{}", row.name.to_lowercase(), row.guid));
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
    use crate::resources::Resources;

    fn write(editor_files: &Path, name: &str, text: &str) {
        let path = editor_files.join(name);
        fs::create_dir_all(path.parent().expect("folder")).expect("folder");
        fs::write(path, text).expect("file");
    }

    #[test]
    fn filters_name_folders() {
        let dir = tempfile::tempdir().expect("tempdir");
        for folder in ["_pProductsAll", "_pProductsMODs", "_pProductsRaw", "_pProductsBasics"] {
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
            ["_aAll", "_bAll", "_cAll", "_dAll", "_aMODs", "_cMODs", "_bMODs", "_dMODs"]
        );
    }

    #[test]
    fn folder_buttons() {
        for (folder, lang, text, tip) in [
            ("_pProductsBasics", Lang::English, "Basics", "Products"),
            ("_pProductsMODs", Lang::English, "MODs (Products)", "Products"),
            ("_tFarms1Moderate", Lang::English, "1Moderate", "Farms"),
            ("_iItemsTownhall_", Lang::English, "Townhall_", "Items"),
            ("_lExpeditionAll", Lang::English, "All Expedition", "Expedition"),
            ("_pProducts", Lang::English, "Products", "Products"),
            ("plain", Lang::English, "plain", "plain"),
            ("_pProductsRaw", Lang::German, "Rohstoffe", "Produkte"),
            ("_pProductsMODs", Lang::German, "MODs (Produkte)", "Produkte"),
        ] {
            let expected = (text.to_owned(), tip.to_owned());
            assert_eq!(button_texts(folder, lang), expected, "{folder}");
        }
    }

    #[test]
    fn rows_follow_the_folder_rules() {
        let dir = tempfile::tempdir().expect("tempdir");
        let editor_files = dir.path();
        write(editor_files, "_pProductsRaw/xml.list", "2 [Wood].xml\r\n1 [Fish].xml\r\n1500000001 [New_MOD].xml\r\n");
        write(editor_files, "_pProductsMODs/1 [Fish_MOD].xml", "");
        write(editor_files, "_pProductsMODs/1500000001 [New_MOD].xml", "");
        write(
            editor_files,
            "_tAll/1 [Fish_MOD].xml",
            "<ModOps><ModOp><Asset><Template>Product</Template><Values><Standard><GUID>1</GUID></Standard>\
             <Product><AssociatedRegion>Moderate;Arctic</AssociatedRegion></Product></Values></Asset></ModOp></ModOps>",
        );
        let mut texts = GameTexts::default();
        texts.insert("1", "Fish");
        texts.insert("2", "Wood");
        let resources = Resources::default();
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
        assert_eq!(find_assets(editor_files, &texts, "15", "#_pProducts"), ["1500000001"]);
        assert_eq!(find_assets(editor_files, &texts, "1", ""), [""; 0]);
    }
}
