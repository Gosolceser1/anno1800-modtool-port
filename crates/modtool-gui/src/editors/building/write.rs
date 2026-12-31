//! How the building is written to an asset: the XML steps of `SAVEFARM`
//! (54088) and `SAVEFACTORY7` (53509) in their order, because a replaced entry
//! moves to the end of its parent.

use modtool_core::asset_xml::{Document, XmlError};
use modtool_core::autoit::{autoit_int, typed_number};
use modtool_features::costs::idle_upkeep;
use modtool_features::triggers::PARTICIPANTS;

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
    ///
    /// What is as it was in the asset stays untouched. The original writes every section anew
    /// with what its window shows, so an unchanged building loses the rest: explosion damage,
    /// the second model of a mine, the ground of a factory.
    pub fn write_all(&self, document: &mut Document) -> Written {
        let Some(root) = document.root_element() else {
            return Ok(());
        };
        let before = Self::from_xml(document, root, self.kind);
        let icon = modtool_features::buildmenu::clean_string(&self.name).to_lowercase();
        let icon = format!("data/modgraphics/icons/icon_{icon}.png");
        let regions = self.region_string();
        document.replace_node(ASSET, "Template", self.saved_template())?;
        document.replace_node(STANDARD, "GUID", &self.guid)?;
        document.replace_node(STANDARD, "Name", &self.name)?;
        document.replace_node(STANDARD, "IconFilename", &icon)?;
        let description = self.saved_description_guid();
        if !description.is_empty() {
            document.replace_node(STANDARD, "InfoDescription", description)?;
        }
        if self.regions != before.regions {
            document.replace_node("Asset/Values/Building", "AssociatedRegions", &regions)?;
        }
        if self.object_id.is_empty() || self.object_id == "-" {
            document.delete_node("Asset/Values/Standard/ID")?;
        } else {
            document.replace_node(STANDARD, "ID", &self.object_id)?;
        }
        if (self.terrain_index, self.add_decal) != (before.terrain_index, before.add_decal) {
            self.write_terrain(document, &regions)?;
        }
        self.write_costs(document, &before)?;
        if !self.model_filename.is_empty() && self.model_filename != before.model_filename {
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
            .and_then(|index| PARTICIPANTS.get(index))
            .map_or(self.participant.as_str(), |participant| participant.key);
        if self.participant_index != before.participant_index
            || self.participant_index.is_none() && archetype != before.participant
        {
            document.replace_node(
                "Asset/Values/Selection",
                "ParticipantMessageArcheType",
                archetype,
            )?;
        }
        if self.kind == BuildingKind::Factory && self.work_area_index != before.work_area_index {
            self.write_slot(document, &before)?;
        }
        if self.fertility_guid != before.fertility_guid {
            document.delete_node("Asset/Values/Factory7/NeededFertility")?;
            if !self.fertility_guid.is_empty() {
                document.create_child_node(
                    "Asset/Values/Factory7",
                    "NeededFertility",
                    &self.fertility_guid,
                )?;
            }
        }
        self.write_production(document, &before)?;
        match self.kind {
            BuildingKind::Factory if self.rail != before.rail => self.write_railway(document)?,
            BuildingKind::Factory => {}
            BuildingKind::Farm if self.has_modules => {
                if self.modules() != before.modules() {
                    self.write_modules(document, &regions, &before)?;
                }
            }
            BuildingKind::Farm => self.write_free_area(document, &before)?,
        }
        self.write_supply(document, &before)?;
        self.write_incidents(document, &before)
    }

    /// `$LOADEDTEMPLATE`, or the editor's own template (53446, 54049).
    fn saved_template(&self) -> &str {
        match (self.template.is_empty(), self.kind) {
            (false, _) => &self.template,
            (true, BuildingKind::Farm) => "FarmBuilding",
            (true, BuildingKind::Factory) => "FactoryBuilding7",
        }
    }

    /// Everything [`Self::write_modules`] writes.
    fn modules(&self) -> impl PartialEq + '_ {
        (
            (self.has_modules, &self.module_guid, &self.num_modules),
            (&self.build_radius, &self.booster_guid, &self.obj_fert_guid),
            (&self.motorizable_type, self.regions[3]),
            (self.irrigation, self.irrigation_profit),
        )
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

    fn write_costs(&self, document: &mut Document, before: &Self) -> Written {
        if self.ingredients != before.ingredients {
            self.write_cost_rows(document)?;
        }
        for (field, value, before) in [
            (
                "InfluenceCostType",
                &self.influence_cost_type,
                &before.influence_cost_type,
            ),
            (
                "InfluenceCostPoints",
                &self.influence_cost_points,
                &before.influence_cost_points,
            ),
        ] {
            if value == before {
                continue;
            }
            document.delete_node(&format!("{COST}/{field}"))?;
            if !value.is_empty() {
                document.create_child_node(COST, field, value)?;
            }
        }
        Ok(())
    }

    /// Mine or river slot (53557-53576). The original builds the slot anew
    /// with each save and loses what its window does not show
    /// (`SlotCategoryName`, `AutoChangeVariation`, `SnapsToSlot` of a mine).
    fn write_slot(&self, document: &mut Document, before: &Self) -> Written {
        const SLOT: &str = "Asset/Values/Slot";
        const OWN: [&str; 4] = [
            "SlotType",
            "WorkArea",
            "WorkAreaPathSnapDummy",
            "WorkAreaSupportsLogistic",
        ];
        let index = self.work_area_index;
        if !self.saved_template().contains("SlotFactoryBuilding7")
            || index == before.work_area_index
        {
            return Ok(());
        }
        if document.select(SLOT).is_empty() {
            document.create_child_node(VALUES, "Slot", "")?;
        }
        for name in OWN {
            document.delete_node(&format!("{SLOT}/{name}"))?;
        }
        if before.work_area_index == 9 {
            document.delete_node(&format!("{SLOT}/SnapsToSlot"))?;
        }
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
                document.replace_node(SLOT, "SnapsToSlot", "1")
            }
            _ => Ok(()),
        }
    }

    fn write_production(&self, document: &mut Document, before: &Self) -> Written {
        if self.main_factory != before.main_factory {
            document.replace_node(FACTORY_BASE, "IsMainFactory", flag(self.main_factory))?;
        }
        if self.output != before.output {
            write_products(
                document,
                "FactoryOutputs",
                std::slice::from_ref(&self.output),
            )?;
        }
        let cycle = match self.cycle_time.as_str() {
            "" => "30",
            time => time,
        };
        if cycle != before.cycle_time {
            document.replace_node(FACTORY_BASE, "CycleTime", cycle)?;
        }
        if self.kind == BuildingKind::Factory && self.inputs != before.inputs {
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
    fn write_modules(&self, document: &mut Document, regions: &str, before: &Self) -> Written {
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
        // A radius that the object takes from its template (101269, 5457)
        // stays there until it is changed.
        let own = !document
            .select(&format!("{MODULE_OWNER}/ModuleBuildRadius"))
            .is_empty();
        if own || self.build_radius != before.build_radius {
            document.replace_node(MODULE_OWNER, "ModuleBuildRadius", radius)?;
        }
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

        // The irrigation of an object stays as the game has it (114439 has
        // `MissingIrrigationInfolayerIcon` 0) until one of its two boxes or
        // the regions are changed; the original writes it with every save.
        let irrigation_changed = self.irrigation != before.irrigation
            || self.irrigation_profit != before.irrigation_profit
            || self.region_string() != before.region_string();
        let irrigated = (self.irrigation || self.irrigation_profit) && regions.contains("Africa");
        if irrigation_changed && irrigated {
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
        } else if irrigation_changed
            && (document.value(&format!("{MODULE_OWNER}/EnableIrrigationFertilizer"))).is_some()
        {
            // 54203 means 0 but writes an empty value: `_XMLCREATECHILDNODE` takes the number
            // for no text.
            document.replace_node(MODULE_OWNER, "EnableIrrigationFertilizer", "0")?;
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
    fn write_free_area(&self, document: &mut Document, before: &Self) -> Written {
        if before.has_modules {
            document.delete_node(MODULE_OWNER)?;
        }
        ensure_node(document, VALUES, "FreeAreaProductivity")?;
        let area_type = match self.free_area_type.as_str() {
            "-" => "",
            value => value,
        };
        let cut_tree = match self.cut_tree {
            tick if tick == before.cut_tree => "",
            tick => flag(tick),
        };
        for (field, value, before) in [
            ("MaxWorkerAmount", &*self.max_workers, &*before.max_workers),
            (
                "NeededAreaPercent",
                &self.needed_area_percent,
                &before.needed_area_percent,
            ),
            (
                "InfluenceRadius",
                &self.influence_radius,
                &before.influence_radius,
            ),
            ("WorkerPause", &self.worker_pause, &before.worker_pause),
            ("WorkerUnit", &self.worker_unit, &before.worker_unit),
            ("FreeAreaType", area_type, &before.free_area_type),
            ("CutTree", cut_tree, ""),
        ] {
            if !value.is_empty() && value != before {
                document.replace_node(FREE_AREA, field, value)?;
            }
        }
        Ok(())
    }

    /// Maintenance, electricity and heat.
    fn write_supply(&self, document: &mut Document, before: &Self) -> Written {
        const INDUSTRY: &str = "Asset/Values/Industrializable";
        const HEATED: &str = "Asset/Values/Heated";
        if self.maintenance != before.maintenance {
            self.write_maintenance(document)?;
        }
        for (field, on, before) in [
            (
                "MandatoryIndustrialization",
                self.mandatory_industry,
                before.mandatory_industry,
            ),
            (
                "BoostedByIndustrialization",
                self.boosted_industry,
                before.boosted_industry,
            ),
        ] {
            if on != before {
                ensure_node(document, VALUES, "Industrializable")?;
                document.replace_node(INDUSTRY, field, flag(on))?;
            }
        }
        if self.heated != before.heated {
            document.replace_node(VALUES, "Heated", "")?;
            document.create_child_node(HEATED, "RequiresHeat", flag(self.heated))?;
            if self.heated {
                document.create_child_node(HEATED, "MissingHeatInfolayer", "116919")?;
            }
        }
        Ok(())
    }

    /// Rows that the window does not show stay: materials without an amount
    /// (109 farms and factories of the game have some) and rows after the
    /// sixth. The original drops them (54107).
    fn write_cost_rows(&self, document: &mut Document) -> Written {
        const LIST: &str = "Asset/Values/Cost/Costs";
        const FIELDS: [&str; 2] = ["Ingredient", "Amount"];
        let count = document.select(&format!("{LIST}/Item")).len();
        let old: Vec<[Option<String>; 2]> = (1..=count)
            .map(|row| FIELDS.map(|field| document.value(&format!("{LIST}/Item[{row}]/{field}"))))
            .collect();
        document.replace_node(COST, "Costs", "")?;
        for row in 0..count.max(self.ingredients.len()) {
            let slot = self
                .ingredients
                .get(row)
                .filter(|slot| !slot.guid.is_empty());
            if let Some(slot) = slot {
                add_item(
                    document,
                    LIST,
                    &[("Ingredient", &slot.guid), ("Amount", &slot.amount)],
                )?;
                continue;
            }
            // A row with an amount and an empty slot was emptied by the user.
            let hidden = |old: &&[Option<String>; 2]| {
                row >= self.ingredients.len() || old[1].is_none() && old[0].is_some()
            };
            if let Some(old) = old.get(row).filter(hidden) {
                let filled: Vec<_> = (FIELDS.iter().zip(old))
                    .filter_map(|(field, value)| Some((*field, value.as_deref()?)))
                    .collect();
                add_item(document, LIST, &filled)?;
            }
        }
        Ok(())
    }

    /// The threshold for shutting down stays, also when the workforce of
    /// another region takes the row; the original leaves it out.
    fn write_maintenance(&self, document: &mut Document) -> Written {
        const LIST: &str = "Asset/Values/Maintenance/Maintenances";
        let mut items = Vec::new();
        for (row, slot) in self.maintenance.iter().enumerate() {
            if slot.guid.is_empty() {
                continue;
            }
            let of_product = format!("{LIST}/Item[Product='{}']", slot.guid);
            let threshold = match document.select(&of_product).is_empty() {
                true => format!("{LIST}/Item[{}]/ShutdownThreshold", row + 1),
                false => format!("{of_product}/ShutdownThreshold"),
            };
            let idle = idle_upkeep(document, LIST, &slot.guid, &slot.amount);
            items.push((slot, idle, document.value(&threshold)));
        }
        document.replace_node(VALUES, "Maintenance", "")?;
        document.create_child_node("Asset/Values/Maintenance", "Maintenances", "")?;
        for (slot, idle, threshold) in &items {
            let mut fields = vec![("Product", &*slot.guid), ("Amount", &slot.amount)];
            fields.extend(idle.as_deref().map(|idle| ("InactiveAmount", idle)));
            fields.extend(
                threshold
                    .as_deref()
                    .map(|value| ("ShutdownThreshold", value)),
            );
            add_item(document, LIST, &fields)?;
        }
        Ok(())
    }

    /// `XML_MAKESAVEINCIDENTINFECTABLE` (53780)
    fn write_incidents(&self, document: &mut Document, before: &Self) -> Written {
        const INFECTABLE: &str = "Asset/Values/IncidentInfectable";
        const FACTORS: &str = "Asset/Values/IncidentInfectable/IncidentInfectionChanceFactors";
        let values = self.incident.iter().zip(&before.incident);
        for (field, (value, before)) in INCIDENT_FIELDS.iter().zip(values) {
            if value == before {
                continue;
            }
            let group = format!("{FACTORS}/{}", field.group);
            document.delete_node(&format!("{group}/{}", field.element))?;
            if let Some(value) = typed_number(value) {
                ensure_node(document, VALUES, "IncidentInfectable")?;
                ensure_node(document, INFECTABLE, "IncidentInfectionChanceFactors")?;
                ensure_node(document, FACTORS, field.group)?;
                document.create_child_node(&group, field.element, &value)?;
            }
        }
        Ok(())
    }
}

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

/// `FactoryBase/<name>` with one `<Item>` per filled product. Products that
/// the window has no fields for stay; the original drops them.
fn write_products(document: &mut Document, name: &str, slots: &[OutputSlot]) -> Written {
    const FIELDS: [&str; 3] = ["Product", "Amount", "StorageAmount"];
    let list = format!("{FACTORY_BASE}/{name}");
    let count = document.select(&format!("{list}/Item")).len();
    let further: Vec<[Option<String>; 3]> = (slots.len() + 1..=count)
        .map(|row| FIELDS.map(|field| document.value(&format!("{list}/Item[{row}]/{field}"))))
        .collect();
    document.replace_node(FACTORY_BASE, name, "")?;
    for slot in slots.iter().filter(|slot| !slot.guid.is_empty()) {
        let values = [&*slot.guid, &slot.amount, &slot.storage];
        add_item(
            document,
            &list,
            &std::array::from_fn::<_, 3, _>(|i| (FIELDS[i], values[i])),
        )?;
    }
    for row in &further {
        let filled: Vec<_> = (FIELDS.iter().zip(row))
            .filter_map(|(field, value)| Some((*field, value.as_deref()?)))
            .collect();
        add_item(document, &list, &filled)?;
    }
    Ok(())
}
