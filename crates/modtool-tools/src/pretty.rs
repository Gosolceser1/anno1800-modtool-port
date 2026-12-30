//! The layout `XmlDocument.Save(path)` of .NET gives a file: two spaces, CRLF,
//! no line end after the last line, one line per element, texts mixed with
//! elements stay in one line, the XML declaration is kept. The encoding and BOM
//! of the source are kept too; a character that Windows-1252 lacks is written
//! as a number. Empty elements become `<X />` (.NET writes two lines when they
//! were read with two tags; this DOM does not know that).

use modtool_core::asset_xml::{Document, Encoding, NodeId, NodeKind};

use crate::common::{has_significant_text, is_insignificant_whitespace};

pub const CRLF: &str = "\r\n";

/// Serialize to UTF-8 text (no BOM) with the formatting described above. For
/// writing files use [`serialize_pretty_bytes`] so the source encoding and BOM
/// are preserved.
pub fn serialize_pretty(document: &Document) -> String {
    let mut output = String::new();
    if let Some(declaration) = document.xml_declaration() {
        output.push_str("<?xml");
        output.push_str(declaration);
        output.push_str("?>");
    }
    let mut first = output.is_empty();
    for child in document.children(document.root()) {
        if !is_visible_top_level(document, child) {
            continue;
        }
        if !first {
            output.push_str(CRLF);
        }
        first = false;
        write_node(document, child, 0, false, &mut output);
    }
    output
}

/// Bytes matching .NET `XmlDocument.Save(path)` for the document's source
/// encoding, with BOM retained when the source had one.
pub fn serialize_pretty_bytes(document: &Document) -> Vec<u8> {
    let text = serialize_pretty(document);
    encode_for(&text, document.encoding())
}

/// Save a document atomically using [`serialize_pretty_bytes`].
pub fn save_pretty(
    document: &Document,
    path: &std::path::Path,
) -> Result<(), crate::common::ToolsError> {
    crate::common::write_atomic(path, &serialize_pretty_bytes(document))
}

/// Exact bytes the C# tools produce for an empty `LoadXml("<ModOps></ModOps>")`
/// document: `<ModOps>` CRLF `</ModOps>` (no BOM, no trailing newline).
pub fn empty_document_bytes(root: &str) -> Vec<u8> {
    format!("<{root}>{CRLF}</{root}>").into_bytes()
}

fn is_visible_top_level(document: &Document, node: NodeId) -> bool {
    match document.node_kind(node) {
        Some(NodeKind::Declaration) => false,
        Some(NodeKind::Text) => {
            let text = document.text_content(node).unwrap_or_default();
            !is_insignificant_whitespace(&text)
        }
        Some(
            NodeKind::Element
            | NodeKind::Comment
            | NodeKind::ProcessingInstruction
            | NodeKind::CData
            | NodeKind::StrayEndTag
            | NodeKind::RawMarkup,
        ) => true,
        _ => false,
    }
}

fn is_visible_child(document: &Document, node: NodeId) -> bool {
    match document.node_kind(node) {
        Some(NodeKind::Declaration) => false,
        Some(NodeKind::Text) => {
            let text = document.text_content(node).unwrap_or_default();
            !is_insignificant_whitespace(&text)
        }
        Some(
            NodeKind::Element
            | NodeKind::Comment
            | NodeKind::ProcessingInstruction
            | NodeKind::CData
            | NodeKind::StrayEndTag
            | NodeKind::RawMarkup,
        ) => true,
        _ => false,
    }
}

fn write_node(document: &Document, node: NodeId, depth: usize, inline: bool, output: &mut String) {
    match document.node_kind(node) {
        Some(NodeKind::Element) => write_element(document, node, depth, inline, output),
        Some(NodeKind::Text) => {
            push_escaped_text(output, &document.text_content(node).unwrap_or_default());
        }
        Some(NodeKind::CData) => write_cdata(document, node, output),
        Some(NodeKind::Comment) => {
            output.push_str("<!--");
            output.push_str(document.comment(node).unwrap_or(""));
            output.push_str("-->");
        }
        Some(NodeKind::ProcessingInstruction) => {
            if let Some((target, data)) = document.processing_instruction(node) {
                output.push_str("<?");
                output.push_str(target);
                if !data.is_empty() {
                    output.push(' ');
                    output.push_str(data);
                }
                output.push_str("?>");
            }
        }
        Some(NodeKind::StrayEndTag) | Some(NodeKind::RawMarkup) => {
            output.push_str(document.raw_markup(node).unwrap_or(""));
        }
        _ => {}
    }
}

fn write_element(
    document: &Document,
    node: NodeId,
    depth: usize,
    inline: bool,
    output: &mut String,
) {
    let Some(name) = document.name(node) else {
        return;
    };
    output.push('<');
    output.push_str(name);
    for attribute in document.attrs(node) {
        output.push(' ');
        output.push_str(attribute.name());
        output.push_str("=\"");
        push_escaped_attribute(output, &attribute.value());
        output.push('"');
    }
    let children: Vec<NodeId> = document
        .children(node)
        .filter(|&child| is_visible_child(document, child))
        .collect();
    if children.is_empty() {
        output.push_str(" />");
        return;
    }
    let mixed = inline
        || has_significant_text(document, node)
        || children
            .iter()
            .any(|&child| document.node_kind(child) == Some(NodeKind::CData));
    output.push('>');
    for child in children {
        match document.node_kind(child) {
            Some(NodeKind::Element) => {
                if !mixed {
                    output.push_str(CRLF);
                    push_indent(output, depth + 1);
                }
                write_element(document, child, depth + 1, mixed, output);
            }
            Some(NodeKind::Text) => {
                push_escaped_text(output, &document.text_content(child).unwrap_or_default());
            }
            Some(NodeKind::CData) => write_cdata(document, child, output),
            Some(NodeKind::Comment) => {
                if !mixed {
                    output.push_str(CRLF);
                    push_indent(output, depth + 1);
                }
                output.push_str("<!--");
                output.push_str(document.comment(child).unwrap_or(""));
                output.push_str("-->");
            }
            Some(NodeKind::ProcessingInstruction) => {
                if !mixed {
                    output.push_str(CRLF);
                    push_indent(output, depth + 1);
                }
                if let Some((target, data)) = document.processing_instruction(child) {
                    output.push_str("<?");
                    output.push_str(target);
                    if !data.is_empty() {
                        output.push(' ');
                        output.push_str(data);
                    }
                    output.push_str("?>");
                }
            }
            Some(NodeKind::StrayEndTag) | Some(NodeKind::RawMarkup) => {
                if !mixed {
                    output.push_str(CRLF);
                    push_indent(output, depth + 1);
                }
                output.push_str(document.raw_markup(child).unwrap_or(""));
            }
            _ => {}
        }
    }
    if !mixed {
        output.push_str(CRLF);
        push_indent(output, depth);
    }
    output.push_str("</");
    output.push_str(name);
    output.push('>');
}

fn write_cdata(document: &Document, node: NodeId, output: &mut String) {
    let content = document.text_content(node).unwrap_or_default();
    output.push_str("<![CDATA[");
    let mut rest = content.as_ref();
    while let Some(position) = rest.find("]]>") {
        output.push_str(&rest[..position + 2]);
        output.push_str("]]><![CDATA[>");
        rest = &rest[position + 3..];
    }
    output.push_str(rest);
    output.push_str("]]>");
}

fn push_indent(output: &mut String, depth: usize) {
    for _ in 0..depth {
        output.push_str("  ");
    }
}

fn push_escaped_text(output: &mut String, text: &str) {
    for character in text.chars() {
        match character {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            other => output.push(other),
        }
    }
}

fn push_escaped_attribute(output: &mut String, text: &str) {
    for character in text.chars() {
        match character {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            '"' => output.push_str("&quot;"),
            '\r' => output.push_str("&#xD;"),
            '\n' => output.push_str("&#xA;"),
            other => output.push(other),
        }
    }
}

// ---------------------------------------------------------------------------
// Encoding
// ---------------------------------------------------------------------------

fn encode_for(text: &str, encoding: Encoding) -> Vec<u8> {
    let mut bytes = Vec::new();
    match encoding {
        Encoding::Utf8 { bom } => {
            if bom {
                bytes.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
            }
            bytes.extend_from_slice(text.as_bytes());
        }
        Encoding::Utf16Le { bom } => {
            if bom {
                bytes.extend_from_slice(&[0xFF, 0xFE]);
            }
            for unit in text.encode_utf16() {
                bytes.extend_from_slice(&unit.to_le_bytes());
            }
        }
        Encoding::Utf16Be { bom } => {
            if bom {
                bytes.extend_from_slice(&[0xFE, 0xFF]);
            }
            for unit in text.encode_utf16() {
                bytes.extend_from_slice(&unit.to_be_bytes());
            }
        }
        Encoding::Windows1252 => {
            for character in text.chars() {
                if let Some(byte) = cp1252_encode_char(character) {
                    bytes.push(byte);
                } else {
                    // HTML/XML numeric character reference; comments will show
                    // the literal reference, text/attributes remain valid.
                    bytes.extend_from_slice(format!("&#x{:X};", character as u32).as_bytes());
                }
            }
        }
    }
    bytes
}

/// Windows-1252 encoder matching the decoder in `modtool-core`.
fn cp1252_encode_char(character: char) -> Option<u8> {
    const SPECIAL: [(u8, char); 27] = [
        (0x80, '\u{20AC}'),
        (0x82, '\u{201A}'),
        (0x83, '\u{0192}'),
        (0x84, '\u{201E}'),
        (0x85, '\u{2026}'),
        (0x86, '\u{2020}'),
        (0x87, '\u{2021}'),
        (0x88, '\u{02C6}'),
        (0x89, '\u{2030}'),
        (0x8A, '\u{0160}'),
        (0x8B, '\u{2039}'),
        (0x8C, '\u{0152}'),
        (0x8E, '\u{017D}'),
        (0x91, '\u{2018}'),
        (0x92, '\u{2019}'),
        (0x93, '\u{201C}'),
        (0x94, '\u{201D}'),
        (0x95, '\u{2022}'),
        (0x96, '\u{2013}'),
        (0x97, '\u{2014}'),
        (0x98, '\u{02DC}'),
        (0x99, '\u{2122}'),
        (0x9A, '\u{0161}'),
        (0x9B, '\u{203A}'),
        (0x9C, '\u{0153}'),
        (0x9E, '\u{017E}'),
        (0x9F, '\u{0178}'),
    ];
    if let Some((byte, _)) = SPECIAL.iter().find(|(_, value)| *value == character) {
        return Some(*byte);
    }
    let code = character as u32;
    // Undefined C1 bytes are mapped bijectively to U+0080..U+009F by the core
    // decoder; encode them back so round-trips stay lossless.
    if (0x80..=0x9F).contains(&code) {
        return Some(code as u8);
    }
    if code <= 0xFF {
        return Some(code as u8);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_formatting_is_stable() {
        assert_eq!(encode_for("x", Encoding::Utf8 { bom: false }), b"x");
        assert_eq!(
            encode_for("x", Encoding::Utf8 { bom: true }),
            vec![0xEF, 0xBB, 0xBF, b'x']
        );
        assert_eq!(encode_for("ü", Encoding::Windows1252), vec![0xFC]);
        assert_eq!(encode_for("€", Encoding::Windows1252), vec![0x80]);
        assert_eq!(
            encode_for("漢", Encoding::Windows1252),
            b"&#x6F22;".to_vec()
        );
    }
}
