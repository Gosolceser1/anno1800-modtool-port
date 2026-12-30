//! Read-only views and surgical edit operations over an `<Asset>` node.

use std::collections::HashSet;

use modtool_core::asset_xml::{Document, NodeId, NodeKind};
use serde::{Deserialize, Serialize};

use crate::catalog::{AssetCatalog, AssetFamily, family_for_template};

use super::TypedError;
use super::fields::{AssetProjection, FieldValue};
use super::model::project_asset;
use super::path::{AssetPath, path_of, resolve_node};
use super::util::{is_scalar, parse_bool, parse_f64, parse_i64, scalar_text};
use super::validate::{ValidationReport, validate_asset};

/// Result of a typed write operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditOutcome {
    /// Path that was addressed.
    pub path: AssetPath,
    /// Exact previous text for an existing element; `None` when created.
    pub previous: Option<String>,
    /// Text that is now stored at `path`.
    pub value: String,
    /// True when the target element (and possibly missing intermediates) was
    /// created. `false` when an existing element was updated or left alone.
    pub created: bool,
    /// False when the existing value already equalled `value`, in which case
    /// the DOM was left untouched (byte-preserving no-op).
    pub changed: bool,
}

/// One direct `item_name` child of a list container, with all of its scalar
/// leaf descendants flattened into relative `name`/`value` pairs (e.g.
/// `Amount`, `VectorElement/InheritedIndex`). Duplicate leaf names receive a
/// `[n]` suffix in order of appearance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListEntry {
    /// 0-based index among same-named siblings.
    pub index: usize,
    pub fields: Vec<FieldValue>,
}

impl ListEntry {
    /// First scalar field with the given relative name or path.
    pub fn get(&self, field: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|value| value.name == field)
            .map(|value| value.value.as_str())
    }
}

/// Read-only typed view of one `<Asset>` node.
///
/// Construction borrows the document and optional catalog; no state is copied
/// until [`AssetView::project`] is called.
#[derive(Debug, Clone, Copy)]
pub struct AssetView<'a> {
    document: &'a Document,
    asset: NodeId,
    catalog: Option<&'a AssetCatalog>,
}

impl<'a> AssetView<'a> {
    /// Wrap an `<Asset>` element. Returns [`TypedError::NotAnAsset`] when the
    /// node is not an element named `Asset`.
    pub fn new(
        document: &'a Document,
        asset: NodeId,
        catalog: Option<&'a AssetCatalog>,
    ) -> Result<Self, TypedError> {
        require_asset_node(document, asset)?;
        Ok(Self {
            document,
            asset,
            catalog,
        })
    }

    /// Locate the first `<Asset>` definition with an exact GUID.
    pub fn for_guid(
        document: &'a Document,
        catalog: Option<&'a AssetCatalog>,
        guid: &str,
    ) -> Result<Self, TypedError> {
        let asset = crate::catalog::find_asset_node_by_guid(document, guid).ok_or_else(|| {
            TypedError::AssetNotFound {
                guid: guid.to_owned(),
            }
        })?;
        Self::new(document, asset, catalog)
    }

    pub fn node(&self) -> NodeId {
        self.asset
    }

    pub fn document(&self) -> &'a Document {
        self.document
    }

    pub fn catalog(&self) -> Option<&'a AssetCatalog> {
        self.catalog
    }

    /// Template declared directly on this asset (trimmed); empty when the
    /// asset inherits its template.
    pub fn declared_template(&self) -> String {
        self.document
            .child_text(self.asset, "Template")
            .map(|text| text.trim().to_owned())
            .unwrap_or_default()
    }

    /// Trimmed `BaseAssetGUID` when present and non-empty.
    pub fn base_asset_guid(&self) -> Option<String> {
        self.document
            .child_text(self.asset, "BaseAssetGUID")
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty())
    }

    /// Effective template after resolving inheritance. The catalog is consulted
    /// first when supplied; a DOM-local `BaseAssetGUID` walk is the fallback so
    /// catalog-less/synthetic documents still classify inherited assets.
    pub fn effective_template(&self) -> String {
        let declared = self.declared_template();
        let base = self.base_asset_guid();
        self.resolve_effective(&declared, base.as_deref())
    }

    /// Coarse editor family of the effective template.
    pub fn family(&self) -> AssetFamily {
        family_for_template(&self.effective_template())
    }

    /// True when the template was resolved through `BaseAssetGUID`.
    pub fn inherited(&self) -> bool {
        let declared = self.declared_template();
        declared.is_empty() && !self.effective_template().is_empty()
    }

    /// Build the typed projection (mapped fields + generic section tree).
    pub fn project(&self) -> AssetProjection {
        let declared = self.declared_template();
        let base = self.base_asset_guid();
        let effective = self.resolve_effective(&declared, base.as_deref());
        let family = family_for_template(&effective);
        project_asset(
            self.document,
            self.asset,
            &declared,
            base.as_deref(),
            &effective,
            family,
        )
    }

    /// Run structured validation for this asset.
    pub fn validate(&self) -> ValidationReport {
        let declared = self.declared_template();
        let base = self.base_asset_guid();
        let effective = self.resolve_effective(&declared, base.as_deref());
        let family = family_for_template(&effective);
        validate_asset(
            self.document,
            self.asset,
            &declared,
            base.as_deref(),
            &effective,
            family,
            self.catalog,
        )
    }

    fn resolve_effective(&self, declared: &str, base: Option<&str>) -> String {
        if !declared.is_empty() {
            return declared.to_owned();
        }
        if let Some(catalog) = self.catalog {
            let guid = self.standard_guid();
            if !guid.is_empty()
                && let Some(record) = catalog.find_guids(&guid).next()
                && !record.effective_template.is_empty()
            {
                return record.effective_template.clone();
            }
        }
        self.resolve_template_locally(base)
    }

    fn resolve_template_locally(&self, base: Option<&str>) -> String {
        let mut current = base.map(str::to_owned);
        let mut visited: HashSet<String> = HashSet::new();
        while let Some(guid) = current {
            if !visited.insert(guid.clone()) {
                break;
            }
            let Some(node) = crate::catalog::find_asset_node_by_guid(self.document, &guid) else {
                break;
            };
            let declared = self
                .document
                .child_text(node, "Template")
                .map(|text| text.trim().to_owned())
                .unwrap_or_default();
            if !declared.is_empty() {
                return declared;
            }
            current = self
                .document
                .child_text(node, "BaseAssetGUID")
                .map(|text| text.trim().to_owned())
                .filter(|text| !text.is_empty());
        }
        String::new()
    }

    fn standard_guid(&self) -> String {
        super::util::text_at(self.document, self.asset, &["Values", "Standard", "GUID"])
            .unwrap_or_default()
    }

    /// Resolved node for `path`, or `None` when absent.
    pub fn node_at(&self, path: &AssetPath) -> Option<NodeId> {
        resolve_node(self.document, self.asset, path)
    }

    /// Whether `path` resolves to an element.
    pub fn contains(&self, path: &AssetPath) -> bool {
        self.node_at(path).is_some()
    }

    /// Trimmed text content at `path`, or `None` when the element is absent.
    /// Present-but-empty elements yield `Some("")`. For containers this is the
    /// concatenated descendant text; use [`AssetView::read_list`] or
    /// [`AssetView::project`] for structured access.
    pub fn read_text(&self, path: &AssetPath) -> Option<String> {
        let node = resolve_node(self.document, self.asset, path)?;
        self.document
            .text_content(node)
            .map(|text| text.trim().to_owned())
    }

    /// Read an integer scalar. Returns `Ok(None)` when the element is absent,
    /// and a structured error when it is not scalar or not an integer.
    pub fn read_i64(&self, path: &AssetPath) -> Result<Option<i64>, TypedError> {
        let Some(text) = self.scalar_for_read(path)? else {
            return Ok(None);
        };
        match parse_i64(&text) {
            Some(value) => Ok(Some(value)),
            None => Err(TypedError::InvalidValue {
                path: path.to_string(),
                value: text,
                expected: "integer",
            }),
        }
    }

    /// Read a finite floating-point scalar; same error behaviour as
    /// [`AssetView::read_i64`].
    pub fn read_f64(&self, path: &AssetPath) -> Result<Option<f64>, TypedError> {
        let Some(text) = self.scalar_for_read(path)? else {
            return Ok(None);
        };
        match parse_f64(&text) {
            Some(value) => Ok(Some(value)),
            None => Err(TypedError::InvalidValue {
                path: path.to_string(),
                value: text,
                expected: "number",
            }),
        }
    }

    /// Read a boolean scalar (`1`/`0`, also accepting `true`/`false`).
    pub fn read_bool(&self, path: &AssetPath) -> Result<Option<bool>, TypedError> {
        let Some(text) = self.scalar_for_read(path)? else {
            return Ok(None);
        };
        match parse_bool(&text) {
            Some(value) => Ok(Some(value)),
            None => Err(TypedError::InvalidValue {
                path: path.to_string(),
                value: text,
                expected: "boolean (0/1 or true/false)",
            }),
        }
    }

    /// Read every direct child named `item_name` of the element at `path` as a
    /// flattened scalar snapshot. Missing containers yield an empty list.
    pub fn read_list(&self, path: &AssetPath, item_name: &str) -> Vec<ListEntry> {
        let Some(container) = resolve_node(self.document, self.asset, path) else {
            return Vec::new();
        };
        let mut entries = Vec::new();
        for (index, item) in self
            .document
            .children_named(container, item_name)
            .enumerate()
        {
            let mut fields = Vec::new();
            flatten_fields(self.document, item, "", &mut fields);
            entries.push(ListEntry { index, fields });
        }
        entries
    }

    fn scalar_for_read(&self, path: &AssetPath) -> Result<Option<String>, TypedError> {
        let Some(node) = resolve_node(self.document, self.asset, path) else {
            return Ok(None);
        };
        match scalar_text(self.document, node) {
            Some(text) => Ok(Some(text.trim().to_owned())),
            None => {
                let node_path = path_of(self.document, self.asset, node)
                    .map(|resolved| resolved.to_string())
                    .unwrap_or_else(|| path.to_string());
                Err(TypedError::NotScalar {
                    path: node_path,
                    reason: "element has nested elements or markup and no scalar value".to_owned(),
                })
            }
        }
    }
}

/// Mutable typed editor over one `<Asset>` node.
///
/// All edits go through the tolerant DOM: only the addressed element (and, for
/// new nodes, the parent that receives it) is changed. Untouched elements,
/// attributes, comments, whitespace, the XML declaration and BOM keep their
/// original bytes.
#[derive(Debug)]
pub struct AssetEditor<'a> {
    document: &'a mut Document,
    asset: NodeId,
    catalog: Option<&'a AssetCatalog>,
}

impl<'a> AssetEditor<'a> {
    /// Wrap an `<Asset>` element for editing.
    pub fn new(
        document: &'a mut Document,
        asset: NodeId,
        catalog: Option<&'a AssetCatalog>,
    ) -> Result<Self, TypedError> {
        require_asset_node(document, asset)?;
        Ok(Self {
            document,
            asset,
            catalog,
        })
    }

    /// Locate the first `<Asset>` definition with an exact GUID and open it for
    /// editing.
    pub fn for_guid(
        document: &'a mut Document,
        catalog: Option<&'a AssetCatalog>,
        guid: &str,
    ) -> Result<Self, TypedError> {
        let asset = crate::catalog::find_asset_node_by_guid(document, guid).ok_or_else(|| {
            TypedError::AssetNotFound {
                guid: guid.to_owned(),
            }
        })?;
        Self::new(document, asset, catalog)
    }

    pub fn node(&self) -> NodeId {
        self.asset
    }

    /// Borrow this editor as a read-only view.
    pub fn view(&self) -> AssetView<'_> {
        AssetView {
            document: self.document,
            asset: self.asset,
            catalog: self.catalog,
        }
    }

    pub fn declared_template(&self) -> String {
        self.view().declared_template()
    }

    pub fn base_asset_guid(&self) -> Option<String> {
        self.view().base_asset_guid()
    }

    pub fn effective_template(&self) -> String {
        self.view().effective_template()
    }

    pub fn family(&self) -> AssetFamily {
        self.view().family()
    }

    pub fn inherited(&self) -> bool {
        self.view().inherited()
    }

    /// Build the current typed projection (useful after edits).
    pub fn project(&self) -> AssetProjection {
        self.view().project()
    }

    /// Validate the current state of the asset.
    pub fn validate(&self) -> ValidationReport {
        self.view().validate()
    }

    pub fn node_at(&self, path: &AssetPath) -> Option<NodeId> {
        self.view().node_at(path)
    }

    pub fn contains(&self, path: &AssetPath) -> bool {
        self.view().contains(path)
    }

    pub fn read_text(&self, path: &AssetPath) -> Option<String> {
        self.view().read_text(path)
    }

    pub fn read_i64(&self, path: &AssetPath) -> Result<Option<i64>, TypedError> {
        self.view().read_i64(path)
    }

    pub fn read_f64(&self, path: &AssetPath) -> Result<Option<f64>, TypedError> {
        self.view().read_f64(path)
    }

    pub fn read_bool(&self, path: &AssetPath) -> Result<Option<bool>, TypedError> {
        self.view().read_bool(path)
    }

    pub fn read_list(&self, path: &AssetPath, item_name: &str) -> Vec<ListEntry> {
        self.view().read_list(path, item_name)
    }

    /// Set an existing scalar leaf, or create the leaf when its parent already
    /// exists. Missing intermediate elements are not created (use
    /// [`AssetEditor::set_text_creating`]); setting an element that already has
    /// child elements or markup is rejected with [`TypedError::NotScalar`].
    ///
    /// When the existing text already equals `value` the DOM is left untouched
    /// and [`EditOutcome::changed`] is `false`.
    pub fn set_text(&mut self, path: &AssetPath, value: &str) -> Result<EditOutcome, TypedError> {
        self.write_text(self.asset, path, value, CreateMode::LeafOnly)
    }

    /// Like [`AssetEditor::set_text`], but also creates missing intermediate
    /// elements. Auto-creation is limited to the `Values` subtree: the first
    /// path step must be `Values` (which itself may be missing), so this can
    /// never invent `<Template>`, `<BaseAssetGUID>` or other asset-level
    /// children.
    pub fn set_text_creating(
        &mut self,
        path: &AssetPath,
        value: &str,
    ) -> Result<EditOutcome, TypedError> {
        self.write_text(self.asset, path, value, CreateMode::Auto)
    }

    /// Format `value` as a decimal integer and call [`AssetEditor::set_text`].
    pub fn set_i64(&mut self, path: &AssetPath, value: i64) -> Result<EditOutcome, TypedError> {
        self.set_text(path, &value.to_string())
    }

    /// Format `value` as a finite number and call [`AssetEditor::set_text`].
    pub fn set_f64(&mut self, path: &AssetPath, value: f64) -> Result<EditOutcome, TypedError> {
        if !value.is_finite() {
            return Err(TypedError::InvalidValue {
                path: path.to_string(),
                value: value.to_string(),
                expected: "finite number",
            });
        }
        self.set_text(path, &value.to_string())
    }

    /// Write `1` or `0` and call [`AssetEditor::set_text`].
    pub fn set_bool(&mut self, path: &AssetPath, value: bool) -> Result<EditOutcome, TypedError> {
        self.set_text(path, if value { "1" } else { "0" })
    }

    /// Ensure every element along `path` exists, creating missing ones below
    /// `Values`, and return the node id of the addressed element.
    pub fn ensure_element(&mut self, path: &AssetPath) -> Result<NodeId, TypedError> {
        let (node, _) = self.resolve_or_create(self.asset, path, CreateMode::Auto)?;
        Ok(node)
    }

    /// Append a new empty element `name` to the element at `parent_path`
    /// (creating the parent path below `Values` if needed) and return the new
    /// element's canonical path. Pass [`AssetPath::root`] to append a direct
    /// child of `<Asset>`.
    pub fn append_child_element(
        &mut self,
        parent_path: &AssetPath,
        name: &str,
    ) -> Result<AssetPath, TypedError> {
        // Validate the name before creating any parent so failures do not
        // partially modify the document.
        let child = self.document.new_element(name)?;
        let (parent, _) = self.resolve_or_create(self.asset, parent_path, CreateMode::Auto)?;
        if !accepts_new_children(self.document, parent) {
            return Err(TypedError::CannotCreate {
                path: parent_path.to_string(),
                reason: format!("target {parent_path} is not a container (it holds scalar text)"),
            });
        }
        self.document.append_child(parent, child)?;
        path_of(self.document, self.asset, child).ok_or_else(|| TypedError::CannotCreate {
            path: parent_path.to_string(),
            reason: "could not determine the path of the new element".to_owned(),
        })
    }

    /// Append a new `item_name` element to the list container at `list_path`,
    /// then set the given fields (relative paths, e.g. `("Amount", "20")` or
    /// `("VectorElement/InheritedIndex", "0")`) on it. Missing container
    /// elements are created below `Values`. Returns the new item's canonical
    /// path, including its list index.
    pub fn append_list_item(
        &mut self,
        list_path: &AssetPath,
        item_name: &str,
        fields: &[(&str, &str)],
    ) -> Result<AssetPath, TypedError> {
        // Parse and validate all field paths up front (before mutating) so a
        // malformed field cannot leave a half-populated item behind.
        let mut parsed_fields = Vec::with_capacity(fields.len());
        for (field_path, value) in fields {
            let parsed = AssetPath::parse(field_path)?;
            if parsed.is_empty() {
                return Err(TypedError::CannotCreate {
                    path: list_path.to_string(),
                    reason: format!("field path {field_path:?} is empty"),
                });
            }
            if parsed.segments().iter().any(|segment| segment.index != 0) {
                return Err(TypedError::CannotCreate {
                    path: list_path.to_string(),
                    reason: format!(
                        "field path {field_path:?} uses a list index; fields of a new list item must address first entries only"
                    ),
                });
            }
            parsed_fields.push((parsed, (*value).to_owned()));
        }
        // Validate the item name before creating the container as well.
        let item = self.document.new_element(item_name)?;
        let (parent, _) = self.resolve_or_create(self.asset, list_path, CreateMode::Auto)?;
        if !accepts_new_children(self.document, parent) {
            return Err(TypedError::CannotCreate {
                path: list_path.to_string(),
                reason: format!("target {list_path} is not a container (it holds scalar text)"),
            });
        }
        self.document.append_child(parent, item)?;
        let item_path =
            path_of(self.document, self.asset, item).ok_or_else(|| TypedError::CannotCreate {
                path: list_path.to_string(),
                reason: "could not determine the path of the new list item".to_owned(),
            })?;
        for (field_path, value) in parsed_fields {
            self.write_text(item, &field_path, &value, CreateMode::Auto)?;
        }
        Ok(item_path)
    }

    /// Remove the element addressed by `path` (and its subtree). Returns
    /// `false` when the path does not exist and an error for the root asset
    /// (`/`) or for an indexed element that does not exist. Surrounding
    /// whitespace/comment nodes are left untouched.
    pub fn remove(&mut self, path: &AssetPath) -> Result<bool, TypedError> {
        if path.is_empty() {
            return Err(TypedError::CannotRemove {
                path: path.to_string(),
                reason: "cannot remove the asset element itself".to_owned(),
            });
        }
        let Some(node) = resolve_node(self.document, self.asset, path) else {
            return Ok(false);
        };
        if node == self.asset {
            return Err(TypedError::CannotRemove {
                path: path.to_string(),
                reason: "cannot remove the asset element itself".to_owned(),
            });
        }
        self.document.remove(node)?;
        Ok(true)
    }

    fn write_text(
        &mut self,
        base: NodeId,
        path: &AssetPath,
        value: &str,
        mode: CreateMode,
    ) -> Result<EditOutcome, TypedError> {
        if path.is_empty() {
            return Err(TypedError::NotScalar {
                path: path.to_string(),
                reason: "cannot set text on the asset element itself".to_owned(),
            });
        }
        let first = &path.segments()[0];
        if path.len() == 1 && first.name == "Values" && first.index == 0 {
            return Err(TypedError::NotScalar {
                path: path.to_string(),
                reason: "the Values container cannot hold scalar text".to_owned(),
            });
        }
        let (node, created) = self.resolve_or_create(base, path, mode)?;
        if created {
            self.document.set_text_content(node, value)?;
            return Ok(EditOutcome {
                path: path.clone(),
                previous: None,
                value: value.to_owned(),
                created: true,
                changed: true,
            });
        }
        if !is_scalar(self.document, node) {
            let node_path = path_of(self.document, self.asset, node)
                .map(|resolved| resolved.to_string())
                .unwrap_or_else(|| path.to_string());
            return Err(TypedError::NotScalar {
                path: node_path,
                reason: "element has child elements or markup; refusing to replace them with scalar text"
                    .to_owned(),
            });
        }
        let previous = self
            .document
            .text_content(node)
            .map(|text| text.into_owned())
            .unwrap_or_default();
        if previous == value {
            return Ok(EditOutcome {
                path: path.clone(),
                previous: Some(previous),
                value: value.to_owned(),
                created: false,
                changed: false,
            });
        }
        self.document.set_text_content(node, value)?;
        Ok(EditOutcome {
            path: path.clone(),
            previous: Some(previous),
            value: value.to_owned(),
            created: false,
            changed: true,
        })
    }

    fn resolve_or_create(
        &mut self,
        base: NodeId,
        path: &AssetPath,
        mode: CreateMode,
    ) -> Result<(NodeId, bool), TypedError> {
        if path.is_empty() {
            return Ok((base, false));
        }
        let restrict_root = base == self.asset;
        let last_position = path.len() - 1;
        let mut current = base;
        let mut created = false;
        for (position, segment) in path.segments().iter().enumerate() {
            let existing = self
                .document
                .children_named(current, &segment.name)
                .nth(segment.index);
            if let Some(node) = existing {
                current = node;
                continue;
            }
            let is_last = position == last_position;
            let allowed = match mode {
                CreateMode::LeafOnly => is_last && segment.index == 0,
                CreateMode::Auto => {
                    segment.index == 0
                        && (!restrict_root || position > 0 || segment.name == "Values")
                }
            };
            if !allowed {
                let parent_path = path_of(self.document, self.asset, current)
                    .map(|resolved| resolved.to_string())
                    .unwrap_or_else(|| "/".to_owned());
                let reason = if segment.index != 0 {
                    format!(
                        "list index {} for <{}> does not exist under {parent_path}",
                        segment.index, segment.name
                    )
                } else if mode == CreateMode::LeafOnly && !is_last {
                    format!(
                        "intermediate element <{}> is missing under {parent_path}; use set_text_creating or ensure_element",
                        segment.name
                    )
                } else if mode == CreateMode::LeafOnly {
                    format!("parent element is missing under {parent_path}")
                } else {
                    format!(
                        "auto-creation is limited to the Values subtree; <{}> is missing under {parent_path}",
                        segment.name
                    )
                };
                return Err(TypedError::PathNotFound {
                    path: path.to_string(),
                    reason,
                });
            }
            if !accepts_new_children(self.document, current) {
                let parent_path = path_of(self.document, self.asset, current)
                    .map(|resolved| resolved.to_string())
                    .unwrap_or_else(|| "/".to_owned());
                return Err(TypedError::CannotCreate {
                    path: path.to_string(),
                    reason: format!(
                        "cannot add <{}> under {parent_path}: the parent holds scalar text and is not a container",
                        segment.name
                    ),
                });
            }
            let child = self.document.new_element(&segment.name)?;
            self.document.append_child(current, child)?;
            current = child;
            created = true;
        }
        Ok((current, created))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CreateMode {
    /// Only the final segment may be created, and only below an existing parent.
    LeafOnly,
    /// Missing intermediate elements may be created below `Values` (or below a
    /// non-asset base such as a freshly appended list item).
    Auto,
}

fn require_asset_node(document: &Document, node: NodeId) -> Result<(), TypedError> {
    if document.node_kind(node) != Some(NodeKind::Element) || document.name(node) != Some("Asset") {
        return Err(TypedError::NotAnAsset { node });
    }
    Ok(())
}

/// Whether a new child element may safely be appended to `node`: element
/// children make it a container, and an empty/self-closing or whitespace-only
/// element is treated as an empty container. An element holding scalar text
/// (e.g. `<BasePrice>5</BasePrice>`) is a value, not a container, so edits
/// refuse to turn it into mixed content.
fn accepts_new_children(document: &Document, node: NodeId) -> bool {
    if document.child_elements(node).next().is_some() {
        return true;
    }
    document
        .children(node)
        .all(|child| match document.node_kind(child) {
            Some(NodeKind::Text) | Some(NodeKind::CData) => document
                .text_content(child)
                .is_some_and(|text| text.trim().is_empty()),
            Some(NodeKind::Comment) | Some(NodeKind::ProcessingInstruction) => true,
            _ => false,
        })
}

fn flatten_fields(document: &Document, element: NodeId, prefix: &str, out: &mut Vec<FieldValue>) {
    for child in document.child_elements(element) {
        let Some(name) = document.name(child) else {
            continue;
        };
        let path = if prefix.is_empty() {
            name.to_owned()
        } else {
            format!("{prefix}/{name}")
        };
        if document.child_elements(child).next().is_some() {
            flatten_fields(document, child, &path, out);
            continue;
        }
        let mut unique = path.clone();
        let mut suffix = 1usize;
        while out.iter().any(|field| field.name == unique) {
            unique = format!("{path}[{suffix}]");
            suffix += 1;
        }
        out.push(FieldValue {
            name: unique,
            value: document
                .text_content(child)
                .map(|text| text.trim().to_owned())
                .unwrap_or_default(),
        });
    }
}
