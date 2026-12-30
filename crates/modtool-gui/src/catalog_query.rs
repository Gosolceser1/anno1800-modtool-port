//! In-process replacements for the WatchDog XML queries used by the editors
//! (`SHOWOBJECTSBYXML` 43780–43793, `SHOWPRODUCER` 43794–43802,
//! `SHOWCOSUMENTS` 43803–43807, `SHOWRELATEDITEMS` 43757–43779 and
//! `$BTSHOWMYITEMS` 52051–52052).
//!
//! The legacy tool wrote `bin/WD.cmd`, ran the external WatchDog helper and
//! read `WD.result*` back through `QUICKLOAD("_lTemp")` / `QUICKLOAD("#_gTarget")`.
//! The same queries are plain DOM searches over the loaded catalog, so they
//! run in-process here:
//!
//! * `SHOWPRODUCER` — non-abstract: assets whose `Values//FactoryOutputs/*/Product`
//!   equals the current GUID; abstract (`$CISABSTRACT`): assets whose
//!   `Values//PublicServiceOutputs` subtree contains the GUID.
//! * `SHOWCOSUMENTS` — assets whose `Values//FactoryInputs/*/Product` equals
//!   the current GUID.
//! * `SHOWRELATEDITEMS` / `$BTSHOWMYITEMS` — [`find_related_items`]:
//!   effect lists (`ItemEffectTargetPool`) whose `EffectTargetGUIDs/Item/GUID`
//!   contains the target, plus item assets (templates in [`ITEM_TEMPLATES`])
//!   whose `Values/ItemEffect/EffectTargets/Item/GUID` matches a target
//!   (direct, `WD.result2` / `_gTargetDirect`) or a matched effect list
//!   (indirect, `WD.result1` / `_gTargetViaList`); [`RelatedItemsReport`] also
//!   renders the WatchDog `GUID [Name].xml` file names ([`related_item_filename`]).
//!
//! Results are returned as asset GUIDs in catalog order (de-duplicated) for
//! the editor to show in the native picker (`picker_support::pick_guids`).

use modtool_core::asset_xml::{Document, NodeId};

use crate::loader::LoadedCatalog;
use crate::texts::GameTexts;

fn child_matches(document: &Document, node: NodeId, segments: &[&str], expected: &str) -> bool {
    let Some((first, rest)) = segments.split_first() else {
        return document
            .text_content(node)
            .is_some_and(|text| text.trim() == expected);
    };
    for child in document.child_elements(node) {
        let Some(name) = document.name(child) else {
            continue;
        };
        if (*first == "*" || name == *first) && child_matches(document, child, rest, expected) {
            return true;
        }
    }
    false
}

fn descendant_matches(
    document: &Document,
    node: NodeId,
    name: &str,
    rest: &[&str],
    expected: &str,
) -> bool {
    for child in document.child_elements(node) {
        let Some(child_name) = document.name(child) else {
            continue;
        };
        if child_name == name && child_matches(document, child, rest, expected) {
            return true;
        }
        if descendant_matches(document, child, name, rest, expected) {
            return true;
        }
    }
    false
}

fn subtree_contains(document: &Document, node: NodeId, expected: &str) -> bool {
    if document
        .text_content(node)
        .is_some_and(|text| text.trim() == expected)
    {
        return true;
    }
    document
        .child_elements(node)
        .any(|child| subtree_contains(document, child, expected))
}

fn find_descendant_subtrees(document: &Document, node: NodeId, name: &str, expected: &str) -> bool {
    for child in document.child_elements(node) {
        let Some(child_name) = document.name(child) else {
            continue;
        };
        if child_name == name && subtree_contains(document, child, expected) {
            return true;
        }
        if find_descendant_subtrees(document, child, name, expected) {
            return true;
        }
    }
    false
}

/// Collect asset GUIDs (catalog order, de-duplicated) for which
/// `predicate(document, asset_node)` is true.
fn collect_assets<F>(loaded: &LoadedCatalog, mut predicate: F) -> Vec<String>
where
    F: FnMut(&Document, NodeId) -> bool,
{
    let document = &loaded.document;
    let mut out: Vec<String> = Vec::new();
    for (index, asset) in loaded.catalog.assets.iter().enumerate() {
        let Some(root) = loaded.index.node_for_record(index, asset) else {
            continue;
        };
        if predicate(document, root) && !out.iter().any(|guid| guid == &asset.guid) {
            out.push(asset.guid.clone());
        }
    }
    out
}

/// Assets with a node named `first` anywhere below the `<Asset>` root whose
/// relative child path `rest` (`*` = any element) ends in text `expected`.
pub fn assets_with_descendant_path(
    loaded: &LoadedCatalog,
    first: &str,
    rest: &[&str],
    expected: &str,
) -> Vec<String> {
    let expected = expected.trim();
    if expected.is_empty() || first.is_empty() {
        return Vec::new();
    }
    collect_assets(loaded, |document, root| {
        descendant_matches(document, root, first, rest, expected)
    })
}

/// Assets with a descendant element named `name` whose subtree contains the
/// text `expected`.
pub fn assets_with_descendant_value(
    loaded: &LoadedCatalog,
    name: &str,
    expected: &str,
) -> Vec<String> {
    let expected = expected.trim();
    if expected.is_empty() || name.is_empty() {
        return Vec::new();
    }
    collect_assets(loaded, |document, root| {
        find_descendant_subtrees(document, root, name, expected)
    })
}

/// `SHOWPRODUCER` (43794–43802): producers of `asset_guid`.
///
/// Non-abstract products: assets with `FactoryOutputs/*/Product = guid`
/// (anywhere under `<Asset>`; the legacy query is `Values//FactoryOutputs/*/Product`).
/// Abstract products (`$CISABSTRACT` checked): assets whose
/// `PublicServiceOutputs` subtree contains the GUID.
pub fn show_producer(loaded: &LoadedCatalog, asset_guid: &str, is_abstract: bool) -> Vec<String> {
    let guid = asset_guid.trim();
    if guid.is_empty() {
        return Vec::new();
    }
    if is_abstract {
        assets_with_descendant_value(loaded, "PublicServiceOutputs", guid)
    } else {
        assets_with_descendant_path(loaded, "FactoryOutputs", &["*", "Product"], guid)
    }
}

/// `SHOWCOSUMENTS` (43803–43807): consumers of `asset_guid` — assets with
/// `FactoryInputs/*/Product = guid`.
pub fn show_consumers(loaded: &LoadedCatalog, asset_guid: &str) -> Vec<String> {
    let guid = asset_guid.trim();
    if guid.is_empty() {
        return Vec::new();
    }
    assets_with_descendant_path(loaded, "FactoryInputs", &["*", "Product"], guid)
}

// ---------------------------------------------------------------------------
// SHOWRELATEDITEMS / $BTSHOWMYITEMS (43757–43779, 52051–52052)
// ---------------------------------------------------------------------------

/// Item templates searched by WatchDog's `find_items_by_target` (`G_ALL_ITEMS`).
pub const ITEM_TEMPLATES: &[&str] = &[
    "GuildhouseItem",
    "HarborOfficeItem",
    "ShipSpecialist",
    "TownhallItem",
    "VehicleItem",
    "CultureItem",
    "QuestItem",
    "ItemSpecialAction",
];

/// Effect-list asset template (`EFFECTLISTTOARRAY`, `ItemEffectTargetPool`).
pub const EFFECT_LIST_TEMPLATE: &str = "ItemEffectTargetPool";

/// In-process replacement for `SHOWRELATEDITEMS` / `$BTSHOWMYITEMS`
/// (AutoIt 43757–43779, 52051–52052) backed by WatchDog's
/// `find_items_by_target` (C# 551–594 / `modtool-tools::watchdog`):
///
/// 1. Effect lists (`ItemEffectTargetPool` assets) whose
///    `EffectTargetGUIDs/Item/GUID` contains any target GUID — the legacy
///    `FindByTarget` scan of `_lEffects`.
/// 2. Item assets (templates in [`ITEM_TEMPLATES`]) whose
///    `Values/ItemEffect/EffectTargets/Item/GUID` equals a target GUID
///    (**direct**, `WD.result2` → `_gTargetDirect`) or equals an effect list
///    GUID from step 1 (**indirect**, `WD.result1` → `_gTargetViaList`).
///    Per effect GUID in document order, direct wins over indirect and the
///    first match classifies the item (WatchDog loop order preserved).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RelatedItemsReport {
    /// Effect-list GUIDs (`_lEffects` file prefixes in the WatchDog layout).
    pub effect_lists: Vec<String>,
    /// Directly matching item GUIDs (`WD.result2`, `_gTargetDirect`).
    pub direct: Vec<String>,
    /// Indirectly matching item GUIDs (`WD.result1`, `_gTargetViaList`).
    pub indirect: Vec<String>,
}

impl RelatedItemsReport {
    /// `WD.result2` file names (`GUID [TEXTFORID].xml`, `"name"` fallback).
    pub fn direct_filenames(&self, texts: &GameTexts) -> Vec<String> {
        self.direct
            .iter()
            .map(|guid| related_item_filename(guid, texts))
            .collect()
    }

    /// `WD.result1` file names (`GUID [TEXTFORID].xml`, `"name"` fallback).
    pub fn indirect_filenames(&self, texts: &GameTexts) -> Vec<String> {
        self.indirect
            .iter()
            .map(|guid| related_item_filename(guid, texts))
            .collect()
    }

    /// `_gTargetMODs` list: AutoIt `_ARRAYCONCATENATE(ARR2, ARR1)` merges the
    /// direct list (`WD.result2`) before the indirect list (`WD.result1`),
    /// de-duplicated.
    pub fn merged_guids(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for guid in self.direct.iter().chain(self.indirect.iter()) {
            if !out.contains(guid) {
                out.push(guid.clone());
            }
        }
        out
    }

    /// True when no effect list or item matched.
    pub fn is_empty(&self) -> bool {
        self.effect_lists.is_empty() && self.direct.is_empty() && self.indirect.is_empty()
    }
}

/// WatchDog `match_filename` (C# `CreateResult` / `find_items_by_target`):
/// `GUID [translated name].xml` with the port's fixed `"name"` fallback for
/// untranslated GUIDs (C# produced `GUID [].xml`).
pub fn related_item_filename(guid: &str, texts: &GameTexts) -> String {
    let guid = guid.trim();
    let name = if texts.contains(guid) {
        let text = texts.text_for_id(guid);
        if text.trim().is_empty() {
            "name".to_owned()
        } else {
            text
        }
    } else {
        "name".to_owned()
    };
    format!("{guid} [{name}].xml")
}

fn child_nodes_named(document: &Document, node: NodeId, name: &str) -> Vec<NodeId> {
    let mut out = Vec::new();
    for child in document.child_elements(node) {
        if document
            .name(child)
            .is_some_and(|child_name| child_name == name)
        {
            out.push(child);
        }
    }
    out
}

/// Follow a relative child-element path (`*` is not supported here; repeated
/// segment names such as `Item/GUID` iterate every matching child) and collect
/// trimmed text of the leaves in document order.
fn collect_path_texts(document: &Document, node: NodeId, segments: &[&str], out: &mut Vec<String>) {
    let Some((first, rest)) = segments.split_first() else {
        if let Some(text) = document.text_content(node) {
            let text = text.trim();
            if !text.is_empty() {
                out.push(text.to_owned());
            }
        }
        return;
    };
    for child in child_nodes_named(document, node, first) {
        collect_path_texts(document, child, rest, out);
    }
}

fn descendant_nodes_named(document: &Document, node: NodeId, name: &str, out: &mut Vec<NodeId>) {
    for child in document.child_elements(node) {
        if document
            .name(child)
            .is_some_and(|child_name| child_name == name)
        {
            out.push(child);
        }
        descendant_nodes_named(document, child, name, out);
    }
}

/// `SHOWRELATEDITEMS` / `$BTSHOWMYITEMS` in-process query (see
/// [`RelatedItemsReport`]). Returns empty lists for empty targets.
pub fn find_related_items(loaded: &LoadedCatalog, targets: &[String]) -> RelatedItemsReport {
    let document = &loaded.document;
    let mut target_set: Vec<&str> = Vec::new();
    for target in targets {
        let target = target.trim();
        if !target.is_empty() && !target_set.contains(&target) {
            target_set.push(target);
        }
    }
    if target_set.is_empty() {
        return RelatedItemsReport::default();
    }

    let mut report = RelatedItemsReport::default();
    // 1. Effect lists (legacy FindByTarget over `_lEffects/*.xml`).
    for (index, asset) in loaded.catalog.assets.iter().enumerate() {
        let is_effect_list = asset.template == EFFECT_LIST_TEMPLATE
            || (asset.template.is_empty() && asset.effective_template == EFFECT_LIST_TEMPLATE);
        if !is_effect_list {
            continue;
        }
        let Some(root) = loaded.index.node_for_record(index, asset) else {
            continue;
        };
        let mut pools = Vec::new();
        descendant_nodes_named(document, root, "EffectTargetGUIDs", &mut pools);
        let mut matched = false;
        for pool in pools {
            let mut guids = Vec::new();
            collect_path_texts(document, pool, &["Item", "GUID"], &mut guids);
            if guids.iter().any(|guid| target_set.contains(&guid.as_str())) {
                matched = true;
                break;
            }
        }
        if matched && !report.effect_lists.contains(&asset.guid) {
            report.effect_lists.push(asset.guid.clone());
        }
    }

    let mut lookup: Vec<&str> = target_set.clone();
    for effect_list in &report.effect_lists {
        lookup.push(effect_list.as_str());
    }

    // 2. Items (legacy getNodeList("Template", G_ALL_ITEMS)).
    for (index, asset) in loaded.catalog.assets.iter().enumerate() {
        let template = if asset.template.is_empty() {
            asset.effective_template.as_str()
        } else {
            asset.template.as_str()
        };
        if !ITEM_TEMPLATES.contains(&template) {
            continue;
        }
        let Some(root) = loaded.index.node_for_record(index, asset) else {
            continue;
        };
        let mut guid_values = Vec::new();
        collect_path_texts(
            document,
            root,
            &["Values", "Standard", "GUID"],
            &mut guid_values,
        );
        let Some(guid) = guid_values.into_iter().next() else {
            continue;
        };
        let mut effect_guids = Vec::new();
        collect_path_texts(
            document,
            root,
            &["Values", "ItemEffect", "EffectTargets", "Item", "GUID"],
            &mut effect_guids,
        );
        for effect_guid in effect_guids {
            if target_set.contains(&effect_guid.as_str()) {
                if !report.direct.contains(&guid) {
                    report.direct.push(guid.clone());
                }
                break;
            }
            if lookup.contains(&effect_guid.as_str()) {
                if !report.indirect.contains(&guid) {
                    report.indirect.push(guid.clone());
                }
                break;
            }
        }
    }
    report
}
