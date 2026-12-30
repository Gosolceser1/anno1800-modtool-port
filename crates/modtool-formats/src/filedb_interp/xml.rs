//! The in-memory XML-shaped value tree used by interpret/export, plus
//! interpreted XML rendering and parsing.
//!
//! `ValueTree::render` writes FileDBReader's typed XML form (including the
//! reversible `modtool-unconverted` and `modtool-empty-attribute` markers);
//! `ValueTree::parse` reads it back. Conversion and internal-compression
//! behaviour live in the sibling modules and operate on this tree.

use quick_xml::Reader;
use quick_xml::events::Event;

use crate::filedb::{FileDbDocument, FileDbNode};

use super::InterpreterError;
use super::convert::hex_upper;

#[derive(Debug)]
pub(super) struct VNode {
    pub(super) name: String,
    pub(super) value: Option<String>,
    pub(super) children: Vec<usize>,
    /// Reversible marker for a node whose conversion failed: export must leave
    /// it untouched (raw hex for a leaf, children for a container).
    pub(super) unconverted: bool,
}

#[derive(Debug)]
pub(super) struct ValueTree {
    pub(super) nodes: Vec<VNode>,
    pub(super) roots: Vec<usize>,
}

impl ValueTree {
    /// All nodes in document order (used to match XPath node-set order and to
    /// report fallbacks deterministically).
    pub(super) fn document_order(&self) -> Vec<usize> {
        let mut order = Vec::with_capacity(self.nodes.len());
        let mut stack: Vec<usize> = self.roots.iter().rev().copied().collect();
        while let Some(id) = stack.pop() {
            order.push(id);
            for &child in self.nodes[id].children.iter().rev() {
                stack.push(child);
            }
        }
        order
    }

    /// FileDBReader converts `XmlNode.InnerText`: a leaf's value, or the
    /// concatenation of all descendant leaf values for an element.
    pub(super) fn inner_text(&self, id: usize) -> String {
        let mut text = String::new();
        let mut stack = vec![id];
        while let Some(current) = stack.pop() {
            if let Some(value) = &self.nodes[current].value {
                text.push_str(value);
            } else {
                for &child in self.nodes[current].children.iter().rev() {
                    stack.push(child);
                }
            }
        }
        text
    }
}

impl ValueTree {
    pub(super) fn from_document(document: &FileDbDocument) -> Self {
        let mut tree = Self {
            nodes: Vec::new(),
            roots: Vec::new(),
        };
        for node in document.roots() {
            let id = tree.add_from_document(node);
            tree.roots.push(id);
        }
        tree
    }

    fn add_from_document(&mut self, node: &FileDbNode) -> usize {
        match node {
            FileDbNode::Tag(tag) => {
                let id = self.nodes.len();
                self.nodes.push(VNode {
                    name: tag.name.clone(),
                    value: None,
                    children: Vec::new(),
                    unconverted: false,
                });
                let children: Vec<usize> = tag
                    .children
                    .iter()
                    .map(|child| self.add_from_document(child))
                    .collect();
                self.nodes[id].children = children;
                id
            }
            FileDbNode::Attribute(attribute) => {
                let id = self.nodes.len();
                self.nodes.push(VNode {
                    name: attribute.name.clone(),
                    value: Some(hex_upper(&attribute.value)),
                    children: Vec::new(),
                    unconverted: false,
                });
                id
            }
        }
    }
}

impl ValueTree {
    pub(super) fn parse(xml: &str) -> Result<Self, InterpreterError> {
        struct Frame {
            name: String,
            is_content: bool,
            empty_attribute_marker: bool,
            unconverted: bool,
            text: String,
            children: Vec<usize>,
        }
        fn finish(frame: Frame, nodes: &mut Vec<VNode>) -> Result<usize, InterpreterError> {
            let value = if frame.empty_attribute_marker {
                if !frame.children.is_empty() || !frame.text.trim().is_empty() {
                    return Err(InterpreterError::Xml(format!(
                        "empty-attribute marker on non-empty element {:?}",
                        frame.name
                    )));
                }
                Some(String::new())
            } else if !frame.children.is_empty() {
                if !frame.text.trim().is_empty() {
                    return Err(InterpreterError::Unsupported(format!(
                        "mixed XML content in {:?}",
                        frame.name
                    )));
                }
                None
            } else if frame.text.trim().is_empty() {
                None
            } else {
                Some(frame.text)
            };
            let id = nodes.len();
            nodes.push(VNode {
                name: frame.name,
                value,
                children: frame.children,
                unconverted: frame.unconverted,
            });
            Ok(id)
        }

        let mut reader = Reader::from_str(xml);
        let mut nodes = Vec::new();
        let mut roots: Option<Vec<usize>> = None;
        let mut stack: Vec<Frame> = Vec::new();
        loop {
            let event = reader
                .read_event()
                .map_err(|error| InterpreterError::Xml(error.to_string()))?;
            match event {
                Event::Start(element) => {
                    let name = String::from_utf8(element.name().as_ref().to_vec())
                        .map_err(|_| InterpreterError::Xml("non-UTF-8 XML element name".into()))?;
                    let markers = element_markers(&element)?;
                    if stack.is_empty() {
                        if name != "Content" || roots.is_some() {
                            return Err(InterpreterError::Xml(
                                "interpreted XML root must be <Content>".into(),
                            ));
                        }
                        stack.push(Frame {
                            name,
                            is_content: true,
                            empty_attribute_marker: false,
                            unconverted: false,
                            text: String::new(),
                            children: Vec::new(),
                        });
                    } else {
                        if stack.len() > 256 {
                            return Err(InterpreterError::Unsupported(
                                "XML nesting exceeds supported depth".into(),
                            ));
                        }
                        stack.push(Frame {
                            name,
                            is_content: false,
                            empty_attribute_marker: markers.empty_attribute,
                            unconverted: markers.unconverted,
                            text: String::new(),
                            children: Vec::new(),
                        });
                    }
                }
                Event::Empty(element) => {
                    let name = String::from_utf8(element.name().as_ref().to_vec())
                        .map_err(|_| InterpreterError::Xml("non-UTF-8 XML element name".into()))?;
                    let markers = element_markers(&element)?;
                    if stack.is_empty() {
                        if name != "Content" || roots.is_some() {
                            return Err(InterpreterError::Xml(
                                "interpreted XML root must be <Content>".into(),
                            ));
                        }
                        roots = Some(Vec::new());
                    } else {
                        let id = finish(
                            Frame {
                                name,
                                is_content: false,
                                empty_attribute_marker: markers.empty_attribute,
                                unconverted: markers.unconverted,
                                text: String::new(),
                                children: Vec::new(),
                            },
                            &mut nodes,
                        )?;
                        stack.last_mut().unwrap().children.push(id);
                    }
                }
                Event::End(_) => {
                    let frame = stack
                        .pop()
                        .ok_or_else(|| InterpreterError::Xml("unexpected closing tag".into()))?;
                    if frame.is_content {
                        if !frame.text.trim().is_empty() {
                            return Err(InterpreterError::Xml(
                                "text directly inside <Content>".into(),
                            ));
                        }
                        roots = Some(frame.children);
                    } else {
                        let id = finish(frame, &mut nodes)?;
                        stack
                            .last_mut()
                            .ok_or_else(|| InterpreterError::Xml("orphan XML element".into()))?
                            .children
                            .push(id);
                    }
                }
                Event::Text(text) => {
                    let unescaped = text
                        .unescape()
                        .map_err(|error| InterpreterError::Xml(error.to_string()))?;
                    if let Some(frame) = stack.last_mut() {
                        frame.text.push_str(&unescaped);
                    } else if !unescaped.trim().is_empty() {
                        return Err(InterpreterError::Xml("text outside <Content>".into()));
                    }
                }
                Event::CData(text) => {
                    let decoded = String::from_utf8_lossy(text.as_ref()).into_owned();
                    if let Some(frame) = stack.last_mut() {
                        frame.text.push_str(&decoded);
                    }
                }
                Event::DocType(_) => {
                    return Err(InterpreterError::Unsupported(
                        "DOCTYPE in interpreted XML".into(),
                    ));
                }
                Event::Eof => break,
                _ => {}
            }
        }
        if !stack.is_empty() {
            return Err(InterpreterError::Xml("unterminated XML element".into()));
        }
        let roots = roots.ok_or_else(|| InterpreterError::Xml("missing <Content>".into()))?;
        Ok(Self { nodes, roots })
    }

    pub(super) fn render(&self) -> String {
        let mut out = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<Content>\n");
        for &root in &self.roots {
            self.render_node(root, 1, &mut out);
        }
        out.push_str("</Content>\n");
        out
    }

    fn render_node(&self, id: usize, depth: usize, out: &mut String) {
        let node = &self.nodes[id];
        let indent = "  ".repeat(depth);
        out.push_str(&indent);
        out.push('<');
        out.push_str(&node.name);
        if node.unconverted {
            out.push_str(" modtool-unconverted=\"true\"");
        }
        if let Some(value) = &node.value {
            if value.is_empty() {
                out.push_str(" modtool-empty-attribute=\"true\" />\n");
            } else {
                out.push('>');
                out.push_str(&xml_escape_text(value));
                out.push_str("</");
                out.push_str(&node.name);
                out.push_str(">\n");
            }
        } else if node.children.is_empty() {
            out.push_str(" />\n");
        } else {
            out.push_str(">\n");
            for &child in &node.children {
                self.render_node(child, depth + 1, out);
            }
            out.push_str(&indent);
            out.push_str("</");
            out.push_str(&node.name);
            out.push_str(">\n");
        }
    }
}

#[derive(Default)]
struct ElementMarkers {
    empty_attribute: bool,
    unconverted: bool,
}

/// Read this crate's reversible XML extension attributes. Unknown element
/// attributes are ignored, like `XmlDocument.Load` ignores them in the
/// original tool.
fn element_markers(
    element: &quick_xml::events::BytesStart<'_>,
) -> Result<ElementMarkers, InterpreterError> {
    let mut markers = ElementMarkers::default();
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|error| InterpreterError::Xml(error.to_string()))?;
        match attribute.key.as_ref() {
            b"modtool-empty-attribute" => {
                markers.empty_attribute =
                    parse_marker_value(attribute.value.as_ref(), "modtool-empty-attribute")?;
            }
            b"modtool-unconverted" => {
                markers.unconverted =
                    parse_marker_value(attribute.value.as_ref(), "modtool-unconverted")?;
            }
            _ => {}
        }
    }
    Ok(markers)
}

fn parse_marker_value(value: &[u8], name: &str) -> Result<bool, InterpreterError> {
    match value {
        b"true" => Ok(true),
        b"false" => Ok(false),
        _ => Err(InterpreterError::Xml(format!(
            "invalid {name} marker value"
        ))),
    }
}

fn xml_escape_text(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
