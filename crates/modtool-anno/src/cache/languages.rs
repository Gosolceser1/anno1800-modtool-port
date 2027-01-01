//! The texts of a language.

use super::*;
use modtool_core::xml::text_of;

pub(super) enum TextEntryKind {
    /// `//Texts/Text` in `texts_<lang>.xml`.
    Game,
    /// `//ModOp/Text` in a mod's `texts_<lang>.xml`.
    ModOps,
}

pub(super) struct TextEntryCollection {
    pub(super) entries: Vec<(String, String)>,
    pub(super) total: usize,
    pub(super) failure: Option<usize>,
}

pub(super) fn collect_text_entries(
    document: &Document,
    kind: TextEntryKind,
) -> TextEntryCollection {
    let nodes: Vec<NodeId> = match kind {
        TextEntryKind::Game => {
            let root = document.root();
            let mut texts: Vec<NodeId> = Vec::new();
            if let Some(root_element) = document.root_element()
                && document.name(root_element) == Some("Texts")
            {
                texts.push(root_element);
            }
            texts.extend(document.descendants_named(root, "Texts").filter(|&node| {
                document
                    .root_element()
                    .is_none_or(|root_element| node != root_element)
            }));
            texts
                .into_iter()
                .flat_map(|texts_node| {
                    document
                        .children_named(texts_node, "Text")
                        .collect::<Vec<_>>()
                })
                .collect()
        }
        TextEntryKind::ModOps => all_elements_named(document, "ModOp")
            .into_iter()
            .flat_map(|modop| document.children_named(modop, "Text").collect::<Vec<_>>())
            .collect(),
    };
    let total = nodes.len();
    let mut entries = Vec::with_capacity(total);
    for (index, node) in nodes.into_iter().enumerate() {
        let Some(guid) = document.child(node, "GUID") else {
            return TextEntryCollection {
                entries,
                total,
                failure: Some(index),
            };
        };
        let Some(text_node) = document.child(node, "Text") else {
            return TextEntryCollection {
                entries,
                total,
                failure: Some(index),
            };
        };
        let value = text_of(document, guid);
        let mut text = text_of(document, text_node);
        if modtool_core::game_text::is_placeholder(&text) {
            // A text the game never wrote: the object has no name.
            continue;
        }
        text = text.replace("<br/>", "").replace("<br>", "");
        entries.push((value, text));
    }
    TextEntryCollection {
        entries,
        total,
        failure: None,
    }
}
