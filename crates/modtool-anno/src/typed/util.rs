//! Small parsing helpers shared by projections, reads and validation.

use std::borrow::Cow;

use modtool_core::asset_xml::{Document, NodeId, NodeKind};

/// Split a semicolon-separated value (`Moderate;Colony01`, `Railway;Street`)
/// into trimmed, non-empty tokens. Empty input yields an empty list.
pub fn split_semicolon_list(value: &str) -> Vec<String> {
    value
        .split(';')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Join values with `;`, trimming and dropping empty entries. This is the
/// inverse of [`split_semicolon_list`] for values written by the editors
/// (`AssociatedRegion`, `PathLayer`, `SocketAllocation`, ...).
pub fn join_semicolon_list<I, S>(values: I) -> String
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    values
        .into_iter()
        .map(|value| value.as_ref().trim().to_owned())
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>()
        .join(";")
}

/// Whether `name` is a plain XML element name accepted by the asset paths and
/// by `Document::new_element` for the ASCII names found throughout Anno data.
pub(crate) fn is_valid_element_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_' || first == ':') {
        return false;
    }
    chars.all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.' | ':'))
}

/// Text content of `node` when it is a scalar (only text / CDATA children).
/// Returns `None` when the element has element children, comments or other
/// markup, so callers never silently discard nested content.
pub(crate) fn scalar_text<'a>(document: &'a Document, node: NodeId) -> Option<Cow<'a, str>> {
    for child in document.children(node) {
        match document.node_kind(child) {
            Some(NodeKind::Text) | Some(NodeKind::CData) => {}
            _ => return None,
        }
    }
    document.text_content(node)
}

pub(crate) fn is_scalar(document: &Document, node: NodeId) -> bool {
    scalar_text(document, node).is_some()
}

/// Trimmed text of the element at `path` relative to `base`, or `None` when
/// the path is missing. Present-but-empty elements yield `Some("")`.
pub(crate) fn text_at(document: &Document, base: NodeId, path: &[&str]) -> Option<String> {
    document
        .path_text(base, path)
        .map(|text| text.trim().to_owned())
}

pub(crate) fn opt_i64_at(document: &Document, base: NodeId, path: &[&str]) -> Option<i64> {
    text_at(document, base, path).and_then(|text| parse_i64(&text))
}

pub(crate) fn opt_f64_at(document: &Document, base: NodeId, path: &[&str]) -> Option<f64> {
    text_at(document, base, path).and_then(|text| parse_f64(&text))
}

pub(crate) fn opt_bool_at(document: &Document, base: NodeId, path: &[&str]) -> Option<bool> {
    text_at(document, base, path).and_then(|text| parse_bool(&text))
}

pub(crate) fn parse_i64(text: &str) -> Option<i64> {
    text.trim().parse::<i64>().ok()
}

pub(crate) fn parse_f64(text: &str) -> Option<f64> {
    text.trim()
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
}

pub(crate) fn parse_bool(text: &str) -> Option<bool> {
    match text.trim().to_ascii_lowercase().as_str() {
        "1" | "true" => Some(true),
        "0" | "false" => Some(false),
        _ => None,
    }
}

/// Trimmed text of the first direct child named `name`.
pub(crate) fn child_text_trimmed(
    document: &Document,
    parent: NodeId,
    name: &str,
) -> Option<String> {
    document
        .child_text(parent, name)
        .map(|text| text.trim().to_owned())
}

pub(crate) fn child_i64(document: &Document, parent: NodeId, name: &str) -> Option<i64> {
    document
        .child_text(parent, name)
        .and_then(|text| parse_i64(&text))
}

/// Value of a direct child addressed by a short path, parsed as `usize`.
/// Used for `VectorElement/InheritedIndex` placeholders in inherited assets.
pub(crate) fn child_usize_at(document: &Document, parent: NodeId, path: &[&str]) -> Option<usize> {
    document
        .path_text(parent, path)
        .and_then(|text| text.trim().parse::<usize>().ok())
}

/// Trimmed text of `field` on every direct `item_name` child of the element at
/// `list_path`. Empty values are dropped; missing paths yield an empty list.
pub(crate) fn list_field_texts(
    document: &Document,
    base: NodeId,
    list_path: &[&str],
    item_name: &str,
    field: &str,
) -> Vec<String> {
    let Some(container) = document.find_path(base, list_path) else {
        return Vec::new();
    };
    document
        .children_named(container, item_name)
        .filter_map(|item| child_text_trimmed(document, item, field))
        .filter(|value| !value.is_empty())
        .collect()
}
