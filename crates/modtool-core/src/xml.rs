//! Small XML helpers shared by the crates that read and patch asset XML.

use crate::asset_xml::{Document, NodeId};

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
    }
}
