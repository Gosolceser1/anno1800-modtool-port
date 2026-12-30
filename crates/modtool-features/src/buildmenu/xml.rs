//! Small helpers around the XML documents of this module.

use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::{Document, NodeId, NodeKind};

use super::*;

pub(super) fn parse_document(path: &Path) -> Result<Document, BuildMenuError> {
    let bytes = fs::read(path).map_err(|source| io_error(path, source))?;
    Document::parse_bytes(&bytes).map_err(|source| xml_error(path, source))
}

pub(super) fn parse_text(text: &str) -> Result<Document, BuildMenuError> {
    Document::parse(text).map_err(|source| BuildMenuError::Xml {
        path: PathBuf::from("<memory>"),
        source,
    })
}

pub(super) fn write_text_file(path: &Path, text: &str) -> Result<(), BuildMenuError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|source| io_error(parent, source))?;
    }
    fs::write(path, text.as_bytes()).map_err(|source| io_error(path, source))
}

pub(super) fn write_document(path: &Path, doc: &Document) -> Result<(), BuildMenuError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|source| io_error(parent, source))?;
    }
    fs::write(path, doc.to_bytes()).map_err(|source| io_error(path, source))
}

/// Writes a file that the original passes through `BEAUTIFYXML` (44109).
pub(super) fn write_beautified(path: &Path, doc: &Document) -> Result<(), BuildMenuError> {
    let text = modtool_tools::beautify::beautify_modops(&doc.to_string())
        .map_err(|error| BuildMenuError::Invalid(format!("{}: {error}", path.display())))?;
    write_text_file(path, &text)
}

pub(super) fn element_children(doc: &Document, parent: NodeId) -> Vec<NodeId> {
    doc.children(parent)
        .filter(|child| doc.node_kind(*child) == Some(NodeKind::Element))
        .collect()
}

pub(super) fn child_elements_named(doc: &Document, parent: NodeId, name: &str) -> Vec<NodeId> {
    doc.children(parent)
        .filter(|child| {
            doc.node_kind(*child) == Some(NodeKind::Element) && doc.name(*child) == Some(name)
        })
        .collect()
}

pub(super) fn child_element(doc: &Document, parent: NodeId, name: &str) -> Option<NodeId> {
    child_elements_named(doc, parent, name).into_iter().next()
}

pub(super) fn child_text(doc: &Document, parent: NodeId, name: &str) -> Option<String> {
    child_element(doc, parent, name)
        .and_then(|id| doc.text_content(id))
        .map(|text| text.trim().to_owned())
}

pub(super) fn path_text(doc: &Document, from: NodeId, path: &[&str]) -> Option<String> {
    doc.find_path(from, path)
        .and_then(|id| doc.text_content(id))
        .map(|text| text.trim().to_owned())
}

pub(super) fn asset_standard_guid(doc: &Document, asset: NodeId) -> Option<String> {
    path_text(doc, asset, &["Values", "Standard", "GUID"])
}

pub(super) fn find_assets(doc: &Document, guid: &str) -> Vec<NodeId> {
    let wanted = guid.trim();
    if wanted.is_empty() {
        return Vec::new();
    }
    doc.descendants_named(doc.root(), "Asset")
        .filter(|asset| asset_standard_guid(doc, *asset).as_deref() == Some(wanted))
        .collect()
}

pub(super) fn menu_buildings_of_asset(doc: &Document, asset: NodeId) -> Vec<String> {
    let Some(mut node) = doc.find_path(asset, &["Values", "ConstructionCategory", "BuildingList"])
    else {
        return Vec::new();
    };
    let mut values = Vec::new();
    for item in child_elements_named(doc, node, "Item") {
        if let Some(building) = child_text(doc, item, "Building") {
            values.push(building);
        }
    }
    let _ = &mut node;
    values
}

/// All `<Building>` values of `Asset/Values/ConstructionCategory/BuildingList/Item`
/// in a document (`GETVALUEXML(..., "\Asset\Values\ConstructionCategory\BuildingList\Item\", "Building")`).
pub(super) fn menu_building_values(doc: &Document) -> Vec<String> {
    let mut values = Vec::new();
    for asset in doc.descendants_named(doc.root(), "Asset") {
        values.extend(menu_buildings_of_asset(doc, asset));
    }
    values
}

pub(super) fn chain_output_building(doc: &Document) -> Option<String> {
    for chain in doc.descendants_named(doc.root(), "ProductionChain") {
        if let Some(building) = child_text(doc, chain, "Building") {
            return Some(building);
        }
    }
    None
}

pub(super) fn import_subtree(
    src: &Document,
    src_node: NodeId,
    dst: &mut Document,
) -> Result<NodeId, BuildMenuError> {
    match src.node_kind(src_node) {
        Some(NodeKind::Element) => {
            let name = src
                .name(src_node)
                .ok_or_else(|| BuildMenuError::Invalid("element without a name".to_owned()))?;
            let id = dst.new_element(name)?;
            for attr in src.attrs(src_node) {
                dst.set_attr(id, attr.name(), &attr.value())?;
            }
            for child in src.children(src_node) {
                let imported = import_subtree(src, child, dst)?;
                dst.append_child(id, imported)?;
            }
            Ok(id)
        }
        Some(NodeKind::Text) => Ok(dst.new_text(&src.text_content(src_node).unwrap_or_default())),
        Some(NodeKind::CData) => Ok(dst.new_cdata(&src.text_content(src_node).unwrap_or_default())),
        Some(NodeKind::Comment) => Ok(dst.new_comment(src.comment(src_node).unwrap_or(""))?),
        Some(NodeKind::ProcessingInstruction) => {
            // Lost PI syntax is preserved for parsed nodes only; generated
            // menus never contain processing instructions.
            Ok(dst.new_text(&format!(
                "<?{}?>",
                src.processing_instruction(src_node)
                    .map(|(_, content)| content)
                    .unwrap_or("")
            )))
        }
        _ => Err(BuildMenuError::Invalid(
            "cannot import this XML node kind".to_owned(),
        )),
    }
}

pub(super) fn document_from_modops() -> Result<Document, BuildMenuError> {
    parse_text("<ModOps></ModOps>")
}

pub(super) fn root_modops(doc: &Document) -> Result<NodeId, BuildMenuError> {
    let root = doc
        .root_element()
        .ok_or_else(|| BuildMenuError::Invalid("document has no root element".to_owned()))?;
    if doc.name(root) != Some("ModOps") {
        return Err(BuildMenuError::Invalid(format!(
            "expected <ModOps> root, found <{}>",
            doc.name(root).unwrap_or("?")
        )));
    }
    Ok(root)
}

pub(super) fn append_el(
    doc: &mut Document,
    parent: NodeId,
    name: &str,
) -> Result<NodeId, BuildMenuError> {
    let node = doc.new_element(name)?;
    doc.append_child(parent, node)?;
    Ok(node)
}

pub(super) fn append_el_text(
    doc: &mut Document,
    parent: NodeId,
    name: &str,
    text: &str,
) -> Result<NodeId, BuildMenuError> {
    let node = append_el(doc, parent, name)?;
    if !text.is_empty() {
        doc.append_text(node, text)?;
    }
    Ok(node)
}

pub(super) fn append_el_attr(
    doc: &mut Document,
    parent: NodeId,
    name: &str,
    attrs: &[(&str, &str)],
) -> Result<NodeId, BuildMenuError> {
    let node = append_el(doc, parent, name)?;
    for (key, value) in attrs {
        doc.set_attr(node, key, value)?;
    }
    Ok(node)
}
