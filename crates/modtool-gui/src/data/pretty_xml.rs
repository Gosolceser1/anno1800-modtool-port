//! Indented rendering of an `<Asset>` subtree from a loaded tolerant DOM.
//!
//! The DOM in `modtool-core::asset_xml` deliberately preserves the source's
//! whitespace and has no pretty-printer of its own. This module renders a
//! normalized, readable view for the asset detail pane:
//!
//! * leaf values keep their exact character content (entities are decoded and
//!   re-escaped, CDATA sections are kept as CDATA);
//! * elements that mix text with child markup are serialized inline so no
//!   significant text is lost or reordered;
//! * whitespace-only text between structural children is replaced by two-space
//!   indentation, matching the style of retail `assets.xml`;
//! * empty elements use the `<Name />` spelling used by retail files.
//!
//! The renderer never panics on a malformed or partially recovered DOM: node
//! accessors return `None` for invalid handles and are tolerated here.

use modtool_core::asset_xml::{Document, NodeId, NodeKind};

/// Indentation unit used by [`pretty_print_element`].
pub const INDENT: &str = "  ";

/// Render `element` and its descendants as indented XML.
///
/// Returns `None` when `element` is not an element node of `document`.
pub fn pretty_print_element(document: &Document, element: NodeId) -> Option<String> {
    if document.node_kind(element) != Some(NodeKind::Element) {
        return None;
    }
    let mut out = String::new();
    render_block(document, element, 0, &mut out);
    Some(out)
}

/// Render an element in block form: the opening tag is written at the current
/// position (the caller has already emitted indentation); children are indented
/// by `depth + 1`.
fn render_block(document: &Document, element: NodeId, depth: usize, out: &mut String) {
    let name = document.name(element).unwrap_or("");
    write_open_tag(document, element, name, out);

    if has_structure(document, element) && !has_significant_text(document, element) {
        out.push('>');
        let mut wrote_child = false;
        for child in document.children(element) {
            match document.node_kind(child) {
                // Whitespace between structural children is replaced by our own
                // indentation. Non-whitespace text implies mixed content and is
                // handled by the inline branch below.
                Some(NodeKind::Text) | Some(NodeKind::CData) => {}
                Some(NodeKind::Element) => {
                    out.push('\n');
                    push_indent(out, depth + 1);
                    render_block(document, child, depth + 1, out);
                    wrote_child = true;
                }
                Some(NodeKind::Comment)
                | Some(NodeKind::ProcessingInstruction)
                | Some(NodeKind::StrayEndTag)
                | Some(NodeKind::RawMarkup)
                | Some(NodeKind::Declaration) => {
                    out.push('\n');
                    push_indent(out, depth + 1);
                    write_markup_node(document, child, out);
                    wrote_child = true;
                }
                // The document node cannot be a child of an element; unknown
                // kinds are skipped rather than panicking.
                Some(NodeKind::Document) | None => {}
            }
        }
        if wrote_child {
            out.push('\n');
            push_indent(out, depth);
        }
        out.push_str("</");
        out.push_str(name);
        out.push('>');
        return;
    }

    // No children: self-closing element. Only text/cdata children: preserve the
    // text exactly. Mixed content: serialize the whole subtree inline.
    let mut children = document.children(element).peekable();
    if children.peek().is_none() {
        out.push_str(" />");
        return;
    }
    out.push('>');
    for child in children {
        write_inline_node(document, child, out);
    }
    out.push_str("</");
    out.push_str(name);
    out.push('>');
}

/// Render a node as part of inline content: markup children are serialized
/// without inserting any whitespace, and text nodes keep their exact content.
fn write_inline_node(document: &Document, node: NodeId, out: &mut String) {
    match document.node_kind(node) {
        Some(NodeKind::Element) => {
            let name = document.name(node).unwrap_or("");
            write_open_tag(document, node, name, out);
            let mut children = document.children(node).peekable();
            if children.peek().is_none() {
                out.push_str(" />");
                return;
            }
            out.push('>');
            for child in children {
                write_inline_node(document, child, out);
            }
            out.push_str("</");
            out.push_str(name);
            out.push('>');
        }
        Some(NodeKind::Text) => {
            if let Some(text) = document.text_content(node) {
                push_escaped_text(out, &text);
            }
        }
        Some(NodeKind::CData) => {
            if let Some(text) = document.text_content(node) {
                push_cdata(out, &text);
            }
        }
        Some(NodeKind::Comment)
        | Some(NodeKind::ProcessingInstruction)
        | Some(NodeKind::StrayEndTag)
        | Some(NodeKind::RawMarkup)
        | Some(NodeKind::Declaration) => write_markup_node(document, node, out),
        Some(NodeKind::Document) | None => {}
    }
}

/// Write the opening tag (name plus attributes), without the closing `>`.
fn write_open_tag(document: &Document, element: NodeId, name: &str, out: &mut String) {
    out.push('<');
    out.push_str(name);
    for attribute in document.attrs(element) {
        out.push(' ');
        out.push_str(attribute.name());
        out.push_str("=\"");
        push_escaped_attribute(out, &attribute.value());
        out.push('"');
    }
}

/// Write a non-element markup node in its original flavor.
fn write_markup_node(document: &Document, node: NodeId, out: &mut String) {
    match document.node_kind(node) {
        Some(NodeKind::Comment) => {
            let comment = document.comment(node).unwrap_or("");
            out.push_str("<!--");
            out.push_str(comment);
            out.push_str("-->");
        }
        Some(NodeKind::ProcessingInstruction) => {
            if let Some((target, data)) = document.processing_instruction(node) {
                out.push_str("<?");
                out.push_str(target);
                if !data.is_empty() {
                    out.push(' ');
                    out.push_str(data);
                }
                out.push_str("?>");
            }
        }
        Some(NodeKind::StrayEndTag) | Some(NodeKind::RawMarkup) => {
            if let Some(raw) = document.raw_markup(node) {
                out.push_str(raw);
            }
        }
        Some(NodeKind::Declaration) => {
            // A declaration inside an asset element is not valid XML; keep the
            // top-level declaration spelling when one is available.
            match document.xml_declaration() {
                Some(body) => {
                    out.push_str("<?xml");
                    out.push_str(body);
                    out.push_str("?>");
                }
                None => out.push_str("<?xml?>"),
            }
        }
        _ => {}
    }
}

/// Whether `element` has any child markup (elements, comments, PIs, recovered
/// markup or declarations). Text and CDATA alone do not count as structure.
fn has_structure(document: &Document, element: NodeId) -> bool {
    document.children(element).any(|child| {
        !matches!(
            document.node_kind(child),
            Some(NodeKind::Text) | Some(NodeKind::CData) | Some(NodeKind::Document) | None
        )
    })
}

/// Whether `element` has non-whitespace character data among its direct
/// children. Such elements are mixed content and rendered inline.
fn has_significant_text(document: &Document, element: NodeId) -> bool {
    document
        .children(element)
        .any(|child| match document.node_kind(child) {
            Some(NodeKind::Text) | Some(NodeKind::CData) => document
                .text_content(child)
                .is_some_and(|text| !text.trim().is_empty()),
            _ => false,
        })
}

fn push_indent(out: &mut String, depth: usize) {
    for _ in 0..depth {
        out.push_str(INDENT);
    }
}

/// Escape decoded character data for element content. Carriage returns are
/// written as a numeric reference so that a reparse does not normalize them.
fn push_escaped_text(out: &mut String, text: &str) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\r' => out.push_str("&#13;"),
            other => out.push(other),
        }
    }
}

/// Escape a decoded attribute value for a double-quoted attribute. Whitespace
/// that XML would normalize on a reparse is written as a numeric reference.
fn push_escaped_attribute(out: &mut String, value: &str) {
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\n' => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            '\t' => out.push_str("&#9;"),
            other => out.push(other),
        }
    }
}

/// Write a CDATA section, splitting any embedded `]]>` terminator exactly the
/// way XML requires so the character content is unchanged.
fn push_cdata(out: &mut String, content: &str) {
    out.push_str("<![CDATA[");
    out.push_str(&content.replace("]]>", "]]]]><![CDATA[>"));
    out.push_str("]]>");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(xml: &str) -> String {
        let document = Document::parse(xml).expect("fixture parses");
        let root = document.root_element().expect("fixture has a root");
        pretty_print_element(&document, root).expect("root is an element")
    }

    #[test]
    fn rejects_non_element_nodes() {
        let document = Document::parse("<A>x</A>").expect("fixture parses");
        assert!(pretty_print_element(&document, document.root()).is_none());
    }

    #[test]
    fn empty_elements_use_retail_self_closing_style() {
        assert_eq!(
            render("<Asset><Flag/></Asset>"),
            "<Asset>\n  <Flag />\n</Asset>"
        );
    }

    #[test]
    fn attributes_are_preserved_and_escaped() {
        let rendered = render(r#"<Asset a="1 &amp; 2" q="say &quot;hi&quot;"><Flag /></Asset>"#);
        assert_eq!(
            rendered,
            "<Asset a=\"1 &amp; 2\" q=\"say &quot;hi&quot;\">\n  <Flag />\n</Asset>"
        );
    }

    #[test]
    fn leaf_text_content_is_preserved_exactly() {
        let rendered =
            render("<Asset><Name>Fish &amp; Chips &lt;3</Name><Pad>  keep  spaces  </Pad></Asset>");
        assert!(rendered.contains("<Name>Fish &amp; Chips &lt;3</Name>"));
        assert!(rendered.contains("<Pad>  keep  spaces  </Pad>"));
    }

    #[test]
    fn cdata_and_comments_are_preserved() {
        let rendered = render("<Asset><!-- note --><Code><![CDATA[a < b && c]]></Code></Asset>");
        assert!(rendered.contains("<!-- note -->"));
        assert!(rendered.contains("<Code><![CDATA[a < b && c]]></Code>"));
    }

    #[test]
    fn cdata_terminator_is_split_so_text_round_trips() {
        let mut section = String::new();
        push_cdata(&mut section, "x]]>y");
        assert_eq!(section, "<![CDATA[x]]]]><![CDATA[>y]]>");
        let document = Document::parse(&format!("<R>{section}</R>")).expect("rendered XML parses");
        let root = document.root_element().expect("root");
        assert_eq!(document.text_content(root).as_deref(), Some("x]]>y"));
    }

    #[test]
    fn mixed_content_is_not_reflowed() {
        let rendered = render("<Asset><P>Hello <B>bold</B> world</P></Asset>");
        assert!(
            rendered.contains("<P>Hello <B>bold</B> world</P>"),
            "mixed content must stay inline: {rendered}"
        );
    }

    #[test]
    fn nested_block_indentation_is_two_spaces_per_level() {
        let rendered = render(
            "<Asset>\n  <Values>\n    <Standard>\n      <GUID>7</GUID>\n    </Standard>\n  </Values>\n</Asset>",
        );
        assert_eq!(
            rendered,
            "<Asset>\n  <Values>\n    <Standard>\n      <GUID>7</GUID>\n    </Standard>\n  </Values>\n</Asset>"
        );
    }

    #[test]
    fn recovered_unclosed_element_does_not_panic() {
        let document = Document::parse("<Asset><Template>Product").expect("tolerant parse");
        let root = document.root_element().expect("root recovered");
        let rendered = pretty_print_element(&document, root).expect("root renders");
        assert!(rendered.starts_with("<Asset>"));
    }
}
