//! "Shared helpers for the XML tree."

use super::*;

pub(super) fn is_insignificant_whitespace(text: &str) -> bool {
    text.chars().all(|c| matches!(c, ' ' | '\t' | '\r' | '\n'))
}

/// All elements in document order, including the root element.
pub(super) fn element_ids(document: &Document) -> impl Iterator<Item = NodeId> + '_ {
    document
        .root_element()
        .into_iter()
        .flat_map(move |root| std::iter::once(root).chain(document.descendants(root)))
        .filter(move |&node| document.node_kind(node) == Some(NodeKind::Element))
}

/// C# `//Assets/Asset` in document order: `<Asset>` definitions whose parent
/// is `<Assets>`.
pub(super) fn asset_definitions(document: &Document) -> impl Iterator<Item = NodeId> + '_ {
    element_ids(document).filter(move |&node| {
        document.name(node) == Some("Asset")
            && document
                .parent(node)
                .and_then(|parent| document.name(parent))
                == Some("Assets")
    })
}

/// Evaluate `//first/second/...` relative to a subtree root (the subtree root
/// itself may match `first`). Mirrors XPath absolute paths on a detached node
/// (used by `xmlGetValue(clone, "//...")` in C#).
pub(super) fn find_path_from_root(
    document: &Document,
    root: NodeId,
    segments: &[&str],
) -> Option<NodeId> {
    let (&first, rest) = segments.split_first()?;
    for candidate in std::iter::once(root).chain(document.descendants(root)) {
        if document.node_kind(candidate) != Some(NodeKind::Element)
            || document.name(candidate) != Some(first)
        {
            continue;
        }
        if rest.is_empty() {
            return Some(candidate);
        }
        if let Some(found) = follow_direct(document, candidate, rest) {
            return Some(found);
        }
    }
    None
}

/// Evaluate `//first/second/...` over the whole document.
pub(super) fn find_path_anywhere(document: &Document, segments: &[&str]) -> Option<NodeId> {
    let root = document.root_element()?;
    find_path_from_root(document, root, segments)
}

pub(super) fn follow_direct(
    document: &Document,
    mut node: NodeId,
    segments: &[&str],
) -> Option<NodeId> {
    for segment in segments {
        node = document.child(node, segment)?;
    }
    Some(node)
}

/// Text of a direct asset child path such as `Template`, `BaseAssetGUID`,
/// `Values/Standard/GUID` or `Values/Standard/Name`.
///
/// C# read these with `xmlGetValue(clone, "//...")`, which searched every
/// descendant of the asset and could pick a same-named element nested inside
/// another property. The direct path is the intended asset field (fixed).
pub(super) fn direct_asset_text(document: &Document, asset: NodeId, path: &[&str]) -> String {
    follow_direct(document, asset, path)
        .map(|node| csharp_inner_text(document, node))
        .unwrap_or_default()
}

/// C# `//Template[Name='x']/Properties` by name: the first matching Template
/// that has a direct Properties child (XPath skips one without it).
pub(super) fn template_properties(document: &Document) -> HashMap<String, NodeId> {
    let mut found = HashMap::new();
    for template in element_ids(document) {
        if document.name(template) == Some("Template")
            && let Some(name) = document.child(template, "Name")
            && let Some(properties) = document.child(template, "Properties")
        {
            found
                .entry(csharp_inner_text(document, name))
                .or_insert(properties);
        }
    }
    found
}

/// C# `//DefaultValues/<property name>`: the first child of that name in any
/// `DefaultValues` of properties.xml.
pub(super) fn property_defaults(document: &Document) -> HashMap<String, NodeId> {
    let mut found = HashMap::new();
    for defaults in element_ids(document) {
        if document.name(defaults) == Some("DefaultValues") {
            for property in document.child_elements(defaults) {
                if let Some(name) = document.name(property) {
                    found.entry(name.to_owned()).or_insert(property);
                }
            }
        }
    }
    found
}

/// C# `//Asset[Values/Standard/GUID=<guid>]`: first `<Asset>` (anywhere) with
/// a direct `Values/Standard/GUID` string value equal to `guid`.
///
/// The legacy code concatenated the raw argument into an XPath predicate; for
/// numeric GUIDs it was a numeric comparison and for non-numeric input it
/// threw. This port compares text literally (documented deviation).
pub(super) fn find_asset_by_guid(document: &Document, guid: &str) -> Option<NodeId> {
    for asset in element_ids(document) {
        if document.name(asset) != Some("Asset") {
            continue;
        }
        for values in document.children_named(asset, "Values") {
            for standard in document.children_named(values, "Standard") {
                for guid_node in document.children_named(standard, "GUID") {
                    if csharp_inner_text(document, guid_node) == guid {
                        return Some(asset);
                    }
                }
            }
        }
    }
    None
}

/// C# `InnerText` as produced by an `XmlDocument` loaded with the default
/// `PreserveWhitespace = false`: concatenates text/CDATA descendants while
/// ignoring whitespace-only text nodes (which the C# DOM removed on load).
/// `&`/`<` entities are decoded; comments and PIs are excluded.
pub fn csharp_inner_text(document: &Document, node: NodeId) -> String {
    let mut text = String::new();
    match document.node_kind(node) {
        Some(NodeKind::Text) | Some(NodeKind::CData) => {
            text.push_str(&document.text_content(node).unwrap_or_default());
        }
        Some(NodeKind::Element) => {
            for descendant in document.descendants(node) {
                match document.node_kind(descendant) {
                    Some(NodeKind::Text) => {
                        let value = document.text_content(descendant).unwrap_or_default();
                        if !is_insignificant_whitespace(&value) {
                            text.push_str(&value);
                        }
                    }
                    Some(NodeKind::CData) => {
                        text.push_str(&document.text_content(descendant).unwrap_or_default());
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
    text
}

/// C# `InnerXml.Contains("<")`: true when the element has any direct child
/// other than character data (element, comment, PI, CDATA, recovered markup).
pub(super) fn has_child_markup(document: &Document, node: NodeId) -> bool {
    document
        .children(node)
        .any(|child| document.node_kind(child) != Some(NodeKind::Text))
}

/// Import a subtree between tolerant DOM documents (there is no cross-document
/// clone in the core DOM). Whitespace-only text is skipped because the C#
/// DOM stripped it; elements, significant text, CDATA and comments are
/// preserved with all attributes. Processing instructions and tolerant
/// recovery nodes are skipped (documented deviation).
pub fn import_node(
    target: &mut Document,
    source: &Document,
    node: NodeId,
) -> Result<Option<NodeId>, XmlError> {
    match source.node_kind(node) {
        Some(NodeKind::Element) => {
            let Some(name) = source.name(node) else {
                return Ok(None);
            };
            let created = target.new_element(name)?;
            for attribute in source.attrs(node) {
                target.set_attr(created, attribute.name(), &attribute.value())?;
            }
            for child in source.children(node) {
                if let Some(cloned) = import_node(target, source, child)? {
                    target.append_child(created, cloned)?;
                }
            }
            Ok(Some(created))
        }
        Some(NodeKind::Text) => {
            let text = source.text_content(node).unwrap_or_default();
            if is_insignificant_whitespace(&text) {
                return Ok(None);
            }
            Ok(Some(target.new_text(&text)))
        }
        Some(NodeKind::CData) => Ok(Some(
            target.new_cdata(&source.text_content(node).unwrap_or_default()),
        )),
        Some(NodeKind::Comment) => {
            let content = source.comment(node).unwrap_or("");
            Ok(target.new_comment(content).ok())
        }
        _ => Ok(None),
    }
}

/// Import all children of `source_parent` into `target_parent`.
pub fn import_children(
    target: &mut Document,
    source: &Document,
    source_parent: NodeId,
    target_parent: NodeId,
) -> Result<(), XmlError> {
    for child in source.children(source_parent) {
        if let Some(cloned) = import_node(target, source, child)? {
            target.append_child(target_parent, cloned)?;
        }
    }
    Ok(())
}

/// Build the extraction wrapper (C# `extract_assets` lines 650-656 / 704-708):
/// `<ModOps><ModOp GUID='…' Type='replace' Path ='/'><Asset>…</Asset></ModOp></ModOps>`.
pub(super) fn build_asset_wrapper(
    source: &Document,
    asset: NodeId,
    guid: &str,
) -> Result<Document, XmlError> {
    let mut wrapper = Document::parse("<ModOps><ModOp></ModOp></ModOps>")?;
    let root = wrapper
        .root_element()
        .ok_or_else(|| XmlError::InvalidOperation("wrapper root missing".to_owned()))?;
    let modop = wrapper
        .child(root, "ModOp")
        .ok_or_else(|| XmlError::InvalidOperation("wrapper ModOp missing".to_owned()))?;
    // Attribute order matches the C# wrapper string: GUID, Type, Path.
    wrapper.set_attr(modop, "GUID", guid)?;
    wrapper.set_attr(modop, "Type", modtool_core::modop_type::REPLACE)?;
    wrapper.set_attr(modop, "Path", "/")?;
    let cloned = import_node(&mut wrapper, source, asset)?;
    if let Some(asset_node) = cloned {
        wrapper.append_child(modop, asset_node)?;
    }
    Ok(wrapper)
}

/// Build the merge base used by C# lines 373-384:
/// `<ModOps><ModOp GUID='…' Type='replace' Path ='/'><Asset><Template>…
/// </Template><Values></Values></Asset></ModOp></ModOps>`.
pub(super) fn build_merge_base(guid: &str, template: &str) -> Result<Document, XmlError> {
    let mut document = Document::parse("<ModOps><ModOp></ModOp></ModOps>")?;
    let root = document
        .root_element()
        .ok_or_else(|| XmlError::InvalidOperation("merge base root missing".to_owned()))?;
    let modop = document
        .child(root, "ModOp")
        .ok_or_else(|| XmlError::InvalidOperation("merge base ModOp missing".to_owned()))?;
    document.set_attr(modop, "GUID", guid)?;
    document.set_attr(modop, "Type", modtool_core::modop_type::REPLACE)?;
    document.set_attr(modop, "Path", "/")?;
    let asset = document.new_element("Asset")?;
    let template_node = document.new_element("Template")?;
    document.set_text_content(template_node, template)?;
    let values = document.new_element("Values")?;
    document.append_child(asset, template_node)?;
    document.append_child(asset, values)?;
    document.append_child(modop, asset)?;
    Ok(document)
}
