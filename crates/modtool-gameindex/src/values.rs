//! Effective value trees and the merge rules of the 1800 asset database.
//!
//! # Confirmed engine rules used here
//!
//! * An asset starts from its `<Template>`'s `<Properties>` when the template
//!   is known; otherwise from a copy of the `BaseAssetGUID` asset (or, for a
//!   scenario overlay, the `ScenarioBaseAssetGUID` asset). The asset's own
//!   `<Values>` is then read **over** that copy. A read of a value later never
//!   walks up to the base (`data-loading-speed.md`, 2026-12-24).
//! * Missing defaults come from `properties.xml`: `DefaultValues/<Property>`
//!   for a whole property and `DefaultContainerValues/<Property>` for the
//!   items of nested containers (lists and structs).
//! * Structs inherit field by field. A tag that is present in the overlay
//!   keeps inherited fields it does not mention.
//! * Lists (`<Item>` vectors): when the list tag is present in the overlay the
//!   inherited list is cleared first, also when the tag is empty. Each `<Item>`
//!   starts from the inherited item selected by
//!   `VectorElement/InheritedIndex`, or from the default item when no index is
//!   given or the index is past the end. Other `VectorElement` content
//!   (`InheritanceMapV2`) is authoring metadata and is dropped from effective
//!   values.
//! * An empty number keeps the inherited value; an empty text becomes empty
//!   (the text part is inferred by the reference itself; see README).
//!
//! # Inferred / chosen rules
//!
//! * Lists are recognised as a container whose element children are all
//!   `Item`/`Item ` **and** that either has at least two items, an item with
//!   element children, or an empty item. A single text-only `<Item>` is the
//!   scalar field `Item` (this occurs 206 times in the shipped main file as
//!   `<Item><Item>112548</Item></Item>`). This heuristic is exact on all
//!   71,464 list containers of the shipped 1800 `assets.xml`.
//! * Repeated non-list children with the same name (`TriggerCondition/Values`
//!   in three shipped places) are matched occurrence by occurrence and the
//!   surplus is preserved.
//! * `DefaultContainerValues` is interpreted as follows (matches every shape
//!   checked in the shipped file): for property `P`, a child `C` of
//!   `DefaultContainerValues/P` is the default content of the first-level
//!   container `C`; deeper containers are reached through
//!   `<ContainerValues>` nodes, e.g. `DifficultySettings/StartShips` has
//!   `ContainerValues/Ships`, whose item default has `ContainerValues/ShipLoad`.
//!   A list's default item is that content; for a struct it supplies fields
//!   missing from the merged struct.
//! * Empty leaf values are treated as "empty number keeps inherited" when the
//!   inherited text parses as an integer or float, otherwise as empty text.

use std::collections::BTreeMap;

use modtool_core::asset_xml::{Document, NodeId};
use serde::Serialize;

use crate::properties::PropertyDefaults;
use crate::scenario::LayerId;

/// One XML value: trimmed text or an element.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum Value {
    Text(String),
    Element(Element),
}

/// An XML element in a value tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Element {
    pub name: String,
    pub children: Vec<Value>,
    /// True when this element is an `<Item>` vector (its children are list
    /// items). Serialized so tests and reports can see list-ness.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub list: bool,
}

/// A `true` item tag: the engine accepts `Item` and `Item ` (trailing space).
pub fn is_item_name(name: &str) -> bool {
    name == "Item" || name == "Item "
}

fn children_form_list(children: &[Element]) -> bool {
    if children.is_empty() || !children.iter().all(|child| is_item_name(&child.name)) {
        return false;
    }
    // A list has at least two items, or one item that is a struct (element
    // children) or empty (an overridden/placeholder item). A lone text-only
    // `<Item>` is a scalar field named Item.
    children.len() >= 2
        || children.iter().any(|child| {
            child.has_element_children() || (child.children.is_empty() && child.text().is_none())
        })
}

impl Element {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            children: Vec::new(),
            list: false,
        }
    }

    /// Build an element from already-built child elements and detect list-ness.
    pub fn from_children(name: &str, children: Vec<Element>) -> Self {
        let list = children_form_list(&children);
        Self {
            name: name.to_owned(),
            children: children.into_iter().map(Value::Element).collect(),
            list,
        }
    }

    /// Convert a DOM element (from `modtool-core`'s tolerant XML DOM) into a
    /// value element. Attributes, comments and processing instructions are
    /// not part of asset values and are not visited. Surrounding whitespace
    /// of leaf text is trimmed.
    pub fn from_doc(doc: &Document, node: NodeId) -> Self {
        let name = doc.name(node).unwrap_or_default().to_owned();
        let child_nodes: Vec<NodeId> = doc.child_elements(node).collect();
        if child_nodes.is_empty() {
            let text = doc
                .text_content(node)
                .map(|content| content.trim().to_owned())
                .unwrap_or_default();
            let mut element = Element::new(name);
            if !text.is_empty() {
                element.children.push(Value::Text(text));
            }
            element
        } else {
            let children: Vec<Element> = child_nodes
                .into_iter()
                .map(|child| Element::from_doc(doc, child))
                .collect();
            Element::from_children(&name, children)
        }
    }

    pub fn is_empty_leaf(&self) -> bool {
        !self.has_element_children() && self.text().is_none_or(str::is_empty)
    }

    pub fn has_element_children(&self) -> bool {
        self.children
            .iter()
            .any(|child| matches!(child, Value::Element(_)))
    }

    /// The text of a leaf element (exactly one text child).
    pub fn text(&self) -> Option<&str> {
        match self.children.as_slice() {
            [Value::Text(text)] => Some(text.as_str()),
            _ => None,
        }
    }

    pub fn set_text(&mut self, text: impl Into<String>) {
        self.children.clear();
        self.children.push(Value::Text(text.into()));
        self.list = false;
    }

    pub fn text_if_nonempty(&self) -> Option<&str> {
        self.text().filter(|text| !text.is_empty())
    }

    pub fn element_children(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|child| match child {
            Value::Element(element) => Some(element),
            Value::Text(_) => None,
        })
    }

    pub fn elements_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Element> + 'a {
        self.element_children()
            .filter(move |child| child.name == name)
    }

    /// First element child with this name.
    pub fn element(&self, name: &str) -> Option<&Element> {
        self.element_children().find(|child| child.name == name)
    }

    /// Path of element children, returning the final element.
    pub fn path(&self, path: &[&str]) -> Option<&Element> {
        let mut current = self;
        for name in path {
            current = current.element(name)?;
        }
        Some(current)
    }

    /// Text at an element path (empty path = this element's text).
    pub fn path_text(&self, path: &[&str]) -> Option<&str> {
        if path.is_empty() {
            self.text()
        } else {
            self.path(path).and_then(Element::text)
        }
    }

    pub fn child_text(&self, name: &str) -> Option<&str> {
        self.element(name).and_then(Element::text)
    }

    pub fn items(&self) -> impl Iterator<Item = &Element> {
        self.element_children()
            .filter(|child| is_item_name(&child.name))
    }

    pub fn item_count(&self) -> usize {
        self.items().count()
    }

    /// True when this element is or looks like an `<Item>` vector.
    pub fn is_list_like(&self) -> bool {
        if self.list {
            return true;
        }
        let children: Vec<&Element> = self.element_children().collect();
        if children.is_empty() || !children.iter().all(|child| is_item_name(&child.name)) {
            return false;
        }
        children.len() >= 2
            || children
                .iter()
                .any(|child| child.has_element_children() || child.is_empty_leaf())
    }

    /// Compact XML rendering, mostly for tests and diagnostics.
    pub fn to_xml_string(&self) -> String {
        let mut out = String::new();
        self.write_xml(&mut out);
        out
    }

    fn write_xml(&self, out: &mut String) {
        out.push('<');
        out.push_str(&self.name);
        if self.children.is_empty() {
            out.push_str(" />");
            return;
        }
        out.push('>');
        for child in &self.children {
            match child {
                Value::Text(text) => {
                    for ch in text.chars() {
                        match ch {
                            '&' => out.push_str("&amp;"),
                            '<' => out.push_str("&lt;"),
                            '>' => out.push_str("&gt;"),
                            other => out.push(other),
                        }
                    }
                }
                Value::Element(element) => element.write_xml(out),
            }
        }
        out.push_str("</");
        out.push_str(&self.name);
        out.push('>');
    }
}

fn is_numeric_text(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    trimmed.parse::<i64>().is_ok() || trimmed.parse::<f64>().is_ok()
}

fn inherited_index(item: &Element) -> Option<usize> {
    let vector = item.element("VectorElement")?;
    vector
        .child_text("InheritedIndex")
        .and_then(|text| text.trim().parse::<usize>().ok())
}

/// Remove the `VectorElement` authoring wrapper from a list item. Everything
/// else stays. The returned element is named `Item`.
fn strip_item_marker(item: &Element) -> Element {
    let children: Vec<Element> = item
        .element_children()
        .filter(|child| child.name != "VectorElement")
        .cloned()
        .collect();
    if children.is_empty() {
        if let Some(text) = item.text_if_nonempty() {
            let mut stripped = Element::new("Item");
            stripped.children.push(Value::Text(text.to_owned()));
            return stripped;
        }
        return Element::new("Item");
    }
    Element::from_children("Item", children)
}

fn lookup_path(path: &[String]) -> Option<(&str, &[String])> {
    let (property, rest) = path.split_first()?;
    Some((property.as_str(), rest))
}

/// Default content of a container at `path` (property + container names) as
/// the DCV default item / struct content, with its own defaults filled.
fn default_item_for(path: &[String], defaults: &PropertyDefaults) -> Element {
    let mut item = Element::new("Item");
    if let Some((property, rest)) = lookup_path(path) {
        let parts: Vec<&str> = rest.iter().map(String::as_str).collect();
        if let Some(container) = defaults.lookup_container(property, &parts) {
            item.children = container.fields.children.clone();
        }
    }
    fill_defaults(&mut item, path, defaults);
    item
}

/// Default content of a nested struct at `path`; empty element if no DCV
/// entry exists.
fn default_container_element(path: &[String], name: &str, defaults: &PropertyDefaults) -> Element {
    let mut element = Element::new(name);
    if let Some((property, rest)) = lookup_path(path) {
        let parts: Vec<&str> = rest.iter().map(String::as_str).collect();
        if let Some(container) = defaults.lookup_container(property, &parts) {
            element.children = container.fields.children.clone();
            element.list = false;
        }
    }
    fill_defaults(&mut element, path, defaults);
    element
}

/// Fill missing fields of every nested struct from `DefaultContainerValues`
/// and recurse into list items.
fn fill_defaults(element: &mut Element, path: &[String], defaults: &PropertyDefaults) {
    let mut index = 0;
    while index < element.children.len() {
        let Value::Element(child) = &element.children[index] else {
            index += 1;
            continue;
        };
        let child_name = child.name.clone();
        let mut child_path = path.to_vec();
        child_path.push(child_name.clone());
        let is_list = child.is_list_like();
        if is_list {
            // List items were created from default items when the list was
            // merged; recurse so their nested containers get their defaults.
            if let Value::Element(child) = &mut element.children[index] {
                for item in child.children.iter_mut() {
                    if let Value::Element(item) = item {
                        fill_defaults(item, &child_path, defaults);
                    }
                }
            }
        } else {
            // Only non-empty structs receive DCV field defaults. An empty
            // nested tag may be an empty list (`<SkinList />`, `<Ships />`),
            // whose DCV entry is an *item* default and must not be inlined as
            // fields; it must stay an empty list until an item is added.
            if let Some((property, rest)) = lookup_path(&child_path) {
                let parts: Vec<&str> = rest.iter().map(String::as_str).collect();
                if let Some(container) = defaults.lookup_container(property, &parts)
                    && let Value::Element(child) = &mut element.children[index]
                    && child.has_element_children()
                {
                    let existing: Vec<String> = child
                        .element_children()
                        .map(|grandchild| grandchild.name.clone())
                        .collect();
                    for field in container.fields.element_children() {
                        if !existing.contains(&field.name) {
                            child.children.push(Value::Element(field.clone()));
                        }
                    }
                }
            }
            if let Value::Element(child) = &mut element.children[index] {
                fill_defaults(child, &child_path, defaults);
            }
        }
        index += 1;
    }
}

/// A fresh base tree for property `name`: `DefaultValues/<name>` (with its
/// nested defaults filled) or an empty element.
fn default_property_base(name: &str, defaults: &PropertyDefaults) -> Element {
    let mut base = match defaults.default_value(name) {
        Some(value) => value.clone(),
        None => Element::new(name),
    };
    base.name = name.to_owned();
    fill_defaults(&mut base, &[name.to_owned()], defaults);
    base
}

/// Merge an overlay struct into a base struct, field by field.
fn merge_struct(
    base: &Element,
    overlay: &Element,
    path: &[String],
    defaults: &PropertyDefaults,
) -> Element {
    let mut out = base.clone();
    out.name = overlay.name.clone();
    out.list = false;
    let mut used = vec![false; out.children.len()];
    for overlay_child in overlay.element_children() {
        let child_path = {
            let mut p = path.to_vec();
            p.push(overlay_child.name.clone());
            p
        };
        let matched = out
            .children
            .iter()
            .enumerate()
            .find_map(|(index, value)| match value {
                Value::Element(element) if !used[index] && element.name == overlay_child.name => {
                    Some(index)
                }
                _ => None,
            });
        let base_child: Option<Element> = matched.and_then(|index| match &out.children[index] {
            Value::Element(element) => Some(element.clone()),
            Value::Text(_) => None,
        });
        let replacement = merge_child(base_child.as_ref(), overlay_child, &child_path, defaults);
        match matched {
            Some(index) => {
                out.children[index] = Value::Element(replacement);
                used[index] = true;
            }
            None => {
                out.children.push(Value::Element(replacement));
                used.push(true);
            }
        }
    }
    fill_defaults(&mut out, path, defaults);
    out
}

/// Compute the replacement for one child field during a struct merge.
fn merge_child(
    base: Option<&Element>,
    overlay: &Element,
    path: &[String],
    defaults: &PropertyDefaults,
) -> Element {
    let overlay_is_list = overlay.is_list_like();
    let base_is_list = base.is_some_and(Element::is_list_like);
    if overlay_is_list || (base_is_list && overlay.is_empty_leaf()) {
        let base_list = if base_is_list { base } else { None };
        let mut cleared = merge_list(base_list, overlay, path, defaults);
        cleared.name = overlay.name.clone();
        return cleared;
    }
    if overlay.has_element_children() {
        let struct_base = match base {
            Some(base_child) if base_child.has_element_children() && !base_is_list => {
                base_child.clone()
            }
            _ => default_container_element(path, &overlay.name, defaults),
        };
        return merge_struct(&struct_base, overlay, path, defaults);
    }
    if let Some(text) = overlay.text_if_nonempty() {
        // Non-empty text overwrites the inherited value (also when the base
        // was a struct; shipped data does not do that).
        let mut leaf = overlay.clone();
        leaf.set_text(text);
        return leaf;
    }
    // Empty leaf overlay.
    match base {
        Some(_) if base_is_list => {
            // Cleared inherited list (handled above too; keep explicit).
            let mut empty = Element::new(&overlay.name);
            empty.list = true;
            empty
        }
        Some(base_child) if base_child.has_element_children() => {
            // A struct tag with no fields overwrites nothing.
            base_child.clone()
        }
        Some(base_child) => match base_child.text() {
            Some(text) if !text.is_empty() => {
                if is_numeric_text(text) {
                    base_child.clone()
                } else {
                    // Empty text: the reader writes what it got (inferred).
                    let mut empty = Element::new(&overlay.name);
                    empty.set_text("");
                    empty
                }
            }
            // Base is an empty struct/scalar: an empty overlay overwrites
            // nothing, and DCV content is not inlined into empty containers
            // (an empty container may be an empty list).
            _ => base_child.clone(),
        },
        None => Element::new(&overlay.name),
    }
}

/// Merge an overlay list over an inherited list.
fn merge_list(
    base: Option<&Element>,
    overlay: &Element,
    path: &[String],
    defaults: &PropertyDefaults,
) -> Element {
    let mut out = Element::new(overlay.name.clone());
    out.list = true;
    let base_items: Vec<&Element> = base
        .map(|element| element.items().collect())
        .unwrap_or_default();
    for item in overlay.items() {
        let inherited = inherited_index(item);
        let base_item = match inherited {
            Some(index) if index < base_items.len() => base_items[index].clone(),
            // No number or past the end: start from the default item.
            _ => default_item_for(path, defaults),
        };
        let stripped = strip_item_marker(item);
        let merged = merge_property(&base_item, &stripped, path, defaults);
        let mut merged = merged;
        merged.name = "Item".to_owned();
        merged.list = false;
        out.children.push(Value::Element(merged));
    }
    out
}

/// Merge a top-level property (or an item content) over its base.
fn merge_property(
    base: &Element,
    overlay: &Element,
    path: &[String],
    defaults: &PropertyDefaults,
) -> Element {
    let overlay_is_list = overlay.is_list_like();
    let base_is_list = base.is_list_like();
    if overlay_is_list || (base_is_list && overlay.is_empty_leaf()) {
        let mut out = merge_list(
            if base_is_list { Some(base) } else { None },
            overlay,
            path,
            defaults,
        );
        out.name = overlay.name.clone();
        return out;
    }
    if overlay.is_empty_leaf() {
        // Top-level empty property: keep the default/base content.
        return base.clone();
    }
    if overlay.has_element_children() {
        let struct_base = if base_is_list {
            Element::new(&overlay.name)
        } else {
            base.clone()
        };
        let mut out = merge_struct(&struct_base, overlay, path, defaults);
        out.name = overlay.name.clone();
        return out;
    }
    let mut leaf = overlay.clone();
    if let Some(text) = overlay.text() {
        leaf.set_text(text);
    }
    leaf
}

/// Effective `Values` tree for a template's `<Properties>` block.
pub fn effective_template_values(
    properties: Option<&Element>,
    defaults: &PropertyDefaults,
) -> Element {
    let mut out = Element::new("Values");
    let Some(properties) = properties else {
        return out;
    };
    for property in properties.element_children() {
        let name = property.name.clone();
        let base = default_property_base(&name, defaults);
        let merged = merge_property(&base, property, &[name], defaults);
        out.children.push(Value::Element(merged));
    }
    out
}

/// Overlay an asset's `Values` tree over an effective base `Values` tree.
///
/// Properties missing from the overlay keep their base values; properties
/// present in the overlay but absent from the base start from
/// `DefaultValues/<Property>`.
pub fn overlay_values(base: &Element, overlay: &Element, defaults: &PropertyDefaults) -> Element {
    let mut out = base.clone();
    out.name = "Values".to_owned();
    out.list = false;
    for property in overlay.element_children() {
        let name = property.name.clone();
        let path = vec![name.clone()];
        let base_property = match out.element(&name) {
            Some(base_property) => base_property.clone(),
            None => default_property_base(&name, defaults),
        };
        let merged = merge_property(&base_property, property, &path, defaults);
        if let Some(existing) = out.children.iter_mut().find_map(|child| match child {
            Value::Element(element) if element.name == name => Some(element),
            _ => None,
        }) {
            *existing = merged;
        } else {
            out.children.push(Value::Element(merged));
        }
    }
    out
}

/// Effective values of one asset together with the metadata editors need.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EffectiveAsset {
    pub guid: String,
    pub effective_template: String,
    /// Direct base/target of the last applied record (if any).
    pub base_guid: Option<String>,
    pub layer: LayerId,
    /// Root named `Values`, with the effective top-level properties.
    pub values: Element,
}

impl EffectiveAsset {
    pub fn property(&self, name: &str) -> Option<&Element> {
        self.values.element(name)
    }

    /// Text at a path below `Values`, e.g. `["Building", "BuildingCategoryName"]`.
    pub fn value(&self, path: &[&str]) -> Option<&str> {
        self.values.path_text(path)
    }

    /// Element at a path below `Values`.
    pub fn at(&self, path: &[&str]) -> Option<&Element> {
        self.values.path(path)
    }

    /// List items at a path below `Values` (empty path = the root).
    pub fn items(&self, path: &[&str]) -> Vec<&Element> {
        match self.at(path) {
            Some(element) => element.items().collect(),
            None => Vec::new(),
        }
    }

    /// Effective `Text/TextOverride` when it is a non-zero number.
    pub fn text_override(&self) -> Option<u32> {
        self.value(&["Text", "TextOverride"])
            .and_then(|text| text.trim().parse::<u32>().ok())
            .filter(|id| *id != 0)
    }

    /// Text id used by the TextManager: `TextOverride` when non-zero,
    /// otherwise the asset's own GUID.
    pub fn text_id(&self) -> Option<u32> {
        if let Some(override_id) = self.text_override() {
            return Some(override_id);
        }
        self.guid.trim().parse::<u32>().ok()
    }

    /// Effective `Building/BuildingCategoryName` when it is non-zero.
    pub fn building_category_name(&self) -> Option<u32> {
        self.value(&["Building", "BuildingCategoryName"])
            .and_then(|text| text.trim().parse::<u32>().ok())
            .filter(|id| *id != 0)
    }

    /// Whether the effective values still contain a property.
    pub fn has_property(&self, name: &str) -> bool {
        self.property(name).is_some()
    }

    /// Effective tree as a map for quick inspection.
    pub fn properties(&self) -> BTreeMap<&str, &Element> {
        self.values
            .element_children()
            .map(|property| (property.name.as_str(), property))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::properties::PropertyDefaults;

    fn elem(name: &str, children: Vec<Element>) -> Element {
        Element::from_children(name, children)
    }

    fn leaf(name: &str, text: &str) -> Element {
        let mut element = Element::new(name);
        element.children.push(Value::Text(text.to_owned()));
        element
    }

    fn defaults_xml() -> PropertyDefaults {
        let xml = r#"<Properties><Groups><Group>
            <DefaultValues>
              <Box><Colour>Red</Colour><Size>2</Size><Tag>Old</Tag></Box>
              <Widget><Count>0</Count></Widget>
              <Thing><Items><Item><Name>a</Name><Amount>1</Amount></Item></Items></Thing>
            </DefaultValues>
            <DefaultContainerValues>
              <Box><Nested><Value>5</Value></Nested></Box>
              <Thing><Items><Name>default</Name><Amount>7</Amount></Items></Thing>
            </DefaultContainerValues>
        </Group></Groups></Properties>"#;
        PropertyDefaults::parse(xml.as_bytes()).unwrap()
    }

    #[test]
    fn struct_fields_inherit_and_lists_replace() {
        let defaults = defaults_xml();
        // Base Box: Colour Red, Size 2, Tag Old, Nested/Value 5 from DCV.
        let base = elem(
            "Box",
            vec![
                leaf("Colour", "Red"),
                leaf("Size", "2"),
                leaf("Tag", "Old"),
                elem(
                    "List",
                    vec![
                        elem("Item", vec![leaf("X", "1")]),
                        elem("Item", vec![leaf("X", "2")]),
                    ],
                ),
            ],
        );
        let mut base = base;
        base.list = false;
        let overlay = elem(
            "Box",
            vec![
                leaf("Colour", "Blue"),
                leaf("Size", ""), // empty number keeps 2
                leaf("Tag", ""),  // empty text becomes empty
                // list present, one item with InheritedIndex 1 -> X=2, then X=9
                elem(
                    "List",
                    vec![elem(
                        "Item",
                        vec![
                            elem("VectorElement", vec![leaf("InheritedIndex", "1")]),
                            leaf("X", "9"),
                        ],
                    )],
                ),
            ],
        );
        let merged = merge_property(&base, &overlay, &["Box".to_owned()], &defaults);
        assert_eq!(merged.child_text("Colour"), Some("Blue"));
        assert_eq!(merged.child_text("Size"), Some("2"));
        assert_eq!(merged.child_text("Tag"), Some(""));
        let list = merged.element("List").unwrap();
        let items: Vec<&Element> = list.items().collect();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].child_text("X"), Some("9"));
        assert!(items[0].element("VectorElement").is_none());
    }

    #[test]
    fn empty_list_clears_inherited_and_inherited_index_may_change() {
        let defaults = defaults_xml();
        let base = elem(
            "Thing",
            vec![elem(
                "Items",
                vec![
                    elem("Item", vec![leaf("Name", "a"), leaf("Amount", "1")]),
                    elem("Item", vec![leaf("Name", "b"), leaf("Amount", "2")]),
                ],
            )],
        );
        let overlay = elem(
            "Thing",
            vec![elem(
                "Items",
                vec![
                    elem(
                        "Item",
                        vec![
                            elem("VectorElement", vec![leaf("InheritedIndex", "0")]),
                            leaf("Amount", "10"),
                        ],
                    ),
                    elem(
                        "Item",
                        vec![
                            elem("VectorElement", vec![leaf("InheritedIndex", "1")]),
                            leaf("Name", "bee"),
                        ],
                    ),
                    elem("Item", vec![leaf("Name", "new")]), // default item: Amount 7
                ],
            )],
        );
        let merged = merge_property(&base, &overlay, &["Thing".to_owned()], &defaults);
        let items = merged.element("Items").unwrap();
        let list: Vec<&Element> = items.items().collect();
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].child_text("Name"), Some("a"));
        assert_eq!(list[0].child_text("Amount"), Some("10"));
        assert_eq!(list[1].child_text("Name"), Some("bee"));
        assert_eq!(list[1].child_text("Amount"), Some("2"));
        assert_eq!(list[2].child_text("Name"), Some("new"));
        assert_eq!(list[2].child_text("Amount"), Some("7"));

        let cleared = merge_property(
            &merged,
            &elem("Thing", vec![elem("Items", vec![])]),
            &["Thing".to_owned()],
            &defaults,
        );
        assert_eq!(cleared.element("Items").unwrap().item_count(), 0);
    }

    #[test]
    fn defaults_fill_missing_and_dcv_nested_structs() {
        let defaults = defaults_xml();
        let overlay = elem(
            "Box",
            vec![leaf("Size", "9"), elem("Nested", vec![leaf("Extra", "x")])],
        );
        let mut values = Element::new("Values");
        values.children.push(Value::Element(overlay));
        let merged = overlay_values(&Element::new("Values"), &values, &defaults);
        let boxed = merged.element("Box").unwrap();
        assert_eq!(boxed.child_text("Colour"), Some("Red"));
        assert_eq!(boxed.child_text("Size"), Some("9"));
        // A non-empty struct receives the missing DefaultContainerValues field.
        assert_eq!(
            boxed.path(&["Nested"]).and_then(|e| e.child_text("Extra")),
            Some("x")
        );
        assert_eq!(
            boxed.path(&["Nested"]).and_then(|e| e.child_text("Value")),
            Some("5")
        );
        // An empty tag must not inline a list's item default as fields.
        let empty = overlay_values(
            &Element::new("Values"),
            &{
                let mut v = Element::new("Values");
                v.children
                    .push(Value::Element(elem("Box", vec![elem("Nested", vec![])])));
                v
            },
            &defaults,
        );
        let nested = empty.element("Box").unwrap().element("Nested").unwrap();
        assert!(nested.is_empty_leaf(), "{}", nested.to_xml_string());
    }

    #[test]
    fn list_detection_matches_engine_shapes() {
        let one_scalar = elem("Item", vec![leaf("Item", "112548")]);
        assert!(!one_scalar.is_list_like());
        let two_scalar = elem("Pool", vec![leaf("Item", "1"), leaf("Item", "2")]);
        assert!(two_scalar.is_list_like());
        let one_struct = elem("Costs", vec![elem("Item", vec![leaf("Ingredient", "1")])]);
        assert!(one_struct.is_list_like());
        let struct_with_item_field = elem(
            "Thing",
            vec![leaf("Other", "x"), elem("Item", vec![leaf("A", "1")])],
        );
        assert!(!struct_with_item_field.is_list_like());
    }
}
