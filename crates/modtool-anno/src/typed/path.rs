//! Asset-relative paths over the tolerant DOM.

use std::fmt;
use std::str::FromStr;

use modtool_core::asset_xml::{Document, NodeId};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::TypedError;
use super::util::is_valid_element_name;

/// One step of an [`AssetPath`]: an element name plus the 0-based index among
/// same-named direct children of the current element. Index `0` is the first
/// matching child and is omitted when the path is displayed.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PathSegment {
    pub name: String,
    pub index: usize,
}

impl PathSegment {
    pub fn new(name: impl Into<String>, index: usize) -> Self {
        Self {
            name: name.into(),
            index,
        }
    }
}

/// An asset-relative path such as `Values/Cost/Costs/Item[1]/Amount`.
///
/// Paths always address elements below an `<Asset>` node. The root path
/// [`AssetPath::root`] (displayed as `/`) addresses the asset element itself
/// and is only meaningful for the low-level helpers.
///
/// Parsing accepts an optional leading `/`; indexes are 0-based and written
/// `[n]`. The textual form (via [`fmt::Display`]) is also the serde
/// representation, so diagnostics and edit logs serialize as plain strings.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AssetPath {
    segments: Vec<PathSegment>,
}

impl AssetPath {
    /// Parse a slash-separated path. Names are validated as XML element names
    /// (letters, digits, `_`, `-`, `.`, `:`), indexes must be non-negative
    /// decimal integers.
    pub fn parse(input: &str) -> Result<Self, TypedError> {
        let trimmed = input.trim();
        if trimmed == "/" {
            return Ok(Self::root());
        }
        let body = trimmed.trim_start_matches('/');
        if body.is_empty() {
            return Err(TypedError::InvalidPath {
                input: input.to_owned(),
                reason: "path is empty".to_owned(),
            });
        }
        let mut segments = Vec::new();
        for raw in body.split('/') {
            segments.push(parse_segment(raw, input)?);
        }
        Ok(Self { segments })
    }

    /// Build a path from plain element names (all indexes `0`).
    ///
    /// This is a convenience constructor for trusted names; untrusted input
    /// should go through [`AssetPath::parse`] so invalid names are rejected.
    pub fn from_names<I, S>(names: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        Self {
            segments: names
                .into_iter()
                .map(|name| PathSegment::new(name.as_ref(), 0))
                .collect(),
        }
    }

    /// The root path addressing the `<Asset>` element itself (displayed `/`).
    pub fn root() -> Self {
        Self {
            segments: Vec::new(),
        }
    }

    pub fn segments(&self) -> &[PathSegment] {
        &self.segments
    }

    pub fn len(&self) -> usize {
        self.segments.len()
    }

    pub fn is_empty(&self) -> bool {
        self.segments.is_empty()
    }

    /// Append a plain element step (index `0`).
    pub fn child(&self, name: &str) -> Self {
        let mut path = self.clone();
        path.push_segment(name, 0);
        path
    }

    /// Append an indexed element step, e.g. `item("Item", 2)`.
    pub fn item(&self, name: &str, index: usize) -> Self {
        let mut path = self.clone();
        path.push_segment(name, index);
        path
    }

    /// Path of the parent element; `None` for the root path.
    pub fn parent(&self) -> Option<Self> {
        if self.segments.is_empty() {
            return None;
        }
        let mut segments = self.segments.clone();
        segments.pop();
        Some(Self { segments })
    }

    pub(crate) fn push_segment(&mut self, name: &str, index: usize) {
        self.segments.push(PathSegment::new(name, index));
    }
}

impl fmt::Display for AssetPath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.segments.is_empty() {
            return formatter.write_str("/");
        }
        for (position, segment) in self.segments.iter().enumerate() {
            if position > 0 {
                formatter.write_str("/")?;
            }
            formatter.write_str(&segment.name)?;
            if segment.index != 0 {
                write!(formatter, "[{}]", segment.index)?;
            }
        }
        Ok(())
    }
}

impl FromStr for AssetPath {
    type Err = TypedError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        Self::parse(input)
    }
}

impl TryFrom<&str> for AssetPath {
    type Error = TypedError;

    fn try_from(input: &str) -> Result<Self, Self::Error> {
        Self::parse(input)
    }
}

impl Serialize for AssetPath {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for AssetPath {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        AssetPath::parse(&text).map_err(serde::de::Error::custom)
    }
}

fn parse_segment(raw: &str, input: &str) -> Result<PathSegment, TypedError> {
    let text = raw.trim();
    if text.is_empty() {
        return Err(TypedError::InvalidPath {
            input: input.to_owned(),
            reason: "path contains an empty segment".to_owned(),
        });
    }
    if let Some(open) = text.find('[') {
        if !text.ends_with(']') {
            return Err(TypedError::InvalidPath {
                input: input.to_owned(),
                reason: format!("unterminated list index in segment {text:?}"),
            });
        }
        let name = text[..open].trim();
        let index_text = &text[open + 1..text.len() - 1];
        if index_text.is_empty() || !index_text.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(TypedError::InvalidPath {
                input: input.to_owned(),
                reason: format!(
                    "list index in segment {text:?} must be a non-negative decimal integer"
                ),
            });
        }
        let index = index_text
            .parse::<usize>()
            .map_err(|_| TypedError::InvalidPath {
                input: input.to_owned(),
                reason: format!("list index in segment {text:?} is out of range"),
            })?;
        if !is_valid_element_name(name) {
            return Err(TypedError::InvalidPath {
                input: input.to_owned(),
                reason: format!("invalid XML element name {name:?}"),
            });
        }
        Ok(PathSegment::new(name, index))
    } else {
        if !is_valid_element_name(text) {
            return Err(TypedError::InvalidPath {
                input: input.to_owned(),
                reason: format!("invalid XML element name {text:?}"),
            });
        }
        Ok(PathSegment::new(text, 0))
    }
}

/// Resolve `path` relative to `root` (the asset element), following direct
/// children only. Returns `None` when any step is missing or the index is out
/// of range.
pub(crate) fn resolve_node(document: &Document, root: NodeId, path: &AssetPath) -> Option<NodeId> {
    let mut current = root;
    for segment in path.segments() {
        current = document
            .children_named(current, &segment.name)
            .nth(segment.index)?;
    }
    Some(current)
}

/// Compute the canonical (indexed) path of `node` below `root`.
pub(crate) fn path_of(document: &Document, root: NodeId, node: NodeId) -> Option<AssetPath> {
    let mut segments = Vec::new();
    let mut current = node;
    while current != root {
        let parent = document.parent(current)?;
        let name = document.name(current)?.to_owned();
        let index = document
            .children_named(parent, &name)
            .take_while(|&child| child != current)
            .count();
        segments.push(PathSegment::new(name, index));
        current = parent;
    }
    segments.reverse();
    Some(AssetPath { segments })
}

/// Collect every node matched by a name pattern where `*` matches any direct
/// child element. All matching siblings are returned (unlike [`resolve_node`],
/// which selects one indexed child); results are in document order.
pub(crate) fn matching_nodes(document: &Document, root: NodeId, pattern: &[&str]) -> Vec<NodeId> {
    let mut current = vec![root];
    for step in pattern {
        let mut next = Vec::new();
        for &node in &current {
            for child in document.child_elements(node) {
                if *step == "*" || document.name(child) == Some(*step) {
                    next.push(child);
                }
            }
        }
        current = next;
        if current.is_empty() {
            break;
        }
    }
    current
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_displays_asset_paths() {
        let path = AssetPath::parse("Values/Cost/Costs/Item[2]/Amount").unwrap();
        assert_eq!(path.len(), 5);
        assert_eq!(path.segments()[3], PathSegment::new("Item", 2));
        assert_eq!(path.to_string(), "Values/Cost/Costs/Item[2]/Amount");
        assert_eq!(
            AssetPath::parse("/Values/Standard/Name")
                .unwrap()
                .to_string(),
            "Values/Standard/Name"
        );
        assert_eq!(
            AssetPath::parse("Values/Standard/Name[0]")
                .unwrap()
                .to_string(),
            "Values/Standard/Name"
        );
        assert_eq!(AssetPath::parse("/").unwrap(), AssetPath::root());
        assert_eq!(AssetPath::root().to_string(), "/");
        let child = AssetPath::from_names(["Values", "Product"]).item("ProductionRegions", 1);
        assert_eq!(child.to_string(), "Values/Product/ProductionRegions[1]");
        assert_eq!(child.parent().unwrap().to_string(), "Values/Product");
        assert_eq!(AssetPath::root().parent(), None);
    }

    #[test]
    fn rejects_malformed_paths() {
        for bad in [
            "",
            "   ",
            "Values//Name",
            "Values/Standard/Name[",
            "Values/Standard/Name[]",
            "Values/Standard/Name[-1]",
            "Values/Standard/Name[x]",
            "Values/Standard/Na me",
            "Values/Standard/[0]",
            "Values/Standard/Name[0]x",
        ] {
            let error = AssetPath::parse(bad).unwrap_err();
            assert!(
                matches!(error, TypedError::InvalidPath { .. }),
                "{bad:?} produced {error:?}"
            );
        }
    }

    #[test]
    fn serializes_as_string() {
        let path = AssetPath::parse("Values/Product/ProductionRegions/Item[1]/RegionType").unwrap();
        let json = serde_json::to_string(&path).unwrap();
        assert_eq!(
            json,
            "\"Values/Product/ProductionRegions/Item[1]/RegionType\""
        );
        assert_eq!(serde_json::from_str::<AssetPath>(&json).unwrap(), path);
    }
}
