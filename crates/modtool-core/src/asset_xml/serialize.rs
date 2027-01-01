//! Serialization: UTF-8 text output, original-encoding byte output and
//! canonical start / end tag generation for edited elements.

use std::fmt;

use quick_xml::escape::escape as xml_escape;

use super::config::Encoding;
use super::encoding::cp1252_encode_char;
use super::model::{Attribute, Document, Form, NONE, NodeId, NodeKind};

impl fmt::Display for Document {
    /// Writes the document as UTF-8 text (no BOM), preserving the original
    /// lexical forms of every unedited node.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.serialize_from(0, |piece| f.write_str(piece))
    }
}

impl Document {
    // -- Serialization ------------------------------------------------------

    /// Write the document as UTF-8 text (no BOM) into a [`fmt::Write`] sink.
    pub fn write_to<W: fmt::Write>(&self, out: &mut W) -> fmt::Result {
        self.serialize_from(0, |piece| out.write_str(piece))
    }

    /// The text of `node` with everything in it.
    pub fn subtree_to_string(&self, node: NodeId) -> String {
        let mut out = String::new();
        let _ = self.serialize_from(node.0, |piece| {
            out.push_str(piece);
            Ok::<(), std::convert::Infallible>(())
        });
        out
    }

    /// Serialize to bytes in the document's original encoding, including the
    /// original BOM flag. Unedited nodes reproduce their source bytes; edited
    /// elements are rendered canonically.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut sink = ByteSink::new(self.encoding);
        let _ = self.serialize_from(0, |piece| {
            sink.write(piece);
            Ok::<(), std::convert::Infallible>(())
        });
        sink.buf
    }

    /// Encode decoded text in the document's original encoding, including the
    /// original BOM flag. Unlike [`Document::to_bytes`], this encodes `text`
    /// itself instead of serializing the DOM.
    pub fn encode_text(&self, text: &str) -> Vec<u8> {
        let mut sink = ByteSink::new(self.encoding);
        sink.write(text);
        sink.buf
    }

    fn serialize_from<E>(
        &self,
        root: u32,
        mut write: impl FnMut(&str) -> Result<(), E>,
    ) -> Result<(), E> {
        enum Step {
            Enter(u32),
            Leave(u32),
        }
        let mut stack = vec![Step::Enter(root)];
        while let Some(step) = stack.pop() {
            match step {
                Step::Leave(index) => {
                    let node = &self.tree.nodes[index as usize];
                    let form = node.form;
                    let name = self.tree.element_name(&self.source, index).unwrap_or("");
                    match form {
                        Form::Explicit => {
                            let extra = &self.tree.elements[node.element as usize];
                            if !extra.dirty && !extra.close_raw.is_empty() {
                                write(self.tree.span(&self.source, extra.close_raw))?;
                            } else {
                                write("</")?;
                                write(name)?;
                                write(">")?;
                            }
                        }
                        Form::AnnoEmpty => write("</>")?,
                        // A self-closing element cannot normally acquire
                        // children (append_child expands it), but stay
                        // well-formed if one does.
                        Form::SelfClosing => {
                            write("</")?;
                            write(name)?;
                            write(">")?;
                        }
                        Form::Implicit => {}
                    }
                }
                Step::Enter(index) => {
                    let node = &self.tree.nodes[index as usize];
                    match node.kind {
                        NodeKind::Document => {
                            let mut child = node.last_child;
                            while child != NONE {
                                stack.push(Step::Enter(child));
                                child = self.tree.nodes[child as usize].prev_sibling;
                            }
                        }
                        NodeKind::Element => {
                            let extra = &self.tree.elements[node.element as usize];
                            let name = self.tree.element_name(&self.source, index).unwrap_or("");
                            let form = node.form;
                            let has_children = node.first_child != NONE;
                            let self_closing_render = form == Form::SelfClosing && !has_children;
                            // An unedited element always replays its original
                            // start tag, including `<Locked />` style spacing,
                            // single quotes and spaces around `=`. Only an
                            // edited element (or the impossible case of a
                            // self-closing tag that gained children) is
                            // regenerated canonically.
                            let raw_ok =
                                !extra.dirty && !(form == Form::SelfClosing && has_children);
                            if raw_ok {
                                let raw = self.tree.span(&self.source, node.raw);
                                if !raw.is_empty() {
                                    write(raw)?;
                                } else {
                                    write_canonical_start(
                                        &mut write,
                                        name,
                                        &extra.attrs,
                                        self_closing_render,
                                    )?;
                                }
                            } else {
                                write_canonical_start(
                                    &mut write,
                                    name,
                                    &extra.attrs,
                                    self_closing_render,
                                )?;
                            }
                            let needs_leave = match form {
                                Form::Explicit | Form::AnnoEmpty => true,
                                Form::SelfClosing => has_children,
                                Form::Implicit => false,
                            };
                            if needs_leave {
                                stack.push(Step::Leave(index));
                            }
                            if has_children {
                                let mut child = node.last_child;
                                while child != NONE {
                                    stack.push(Step::Enter(child));
                                    child = self.tree.nodes[child as usize].prev_sibling;
                                }
                            }
                        }
                        NodeKind::Text => write(self.tree.raw_content(&self.source, index))?,
                        NodeKind::CData => {
                            let content = self.tree.raw_content(&self.source, index);
                            write("<![CDATA[")?;
                            let mut rest = content;
                            while let Some(position) = rest.find("]]>") {
                                write(&rest[..position + 2])?;
                                write("]]><![CDATA[>")?;
                                rest = &rest[position + 3..];
                            }
                            write(rest)?;
                            write("]]>")?;
                        }
                        NodeKind::Comment => {
                            write("<!--")?;
                            write(self.tree.raw_content(&self.source, index))?;
                            write("-->")?;
                        }
                        NodeKind::ProcessingInstruction => {
                            write("<?")?;
                            write(self.tree.raw_content(&self.source, index))?;
                            write("?>")?;
                        }
                        NodeKind::Declaration => {
                            write("<?xml")?;
                            write(self.tree.raw_content(&self.source, index))?;
                            write("?>")?;
                        }
                        NodeKind::StrayEndTag | NodeKind::RawMarkup => {
                            write(self.tree.raw_content(&self.source, index))?
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Serialization helpers
// ---------------------------------------------------------------------------

fn write_canonical_start<E>(
    write: &mut impl FnMut(&str) -> Result<(), E>,
    name: &str,
    attrs: &[Attribute],
    self_closing: bool,
) -> Result<(), E> {
    write("<")?;
    write(name)?;
    for attr in attrs {
        write(" ")?;
        write(attr.name())?;
        write("=\"")?;
        let decoded = attr.value();
        let escaped = xml_escape(decoded);
        write(&escaped)?;
        write("\"")?;
    }
    write(if self_closing { "/>" } else { ">" })
}

struct ByteSink {
    encoding: Encoding,
    buf: Vec<u8>,
}

impl ByteSink {
    fn new(encoding: Encoding) -> Self {
        let mut buf = Vec::new();
        match encoding {
            Encoding::Utf8 { bom: true } => buf.extend_from_slice(&[0xEF, 0xBB, 0xBF]),
            Encoding::Utf16Le { bom: true } => buf.extend_from_slice(&[0xFF, 0xFE]),
            Encoding::Utf16Be { bom: true } => buf.extend_from_slice(&[0xFE, 0xFF]),
            _ => {}
        }
        Self { encoding, buf }
    }

    fn write(&mut self, piece: &str) {
        match self.encoding {
            Encoding::Utf8 { .. } => self.buf.extend_from_slice(piece.as_bytes()),
            Encoding::Utf16Le { .. } => {
                for unit in piece.encode_utf16() {
                    self.buf.extend_from_slice(&unit.to_le_bytes());
                }
            }
            Encoding::Utf16Be { .. } => {
                for unit in piece.encode_utf16() {
                    self.buf.extend_from_slice(&unit.to_be_bytes());
                }
            }
            Encoding::Windows1252 => {
                if piece.is_ascii() {
                    self.buf.extend_from_slice(piece.as_bytes());
                } else {
                    for ch in piece.chars() {
                        match cp1252_encode_char(ch) {
                            Some(byte) => self.buf.push(byte),
                            // Keep legacy-encoded output representable: emit a
                            // numeric character reference for new characters
                            // outside Windows-1252.
                            None => {
                                self.buf
                                    .extend_from_slice(format!("&#x{:X};", ch as u32).as_bytes());
                            }
                        }
                    }
                }
            }
        }
    }
}
