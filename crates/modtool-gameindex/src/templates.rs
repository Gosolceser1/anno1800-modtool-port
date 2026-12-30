//! Loader for `data/config/export/main/asset/templates.xml`.
//!
//! In the installed 5.5 build the document contains 988 template definitions
//! (all names distinct), 986 of them with a `<Properties>` block. The
//! `Condition` (group `AutoCreateTemplates`) and `Closed` (group `Balancing`)
//! definitions have no properties. 66 templates carry
//! `Properties/Building/BuildingCategoryName` (the editor category such as
//! `100004` Residence, `100000` Production, `100005` Culture).
//!
//! Only direct `<Template>` children of the group tree are definitions;
//! nested `<Template>` elements inside `<Properties>` are property values
//! (for example an auto-created notification's template name) and are not
//! templates. This fixes the ambiguity of the old C# `//Template[Name=...]`
//! lookup, which could match a nested property reference.

use std::collections::BTreeMap;

use modtool_core::asset_xml::{Document, NodeId, XmlError};
use serde::Serialize;

use crate::properties::PropertyDefaults;
use crate::values::{Element, effective_template_values};

/// One `<Template>` definition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TemplateDef {
    pub name: String,
    /// Group path in `templates.xml`, e.g. `["AutoCreateTemplates", "Actions"]`
    /// or `["Objects", "Buildings"]`. This is the editor-facing category
    /// hierarchy of the template.
    pub group_path: Vec<String>,
    pub description: Option<String>,
    pub is_expert_template: bool,
    /// `Properties/Building/BuildingCategoryName` (text id in texts_*.xml,
    /// e.g. `100004` = "Residence").
    pub building_category_name: Option<String>,
    /// The template's `<Properties>` block (root named `Properties`), when it
    /// has one. Holds the raw per-property defaults of the template.
    #[serde(skip)]
    pub properties: Option<Element>,
}

/// All template definitions of `templates.xml`.
#[derive(Debug, Clone, Default, Serialize)]
pub struct TemplateCatalog {
    #[serde(skip)]
    templates: BTreeMap<String, TemplateDef>,
    /// Templates with a `<Properties>` block.
    pub with_properties: usize,
    /// Templates with `Properties/Building/BuildingCategoryName`.
    pub with_building_category_name: usize,
    /// Named templates without a `<Properties>` block (`Condition`, `Closed`).
    pub without_properties: Vec<String>,
    /// Definitions without a usable `<Name>` (skipped).
    pub unnamed_definitions: usize,
    /// Names defined more than once (first definition kept).
    pub duplicate_names: Vec<String>,
}

impl TemplateCatalog {
    pub fn parse(xml: &[u8]) -> Result<Self, XmlError> {
        let document = Document::parse_bytes(xml)?;
        Ok(Self::from_document(&document))
    }

    pub fn from_document(document: &Document) -> Self {
        let mut catalog = Self::default();
        let Some(root) = document.root_element() else {
            return catalog;
        };
        for child in document.child_elements(root) {
            match document.name(child) {
                Some("Group") => catalog.walk_group(document, child, &[]),
                Some("Template") => catalog.add_template(document, child, &[]),
                _ => {}
            }
        }
        catalog.with_properties = catalog
            .templates
            .values()
            .filter(|def| def.properties.is_some())
            .count();
        catalog.with_building_category_name = catalog
            .templates
            .values()
            .filter(|def| def.building_category_name.is_some())
            .count();
        catalog
    }

    fn walk_group(&mut self, document: &Document, group: NodeId, path: &[String]) {
        let name = document
            .child_text(group, "Name")
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty());
        let mut current_path = path.to_vec();
        if let Some(name) = name {
            current_path.push(name);
        }
        for child in document.child_elements(group) {
            match document.name(child) {
                // The shipped 1800 file nests `<Group>` directly inside
                // `<Group>`; a `<Groups>` wrapper is accepted as well.
                Some("Group") => self.walk_group(document, child, &current_path),
                Some("Groups") => {
                    for nested in document.child_elements(child) {
                        if document.name(nested) == Some("Group") {
                            self.walk_group(document, nested, &current_path);
                        }
                    }
                }
                Some("Template") => self.add_template(document, child, &current_path),
                _ => {}
            }
        }
    }

    fn add_template(&mut self, document: &Document, node: NodeId, group_path: &[String]) {
        let Some(name) = document
            .child_text(node, "Name")
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty())
        else {
            self.unnamed_definitions += 1;
            return;
        };
        if self.templates.contains_key(&name) {
            self.duplicate_names.push(name);
            return;
        }
        let properties = document
            .child(node, "Properties")
            .map(|node| Element::from_doc(document, node));
        let building_category_name = properties
            .as_ref()
            .and_then(|properties| properties.path_text(&["Building", "BuildingCategoryName"]))
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty());
        let description = document
            .child_text(node, "Description")
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty());
        let is_expert_template = document
            .child_text(node, "IsExpertTemplate")
            .map(|text| matches!(text.trim(), "1" | "true" | "True"))
            .unwrap_or(false);
        let def = TemplateDef {
            name: name.clone(),
            group_path: group_path.to_vec(),
            description,
            is_expert_template,
            building_category_name,
            properties,
        };
        if def.properties.is_none() {
            self.without_properties.push(name.clone());
        }
        self.templates.insert(name, def);
    }

    pub fn get(&self, name: &str) -> Option<&TemplateDef> {
        self.templates.get(name)
    }

    pub fn contains(&self, name: &str) -> bool {
        self.templates.contains_key(name)
    }

    pub fn len(&self) -> usize {
        self.templates.len()
    }

    pub fn is_empty(&self) -> bool {
        self.templates.is_empty()
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.templates.keys().map(String::as_str)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &TemplateDef)> {
        self.templates
            .iter()
            .map(|(name, def)| (name.as_str(), def))
    }

    /// `BuildingCategoryName` declared by a template (text id in texts_*.xml).
    pub fn building_category_name(&self, template: &str) -> Option<&str> {
        self.templates
            .get(template)
            .and_then(|def| def.building_category_name.as_deref())
    }

    /// Editor group path (e.g. `Objects/Buildings`) of a template.
    pub fn group_path(&self, template: &str) -> Option<&[String]> {
        self.templates
            .get(template)
            .map(|def| def.group_path.as_slice())
    }

    /// Effective `Values` tree of every template: its `<Properties>` merged
    /// over `properties.xml` `DefaultValues` and `DefaultContainerValues`.
    pub fn effective_values(&self, defaults: &PropertyDefaults) -> BTreeMap<String, Element> {
        self.templates
            .iter()
            .map(|(name, def)| {
                (
                    name.clone(),
                    effective_template_values(def.properties.as_ref(), defaults),
                )
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_group_templates_are_definitions() {
        let xml = r#"<Templates>
          <Group><Name>Objects</Name><Group>
            <Name>Buildings</Name>
            <Template><Name>Factory</Name><Properties>
              <Building><BuildingCategoryName>100000</BuildingCategoryName></Building>
              <Nested><Template>NotADefinition</Template></Nested>
            </Properties></Template>
            <Template><Name>Empty</Name></Template>
          </Group></Group>
        </Templates>"#;
        let catalog = TemplateCatalog::parse(xml.as_bytes()).unwrap();
        assert_eq!(catalog.len(), 2);
        assert!(catalog.contains("Factory"));
        assert!(!catalog.contains("NotADefinition"));
        assert_eq!(catalog.building_category_name("Factory"), Some("100000"));
        assert_eq!(
            catalog.group_path("Factory").unwrap(),
            &["Objects", "Buildings"]
        );
        assert_eq!(catalog.without_properties, vec!["Empty".to_owned()]);
        assert_eq!(catalog.with_properties, 1);
        assert_eq!(catalog.with_building_category_name, 1);
    }
}
