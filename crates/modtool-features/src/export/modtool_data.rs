//! The `<ModTool>` block (`SAVEMODTOOLDATA`).

use super::*;

/// Editor round-trip state written by `SAVEMODTOOLDATA` (48733–48851) as a
/// `<ModTool>` child of the first `<ModOp>/<Asset>`.
///
/// Each field is written only in the editor mode the original used:
///
/// | Field | Element | Mode |
/// |---|---|---|
/// | `version` | `ModToolVersion` | all (when non-empty) |
/// | `menu_string` | `ModToolMenu` | all non-vehicle (`$MENUSTRING`); vehicle uses the shipyard string |
/// | `trigger_state` | `ModToolTrigger` | all (`GETTRIGGERS()` + eight fields) |
/// | `regions` | `ModToolRegions` | all (when non-empty) |
/// | `author` | `ModToolAuthor` | all (always written) |
/// | `product_lists` | `ModToolProductList` | Product |
/// | `tiers` | `ModToolTiers` | Factory (always written) |
/// | `production_chain` | `ModToolProductionChain` | Factory (always written) |
/// | `effect_lists` | `ModToolEffectList` | Farm, Factory, Public |
/// | `item_harbour_activity` | `ModToolItemHarbourActivity` | Item |
/// | `item_origins` | `ModToolItemOrigin` | Item |
/// | `item_craftable` | `ModToolItemCraftable` | Item (always written) |
#[derive(Debug, Clone, Default)]
pub struct ModToolData {
    /// `ModToolVersion` (`$G_VERSION`).
    pub version: Option<String>,
    /// `ModToolMenu` (`$MENUSTRING` from `OUTPUTBUILDMENU`, or `$YARDSTRING`).
    pub menu_string: Option<String>,
    /// `ModToolTrigger`: radio line + eight fields.  `None` uses the default
    /// always-true state, which is still written as `1;;;;;;;`.
    pub trigger_state: Option<TriggerState>,
    /// `ModToolRegions` (`GETREGIONSTRING()`).
    pub regions: Option<String>,
    /// `ModToolAuthor`; `None` uses the layout author.
    pub author: Option<String>,
    /// `(list GUID, position column)` pairs for `ModToolProductList`.
    pub product_lists: Vec<(String, String)>,
    /// First-column target list GUIDs for `ModToolEffectList`.
    pub effect_lists: Vec<String>,
    /// Fourteen factory tier values for `ModToolTiers` (`None` writes fourteen
    /// `0`s, the original default of the empty tier controls).
    pub tiers: Option<Vec<String>>,
    /// `ModToolProductionChain`; `None` uses the chain GUID or object GUID.
    pub production_chain: Option<String>,
    /// Passive-trade GUIDs for `ModToolItemHarbourActivity`.
    pub item_harbour_activity: Vec<String>,
    /// `(origin list GUID, weight)` pairs for `ModToolItemOrigin`.
    pub item_origins: Vec<(String, String)>,
    /// `(treasure map, Arctic)` flags for `ModToolItemCraftable`.
    pub item_craftable: Option<(bool, bool)>,
}

/// Number of `$BTTIER*` controls read by `SAVEMODTOOLDATA` (48734–48797).
pub const FACTORY_TIER_FIELDS: usize = 14;

pub(super) fn push_modtool_element(lines: &mut Vec<String>, name: &str, value: &str) {
    lines.push(format!("    <{name}>{}</{name}>", escape_xml_text(value)));
}

/// Render the `<ModTool>` element as XML text (the DOM structure created by
/// `SAVEMODTOOLDATA`, 48744–48849).
///
/// The original wrote the author unconditionally and the other elements only
/// when their value was non-empty or their editor mode was active; the same
/// rules are applied here (a factory without `tiers` gets the original
/// fourteen-zero default, an item without `item_craftable` gets `0;0`).
pub fn modtool_xml(editor: LegacyEditor, data: &ModToolData, default_author: &str) -> String {
    let mut lines = vec!["<ModTool>".to_owned()];
    if let Some(version) = data.version.as_deref().filter(|value| !value.is_empty()) {
        push_modtool_element(&mut lines, "ModToolVersion", version);
    }
    if let Some(menu) = data
        .menu_string
        .as_deref()
        .filter(|value| !value.is_empty())
    {
        push_modtool_element(&mut lines, "ModToolMenu", menu);
    }
    let state = data.trigger_state.unwrap_or_default();
    push_modtool_element(
        &mut lines,
        "ModToolTrigger",
        &triggers::modtool_trigger_string(&state),
    );
    if let Some(regions) = data.regions.as_deref().filter(|value| !value.is_empty()) {
        push_modtool_element(&mut lines, "ModToolRegions", regions);
    }
    let author = data.author.as_deref().unwrap_or(default_author);
    push_modtool_element(&mut lines, "ModToolAuthor", author);
    match editor {
        LegacyEditor::Product => {
            if !data.product_lists.is_empty() {
                let mut value = String::new();
                for (list, position) in &data.product_lists {
                    value.push_str(list);
                    value.push(';');
                    value.push_str(position);
                    value.push(';');
                }
                let value = value.strip_suffix(';').unwrap_or(&value);
                push_modtool_element(&mut lines, "ModToolProductList", value);
            }
        }
        LegacyEditor::Factory => {
            let tiers = data
                .tiers
                .clone()
                .unwrap_or_else(|| vec!["0".to_owned(); FACTORY_TIER_FIELDS]);
            let normalized: Vec<String> = tiers
                .iter()
                .map(|value| {
                    if value.is_empty() {
                        "0".to_owned()
                    } else {
                        value.clone()
                    }
                })
                .collect();
            push_modtool_element(&mut lines, "ModToolTiers", &normalized.join(";"));
            if let Some(chain) = data
                .production_chain
                .as_deref()
                .filter(|value| !value.is_empty())
            {
                push_modtool_element(&mut lines, "ModToolProductionChain", chain);
            }
            if !data.effect_lists.is_empty() {
                push_modtool_element(
                    &mut lines,
                    "ModToolEffectList",
                    &data.effect_lists.join(";"),
                );
            }
        }
        LegacyEditor::Farm | LegacyEditor::Public => {
            if !data.effect_lists.is_empty() {
                push_modtool_element(
                    &mut lines,
                    "ModToolEffectList",
                    &data.effect_lists.join(";"),
                );
            }
        }
        LegacyEditor::Item => {
            if !data.item_harbour_activity.is_empty() {
                push_modtool_element(
                    &mut lines,
                    "ModToolItemHarbourActivity",
                    &data.item_harbour_activity.join(";"),
                );
            }
            if !data.item_origins.is_empty() {
                let mut value = String::new();
                for (origin, weight) in &data.item_origins {
                    value.push_str(origin);
                    value.push(';');
                    value.push_str(weight);
                    value.push(';');
                }
                let value = value.strip_suffix(';').unwrap_or(&value);
                push_modtool_element(&mut lines, "ModToolItemOrigin", value);
            }
            let (treasure, arctic) = data.item_craftable.unwrap_or((false, false));
            push_modtool_element(
                &mut lines,
                "ModToolItemCraftable",
                &format!("{};{}", u8::from(treasure), u8::from(arctic)),
            );
        }
        LegacyEditor::Vehicle => {}
    }
    lines.push("</ModTool>".to_owned());
    lines.join("\n")
}

pub(super) fn apply_modtool_data(
    document: &mut Document,
    editor: LegacyEditor,
    data: &ModToolData,
    default_author: &str,
) -> Result<(), ExportError> {
    let root = root_named(document, "ModOps")?;
    let first_modop = document
        .child_elements(root)
        .find(|&child| document.name(child) == Some("ModOp"))
        .ok_or_else(|| {
            ExportError::InvalidInput("save XML has no <ModOp> for the ModTool block".to_owned())
        })?;
    let asset = document.child(first_modop, "Asset").ok_or_else(|| {
        ExportError::InvalidInput("first <ModOp> has no <Asset> for the ModTool block".to_owned())
    })?;
    let existing: Vec<NodeId> = document.children_named(asset, "ModTool").collect();
    for node in existing {
        remove_node_with_indent(document, node)?;
    }
    let xml = modtool_xml(editor, data, default_author);
    let fragment = Document::parse(&xml)?;
    let fragment_root = fragment.root_element().ok_or_else(|| {
        ExportError::InvalidInput("internal: ModTool fragment has no root".to_owned())
    })?;
    let imported = import_node(&fragment, fragment_root, document)?
        .ok_or_else(|| ExportError::InvalidInput("internal: ModTool import failed".to_owned()))?;
    shift_indent(document, imported, "  ")?;
    append_child_pretty(document, asset, imported, "  ")?;
    Ok(())
}

/// `SAVEMODTOOLDATA($OUTFILE, $MENUSTRING)` (48733–48851) on XML text: replace
/// (or create) the `<ModTool>` child of the first `<ModOp>/<Asset>` and return
/// the updated document.
///
/// The original read the editor controls, wrote `ModToolVersion`, `ModToolMenu`
/// (when non-empty), `ModToolTrigger`, `ModToolRegions` (when non-empty),
/// `ModToolAuthor` and the mode-specific elements, then beautified the file.
/// The port mirrors those rules in [`modtool_xml`]; the file is not touched,
/// the caller writes the returned text (or lets [`build_mod`] do it).
pub fn write_modtool_data(
    assets_xml: &str,
    editor: LegacyEditor,
    data: &ModToolData,
    default_author: &str,
) -> Result<String, ExportError> {
    let mut document = Document::parse(assets_xml)?;
    apply_modtool_data(&mut document, editor, data, default_author)?;
    Ok(normalize_xml_declaration_utf8(&document.to_string()))
}
