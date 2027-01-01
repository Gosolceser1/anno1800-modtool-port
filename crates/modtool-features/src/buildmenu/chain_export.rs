//! Writes the production chain of a factory into its mod (OUTPUTPRODUCTIONCHAIN 54442).

use std::path::PathBuf;

use modtool_core::asset_xml::{Document, NodeId, NodeKind};
use modtool_core::path::safe_file_name;
use serde::Serialize;

use super::*;

/// One tier-2 building with up to two tier-3 inputs in a factory recipe
/// (`GOODSx[1]`/`GOODSx[4]` plus `GOODSx[2..3]`/`GOODSx[5..6]` in
/// `CREATETIERDATA`, 48597–48732).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Tier2Branch {
    /// Tier-2 building GUID.
    pub building: String,
    /// Tier-3 input building GUIDs (at most two are emitted).
    pub tier3: Vec<String>,
}

/// One tier-1 input of the factory output with up to two tier-2 branches
/// (`GOODSx[0]` / `GOODSx[1]` / `GOODSx[4]`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Tier1Branch {
    /// Tier-1 building GUID.
    pub building: String,
    /// Tier-2 branches (at most two are emitted).
    pub tier2: Vec<Tier2Branch>,
}

/// Recipe data read from the factory editor's tier buttons and rendered into
/// `<Tier1>` by `CREATETIERDATA` (48597–48732).  `OUTPUTPRODUCTIONCHAIN`
/// inserts it at the `@tiers` placeholder of `res/chain_add.xml` /
/// `res/chain_replace.xml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FactoryTierData {
    /// Up to two tier-1 branches (`GOODS1` / `GOODS2`).
    pub branches: Vec<Tier1Branch>,
}

pub(super) fn safe_comment_text(names: &NameTable, guid: &str) -> String {
    let mut text = names.text_for_id(guid);
    text = text.replace("--", "- -");
    if text.ends_with('-') {
        text.push(' ');
    }
    text
}

/// Render the `<Tier1>` element produced by `CREATETIERDATA($OUTFILE, ...)`
/// (48597–48732) for `tiers`.
///
/// The original wrote the tier XML line by line with `TEXTFORID` comments
/// (`<!-- name -->` before `<Building>` for tier 1/2, after `<Building>` for
/// tier 3); the port builds the same structure in the tolerant DOM and
/// serializes it.  Comment text is sanitized so `--` or a trailing `-` in an
/// asset name cannot produce malformed XML.
pub fn render_tier_data(
    tiers: &FactoryTierData,
    names: &NameTable,
) -> Result<String, BuildMenuError> {
    let mut doc = parse_text("<Tier1></Tier1>")?;
    let root = doc
        .root_element()
        .ok_or_else(|| BuildMenuError::Invalid("internal: missing Tier1 root".to_owned()))?;
    for branch in tiers.branches.iter().take(2) {
        let building = branch.building.trim();
        if building.is_empty() {
            continue;
        }
        let item = append_el(&mut doc, root, "Item")?;
        let comment = doc.new_comment(&safe_comment_text(names, building))?;
        doc.append_child(item, comment)?;
        append_el_text(&mut doc, item, "Building", building)?;
        let tier2_branches: Vec<&Tier2Branch> = branch
            .tier2
            .iter()
            .filter(|tier2| !tier2.building.trim().is_empty())
            .take(2)
            .collect();
        if tier2_branches.is_empty() {
            continue;
        }
        let tier2_node = append_el(&mut doc, item, "Tier2")?;
        for tier2 in tier2_branches {
            let tier2_building = tier2.building.trim();
            let tier2_item = append_el(&mut doc, tier2_node, "Item")?;
            let comment = doc.new_comment(&safe_comment_text(names, tier2_building))?;
            doc.append_child(tier2_item, comment)?;
            append_el_text(&mut doc, tier2_item, "Building", tier2_building)?;
            let tier3_buildings: Vec<&str> = tier2
                .tier3
                .iter()
                .map(|value| value.trim())
                .filter(|value| !value.is_empty())
                .take(2)
                .collect();
            if tier3_buildings.is_empty() {
                continue;
            }
            let tier3_node = append_el(&mut doc, tier2_item, "Tier3")?;
            for tier3 in tier3_buildings {
                let tier3_item = append_el(&mut doc, tier3_node, "Item")?;
                append_el_text(&mut doc, tier3_item, "Building", tier3)?;
                let comment = doc.new_comment(&safe_comment_text(names, tier3))?;
                doc.append_child(tier3_item, comment)?;
            }
        }
    }
    Ok(doc.to_string())
}

/// Input of [`output_production_chain`] (`OUTPUTPRODUCTIONCHAIN`, 54442–54473).
#[derive(Debug, Clone)]
pub struct ProductionChainExport<'a> {
    /// `$ICON`: icon filename written to `Standard/IconFilename`.
    pub icon: &'a str,
    /// `$GUID`: product/building GUID used for `ProductionChain/Building` and
    /// the PC wrapper name.
    pub object_guid: &'a str,
    /// `$T_GUID`: chain GUID (allocated by the caller; re-allocated via
    /// `allocate_guid` when it equals `object_guid`).
    pub chain_guid: &'a str,
    /// Tier data from the factory editor (`CREATETIERDATA`).
    pub tiers: &'a FactoryTierData,
}

/// Result of [`output_production_chain`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProductionChainOutcome {
    /// Final chain GUID (may have been re-allocated through `allocate_guid`).
    pub chain_guid: String,
    /// The `<ModOp>` XML text that the original writes to `$OUTFILE`.
    pub modop_xml: String,
    /// `EditorFiles/_tAll/<GUID> [ PC <label>_MOD].xml`.
    pub t_all_file: PathBuf,
    /// Template used: `chain_replace.xml` or `chain_add.xml`.
    pub template: &'static str,
}

pub(super) fn replace_chain_tokens(
    text: &str,
    export: &ProductionChainExport<'_>,
    chain_guid: &str,
) -> String {
    text.replace("@icon", export.icon)
        .replace("@building", export.object_guid.trim())
        .replace("@guid", chain_guid)
}

pub(super) fn substitute_chain_tokens(
    doc: &mut Document,
    node: NodeId,
    export: &ProductionChainExport<'_>,
    chain_guid: &str,
    tier_parent: &mut Option<NodeId>,
) -> Result<(), BuildMenuError> {
    if doc.node_kind(node) != Some(NodeKind::Element) {
        return Ok(());
    }
    let attrs: Vec<(String, String)> = doc
        .attrs(node)
        .iter()
        .map(|attr| (attr.name().to_owned(), attr.value().into_owned()))
        .collect();
    for (name, value) in attrs {
        if value.contains('@') {
            let replaced = replace_chain_tokens(&value, export, chain_guid);
            if replaced != value {
                doc.set_attr(node, &name, &replaced)?;
            }
        }
    }
    let children: Vec<NodeId> = doc.children(node).collect();
    for child in children {
        match doc.node_kind(child) {
            Some(NodeKind::Element) => {
                substitute_chain_tokens(doc, child, export, chain_guid, tier_parent)?;
            }
            Some(NodeKind::Text) => {
                let content = doc.text_content(child).unwrap_or_default();
                if content.trim() == "@tiers" {
                    if tier_parent.is_none() {
                        *tier_parent = Some(node);
                    }
                    doc.remove(child)?;
                } else if content.contains('@') {
                    let replaced = replace_chain_tokens(&content, export, chain_guid);
                    if replaced != content {
                        doc.set_text_content(child, &replaced)?;
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// `OUTPUTPRODUCTIONCHAIN($OUTFILE, $ICON, $GUID, $T_GUID)` (54442–54473).
///
/// Expands `res/chain_replace.xml` (final chain GUID below
/// `$G_BASEGUIDLOWEST`) or `res/chain_add.xml` (otherwise), replacing
/// `@icon`, `@building`, `@guid` and the `@tiers` placeholder, writes
/// `EditorFiles/_tAll/<chainGUID> [ PC <name>_MOD].xml`, and returns the
/// `<ModOp>` XML plus the final GUID for the caller's export stream.
///
/// * When `object_guid == chain_guid`, the original allocated a fresh GUID
///   only after choosing the template, which could emit `Replace` for a brand
///   new GUID.  The port calls `allocate_guid` first and selects the template
///   from the **final** GUID (fixed defect).
/// * The AutoIt line scanner is replaced by token substitution over the
///   tolerant DOM and a real `<Tier1>` element built from
///   [`FactoryTierData`]; `@tiers` is placed at the end of
///   `<ProductionChain>` after `<Building>`, matching the template position.
/// * The wrapper label from `TEXTFORID($GUID)` is sanitized for the file
///   system (fixed defect: raw names could contain illegal path characters).
pub fn output_production_chain(
    layout: &BuildMenuLayout,
    export: &ProductionChainExport<'_>,
    names: &NameTable,
    allocate_guid: &mut dyn FnMut() -> Result<String, BuildMenuError>,
) -> Result<ProductionChainOutcome, BuildMenuError> {
    let object_guid = validate_token(export.object_guid, "product GUID")?;
    let mut chain_guid = validate_token(export.chain_guid, "chain GUID")?;
    if chain_guid == object_guid {
        chain_guid = validate_token(&allocate_guid()?, "allocated chain GUID")?;
    }
    let template_name = if guid_number(&chain_guid) < u64::from(layout.base_guid_lowest) {
        "chain_replace.xml"
    } else {
        "chain_add.xml"
    };
    let template_path = layout.res_dir().join(template_name);
    if !template_path.exists() {
        return Err(BuildMenuError::Missing(format!(
            "production chain template {}",
            template_path.display()
        )));
    }
    let template_text = read_text_lossy(&template_path)?;
    // The templates are a single <ModOp> root; parse the tolerant DOM.
    let mut template_doc = parse_text(&template_text)?;
    let template_root = template_doc.root_element().ok_or_else(|| {
        BuildMenuError::Invalid(format!(
            "production chain template {} has no root element",
            template_path.display()
        ))
    })?;
    if template_doc.name(template_root) != Some("ModOp") {
        return Err(BuildMenuError::Invalid(format!(
            "production chain template {} must contain a <ModOp> root, found <{}>",
            template_path.display(),
            template_doc.name(template_root).unwrap_or("?")
        )));
    }
    // A template that spells its type another way still gives the documented spelling.
    let written = template_doc.attr(template_root, "Type");
    if let Some(name) = written
        .as_deref()
        .and_then(modtool_core::modop_type::canonical)
        .filter(|name| Some(*name) != written.as_deref())
    {
        template_doc.set_attr(template_root, "Type", name)?;
    }
    let mut tier_parent = None;
    substitute_chain_tokens(
        &mut template_doc,
        template_root,
        export,
        &chain_guid,
        &mut tier_parent,
    )?;
    let tier_xml = render_tier_data(export.tiers, names)?;
    let tier_doc = parse_text(&tier_xml)?;
    let tier_root = tier_doc
        .root_element()
        .ok_or_else(|| BuildMenuError::Invalid("internal: Tier1 root missing".to_owned()))?;
    let parent = match tier_parent {
        Some(parent) => parent,
        None => {
            // Templates are expected to contain @tiers; if a custom template
            // lacks it, append the tier tree to the ProductionChain element.
            let fallback = template_doc
                .descendants_named(template_doc.root(), "ProductionChain")
                .next();
            match fallback {
                Some(node) => node,
                None => {
                    return Err(BuildMenuError::Invalid(
                        "production chain template has neither @tiers nor a <ProductionChain> element"
                            .to_owned(),
                    ));
                }
            }
        }
    };
    if template_doc.node_kind(parent) != Some(NodeKind::Element) {
        return Err(BuildMenuError::Invalid(
            "production chain template @tiers parent is not an element".to_owned(),
        ));
    }
    if !export.tiers.branches.is_empty() {
        let imported = import_subtree(&tier_doc, tier_root, &mut template_doc)?;
        template_doc.append_child(parent, imported)?;
    }
    let modop_xml = template_doc.to_string();
    let label_source = names.text_for_id(&object_guid);
    let label = safe_file_name(&label_source, &object_guid);
    let file_name = format!("{chain_guid} [ PC {label}_MOD].xml");
    let t_all_file = layout.t_all_dir().join(&file_name);
    let wrapped = format!("<ModOps>\n{modop_xml}\n</ModOps>\n");
    write_text_file(&t_all_file, &wrapped)?;
    Ok(ProductionChainOutcome {
        chain_guid,
        modop_xml,
        t_all_file,
        template: template_name,
    })
}
