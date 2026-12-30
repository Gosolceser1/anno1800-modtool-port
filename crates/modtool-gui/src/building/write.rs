//! How the building is written to an asset (`SAVEFARM` 54004, `SAVEFACTORY7`
//! 53413).

use modtool_core::asset_xml::{Document, NodeId};
use modtool_core::autoit::autoit_int;

use super::lists::*;
use super::model::*;

impl BuildingModel {
    /// Write the editor's values into `node`, a copy of the building's asset.
    pub fn write_all(&self, document: &mut Document, node: NodeId) -> Result<(), String> {
        let icon = modtool_features::buildmenu::clean_string(&self.name).to_lowercase();
        let regions = self.region_string();
        set_path_text(document, node, &["Template"], self.saved_template())?;
        for (field, value) in [
            ("GUID", self.guid.as_str()),
            ("Name", &self.name),
            (
                "IconFilename",
                &format!("data/modgraphics/icons/icon_{icon}.png"),
            ),
            ("InfoDescription", &self.description_guid),
        ] {
            set_path_text(document, node, &["Values", "Standard", field], value)?;
        }
        let id = ["Values", "Standard", "ID"];
        if self.object_id.is_empty() || self.object_id == "-" {
            remove_path(document, node, &id)?;
        } else {
            set_path_text(document, node, &id, &self.object_id)?;
        }
        set_path_text(
            document,
            node,
            &["Values", "Building", "AssociatedRegions"],
            &regions,
        )?;
        self.write_terrain(document, node, &regions)?;
        self.write_costs(document, node)?;
        if !self.model_filename.is_empty() {
            remove_path(document, node, &["Values", "Object", "Variations"])?;
            set_path_text(
                document,
                node,
                &["Values", "Object", "Variations", "Item", "Filename"],
                &self.model_filename,
            )?;
        }
        let archetype = self
            .participant_index
            .and_then(|index| PARTICIPANT_ARCHETYPES.get(index).copied())
            .unwrap_or(self.participant.as_str());
        set_path_text(
            document,
            node,
            &["Values", "Selection", "ParticipantMessageArcheType"],
            archetype,
        )?;
        let fertility = ["Values", "Factory7", "NeededFertility"];
        if self.fertility_index == 0 {
            remove_path(document, node, &fertility)?;
        } else {
            set_path_text(document, node, &fertility, &self.fertility_guid)?;
        }
        self.write_production(document, node)?;
        match self.kind {
            BuildingKind::Factory => self.write_factory(document, node)?,
            BuildingKind::Farm if self.has_modules => {
                self.write_modules(document, node, &regions)?;
            }
            BuildingKind::Farm => self.write_free_area(document, node)?,
        }
        self.write_supply(document, node)?;
        self.write_incidents(document, node)
    }

    /// `$LOADEDTEMPLATE`, or the editor's own template (53446, 54049).
    fn saved_template(&self) -> &str {
        match (self.template.is_empty(), self.kind) {
            (false, _) => &self.template,
            (true, BuildingKind::Farm) => "FarmBuilding",
            (true, BuildingKind::Factory) => "FactoryBuilding7",
        }
    }

    /// `XMLOUTPUTTERRAINTYPE` (59358)
    fn write_terrain(
        &self,
        document: &mut Document,
        node: NodeId,
        regions: &str,
    ) -> Result<(), String> {
        set_path_text(
            document,
            node,
            &["Values", "Building", "TerrainType"],
            self.terrain_xml(),
        )?;
        let blocking = ensure_path(document, node, &["Values", "Blocking"])?;
        let (decal, invisible, tiles) = if !self.add_decal || self.terrain_index == 0 {
            set_path_text(document, blocking, &["GroundDecalAssetExtra"], "0")?;
            ("0", "0", "0")
        } else if regions.contains("Arctic") {
            ("114826", "113478", "1")
        } else {
            ("100446", "102459", "1")
        };
        set_path_text(document, blocking, &["GroundDecalAsset"], decal)?;
        set_path_text(document, blocking, &["GroundDecalInvisible"], invisible)?;
        set_path_text(document, blocking, &["HasBuildingBaseTiles"], tiles)
    }

    fn write_costs(&self, document: &mut Document, node: NodeId) -> Result<(), String> {
        let cost = ensure_path(document, node, &["Values", "Cost"])?;
        remove_path(document, cost, &["Costs"])?;
        let costs = ensure_child(document, cost, "Costs")?;
        for slot in self.ingredients.iter().filter(|slot| !slot.guid.is_empty()) {
            let item = append_item(document, costs, "Item")?;
            set_path_text(document, item, &["Ingredient"], &slot.guid)?;
            set_path_text(document, item, &["Amount"], &slot.amount)?;
        }
        for (field, value) in [
            ("InfluenceCostType", &self.influence_cost_type),
            ("InfluenceCostPoints", &self.influence_cost_points),
        ] {
            remove_path(document, cost, &[field])?;
            if !value.is_empty() {
                set_path_text(document, cost, &[field], value)?;
            }
        }
        Ok(())
    }

    fn write_production(&self, document: &mut Document, node: NodeId) -> Result<(), String> {
        let base = ensure_path(document, node, &["Values", "FactoryBase"])?;
        set_path_text(document, base, &["IsMainFactory"], flag(self.main_factory))?;
        write_products(
            document,
            base,
            "FactoryOutputs",
            std::slice::from_ref(&self.output),
        )?;
        let cycle = match self.cycle_time.as_str() {
            "" => "30",
            time => time,
        };
        set_path_text(document, base, &["CycleTime"], cycle)?;
        if self.kind == BuildingKind::Factory {
            write_products(document, base, "FactoryInputs", &self.inputs)?;
        }
        Ok(())
    }

    /// Railroad and mine or river slot (53557-53576, 53613).
    fn write_factory(&self, document: &mut Document, node: NodeId) -> Result<(), String> {
        let values = ensure_child(document, node, "Values")?;
        if self.rail {
            set_path_text(
                document,
                values,
                &["LogisticNode", "PathLayers"],
                "Street;Railway",
            )?;
        } else {
            remove_path(document, values, &["LogisticNode"])?;
            ensure_child(document, values, "LogisticNode")?;
        }
        if !self.saved_template().contains("SlotFactoryBuilding7") {
            return Ok(());
        }
        remove_path(document, values, &["Slot"])?;
        let slot = ensure_child(document, values, "Slot")?;
        let index = self.work_area_index;
        if index != 9 {
            let area = WORK_AREAS.get(index).map_or("", |(id, _)| *id);
            set_path_text(document, slot, &["SlotType"], work_area_tag(index))?;
            set_path_text(document, slot, &["WorkArea"], area)?;
        }
        match index {
            10 | 11 => {
                set_path_text(document, slot, &["WorkAreaPathSnapDummy"], "slot_main")?;
                set_path_text(document, slot, &["WorkAreaSupportsLogistic"], "1")
            }
            9 => {
                set_path_text(document, slot, &["WorkAreaPathSnapDummy"], "slot_station")?;
                set_path_text(document, slot, &["SnapsToSlot"], "1")
            }
            _ => Ok(()),
        }
    }

    /// A farm with fields (54159-54212).
    fn write_modules(
        &self,
        document: &mut Document,
        node: NodeId,
        regions: &str,
    ) -> Result<(), String> {
        const WATERED: &str = "LowWater;MediumWater;HighWater;FullWater";
        let values = ensure_child(document, node, "Values")?;
        remove_path(document, values, &["FreeAreaProductivity"])?;
        let owner = ensure_child(document, values, "ModuleOwner")?;
        if autoit_int(&self.obj_fert_guid) > 0 {
            set_path_text(
                document,
                owner,
                &["FertilizerModuleData", "Module"],
                &self.obj_fert_guid,
            )?;
        } else {
            remove_path(document, owner, &["FertilizerModuleData"])?;
        }
        let radius = match autoit_int(&self.build_radius) {
            0 => "0",
            _ => self.build_radius.as_str(),
        };
        set_path_text(document, owner, &["ModuleBuildRadius"], radius)?;
        remove_path(document, owner, &["ModuleLimits"])?;
        set_path_text(
            document,
            owner,
            &["ModuleLimits", "Main", "Limit"],
            &self.num_modules,
        )?;
        remove_path(document, owner, &["ConstructionOptions"])?;
        set_path_text(
            document,
            owner,
            &["ConstructionOptions", "Item", "ModuleGUID"],
            &self.module_guid,
        )?;
        set_path_text(document, owner, &["AdditionalModule"], &self.booster_guid)?;

        let irrigated = (self.irrigation || self.irrigation_profit) && regions.contains("Africa");
        let mut fields = vec![("EnableIrrigationFertilizer", flag(irrigated))];
        if irrigated {
            fields.push((
                "IrrigationLevelsWorking",
                if self.irrigation {
                    WATERED
                } else {
                    "NoWater;LowWater;MediumWater;HighWater;FullWater"
                },
            ));
            if self.irrigation {
                fields.push(("AmountNonIrrigatedModulesRequiredForInfolayer", "4"));
                fields.push(("MissingIrrigationInfolayerIcon", "125036"));
            }
            if self.irrigation_profit {
                fields.push(("IrrigationLevelsBoosting", WATERED));
                fields.push(("MaxProductivityBoostForBoostedModules", "100"));
            }
        }
        if irrigated {
            // The original keeps these, so a removed tick came back on loading.
            for field in [
                "AmountNonIrrigatedModulesRequiredForInfolayer",
                "MissingIrrigationInfolayerIcon",
                "IrrigationLevelsBoosting",
                "MaxProductivityBoostForBoostedModules",
            ] {
                remove_path(document, owner, &[field])?;
            }
        }
        for (field, value) in fields {
            set_path_text(document, owner, &[field], value)?;
        }

        remove_path(document, values, &["Motorizable"])?;
        let booster = self.motorizable_type.to_lowercase();
        if booster.contains("tractor") || booster.contains("silo") {
            set_path_text(
                document,
                values,
                &["Motorizable", "MotorizableType"],
                &self.motorizable_type,
            )?;
        }
        Ok(())
    }

    /// A farm that works its surroundings (54213-54245): only filled values
    /// are changed.
    fn write_free_area(&self, document: &mut Document, node: NodeId) -> Result<(), String> {
        let values = ensure_child(document, node, "Values")?;
        remove_path(document, values, &["ModuleOwner"])?;
        let area = ensure_child(document, values, "FreeAreaProductivity")?;
        let area_type = match self.free_area_type.as_str() {
            "-" => "",
            value => value,
        };
        for (field, value) in [
            ("MaxWorkerAmount", self.max_workers.as_str()),
            ("NeededAreaPercent", &self.needed_area_percent),
            ("InfluenceRadius", &self.influence_radius),
            ("WorkerPause", &self.worker_pause),
            ("WorkerUnit", &self.worker_unit),
            ("FreeAreaType", area_type),
            ("CutTree", if self.cut_tree { "" } else { "0" }),
        ] {
            if !value.is_empty() {
                set_path_text(document, area, &[field], value)?;
            }
        }
        // The tick has to turn a stored 0 on again; the original forgets that.
        if self.cut_tree {
            let off = document
                .child_text(area, "CutTree")
                .is_some_and(|text| text.trim() == "0");
            if off {
                set_path_text(document, area, &["CutTree"], "1")?;
            }
        }
        Ok(())
    }

    /// Maintenance, electricity and heat.
    fn write_supply(&self, document: &mut Document, node: NodeId) -> Result<(), String> {
        let values = ensure_child(document, node, "Values")?;
        remove_path(document, values, &["Maintenance"])?;
        let maintenances = ensure_path(document, values, &["Maintenance", "Maintenances"])?;
        for slot in self.maintenance.iter().filter(|slot| !slot.guid.is_empty()) {
            let item = append_item(document, maintenances, "Item")?;
            let half = slot.amount.trim().parse::<f64>().unwrap_or(0.0) / 2.0;
            set_path_text(document, item, &["Product"], &slot.guid)?;
            set_path_text(document, item, &["Amount"], &slot.amount)?;
            set_path_text(
                document,
                item,
                &["InactiveAmount"],
                &(half as i64).to_string(),
            )?;
        }
        let industry = ensure_child(document, values, "Industrializable")?;
        set_path_text(
            document,
            industry,
            &["MandatoryIndustrialization"],
            flag(self.mandatory_industry),
        )?;
        set_path_text(
            document,
            industry,
            &["BoostedByIndustrialization"],
            flag(self.boosted_industry),
        )?;
        remove_path(document, values, &["Heated"])?;
        let heated = ensure_child(document, values, "Heated")?;
        set_path_text(document, heated, &["RequiresHeat"], flag(self.heated))?;
        if self.heated {
            set_path_text(document, heated, &["MissingHeatInfolayer"], "116919")?;
        }
        Ok(())
    }

    /// `XML_MAKESAVEINCIDENTINFECTABLE` (53780)
    fn write_incidents(&self, document: &mut Document, node: NodeId) -> Result<(), String> {
        remove_path(document, node, &["Values", "IncidentInfectable"])?;
        let factors = ensure_path(
            document,
            node,
            &[
                "Values",
                "IncidentInfectable",
                "IncidentInfectionChanceFactors",
            ],
        )?;
        for group in ["Explosion", "Fire", "Riot", "Illness"] {
            let parent = append_item(document, factors, group)?;
            for (field, value) in INCIDENT_FIELDS.iter().zip(&self.incident) {
                if field.group == group && !value.is_empty() {
                    set_path_text(document, parent, &[field.element], value)?;
                }
            }
        }
        Ok(())
    }
}

fn new_element(document: &mut Document, name: &str) -> Result<NodeId, String> {
    document
        .new_element(name)
        .map_err(|error| error.to_string())
}

fn ensure_child(document: &mut Document, parent: NodeId, name: &str) -> Result<NodeId, String> {
    if let Some(existing) = document.child(parent, name) {
        return Ok(existing);
    }
    let child = new_element(document, name)?;
    document
        .append_child(parent, child)
        .map_err(|error| error.to_string())?;
    Ok(child)
}

fn ensure_path(document: &mut Document, parent: NodeId, path: &[&str]) -> Result<NodeId, String> {
    let mut current = parent;
    for name in path {
        current = ensure_child(document, current, name)?;
    }
    Ok(current)
}

fn set_path_text(
    document: &mut Document,
    parent: NodeId,
    path: &[&str],
    value: &str,
) -> Result<(), String> {
    let target = ensure_path(document, parent, path)?;
    document
        .set_text_content(target, value)
        .map_err(|error| error.to_string())
}

fn remove_path(document: &mut Document, parent: NodeId, path: &[&str]) -> Result<(), String> {
    if let Some(target) = document.find_path(parent, path) {
        document.remove(target).map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn flag(on: bool) -> &'static str {
    if on { "1" } else { "0" }
}

/// `FactoryBase/<name>` with one `<Item>` per filled product.
fn write_products(
    document: &mut Document,
    base: NodeId,
    name: &str,
    slots: &[OutputSlot],
) -> Result<(), String> {
    remove_path(document, base, &[name])?;
    let list = ensure_child(document, base, name)?;
    for slot in slots.iter().filter(|slot| !slot.guid.is_empty()) {
        let item = append_item(document, list, "Item")?;
        set_path_text(document, item, &["Product"], &slot.guid)?;
        set_path_text(document, item, &["Amount"], &slot.amount)?;
        set_path_text(document, item, &["StorageAmount"], &slot.storage)?;
    }
    Ok(())
}

fn append_item(document: &mut Document, parent: NodeId, name: &str) -> Result<NodeId, String> {
    let item = new_element(document, name)?;
    document
        .append_child(parent, item)
        .map_err(|error| error.to_string())?;
    Ok(item)
}
