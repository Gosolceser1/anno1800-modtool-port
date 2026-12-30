//! Scenario overlay merging and the merged asset catalog.
//!
//! # Confirmed start rule (installed 1800 exe, `0x142034350`)
//!
//! For every `<Asset>` record the engine picks the first applicable rule:
//!
//! 1. `<Template>` — a new asset starts from the template's property
//!    container. `BaseAssetGUID` is only read when no template is present.
//! 2. `<BaseAssetGUID>` — a new asset is a copy of that base; the base stays.
//! 3. `<ScenarioBaseAssetGUID>` — a new asset is a copy of that base and the
//!    base itself is removed from the current layer. Without a new
//!    `Standard/GUID` the copy keeps the base's GUID (an in-place override);
//!    with a new `Standard/GUID` the base GUID disappears and the new GUID is
//!    added (a rename, seen twice in eoy21: 24657→24189 and 24652→24304).
//! 4. `<DeletedBaseAssetGUID>` — the base is removed and no new asset is
//!    created (the record's `<Values>` is ignored).
//!
//! A base that is not present in the current state is not found; the record
//! is dropped. The four shipped scenario files are alternative packs that
//! overlap heavily; applying several layers in order is supported with
//! "later layer wins" precedence, but the engine's normal flow loads only the
//! selected scenario (`LoadScenario`/`RevertScenarios`). Cross-scenario
//! stacking is therefore an inferred convenience, not a claim about play.
//!
//! # Shipped counts (measured; see README)
//!
//! * main: 96,102 assets (95,546 by Template, 556 by BaseAssetGUID, 0 dropped).
//! * eoy21: 449 records — 278 ScenarioBaseAssetGUID, 115 DeletedBaseAssetGUID,
//!   40 new Template assets, 16 new BaseAssetGUID assets; 2 of the 278
//!   rename; result 96,043 assets.
//! * scenario02: 359 records — 327 ScenarioBaseAssetGUID, 15 deleted, 17 new
//!   Template assets; result 96,104.
//! * scenario03: 359 records — 344 ScenarioBaseAssetGUID (one, 2281, has no
//!   base and is dropped), 1 deleted, 11 new Template assets, 3 new
//!   BaseAssetGUID assets; result 96,115.
//! * scenario04: 379 records — 377 ScenarioBaseAssetGUID, 2 new Template
//!   assets; result 96,104.

use std::collections::BTreeMap;
use std::fmt;

use modtool_anno::catalog::asset_definition_nodes;
use modtool_core::asset_xml::{Document, NodeId};
use serde::{Serialize, Serializer};

use crate::templates::TemplateCatalog;

/// Which database layer an asset comes from.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LayerId {
    Main,
    Scenario(String),
}

impl fmt::Display for LayerId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LayerId::Main => formatter.write_str("main"),
            LayerId::Scenario(name) => formatter.write_str(name),
        }
    }
}

impl Serialize for LayerId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

/// The start rule of the record that created or last modified a catalog entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StartRule {
    Template,
    BaseAsset,
    ScenarioBase,
    DeletedBase,
}

/// Steps needed to rebuild the effective values of a catalog entry.
#[derive(Debug, Clone)]
pub(crate) enum ValueStep {
    /// Start from a template's effective values.
    Template(String),
    /// Start from a main-DB asset's effective values (including its base chain).
    MainAsset(String),
    /// Overlay the `<Values>` of an asset record in scenario layer `layer_index`.
    Overlay { layer_index: usize, node: NodeId },
}

/// Raw metadata tracked while merging; the `Option` is "tag present on this
/// record" so that an explicit `0` or empty text overrides the inherited value
/// while an absent tag inherits.
#[derive(Debug, Clone, Default)]
pub(crate) struct Meta {
    pub name: Option<String>,
    pub text_override: Option<String>,
    pub bcn: Option<String>,
}

impl Meta {
    fn overlay(base: &Meta, own: &Meta) -> Meta {
        Meta {
            name: own.name.clone().or_else(|| base.name.clone()),
            text_override: own
                .text_override
                .clone()
                .or_else(|| base.text_override.clone()),
            bcn: own.bcn.clone().or_else(|| base.bcn.clone()),
        }
    }

    fn template(templates: &TemplateCatalog, name: &str) -> Meta {
        Meta {
            name: None,
            text_override: None,
            bcn: templates.building_category_name(name).map(str::to_owned),
        }
    }
}

fn nonzero_id(raw: &Option<String>) -> Option<u32> {
    raw.as_deref()
        .and_then(|text| text.trim().parse::<u32>().ok())
        .filter(|id| *id != 0)
}

/// One effective catalog entry (main DB + applied layers).
#[derive(Debug, Clone, Serialize)]
pub struct MergedAsset {
    pub guid: String,
    /// Effective template name (follows `BaseAssetGUID`/`ScenarioBaseAssetGUID`
    /// chains; empty only when a chain has no template).
    pub template: String,
    /// Direct `<Template>` of the record that last applied this entry; `None`
    /// for base-derived and scenario-overlay entries.
    pub own_template: Option<String>,
    /// Direct base/target of the last record (`BaseAssetGUID` or
    /// `ScenarioBaseAssetGUID`); for an in-place overlay this equals `guid`.
    pub base_guid: Option<String>,
    /// GUID of the main-DB asset at the root of the value chain, when the
    /// chain starts in the main DB. `Some(guid)` for main template assets,
    /// the root base for main base-derived assets, the original main GUID for
    /// in-place/renamed overlays, and `None` for scenario-only template assets.
    pub root_guid: Option<String>,
    pub start_rule: StartRule,
    /// Layer that last applied or modified this entry.
    pub layer: LayerId,
    /// Maker's `Standard/Name` (inherited when the last record does not set it).
    pub name: Option<String>,
    /// Effective non-zero `Text/TextOverride`.
    pub text_override: Option<u32>,
    /// Effective non-zero `Building/BuildingCategoryName`.
    pub building_category_name: Option<u32>,
    #[serde(skip)]
    pub(crate) raw_meta: Meta,
    /// `None` = unmodified main-DB asset. `Some` starts with `Template` or
    /// `MainAsset` and ends with one or more `Overlay` steps.
    #[serde(skip)]
    pub(crate) steps: Option<Vec<ValueStep>>,
}

impl MergedAsset {
    #[allow(clippy::too_many_arguments)]
    fn new(
        guid: String,
        template: String,
        own_template: Option<String>,
        base_guid: Option<String>,
        root_guid: Option<String>,
        start_rule: StartRule,
        layer: LayerId,
        raw_meta: Meta,
        steps: Option<Vec<ValueStep>>,
    ) -> Self {
        let (name, text_override, building_category_name) = {
            let text_override = nonzero_id(&raw_meta.text_override);
            let bcn = nonzero_id(&raw_meta.bcn);
            (raw_meta.name.clone(), text_override, bcn)
        };
        Self {
            guid,
            template,
            own_template,
            base_guid,
            root_guid,
            start_rule,
            layer,
            name,
            text_override,
            building_category_name,
            raw_meta,
            steps,
        }
    }
}

/// Counts for one applied layer (`main` or a scenario pack).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LayerStats {
    pub name: String,
    /// `<Asset>` definitions in the layer document (direct children of `<Assets>`).
    pub records: usize,
    /// Records applied with the Template start rule.
    pub template_assets: usize,
    /// Records applied with the BaseAssetGUID start rule.
    pub base_assets: usize,
    /// ScenarioBaseAssetGUID overlays that kept the base GUID.
    pub scenario_base_in_place: usize,
    /// ScenarioBaseAssetGUID overlays that installed a new GUID and removed the base.
    pub scenario_base_renamed: usize,
    /// DeletedBaseAssetGUID records whose base existed and was removed.
    pub deleted_bases: usize,
    /// Records whose base/target was not present in the current state (dropped).
    pub dropped_missing_base: usize,
    /// GUIDs of dropped base references (in record order).
    pub dropped_missing_base_guids: Vec<String>,
    /// Template/BaseAsset records without a `<Values>/<Standard>/<GUID>`.
    pub dropped_no_guid: usize,
    /// Records with none of the four start tags.
    pub no_start_rule: usize,
    /// Template-start records whose template is not defined in `templates.xml`.
    pub unresolved_templates: usize,
    /// New keys inserted into the map by this layer.
    pub assets_added: usize,
    /// Existing keys removed by this layer (deleted bases and renamed bases).
    pub assets_removed: usize,
    /// Insertions over an existing key other than the in-place overlay target
    /// (duplicate GUIDs; zero for every shipped layer).
    pub replaced_existing: usize,
    pub assets_after: usize,
    pub added_guids: Vec<String>,
    pub removed_guids: Vec<String>,
}

impl LayerStats {
    fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            records: 0,
            template_assets: 0,
            base_assets: 0,
            scenario_base_in_place: 0,
            scenario_base_renamed: 0,
            deleted_bases: 0,
            dropped_missing_base: 0,
            dropped_missing_base_guids: Vec::new(),
            dropped_no_guid: 0,
            no_start_rule: 0,
            unresolved_templates: 0,
            assets_added: 0,
            assets_removed: 0,
            replaced_existing: 0,
            assets_after: 0,
            added_guids: Vec::new(),
            removed_guids: Vec::new(),
        }
    }
}

/// Counts for the whole merged catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MergeStats {
    pub main: LayerStats,
    pub layers: Vec<LayerStats>,
    pub main_assets: usize,
    pub final_assets: usize,
    /// Duplicate GUIDs inside the main file (later record replaces earlier;
    /// zero shipped).
    pub duplicate_main_guids: usize,
    /// Main assets whose template is missing from `templates.xml` (zero shipped).
    pub unresolved_main_templates: usize,
}

/// A scenario overlay document and its layer name.
#[derive(Debug, Clone, Copy)]
pub struct ScenarioLayer<'a> {
    pub name: &'a str,
    pub document: &'a Document,
}

impl<'a> ScenarioLayer<'a> {
    pub fn new(name: &'a str, document: &'a Document) -> Self {
        Self { name, document }
    }
}

/// A merged asset catalog: main DB plus any applied scenario layers.
#[derive(Debug, Clone, Serialize)]
pub struct MergedCatalog {
    assets: BTreeMap<String, MergedAsset>,
    stats: MergeStats,
}

impl MergedCatalog {
    pub fn assets(&self) -> impl Iterator<Item = &MergedAsset> {
        self.assets.values()
    }

    pub fn asset(&self, guid: &str) -> Option<&MergedAsset> {
        self.assets.get(guid)
    }

    pub fn contains(&self, guid: &str) -> bool {
        self.assets.contains_key(guid)
    }

    pub fn len(&self) -> usize {
        self.assets.len()
    }

    pub fn is_empty(&self) -> bool {
        self.assets.is_empty()
    }

    pub fn stats(&self) -> &MergeStats {
        &self.stats
    }

    /// Number of catalog entries per effective template.
    pub fn template_counts(&self) -> BTreeMap<String, usize> {
        let mut counts = BTreeMap::new();
        for asset in self.assets.values() {
            *counts.entry(asset.template.clone()).or_insert(0) += 1;
        }
        counts
    }

    /// All entries whose effective template is `template`.
    pub fn assets_by_template<'a>(&'a self, template: &'a str) -> Vec<&'a MergedAsset> {
        self.assets
            .values()
            .filter(|asset| asset.template == template)
            .collect()
    }

    /// All entries last applied/modified by `layer`.
    pub fn assets_in_layer(&self, layer: &LayerId) -> Vec<&MergedAsset> {
        self.assets
            .values()
            .filter(|asset| &asset.layer == layer)
            .collect()
    }

    /// Entries whose value chain starts in the main DB at `main_guid`.
    pub fn assets_with_root(&self, main_guid: &str) -> Vec<&MergedAsset> {
        self.assets
            .values()
            .filter(|asset| asset.root_guid.as_deref() == Some(main_guid))
            .collect()
    }
}

/// Build the merged catalog from the main `assets.xml`, the template catalog,
/// and zero or more scenario overlay documents (in precedence order; later
/// layers are applied over earlier ones).
pub fn build_catalog(
    main: &Document,
    templates: &TemplateCatalog,
    layers: &[ScenarioLayer<'_>],
) -> MergedCatalog {
    let mut state: BTreeMap<String, MergedAsset> = BTreeMap::new();
    let main_stats = apply_layer(&mut state, main, "main", None, templates, false);
    let main_assets = state.len();
    let duplicate_main_guids = main_stats.replaced_existing;
    let unresolved_main_templates = main_stats.unresolved_templates;
    let mut layer_stats = Vec::with_capacity(layers.len());
    for (index, layer) in layers.iter().enumerate() {
        layer_stats.push(apply_layer(
            &mut state,
            layer.document,
            layer.name,
            Some(index),
            templates,
            true,
        ));
    }
    let final_assets = state.len();
    MergedCatalog {
        assets: state,
        stats: MergeStats {
            main: main_stats,
            layers: layer_stats,
            main_assets,
            final_assets,
            duplicate_main_guids,
            unresolved_main_templates,
        },
    }
}

#[derive(Debug, Default)]
struct ExtractedRecord {
    guid: Option<String>,
    template: Option<String>,
    base: Option<String>,
    scenario_base: Option<String>,
    deleted_base: Option<String>,
    meta: Meta,
}

fn direct_nonempty(document: &Document, node: NodeId, name: &str) -> Option<String> {
    document
        .child_text(node, name)
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
}

fn extract_record(document: &Document, node: NodeId) -> ExtractedRecord {
    let guid = document
        .path_text(node, &["Values", "Standard", "GUID"])
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty());
    let template = direct_nonempty(document, node, "Template");
    let base = direct_nonempty(document, node, "BaseAssetGUID");
    let scenario_base = direct_nonempty(document, node, "ScenarioBaseAssetGUID");
    let deleted_base = direct_nonempty(document, node, "DeletedBaseAssetGUID");
    // Presence of the tag (even empty) matters for "empty number keeps the
    // inherited value"; an empty TextOverride is the same as absent.
    let name = document
        .path_text(node, &["Values", "Standard", "Name"])
        .map(|text| text.trim().to_owned());
    let text_override = document
        .path_text(node, &["Values", "Text", "TextOverride"])
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty());
    let bcn = document
        .path_text(node, &["Values", "Building", "BuildingCategoryName"])
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty());
    ExtractedRecord {
        guid,
        template,
        base,
        scenario_base,
        deleted_base,
        meta: Meta {
            name,
            text_override,
            bcn,
        },
    }
}

enum Rule {
    Template(String),
    Base { base: String, guid: Option<String> },
    ScenarioBase { base: String, guid: Option<String> },
    Deleted { base: String },
    None,
}

fn rule_of(record: &ExtractedRecord) -> Rule {
    if let Some(template) = record.template.clone() {
        Rule::Template(template)
    } else if let Some(base) = record.base.clone() {
        Rule::Base {
            base,
            guid: record.guid.clone(),
        }
    } else if let Some(base) = record.scenario_base.clone() {
        Rule::ScenarioBase {
            base,
            guid: record.guid.clone(),
        }
    } else if let Some(base) = record.deleted_base.clone() {
        Rule::Deleted { base }
    } else {
        Rule::None
    }
}

fn base_prefix_steps(base: &MergedAsset) -> Vec<ValueStep> {
    match &base.steps {
        Some(steps) => steps.clone(),
        None => vec![ValueStep::MainAsset(base.guid.clone())],
    }
}

fn insert_entry(
    state: &mut BTreeMap<String, MergedAsset>,
    asset: MergedAsset,
    stats: &mut LayerStats,
    record_guid_lists: bool,
) {
    let guid = asset.guid.clone();
    if state.insert(guid.clone(), asset).is_some() {
        stats.replaced_existing += 1;
    } else {
        stats.assets_added += 1;
        if record_guid_lists {
            stats.added_guids.push(guid);
        }
    }
}

fn apply_layer(
    state: &mut BTreeMap<String, MergedAsset>,
    document: &Document,
    name: &str,
    layer_index: Option<usize>,
    templates: &TemplateCatalog,
    record_guid_lists: bool,
) -> LayerStats {
    let mut stats = LayerStats::new(name);
    let layer = match layer_index {
        None => LayerId::Main,
        Some(_) => LayerId::Scenario(name.to_owned()),
    };
    for node in asset_definition_nodes(document) {
        stats.records += 1;
        let record = extract_record(document, node);
        match rule_of(&record) {
            Rule::None => {
                stats.no_start_rule += 1;
            }
            Rule::Template(template) => {
                let Some(guid) = record.guid.clone() else {
                    stats.dropped_no_guid += 1;
                    continue;
                };
                stats.template_assets += 1;
                let known = templates.get(&template);
                if known.is_none() {
                    stats.unresolved_templates += 1;
                }
                let raw_meta = Meta::overlay(&Meta::template(templates, &template), &record.meta);
                let steps = layer_index.map(|index| {
                    vec![
                        ValueStep::Template(template.clone()),
                        ValueStep::Overlay {
                            layer_index: index,
                            node,
                        },
                    ]
                });
                let root_guid = if layer_index.is_none() {
                    Some(guid.clone())
                } else {
                    None
                };
                let asset = MergedAsset::new(
                    guid,
                    template.clone(),
                    Some(template),
                    None,
                    root_guid,
                    StartRule::Template,
                    layer.clone(),
                    raw_meta,
                    steps,
                );
                insert_entry(state, asset, &mut stats, record_guid_lists);
            }
            Rule::Base { base, guid } => {
                let Some(guid) = guid else {
                    stats.dropped_no_guid += 1;
                    continue;
                };
                let Some(base_asset) = state.get(&base).cloned() else {
                    stats.dropped_missing_base += 1;
                    stats.dropped_missing_base_guids.push(base);
                    continue;
                };
                stats.base_assets += 1;
                let raw_meta = Meta::overlay(&base_asset.raw_meta, &record.meta);
                let steps = layer_index.map(|index| {
                    let mut steps = base_prefix_steps(&base_asset);
                    steps.push(ValueStep::Overlay {
                        layer_index: index,
                        node,
                    });
                    steps
                });
                let asset = MergedAsset::new(
                    guid,
                    base_asset.template.clone(),
                    None,
                    Some(base_asset.guid.clone()),
                    base_asset.root_guid.clone(),
                    StartRule::BaseAsset,
                    layer.clone(),
                    raw_meta,
                    steps,
                );
                insert_entry(state, asset, &mut stats, record_guid_lists);
            }
            Rule::ScenarioBase { base, guid } => {
                let Some(base_asset) = state.get(&base).cloned() else {
                    stats.dropped_missing_base += 1;
                    stats.dropped_missing_base_guids.push(base);
                    continue;
                };
                let new_guid = guid.unwrap_or_else(|| base_asset.guid.clone());
                let renamed = new_guid != base_asset.guid;
                if renamed {
                    state.remove(&base_asset.guid);
                    stats.assets_removed += 1;
                    if record_guid_lists {
                        stats.removed_guids.push(base_asset.guid.clone());
                    }
                    stats.scenario_base_renamed += 1;
                } else {
                    stats.scenario_base_in_place += 1;
                }
                let raw_meta = Meta::overlay(&base_asset.raw_meta, &record.meta);
                let steps = layer_index.map(|index| {
                    let mut steps = base_prefix_steps(&base_asset);
                    steps.push(ValueStep::Overlay {
                        layer_index: index,
                        node,
                    });
                    steps
                });
                let asset = MergedAsset::new(
                    new_guid.clone(),
                    base_asset.template.clone(),
                    None,
                    Some(base_asset.guid.clone()),
                    base_asset.root_guid.clone(),
                    StartRule::ScenarioBase,
                    layer.clone(),
                    raw_meta,
                    steps,
                );
                let was_present = state.contains_key(&new_guid);
                state.insert(new_guid.clone(), asset);
                if renamed {
                    if was_present {
                        stats.replaced_existing += 1;
                    } else {
                        stats.assets_added += 1;
                        if record_guid_lists {
                            stats.added_guids.push(new_guid);
                        }
                    }
                } else if !was_present {
                    // An in-place overlay of a base that was present is a
                    // replacement; this branch is only for a missing key.
                    stats.assets_added += 1;
                    if record_guid_lists {
                        stats.added_guids.push(new_guid);
                    }
                }
            }
            Rule::Deleted { base } => {
                if state.remove(&base).is_some() {
                    stats.deleted_bases += 1;
                    stats.assets_removed += 1;
                    if record_guid_lists {
                        stats.removed_guids.push(base);
                    }
                } else {
                    stats.dropped_missing_base += 1;
                    stats.dropped_missing_base_guids.push(base);
                }
            }
        }
    }
    stats.assets_after = state.len();
    stats
}

/// Extract the scenario records from a document for inspection/testing.
/// Returns one entry per `<Asset>` definition in document order with the raw
/// start tags.
pub fn summarize_layer(document: &Document) -> LayerSummary {
    let mut summary = LayerSummary::default();
    for node in asset_definition_nodes(document) {
        let record = extract_record(document, node);
        summary.records += 1;
        if record.template.is_some() {
            summary.templates += 1;
        }
        if record.base.is_some() {
            summary.base_assets += 1;
        }
        if record.scenario_base.is_some() {
            summary.scenario_base += 1;
        }
        if record.deleted_base.is_some() {
            summary.deleted_base += 1;
        }
        if record.template.is_none()
            && record.base.is_none()
            && record.scenario_base.is_none()
            && record.deleted_base.is_none()
        {
            summary.no_start_rule += 1;
        }
        if record.guid.is_some() {
            summary.guids += 1;
        }
    }
    summary
}

/// Raw record-shape counts of one overlay document (before merging).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct LayerSummary {
    pub records: usize,
    pub templates: usize,
    pub base_assets: usize,
    pub scenario_base: usize,
    pub deleted_base: usize,
    pub no_start_rule: usize,
    pub guids: usize,
}
