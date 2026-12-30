//! Reading and changing single entries of an asset.

use super::*;

/// Build a new child element with optional text and append it.
pub(super) fn append_child(doc: &mut Document, parent: NodeId, name: &str) -> EditorResult<NodeId> {
    let node = doc.new_element(name)?;
    doc.append_child(parent, node)?;
    Ok(node)
}

/// Build a new child element with text (if non-empty) and append it.
pub(super) fn append_leaf(
    doc: &mut Document,
    parent: NodeId,
    name: &str,
    value: &str,
) -> EditorResult<NodeId> {
    let node = append_child(doc, parent, name)?;
    if !value.is_empty() {
        doc.set_text_content(node, value)?;
    }
    Ok(node)
}

/// Find or create the direct child `name`.
fn ensure_child(doc: &mut Document, parent: NodeId, name: &str) -> EditorResult<NodeId> {
    if let Some(node) = doc.child(parent, name) {
        return Ok(node);
    }
    append_child(doc, parent, name)
}

/// Walk direct children by name.
pub(super) fn walk_path(doc: &Document, mut node: NodeId, path: &[&str]) -> Option<NodeId> {
    for segment in path {
        node = doc.child(node, segment)?;
    }
    Some(node)
}

/// Find or create a nested path below `root`.
pub(super) fn ensure_path(doc: &mut Document, root: NodeId, path: &[&str]) -> EditorResult<NodeId> {
    let mut node = root;
    for segment in path {
        node = ensure_child(doc, node, segment)?;
    }
    Ok(node)
}

/// Trimmed text of the first direct child `name`, treating empty as absent.
pub(super) fn leaf_value(doc: &Document, parent: NodeId, name: &str) -> Option<String> {
    let node = doc.child(parent, name)?;
    let text = doc.text_content(node)?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Trimmed text at a nested path, treating empty as absent.
pub(super) fn path_value(doc: &Document, root: NodeId, path: &[&str]) -> Option<String> {
    let node = walk_path(doc, root, path)?;
    let text = doc.text_content(node)?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Find the `<Values>` child of an asset.
pub(super) fn values_of(doc: &Document, asset: NodeId) -> Option<NodeId> {
    doc.child(asset, "Values")
}

/// Find an `<Asset>` by its `Values/Standard/GUID`.
pub(super) fn find_asset_node(doc: &Document, guid: &str) -> Option<NodeId> {
    for root in doc.root_elements() {
        if doc.name(root) == Some("Asset") && asset_guid(doc, root).as_deref() == Some(guid) {
            return Some(root);
        }
        for node in doc.descendants_named(root, "Asset") {
            if asset_guid(doc, node).as_deref() == Some(guid) {
                return Some(node);
            }
        }
    }
    None
}

/// GUID of an asset node.
pub(super) fn asset_guid(doc: &Document, asset: NodeId) -> Option<String> {
    path_value(doc, asset, &["Values", "Standard", "GUID"])
}

/// Template of an asset node.
pub(super) fn asset_template(doc: &Document, asset: NodeId) -> Option<String> {
    leaf_value(doc, asset, "Template")
}

/// Escape XML text for the few places where we build small fragments.
pub(super) fn escape_xml_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Escape an XML attribute value.
pub(super) fn escape_xml_attr(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Remove every direct child element named `name` from `parent`.
pub(super) fn remove_children_named(doc: &mut Document, parent: NodeId, name: &str) {
    let ids: Vec<NodeId> = doc.children_named(parent, name).collect();
    for id in ids {
        let _ = doc.remove(id);
    }
}

/// Whether an element can be pruned: no attributes, no element/comment/PI/CDATA
/// children and only whitespace text.
fn is_prunable_wrapper(doc: &Document, node: NodeId) -> bool {
    if doc.node_kind(node) != Some(NodeKind::Element) {
        return false;
    }
    if !doc.attrs(node).is_empty() {
        return false;
    }
    for child in doc.children(node) {
        match doc.node_kind(child) {
            Some(NodeKind::Text) => {
                if !doc
                    .text_content(child)
                    .map(|t| t.trim().is_empty())
                    .unwrap_or(true)
                {
                    return false;
                }
            }
            Some(NodeKind::Comment) | Some(NodeKind::ProcessingInstruction) => return false,
            Some(NodeKind::Element) | Some(NodeKind::CData) => return false,
            _ => return false,
        }
    }
    true
}

/// Remove empty wrapper elements that became empty after a leaf was deleted.
/// Stops before the section root (a direct child of `Values`) so empty
/// top-level sections such as `<DivingBellUpgrade/>` stay in place like the
/// real data.
fn prune_empty_wrappers(doc: &mut Document, values: NodeId, start: Option<NodeId>) {
    let mut current = start;
    while let Some(node) = current {
        if node == values || doc.parent(node) == Some(values) {
            break;
        }
        if !is_prunable_wrapper(doc, node) {
            break;
        }
        let parent = doc.parent(node);
        if doc.remove(node).is_err() {
            break;
        }
        current = parent;
    }
}

/// Find the existing container at `path` below `values`.
pub(super) fn existing_container(doc: &Document, values: NodeId, path: &[&str]) -> Option<NodeId> {
    walk_path(doc, values, path)
}

/// Remove the container at `path` if present and prune now-empty wrappers.
pub(super) fn remove_container(doc: &mut Document, values: NodeId, path: &[&str]) {
    if let Some(node) = existing_container(doc, values, path) {
        let parent = doc.parent(node);
        let _ = doc.remove(node);
        prune_empty_wrappers(doc, values, parent);
    }
}

/// Set or clear a plain leaf field under `path` below `values` (relative to
/// `Values`).  Returns `true` when the DOM changed.
pub(super) fn patch_text(
    doc: &mut Document,
    values: NodeId,
    path: &[&str],
    field: &str,
    current: &Option<String>,
    baseline: &Option<String>,
) -> EditorResult<bool> {
    let normalized_current = normalize_opt(current);
    let normalized_base = normalize_opt(baseline);
    if normalized_current == normalized_base {
        return Ok(false);
    }
    match normalized_current {
        None => {
            if let Some(parent) = existing_container(doc, values, path) {
                let targets: Vec<NodeId> = doc.children_named(parent, field).collect();
                for target in targets {
                    doc.remove(target)?;
                }
                prune_empty_wrappers(doc, values, Some(parent));
            }
            Ok(true)
        }
        Some(value) => {
            let parent = ensure_path(doc, values, path)?;
            let node = if let Some(existing) = doc.child(parent, field) {
                doc.set_text_content(existing, &value)?;
                existing
            } else {
                let node = append_child(doc, parent, field)?;
                doc.set_text_content(node, &value)?;
                node
            };
            let _ = node;
            Ok(true)
        }
    }
}

/// Normalize an optional field: empty/whitespace-only becomes `None`.
pub(super) fn normalize_opt(value: &Option<String>) -> Option<String> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

/// Set or clear a `Value`/`Percental` pair under `path` below `values`.
///
/// `ensure_percental`: when the field is written, also ensure
/// `<Percental>1</Percental>` (the legacy save code for this field).  When the
/// field is cleared, the sibling `Percental` is removed as well and the empty
/// wrapper pruned.
pub(super) fn patch_percental(
    doc: &mut Document,
    values: NodeId,
    path: &[&str],
    field: &str,
    current: &Option<String>,
    baseline: &Option<String>,
    ensure_percental: bool,
) -> EditorResult<bool> {
    let normalized_current = normalize_opt(current);
    let normalized_base = normalize_opt(baseline);
    if normalized_current == normalized_base {
        return Ok(false);
    }
    match normalized_current {
        None => {
            if let Some(parent) = existing_container(doc, values, path) {
                let targets: Vec<NodeId> = doc.children_named(parent, field).collect();
                for target in targets {
                    doc.remove(target)?;
                }
                if ensure_percental {
                    let percentals: Vec<NodeId> = doc.children_named(parent, "Percental").collect();
                    for target in percentals {
                        doc.remove(target)?;
                    }
                }
                prune_empty_wrappers(doc, values, Some(parent));
            }
            Ok(true)
        }
        Some(value) => {
            let parent = ensure_path(doc, values, path)?;
            if let Some(existing) = doc.child(parent, field) {
                doc.set_text_content(existing, &value)?;
            } else {
                let node = append_child(doc, parent, field)?;
                doc.set_text_content(node, &value)?;
            }
            if ensure_percental {
                if let Some(existing) = doc.child(parent, "Percental") {
                    doc.set_text_content(existing, "1")?;
                } else {
                    append_leaf(doc, parent, "Percental", "1")?;
                }
            }
            Ok(true)
        }
    }
}

/// Boolean leaf field written as `1`/`0` (or with a custom true value).
#[allow(clippy::too_many_arguments)]
pub(super) fn patch_bool(
    doc: &mut Document,
    values: NodeId,
    path: &[&str],
    field: &str,
    current: bool,
    baseline: bool,
    true_value: &str,
    false_is_removal: bool,
) -> EditorResult<bool> {
    if current == baseline {
        return Ok(false);
    }
    if current {
        let parent = ensure_path(doc, values, path)?;
        if let Some(existing) = doc.child(parent, field) {
            doc.set_text_content(existing, true_value)?;
        } else {
            append_leaf(doc, parent, field, true_value)?;
        }
    } else if false_is_removal {
        if let Some(parent) = existing_container(doc, values, path) {
            let targets: Vec<NodeId> = doc.children_named(parent, field).collect();
            for target in targets {
                doc.remove(target)?;
            }
            prune_empty_wrappers(doc, values, Some(parent));
        }
    } else {
        let parent = ensure_path(doc, values, path)?;
        if let Some(existing) = doc.child(parent, field) {
            doc.set_text_content(existing, "0")?;
        } else {
            append_leaf(doc, parent, field, "0")?;
        }
    }
    Ok(true)
}

/// Rebuild the `<Item>` list under `path` when the typed list changed.
///
/// Existing `<Item>` children are removed and the closure appends new ones
/// into the (reused, if present) container.  Other children/comments of the
/// container are left alone.  When `list_is_empty` and the container existed,
/// the container itself is removed unless `keep_container` is set.
pub(super) fn rebuild_item_list<F>(
    doc: &mut Document,
    values: NodeId,
    path: &[&str],
    list_is_empty: bool,
    build: F,
) -> EditorResult<()>
where
    F: FnOnce(&mut Document, NodeId) -> EditorResult<()>,
{
    let existing = existing_container(doc, values, path);
    if list_is_empty {
        if existing.is_some() {
            remove_container(doc, values, path);
        }
        return Ok(());
    }
    let container = match existing {
        Some(node) => node,
        None => ensure_path(doc, values, path)?,
    };
    remove_children_named(doc, container, "Item");
    build(doc, container)?;
    Ok(())
}

/// Rebuild a container with a custom child name (`CraftingCosts`/`AssemblyOptions`
/// both use `Item`, `PublicServiceOutputs` too).
pub(super) fn rebuild_named_list<F>(
    doc: &mut Document,
    values: NodeId,
    path: &[&str],
    child_name: &str,
    list_is_empty: bool,
    build: F,
) -> EditorResult<()>
where
    F: FnOnce(&mut Document, NodeId) -> EditorResult<()>,
{
    let existing = existing_container(doc, values, path);
    if list_is_empty {
        if existing.is_some() {
            remove_container(doc, values, path);
        }
        return Ok(());
    }
    let container = match existing {
        Some(node) => node,
        None => ensure_path(doc, values, path)?,
    };
    remove_children_named(doc, container, child_name);
    build(doc, container)?;
    Ok(())
}

/// Ensure a section container exists (used when writing a leaf into it).
pub(super) fn ensure_section(
    doc: &mut Document,
    values: NodeId,
    name: &str,
) -> EditorResult<NodeId> {
    ensure_child(doc, values, name)
}

/// Read an item list (`<Item>` children) with a closure extracting its fields.
pub(super) fn read_item_list<T, F>(
    doc: &Document,
    values: NodeId,
    path: &[&str],
    mut extract: F,
) -> Vec<T>
where
    F: FnMut(&Document, NodeId) -> Option<T>,
{
    let Some(container) = walk_path(doc, values, path) else {
        return Vec::new();
    };
    doc.children_named(container, "Item")
        .filter_map(|item| extract(doc, item))
        .collect()
}

/// Read a `Value` leaf inside `path`, optionally scaling when `Percental != 1`.
pub(super) fn read_value_with_percental(
    doc: &Document,
    values: NodeId,
    path: &[&str],
    field: &str,
    scale: bool,
) -> Option<String> {
    let node = walk_path(doc, values, path)?;
    let value = leaf_value(doc, node, field)?;
    if scale {
        let percental = leaf_value(doc, node, "Percental");
        scale_if_not_percental(&value, percental.as_deref())
    } else {
        Some(value)
    }
}

/// Set or remove a `Selection` boolean leaf.
pub(super) fn patch_optional_bool(
    doc: &mut Document,
    values: NodeId,
    path: &[&str],
    field: &str,
    current: Option<bool>,
    baseline: Option<bool>,
) -> EditorResult<bool> {
    if current == baseline {
        return Ok(false);
    }
    let current_value = current.map(|value| if value { "1" } else { "0" });
    // `None` is a removal; `Some("0")` is written explicitly.
    let base_value: Option<String> =
        baseline.map(|value| if value { "1" } else { "0" }.to_string());
    match current_value {
        Some(value) => {
            let parent = ensure_path(doc, values, path)?;
            if let Some(existing) = doc.child(parent, field) {
                doc.set_text_content(existing, value)?;
            } else {
                append_leaf(doc, parent, field, value)?;
            }
            Ok(true)
        }
        None => patch_text(doc, values, path, field, &None, &base_value),
    }
}
