//! Interpreter-rule parsing, the supported XPath subset and the
//! `InternalCompression` rule definition.
//!
//! `Interpreter::parse` reads FileDBReader interpreter XML (`<Converts>`,
//! `<Default>`, `<Convert>` and `<InternalCompression>` rules). The XPath
//! subset used by those rules and by the pipeline (`//` descendant paths with
//! name, `text()`, `self::`, `not(...)` and `position() mod 2` predicates) is
//! implemented as selection over the value tree.

use roxmltree::Document;

use super::convert::{Structure, TextEncoding, ValueType};
use super::xml::ValueTree;
use super::{Interpreter, InterpreterError};

#[derive(Debug, Clone)]
pub(super) struct ConvertRule {
    pub(super) path: String,
    pub(super) value_type: ValueType,
    pub(super) structure: Structure,
    pub(super) encoding: TextEncoding,
    pub(super) enum_entries: Vec<(String, String)>,
}

/// One `/Converts/InternalCompression/Element` rule.
///
/// The rule selects attribute nodes whose text is the raw hex of a nested
/// FileDB document. `interpret` expands them into nested XML; `export` folds
/// them back into raw bytes (serialized as
/// [`FileDbVersion`](crate::filedb::FileDbVersion) when exporting).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InternalCompressionRule {
    pub(super) path: String,
    pub(super) compression_version: i32,
    pub(super) replace_tag_names: Vec<(String, String)>,
}

impl InternalCompressionRule {
    /// XPath selecting the nodes that contain a nested hex FileDB.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// FileDB version used when the nested document is serialized on export.
    /// Defaults to `1` when the interpreter omits `CompressionVersion`.
    pub fn compression_version(&self) -> i32 {
        self.compression_version
    }

    /// `(Original, Replacement)` name pairs from `ReplaceTagNames`.
    pub fn replace_tag_names(&self) -> &[(String, String)] {
        &self.replace_tag_names
    }
}

impl Interpreter {
    pub fn parse(xml: &str) -> Result<Self, InterpreterError> {
        let document =
            Document::parse(xml).map_err(|error| InterpreterError::Xml(error.to_string()))?;
        let root = document.root_element();
        if root.tag_name().name() != "Converts" {
            return Err(InterpreterError::Xml(
                "root element is not <Converts>".into(),
            ));
        }
        let default = root
            .children()
            .find(|node| node.is_element() && node.tag_name().name() == "Default")
            .and_then(|node| node.attribute("Type"))
            .map(ValueType::parse)
            .transpose()?;
        let mut rules = Vec::new();
        for group in root
            .children()
            .filter(|node| node.is_element() && node.tag_name().name() == "Converts")
        {
            for node in group
                .children()
                .filter(|node| node.is_element() && node.tag_name().name() == "Convert")
            {
                let Some(path) = node.attribute("Path") else {
                    return Err(InterpreterError::Xml("Convert without Path".into()));
                };
                let Some(value_type) = node.attribute("Type") else {
                    return Err(InterpreterError::Xml(format!(
                        "Convert {path:?} without Type"
                    )));
                };
                let structure = match node.attribute("Structure").unwrap_or("Default") {
                    "Default" | "" => Structure::Default,
                    "List" => Structure::List,
                    "Cdata" => Structure::Cdata,
                    other => {
                        return Err(InterpreterError::Unsupported(format!(
                            "Structure={other} in {path:?}"
                        )));
                    }
                };
                let encoding = TextEncoding::parse(node.attribute("Encoding"))?;
                let mut enum_entries = Vec::new();
                for enum_node in node
                    .children()
                    .filter(|node| node.is_element() && node.tag_name().name() == "Enum")
                {
                    for entry in enum_node
                        .children()
                        .filter(|node| node.is_element() && node.tag_name().name() == "Entry")
                    {
                        let (Some(value), Some(name)) =
                            (entry.attribute("Value"), entry.attribute("Name"))
                        else {
                            return Err(InterpreterError::Xml(format!(
                                "Enum entry without Value/Name in {path:?}"
                            )));
                        };
                        enum_entries.push((value.to_owned(), name.to_owned()));
                    }
                }
                rules.push(ConvertRule {
                    path: path.to_owned(),
                    value_type: ValueType::parse(value_type)?,
                    structure,
                    encoding,
                    enum_entries,
                });
            }
        }
        let mut internal_compressions = Vec::new();
        for group in root
            .children()
            .filter(|node| node.is_element() && node.tag_name().name() == "InternalCompression")
        {
            for node in group
                .children()
                .filter(|node| node.is_element() && node.tag_name().name() == "Element")
            {
                let Some(path) = node.attribute("Path") else {
                    return Err(InterpreterError::Xml(
                        "InternalCompression Element without Path".into(),
                    ));
                };
                let compression_version = match node.attribute("CompressionVersion") {
                    Some(raw) => raw.trim().parse::<i32>().map_err(|_| {
                        InterpreterError::Xml(format!(
                            "invalid CompressionVersion {raw:?} in InternalCompression {path:?}"
                        ))
                    })?,
                    None => 1,
                };
                let mut replace_tag_names = Vec::new();
                if let Some(replacing) = node
                    .children()
                    .find(|node| node.is_element() && node.tag_name().name() == "ReplaceTagNames")
                {
                    for entry in replacing
                        .children()
                        .filter(|node| node.is_element() && node.tag_name().name() == "Entry")
                    {
                        let (Some(original), Some(replacement)) =
                            (entry.attribute("Original"), entry.attribute("Replacement"))
                        else {
                            return Err(InterpreterError::Xml(format!(
                                "ReplaceTagNames Entry without Original/Replacement in {path:?}"
                            )));
                        };
                        // The recovered implementation stores these in a
                        // bidirectional dictionary: neither keys nor values
                        // may repeat within one rule.
                        if replace_tag_names
                            .iter()
                            .any(|(key, value)| key == original || value == replacement)
                        {
                            return Err(InterpreterError::Xml(format!(
                                "duplicate ReplaceTagNames Entry {original:?} -> {replacement:?} in {path:?}"
                            )));
                        }
                        replace_tag_names.push((original.to_owned(), replacement.to_owned()));
                    }
                }
                internal_compressions.push(InternalCompressionRule {
                    path: path.to_owned(),
                    compression_version,
                    replace_tag_names,
                });
            }
        }
        Ok(Self {
            default,
            rules,
            internal_compressions,
        })
    }

    /// The `/Converts/InternalCompression/Element` rules in document order.
    pub fn internal_compression_rules(&self) -> &[InternalCompressionRule] {
        &self.internal_compressions
    }
}

#[derive(Debug)]
struct Segment {
    name: Option<String>, // None = wildcard '*'
    predicates: Vec<String>,
}

impl ValueTree {
    pub(super) fn select(&self, path: &str) -> Result<Vec<usize>, InterpreterError> {
        let Some(rest) = path.strip_prefix("//") else {
            return Err(InterpreterError::BadXPath {
                path: path.into(),
                reason: "only descendant-or-self paths starting with // are supported".into(),
            });
        };
        let segments: Vec<Segment> = rest
            .split('/')
            .map(parse_segment)
            .collect::<Result<_, _>>()
            .map_err(|reason| InterpreterError::BadXPath {
                path: path.into(),
                reason,
            })?;
        let Some(first) = segments.first() else {
            return Err(InterpreterError::BadXPath {
                path: path.into(),
                reason: "empty path".into(),
            });
        };
        if first
            .predicates
            .iter()
            .any(|predicate| predicate.contains("position()"))
        {
            return Err(InterpreterError::BadXPath {
                path: path.into(),
                reason: "position() in a leading descendant step is not supported".into(),
            });
        }
        let mut current = Vec::new();
        let mut pending: Vec<usize> = self.roots.iter().rev().copied().collect();
        let mut all_descendants = Vec::new();
        while let Some(id) = pending.pop() {
            all_descendants.push(id);
            for &child in self.nodes[id].children.iter().rev() {
                pending.push(child);
            }
        }
        for id in all_descendants {
            if self.matches_name(id, first) && self.matches_predicates(id, &first.predicates, 1)? {
                current.push(id);
            }
        }
        for segment in &segments[1..] {
            let mut next = Vec::new();
            for &parent in &current {
                let candidates: Vec<usize> = self.nodes[parent]
                    .children
                    .iter()
                    .copied()
                    .filter(|&id| self.matches_name(id, segment))
                    .collect();
                for (index, id) in candidates.into_iter().enumerate() {
                    if self.matches_predicates(id, &segment.predicates, index + 1)? {
                        next.push(id);
                    }
                }
            }
            current = next;
        }
        Ok(current)
    }

    fn matches_name(&self, id: usize, segment: &Segment) -> bool {
        match &segment.name {
            None => true,
            Some(name) => self.nodes[id].name == *name,
        }
    }

    fn matches_predicates(
        &self,
        id: usize,
        predicates: &[String],
        position: usize,
    ) -> Result<bool, InterpreterError> {
        for predicate in predicates {
            if !self.matches_predicate(id, predicate, position)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn matches_predicate(
        &self,
        id: usize,
        predicate: &str,
        position: usize,
    ) -> Result<bool, InterpreterError> {
        let predicate = predicate.trim();
        let node = &self.nodes[id];
        if predicate == "text()" {
            return Ok(node.value.is_some());
        }
        if let Some(inner) = predicate
            .strip_prefix("not(self::")
            .and_then(|value| value.strip_suffix(')'))
        {
            return Ok(node.name != inner);
        }
        if let Some(rest) = predicate.strip_prefix("self::") {
            return Ok(rest.split(" or self::").any(|name| name == node.name));
        }
        if let Some(inner) = predicate
            .strip_prefix("not(")
            .and_then(|value| value.strip_suffix(')'))
        {
            return Ok(!self.has_child(id, inner));
        }
        if let Some(expected) = predicate.strip_prefix("position() mod 2 = ") {
            let expected: usize = expected.parse().map_err(|_| InterpreterError::BadXPath {
                path: predicate.into(),
                reason: "invalid position predicate".into(),
            })?;
            return Ok(position % 2 == expected);
        }
        if is_xml_name(predicate) {
            return Ok(self.has_child(id, predicate));
        }
        Err(InterpreterError::Unsupported(format!(
            "XPath predicate {predicate:?}"
        )))
    }

    fn has_child(&self, id: usize, name: &str) -> bool {
        self.nodes[id]
            .children
            .iter()
            .any(|&child| self.nodes[child].name == name)
    }
}

fn parse_segment(raw: &str) -> Result<Segment, String> {
    if raw.is_empty() {
        return Err("empty path segment".into());
    }
    let mut name = None;
    let mut predicates = Vec::new();
    let (name_part, mut rest) = if let Some(index) = raw.find('[') {
        (&raw[..index], &raw[index..])
    } else {
        (raw, "")
    };
    if name_part != "*" {
        if !is_xml_name(name_part) {
            return Err(format!("unsupported path segment name {name_part:?}"));
        }
        name = Some(name_part.to_owned());
    }
    while !rest.is_empty() {
        if !rest.starts_with('[') {
            return Err(format!("unexpected text {rest:?} after segment name"));
        }
        let Some(close) = rest.find(']') else {
            return Err("unterminated predicate".into());
        };
        predicates.push(rest[1..close].to_owned());
        rest = &rest[close + 1..];
    }
    Ok(Segment { name, predicates })
}

pub(super) fn is_xml_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filedb_interp::xml::VNode;

    #[test]
    fn xpath_subset_handles_real_predicates() {
        let tree = ValueTree {
            nodes: vec![
                VNode {
                    name: "Root".into(),
                    value: None,
                    children: vec![1, 2, 3],
                    unconverted: false,
                },
                VNode {
                    name: "None".into(),
                    value: Some("AA".into()),
                    children: vec![],
                    unconverted: false,
                },
                VNode {
                    name: "None".into(),
                    value: Some("BB".into()),
                    children: vec![],
                    unconverted: false,
                },
                VNode {
                    name: "Item".into(),
                    value: None,
                    children: vec![4],
                    unconverted: false,
                },
                VNode {
                    name: "Count".into(),
                    value: Some("01".into()),
                    children: vec![],
                    unconverted: false,
                },
            ],
            roots: vec![0],
        };
        assert_eq!(
            tree.select("//Root/None[position() mod 2 = 0]").unwrap(),
            [2]
        );
        assert_eq!(tree.select("//*[not(self::Flags)]/Count").unwrap(), [4]);
        assert_eq!(tree.select("//None[text()]").unwrap().len(), 2);
        assert_eq!(tree.select("//Item[not(Nope)]").unwrap(), [3]);
    }
}
