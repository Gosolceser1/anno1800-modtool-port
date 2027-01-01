//! The mod document of the Farm and Factory editors (`SAVEFARM` 54004,
//! `SAVEFACTORY7` 53413): the changed asset and everything that follows it,
//! except the triggers.

use modtool_anno::splitter::serialize_asset_xml;
use modtool_core::asset_xml::Document;
use modtool_features::buildmenu::{
    BuildMenuError, BuildMenuLayout, BuildMenuList, BuildMenuRow, FactoryTierData, InsertMode,
    NameTable, PoolListRow, ProductionChainExport, Tier1Branch, Tier2Branch, clean_string,
    output_build_menu, output_pool_lists, output_production_chain, output_removed_menu_rows,
};
use modtool_features::editors::{
    ChainSelection, FactoryIndex, RegionSet, autoit_int, copy_sound_emitter, create_tiers,
    get_output,
};

use super::{BuildingKind, BuildingModel, boost_item};
use crate::data::guid_allocator::MOD_GUID_BASE;
use crate::data::loader::LoadedCatalog;
use crate::data::texts::GameTexts;
use crate::editors::editor_tools::asset_copy;

/// Everything appended after the asset ModOp, except the triggers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BuildingOutputs {
    /// ModOps in original order (chain, pool lists, build menu).
    pub xml: String,
    /// `$MENUSTRING` for `ModToolMenu`.
    pub menu_string: Option<String>,
    /// `$G_CURCHAIN`: GUID of the written production chain.
    pub chain_guid: Option<String>,
}

/// Whether `SAVEFACTORY7` writes a production chain: any input product is set.
pub fn needs_production_chain(kind: BuildingKind, model: &BuildingModel) -> bool {
    kind == BuildingKind::Factory && model.inputs.iter().any(|input| !input.guid.is_empty())
}

impl BuildingModel {
    /// Whether saving writes a production chain. An unchanged factory of the
    /// game keeps the chain it has; the original replaces it (53478-53495,
    /// 54442-54473).
    pub fn writes_production_chain(&self, kind: BuildingKind) -> bool {
        if !needs_production_chain(kind, self) {
            return false;
        }
        if is_own(&self.guid) || self.cloned {
            return true;
        }
        if self.persisted_chain {
            return true;
        }
        let Some(base) = &self.chain_baseline else {
            return true;
        };
        let needs_chain = self
            .inputs
            .iter()
            .any(|input| !input.guid.trim().is_empty());
        let unchanged = self.guid == base.guid
            && self.output.guid == base.output_guid
            && self.inputs[0].guid.trim() == base.inputs[0]
            && self.inputs[1].guid.trim() == base.inputs[1]
            && self.tiers == base.tiers
            && needs_chain == base.needs_chain;
        if !unchanged {
            return true;
        }
        if base.had_chain {
            return self.chain_guid != base.chain_guid;
        }
        self.chain_guid != base.chain_guid
            && (base.provisional_chain_guid.is_empty()
                || self.chain_guid != base.provisional_chain_guid)
    }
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

/// `CREATETIERS` (49040): the buildings of the production chain in the order
/// of [`BuildingModel::tiers`]. Each input has seven places.
pub fn chain_tiers(
    index: &FactoryIndex,
    inputs: [&str; 2],
    selection: &ChainSelection,
) -> [String; 14] {
    let mut tiers: [String; 14] = Default::default();
    for (input, places) in inputs.iter().zip(tiers.chunks_mut(7)) {
        // Without a producer the button shows the input itself, which is not
        // part of the chain.
        if get_output(index, input, selection).is_none() {
            continue;
        }
        let outcome = create_tiers(index, input, "", selection);
        let Some(branch) = outcome.recipe.branches.into_iter().next() else {
            continue;
        };
        places[0] = branch.building;
        for (tier2, group) in branch.tier2.into_iter().zip(places[1..].chunks_mut(3)) {
            group[0] = tier2.building;
            for (building, place) in tier2.tier3.into_iter().zip(&mut group[1..]) {
                *place = building;
            }
        }
    }
    tiers
}

/// `CREATETIERDATA` (48597)
fn tier_data(tiers: &[String; 14]) -> FactoryTierData {
    let branch = |places: &[String]| Tier1Branch {
        building: places[0].clone(),
        tier2: places[1..]
            .chunks(3)
            .map(|group| Tier2Branch {
                building: group[0].clone(),
                tier3: group[1..].to_vec(),
            })
            .collect(),
    };
    FactoryTierData {
        branches: tiers
            .chunks(7)
            .filter(|places| !places[0].is_empty())
            .map(branch)
            .collect(),
    }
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

/// Production chain (Factory), target pools and build menu entries of `model`.
///
/// `model.chain_guid` must already be the final chain GUID (different from the
/// object GUID) when [`needs_production_chain`] is true.
pub fn building_outputs(
    kind: BuildingKind,
    model: &BuildingModel,
    layout: &BuildMenuLayout,
    texts: &GameTexts,
) -> Result<BuildingOutputs, String> {
    let mut out = BuildingOutputs::default();
    let write_chain = model.writes_production_chain(kind);
    if write_chain {
        let names = NameTable::from_pairs(
            model
                .tiers
                .iter()
                .chain([&model.guid])
                .map(|guid| (guid.clone(), texts.text_for_id(guid))),
        );
        let outcome = output_production_chain(
            layout,
            &ProductionChainExport {
                icon: &format!(
                    "data/modgraphics/icons/icon_{}.png",
                    clean_string(&model.name)
                ),
                object_guid: &model.guid,
                chain_guid: &model.chain_guid,
                tiers: &tier_data(&model.tiers),
            },
            &names,
            &mut || {
                Err(BuildMenuError::Invalid(
                    "production chain and building share a GUID".to_owned(),
                ))
            },
        )
        .map_err(|error| format!("production chain: {error}"))?;
        out.xml.push_str(outcome.modop_xml.trim());
        out.xml.push('\n');
        out.chain_guid = Some(outcome.chain_guid);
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

    let menu_chain = if write_chain {
        out.chain_guid.as_deref()
    } else if needs_production_chain(kind, model) {
        Some(model.chain_guid.as_str())
    } else {
        None
    };
    let mut removed_menus: Vec<(&str, &str)> = Vec::new();
    let menu_rows: Vec<[String; 7]> = if kind == BuildingKind::Factory
        && !model.cloned
        && !is_own(&model.guid)
        && let Some(base) = &model.menu_baseline
        && model.guid == base.guid
        && model.chain_guid == base.chain_guid
    {
        // A baseline row's column 4 is the factory's entry in that menu: its
        // ProductionChain GUID, or its own GUID when it has no chain
        // (MENUSUSING / GETPRODCHAIN 47590-47601, 51020-51029).
        for known in &base.rows {
            let menu = known[3].trim();
            if !model
                .build_menu_rows
                .iter()
                .any(|row| row[3].trim() == menu)
            {
                removed_menus.push((menu, known[4].trim()));
            }
        }
        model
            .build_menu_rows
            .iter()
            .filter(|row| {
                !base.rows.iter().any(|known| {
                    row[3..]
                        .iter()
                        .zip(&known[3..])
                        .all(|(left, right)| left.trim() == right.trim())
                })
            })
            .cloned()
            .collect()
    } else {
        model.build_menu_rows.clone()
    };
    let menu = output_build_menu(
        &build_menu_list(&menu_rows),
        &model.guid,
        menu_chain,
        layout,
    )
    .map_err(|error| format!("build menu: {error}"))?;
    out.xml.push_str(&menu.xml);
    if !removed_menus.is_empty() {
        out.xml.push_str(
            &output_removed_menu_rows(&removed_menus)
                .map_err(|error| format!("build menu: {error}"))?,
        );
    }
    if !menu.menu_string.is_empty() {
        out.menu_string = Some(menu.menu_string);
    }
    Ok(out)
}

/// The changed `<Asset>`, written into a copy: `source` is the working file
/// (53466, 54062), without one the loaded object is copied.
pub fn building_asset(
    model: &BuildingModel,
    source: Option<String>,
    loaded: &LoadedCatalog,
) -> Result<String, String> {
    let source = match source {
        Some(source) => source,
        None => {
            serialize_asset_xml(&loaded.document, model.node).map_err(|error| error.to_string())?
        }
    };
    let mut document = Document::parse(&source).map_err(|error| error.to_string())?;
    let node = document
        .root_element()
        .ok_or_else(|| "empty asset".to_owned())?;
    model
        .write_all(&mut document)
        .map_err(|error| error.to_string())?;

    // 54290: the sounds of the chosen building, or none.
    let silent = || Document::parse("<Asset/>").map_err(|error| error.to_string());
    let sound = match autoit_int(&model.sound_guid) {
        1.. => match asset_copy(loaded, &model.sound_guid) {
            Ok((document, _)) => document,
            Err(_) => silent()?,
        },
        _ => silent()?,
    };
    copy_sound_emitter(&mut document, node, &sound).map_err(|error| error.to_string())?;
    serialize_asset_xml(&document, node).map_err(|error| error.to_string())
}

/// The ModOps behind the triggers: the boost list (54283) and the farm field
/// (54301-54331). `boosted` says whether the game lists the building already:
/// the original lists such a one a second time, and unticking does nothing.
pub fn building_extras(
    kind: BuildingKind,
    model: &BuildingModel,
    loaded: &LoadedCatalog,
    boosted: bool,
) -> Result<String, String> {
    let mut xml = String::new();
    if boosted && !model.add_to_productivity {
        xml.push_str(&format!(
            "<ModOp Type=\"{}\" GUID=\"25000087\" Path=\"{}\" />\n",
            modtool_core::modop_type::REMOVE,
            boost_item(&model.guid)
        ));
    }
    if model.add_to_productivity && !boosted {
        xml.push_str(&format!(
            "<ModOp Type=\"{}\" GUID=\"25000087\" Path=\"/Values/WorkforceMenu/BoostableFactories\">\n<Item>\n<Factory>{}</Factory>\n</Item>\n</ModOp>\n",
            modtool_core::modop_type::ADD,
            model.guid
        ));
    }
    let field = autoit_int(&model.module_guid);
    if kind != BuildingKind::Farm || !model.has_modules || field <= 0 {
        return Ok(xml);
    }
    if is_own(&model.module_guid) {
        let (document, node) = asset_copy(loaded, &model.module_guid)?;
        let asset = serialize_asset_xml(&document, node).map_err(|error| error.to_string())?;
        xml.push_str(&format!(
            "<ModOp Type=\"{}\" GUID=\"502338\">\n{asset}\n</ModOp>\n",
            modtool_core::modop_type::ADD_NEXT_SIBLING
        ));
        return Ok(xml);
    }
    // An original field may be used in every region (54306) and loses its
    // irrigation outside Africa (54309). The original writes both with every
    // save; a field that covers the regions of the farm already, and one
    // without irrigation, stays as the game has it.
    let game = loaded
        .record_of(model.module_guid.trim(), false)
        .and_then(|record| loaded.node_of(record));
    let document = &loaded.document;
    let (widen, irrigated) = match game {
        Some(node) => {
            let regions: Vec<String> = document
                .descendants_named(node, "AssociatedRegions")
                .filter_map(|regions| document.text_content(regions))
                .flat_map(|text| {
                    let names = text.split(';').map(|name| name.trim().to_owned());
                    names.collect::<Vec<_>>()
                })
                .collect();
            let farm = model.region_string();
            let mut wanted = farm
                .split(';')
                .map(str::trim)
                .filter(|name| !name.is_empty());
            let widen = wanted.any(|name| !regions.iter().any(|region| region == name));
            let mut irrigation = document.descendants_named(node, "ModuleIrrigation");
            let irrigated = irrigation.any(|node| document.child_elements(node).next().is_some());
            (widen, irrigated)
        }
        // A field the game data does not have: as the original.
        None => (true, true),
    };
    if widen {
        xml.push_str(&format!(
            "<ModOp Type=\"{}\" GUID=\"{field}\" Path=\"/Values/Building/AssociatedRegions\">\n<AssociatedRegions>Moderate;Colony01;Africa;Arctic</AssociatedRegions>\n</ModOp>\n",
            modtool_core::modop_type::REPLACE
        ));
    }
    if irrigated && model.region_string() != "Africa" {
        xml.push_str(&format!(
            "<ModOp Type=\"{}\" GUID=\"{field}\" Path=\"/Values\">\n<ModuleIrrigation />\n</ModOp>\n<ModOp Type=\"{}\" GUID=\"{field}\" Path=\"/Values/ModuleIrrigation\" />\n",
            modtool_core::modop_type::ADD,
            modtool_core::modop_type::REMOVE
        ));
    }
    Ok(xml)
}

/// An object of a mod, not of the game.
pub fn is_own(guid: &str) -> bool {
    autoit_int(guid) >= MOD_GUID_BASE as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index() -> FactoryIndex {
        let list = |pairs: &[(&str, &[&str])]| {
            pairs
                .iter()
                .map(|(key, values)| {
                    let values = values.iter().map(|value| (*value).to_owned()).collect();
                    ((*key).to_owned(), values)
                })
                .collect()
        };
        FactoryIndex {
            // products 1, 2, 3 come from the buildings 10, 20 and 30
            outputs: list(&[("1", &["10"]), ("2", &["20"]), ("3", &["30"])]),
            inputs: list(&[("10", &["2", "3"]), ("20", &["3"])]),
            ..Default::default()
        }
    }

    #[test]
    fn chain_tiers_keep_the_button_order() {
        let index = index();
        let tiers = |inputs| chain_tiers(&index, inputs, &ChainSelection::default());
        assert_eq!(tiers(["1", "99"]).join(";"), "10;20;30;;30;;;;;;;;;");
        assert_eq!(tiers(["99", "2"]).join(";"), ";;;;;;;20;30;;;;;");
        let data = tier_data(&tiers(["99", "2"]));
        assert_eq!(data.branches.len(), 1);
        assert_eq!(data.branches[0].tier2[0].building, "30");
    }

    #[test]
    fn menu_rows_keep_mode_and_position() {
        let row = ["Menu", "after", "Farm", "25000", "1010262", "1", "4"].map(str::to_owned);
        let list = build_menu_list(&[row]);
        assert_eq!(list.rows[0].mode, InsertMode::After);
        assert_eq!(list.rows[0].emergency_position, 4);
    }

    #[test]
    fn building_extras_emits_canonical_types() {
        let home = tempfile::tempdir().unwrap();
        let t_all = home.path().join("EditorFiles/_tAll");
        std::fs::create_dir_all(&t_all).unwrap();
        std::fs::create_dir(home.path().join("bin")).unwrap();
        let collection = home.path().join("bin/collection.xml");
        std::fs::write(
            &collection,
            "<ModOps><ModOp GUID=\"1\" Type=\"Replace\" Path=\"/\"><Asset><Template>FactoryBuilding7</Template><Values><Standard><GUID>1</GUID></Standard></Values></Asset></ModOp></ModOps>",
        )
        .unwrap();
        let loaded = crate::data::loader::load_assets_file(&collection, &mut |_| {}).unwrap();
        let document = Document::parse(
            "<Asset><Template>FactoryBuilding7</Template><Values><Standard><GUID>1400000001</GUID></Standard></Values></Asset>",
        )
        .unwrap();
        let node = document.root_element().unwrap();
        let mut model = BuildingModel::from_xml(&document, node, BuildingKind::Factory);
        model.add_to_productivity = true;
        let xml = building_extras(BuildingKind::Factory, &model, &loaded, false).unwrap();
        assert!(xml.contains("Type=\"add\""), "{xml}");
        assert!(!xml.contains("Type=\"Add\""), "{xml}");
    }
}
