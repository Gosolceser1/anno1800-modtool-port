//! `AssetDatabase`: the main `assets.xml`, `templates.xml`, `properties.xml`
//! and any scenario overlays, with merged catalog and effective-value access.
//!
//! ```no_run
//! use modtool_gameindex::AssetDatabase;
//!
//! # fn main() -> Result<(), modtool_gameindex::DatabaseError> {
//! let mut db = AssetDatabase::load_files(
//!     "target/retail-live/data/config/export/main/asset/assets.xml",
//!     "target/retail-live/data/config/export/main/asset/templates.xml",
//!     "target/retail-live/data/config/export/main/asset/properties.xml",
//! )?;
//! db.add_scenario_file(
//!     "scenario02",
//!     "target/retail-live/data/dlc10/scenario02/config/game/assets/scenario/config/export/main/asset/assets.xml",
//! )?;
//! let catalog = db.catalog();
//! let asset = catalog.asset("101269").unwrap();
//! let effective = db.effective_values("101269")?.unwrap();
//! assert_eq!(effective.value(&["Text", "TextOverride"]), Some("114456"));
//! # Ok(()) }
//! ```

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use modtool_anno::catalog::asset_definition_nodes;
use modtool_core::asset_xml::{Document, NodeId, XmlError};
use thiserror::Error;

use crate::properties::PropertyDefaults;
use crate::scenario::{MergedCatalog, ScenarioLayer, ValueStep, build_catalog};
use crate::templates::TemplateCatalog;
use crate::text::{TextCatalog, TextResolution, resolve_asset_text};
use crate::values::{EffectiveAsset, Element, overlay_values};

#[derive(Debug, Error)]
pub enum DatabaseError {
    #[error(transparent)]
    Xml(#[from] XmlError),
    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("asset database error: {0}")]
    Invalid(String),
}

fn parse_file(path: &Path) -> Result<Document, DatabaseError> {
    let bytes = std::fs::read(path).map_err(|source| DatabaseError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    Document::parse_bytes(&bytes).map_err(DatabaseError::Xml)
}

fn direct_nonempty(document: &Document, node: NodeId, name: &str) -> Option<String> {
    document
        .child_text(node, name)
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
}

#[derive(Debug, Clone)]
struct MainAsset {
    template: Option<String>,
    base: Option<String>,
    values: Option<NodeId>,
}

struct ScenarioDoc {
    name: String,
    document: Document,
}

/// Loaded game-data documents + merged catalog + effective value resolver.
pub struct AssetDatabase {
    main: Document,
    main_index: BTreeMap<String, MainAsset>,
    templates: TemplateCatalog,
    template_values: BTreeMap<String, Element>,
    defaults: PropertyDefaults,
    layers: Vec<ScenarioDoc>,
    catalog: MergedCatalog,
}

impl AssetDatabase {
    /// Build from already parsed documents.
    pub fn from_documents(
        main: Document,
        templates_document: &Document,
        properties_document: &Document,
    ) -> Result<Self, DatabaseError> {
        let templates = TemplateCatalog::from_document(templates_document);
        let defaults = PropertyDefaults::from_document(properties_document);
        let main_index = index_main(&main);
        let template_values = templates.effective_values(&defaults);
        let catalog = build_catalog(&main, &templates, &[]);
        Ok(Self {
            main,
            main_index,
            templates,
            template_values,
            defaults,
            layers: Vec::new(),
            catalog,
        })
    }

    /// Read `assets.xml`, `templates.xml` and `properties.xml` from disk.
    pub fn load_files(
        assets_xml: impl AsRef<Path>,
        templates_xml: impl AsRef<Path>,
        properties_xml: impl AsRef<Path>,
    ) -> Result<Self, DatabaseError> {
        let main = parse_file(assets_xml.as_ref())?;
        let templates = parse_file(templates_xml.as_ref())?;
        let properties = parse_file(properties_xml.as_ref())?;
        Self::from_documents(main, &templates, &properties)
    }

    /// Apply one scenario overlay document as the next layer. Later layers
    /// have higher precedence; the catalog is rebuilt.
    pub fn add_scenario(
        &mut self,
        name: impl Into<String>,
        document: Document,
    ) -> Result<(), DatabaseError> {
        let name = name.into();
        if name.is_empty() {
            return Err(DatabaseError::Invalid(
                "scenario layer name must not be empty".into(),
            ));
        }
        if self.layers.iter().any(|layer| layer.name == name) {
            return Err(DatabaseError::Invalid(format!(
                "scenario layer {name:?} is already applied"
            )));
        }
        self.layers.push(ScenarioDoc { name, document });
        self.rebuild_catalog();
        Ok(())
    }

    /// Parse and apply a scenario overlay document from bytes.
    pub fn add_scenario_bytes(
        &mut self,
        name: impl Into<String>,
        assets_xml: &[u8],
    ) -> Result<(), DatabaseError> {
        let document = Document::parse_bytes(assets_xml)?;
        self.add_scenario(name, document)
    }

    /// Read and apply a scenario overlay document from a file.
    pub fn add_scenario_file(
        &mut self,
        name: impl Into<String>,
        path: impl AsRef<Path>,
    ) -> Result<(), DatabaseError> {
        let path = path.as_ref();
        let bytes = std::fs::read(path).map_err(|source| DatabaseError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        self.add_scenario_bytes(name, &bytes)
    }

    /// Remove every applied scenario layer and return to the main-DB catalog.
    /// Useful for comparing the four alternative scenario packs in one
    /// process.
    pub fn clear_scenarios(&mut self) {
        self.layers.clear();
        self.rebuild_catalog();
    }

    fn rebuild_catalog(&mut self) {
        let new_catalog = {
            let layers: Vec<ScenarioLayer<'_>> = self
                .layers
                .iter()
                .map(|layer| ScenarioLayer::new(&layer.name, &layer.document))
                .collect();
            build_catalog(&self.main, &self.templates, &layers)
        };
        self.catalog = new_catalog;
    }

    pub fn catalog(&self) -> &MergedCatalog {
        &self.catalog
    }

    /// The parsed main `assets.xml` document (kept alive for effective values
    /// and for callers that need to scan the raw asset records).
    pub fn main_document(&self) -> &Document {
        &self.main
    }

    pub fn templates(&self) -> &TemplateCatalog {
        &self.templates
    }

    pub fn defaults(&self) -> &PropertyDefaults {
        &self.defaults
    }

    /// Effective `Values` of a template (its `Properties` + defaults).
    pub fn template_values(&self, template: &str) -> Option<&Element> {
        self.template_values.get(template)
    }

    /// Names of the applied scenario layers, in application order.
    pub fn layer_names(&self) -> impl Iterator<Item = &str> {
        self.layers.iter().map(|layer| layer.name.as_str())
    }

    /// Number of asset definitions in the main file.
    pub fn main_asset_count(&self) -> usize {
        self.main_index.len()
    }

    /// Effective values of an asset in the current merged state (main DB plus
    /// all applied scenario layers).
    pub fn effective_values(&self, guid: &str) -> Result<Option<EffectiveAsset>, DatabaseError> {
        let Some(asset) = self.catalog.asset(guid) else {
            return Ok(None);
        };
        let values = match &asset.steps {
            Some(steps) => self.evaluate_steps(steps, guid)?,
            None => self.effective_main_values(guid, &mut Vec::new())?,
        };
        Ok(Some(EffectiveAsset {
            guid: asset.guid.clone(),
            effective_template: asset.template.clone(),
            base_guid: asset.base_guid.clone(),
            layer: asset.layer.clone(),
            values,
        }))
    }

    /// Resolve the display name of a catalog asset with `texts_<language>.xml`.
    pub fn text_resolution(&self, guid: &str, texts: &TextCatalog) -> Option<TextResolution> {
        self.catalog
            .asset(guid)
            .map(|asset| resolve_asset_text(asset, texts))
    }

    fn effective_main_values(
        &self,
        guid: &str,
        visiting: &mut Vec<String>,
    ) -> Result<Element, DatabaseError> {
        let Some(asset) = self.main_index.get(guid) else {
            return Ok(Element::new("Values"));
        };
        if visiting.iter().any(|seen| seen == guid) {
            return Err(DatabaseError::Invalid(format!(
                "BaseAssetGUID cycle involving {guid}"
            )));
        }
        visiting.push(guid.to_owned());
        // Start rule: Template first; only without one, BaseAssetGUID.
        let base = if let Some(template) = &asset.template {
            self.template_values
                .get(template)
                .cloned()
                .unwrap_or_else(|| Element::new("Values"))
        } else if let Some(base) = &asset.base {
            self.effective_main_values(base, visiting)?
        } else {
            Element::new("Values")
        };
        let overlay = asset
            .values
            .map(|node| Element::from_doc(&self.main, node))
            .unwrap_or_else(|| Element::new("Values"));
        visiting.pop();
        Ok(overlay_values(&base, &overlay, &self.defaults))
    }

    fn evaluate_steps(&self, steps: &[ValueStep], guid: &str) -> Result<Element, DatabaseError> {
        let mut current: Option<Element> = None;
        for step in steps {
            match step {
                ValueStep::Template(template) => {
                    current = Some(
                        self.template_values
                            .get(template)
                            .cloned()
                            .unwrap_or_else(|| Element::new("Values")),
                    );
                }
                ValueStep::MainAsset(main_guid) => {
                    current = Some(self.effective_main_values(main_guid, &mut Vec::new())?);
                }
                ValueStep::Overlay { layer_index, node } => {
                    let Some(layer) = self.layers.get(*layer_index) else {
                        return Err(DatabaseError::Invalid(format!(
                            "value chain of {guid} refers to missing scenario layer {layer_index}"
                        )));
                    };
                    let overlay = layer
                        .document
                        .child(*node, "Values")
                        .map(|values| Element::from_doc(&layer.document, values))
                        .unwrap_or_else(|| Element::new("Values"));
                    let base = current.take().unwrap_or_else(|| Element::new("Values"));
                    current = Some(overlay_values(&base, &overlay, &self.defaults));
                }
            }
        }
        Ok(current.unwrap_or_else(|| Element::new("Values")))
    }
}

fn index_main(document: &Document) -> BTreeMap<String, MainAsset> {
    let mut map = BTreeMap::new();
    for node in asset_definition_nodes(document) {
        let Some(guid) = document
            .path_text(node, &["Values", "Standard", "GUID"])
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty())
        else {
            continue;
        };
        let template = direct_nonempty(document, node, "Template");
        let base = direct_nonempty(document, node, "BaseAssetGUID");
        let values = document.child(node, "Values");
        // Later definitions replace earlier ones with the same GUID, matching
        // the engine's asset tree insert. `MergeStats::duplicate_main_guids`
        // reports whether that happened.
        map.insert(
            guid,
            MainAsset {
                template,
                base,
                values,
            },
        );
    }
    map
}
