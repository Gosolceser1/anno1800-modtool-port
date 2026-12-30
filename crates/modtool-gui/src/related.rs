//! Objects related to the loaded one, shown in the `QUICKLOAD` window:
//! `SHOWRELATEDITEMS` (43757-43779), `SHOWOBJECTSBYXML` (43780-43793),
//! `SHOWPRODUCER` (43794-43802) and `SHOWCOSUMENTS` (43803-43807).
//!
//! The lists are written to the folders of the original below `EditorFiles`,
//! because `QUICKLOAD` reads its rows and folder buttons from there.

use std::path::{Path, PathBuf};

use modtool_core::asset_xml::{Document, NodeId};
use windows_sys::Win32::Foundation::HWND;

use crate::loader::LoadedCatalog;
use crate::object_icon::IconContext;
use crate::quickload::{QuickRequest, quick_load};
use crate::texts::GameTexts;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Relation {
    /// `$BTSHOWMYITEMS`: items that affect the object, directly or through an
    /// effect list.
    Items,
    /// `$BTFINDPRODUCER`. Abstract goods come from public buildings.
    Producers { abstract_good: bool },
    /// `$BTFINDCONSUMER`
    Consumers,
}

/// Show the objects related to `guid`; the caller loads the returned one.
pub(crate) fn choose(
    parent: HWND,
    objects: &IconContext<'_>,
    guid: &str,
    relation: Relation,
) -> Option<String> {
    let editor_files = crate::paths::home(objects.resources).join("EditorFiles");
    let filter = match write_lists(
        &editor_files,
        objects.loaded?,
        objects.texts,
        guid,
        relation,
    ) {
        Ok(filter) => filter,
        Err(error) => {
            crate::native::message_box(parent, &error, "ModTool", 0x10);
            return None;
        }
    };
    quick_load(parent, objects, &QuickRequest::new(filter, 1)).pop()
}

/// Write the lists for `relation` and return the `QUICKLOAD` filter for them.
fn write_lists(
    editor_files: &Path,
    loaded: &LoadedCatalog,
    texts: &GameTexts,
    guid: &str,
    relation: Relation,
) -> Result<&'static str, String> {
    let guids = match relation {
        Relation::Items => {
            let (direct, indirect) = items_for(loaded, guid);
            write_list(editor_files, "_gTargetViaList", &indirect, texts)?;
            write_list(editor_files, "_gTargetDirect", &direct, texts)?;
            // 43760-43770: the direct ones first
            let all = [direct, indirect].concat();
            write_list(editor_files, "_gTargetMODs", &all, texts)?;
            return Ok("#_gTarget");
        }
        Relation::Producers {
            abstract_good: true,
        } => objects_with(loaded, "PublicServiceOutputs", &[], guid),
        Relation::Producers { .. } => {
            objects_with(loaded, "FactoryOutputs", &["*", "Product"], guid)
        }
        Relation::Consumers => objects_with(loaded, "FactoryInputs", &["*", "Product"], guid),
    };
    write_list(editor_files, "_lTemp", &guids, texts)?;
    Ok("_lTemp")
}

/// Item templates of WatchDog (`G_ALL_ITEMS`)
const ITEMS: [&str; 8] = [
    "GuildhouseItem",
    "HarborOfficeItem",
    "ShipSpecialist",
    "TownhallItem",
    "VehicleItem",
    "CultureItem",
    "QuestItem",
    "ItemSpecialAction",
];

/// The texts at `path` below `node`; "*" is any element. An empty path gives
/// the texts of all elements without children.
fn texts_at(document: &Document, node: NodeId, path: &[&str], found: &mut Vec<String>) {
    let mut children = document.child_elements(node).peekable();
    if let Some((name, rest)) = path.split_first() {
        for child in children.filter(|&child| *name == "*" || document.name(child) == Some(*name)) {
            if rest.is_empty() {
                found.extend(document.text_content(child).map(|text| text.trim().into()));
            } else {
                texts_at(document, child, rest, found);
            }
        }
    } else if children.peek().is_none() {
        found.extend(document.text_content(node).map(|text| text.trim().into()));
    } else {
        children.for_each(|child| texts_at(document, child, path, found));
    }
}

/// The `<Asset>` of all objects with their GUID and template.
fn objects(loaded: &LoadedCatalog) -> impl Iterator<Item = (&str, &str, NodeId)> {
    let assets = loaded.catalog.assets.iter().enumerate();
    assets.filter_map(|(record, asset)| {
        let template = match asset.template.as_str() {
            "" => asset.effective_template.as_str(),
            template => template,
        };
        Some((asset.guid.as_str(), template, loaded.node_of(record)?))
    })
}

fn push_once(guids: &mut Vec<String>, guid: &str) {
    if !guids.iter().any(|known| known == guid) {
        guids.push(guid.to_owned());
    }
}

/// Objects with `Values//<element>/<path>` equal to `guid`.
fn objects_with(loaded: &LoadedCatalog, element: &str, path: &[&str], guid: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (object, _, node) in objects(loaded) {
        let mut texts = Vec::new();
        for element in loaded.document.descendants_named(node, element) {
            texts_at(&loaded.document, element, path, &mut texts);
        }
        if !guid.is_empty() && texts.iter().any(|text| text == guid) {
            push_once(&mut found, object);
        }
    }
    found
}

/// `find_items_by_target` of WatchDog: items with `guid` as their target, and
/// items with an effect list that has it. The first of the two decides.
fn items_for(loaded: &LoadedCatalog, guid: &str) -> (Vec<String>, Vec<String>) {
    let lists: Vec<&str> = objects(loaded)
        .filter(|&(_, template, node)| {
            let mut texts = Vec::new();
            if template == "ItemEffectTargetPool" {
                for targets in loaded.document.descendants_named(node, "EffectTargetGUIDs") {
                    texts_at(&loaded.document, targets, &["Item", "GUID"], &mut texts);
                }
            }
            texts.iter().any(|text| text == guid)
        })
        .map(|(list, ..)| list)
        .collect();
    let (mut direct, mut indirect) = (Vec::new(), Vec::new());
    for (item, template, node) in objects(loaded) {
        if !ITEMS.contains(&template) {
            continue;
        }
        let path = ["Values", "ItemEffect", "EffectTargets", "Item", "GUID"];
        let mut targets = Vec::new();
        texts_at(&loaded.document, node, &path, &mut targets);
        match targets.iter().find(|&target| target == guid || lists.contains(&target.as_str())) {
            Some(target) if target == guid => push_once(&mut direct, item),
            Some(_) => push_once(&mut indirect, item),
            None => {}
        }
    }
    (direct, indirect)
}

/// `<folder>\xml.LIST`: one `GUID [name].xml` per line.
fn write_list(
    editor_files: &Path,
    folder: &str,
    guids: &[String],
    texts: &GameTexts,
) -> Result<PathBuf, String> {
    let folder = editor_files.join(folder);
    let path = folder.join("xml.LIST");
    let mut lines = String::new();
    for guid in guids {
        let name = match texts.text_for_id(guid) {
            name if name == *guid || name.trim().is_empty() => "name".to_owned(),
            name => name,
        };
        lines += &format!("{guid} [{name}].xml\r\n");
    }
    std::fs::create_dir_all(&folder)
        .and_then(|()| std::fs::write(&path, lines))
        .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loader::load_assets_file;

    const ASSETS: &str = r#"<AssetList><Assets>
<Asset><Template>FactoryBuilding7</Template><Values><Standard><GUID>10</GUID></Standard>
<FactoryBase><FactoryInputs><Item><Product>1</Product></Item></FactoryInputs>
<FactoryOutputs><Item><Product>2</Product></Item></FactoryOutputs></FactoryBase></Values></Asset>
<Asset><Template>ItemEffectTargetPool</Template><Values><Standard><GUID>20</GUID></Standard>
<ItemEffectTargetPool><EffectTargetGUIDs><Item><GUID>10</GUID></Item></EffectTargetGUIDs></ItemEffectTargetPool></Values></Asset>
<Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>31</GUID></Standard>
<ItemEffect><EffectTargets><Item><GUID>10</GUID></Item></EffectTargets></ItemEffect></Values></Asset>
<Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>32</GUID></Standard>
<ItemEffect><EffectTargets><Item><GUID>20</GUID></Item><Item><GUID>10</GUID></Item></EffectTargets></ItemEffect></Values></Asset>
<Asset><Template>Product</Template><Values><Standard><GUID>33</GUID></Standard>
<ItemEffect><EffectTargets><Item><GUID>10</GUID></Item></EffectTargets></ItemEffect></Values></Asset>
<Asset><Template>Market</Template><Values><Standard><GUID>40</GUID></Standard>
<PublicServiceOutputs><Item><Product>2</Product></Item></PublicServiceOutputs></Values></Asset>
</Assets></AssetList>"#;

    #[test]
    fn lists_are_written_where_quickload_reads_them() {
        let dir = tempfile::tempdir().expect("tempdir");
        let assets = dir.path().join("assets.xml");
        std::fs::write(&assets, ASSETS).expect("write assets");
        let loaded = load_assets_file(&assets, &mut |_| {}).expect("catalog");
        let texts = GameTexts::default();
        texts.insert("40", "Market");
        let read = |folder: &str| {
            std::fs::read_to_string(dir.path().join(folder).join("xml.LIST")).expect(folder)
        };

        let filter = write_lists(dir.path(), &loaded, &texts, "10", Relation::Items);
        assert_eq!(filter, Ok("#_gTarget"));
        assert_eq!(read("_gTargetDirect"), "31 [name].xml\r\n");
        assert_eq!(read("_gTargetViaList"), "32 [name].xml\r\n");
        assert_eq!(read("_gTargetMODs"), "31 [name].xml\r\n32 [name].xml\r\n");

        let consumers = write_lists(dir.path(), &loaded, &texts, "1", Relation::Consumers);
        assert_eq!(consumers, Ok("_lTemp"));
        assert_eq!(read("_lTemp"), "10 [name].xml\r\n");
        let producers = Relation::Producers {
            abstract_good: false,
        };
        write_lists(dir.path(), &loaded, &texts, "1", producers).expect("producers");
        assert_eq!(read("_lTemp"), "", "a new search replaces the old list");
        write_lists(dir.path(), &loaded, &texts, "2", producers).expect("producers");
        assert_eq!(read("_lTemp"), "10 [name].xml\r\n");
        let abstract_good = Relation::Producers {
            abstract_good: true,
        };
        write_lists(dir.path(), &loaded, &texts, "2", abstract_good).expect("producers");
        assert_eq!(read("_lTemp"), "40 [Market].xml\r\n");
    }
}
