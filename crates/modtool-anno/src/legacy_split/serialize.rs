//! "XML text as `XmlDocument.Save` writes it."

use super::*;

/// Serialize a document the way the legacy `XmlDocument.Save(path)` calls did
/// on Windows: UTF-8 bytes without an XML declaration, CRLF line endings,
/// two-space indentation, canonical double-quoted attributes, `<X />` for
/// empty elements and inline serialization for mixed content. See the module
/// docs for the one intentional formatting difference (explicit empty tags).
pub fn serialize_legacy_document(document: &Document) -> String {
    let Some(root) = document.root_element() else {
        return String::new();
    };
    let mut output = String::new();
    write_legacy_element(document, root, 0, false, &mut output);
    output
}

pub(super) const CRLF: &str = "\r\n";

fn write_legacy_element(
    document: &Document,
    id: NodeId,
    depth: usize,
    inline: bool,
    output: &mut String,
) {
    let Some(name) = document.name(id) else {
        return;
    };
    output.push('<');
    output.push_str(name);
    for attribute in document.attrs(id) {
        output.push(' ');
        output.push_str(attribute.name());
        output.push_str("=\"");
        push_escaped_attribute(output, &attribute.value());
        output.push('"');
    }
    let children: Vec<NodeId> = document
        .children(id)
        .filter(|&child| is_serializable_child(document, child))
        .collect();
    if children.is_empty() {
        // Always self-closing. C# kept `<X></X>` as two indented lines when
        // the element had been explicit-empty in the source; see module docs.
        output.push_str(" />");
        return;
    }
    // .NET's indented writer disables formatting inside mixed content, and
    // the no-format state propagates to descendants (verified with .NET 4.x).
    let mixed = inline
        || children.iter().any(|&child| {
            matches!(
                document.node_kind(child),
                Some(NodeKind::Text) | Some(NodeKind::CData)
            )
        });
    output.push('>');
    for child in &children {
        match document.node_kind(*child) {
            Some(NodeKind::Element) => {
                if !mixed {
                    output.push_str(CRLF);
                    push_indent(output, depth + 1);
                }
                write_legacy_element(document, *child, depth + 1, mixed, output);
            }
            Some(NodeKind::Text) => {
                let text = document.text_content(*child).unwrap_or_default();
                push_escaped_text(output, &text);
            }
            Some(NodeKind::CData) => {
                let content = document.text_content(*child).unwrap_or_default();
                output.push_str("<![CDATA[");
                // A CDATA section cannot contain "]]>"; valid sources have
                // separate sections, so this is only a defensive split.
                let mut rest = content.as_ref();
                while let Some(position) = rest.find("]]>") {
                    output.push_str(&rest[..position + 2]);
                    output.push_str("]]><![CDATA[>");
                    rest = &rest[position + 3..];
                }
                output.push_str(rest);
                output.push_str("]]>");
            }
            Some(NodeKind::Comment) => {
                if !mixed {
                    output.push_str(CRLF);
                    push_indent(output, depth + 1);
                }
                output.push_str("<!--");
                output.push_str(document.comment(*child).unwrap_or(""));
                output.push_str("-->");
            }
            Some(NodeKind::ProcessingInstruction) => {
                if !mixed {
                    output.push_str(CRLF);
                    push_indent(output, depth + 1);
                }
                if let Some((target, data)) = document.processing_instruction(*child) {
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
                output.push_str(document.raw_markup(*child).unwrap_or(""));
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

/// Nodes that produce output; whitespace-only text and XML declarations are
/// dropped exactly like `XmlDocument`'s default load + `Save` on Windows.
fn is_serializable_child(document: &Document, node: NodeId) -> bool {
    match document.node_kind(node) {
        Some(NodeKind::Text) => {
            let text = document.text_content(node).unwrap_or_default();
            !is_insignificant_whitespace(&text)
        }
        Some(NodeKind::Declaration) => false,
        Some(
            NodeKind::Element
            | NodeKind::CData
            | NodeKind::Comment
            | NodeKind::ProcessingInstruction
            | NodeKind::StrayEndTag
            | NodeKind::RawMarkup,
        ) => true,
        _ => false,
    }
}

fn push_indent(output: &mut String, depth: usize) {
    for _ in 0..depth {
        output.push_str("  ");
    }
}

/// Text escaping observed from .NET `XmlTextWriter`: `&`, `<`, `>`; quotes and
/// CR/LF stay literal in element text.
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

/// Attribute escaping observed from .NET `XmlTextWriter`: `&`, `<`, `>`, `"`,
/// CR and LF (`&#xD;` / `&#xA;`); a tab and single quotes stay literal.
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
