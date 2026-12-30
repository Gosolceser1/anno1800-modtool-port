//! How the building is written to an asset: the XML steps of `SAVEFARM`
//! (54088) and `SAVEFACTORY7` (53509) in their order, because a replaced entry
//! moves to the end of its parent.

use modtool_core::asset_xml::{Document, XmlError};
use modtool_core::autoit::autoit_int;

use super::lists::*;
use super::model::*;

type Written = Result<(), XmlError>;

const ASSET: &str = "Asset";
const VALUES: &str = "Asset/Values";
const STANDARD: &str = "Asset/Values/Standard";
const COST: &str = "Asset/Values/Cost";
const FACTORY_BASE: &str = "Asset/Values/FactoryBase";
const MODULE_OWNER: &str = "Asset/Values/ModuleOwner";
const FREE_AREA: &str = "Asset/Values/FreeAreaProductivity";

impl BuildingModel {
    /// Writes the editor's values into `document`, a copy of the `<Asset>`.
    pub fn write_all(&self, document: &mut Document) -> Written {
        let icon = modtool_features::buildmenu::clean_string(&self.name).to_lowercase();
        let icon = format!("data/modgraphics/icons/icon_{icon}.png");
        let regions = self.region_string();
        document.replace_node(ASSET, "Template", self.saved_template())?;
        document.replace_node(STANDARD, "GUID", &self.guid)?;
        document.replace_node(STANDARD, "Name", &self.name)?;
        document.replace_node(STANDARD, "IconFilename", &icon)?;
        document.replace_node(STANDARD, "InfoDescription", &self.description_guid)?;
        document.replace_node("Asset/Values/Building", "AssociatedRegions", &regions)?;
        if self.object_id.is_empty() || self.object_id == "-" {
            document.delete_node("Asset/Values/Standard/ID")?;
        } else {
            document.replace_node(STANDARD, "ID", &self.object_id)?;
        }
        self.write_terrain(document, &regions)?;
        self.write_costs(document)?;
        if !self.model_filename.is_empty() {
            const OBJECT: &str = "Asset/Values/Object";
            document.replace_node(OBJECT, "Variations", "")?;
            document.create_child_node(&format!("{OBJECT}/Variations"), "Item", "")?;
            document.create_child_node(
                &format!("{OBJECT}/Variations/Item"),
                "Filename",
                &self.model_filename,
            )?;
        }
        let archetype = self
            .participant_index
            .and_then(|index| PARTICIPANT_ARCHETYPES.get(index).copied())
            .unwrap_or(self.participant.as_str());
        document.replace_node(
            "Asset/Values/Selection",
            "ParticipantMessageArcheType",
            archetype,
        )?;
        if self.kind == BuildingKind::Factory {
            self.write_slot(document)?;
        }
        if self.fertility_index == 0 {
            document.delete_node("Asset/Values/Factory7/NeededFertility")?;
        } else {
            document.replace_node(
                "Asset/Values/Factory7",
                "NeededFertility",
                &self.fertility_guid,
            )?;
        }
        self.write_production(document)?;
        match self.kind {
            BuildingKind::Factory => self.write_railway(document)?,
            BuildingKind::Farm if self.has_modules => self.write_modules(document, &regions)?,
            BuildingKind::Farm => self.write_free_area(document)?,
        }
        self.write_supply(document)?;
        self.write_incidents(document)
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
    fn write_terrain(&self, document: &mut Document, regions: &str) -> Written {
        const BLOCKING: &str = "Asset/Values/Blocking";
        document.replace_node("Asset/Values/Building", "TerrainType", self.terrain_xml())?;
        let fields: &[(&str, &str)] = if !self.add_decal || self.terrain_index == 0 {
            &[
                ("GroundDecalAsset", "0"),
                ("GroundDecalAssetExtra", "0"),
                ("GroundDecalInvisible", "0"),
                ("HasBuildingBaseTiles", "0"),
            ]
        } else if regions.contains("Arctic") {
            &[
                ("GroundDecalAsset", "114826"),
                ("GroundDecalInvisible", "113478"),
                ("HasBuildingBaseTiles", "1"),
            ]
        } else {
            &[
                ("GroundDecalAsset", "100446"),
                ("GroundDecalInvisible", "102459"),
                ("HasBuildingBaseTiles", "1"),
            ]
        };
        for (field, value) in fields {
            document.replace_node(BLOCKING, field, value)?;
        }
        Ok(())
    }

    fn write_costs(&self, document: &mut Document) -> Written {
        document.replace_node(COST, "Costs", "")?;
        for slot in self.ingredients.iter().filter(|slot| !slot.guid.is_empty()) {
            add_item(
                document,
                "Asset/Values/Cost/Costs",
                &[("Ingredient", &slot.guid), ("Amount", &slot.amount)],
            )?;
        }
        for (field, value) in [
            ("InfluenceCostType", &self.influence_cost_type),
            ("InfluenceCostPoints", &self.influence_cost_points),
        ] {
            document.delete_node(&format!("{COST}/{field}"))?;
            if !value.is_empty() {
                document.create_child_node(COST, field, value)?;
            }
        }
        Ok(())
    }

    /// Mine or river slot (53557-53576).
    fn write_slot(&self, document: &mut Document) -> Written {
        const SLOT: &str = "Asset/Values/Slot";
        if !self.saved_template().contains("SlotFactoryBuilding7") {
            return Ok(());
        }
        document.replace_node(VALUES, "Slot", "")?;
        let index = self.work_area_index;
        if index != 9 {
            let area = WORK_AREAS.get(index).map_or("", |(id, _)| *id);
            document.create_child_node(SLOT, "SlotType", work_area_tag(index))?;
            document.create_child_node(SLOT, "WorkArea", area)?;
        }
        match index {
            10 | 11 => {
                document.create_child_node(SLOT, "WorkAreaPathSnapDummy", "slot_main")?;
                document.create_child_node(SLOT, "WorkAreaSupportsLogistic", "1")
            }
            9 => {
                document.create_child_node(SLOT, "WorkAreaPathSnapDummy", "slot_station")?;
                document.create_child_node(SLOT, "SnapsToSlot", "1")
            }
            _ => Ok(()),
        }
    }

    fn write_production(&self, document: &mut Document) -> Written {
        document.replace_node(FACTORY_BASE, "IsMainFactory", flag(self.main_factory))?;
        write_products(
            document,
            "FactoryOutputs",
            std::slice::from_ref(&self.output),
        )?;
        let cycle = match self.cycle_time.as_str() {
            "" => "30",
            time => time,
        };
        document.replace_node(FACTORY_BASE, "CycleTime", cycle)?;
        if self.kind == BuildingKind::Factory {
            write_products(document, "FactoryInputs", &self.inputs)?;
        }
        Ok(())
    }

    /// 53613
    fn write_railway(&self, document: &mut Document) -> Written {
        if self.rail {
            document.replace_node("Asset/Values/LogisticNode", "PathLayers", "Street;Railway")
        } else {
            document.replace_node(VALUES, "LogisticNode", "")
        }
    }

    /// A farm with fields (54159-54212).
    fn write_modules(&self, document: &mut Document, regions: &str) -> Written {
        const WATERED: &str = "LowWater;MediumWater;HighWater;FullWater";
        const FERTILIZER: &str = "Asset/Values/ModuleOwner/FertilizerModuleData";
        ensure_node(document, VALUES, "ModuleOwner")?;
        ensure_node(document, MODULE_OWNER, "FertilizerModuleData")?;
        document.delete_node(FREE_AREA)?;
        if autoit_int(&self.obj_fert_guid) > 0 {
            document.replace_node(FERTILIZER, "Module", &self.obj_fert_guid)?;
        } else {
            document.delete_node(FERTILIZER)?;
        }
        let radius = match autoit_int(&self.build_radius) {
            0 => "0",
            _ => self.build_radius.as_str(),
        };
        document.replace_node(MODULE_OWNER, "ModuleBuildRadius", radius)?;
        document.replace_node(MODULE_OWNER, "ModuleLimits", "")?;
        let limits = format!("{MODULE_OWNER}/ModuleLimits");
        document.create_child_node(&limits, "Main", "")?;
        document.create_child_node(&format!("{limits}/Main"), "Limit", &self.num_modules)?;
        document.replace_node(MODULE_OWNER, "ConstructionOptions", "")?;
        add_item(
            document,
            &format!("{MODULE_OWNER}/ConstructionOptions"),
            &[("ModuleGUID", &self.module_guid)],
        )?;
        document.replace_node(MODULE_OWNER, "AdditionalModule", &self.booster_guid)?;

        if (self.irrigation || self.irrigation_profit) && regions.contains("Africa") {
            // The original keeps these, so a removed tick came back on loading.
            for field in [
                "AmountNonIrrigatedModulesRequiredForInfolayer",
                "MissingIrrigationInfolayerIcon",
                "IrrigationLevelsBoosting",
                "MaxProductivityBoostForBoostedModules",
            ] {
                document.delete_node(&format!("{MODULE_OWNER}/{field}"))?;
            }
            let mut fields = vec![("EnableIrrigationFertilizer", "1")];
            if self.irrigation {
                fields.push(("IrrigationLevelsWorking", WATERED));
                fields.push(("AmountNonIrrigatedModulesRequiredForInfolayer", "4"));
                fields.push(("MissingIrrigationInfolayerIcon", "125036"));
            } else {
                fields.push((
                    "IrrigationLevelsWorking",
                    "NoWater;LowWater;MediumWater;HighWater;FullWater",
                ));
            }
            if self.irrigation_profit {
                fields.push(("IrrigationLevelsBoosting", WATERED));
                fields.push(("MaxProductivityBoostForBoostedModules", "100"));
            }
            for (field, value) in fields {
                document.replace_node(MODULE_OWNER, field, value)?;
            }
        } else {
            // 54203 passes the number 0, which `_XMLCREATECHILDNODE` takes for
            // no text.
            document.replace_node(MODULE_OWNER, "EnableIrrigationFertilizer", "")?;
        }

        document.delete_node("Asset/Values/Motorizable")?;
        let booster = self.motorizable_type.to_lowercase();
        if booster.contains("tractor") || booster.contains("silo") {
            document.create_child_node(VALUES, "Motorizable", "")?;
            document.create_child_node(
                "Asset/Values/Motorizable",
                "MotorizableType",
                &self.motorizable_type,
            )?;
        }
        Ok(())
    }

    /// A farm that works its surroundings (54213-54245): only filled values
    /// are changed.
    fn write_free_area(&self, document: &mut Document) -> Written {
        document.delete_node(MODULE_OWNER)?;
        ensure_node(document, VALUES, "FreeAreaProductivity")?;
        let area_type = match self.free_area_type.as_str() {
            "-" => "",
            value => value,
        };
        // The tick has to turn a stored 0 on again; the original forgets that.
        let off = document.value(&format!("{FREE_AREA}/CutTree"));
        let off = off.is_some_and(|value| value.trim() == "0");
        let cut_tree = match (self.cut_tree, off) {
            (false, _) => "0",
            (true, true) => "1",
            (true, false) => "",
        };
        for (field, value) in [
            ("MaxWorkerAmount", self.max_workers.as_str()),
            ("NeededAreaPercent", &self.needed_area_percent),
            ("InfluenceRadius", &self.influence_radius),
            ("WorkerPause", &self.worker_pause),
            ("WorkerUnit", &self.worker_unit),
            ("FreeAreaType", area_type),
            ("CutTree", cut_tree),
        ] {
            if !value.is_empty() {
                document.replace_node(FREE_AREA, field, value)?;
            }
        }
        Ok(())
    }

    /// Maintenance, electricity and heat.
    fn write_supply(&self, document: &mut Document) -> Written {
        const INDUSTRY: &str = "Asset/Values/Industrializable";
        const HEATED: &str = "Asset/Values/Heated";
        document.replace_node(VALUES, "Maintenance", "")?;
        document.create_child_node("Asset/Values/Maintenance", "Maintenances", "")?;
        for slot in self.maintenance.iter().filter(|slot| !slot.guid.is_empty()) {
            let half = slot.amount.trim().parse::<f64>().unwrap_or(0.0) / 2.0;
            add_item(
                document,
                "Asset/Values/Maintenance/Maintenances",
                &[
                    ("Product", &slot.guid),
                    ("Amount", &slot.amount),
                    ("InactiveAmount", &(half as i64).to_string()),
                ],
            )?;
        }
        ensure_node(document, VALUES, "Industrializable")?;
        document.replace_node(
            INDUSTRY,
            "MandatoryIndustrialization",
            flag(self.mandatory_industry),
        )?;
        document.replace_node(
            INDUSTRY,
            "BoostedByIndustrialization",
            flag(self.boosted_industry),
        )?;
        document.replace_node(VALUES, "Heated", "")?;
        document.create_child_node(HEATED, "RequiresHeat", flag(self.heated))?;
        if self.heated {
            document.create_child_node(HEATED, "MissingHeatInfolayer", "116919")?;
        }
        Ok(())
    }

    /// `XML_MAKESAVEINCIDENTINFECTABLE` (53780)
    fn write_incidents(&self, document: &mut Document) -> Written {
        const FACTORS: &str = "Asset/Values/IncidentInfectable/IncidentInfectionChanceFactors";
        document.delete_node("//IncidentInfectable")?;
        document.create_child_node(VALUES, "IncidentInfectable", "")?;
        document.create_child_node(
            "Asset/Values/IncidentInfectable",
            "IncidentInfectionChanceFactors",
            "",
        )?;
        for (group, elements) in INCIDENT_ORDER {
            document.create_child_node(FACTORS, group, "")?;
            for element in *elements {
                let value = INCIDENT_FIELDS
                    .iter()
                    .zip(&self.incident)
                    .find(|(field, _)| field.group == *group && field.element == *element)
                    .map_or("", |(_, value)| value.as_str());
                if !value.is_empty() {
                    document.create_child_node(&format!("{FACTORS}/{group}"), element, value)?;
                }
            }
        }
        Ok(())
    }
}

/// The incidents in the order they are written.
const INCIDENT_ORDER: &[(&str, &[&str])] = &[
    (
        "Explosion",
        &[
            "BaseChance",
            "SatisfactionThreshold",
            "FactoryProductivityFactor",
            "FactoryOvertimeFactor",
            "FactoryUndertimeFactor",
        ],
    ),
    (
        "Fire",
        &[
            "BaseChance",
            "DensityDistance",
            "FactoryProductivityFactor",
            "FactoryOvertimeFactor",
            "FactoryUndertimeFactor",
        ],
    ),
    (
        "Riot",
        &[
            "BaseChance",
            "ResidenceHappinessFactor",
            "FactoryProductivityFactor",
            "FactoryOvertimeFactor",
            "FactoryUndertimeFactor",
        ],
    ),
    (
        "Illness",
        &[
            "ResidenceSatisfactionFactor",
            "HappinessMin",
            "HappinessMax",
            "SatisfactionThreshold",
        ],
    ),
];

fn flag(on: bool) -> &'static str {
    if on { "1" } else { "0" }
}

/// `name` in `path`, made when it is missing.
fn ensure_node(document: &mut Document, path: &str, name: &str) -> Written {
    if document.select(&format!("{path}/{name}")).is_empty() {
        document.create_child_node(path, name, "")?;
    }
    Ok(())
}

/// A new `<Item>` with `fields` in `list`.
fn add_item(document: &mut Document, list: &str, fields: &[(&str, &str)]) -> Written {
    document.create_child_node(list, "Item", "")?;
    for (field, value) in fields {
        document.create_child_node(&format!("{list}/Item[last()]"), field, value)?;
    }
    Ok(())
}

/// `FactoryBase/<name>` with one `<Item>` per filled product.
fn write_products(document: &mut Document, name: &str, slots: &[OutputSlot]) -> Written {
    document.replace_node(FACTORY_BASE, name, "")?;
    for slot in slots.iter().filter(|slot| !slot.guid.is_empty()) {
        add_item(
            document,
            &format!("{FACTORY_BASE}/{name}"),
            &[
                ("Product", &slot.guid),
                ("Amount", &slot.amount),
                ("StorageAmount", &slot.storage),
            ],
        )?;
    }
    Ok(())
}
