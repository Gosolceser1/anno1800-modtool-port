//! Raw FileDB hex-XML interchange (`<Content>` wrapper), corresponding to the
//! recoverable part of FileDBReader's decompress/compress XML representation.
//!
//! In this representation a leaf element carries the uppercase hexadecimal
//! bytes of an attribute; an element with child elements is a tag. As in the
//! The original encoding cannot distinguish a zero-length attribute from an
//! empty tag. To keep round-trips lossless this Rust implementation writes
//! zero-length attributes with an explicit `modtool-empty-attribute="true"`
//! marker; the reader accepts that marker. Mixed content remains unsupported
//! and is reported as an explicit error rather than silently corrupted.

// Keep to the declared MSRV; `slice::as_chunks` is newer than Rust 1.88.
#![allow(clippy::chunks_exact_to_as_chunks)]

use std::collections::HashMap;

use quick_xml::Reader;
use quick_xml::events::Event;

use crate::filedb::{
    FileDbAttribute, FileDbDocument, FileDbError, FileDbNameId, FileDbNode, FileDbTag,
};

const RESERVED_TAG_NONE: u16 = 1;
const RESERVED_ATTRIBUTE_NONE: u16 = 0x8000;
const FIRST_TAG: u16 = 2;
const FIRST_ATTRIBUTE: u16 = 0x8001;
const MAX_XML_DEPTH: usize = 256;

impl FileDbDocument {
    /// Render a FileDB tree as the raw hex XML used by FileDBReader.
    pub fn to_hex_xml(&self) -> Result<String, FileDbError> {
        let mut out = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<Content>\n");
        for node in self.roots() {
            write_xml_node(node, 1, &mut out)?;
        }
        out.push_str("</Content>\n");
        Ok(out)
    }

    /// Parse raw hex XML into a new FileDB v1 tree.
    ///
    /// IDs and dictionary order are assigned in first-encounter order, like
    /// the original XML-to-FileDB converter. The resulting binary can be
    /// written with [`FileDbDocument::to_v1_bytes`].
    pub fn from_hex_xml(xml: &str) -> Result<Self, FileDbError> {
        let mut reader = Reader::from_str(xml);
        let mut builder = Builder::default();
        let mut stack: Vec<Frame> = Vec::new();
        let mut roots: Option<Vec<FileDbNode>> = None;

        loop {
            let event = reader
                .read_event()
                .map_err(|error| xml_error(error.to_string()))?;
            match event {
                Event::Start(element) => {
                    let name = element_name(element.name().as_ref())?;
                    let empty_attribute_marker = has_empty_attribute_marker(&element)?;
                    if stack.is_empty() {
                        if name != "Content" || roots.is_some() {
                            return Err(xml_error(
                                "the document root must be one <Content> wrapper",
                            ));
                        }
                        stack.push(Frame::content());
                    } else {
                        if stack.len() > MAX_XML_DEPTH {
                            return Err(xml_error("XML nesting exceeds the supported depth"));
                        }
                        let mut frame = Frame::element(name);
                        frame.empty_attribute_marker = empty_attribute_marker;
                        stack.push(frame);
                    }
                }
                Event::Empty(element) => {
                    let name = element_name(element.name().as_ref())?;
                    let empty_attribute_marker = has_empty_attribute_marker(&element)?;
                    if stack.is_empty() {
                        if name != "Content" || roots.is_some() {
                            return Err(xml_error(
                                "the document root must be one <Content> wrapper",
                            ));
                        }
                        roots = Some(Vec::new());
                    } else {
                        let mut frame = Frame::element(name);
                        frame.empty_attribute_marker = empty_attribute_marker;
                        let node = builder.finish(frame)?;
                        push_child(&mut stack, node);
                    }
                }
                Event::End(_) => {
                    let frame = stack
                        .pop()
                        .ok_or_else(|| xml_error("unexpected closing XML element"))?;
                    if frame.is_content {
                        if !frame.children.is_empty() && roots.is_some() {
                            return Err(xml_error("multiple <Content> wrapper elements"));
                        }
                        if !whitespace_only(&frame.text) {
                            return Err(xml_error("non-whitespace text directly inside <Content>"));
                        }
                        roots = Some(frame.children);
                    } else {
                        let node = builder.finish(frame)?;
                        push_child(&mut stack, node);
                    }
                }
                Event::Text(text) => {
                    if let Some(frame) = stack.last_mut() {
                        frame.text.extend_from_slice(text.as_ref());
                    } else if !whitespace_only(text.as_ref()) {
                        return Err(xml_error("text outside the <Content> wrapper"));
                    }
                }
                Event::CData(text) => {
                    if let Some(frame) = stack.last_mut() {
                        frame.text.extend_from_slice(text.as_ref());
                    } else if !whitespace_only(text.as_ref()) {
                        return Err(xml_error("text outside the <Content> wrapper"));
                    }
                }
                Event::DocType(_) => {
                    return Err(xml_error("DOCTYPE is not supported in raw FileDB XML"));
                }
                Event::Eof => break,
                // Declarations, comments and processing instructions carry no
                // FileDB value and are ignored in this raw representation.
                _ => {}
            }
        }

        if !stack.is_empty() {
            return Err(xml_error("unterminated XML element at end of document"));
        }
        let roots = roots.ok_or_else(|| xml_error("missing <Content> wrapper"))?;
        Ok(builder.finish_document(roots))
    }
}

fn xml_error(reason: impl Into<String>) -> FileDbError {
    FileDbError::Xml {
        reason: reason.into(),
    }
}

struct Frame {
    name: String,
    is_content: bool,
    empty_attribute_marker: bool,
    children: Vec<FileDbNode>,
    text: Vec<u8>,
}

impl Frame {
    fn content() -> Self {
        Self {
            name: "Content".into(),
            is_content: true,
            empty_attribute_marker: false,
            children: Vec::new(),
            text: Vec::new(),
        }
    }

    fn element(name: String) -> Self {
        Self {
            name,
            is_content: false,
            empty_attribute_marker: false,
            children: Vec::new(),
            text: Vec::new(),
        }
    }
}

fn push_child(stack: &mut [Frame], node: FileDbNode) {
    if let Some(parent) = stack.last_mut() {
        parent.children.push(node);
    }
}

fn element_name(bytes: &[u8]) -> Result<String, FileDbError> {
    let name = std::str::from_utf8(bytes)
        .map_err(|_| xml_error("element name is not valid UTF-8"))?
        .to_owned();
    if !is_valid_xml_name(&name) {
        return Err(xml_error(format!("invalid XML element name {name:?}")));
    }
    Ok(name)
}

#[derive(Default)]
struct Builder {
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

impl Builder {
    fn intern_tag(&mut self, name: &str) -> Result<u16, FileDbError> {
        if name == "None" {
            return Ok(RESERVED_TAG_NONE);
        }
        if let Some(&id) = self.tag_ids.get(name) {
            return Ok(id);
        }
        let id = if self.next_tag == 0 {
            FIRST_TAG
        } else {
            self.next_tag
        };
        if id == 0 || id >= RESERVED_ATTRIBUTE_NONE {
            return Err(xml_error("too many distinct tag names for FileDB v1"));
        }
        self.next_tag = id.saturating_add(1);
        self.tag_ids.insert(name.to_owned(), id);
        self.tag_dictionary.push(FileDbNameId {
            name: name.to_owned(),
            id,
        });
        Ok(id)
    }

    fn intern_attribute(&mut self, name: &str) -> Result<u16, FileDbError> {
        if name == "None" {
            return Ok(RESERVED_ATTRIBUTE_NONE);
        }
        if let Some(&id) = self.attribute_ids.get(name) {
            return Ok(id);
        }
        let id = if self.next_attribute == 0 {
            FIRST_ATTRIBUTE
        } else {
            self.next_attribute
        };
        if id < RESERVED_ATTRIBUTE_NONE {
            return Err(xml_error("too many distinct attribute names for FileDB v1"));
        }
        self.next_attribute = id.saturating_add(1);
        self.attribute_ids.insert(name.to_owned(), id);
        self.attribute_dictionary.push(FileDbNameId {
            name: name.to_owned(),
            id,
        });
        Ok(id)
    }

    fn finish(&mut self, frame: Frame) -> Result<FileDbNode, FileDbError> {
        debug_assert!(!frame.is_content);
        let trimmed = trim_ascii_whitespace(&frame.text);
        if frame.empty_attribute_marker {
            if !frame.children.is_empty() || !trimmed.is_empty() {
                return Err(xml_error(format!(
                    "zero-length attribute marker on non-empty element {:?}",
                    frame.name
                )));
            }
            let id = self.intern_attribute(&frame.name)?;
            self.node_count += 1;
            self.attribute_count += 1;
            Ok(FileDbNode::Attribute(FileDbAttribute {
                id,
                name: frame.name,
                value: Vec::new(),
            }))
        } else if !frame.children.is_empty() {
            if !trimmed.is_empty() {
                return Err(xml_error(format!(
                    "mixed content in FileDB XML element {:?}",
                    frame.name
                )));
            }
            let id = self.intern_tag(&frame.name)?;
            self.node_count += 1;
            self.tag_count += 1;
            Ok(FileDbNode::Tag(FileDbTag {
                id,
                name: frame.name,
                children: frame.children,
            }))
        } else if !trimmed.is_empty() {
            if trimmed.len() % 2 != 0 {
                return Err(xml_error(format!(
                    "odd-length hex value in FileDB XML element {:?}",
                    frame.name
                )));
            }
            let mut value = Vec::with_capacity(trimmed.len() / 2);
            for pair in trimmed.chunks_exact(2) {
                let high = hex_nibble(pair[0]).ok_or_else(|| {
                    xml_error(format!(
                        "invalid hex value in FileDB XML element {:?}",
                        frame.name
                    ))
                })?;
                let low = hex_nibble(pair[1]).ok_or_else(|| {
                    xml_error(format!(
                        "invalid hex value in FileDB XML element {:?}",
                        frame.name
                    ))
                })?;
                value.push((high << 4) | low);
            }
            let id = self.intern_attribute(&frame.name)?;
            self.node_count += 1;
            self.attribute_count += 1;
            Ok(FileDbNode::Attribute(FileDbAttribute {
                id,
                name: frame.name,
                value,
            }))
        } else {
            // Matches the recovered converter: an empty leaf element is a tag.
            let id = self.intern_tag(&frame.name)?;
            self.node_count += 1;
            self.tag_count += 1;
            Ok(FileDbNode::Tag(FileDbTag {
                id,
                name: frame.name,
                children: Vec::new(),
            }))
        }
    }

    fn finish_document(self, roots: Vec<FileDbNode>) -> FileDbDocument {
        FileDbDocument::from_v1_parts(
            self.tag_dictionary,
            self.attribute_dictionary,
            roots,
            self.node_count,
            self.tag_count,
            self.attribute_count,
        )
    }
}

fn write_xml_node(node: &FileDbNode, depth: usize, out: &mut String) -> Result<(), FileDbError> {
    if depth > MAX_XML_DEPTH {
        return Err(xml_error("FileDB tree is too deep to render as XML"));
    }
    let indent = "  ".repeat(depth);
    match node {
        FileDbNode::Tag(tag) => {
            if !is_valid_xml_name(&tag.name) {
                return Err(xml_error(format!(
                    "FileDB tag name {:?} is not a valid XML element name",
                    tag.name
                )));
            }
            if tag.children.is_empty() {
                out.push_str(&indent);
                out.push('<');
                out.push_str(&tag.name);
                out.push_str(" />\n");
            } else {
                out.push_str(&indent);
                out.push('<');
                out.push_str(&tag.name);
                out.push_str(">\n");
                for child in &tag.children {
                    write_xml_node(child, depth + 1, out)?;
                }
                out.push_str(&indent);
                out.push_str("</");
                out.push_str(&tag.name);
                out.push_str(">\n");
            }
        }
        FileDbNode::Attribute(attribute) => {
            if !is_valid_xml_name(&attribute.name) {
                return Err(xml_error(format!(
                    "FileDB attribute name {:?} is not a valid XML element name",
                    attribute.name
                )));
            }
            if attribute.value.is_empty() {
                out.push_str(&indent);
                out.push('<');
                out.push_str(&attribute.name);
                out.push_str(" modtool-empty-attribute=\"true\" />\n");
                return Ok(());
            }
            out.push_str(&indent);
            out.push('<');
            out.push_str(&attribute.name);
            out.push('>');
            for byte in &attribute.value {
                use std::fmt::Write as _;
                write!(out, "{byte:02X}").expect("writing to String cannot fail");
            }
            out.push_str("</");
            out.push_str(&attribute.name);
            out.push_str(">\n");
        }
    }
    Ok(())
}

fn has_empty_attribute_marker(
    element: &quick_xml::events::BytesStart<'_>,
) -> Result<bool, FileDbError> {
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|error| xml_error(error.to_string()))?;
        if attribute.key.as_ref() == b"modtool-empty-attribute" {
            return match attribute.value.as_ref() {
                b"true" => Ok(true),
                b"false" => Ok(false),
                _ => Err(xml_error("invalid modtool-empty-attribute marker value")),
            };
        }
    }
    Ok(false)
}

fn is_valid_xml_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

fn trim_ascii_whitespace(bytes: &[u8]) -> &[u8] {
    let start = bytes
        .iter()
        .position(|byte| !byte.is_ascii_whitespace())
        .unwrap_or(bytes.len());
    let end = bytes
        .iter()
        .rposition(|byte| !byte.is_ascii_whitespace())
        .map(|position| position + 1)
        .unwrap_or(start);
    &bytes[start..end]
}

fn whitespace_only(bytes: &[u8]) -> bool {
    bytes.iter().all(u8::is_ascii_whitespace)
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}
