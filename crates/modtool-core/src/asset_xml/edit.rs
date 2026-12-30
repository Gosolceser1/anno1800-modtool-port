//! DOM editing: creating nodes, mutating the tree, editing names,
//! attributes and text, and cloning subtrees.

use quick_xml::escape::{escape as xml_escape, partial_escape};

use super::error::XmlError;
use super::model::{Attribute, Document, ElementExtra, Form, NONE, NodeId, NodeKind, Span};
use super::text::is_valid_xml_name;

impl Document {
    // -- Editing ------------------------------------------------------------

    /// Create a detached empty element (`<name></name>` once serialized).
    pub fn new_element(&mut self, name: &str) -> Result<NodeId, XmlError> {
        if !is_valid_xml_name(name) {
            return Err(XmlError::InvalidName(name.to_owned()));
        }
        let index = self
            .tree
            .alloc(NodeKind::Element, Form::Explicit, Span::EMPTY);
        let element = self.tree.elements.len() as u32;
        self.tree.elements.push(ElementExtra {
            name: Span::EMPTY,
            close_raw: Span::EMPTY,
            attrs: Vec::new(),
            dirty: true,
        });
        self.tree.nodes[index as usize].element = element;
        self.tree
            .name_overrides
            .insert(index, name.to_owned().into_boxed_str());
        Ok(NodeId(index))
    }

    /// Create a detached text node. `text` is semantic character data; `&`,
    /// `<` and `>` are escaped canonically (`&amp;`, `&lt;`, `&gt;`).
    pub fn new_text(&mut self, text: &str) -> NodeId {
        let index = self.tree.alloc(NodeKind::Text, Form::Explicit, Span::EMPTY);
        let raw = partial_escape(text).into_owned().into_boxed_str();
        self.tree.raw_overrides.insert(index, raw);
        NodeId(index)
    }

    /// Create a detached CDATA node. A `]]>` sequence in `content` is split
    /// across two CDATA sections on serialization, so the text content is
    /// preserved exactly.
    pub fn new_cdata(&mut self, content: &str) -> NodeId {
        let index = self
            .tree
            .alloc(NodeKind::CData, Form::Explicit, Span::EMPTY);
        self.tree
            .raw_overrides
            .insert(index, content.to_owned().into_boxed_str());
        NodeId(index)
    }

    /// Create a detached comment. Rejects content containing `--` or ending in
    /// `-`, which cannot be represented as well-formed XML.
    pub fn new_comment(&mut self, content: &str) -> Result<NodeId, XmlError> {
        if content.contains("--") || content.ends_with('-') {
            return Err(XmlError::InvalidOperation(
                "comment content must not contain \"--\" or end with '-'".to_owned(),
            ));
        }
        let index = self
            .tree
            .alloc(NodeKind::Comment, Form::Explicit, Span::EMPTY);
        self.tree
            .raw_overrides
            .insert(index, content.to_owned().into_boxed_str());
        Ok(NodeId(index))
    }

    /// Append `child` as the last child of `parent`.
    ///
    /// `child` may be newly created or already attached elsewhere (it is moved).
    /// Appending to a self-closing element expands it to an explicit
    /// `<Name>...</Name>`; appending to an implicitly closed element gives it a
    /// closing tag. Returns an error for non-container parents, the document
    /// node as child, or moves that would create a cycle.
    pub fn append_child(&mut self, parent: NodeId, child: NodeId) -> Result<(), XmlError> {
        self.attach(parent, child, Anchor::Append)
    }

    /// Insert `child` as the first child of `parent`.
    pub fn prepend_child(&mut self, parent: NodeId, child: NodeId) -> Result<(), XmlError> {
        self.attach(parent, child, Anchor::Prepend)
    }

    /// Insert `child` into `parent` immediately before `reference`. `reference`
    /// must be a current child of `parent`.
    pub fn insert_before(
        &mut self,
        parent: NodeId,
        reference: NodeId,
        child: NodeId,
    ) -> Result<(), XmlError> {
        self.attach(parent, child, Anchor::Before(reference.0))
    }

    /// Insert `child` into `parent` immediately after `reference`. `reference`
    /// must be a current child of `parent`.
    pub fn insert_after(
        &mut self,
        parent: NodeId,
        reference: NodeId,
        child: NodeId,
    ) -> Result<(), XmlError> {
        self.attach(parent, child, Anchor::After(reference.0))
    }

    /// Detach a node (and its subtree) from its parent. The node stays in the
    /// document arena and can be re-attached or cloned. Removing an already
    /// detached node is a no-op; removing the document node is an error.
    pub fn remove(&mut self, id: NodeId) -> Result<(), XmlError> {
        if self.tree.node(id.0).is_none() {
            return Err(XmlError::InvalidNode);
        }
        if id.0 == 0 {
            return Err(XmlError::InvalidOperation(
                "cannot remove the document node".to_owned(),
            ));
        }
        self.tree.detach(id.0);
        Ok(())
    }

    /// Create a text node from `text` and append it to `parent`.
    pub fn append_text(&mut self, parent: NodeId, text: &str) -> Result<NodeId, XmlError> {
        let parent = self.require_container(parent)?;
        let child = self.new_text(text);
        self.attach(NodeId(parent), child, Anchor::Append)?;
        Ok(child)
    }

    /// Set the text content of a node, following DOM semantics:
    ///
    /// * [`NodeKind::Element`]: removes all children and, when `text` is
    ///   non-empty, appends one text node;
    /// * [`NodeKind::Text`]: replaces the character data (re-escaped);
    /// * [`NodeKind::CData`]: replaces the CDATA content.
    ///
    /// Other node kinds are rejected. Editing a self-closing element expands
    /// it; editing an implicitly closed element gives it a closing tag.
    pub fn set_text_content(&mut self, id: NodeId, text: &str) -> Result<(), XmlError> {
        let node = self.tree.node(id.0).ok_or(XmlError::InvalidNode)?;
        match node.kind {
            NodeKind::Text => {
                let raw = partial_escape(text).into_owned().into_boxed_str();
                self.tree.raw_overrides.insert(id.0, raw);
                Ok(())
            }
            NodeKind::CData => {
                self.tree
                    .raw_overrides
                    .insert(id.0, text.to_owned().into_boxed_str());
                Ok(())
            }
            NodeKind::Element => {
                self.clear_children(id.0);
                if !text.is_empty() {
                    let child = self.new_text(text);
                    self.attach(id, child, Anchor::Append)?;
                }
                Ok(())
            }
            _ => Err(XmlError::InvalidOperation(
                "set_text_content is supported for element, text and CDATA nodes".to_owned(),
            )),
        }
    }

    /// Rename an element. The element's own tags are regenerated canonically;
    /// its children and attributes are preserved.
    pub fn set_element_name(&mut self, id: NodeId, name: &str) -> Result<(), XmlError> {
        let index = self.require_element(id)?;
        if !is_valid_xml_name(name) {
            return Err(XmlError::InvalidName(name.to_owned()));
        }
        if self.tree.element_name(&self.source, index) == Some(name) {
            return Ok(());
        }
        self.tree
            .name_overrides
            .insert(index, name.to_owned().into_boxed_str());
        self.mark_element_modified(index);
        Ok(())
    }

    /// Set (insert or replace) attribute `name` to the semantic value `value`.
    /// Returns the previous decoded value, if any. The element's own tags are
    /// regenerated canonically.
    pub fn set_attr(
        &mut self,
        id: NodeId,
        name: &str,
        value: &str,
    ) -> Result<Option<String>, XmlError> {
        let index = self.require_element(id)?;
        if !is_valid_xml_name(name) {
            return Err(XmlError::InvalidName(name.to_owned()));
        }
        let raw_value = xml_escape(value).into_owned();
        let element = self.tree.nodes[index as usize].element as usize;
        let mut previous = None;
        let mut replaced = false;
        for attr in self.tree.elements[element].attrs.iter_mut() {
            if attr.name == name {
                previous = Some(attr.value().into_owned());
                attr.raw_value = raw_value.clone();
                replaced = true;
                break;
            }
        }
        if !replaced {
            self.tree.elements[element].attrs.push(Attribute {
                name: name.to_owned(),
                raw_value,
            });
        }
        self.mark_element_modified(index);
        Ok(previous)
    }

    /// Remove attribute `name` from element `id`. Returns the previous decoded
    /// value if the attribute existed. The element's own tags are regenerated
    /// canonically when something was removed.
    pub fn remove_attr(&mut self, id: NodeId, name: &str) -> Result<Option<String>, XmlError> {
        let index = self.require_element(id)?;
        let element = self.tree.nodes[index as usize].element as usize;
        let attrs = &mut self.tree.elements[element].attrs;
        let Some(position) = attrs.iter().position(|attr| attr.name == name) else {
            return Ok(None);
        };
        let removed = attrs.remove(position);
        let previous = removed.value().into_owned();
        self.mark_element_modified(index);
        Ok(Some(previous))
    }

    /// Deep-clone the subtree rooted at `id` and return the detached clone.
    /// Duplicate nodes keep all attributes, children, lexical forms and
    /// diagnostic-recovered structure. The document node itself cannot be
    /// cloned.
    pub fn clone_subtree(&mut self, id: NodeId) -> Result<NodeId, XmlError> {
        if self.tree.node(id.0).is_none() {
            return Err(XmlError::InvalidNode);
        }
        if id.0 == 0 {
            return Err(XmlError::InvalidOperation(
                "cannot clone the document node".to_owned(),
            ));
        }
        let new_root = self.clone_node_shallow(id.0);
        let mut stack = vec![(id.0, new_root)];
        while let Some((old, new)) = stack.pop() {
            let mut child = self.tree.nodes[old as usize].first_child;
            while child != NONE {
                let new_child = self.clone_node_shallow(child);
                self.tree.link_last(new, new_child);
                stack.push((child, new_child));
                child = self.tree.nodes[child as usize].next_sibling;
            }
        }
        Ok(NodeId(new_root))
    }

    // -- Internal editing helpers -------------------------------------------

    fn require_element(&self, id: NodeId) -> Result<u32, XmlError> {
        let node = self.tree.node(id.0).ok_or(XmlError::InvalidNode)?;
        if node.kind != NodeKind::Element {
            return Err(XmlError::InvalidOperation(format!(
                "node {id:?} is not an element"
            )));
        }
        Ok(id.0)
    }

    fn require_container(&self, id: NodeId) -> Result<u32, XmlError> {
        let node = self.tree.node(id.0).ok_or(XmlError::InvalidNode)?;
        match node.kind {
            NodeKind::Element | NodeKind::Document => Ok(id.0),
            _ => Err(XmlError::InvalidOperation(format!(
                "node {id:?} cannot contain children"
            ))),
        }
    }

    /// Mark an element as edited: its tags are regenerated canonically and an
    /// implicitly closed element gains a closing tag so edited output is
    /// well-formed.
    fn mark_element_modified(&mut self, index: u32) {
        let element = self.tree.nodes[index as usize].element;
        if let Some(extra) = self.tree.elements.get_mut(element as usize) {
            extra.dirty = true;
        }
        if self.tree.nodes[index as usize].form == Form::Implicit {
            self.tree.nodes[index as usize].form = Form::Explicit;
        }
    }

    fn clear_children(&mut self, index: u32) {
        let mut child = self.tree.nodes[index as usize].first_child;
        while child != NONE {
            let next = self.tree.nodes[child as usize].next_sibling;
            self.tree.detach(child);
            child = next;
        }
    }

    fn clone_node_shallow(&mut self, old: u32) -> u32 {
        let node = self.tree.nodes[old as usize].clone();
        let index = self.tree.alloc(node.kind, node.form, node.raw);
        if node.kind == NodeKind::Element {
            let extra = self.tree.elements[node.element as usize].clone();
            let position = self.tree.elements.len() as u32;
            self.tree.elements.push(extra);
            self.tree.nodes[index as usize].element = position;
            if let Some(name) = self.tree.name_overrides.get(&old).cloned() {
                self.tree.name_overrides.insert(index, name);
            }
        }
        if let Some(raw) = self.tree.raw_overrides.get(&old).cloned() {
            self.tree.raw_overrides.insert(index, raw);
        }
        index
    }

    fn attach(&mut self, parent: NodeId, child: NodeId, anchor: Anchor) -> Result<(), XmlError> {
        let parent_index = self.require_container(parent)?;
        let child_index = child.0;
        if self.tree.node(child_index).is_none() {
            return Err(XmlError::InvalidNode);
        }
        if child_index == 0 {
            return Err(XmlError::InvalidOperation(
                "cannot attach the document node as a child".to_owned(),
            ));
        }
        if parent_index == child_index {
            return Err(XmlError::InvalidOperation(
                "cannot attach a node to itself".to_owned(),
            ));
        }
        // Moving a node into its own subtree would create a cycle.
        let mut cursor = Some(parent_index);
        while let Some(index) = cursor {
            if index == child_index {
                return Err(XmlError::InvalidOperation(
                    "cannot move a node into its own descendant".to_owned(),
                ));
            }
            cursor = self
                .tree
                .node(index)
                .and_then(|node| (node.parent != NONE).then_some(node.parent));
        }

        // Validate the anchor and detect no-op moves.
        match anchor {
            Anchor::Append => {
                if self.tree.nodes[parent_index as usize].last_child == child_index {
                    return Ok(());
                }
            }
            Anchor::Prepend => {
                if self.tree.nodes[parent_index as usize].first_child == child_index {
                    return Ok(());
                }
            }
            Anchor::Before(reference) | Anchor::After(reference) => {
                let reference_node = self.tree.node(reference).ok_or(XmlError::InvalidNode)?;
                if reference_node.parent != parent_index {
                    return Err(XmlError::InvalidOperation(
                        "reference node is not a child of the given parent".to_owned(),
                    ));
                }
                if reference == child_index {
                    return Ok(());
                }
                if matches!(anchor, Anchor::After(_))
                    && self.tree.nodes[reference as usize].next_sibling == child_index
                {
                    return Ok(());
                }
            }
        }

        let before = match anchor {
            Anchor::Append => None,
            Anchor::Prepend => {
                let first = self.tree.nodes[parent_index as usize].first_child;
                (first != NONE).then_some(first)
            }
            Anchor::Before(reference) => Some(reference),
            Anchor::After(reference) => {
                let next = self.tree.nodes[reference as usize].next_sibling;
                (next != NONE).then_some(next)
            }
        };

        self.tree.detach(child_index);

        // A self-closing or implicitly closed parent must become explicit so
        // the new child is actually enclosed by matching tags.
        if self.tree.nodes[parent_index as usize].kind == NodeKind::Element {
            match self.tree.nodes[parent_index as usize].form {
                Form::SelfClosing => {
                    self.tree.nodes[parent_index as usize].form = Form::Explicit;
                    let element = self.tree.nodes[parent_index as usize].element as usize;
                    self.tree.elements[element].dirty = true;
                }
                Form::Implicit => {
                    self.tree.nodes[parent_index as usize].form = Form::Explicit;
                }
                Form::Explicit | Form::AnnoEmpty => {}
            }
        }

        self.tree.link_before(parent_index, child_index, before);
        Ok(())
    }
}

#[derive(Debug, Clone, Copy)]
enum Anchor {
    Append,
    Prepend,
    Before(u32),
    After(u32),
}
