//! Adds a second ModOps file to a mod (`XMLADDFILE` 57266).

use super::*;

/// Report of [`add_file_documents`] / [`add_file`] (`XMLADDFILE`, 57266–57321).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct AddFileReport {
    /// The base file did not exist and was created as `<ModOps><!-- MENU --></ModOps>`.
    pub created_base: bool,
    /// Base ModOps removed because their asset GUID is replaced by the patch.
    pub removed_modops: usize,
    /// Patch ModOps appended to the base.
    pub appended_modops: usize,
    /// Top-level comments of the patch copied along with the ModOps.
    pub appended_comments: usize,
    /// Asset GUIDs of the patch ModOps (replacement keys), sorted.
    pub patched_guids: Vec<String>,
    /// Complete resulting base XML text.
    pub base_xml: String,
}

/// Import one subtree from `source` into `target`.
pub(super) fn import_node(
    source: &Document,
    node: NodeId,
    target: &mut Document,
) -> Result<Option<NodeId>, ExportError> {
    match source.node_kind(node) {
        Some(NodeKind::Element) => {
            let name = source.name(node).ok_or_else(|| {
                ExportError::InvalidInput("cannot import an unnamed element".to_owned())
            })?;
            let new = target.new_element(name)?;
            for attribute in source.attrs(node) {
                target.set_attr(new, attribute.name(), attribute.value().as_ref())?;
            }
            let children: Vec<NodeId> = source.children(node).collect();
            for child in children {
                if let Some(imported) = import_node(source, child, target)? {
                    target.append_child(new, imported)?;
                }
            }
            Ok(Some(new))
        }
        Some(NodeKind::Text) => {
            let text = source.text_content(node).unwrap_or_default();
            Ok(Some(target.new_text(&text)))
        }
        Some(NodeKind::CData) => {
            let text = source.text_content(node).unwrap_or_default();
            Ok(Some(target.new_cdata(&text)))
        }
        Some(NodeKind::Comment) => {
            let comment = source.comment(node).unwrap_or("");
            Ok(Some(target.new_comment(comment)?))
        }
        _ => Ok(None),
    }
}

pub(super) fn last_trailing_whitespace(document: &Document, parent: NodeId) -> Option<NodeId> {
    let last = document.last_child(parent)?;
    if document.node_kind(last) == Some(NodeKind::Text)
        && document
            .text_content(last)
            .is_some_and(|text| text.trim().is_empty())
    {
        Some(last)
    } else {
        None
    }
}

/// Append `node` as the last child of `parent`, keeping the closing tag on its
/// own line and `indent` spaces before the node.
pub(super) fn append_child_pretty(
    document: &mut Document,
    parent: NodeId,
    node: NodeId,
    indent: &str,
) -> Result<(), ExportError> {
    let prefix = document.new_text(&format!("\n{indent}"));
    if let Some(trailing) = last_trailing_whitespace(document, parent) {
        document.insert_before(parent, trailing, prefix)?;
        document.insert_before(parent, trailing, node)?;
    } else {
        document.append_child(parent, prefix)?;
        document.append_child(parent, node)?;
        let newline = document.new_text("\n");
        document.append_child(parent, newline)?;
    }
    Ok(())
}

/// Remove a node together with the indentation text that precedes it when it
/// sits between other child elements.
pub(super) fn remove_node_with_indent(
    document: &mut Document,
    node: NodeId,
) -> Result<(), ExportError> {
    let previous = document.prev_sibling(node);
    document.remove(node)?;
    if let Some(previous) = previous
        && document.node_kind(previous) == Some(NodeKind::Text)
        && document
            .text_content(previous)
            .is_some_and(|text| text.trim().is_empty())
        && document
            .prev_sibling(previous)
            .is_some_and(|before| document.node_kind(before) == Some(NodeKind::Element))
    {
        document.remove(previous)?;
    }
    Ok(())
}

/// Shift the indentation of all whitespace-only text descendants by `extra`
/// spaces after every newline (used when a fragment is inserted one level
/// deeper).  Leaf text values are never whitespace-only, so data is untouched.
pub(super) fn shift_indent(
    document: &mut Document,
    node: NodeId,
    extra: &str,
) -> Result<(), ExportError> {
    let descendants: Vec<NodeId> = document.descendants(node).collect();
    for descendant in descendants {
        if document.node_kind(descendant) != Some(NodeKind::Text) {
            continue;
        }
        let Some(text) = document.text_content(descendant) else {
            continue;
        };
        if !text.trim().is_empty() || !text.contains('\n') {
            continue;
        }
        let shifted = text.replace('\n', &format!("\n{extra}"));
        document.set_text_content(descendant, &shifted)?;
    }
    Ok(())
}

/// The asset GUID a ModOp defines: direct `Asset/Values/Standard/GUID`, with a
/// fallback to the first `Standard/GUID` descendant.
pub(super) fn modop_asset_guid(document: &Document, modop: NodeId) -> Option<String> {
    if let Some(asset) = document.child(modop, "Asset")
        && let Some(text) = document.path_text(asset, &["Values", "Standard", "GUID"])
    {
        let value = text.trim();
        if !value.is_empty() {
            return Some(value.to_owned());
        }
    }
    for standard in document.descendants_named(modop, "Standard") {
        for guid in document.children_named(standard, "GUID") {
            if let Some(text) = document.text_content(guid) {
                let value = text.trim();
                if !value.is_empty() {
                    return Some(value.to_owned());
                }
            }
        }
    }
    None
}

pub(super) fn modop_nodes(document: &Document, root: NodeId) -> Vec<NodeId> {
    if document.name(root) == Some("ModOp") {
        return vec![root];
    }
    document
        .child_elements(root)
        .filter(|&child| document.name(child) == Some("ModOp"))
        .collect()
}

pub(super) fn root_named(document: &Document, expected: &str) -> Result<NodeId, ExportError> {
    let root = document.root_element().ok_or_else(|| {
        ExportError::InvalidInput(format!(
            "document has no root element; expected <{expected}>"
        ))
    })?;
    let name = document.name(root).unwrap_or("");
    if name != expected && !(expected == "ModOps" && name == "ModOp") {
        return Err(ExportError::InvalidInput(format!(
            "expected <{expected}> root, found <{name}>"
        )));
    }
    Ok(root)
}

/// `XMLADDFILE($BASEFILE, $PATCHFILE)` (57266–57321), in-memory DOM kernel.
///
/// * If `base` has no root, it is treated as a missing base: `<ModOps>` with a
///   leading `<!-- MENU -->` comment is created (the file API creates the file
///   on disk).
/// * Every patch ModOp replaces base ModOps that define the same asset GUID
///   (direct `Asset/Values/Standard/GUID`); base ModOps with other GUIDs are
///   kept.
/// * All patch ModOps and top-level comments are appended to the base.
///
/// Fixes: matching is keyed on each ModOp's own asset GUID instead of any
/// nested `//Standard/GUID`, so a trigger or nested Standard can no longer
/// delete unrelated operations; no line scanner, no infinite loop on a patch
/// without `<ModOps>`, no truncation at `</ModOps>`.
pub fn add_file_documents(
    base: &mut Document,
    patch: &Document,
) -> Result<AddFileReport, ExportError> {
    let mut report = AddFileReport::default();
    let base_root = match base.root_element() {
        Some(root) if base.name(root) == Some("ModOps") => root,
        Some(root) => {
            return Err(ExportError::InvalidInput(format!(
                "XMLADDFILE base root must be <ModOps>, found <{}>",
                base.name(root).unwrap_or("?")
            )));
        }
        None => {
            *base =
                Document::parse("<?xml version=\"1.0\"?>\n<ModOps>\n<!-- MENU -->\n</ModOps>\n")?;
            report.created_base = true;
            base.root_element().ok_or_else(|| {
                ExportError::InvalidInput("internal: base root missing".to_owned())
            })?
        }
    };
    let patch_root = root_named(patch, "ModOps")?;
    let patch_ops = modop_nodes(patch, patch_root);
    let mut patched: BTreeSet<String> = BTreeSet::new();
    for &op in &patch_ops {
        if let Some(guid) = modop_asset_guid(patch, op) {
            patched.insert(normalize_guid_text(&guid));
        }
    }

    // 1. Remove base ModOps replaced by the patch.
    let base_ops = modop_nodes(base, base_root);
    for op in base_ops {
        if let Some(guid) = modop_asset_guid(base, op)
            && patched.contains(&normalize_guid_text(&guid))
        {
            remove_node_with_indent(base, op)?;
            report.removed_modops += 1;
        }
    }

    // 2. Append the patch's ModOps and top-level comments in source order.
    let source_order: Vec<NodeId> = patch.children(patch_root).collect();
    for node in source_order {
        match patch.node_kind(node) {
            Some(NodeKind::Element) if patch.name(node) == Some("ModOp") => {
                if let Some(imported) = import_node(patch, node, base)? {
                    append_child_pretty(base, base_root, imported, "")?;
                    report.appended_modops += 1;
                }
            }
            Some(NodeKind::Comment) => {
                if let Some(imported) = import_node(patch, node, base)? {
                    append_child_pretty(base, base_root, imported, "")?;
                    report.appended_comments += 1;
                }
            }
            _ => {}
        }
    }
    report.patched_guids = patched.into_iter().collect();
    report.base_xml = base.to_string();
    Ok(report)
}

/// The last step of `SAVEITEM` (57235-57248): the user's own effect lists that
/// the item uses become part of its mod (`XMLADDFILE`). Returns the GUIDs and
/// names of these lists.
pub(super) fn add_effect_lists(
    layout: &ExportLayout,
    assets_xml: &mut String,
) -> Result<Vec<(String, String)>, ExportError> {
    let mut document = Document::parse(assets_xml)?;
    let root = root_named(&document, "ModOps")?;
    let mut targets: Vec<String> = Vec::new();
    for list in document.descendants_named(root, "EffectTargets") {
        for item in document.children_named(list, "Item") {
            let guid = document.child_text(item, "GUID").unwrap_or_default();
            let guid = normalize_guid_text(&guid);
            let own = guid.parse().is_ok_and(|guid: u32| guid >= BASE_GUID_LOWEST);
            if own && !targets.contains(&guid) {
                targets.push(guid);
            }
        }
    }
    let folder = layout.editor_files().join("_lEffectsMODs");
    let mut added = Vec::new();
    for guid in targets {
        let Some(file) = find_t_all_wrapper(&folder, &guid, true) else {
            continue;
        };
        let patch_bytes = read_bytes(&file)?;
        let patch = Document::parse_bytes(&patch_bytes).map_err(|source| ExportError::Xml {
            path: file.to_path_buf(),
            source,
        })?;
        let name = patch
            .descendants_named(patch.root(), "Standard")
            .find_map(|standard| patch.child_text(standard, "Name"));
        add_file_documents(&mut document, &patch)?;
        added.push((guid, name.unwrap_or_default().into_owned()));
    }
    if !added.is_empty() {
        *assets_xml = beautify_modops(&document.to_string())
            .map_err(|error| ExportError::InvalidInput(error.to_string()))?;
        assets_xml.push_str("\r\n");
    }
    Ok(added)
}
