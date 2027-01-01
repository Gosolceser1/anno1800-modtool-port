//! The table of all population demands.
//!
//! `EditorFiles/Population/000000 [Demands].xml` is the state of May 2022 that ModTool brings
//! along: 103 of 311 demands of the last game version are missing in it. The populations in
//! `EditorFiles/PopulationLevel7/org` come from the installed game; the original only uses them
//! for "Reset" (50197).

use std::fs;
use std::path::Path;

use modtool_core::asset_xml::{Document, NodeId};

use super::update::read_text_lossy;
use super::{BuildMenuError, DEMANDS_RELATIVE_PATH, io_error};

/// The table with the populations of the installed game; `None` without a table.
pub fn game_demands(editor_files: &Path) -> Result<Option<String>, BuildMenuError> {
    let table = editor_files.join(DEMANDS_RELATIVE_PATH);
    if !table.exists() {
        return Ok(None);
    }
    let text = read_text_lossy(&table)?;
    let mut populations = Vec::new();
    if let Ok(entries) = fs::read_dir(editor_files.join("PopulationLevel7/org")) {
        let mut files: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
        files.retain(|path| path.extension().is_some_and(|ext| ext == "xml"));
        files.sort_by_cached_key(|path| {
            modtool_core::files::windows_order_key(
                &path.file_name().unwrap_or_default().to_string_lossy(),
            )
        });
        for file in files {
            if let Ok(game) = Document::parse(&read_text_lossy(&file)?) {
                populations.extend(operations(&game));
            }
        }
    }
    if populations.is_empty() {
        return Ok(Some(text));
    }
    let mut all = operations(&Document::parse(&text)?);
    for (guid, operation) in populations {
        match all.iter_mut().find(|(known, _)| *known == guid) {
            Some(known) => known.1 = operation,
            None => all.push((guid, operation)),
        }
    }
    let all: Vec<String> = all.into_iter().map(|(_, operation)| operation).collect();
    Ok(Some(format!(
        "<?xml version=\"1.0\"?>\n<ModOps>\n{}\n</ModOps>\n",
        all.join("\n")
    )))
}

/// Writes [`game_demands`] to `destination`; `false` without a table.
pub fn write_game_demands(editor_files: &Path, destination: &Path) -> Result<bool, BuildMenuError> {
    let Some(text) = game_demands(editor_files)? else {
        return Ok(false);
    };
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent).map_err(|error| io_error(parent, error))?;
    }
    fs::write(destination, text).map_err(|error| io_error(destination, error))?;
    Ok(true)
}

/// GUID and text of every `<ModOp>` with an asset.
fn operations(document: &Document) -> Vec<(String, String)> {
    let guid = |operation: NodeId| {
        let asset = document.child(operation, "Asset")?;
        let guid = document.path_text(asset, &["Values", "Standard", "GUID"])?;
        Some(guid.trim().to_owned())
    };
    document
        .descendants_named(document.root(), "ModOp")
        .filter_map(|operation| Some((guid(operation)?, document.subtree_to_string(operation))))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn populations_of_the_game_replace_the_old_ones() {
        let folder = tempfile::tempdir().unwrap();
        let files = folder.path();
        let population = |guid: &str, product: &str| {
            format!(
                "<ModOp GUID=\"{guid}\"><Asset><Values><Standard><GUID>{guid}</GUID></Standard>\
                 <P>{product}</P></Values></Asset></ModOp>"
            )
        };
        assert_eq!(game_demands(files).unwrap(), None);
        fs::create_dir_all(files.join("Population")).unwrap();
        let old = population("1", "old") + &population("2", "kept");
        let table = format!("<ModOps>{old}</ModOps>");
        fs::write(files.join(DEMANDS_RELATIVE_PATH), &table).unwrap();
        assert_eq!(game_demands(files).unwrap(), Some(table));

        let org = files.join("PopulationLevel7/org");
        fs::create_dir_all(&org).unwrap();
        for (guid, product) in [("1", "game"), ("3", "new")] {
            let text = format!("<ModOps>{}</ModOps>", population(guid, product));
            fs::write(org.join(format!("{guid} [P].xml")), text).unwrap();
        }
        let copy = files.join("Temp/demands.xml");
        assert!(write_game_demands(files, &copy).unwrap());
        let text = fs::read_to_string(copy).unwrap();
        assert!(!text.contains("old"));
        let places = ["game", "kept", "new"].map(|product| text.find(product).unwrap());
        assert!(places.is_sorted());
    }

    #[test]
    fn demands_files_are_merged_in_windows_order() {
        let folder = tempfile::tempdir().unwrap();
        let files = folder.path();
        fs::create_dir_all(files.join("Population")).unwrap();
        fs::write(files.join(DEMANDS_RELATIVE_PATH), "<ModOps></ModOps>").unwrap();
        let org = files.join("PopulationLevel7/org");
        fs::create_dir_all(&org).unwrap();
        let names = ["-m", "1", "a", "B1", "b10", "b9", "k", "_u"];
        for (index, name) in names.iter().enumerate() {
            let guid = format!("15000000{:02}", index + 1);
            let text = format!(
                "<ModOps><ModOp GUID=\"{guid}\"><Asset><Values><Standard><GUID>{guid}</GUID></Standard><P>{name}</P></Values></Asset></ModOp></ModOps>"
            );
            fs::write(org.join(format!("{name}.xml")), text).unwrap();
        }
        let output = game_demands(files).unwrap().unwrap();
        let products: Vec<&str> = output
            .split("<P>")
            .skip(1)
            .filter_map(|part| part.split("</P>").next())
            .collect();
        assert_eq!(products, names);
    }
}
