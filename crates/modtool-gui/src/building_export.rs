//! Farm/Factory export outputs that follow the asset ModOp:
//! `OUTPUTPRODUCTIONCHAIN`, `OUTPUTPOOLLISTS` and `OUTPUTBUILDMENU`
//! (SAVEFACTORY7 53478–53495, SAVEFARM 54070–54080).
//!
//! This module only turns the editor model into the inputs of the
//! `modtool-features` generators; the XML itself is produced there.

use std::path::Path;

use modtool_features::buildmenu::{
    BuildMenuLayout, BuildMenuList, BuildMenuRow, InsertMode, NameTable, PoolListRow,
    ProductionChainExport, output_build_menu, output_pool_lists, output_production_chain,
};
use modtool_features::editors::{
    ChainSelection, FactoryIndex, RegionSet, TierRecipe, create_tiers, get_output,
};

use crate::building::{BuildingKind, BuildingModel};
use crate::texts::GameTexts;

/// Everything appended after the asset ModOp, except the triggers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BuildingOutputs {
    /// ModOp fragments in original order (chain, pool lists, build menu).
    pub xml: String,
    /// `$MENUSTRING` for `ModToolMenu`.
    pub menu_string: Option<String>,
    /// `$G_CURCHAIN`: GUID of the written production chain.
    pub chain_guid: Option<String>,
    /// The fourteen `$BTTIER*` values for `ModToolTiers`.
    pub tiers: Option<Vec<String>>,
    /// Non-fatal findings shown to the user.
    pub notes: Vec<String>,
}

/// Whether `SAVEFACTORY7` writes a production chain: any input product is set.
pub fn needs_production_chain(kind: BuildingKind, model: &BuildingModel) -> bool {
    kind == BuildingKind::Factory
        && model
            .inputs
            .iter()
            .any(|input| !input.guid.trim().is_empty())
}

/// Region and participant selection used by `GETOUTPUT`.
pub(crate) fn chain_selection(model: &BuildingModel) -> ChainSelection {
    ChainSelection {
        regions: RegionSet {
            moderate: model.regions[0],
            colony01: model.regions[1],
            arctic: model.regions[2],
            africa: model.regions[3],
        },
        participants: model.participant_index.unwrap_or(0),
    }
}

/// The fourteen `ModToolTiers` values (48791–48797): for each input the tier-1
/// building, then two groups of tier-2 building and its two tier-3 buildings.
fn tier_values(recipe: &TierRecipe, first_input_resolved: bool) -> Vec<String> {
    let mut values = vec!["0".to_owned(); 14];
    // A recipe with only the second input keeps its place in the second half.
    let offset = usize::from(!first_input_resolved);
    for (index, branch) in recipe.branches.iter().enumerate() {
        let base = (index + offset) * 7;
        if base >= values.len() {
            break;
        }
        values[base] = branch.building.clone();
        for (group, tier2) in branch.tier2.iter().take(2).enumerate() {
            let start = base + 1 + group * 3;
            values[start] = tier2.building.clone();
            for (slot, tier3) in tier2.tier3.iter().take(2).enumerate() {
                values[start + 1 + slot] = tier3.clone();
            }
        }
    }
    values
}

pub(crate) fn build_menu_list(rows: &[[String; 7]]) -> BuildMenuList {
    BuildMenuList {
        rows: rows
            .iter()
            .map(|row| BuildMenuRow {
                menu_name: row[0].clone(),
                position_label: row[1].clone(),
                object_name: row[2].clone(),
                menu_id: row[3].trim().to_owned(),
                position_id: row[4].trim().to_owned(),
                mode: InsertMode::from_flag(row[5].trim().parse().unwrap_or(0)),
                emergency_position: row[6].trim().parse().unwrap_or(1),
            })
            .collect(),
    }
}

/// Build the outputs for `model`. `res_dir` holds the shipped
/// `chain_add.xml` / `chain_replace.xml` templates and is only read.
///
/// `model.chain_guid` must already be the final chain GUID (different from the
/// object GUID) when [`needs_production_chain`] is true.
pub fn building_outputs(
    kind: BuildingKind,
    model: &BuildingModel,
    index: &FactoryIndex,
    res_dir: Option<&Path>,
    texts: &GameTexts,
) -> Result<BuildingOutputs, String> {
    let mut out = BuildingOutputs::default();
    let app_dir = res_dir.and_then(Path::parent).unwrap_or(Path::new(""));
    let layout = BuildMenuLayout::new(app_dir, app_dir.join("mods"));

    if needs_production_chain(kind, model) {
        let selection = chain_selection(model);
        let first = model.inputs[0].guid.trim();
        let second = model.inputs[1].guid.trim();
        let tiers = create_tiers(index, first, second, &selection);
        if tiers.overflow {
            out.notes.push(
                "The production chain is deeper than three levels; only three are written."
                    .to_owned(),
            );
        }
        for input in [first, second] {
            if !input.is_empty() && get_output(index, input, &selection).is_none() {
                out.notes.push(format!(
                    "No building produces {} ({input}); it is missing from the production chain.",
                    texts.text_for_id(input)
                ));
            }
        }
        let values = tier_values(
            &tiers.recipe,
            get_output(index, first, &selection).is_some(),
        );
        let names = NameTable::from_pairs(
            values
                .iter()
                .chain([&model.guid])
                .map(|guid| (guid.clone(), texts.text_for_id(guid))),
        );
        let icon = format!(
            "data/modgraphics/icons/icon_{}.png",
            modtool_features::buildmenu::clean_string(&model.name)
        );
        let outcome = output_production_chain(
            &layout,
            &ProductionChainExport {
                icon: &icon,
                object_guid: &model.guid,
                chain_guid: &model.chain_guid,
                tiers: &tiers.recipe.to_build_menu_tiers(),
            },
            &names,
            &mut || {
                Err(modtool_features::buildmenu::BuildMenuError::Invalid(
                    "production chain and building share a GUID".to_owned(),
                ))
            },
        )
        .map_err(|error| format!("production chain: {error}"))?;
        out.xml.push_str(outcome.modop_xml.trim());
        out.xml.push('\n');
        out.chain_guid = Some(outcome.chain_guid);
        out.tiers = Some(values);
    }

    let pools: Vec<PoolListRow> = model
        .effect_rows
        .iter()
        .map(|row| PoolListRow {
            name: row[0].clone(),
            guid: row[1].clone(),
        })
        .collect();
    if let Some(xml) = output_pool_lists(&pools, &model.guid) {
        out.xml.push_str(&xml);
    }

    let menu = output_build_menu(
        &build_menu_list(&model.build_menu_rows),
        &model.guid,
        out.chain_guid.as_deref(),
        0,
        &layout,
    )
    .map_err(|error| format!("build menu: {error}"))?;
    out.xml.push_str(&menu.xml);
    if !menu.menu_string.is_empty() {
        out.menu_string = Some(menu.menu_string);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use modtool_features::editors::{Tier1Branch, Tier2Branch};

    #[test]
    fn tier_values_keep_the_control_order() {
        let branch = |id: &str| Tier1Branch {
            building: id.to_owned(),
            tier2: vec![Tier2Branch {
                building: format!("{id}1"),
                tier3: vec![format!("{id}11"), format!("{id}12")],
                tier3_emitted: true,
            }],
            tier2_emitted: true,
        };
        let both = TierRecipe {
            branches: vec![branch("7"), branch("8")],
        };
        assert_eq!(
            tier_values(&both, true).join(";"),
            "7;71;711;712;0;0;0;8;81;811;812;0;0;0"
        );
        let second_only = TierRecipe {
            branches: vec![branch("8")],
        };
        assert_eq!(
            tier_values(&second_only, false).join(";"),
            "0;0;0;0;0;0;0;8;81;811;812;0;0;0"
        );
    }

    #[test]
    fn menu_rows_keep_mode_and_position() {
        let row = ["Menu", "after", "Farm", "25000", "1010262", "1", "4"].map(str::to_owned);
        let list = build_menu_list(&[row]);
        assert_eq!(list.rows[0].mode, InsertMode::After);
        assert_eq!(list.rows[0].emergency_position, 4);
    }
}
