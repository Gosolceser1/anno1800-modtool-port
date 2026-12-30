//! `InternalCompression` expansion/export, `ByteCount` maintenance and nested
//! tag renames.
//!
//! On interpret, nodes selected by an `InternalCompression` rule hold the raw
//! hex of a nested FileDB document; that document is parsed (its version is
//! auto-detected) and attached as a `<Content>` child so ordinary conversion
//! rules can reach the inner fields. On export, the nested `<Content>` tree is
//! folded back into a nested FileDB document serialized with the rule's
//! `CompressionVersion`, written as upper-case hex, and a preceding
//! `ByteCount` sibling is updated with the serialized length. `ReplaceTagNames`
//! is applied forward on interpret and reversed on export for tags and
//! attributes.

use std::collections::HashMap;

use crate::filedb::{
    FileDbAttribute, FileDbDocument, FileDbNameId, FileDbNode, FileDbTag, FileDbVersion,
};

use super::convert::{decode_hex, hex_upper};
use super::xml::{VNode, ValueTree};
use super::{InternalCompressionRule, InterpreterError};
use crate::filedb_xml::is_xml_name;

/// Rename a nested FileDB tag/attribute name the way the interpreter does
/// (`Original` -> `Replacement`). Only an exact whole-name match is replaced.
fn apply_forward_tag_replacements(name: &str, replacements: &[(String, String)]) -> String {
    replacements
        .iter()
        .find(|(original, _)| original == name)
        .map_or_else(|| name.to_owned(), |(_, replacement)| replacement.clone())
}

/// Undo a `ReplaceTagNames` mapping when turning nested XML back into FileDB.
fn apply_reverse_tag_replacements(name: &str, replacements: &[(String, String)]) -> String {
    replacements
        .iter()
        .find(|(_, replacement)| replacement == name)
        .map_or_else(|| name.to_owned(), |(original, _)| original.clone())
}

fn nested_file_db_version(
    rule: &InternalCompressionRule,
) -> Result<FileDbVersion, InterpreterError> {
    let raw = rule.compression_version;
    let number = u8::try_from(raw).ok();
    number.and_then(FileDbVersion::from_number).ok_or_else(|| {
        InterpreterError::Unsupported(format!(
            "InternalCompression CompressionVersion {raw} at {:?}",
            rule.path
        ))
    })
}

impl ValueTree {
    /// Build the XML-shaped tree for one nested FileDB document, applying the
    /// rule's `ReplaceTagNames` map to every tag and attribute name. Invalid
    /// XML names are dropped with their subtree, like `XmlDocument.CreateElement`.
    fn from_nested_document(document: &FileDbDocument, replacements: &[(String, String)]) -> Self {
        let mut tree = Self {
            nodes: Vec::new(),
            roots: Vec::new(),
        };
        for node in document.roots() {
            if let Some(id) = tree.add_nested_node(node, replacements) {
                tree.roots.push(id);
            }
        }
        tree
    }

    fn add_nested_node(
        &mut self,
        node: &FileDbNode,
        replacements: &[(String, String)],
    ) -> Option<usize> {
        match node {
            FileDbNode::Tag(tag) => {
                let name = apply_forward_tag_replacements(&tag.name, replacements);
                if !is_xml_name(&name) {
                    return None;
                }
                let id = self.nodes.len();
                self.nodes.push(VNode {
                    name,
                    value: None,
                    children: Vec::new(),
                    unconverted: false,
                });
                let children: Vec<usize> = tag
                    .children
                    .iter()
                    .filter_map(|child| self.add_nested_node(child, replacements))
                    .collect();
                self.nodes[id].children = children;
                Some(id)
            }
            FileDbNode::Attribute(attribute) => {
                let name = apply_forward_tag_replacements(&attribute.name, replacements);
                if !is_xml_name(&name) {
                    return None;
                }
                let id = self.nodes.len();
                self.nodes.push(VNode {
                    name,
                    value: Some(hex_upper(&attribute.value)),
                    children: Vec::new(),
                    unconverted: false,
                });
                Some(id)
            }
        }
    }

    /// Expand every node selected by an InternalCompression rule: its raw hex
    /// text is parsed as a nested FileDB and replaced by `<Content>...</Content>`.
    pub(super) fn expand_internal_compression(
        &mut self,
        rule: &InternalCompressionRule,
    ) -> Result<(), InterpreterError> {
        let selected = self.select(&rule.path)?;
        for id in selected {
            let raw_hex =
                self.nodes[id]
                    .value
                    .clone()
                    .ok_or_else(|| InterpreterError::Conversion {
                        path: rule.path.clone(),
                        reason: "InternalCompression node has no text to decode as a nested FileDB"
                            .into(),
                    })?;
            if raw_hex.is_empty() {
                return Err(InterpreterError::Conversion {
                    path: rule.path.clone(),
                    reason: "InternalCompression node text is empty; expected nested FileDB hex"
                        .into(),
                });
            }
            let bytes = decode_hex(&raw_hex).map_err(|reason| InterpreterError::Conversion {
                path: rule.path.clone(),
                reason: format!("invalid nested FileDB hex: {reason}"),
            })?;
            let document =
                FileDbDocument::parse(&bytes).map_err(|error| InterpreterError::Conversion {
                    path: rule.path.clone(),
                    reason: format!("nested FileDB parse failed: {error}"),
                })?;
            let nested = ValueTree::from_nested_document(&document, &rule.replace_tag_names);
            self.splice_nested(id, nested);
        }
        Ok(())
    }

    /// Append `nested` below `target` as a `<Content>` child and turn `target`
    /// from a hex attribute leaf into an element.
    fn splice_nested(&mut self, target: usize, nested: ValueTree) {
        let offset = self.nodes.len();
        let ValueTree { nodes, roots } = nested;
        for mut node in nodes {
            for child in &mut node.children {
                *child += offset;
            }
            self.nodes.push(node);
        }
        let content_id = self.nodes.len();
        self.nodes.push(VNode {
            name: "Content".into(),
            value: None,
            children: roots.into_iter().map(|root| root + offset).collect(),
            unconverted: false,
        });
        self.nodes[target].value = None;
        self.nodes[target].children = vec![content_id];
    }

    /// Fold a nested `<Content>` tree back into raw FileDB bytes, put the hex
    /// into the selected node and refresh a preceding `ByteCount` sibling.
    pub(super) fn compress_internal_compression(
        &mut self,
        rule: &InternalCompressionRule,
    ) -> Result<(), InterpreterError> {
        let selected = self.select(&rule.path)?;
        for id in selected {
            let content = self.nodes[id]
                .children
                .iter()
                .copied()
                .find(|&child| self.nodes[child].name == "Content")
                .ok_or_else(|| InterpreterError::Conversion {
                    path: rule.path.clone(),
                    reason: "InternalCompression node has no ./Content child".into(),
                })?;
            let roots = self.nodes[content].children.clone();
            let document = NestedDocumentBuilder::new(&rule.replace_tag_names)
                .build(self, &roots)
                .map_err(|reason| InterpreterError::Conversion {
                    path: rule.path.clone(),
                    reason,
                })?;
            // The version is only needed once a node is actually serialized;
            // the recovered code reaches the writer only inside this loop.
            let version = nested_file_db_version(rule)?;
            let bytes = document.with_version(version).to_bytes().map_err(|error| {
                InterpreterError::Conversion {
                    path: rule.path.clone(),
                    reason: format!(
                        "cannot serialize nested FileDB v{}: {error}",
                        version.number()
                    ),
                }
            })?;
            let byte_count_sibling = self.preceding_byte_count_sibling(id);
            let data_hex = hex_upper(&bytes);
            if let Some(sibling) = byte_count_sibling {
                let byte_count =
                    i32::try_from(bytes.len()).map_err(|_| InterpreterError::Conversion {
                        path: rule.path.clone(),
                        reason: format!(
                            "nested FileDB is {} bytes, too large for an Int32 ByteCount",
                            bytes.len()
                        ),
                    })?;
                self.nodes[sibling].value = Some(hex_upper(&byte_count.to_le_bytes()));
                self.nodes[sibling].children.clear();
            }
            self.nodes[id].value = Some(data_hex);
            self.nodes[id].children.clear();
        }
        Ok(())
    }

    /// The recovered expression is `./preceding-sibling::ByteCount`, whose
    /// first node in document order is the earliest preceding `ByteCount`
    /// (in bundled data there is exactly one, immediately before `Data`).
    fn preceding_byte_count_sibling(&self, id: usize) -> Option<usize> {
        let parent = self.nodes.iter().find(|node| node.children.contains(&id))?;
        let position = parent.children.iter().position(|&child| child == id)?;
        parent.children[..position]
            .iter()
            .copied()
            .find(|&child| self.nodes[child].name == "ByteCount")
    }
}

/// Convert the nested `<Content>` subtree back into a FileDB document.
///
/// This builds the tree directly from the value tree so that `ReplaceTagNames`
/// can restore raw FileDB names containing characters that are not legal in
/// XML (for example `"Delayed Construction"`).
///
/// IDs and dictionary order follow this crate's raw `from_hex_xml` converter:
/// attributes are interned in document order and tags when they close (after
/// their children). The recovered FileDBReader `XmlFileDbConverter` instead
/// assigns tag IDs before recursing. Both produce semantically identical
/// FileDB; matching the crate's converter keeps nested bytes identical to
/// exporting the same `<Content>` XML at the top level (only opaque IDs and
/// dictionary order could differ from the .NET writer). The returned document
/// is tagged as v1; callers retag it with the rule's `CompressionVersion`
/// before serializing.
struct NestedDocumentBuilder<'a> {
    replacements: &'a [(String, String)],
    tag_ids: HashMap<String, u16>,
    tag_dictionary: Vec<FileDbNameId>,
    next_tag: u16,
    attribute_ids: HashMap<String, u16>,
    attribute_dictionary: Vec<FileDbNameId>,
    next_attribute: u16,
    node_count: usize,
    tag_count: usize,
    attribute_count: usize,
}

impl<'a> NestedDocumentBuilder<'a> {
    fn new(replacements: &'a [(String, String)]) -> Self {
        Self {
            replacements,
            tag_ids: HashMap::new(),
            tag_dictionary: Vec::new(),
            next_tag: 0,
            attribute_ids: HashMap::new(),
            attribute_dictionary: Vec::new(),
            next_attribute: 0,
            node_count: 0,
            tag_count: 0,
            attribute_count: 0,
        }
    }

    fn build(mut self, tree: &ValueTree, roots: &[usize]) -> Result<FileDbDocument, String> {
        let mut nodes = Vec::with_capacity(roots.len());
        for &root in roots {
            nodes.push(self.build_node(tree, root)?);
        }
        Ok(FileDbDocument::from_v1_parts(
            self.tag_dictionary,
            self.attribute_dictionary,
            nodes,
            self.node_count,
            self.tag_count,
            self.attribute_count,
        ))
    }

    fn intern_tag(&mut self, name: &str) -> Result<u16, String> {
        if name == "None" {
            return Ok(1);
        }
        if let Some(&id) = self.tag_ids.get(name) {
            return Ok(id);
        }
        let id = if self.next_tag == 0 { 2 } else { self.next_tag };
        if id == 0 || id >= 0x8000 {
            return Err("too many distinct tag names for nested FileDB".into());
        }
        self.next_tag = id.saturating_add(1);
        self.tag_ids.insert(name.to_owned(), id);
        self.tag_dictionary.push(FileDbNameId {
            name: name.to_owned(),
            id,
        });
        Ok(id)
    }

    fn intern_attribute(&mut self, name: &str) -> Result<u16, String> {
        if name == "None" {
            return Ok(0x8000);
        }
        if let Some(&id) = self.attribute_ids.get(name) {
            return Ok(id);
        }
        let id = if self.next_attribute == 0 {
            0x8001
        } else {
            self.next_attribute
        };
        if id < 0x8000 {
            return Err("too many distinct attribute names for nested FileDB".into());
        }
        self.next_attribute = id.saturating_add(1);
        self.attribute_ids.insert(name.to_owned(), id);
        self.attribute_dictionary.push(FileDbNameId {
            name: name.to_owned(),
            id,
        });
        Ok(id)
    }

    fn build_node(&mut self, tree: &ValueTree, id: usize) -> Result<FileDbNode, String> {
        let node = &tree.nodes[id];
        if let Some(text) = &node.value {
            if !node.children.is_empty() {
                return Err(format!(
                    "mixed content in nested XML element {:?}",
                    node.name
                ));
            }
            let value = decode_hex(text.trim()).map_err(|reason| {
                format!(
                    "invalid hex in nested XML element {:?}: {reason}",
                    node.name
                )
            })?;
            let name = apply_reverse_tag_replacements(&node.name, self.replacements);
            let id = self.intern_attribute(&name)?;
            self.node_count += 1;
            self.attribute_count += 1;
            Ok(FileDbNode::Attribute(FileDbAttribute { id, name, value }))
        } else {
            let mut children = Vec::with_capacity(node.children.len());
            for &child in &node.children {
                children.push(self.build_node(tree, child)?);
            }
            let name = apply_reverse_tag_replacements(&node.name, self.replacements);
            let id = self.intern_tag(&name)?;
            self.node_count += 1;
            self.tag_count += 1;
            Ok(FileDbNode::Tag(FileDbTag { id, name, children }))
        }
    }
}
