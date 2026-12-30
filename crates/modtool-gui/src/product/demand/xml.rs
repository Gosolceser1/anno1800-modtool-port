//! Reading and writing `000000 [Demands].xml`.

use super::*;

/// `//Asset` elements (including a root `<Asset>`), in document order.
pub(super) fn assets(doc: &Document) -> Vec<NodeId> {
    match doc.root_element() {
        Some(root) => std::iter::once(root)
            .filter(|id| doc.name(*id) == Some("Asset"))
            .chain(doc.descendants_named(doc.root(), "Asset"))
            .collect(),
        None => Vec::new(),
    }
}

/// First `<Asset>` whose `Values/Standard/GUID` equals `guid` (the first
/// asset wins on duplicates, matching `_XMLGETVALUE` / `DemandsDatabase`).
pub(super) fn find_asset_by_guid(doc: &Document, guid: &str) -> Option<NodeId> {
    let wanted = guid.trim();
    assets(doc).into_iter().find(|asset| {
        doc.path_text(*asset, &["Values", "Standard", "GUID"])
            .is_some_and(|text| text.trim() == wanted)
    })
}

/// First `<Item>` under `inputs` whose `<Product>` equals `product_guid`.
pub(super) fn find_item(doc: &Document, inputs: NodeId, product_guid: &str) -> Option<NodeId> {
    let wanted = product_guid.trim();
    doc.children_named(inputs, "Item").find(|item| {
        doc.child_text(*item, "Product")
            .is_some_and(|text| text.trim() == wanted)
    })
}

pub(super) fn ensure_child(
    doc: &mut Document,
    parent: NodeId,
    name: &str,
) -> Result<NodeId, String> {
    if let Some(existing) = doc.child(parent, name) {
        return Ok(existing);
    }
    let element = doc
        .new_element(name)
        .map_err(|error| format!("XML error creating <{name}>: {error}"))?;
    doc.append_child(parent, element)
        .map_err(|error| format!("XML error appending <{name}>: {error}"))?;
    Ok(element)
}

pub(super) fn append_leaf(
    doc: &mut Document,
    parent: NodeId,
    name: &str,
    text: &str,
) -> Result<NodeId, String> {
    let element = doc
        .new_element(name)
        .map_err(|error| format!("XML error creating <{name}>: {error}"))?;
    if !text.is_empty() {
        let text_node = doc.new_text(text);
        doc.append_child(element, text_node)
            .map_err(|error| format!("XML error filling <{name}>: {error}"))?;
    }
    doc.append_child(parent, element)
        .map_err(|error| format!("XML error appending <{name}>: {error}"))?;
    Ok(element)
}

pub(super) fn is_link_or_reparse(metadata: &fs::Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    false
}

/// Atomic write (temp sibling + rename) that refuses symlinks / reparse
/// points, like `demand_ui`'s writer.
pub(super) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Ok(metadata) = fs::symlink_metadata(path)
        && is_link_or_reparse(&metadata)
    {
        return Err(format!("refusing to write through link {}", path.display()));
    }
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_owned());
    let pid = std::process::id();
    let mut temp = path.with_file_name(format!(".{file_name}.tmp-{pid}"));
    let mut attempt = 0u32;
    while temp.exists() {
        attempt += 1;
        temp = path.with_file_name(format!(".{file_name}.tmp-{pid}-{attempt}"));
    }
    if let Err(error) = fs::write(&temp, bytes) {
        let _ = fs::remove_file(&temp);
        return Err(format!("cannot write {}: {error}", temp.display()));
    }
    if let Err(error) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(format!("cannot replace {}: {error}", path.display()));
    }
    Ok(())
}

/// Raw text of the `$POP_XMLTAGS[index]` field of a parsed `PopulationInput`
/// (`None` when the element is absent; `Some("")` when present but empty).
pub fn input_field(input: &PopulationInput, index: usize) -> Option<&str> {
    match index {
        POPVAL_AMOUNT => input.amount.as_deref(),
        POPVAL_SUPPLYWEIGHT => input.supply_weight.as_deref(),
        POPVAL_MONEYVALUE => input.money_value.as_deref(),
        POPVAL_HAPPINESSVALUE => input.happiness_value.as_deref(),
        POPVAL_FULLWEIGHTPOPULATIONCOUNT => input.full_weight_population_count.as_deref(),
        POPVAL_NOWEIGHTPOPULATIONCOUNT => input.no_weight_population_count.as_deref(),
        POPVAL_HEATVALUE => input.heat_value.as_deref(),
        POPVAL_REQUIREDFLOORLEVEL => input.required_floor_level.as_deref(),
        9 => input.required_to_be_building.as_deref(),
        _ => None,
    }
}

/// File matching `FILENAMEWILD(org\<GUID> *)` (50196, 48414–48444): the first
/// entry whose name does not contain `_MOD].xml`, otherwise the last entry.
pub(super) fn find_reset_file(dir: &Path, guid: &str) -> Option<PathBuf> {
    let prefix = format!("{guid} ");
    let entries = fs::read_dir(dir).ok()?;
    let mut candidates: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| {
                        name.starts_with(&prefix) && name.to_ascii_lowercase().ends_with(".xml")
                    })
        })
        .collect();
    candidates.sort();
    if let Some(non_mod) = candidates.iter().find(|path| {
        !path
            .file_name()
            .map(|name| name.to_string_lossy().contains("_MOD].xml"))
            .unwrap_or(false)
    }) {
        return Some(non_mod.clone());
    }
    candidates.pop()
}
