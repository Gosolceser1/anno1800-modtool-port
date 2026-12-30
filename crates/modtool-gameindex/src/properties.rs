//! Loader for `data/config/export/main/asset/properties.xml`.
//!
//! `properties.xml` is the schema/default document of the asset database.
//! The 1800 document contains 77 `DefaultValues` blocks (918 distinct
//! property names) and 67 `DefaultContainerValues` blocks (366 distinct
//! names), all below `Properties/Groups/Group...`. Top-level property names
//! are unique across all groups, so they can be flattened by name.
//!
//! Two default tables are exposed:
//!
//! * [`PropertyDefaults::default_value`] — `DefaultValues/<Property>`, the
//!   default content of a whole property (for example `DefaultValues/Building`
//!   defaults `BuildingType` to `Other`, `BuildingCategoryName` to `0` and
//!   `Destructable` to `1`).
//! * [`PropertyDefaults::lookup_container`] — `DefaultContainerValues/<Property>`
//!   navigated by container names. For property `P`, a child `C` of
//!   `DefaultContainerValues/P` is the default content of the first-level
//!   container `C` (a list's item default or a struct's field defaults).
//!   Deeper containers are reached through `<ContainerValues>` map nodes, so
//!   `DifficultySettings/StartShips` → `ContainerValues/Ships` →
//!   `ContainerValues/ShipLoad` gives the defaults `Ship 0` and `Product 0`.
//!   This interpretation is documented as inferred in the README; it matches
//!   every shape found in the shipped file (lists with nested containers,
//!   `Skins`/`SkinList`, `StartShips`/`Ships`/`ShipLoad`, `Cost`/`Costs`).

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use modtool_core::asset_xml::{Document, XmlError};
use serde::Serialize;

use crate::values::{Element, Value};

/// Default content of one container (a struct body or a list item) below a
/// property's `DefaultContainerValues` block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ContainerDefaults {
    /// Container name, e.g. `Skins` or `Ships`.
    pub name: String,
    /// Direct field defaults (children of the container except
    /// `<ContainerValues>`).
    pub fields: Element,
    /// Defaults for nested containers, taken from the `<ContainerValues>` map
    /// of this container.
    #[serde(skip)]
    pub nested: BTreeMap<String, ContainerDefaults>,
}

/// Parsed `properties.xml` default tables.
#[derive(Debug, Clone, Default, Serialize)]
pub struct PropertyDefaults {
    #[serde(skip)]
    default_values: BTreeMap<String, Element>,
    #[serde(skip)]
    container_roots: BTreeMap<String, BTreeMap<String, ContainerDefaults>>,
    /// Number of `DefaultValues` blocks found.
    pub default_values_blocks: usize,
    /// Number of `DefaultContainerValues` blocks found.
    pub container_values_blocks: usize,
    /// Distinct property names in `DefaultValues`.
    pub default_value_names: usize,
    /// First-level container defaults across all `DefaultContainerValues`
    /// blocks (825 shipped entries; names may repeat under different properties).
    pub container_root_entries: usize,
    /// Distinct property names that have a `DefaultContainerValues` block
    /// (366 shipped properties).
    pub container_properties: usize,
    /// Property names that appeared in more than one `DefaultValues` block;
    /// the first occurrence is kept.
    pub duplicate_default_values: Vec<String>,
    /// First-level container names that appeared more than once; the first
    /// occurrence is kept.
    pub duplicate_container_names: Vec<String>,
}

impl PropertyDefaults {
    pub fn parse(xml: &[u8]) -> Result<Self, XmlError> {
        let document = Document::parse_bytes(xml)?;
        Ok(Self::from_document(&document))
    }

    pub fn from_document(document: &Document) -> Self {
        let mut defaults = Self::default();
        let Some(root) = document.root_element() else {
            return defaults;
        };
        defaults.walk(document, root);
        defaults.default_value_names = defaults.default_values.len();
        defaults.container_properties = defaults.container_roots.len();
        defaults.container_root_entries =
            defaults.container_roots.values().map(BTreeMap::len).sum();
        defaults
    }

    fn walk(&mut self, document: &Document, node: modtool_core::asset_xml::NodeId) {
        for child in document.child_elements(node) {
            match document.name(child) {
                Some("DefaultValues") => {
                    self.default_values_blocks += 1;
                    for property in document.child_elements(child) {
                        let Some(name) = document.name(property).map(str::to_owned) else {
                            continue;
                        };
                        let value = Element::from_doc(document, property);
                        match self.default_values.entry(name) {
                            Entry::Occupied(entry) => {
                                self.duplicate_default_values.push(entry.key().clone());
                            }
                            Entry::Vacant(entry) => {
                                entry.insert(value);
                            }
                        }
                    }
                }
                Some("DefaultContainerValues") => {
                    self.container_values_blocks += 1;
                    for property in document.child_elements(child) {
                        let Some(property_name) = document.name(property).map(str::to_owned) else {
                            continue;
                        };
                        let root = self.container_roots.entry(property_name).or_default();
                        for container in document.child_elements(property) {
                            let Some(container_name) = document.name(container).map(str::to_owned)
                            else {
                                continue;
                            };
                            let parsed = parse_container(document, container);
                            match root.entry(container_name) {
                                Entry::Occupied(entry) => {
                                    self.duplicate_container_names.push(entry.key().clone());
                                }
                                Entry::Vacant(entry) => {
                                    entry.insert(parsed);
                                }
                            }
                        }
                    }
                }
                _ => self.walk(document, child),
            }
        }
    }

    /// `DefaultValues/<property>`.
    pub fn default_value(&self, property: &str) -> Option<&Element> {
        self.default_values.get(property)
    }

    /// All `DefaultValues` property names.
    pub fn default_value_names(&self) -> impl Iterator<Item = &str> {
        self.default_values.keys().map(String::as_str)
    }

    /// First-level container defaults of a property, by name.
    pub fn container_defaults_for(
        &self,
        property: &str,
    ) -> Option<&BTreeMap<String, ContainerDefaults>> {
        self.container_roots.get(property)
    }

    /// Navigate `DefaultContainerValues/<property>/<container_path...>`.
    ///
    /// The first element of `container_path` is a direct child of the
    /// property's `DefaultContainerValues` block; each further element is
    /// looked up in the `<ContainerValues>` map of the previous container.
    pub fn lookup_container(
        &self,
        property: &str,
        container_path: &[&str],
    ) -> Option<&ContainerDefaults> {
        let (first, rest) = container_path.split_first()?;
        let root = self.container_roots.get(property)?;
        let mut current = root.get(*first)?;
        for name in rest {
            current = current.nested.get(*name)?;
        }
        Some(current)
    }

    /// Default item content for a list at `[property, container...]`, as an
    /// `<Item>` element (without the list wrapper), with nested defaults filled.
    pub fn default_item(&self, property: &str, container_path: &[&str]) -> Option<Element> {
        let container = self.lookup_container(property, container_path)?;
        let mut item = Element::new("Item");
        item.children = container.fields.children.clone();
        Some(item)
    }
}

fn parse_container(
    document: &Document,
    node: modtool_core::asset_xml::NodeId,
) -> ContainerDefaults {
    let name = document.name(node).unwrap_or_default().to_owned();
    let mut fields = Element::new(&name);
    let mut nested = BTreeMap::new();
    for child in document.child_elements(node) {
        if document.name(child) == Some("ContainerValues") {
            for nested_node in document.child_elements(child) {
                let parsed = parse_container(document, nested_node);
                nested.insert(parsed.name.clone(), parsed);
            }
        } else {
            fields
                .children
                .push(Value::Element(Element::from_doc(document, child)));
        }
    }
    fields.list = false;
    ContainerDefaults {
        name,
        fields,
        nested,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_defaults_and_container_values() {
        let xml = r#"<Properties><Groups><Group><Name>Default</Name>
            <DefaultValues>
              <Standard><Version>main</Version><InfoDescription>0</InfoDescription></Standard>
              <Text><LocaText /><Localize>1</Localize><TextOverride>0</TextOverride></Text>
              <Cost>
                <Costs><Item><Ingredient>1010017</Ingredient></Item></Costs>
                <ItemsPerCost>1</ItemsPerCost>
              </Cost>
            </DefaultValues>
            <DefaultContainerValues>
              <Text><LocaText><Status>New</Status></LocaText></Text>
              <Cost><Costs><Ingredient>0</Ingredient></Costs></Cost>
              <DifficultySettings>
                <StartShips>
                  <ContainerValues>
                    <Ships>
                      <ContainerValues><ShipLoad><Product>0</Product></ShipLoad></ContainerValues>
                      <Ship>0</Ship>
                      <ShipLoad />
                    </Ships>
                  </ContainerValues>
                  <ValueName>0</ValueName>
                  <Ships />
                </StartShips>
              </DifficultySettings>
            </DefaultContainerValues>
        </Group></Groups></Properties>"#;
        let defaults = PropertyDefaults::parse(xml.as_bytes()).unwrap();
        assert_eq!(defaults.default_value_names, 3);
        assert_eq!(defaults.default_values_blocks, 1);
        assert_eq!(defaults.container_values_blocks, 1);
        assert_eq!(
            defaults
                .default_value("Text")
                .unwrap()
                .child_text("TextOverride"),
            Some("0")
        );
        assert_eq!(
            defaults
                .default_value("Cost")
                .unwrap()
                .element("Costs")
                .unwrap()
                .item_count(),
            1
        );

        let text_loca = defaults.lookup_container("Text", &["LocaText"]).unwrap();
        assert_eq!(text_loca.fields.child_text("Status"), Some("New"));

        let costs = defaults.lookup_container("Cost", &["Costs"]).unwrap();
        assert_eq!(costs.fields.child_text("Ingredient"), Some("0"));

        let ship_load = defaults
            .lookup_container("DifficultySettings", &["StartShips", "Ships", "ShipLoad"])
            .unwrap();
        assert_eq!(ship_load.fields.child_text("Product"), Some("0"));
        let ships = defaults
            .lookup_container("DifficultySettings", &["StartShips", "Ships"])
            .unwrap();
        assert_eq!(ships.fields.child_text("Ship"), Some("0"));
        assert_eq!(ships.nested.len(), 1);
        assert_eq!(
            defaults
                .default_item("Cost", &["Costs"])
                .unwrap()
                .child_text("Ingredient"),
            Some("0")
        );
    }
}
