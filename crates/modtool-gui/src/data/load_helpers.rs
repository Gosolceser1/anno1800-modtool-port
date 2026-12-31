//! What the loaders of several editors have in common.

use std::fs;
use std::path::{Path, PathBuf};

use modtool_anno::kept_files::KeptFiles;
use modtool_core::autoit::autoit_int;
use modtool_features::object_files::find_by_id;

use crate::data::loader::LoadedCatalog;
use crate::data::texts::GameTexts;
use crate::editors::product::parse_list_file_name;
use crate::ui::form::COL_YELLOW;
use crate::ui::native::NativeForm;

const BASE_GUID: i64 = 1_400_000_000;
/// `$COL_BACKCOLOR`
const BACK_COLOR: u32 = 14_340_007;

/// `UPDATEGUIDLABEL` (50552): the object's number, yellow for own objects.
pub(crate) fn show_guid(form: &NativeForm, guid: &str) {
    form.set_text("$IGUID", guid);
    let own = autoit_int(guid) >= BASE_GUID;
    let color = if own { COL_YELLOW } else { BACK_COLOR };
    form.set_bk_color_var("$IGUID", Some(color));
}

/// The file of an object in `EditorFiles\_tAll`.
pub fn object_file(editor_files: &Path, id: &str, prefer_mods: bool) -> Option<PathBuf> {
    find_by_id(&editor_files.join("_tAll"), id, prefer_mods)
}

/// The objects named in the list of an `EditorFiles` folder: `(GUID, name)`.
pub(crate) fn list_entries(editor_files: &Path, folder: &str) -> Vec<(String, String)> {
    crate::editors::editor_tools::listed_files(&editor_files.join(folder))
        .iter()
        .filter_map(|file| crate::editors::product::parse_list_file_name(file))
        .collect()
}

/// A list that contains an object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageList {
    pub guid: String,
    pub name: String,
    /// `<Weight>` next to an `ItemLink`.
    pub weight: Option<String>,
}

/// `GETUSAGELISTS` (47483): the lists named in `EditorFiles\<folder>` that
/// contain `<tag>guid</tag>`, inside `<parent>` if one is given. A list changed
/// by a mod is read from the mod while mods are preferred.
pub fn usage_lists(
    loaded: &LoadedCatalog,
    editor_files: &Path,
    texts: &GameTexts,
    guid: &str,
    folder: &str,
    tag: &str,
    parent: Option<&str>,
) -> Vec<UsageList> {
    let document = &loaded.document;
    let mut lists = Vec::new();
    if guid.is_empty() {
        return lists;
    }
    for (guid_of_list, name) in list_entries(editor_files, folder) {
        let Some(root) = loaded
            .find_object(&guid_of_list)
            .and_then(|record| loaded.node_of(record))
        else {
            continue;
        };
        let inside = |mut node| {
            let Some(parent) = parent else { return true };
            while let Some(up) = document.parent(node) {
                if document.name(up) == Some(parent) {
                    return true;
                }
                if up == root {
                    break;
                }
                node = up;
            }
            false
        };
        let hit = document.descendants_named(root, tag).find(|&node| {
            document
                .text_content(node)
                .is_some_and(|text| text.trim() == guid)
                && inside(node)
        });
        let Some(hit) = hit else { continue };
        let text = texts.text_for_id(&guid_of_list);
        lists.push(UsageList {
            // 47511: without a text the name of the file.
            name: if autoit_int(&text) > 0 { name } else { text },
            weight: (tag == "ItemLink")
                .then(|| document.child_text(document.parent(hit)?, "Weight"))
                .flatten()
                .map(|weight| weight.trim().to_owned()),
            guid: guid_of_list,
        });
    }
    lists
}

/// `GETEFFECTLISTS` (47450): the effect lists in `_lEffects` that contain the object.
pub fn effect_lists_of(editor_files: Option<&Path>, object_guid: &str) -> Vec<String> {
    static EFFECTS: KeptFiles<String> = KeptFiles::new();
    let folder = editor_files.map(|editor_files| editor_files.join("_lEffects"));
    let Some(entries) = folder.and_then(|folder| fs::read_dir(folder).ok()) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    files.retain(|file| file.to_string_lossy().ends_with(".xml"));
    let contents = EFFECTS.get(
        &files,
        |_| {},
        |file| modtool_core::autoit::read_text(file).map_err(|error| error.to_string()),
    );
    let needle = format!("<GUID>{object_guid}</GUID>");
    let mut lists = Vec::new();
    for (file, contents) in files.iter().zip(contents) {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        if contents.is_ok_and(|contents| contents.contains(&needle))
            && let Some((guid, _)) = parse_list_file_name(&name)
            && !lists.contains(&guid)
        {
            lists.push(guid);
        }
    }
    lists
}

#[cfg(test)]
mod tests {
    use super::*;
    use modtool_core::asset_xml::Document;

    #[test]
    fn lists_are_found_in_file_order_with_weight_and_parent() {
        let asset = |guid: &str, body: &str| {
            format!(
                "<Asset><Template>T</Template><Values><Standard><GUID>{guid}</GUID></Standard>\
                 {body}</Values></Asset>"
            )
        };
        let xml = format!(
            "<AssetList><Assets>{}{}{}</Assets></AssetList>",
            asset(
                "10",
                "<P><Item><ItemLink>7</ItemLink><Weight>25</Weight></Item></P>"
            ),
            asset("11", "<Q><Item><ItemLink>7</ItemLink></Item></Q>"),
            asset("12", "<P><Item><ItemLink>77</ItemLink></Item></P>"),
        );
        let loaded = LoadedCatalog::from_document("a.xml".into(), Document::parse(&xml).unwrap());
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("_lAllSources");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(
            folder.join("xml.list"),
            "12 [C].xml\r\n11 [B].xml\r\n10 [A].xml\r\n99 [Gone].xml\r\n",
        )
        .unwrap();
        let texts = GameTexts::default();
        texts.insert("10", "Pool");
        let find = |parent| {
            usage_lists(
                &loaded,
                dir.path(),
                &texts,
                "7",
                "_lAllSources",
                "ItemLink",
                parent,
            )
        };
        let list = |guid: &str, name: &str, weight: Option<&str>| UsageList {
            guid: guid.to_owned(),
            name: name.to_owned(),
            weight: weight.map(str::to_owned),
        };
        let pool = list("10", "Pool", Some("25"));
        assert_eq!(find(None), [list("11", "B", None), pool.clone()]);
        assert_eq!(find(Some("P")), [pool]);
    }
}
