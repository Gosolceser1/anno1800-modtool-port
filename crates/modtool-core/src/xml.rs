//! Small XML helpers shared by the crates that read and patch asset XML.

use std::path::{Path, PathBuf};

use crate::asset_xml::{Document, NodeId, XmlError};

/// Push XML element text escaping (`&`, `<`, `>`).
pub fn push_escaped_text(out: &mut String, text: &str) {
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            other => out.push(other),
        }
    }
}

/// Escape text for an XML element body.
pub fn escape_xml_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    push_escaped_text(&mut out, text);
    out
}

/// Escape a double-quoted XML attribute value, including tabs as `&#x9;`.
pub fn escape_xml_attr(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\r' => out.push_str("&#xD;"),
            '\n' => out.push_str("&#xA;"),
            '\t' => out.push_str("&#x9;"),
            other => out.push(other),
        }
    }
    out
}

/// Push XML attribute escaping as .NET `XmlTextWriter` writes it: tab and
/// single quotes stay literal.
pub fn push_escaped_attribute(out: &mut String, text: &str) {
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\r' => out.push_str("&#xD;"),
            '\n' => out.push_str("&#xA;"),
            other => out.push(other),
        }
    }
}

/// Error from [`read_xml_document`], before a caller maps it to its own enum.
#[derive(Debug)]
pub enum XmlFileError {
    /// Reading the file failed.
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    /// Parsing the file failed.
    Xml { path: PathBuf, source: XmlError },
}

impl std::fmt::Display for XmlFileError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io { path, source } => {
                write!(formatter, "I/O error for {}: {source}", path.display())
            }
            Self::Xml { path, source } => {
                write!(formatter, "XML error in {}: {source}", path.display())
            }
        }
    }
}

impl std::error::Error for XmlFileError {}

/// Read and tolerantly parse an XML file.
pub fn read_xml_document(path: &Path) -> Result<Document, XmlFileError> {
    let bytes = std::fs::read(path).map_err(|source| XmlFileError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    Document::parse_bytes(&bytes).map_err(|source| XmlFileError::Xml {
        path: path.to_path_buf(),
        source,
    })
}

/// Text content of a node, owned (entities decoded by the DOM).
pub fn text_of(document: &Document, node: NodeId) -> String {
    document
        .text_content(node)
        .map(|text| text.into_owned())
        .unwrap_or_default()
}

/// Trimmed text of the first direct child named `name`.
pub fn child_text_trimmed(document: &Document, parent: NodeId, name: &str) -> Option<String> {
    document
        .child_text(parent, name)
        .map(|text| text.trim().to_owned())
}

/// Trimmed, non-empty text of the first direct child named `name`.
pub fn child_text_nonempty(document: &Document, parent: NodeId, name: &str) -> Option<String> {
    child_text_trimmed(document, parent, name).filter(|text| !text.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_owned_and_trimmed_child_text() {
        let document = Document::parse("<A><B> x </B><C/></A>").unwrap();
        let root = document.root_element().unwrap();
        let child = document.child(root, "B").unwrap();
        assert_eq!(text_of(&document, child), " x ");
        assert_eq!(
            child_text_trimmed(&document, root, "B").as_deref(),
            Some("x")
        );
        assert_eq!(
            child_text_nonempty(&document, root, "B").as_deref(),
            Some("x")
        );
        assert_eq!(child_text_nonempty(&document, root, "C"), None);
        let missing = read_xml_document(Path::new("definitely-not-there.xml"));
        assert!(matches!(missing, Err(XmlFileError::Io { .. })));
        assert_eq!(escape_xml_text("a&<>"), "a&amp;&lt;&gt;");
        assert_eq!(escape_xml_attr("a\t\r\n\""), "a&#x9;&#xD;&#xA;&quot;");
        let mut out = String::new();
        push_escaped_attribute(&mut out, "a\tb\"");
        assert_eq!(out, "a\tb&quot;");
    }
}
