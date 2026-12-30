//! Objects related to the loaded one, shown in the `QUICKLOAD` window:
//! `SHOWRELATEDITEMS` (43757-43779), `SHOWOBJECTSBYXML` (43780-43793),
//! `SHOWPRODUCER` (43794-43802) and `SHOWCOSUMENTS` (43803-43807).
//!
//! The lists are written to the folders of the original below `EditorFiles`,
//! because `QUICKLOAD` reads its rows and folder buttons from there.

use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::HWND;

use crate::catalog_query::{find_related_items, related_item_filename};
use crate::loader::LoadedCatalog;
use crate::object_icon::IconContext;
use crate::quickload::{QuickRequest, quick_load};
use crate::search::query::find_assets_by_xml;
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
            let report = find_related_items(loaded, &[guid.to_owned()]);
            // 43760-43770: `_gTargetMODs` holds the direct matches, then the
            // others.
            let all: Vec<String> = [&report.direct, &report.indirect]
                .into_iter()
                .flatten()
                .cloned()
                .collect();
            write_list(editor_files, "_gTargetViaList", &report.indirect, texts)?;
            write_list(editor_files, "_gTargetDirect", &report.direct, texts)?;
            write_list(editor_files, "_gTargetMODs", &all, texts)?;
            return Ok("#_gTarget");
        }
        Relation::Producers {
            abstract_good: true,
        } => objects_by_xml(loaded, "PublicServiceOutputs", guid)?,
        Relation::Producers {
            abstract_good: false,
        } => objects_by_xml(loaded, "FactoryOutputs/*/Product", guid)?,
        Relation::Consumers => objects_by_xml(loaded, "FactoryInputs/*/Product", guid)?,
    };
    write_list(editor_files, "_lTemp", &guids, texts)?;
    Ok("_lTemp")
}

/// `SHOWOBJECTSBYXML` (43780): looks at the templates that the editors know,
/// so restaurants and multifactories are not found.
fn objects_by_xml(loaded: &LoadedCatalog, xpath: &str, guid: &str) -> Result<Vec<String>, String> {
    let xpath = format!("Values//{xpath}");
    find_assets_by_xml(&loaded.document, "*", &xpath, guid, "is equal to")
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
    let lines: String = guids
        .iter()
        .map(|guid| related_item_filename(guid, texts) + "\r\n")
        .collect();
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
<ItemEffect><EffectTargets><Item><GUID>20</GUID></Item></EffectTargets></ItemEffect></Values></Asset>
<Asset><Template>Multifactory</Template><Values><Standard><GUID>40</GUID></Standard>
<FactoryBase><FactoryOutputs><Item><Product>2</Product></Item></FactoryOutputs></FactoryBase></Values></Asset>
</Assets></AssetList>"#;

    #[test]
    fn lists_are_written_where_quickload_reads_them() {
        let dir = tempfile::tempdir().expect("tempdir");
        let assets = dir.path().join("assets.xml");
        std::fs::write(&assets, ASSETS).expect("write assets");
        let loaded = load_assets_file(&assets, &mut |_| {}).expect("catalog");
        let texts = GameTexts::default();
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
    }
}
