//! Core DOM model: arena storage, node and attribute types, and the
//! [`Document`] handle itself.

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;

use super::config::{Diagnostic, Encoding};
use super::text::decode_entities;

/// Sentinel for "no node" in the 32-bit arena links.
pub(super) const NONE: u32 = u32::MAX;

// ---------------------------------------------------------------------------
// Public types
// ---------------------------------------------------------------------------

/// Handle to a node in a [`Document`].
///
/// Handles are small `Copy` values. They are only meaningful for the document
/// that produced them; handles are document-local arena indices, so passing one
/// to a different document is not supported. (All methods bounds-check their
/// inputs and never panic, but an index may coincidentally address a different
/// node in the other document.) Handles stay valid while their node is
/// detached; detached nodes can be re-attached elsewhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(pub(super) u32);

/// The kind of a node in the DOM.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NodeKind {
    /// The implicit document node ([`Document::root`]). It owns the top-level
    /// nodes (elements, comments, whitespace, bare text in fragments, ...).
    Document,
    /// An XML element.
    Element,
    /// Character data (escaped text as written in the source).
    Text,
    /// A `<![CDATA[...]]>` section.
    CData,
    /// A `<!-- ... -->` comment.
    Comment,
    /// A `<?target data?>` processing instruction.
    ProcessingInstruction,
    /// A `<?xml ...?>` XML declaration.
    Declaration,
    /// A stray or unmatched end tag preserved by tolerant parsing.
    StrayEndTag,
    /// Raw markup that could not be parsed (tolerant recovery only).
    RawMarkup,
}

/// One attribute of an element.
///
/// `raw_value` is the entity-escaped source spelling; [`Attribute::value`]
/// returns the decoded semantic value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attribute {
    pub(super) name: String,
    pub(super) raw_value: String,
}

impl Attribute {
    /// Attribute name (including any namespace prefix, exactly as written).
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Decoded attribute value (`&amp;`, `&lt;`, `&#65;`, ... resolved).
    pub fn value(&self) -> Cow<'_, str> {
        decode_entities(&self.raw_value)
    }

    /// Entity-escaped value exactly as stored; safe to emit inside double
    /// quotes after decoding/re-escaping as the serializer does.
    pub fn raw_value(&self) -> &str {
        &self.raw_value
    }
}

/// Summary counts of a document, useful for reports and tests.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DocumentStats {
    /// All nodes in the tree (document node excluded).
    pub node_count: usize,
    /// Number of element nodes.
    pub elements: usize,
    /// Total number of attributes on elements.
    pub attributes: usize,
    /// Number of character-data nodes (including indentation whitespace).
    pub text_nodes: usize,
    pub cdata_nodes: usize,
    pub comments: usize,
    pub processing_instructions: usize,
    pub declarations: usize,
    pub stray_end_tags: usize,
    pub raw_markup_nodes: usize,
    /// Maximum element nesting depth; a top-level element has depth 1.
    pub max_depth: usize,
}

// ---------------------------------------------------------------------------
// Internal representation
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct Span {
    pub(super) start: u32,
    pub(super) end: u32,
}

impl Span {
    pub(super) const EMPTY: Span = Span { start: 0, end: 0 };

    pub(super) fn new(start: usize, end: usize) -> Self {
        debug_assert!(start <= end && end <= u32::MAX as usize);
        Span {
            start: start as u32,
            end: end as u32,
        }
    }

    pub(super) fn is_empty(self) -> bool {
        self.start == self.end
    }
}

/// How an element's start/end tags were written, which controls serialization.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Form {
    /// `<Name ...>...</Name>` (or regenerated as such after an edit).
    Explicit,
    /// `<Name .../>`.
    SelfClosing,
    /// `<Name ...>...</>` (Anno empty closing tag).
    AnnoEmpty,
    /// No closing tag exists (EOF or implicit close of malformed input); it is
    /// serialized without one so malformed input round-trips.
    Implicit,
}

#[derive(Clone)]
pub(super) struct NodeData {
    pub(super) kind: NodeKind,
    pub(super) form: Form,
    pub(super) parent: u32,
    pub(super) first_child: u32,
    pub(super) last_child: u32,
    pub(super) prev_sibling: u32,
    pub(super) next_sibling: u32,
    /// Raw span for the node in `Document::source`:
    /// element = whole start tag, text = escaped character data, cdata =
    /// content between `<![CDATA[` and `]]>`, comment = body, processing
    /// instruction / declaration = body without `<?...?>` delimiters, stray
    /// end tag / raw markup = the complete markup text.
    pub(super) raw: Span,
    /// Index into `Tree::elements` for element nodes, `NONE` otherwise.
    pub(super) element: u32,
}

impl NodeData {
    fn new(kind: NodeKind, form: Form, raw: Span) -> Self {
        Self {
            kind,
            form,
            parent: NONE,
            first_child: NONE,
            last_child: NONE,
            prev_sibling: NONE,
            next_sibling: NONE,
            raw,
            element: NONE,
        }
    }
}

#[derive(Clone)]
pub(super) struct ElementExtra {
    /// Span of the element's name inside its start tag (empty when the name is
    /// stored in `Tree::name_overrides`).
    pub(super) name: Span,
    /// Raw closing tag span for parsed explicit close tags. Empty for
    /// self-closing, Anno-empty, implicit and edited elements.
    pub(super) close_raw: Span,
    pub(super) attrs: Vec<Attribute>,
    /// `true` when the element was created or edited; start/end tags are then
    /// regenerated canonically instead of copied from the source.
    pub(super) dirty: bool,
}

#[derive(Clone)]
pub(super) struct Tree {
    pub(super) nodes: Vec<NodeData>,
    pub(super) elements: Vec<ElementExtra>,
    /// Owned raw lexeme overrides for edited / newly created non-element nodes.
    pub(super) raw_overrides: HashMap<u32, Box<str>>,
    /// Owned names for newly created or renamed elements.
    pub(super) name_overrides: HashMap<u32, Box<str>>,
    pub(super) diagnostics: Vec<Diagnostic>,
}

impl Tree {
    pub(super) fn new() -> Self {
        Self {
            nodes: vec![NodeData::new(
                NodeKind::Document,
                Form::Explicit,
                Span::EMPTY,
            )],
            elements: Vec::new(),
            raw_overrides: HashMap::new(),
            name_overrides: HashMap::new(),
            diagnostics: Vec::new(),
        }
    }

    pub(super) fn alloc(&mut self, kind: NodeKind, form: Form, raw: Span) -> u32 {
        debug_assert!(self.nodes.len() < NONE as usize);
        let index = self.nodes.len() as u32;
        self.nodes.push(NodeData::new(kind, form, raw));
        index
    }

    pub(super) fn alloc_element(
        &mut self,
        name: Span,
        attrs: Vec<Attribute>,
        form: Form,
        raw: Span,
    ) -> u32 {
        let index = self.alloc(NodeKind::Element, form, raw);
        let element = self.elements.len() as u32;
        self.elements.push(ElementExtra {
            name,
            close_raw: Span::EMPTY,
            attrs,
            dirty: false,
        });
        self.nodes[index as usize].element = element;
        index
    }

    /// Append `child` (which must be detached) as the last child of `parent`.
    pub(super) fn link_last(&mut self, parent: u32, child: u32) {
        let last = self.nodes[parent as usize].last_child;
        self.nodes[child as usize].parent = parent;
        self.nodes[child as usize].prev_sibling = last;
        self.nodes[child as usize].next_sibling = NONE;
        if last != NONE {
            self.nodes[last as usize].next_sibling = child;
        } else {
            self.nodes[parent as usize].first_child = child;
        }
        self.nodes[parent as usize].last_child = child;
    }

    /// Insert detached `child` beneath `parent` before `anchor` (or append when
    /// `anchor` is `None`).
    pub(super) fn link_before(&mut self, parent: u32, child: u32, anchor: Option<u32>) {
        match anchor {
            Some(anchor) => {
                let prev = self.nodes[anchor as usize].prev_sibling;
                self.nodes[child as usize].parent = parent;
                self.nodes[child as usize].prev_sibling = prev;
                self.nodes[child as usize].next_sibling = anchor;
                self.nodes[anchor as usize].prev_sibling = child;
                if prev != NONE {
                    self.nodes[prev as usize].next_sibling = child;
                } else {
                    self.nodes[parent as usize].first_child = child;
                }
            }
            None => self.link_last(parent, child),
        }
    }

    /// Unlink `child` from its parent. Links inside the child's own subtree are
    /// untouched.
    pub(super) fn detach(&mut self, child: u32) {
        let parent = self.nodes[child as usize].parent;
        if parent == NONE {
            return;
        }
        let prev = self.nodes[child as usize].prev_sibling;
        let next = self.nodes[child as usize].next_sibling;
        if prev != NONE {
            self.nodes[prev as usize].next_sibling = next;
        } else {
            self.nodes[parent as usize].first_child = next;
        }
        if next != NONE {
            self.nodes[next as usize].prev_sibling = prev;
        } else {
            self.nodes[parent as usize].last_child = prev;
        }
        self.nodes[child as usize].parent = NONE;
        self.nodes[child as usize].prev_sibling = NONE;
        self.nodes[child as usize].next_sibling = NONE;
    }

    pub(super) fn node(&self, index: u32) -> Option<&NodeData> {
        self.nodes.get(index as usize)
    }

    pub(super) fn span<'a>(&self, source: &'a str, span: Span) -> &'a str {
        source
            .get(span.start as usize..span.end as usize)
            .unwrap_or("")
    }

    /// Raw source lexeme (or owned override) belonging to a non-element node.
    pub(super) fn raw_content<'a>(&'a self, source: &'a str, index: u32) -> &'a str {
        if let Some(overridden) = self.raw_overrides.get(&index) {
            return overridden;
        }
        match self.nodes.get(index as usize) {
            Some(node) => self.span(source, node.raw),
            None => "",
        }
    }

    pub(super) fn element_name<'a>(&'a self, source: &'a str, index: u32) -> Option<&'a str> {
        if let Some(name) = self.name_overrides.get(&index) {
            return Some(name);
        }
        let node = self.nodes.get(index as usize)?;
        if node.kind != NodeKind::Element {
            return None;
        }
        let extra = self.elements.get(node.element as usize)?;
        Some(self.span(source, extra.name))
    }

    pub(super) fn attrs(&self, index: u32) -> &[Attribute] {
        match self.nodes.get(index as usize) {
            Some(node) if node.kind == NodeKind::Element => self
                .elements
                .get(node.element as usize)
                .map(|extra| extra.attrs.as_slice())
                .unwrap_or(&[]),
            _ => &[],
        }
    }
}

// ---------------------------------------------------------------------------
// Document
// ---------------------------------------------------------------------------

/// A parsed, editable XML document.
///
/// See the [module documentation](crate::asset_xml) for the supported dialect and the
/// lossless model. All navigation methods return `None`/an empty iterator for
/// invalid [`NodeId`]s and never panic on malformed DOM state.
#[derive(Clone)]
pub struct Document {
    pub(super) source: String,
    pub(super) encoding: Encoding,
    pub(super) tree: Tree,
}

impl fmt::Debug for Document {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Document")
            .field("encoding", &self.encoding)
            .field("node_count", &self.node_count())
            .field("diagnostics", &self.tree.diagnostics.len())
            .finish()
    }
}
