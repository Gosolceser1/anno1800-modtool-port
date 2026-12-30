//! Read-only DOM access: introspection, node navigation, and
//! name / attribute / text queries.

use std::borrow::Cow;

use super::config::{Diagnostic, Encoding};
use super::model::{Attribute, Document, DocumentStats, NONE, NodeId, NodeKind};
use super::text::decode_entities;

impl Document {
    // -- Introspection ------------------------------------------------------

    /// The document node, which owns top-level nodes.
    pub fn root(&self) -> NodeId {
        NodeId(0)
    }

    /// First top-level element, if any.
    pub fn root_element(&self) -> Option<NodeId> {
        self.root_elements().next()
    }

    /// Iterates the top-level elements (more than one only for fragments
    /// recovered in tolerant mode).
    pub fn root_elements(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.children(self.root())
            .filter(move |&child| self.node_kind(child) == Some(NodeKind::Element))
    }

    /// The encoding used for the source bytes; [`Document::to_bytes`] emits the
    /// same encoding (and BOM flag).
    pub fn encoding(&self) -> Encoding {
        self.encoding
    }

    /// The decoded source text. Diagnostic offsets refer to byte positions in
    /// this string.
    pub fn source(&self) -> &str {
        &self.source
    }

    /// Non-fatal problems recovered while parsing (empty for a clean document).
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.tree.diagnostics
    }

    /// `true` when no recovery diagnostics were recorded. Because tolerant
    /// parsing records a diagnostic for every structural problem strict mode
    /// would reject, this is equivalent to "strict mode would accept this
    /// input" (with Anno's `</>` always accepted).
    pub fn is_well_formed(&self) -> bool {
        self.tree.diagnostics.is_empty()
    }

    /// Number of DOM nodes, excluding the implicit document node.
    pub fn node_count(&self) -> usize {
        self.tree.nodes.len().saturating_sub(1)
    }

    /// Compute node counts and maximum element depth in one tree walk.
    pub fn stats(&self) -> DocumentStats {
        let mut stats = DocumentStats::default();
        for node in &self.tree.nodes {
            match node.kind {
                NodeKind::Document => {}
                NodeKind::Element => {
                    stats.elements += 1;
                    stats.attributes += self
                        .tree
                        .elements
                        .get(node.element as usize)
                        .map(|extra| extra.attrs.len())
                        .unwrap_or(0);
                }
                NodeKind::Text => stats.text_nodes += 1,
                NodeKind::CData => stats.cdata_nodes += 1,
                NodeKind::Comment => stats.comments += 1,
                NodeKind::ProcessingInstruction => stats.processing_instructions += 1,
                NodeKind::Declaration => stats.declarations += 1,
                NodeKind::StrayEndTag => stats.stray_end_tags += 1,
                NodeKind::RawMarkup => stats.raw_markup_nodes += 1,
            }
        }
        stats.node_count = self.node_count();

        // Iterative walk for the maximum element nesting depth.
        let mut stack: Vec<(u32, usize)> = Vec::new();
        let mut child = self.tree.nodes[0].last_child;
        while child != NONE {
            stack.push((child, 0));
            child = self.tree.nodes[child as usize].prev_sibling;
        }
        while let Some((index, parent_depth)) = stack.pop() {
            let node = &self.tree.nodes[index as usize];
            let depth = if node.kind == NodeKind::Element {
                let depth = parent_depth + 1;
                if depth > stats.max_depth {
                    stats.max_depth = depth;
                }
                depth
            } else {
                parent_depth
            };
            let mut child = node.last_child;
            while child != NONE {
                stack.push((child, depth));
                child = self.tree.nodes[child as usize].prev_sibling;
            }
        }
        stats
    }

    // -- Node classification and navigation ---------------------------------

    /// Kind of a node, or `None` for an invalid handle.
    pub fn node_kind(&self, id: NodeId) -> Option<NodeKind> {
        self.tree.node(id.0).map(|node| node.kind)
    }

    /// Parent of a node; `None` for the document node, detached nodes and
    /// invalid handles.
    pub fn parent(&self, id: NodeId) -> Option<NodeId> {
        let node = self.tree.node(id.0)?;
        (node.parent != NONE).then_some(NodeId(node.parent))
    }

    /// First child of any kind.
    pub fn first_child(&self, id: NodeId) -> Option<NodeId> {
        let node = self.tree.node(id.0)?;
        (node.first_child != NONE).then_some(NodeId(node.first_child))
    }

    /// Last child of any kind.
    pub fn last_child(&self, id: NodeId) -> Option<NodeId> {
        let node = self.tree.node(id.0)?;
        (node.last_child != NONE).then_some(NodeId(node.last_child))
    }

    /// Next sibling of any kind.
    pub fn next_sibling(&self, id: NodeId) -> Option<NodeId> {
        let node = self.tree.node(id.0)?;
        (node.next_sibling != NONE).then_some(NodeId(node.next_sibling))
    }

    /// Previous sibling of any kind.
    pub fn prev_sibling(&self, id: NodeId) -> Option<NodeId> {
        let node = self.tree.node(id.0)?;
        (node.prev_sibling != NONE).then_some(NodeId(node.prev_sibling))
    }

    /// All direct children of `id` (elements, text, comments, ...) in document
    /// order.
    pub fn children(&self, id: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        let mut next = NONE;
        if let Some(node) = self.tree.node(id.0) {
            next = node.first_child;
        }
        std::iter::from_fn(move || {
            if next == NONE {
                return None;
            }
            let current = next;
            next = self.tree.nodes[current as usize].next_sibling;
            Some(NodeId(current))
        })
    }

    /// Direct element children of `id`, in document order.
    pub fn child_elements(&self, id: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        self.children(id)
            .filter(move |&child| self.node_kind(child) == Some(NodeKind::Element))
    }

    /// First direct child element named `name`.
    pub fn child(&self, id: NodeId, name: &str) -> Option<NodeId> {
        self.child_elements(id)
            .find(|&child| self.name(child) == Some(name))
    }

    /// All direct child elements named `name`.
    pub fn children_named<'a>(
        &'a self,
        id: NodeId,
        name: &'a str,
    ) -> impl Iterator<Item = NodeId> + 'a {
        self.child_elements(id)
            .filter(move |&child| self.name(child) == Some(name))
    }

    /// All descendants of `id` in pre-order, including text, comments and
    /// recovered markup. `id` itself is not yielded.
    pub fn descendants(&self, id: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        let mut stack: Vec<u32> = Vec::new();
        if let Some(node) = self.tree.node(id.0) {
            let mut child = node.last_child;
            while child != NONE {
                stack.push(child);
                child = self.tree.nodes[child as usize].prev_sibling;
            }
        }
        std::iter::from_fn(move || {
            let current = stack.pop()?;
            let mut child = self.tree.nodes[current as usize].last_child;
            while child != NONE {
                stack.push(child);
                child = self.tree.nodes[child as usize].prev_sibling;
            }
            Some(NodeId(current))
        })
    }

    /// All descendant elements named `name`, in document order.
    pub fn descendants_named<'a>(
        &'a self,
        id: NodeId,
        name: &'a str,
    ) -> impl Iterator<Item = NodeId> + 'a {
        self.descendants(id)
            .filter(move |&node| self.name(node) == Some(name))
    }

    /// Ancestors of `id`, nearest first. The document node is included; `id`
    /// itself is not.
    pub fn ancestors(&self, id: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        let mut next = self.parent(id);
        std::iter::from_fn(move || {
            let current = next?;
            next = self.parent(current);
            Some(current)
        })
    }

    /// Follows direct child element steps, e.g. `&["Values", "Standard", "GUID"]`.
    /// An empty path returns `Some(from)` when `from` is valid.
    pub fn find_path(&self, from: NodeId, path: &[&str]) -> Option<NodeId> {
        self.tree.node(from.0)?;
        let mut current = from;
        for name in path {
            current = self.child(current, name)?;
        }
        Some(current)
    }

    // -- Names, attributes and text -----------------------------------------

    /// Element name (including namespace prefix) exactly as written.
    pub fn name(&self, id: NodeId) -> Option<&str> {
        let node = self.tree.node(id.0)?;
        if node.kind != NodeKind::Element {
            return None;
        }
        self.tree.element_name(&self.source, id.0)
    }

    /// Decoded value of attribute `name` on element `id`.
    pub fn attr(&self, id: NodeId, name: &str) -> Option<Cow<'_, str>> {
        self.tree
            .attrs(id.0)
            .iter()
            .find(|attr| attr.name() == name)
            .map(Attribute::value)
    }

    /// Whether element `id` has an attribute named `name`.
    pub fn has_attr(&self, id: NodeId, name: &str) -> bool {
        self.tree.attrs(id.0).iter().any(|attr| attr.name() == name)
    }

    /// All attributes of element `id` in source order (empty for non-elements).
    pub fn attrs(&self, id: NodeId) -> &[Attribute] {
        self.tree.attrs(id.0)
    }

    /// Decoded text content, following DOM `textContent` semantics:
    ///
    /// * element / document node: concatenation of all descendant [`Text`] and
    ///   [`CData`] nodes (comments and processing instructions are excluded);
    /// * [`NodeKind::Text`]: decoded character data;
    /// * [`NodeKind::CData`]: CDATA content verbatim;
    /// * any other node kind: `None`.
    ///
    /// Returns `None` for an invalid handle.
    ///
    /// [`Text`]: NodeKind::Text
    /// [`CData`]: NodeKind::CData
    pub fn text_content(&self, id: NodeId) -> Option<Cow<'_, str>> {
        let node = self.tree.node(id.0)?;
        match node.kind {
            NodeKind::Text => Some(decode_entities(self.raw_of(id.0))),
            NodeKind::CData => Some(Cow::Borrowed(self.raw_of(id.0))),
            NodeKind::Element | NodeKind::Document => {
                // Fast path: one text/CDATA child, possibly surrounded by
                // comments or processing instructions.
                let mut single: Option<u32> = None;
                let mut multiple = false;
                for child in self.children(id) {
                    match self.tree.nodes[child.0 as usize].kind {
                        NodeKind::Text | NodeKind::CData => {
                            if single.is_some() {
                                multiple = true;
                                break;
                            }
                            single = Some(child.0);
                        }
                        NodeKind::Comment
                        | NodeKind::ProcessingInstruction
                        | NodeKind::Declaration => {}
                        _ => {
                            multiple = true;
                            break;
                        }
                    }
                }
                if !multiple {
                    return match single {
                        Some(child) => self.text_content(NodeId(child)),
                        None => Some(Cow::Borrowed("")),
                    };
                }
                let mut out = String::new();
                for descendant in self.descendants(id) {
                    match self.tree.nodes[descendant.0 as usize].kind {
                        NodeKind::Text => out.push_str(&decode_entities(self.raw_of(descendant.0))),
                        NodeKind::CData => out.push_str(self.raw_of(descendant.0)),
                        _ => {}
                    }
                }
                Some(Cow::Owned(out))
            }
            _ => None,
        }
    }

    /// Text content of the first direct child element named `name`.
    pub fn child_text(&self, id: NodeId, name: &str) -> Option<Cow<'_, str>> {
        self.text_content(self.child(id, name)?)
    }

    /// Text content reached by following direct child steps from `from`.
    pub fn path_text(&self, from: NodeId, path: &[&str]) -> Option<Cow<'_, str>> {
        self.text_content(self.find_path(from, path)?)
    }

    /// Content of a comment node, without the `<!--` / `-->` delimiters.
    pub fn comment(&self, id: NodeId) -> Option<&str> {
        if self.node_kind(id) == Some(NodeKind::Comment) {
            Some(self.raw_of(id.0))
        } else {
            None
        }
    }

    /// Raw markup of a [`NodeKind::StrayEndTag`] or [`NodeKind::RawMarkup`]
    /// node (e.g. `</ModOp>` or an unparsable trailing fragment).
    pub fn raw_markup(&self, id: NodeId) -> Option<&str> {
        match self.node_kind(id) {
            Some(NodeKind::StrayEndTag) | Some(NodeKind::RawMarkup) => Some(self.raw_of(id.0)),
            _ => None,
        }
    }

    /// `(target, data)` of a processing instruction. `data` has leading
    /// whitespace after the target removed; the original bytes are preserved
    /// for serialization.
    pub fn processing_instruction(&self, id: NodeId) -> Option<(&str, &str)> {
        if self.node_kind(id) != Some(NodeKind::ProcessingInstruction) {
            return None;
        }
        let raw = self.raw_of(id.0).trim_start();
        let end = raw.find(|ch: char| ch.is_whitespace()).unwrap_or(raw.len());
        Some((&raw[..end], raw[end..].trim_start()))
    }

    /// Body of the first XML declaration at the top level (the text between
    /// `<?xml` and `?>`), or `None` when the document has no declaration.
    pub fn xml_declaration(&self) -> Option<&str> {
        for child in self.children(self.root()) {
            if self.node_kind(child) == Some(NodeKind::Declaration) {
                return Some(self.raw_of(child.0));
            }
        }
        None
    }

    fn raw_of(&self, index: u32) -> &str {
        self.tree.raw_content(&self.source, index)
    }
}
