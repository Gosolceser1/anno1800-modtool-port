//! In-process replacements for the WatchDog XML queries used by the editors
//! (`SHOWOBJECTSBYXML` 43780–43793, `SHOWPRODUCER` 43794–43802,
//! `SHOWCOSUMENTS` 43803–43807, `SHOWRELATEDITEMS` 43757–43779 and
//! `$BTSHOWMYITEMS` 52051–52052).
//!
//! The legacy tool wrote `bin/WD.cmd`, ran the external WatchDog helper and
//! read `WD.result*` back through `QUICKLOAD("_lTemp")` / `QUICKLOAD("#_gTarget")`.
//! Producers and consumers come from the query of the search window
//! (`crate::related`), related items are looked up here:
//!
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
