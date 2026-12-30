//! What the Farm and Factory editors know about the open building, and how it
//! is read from (`LOADFARMXML_INTERNAL` 51291, `LOADFACTORYXML_INTERNAL` 50839)
//! and written to an asset (`SAVEFARM` 54004, `SAVEFACTORY7` 53413).

use std::fs;
use std::path::Path;

use modtool_core::asset_xml::{Document, NodeId};
use modtool_features::editors::autoit_int;

use crate::form::{Lang, translate};
use crate::loader::LoadedCatalog;
use crate::product::{
    MOD_GUID_BASE, TriggerState, find_text_element, free_guid, load_trigger_state,
    parse_list_file_name,
};
use crate::texts::GameTexts;

/// Default asset opened by the Farm editor (`agriculture_01 (Grain Farm)`).
pub const DEFAULT_FARM_GUID: &str = "1010262";
/// Default asset opened by the Factory editor (`factory_01 (Concrete Factory)`).
pub const DEFAULT_FACTORY_GUID: &str = "1010280";

pub const REGION_NAMES: [&str; 4] = ["Moderate", "Colony01", "Arctic", "Africa"];

/// `$ARRPARTICIPANTS` (39254), `$ARRPARTICIPANTSFRIENDLY` (39255) and the
/// original German friendly names (39256).
pub const PARTICIPANT_ARCHETYPES: [&str; 12] = [
    "Resident_tier01_atWork",
    "Resident_tier02_atWork",
    "Resident_tier03_atWork",
    "Resident_tier04_atWork",
    "Resident_tier05_atWork",
    "SA_Resident_tier01_atWork",
    "SA_Resident_tier02_atWork",
    "Arctic_Resident_tier01_atWork",
    "Arctic_Resident_tier02_atWork",
    "Africa_Resident_tier01",
    "Africa_Resident_tier02",
    "Africa_Resident_tier03",
];

const PARTICIPANT_FRIENDLY_EN: [&str; 12] = [
    "Farmer",
    "Worker",
    "Artisan",
    "Engineer",
    "Investor",
    "Journalero",
    "Obrero",
    "Explorer",
    "Technician",
    "Shepherd",
    "Elder",
    "Scholar",
];
const PARTICIPANT_FRIENDLY_DE: [&str; 12] = [
    "Bauer",
    "Arbeiter",
    "Handwerker",
    "Ingenieur",
    "Investor",
    "Journalero",
    "Obrero",
    "Entdecker",
    "Techniker",
    "Hirte",
    "Älteste",
    "Gelehrte",
];

/// `$QMININGAREASID` / `$QMININGAREASTEXT` (39095-39096). Index 0 = none.
pub const WORK_AREAS: [(&str, &str); 14] = [
    ("", "none"),
    ("100418", "clay"),
    ("1010542", "coal"),
    ("1010543", "iron"),
    ("1010545", "zinc"),
    ("1010546", "copper"),
    ("1010547", "cement"),
    ("1010549", "gold_ore"),
    ("116031", "gold_ore_arctic"),
    ("120271", "water_pump"),
    ("120273", "paper_mill"),
    ("120274", "clay_harvester"),
    ("1354", "SAGas"),
    ("1309", "Bauxite"),
];

/// `GUICtrlSetData($CBTERRAINTYPE, ...)` in FARM_EDITOR 71802-71805 and the
/// XML values written by XMLOUTPUTTERRAINTYPE 59362-59370.
pub const TERRAIN_OPTIONS: [(&str, &str); 4] = [
    ("Solid ground", "Terrain"),
    ("Coast only", "Coast"),
    ("Water only", "Water_Excluding_Coast"),
    ("Water and coast", "Water_Including_Coast"),
];

/// The 19 incident inputs in `XMLREADINCIDENTINFECTABLE` order
/// (`$VAR`, `IncidentInfectionChanceFactors/<group>`, `<element>`).
pub struct IncidentField {
    pub var: &'static str,
    pub group: &'static str,
    pub element: &'static str,
}

pub const INCIDENT_FIELDS: [IncidentField; 19] = [
    IncidentField {
        var: "$IFIREBASECHANCE",
        group: "Fire",
        element: "BaseChance",
    },
    IncidentField {
        var: "$IFIREDENSITYDISTANCE",
        group: "Fire",
        element: "DensityDistance",
    },
    IncidentField {
        var: "$IFIREFACTORYPRODUCTIVITYFACTOR",
        group: "Fire",
        element: "FactoryProductivityFactor",
    },
    IncidentField {
        var: "$IFIREFACTORYUNDERTIMEFACTOR",
        group: "Fire",
        element: "FactoryUndertimeFactor",
    },
    IncidentField {
        var: "$IFIREFACTORYOVERTIMEFACTOR",
        group: "Fire",
        element: "FactoryOvertimeFactor",
    },
    IncidentField {
        var: "$IRIOTBASECHANCE",
        group: "Riot",
        element: "BaseChance",
    },
    IncidentField {
        var: "$IRIOTRESIDENCEHAPPINESSFACTOR",
        group: "Riot",
        element: "ResidenceHappinessFactor",
    },
    IncidentField {
        var: "$IRIOTFACTORYPRODUCTIVITYFACTOR",
        group: "Riot",
        element: "FactoryProductivityFactor",
    },
    IncidentField {
        var: "$IRIOTFACTORYUNDERTIMEFACTOR",
        group: "Riot",
        element: "FactoryUndertimeFactor",
    },
    IncidentField {
        var: "$IRIOTFACTORYOVERTIMEFACTOR",
        group: "Riot",
        element: "FactoryOvertimeFactor",
    },
    IncidentField {
        var: "$IEXPLOSIONBASECHANCE",
        group: "Explosion",
        element: "BaseChance",
    },
    IncidentField {
        var: "$IEXPLOSIONSATISFACTIONTHRESHOLD",
        group: "Explosion",
        element: "SatisfactionThreshold",
    },
    IncidentField {
        var: "$IEXPLOSIONFACTORYPRODUCTIVITYFACTOR",
        group: "Explosion",
        element: "FactoryProductivityFactor",
    },
    IncidentField {
        var: "$IEXPLOSIONFACTORYOVERTIMEFACTOR",
        group: "Explosion",
        element: "FactoryOvertimeFactor",
    },
    IncidentField {
        var: "$IEXPLOSIONFACTORYUNDERTIMEFACTOR",
        group: "Explosion",
        element: "FactoryUndertimeFactor",
    },
    IncidentField {
        var: "$IILLNESSRESIDENCESATISFACTIONFACTOR",
        group: "Illness",
        element: "ResidenceSatisfactionFactor",
    },
    IncidentField {
        var: "$IILLNESSSATISFACTIONTHRESHOLD",
        group: "Illness",
        element: "SatisfactionThreshold",
    },
    IncidentField {
        var: "$IILLNESSHAPPINESSMIN",
        group: "Illness",
        element: "HappinessMin",
    },
    IncidentField {
        var: "$IILLNESSHAPPINESSMAX",
        group: "Illness",
        element: "HappinessMax",
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildingKind {
    Farm,
    Factory,
}

impl BuildingKind {
    pub fn label(self) -> &'static str {
        match self {
            BuildingKind::Farm => "Farm",
            BuildingKind::Factory => "Factory",
        }
    }

    pub fn editor_title(self) -> &'static str {
        match self {
            BuildingKind::Farm => "Farm Editor",
            BuildingKind::Factory => "Factory Editor",
        }
    }

    pub fn appmode(self) -> &'static str {
        match self {
            BuildingKind::Farm => "Farm",
            BuildingKind::Factory => "Factory",
        }
    }

    pub fn default_guid(self) -> &'static str {
        match self {
            BuildingKind::Farm => DEFAULT_FARM_GUID,
            BuildingKind::Factory => DEFAULT_FACTORY_GUID,
        }
    }

    /// Templates accepted when looking for a default asset.
    pub fn template_prefixes(self) -> &'static [&'static str] {
        match self {
            BuildingKind::Farm => &["FarmBuilding"],
            BuildingKind::Factory => &["FactoryBuilding", "SlotFactoryBuilding"],
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CostSlot {
    pub guid: String,
    pub amount: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OutputSlot {
    pub guid: String,
    pub amount: String,
    pub storage: String,
}

/// Everything the Farm/Factory editor displays for one bound asset.
#[derive(Debug, Clone)]
pub struct BuildingModel {
    pub kind: BuildingKind,
    pub record_index: usize,
    pub node: NodeId,

    pub guid: String,
    pub name: String,
    pub description: String,
    pub description_guid: String,
    /// Description as loaded; a different text needs its own text GUID.
    pub baseline_description: String,
    /// An export already allocated `description_guid` for the changed text.
    pub description_guid_allocated: bool,
    pub template: String,
    pub object_id: String,
    pub icon_filename: String,
    pub model_filename: String,
    pub model_guid: String,
    pub sound_guid: String,
    pub participant: String,
    pub participant_index: Option<usize>,

    pub regions: [bool; 4],
    pub terrain_index: usize,
    pub add_decal: bool,
    pub fertility_guid: String,
    pub fertility_index: usize,

    pub ingredients: [CostSlot; 6],
    pub maintenance: [CostSlot; 2],
    pub influence_cost_type: String,
    pub influence_cost_points: String,

    pub boosted_industry: bool,
    pub mandatory_industry: bool,
    pub heated: bool,
    pub main_factory: bool,
    pub irrigation: bool,
    pub irrigation_profit: bool,
    pub add_to_productivity: bool,
    pub rail: bool,

    pub output: OutputSlot,
    pub inputs: [OutputSlot; 2],
    pub cycle_time: String,
    pub output_name: String,

    // Farm production-type panel (FARMCREATEPRODUCTIONTYPE 66457-66508).
    pub has_modules: bool,
    pub influence_radius: String,
    pub needed_area_percent: String,
    pub max_workers: String,
    pub worker_pause: String,
    pub num_modules: String,
    pub build_radius: String,
    pub worker_unit: String,
    pub motorizable_type: String,
    pub free_area_type: String,
    pub booster_guid: String,
    pub obj_fert_guid: String,
    pub module_guid: String,
    pub hard_config: String,
    pub cut_tree: bool,

    // Factory slot / production chain.
    pub work_area_index: usize,
    pub chain_guid: String,
    /// Buildings on the chain buttons, in the order of `ModToolTiers` (48791).
    pub tiers: [String; 14],
    pub build_menu_rows: Vec<[String; 7]>,
    pub effect_rows: Vec<[String; 2]>,
    pub incident: [String; 19],
    pub trigger: TriggerState,
    pub cloned: bool,
}

impl BuildingModel {
    pub fn icon_for_participant(&self) -> Option<&'static str> {
        let index = self.participant_index?;
        Some(participant_image(index))
    }

    pub fn display_name(&self) -> &str {
        if self.name.trim().is_empty() {
            &self.guid
        } else {
            &self.name
        }
    }

    pub fn is_mod_guid(&self) -> bool {
        self.guid
            .parse::<u64>()
            .is_ok_and(|value| value >= 1_400_000_000)
    }

    pub fn region_string(&self) -> String {
        let mut parts: Vec<&str> = Vec::new();
        for (index, name) in REGION_NAMES.iter().enumerate() {
            if self.regions[index] {
                parts.push(name);
            }
        }
        parts.join(";")
    }

    /// Tick the regions named in `Moderate;Africa`.
    pub fn set_regions(&mut self, regions: &str) {
        self.regions = REGION_NAMES.map(|name| regions.contains(name));
    }

    /// `CONVERTREGION` 57775-57843: tractor, silo and fertilizer of the region.
    pub fn convert_farm_buildings(&mut self, region: &str) {
        let Some(region) = ["Moderate", "Colony01", "Africa"]
            .iter()
            .position(|name| region.contains(name))
        else {
            return;
        };
        let convert = |guid: &mut String, group: [&str; 3]| {
            let known = group.contains(&guid.as_str());
            let change = known && guid != group[region];
            if change {
                group[region].clone_into(guid);
            }
            change
        };
        if convert(&mut self.booster_guid, ["269837", "269848", "119026"]) {
            "Tractor".clone_into(&mut self.motorizable_type);
        }
        if convert(&mut self.booster_guid, ["269957", "269958", "119025"]) {
            "Silo".clone_into(&mut self.motorizable_type);
        }
        convert(&mut self.obj_fert_guid, ["25240", "25241", "25242"]);
    }

    /// `CONVERTREGION` 57870: timber and bricks, in Africa wanza timber and mud
    /// bricks.
    pub fn convert_materials(&mut self) {
        for slot in &mut self.ingredients {
            let guid = match (slot.guid.as_str(), self.regions[3]) {
                ("114356", false) => "1010196",
                ("114402", false) => "1010205",
                ("1010196", true) => "114356",
                ("1010205", true) => "114402",
                _ => continue,
            };
            guid.clone_into(&mut slot.guid);
        }
    }

    pub fn terrain_xml(&self) -> &'static str {
        TERRAIN_OPTIONS
            .get(self.terrain_index)
            .map(|(_, xml)| *xml)
            .unwrap_or("Terrain")
    }

    /// Read the editor fields for catalog record `record_index`.
    pub fn load(
        loaded: &LoadedCatalog,
        record_index: usize,
        kind: BuildingKind,
        editor_files: Option<&Path>,
        texts: &GameTexts,
        lang: Lang,
    ) -> Result<Self, String> {
        let record = loaded
            .catalog
            .assets
            .get(record_index)
            .ok_or_else(|| format!("asset #{record_index} is outside the catalog"))?;
        let node = loaded
            .index
            .node_for_record(record_index, record)
            .ok_or_else(|| format!("no <Asset> node found for record #{record_index}"))?;
        let document = &loaded.document;
        let text_at = |path: &[&str]| -> String {
            document
                .path_text(node, path)
                .map(|text| text.trim().to_owned())
                .unwrap_or_default()
        };
        let has = |path: &[&str]| document.find_path(node, path).is_some();

        let guid = {
            let value = text_at(&["Values", "Standard", "GUID"]);
            if value.is_empty() {
                record.guid.clone()
            } else {
                value
            }
        };
        let mut name = texts.text_for_id(&guid);
        if name.trim().is_empty() || name == guid {
            // TEXTFORID fallback when the game text cache lacks the key.
            let xml_name = text_at(&["Values", "Standard", "Name"]);
            if !xml_name.is_empty() {
                name = xml_name;
            } else if !record.name.is_empty() {
                name = record.name.clone();
            }
        }
        let template = {
            let value = document
                .child_text(node, "Template")
                .map(|text| text.trim().to_owned())
                .unwrap_or_default();
            if value.is_empty() {
                record.effective_template.clone()
            } else {
                value
            }
        };
        // ZEROFARM (48472) and ZEROFACTORY (50592)
        let object_id = or_default(
            text_at(&["Values", "Standard", "ID"]),
            match kind {
                BuildingKind::Farm => "",
                BuildingKind::Factory => "-",
            },
        );
        let icon_filename = text_at(&["Values", "Standard", "IconFilename"]);
        let description_guid = text_at(&["Values", "Standard", "InfoDescription"]);
        // A building without a description gets a new text GUID (50883).
        let (description_guid, mut description) = if description_guid.is_empty() {
            (free_guid(loaded), String::new())
        } else {
            let mut text = texts.text_for_id(&description_guid);
            if text == description_guid {
                text = find_text_element(loaded, &description_guid)
                    .and_then(|node| document.text_content(node))
                    .map(|text| text.into_owned())
                    .unwrap_or_default();
            }
            (description_guid, text)
        };
        if description.trim().is_empty() {
            // `If GUICtrlRead($IDESC) = "" Then GUICtrlSetData($IDESC, TEXTFORID("11143"))`.
            description = texts.text_for_id("11143");
        }

        // SETREGIONSTRING (47650); a building without regions is Arctic (50912).
        let region_string = text_at(&["Values", "Building", "AssociatedRegions"]);
        let regions = if region_string.is_empty() {
            [false, false, true, false]
        } else {
            REGION_NAMES.map(|region| region_string.contains(region))
        };
        let terrain_index = match text_at(&["Values", "Building", "TerrainType"]).as_str() {
            "Coast" => 1,
            "Water_Excluding_Coast" => 2,
            "Water_Including_Coast" => 3,
            _ => 0,
        };

        // Participants: GETPARTICIPANTNUMFORNAME 50083-50092.
        let participant = text_at(&["Values", "Selection", "ParticipantMessageArcheType"]);
        let participant_index = if participant.is_empty() {
            None
        } else {
            PARTICIPANT_ARCHETYPES
                .iter()
                .position(|entry| entry.contains(participant.as_str()))
        };

        // Fertility list from EditorFiles/_lFertilityAll/xml.list (FFILLFERTILITY).
        let fertilities = fertility_entries(editor_files, texts);
        let needed_fertility = {
            let value = text_at(&["Values", "Factory7", "NeededFertility"]);
            if value == "0" { String::new() } else { value }
        };
        let fertility_index = if needed_fertility.is_empty() {
            0
        } else {
            fertilities
                .iter()
                .position(|(guid, _)| *guid == needed_fertility)
                .map(|index| index + 1)
                .unwrap_or(0)
        };

        let model_filename = text_at(&["Values", "Object", "Variations", "Item", "Filename"]);
        let model_guid = if model_filename.is_empty() {
            String::new()
        } else {
            crate::editor_tools::model_guid_for_file(loaded, editor_files, &model_filename)
                .unwrap_or_default()
        };
        let sound_guid = guid.clone();

        // Costs: XMLGETCOSTSFARMSFACTORIES 51196-51256.
        let mut ingredients: [CostSlot; 6] = std::array::from_fn(|_| CostSlot::default());
        let africa = region_string == "Africa"; // 51214
        if let Some(costs) = document.find_path(node, &["Values", "Cost", "Costs"]) {
            let items: Vec<NodeId> = document.children_named(costs, "Item").collect();
            for (index, item) in items.iter().take(6).enumerate() {
                let ingredient = document
                    .child_text(*item, "Ingredient")
                    .map(|text| text.trim().to_owned())
                    .unwrap_or_default();
                let amount = document
                    .child_text(*item, "Amount")
                    .map(|text| text.trim().to_owned())
                    .unwrap_or_default();
                let ingredient = if ingredient.is_empty() && !amount.is_empty() {
                    default_material(africa, index).to_owned()
                } else {
                    ingredient
                };
                // An entry without an amount is not read (51221).
                if !amount.is_empty() {
                    let none = amount.parse::<f64>().unwrap_or(0.0) as i64 == 0;
                    ingredients[index] = CostSlot {
                        guid: ingredient,
                        amount: if none { String::new() } else { amount },
                    };
                }
            }
        }
        let mut maintenance: [CostSlot; 2] = std::array::from_fn(|_| CostSlot::default());
        if let Some(maintenances) =
            document.find_path(node, &["Values", "Maintenance", "Maintenances"])
        {
            for (index, item) in document
                .children_named(maintenances, "Item")
                .take(2)
                .enumerate()
            {
                maintenance[index] = CostSlot {
                    guid: document
                        .child_text(item, "Product")
                        .map(|text| text.trim().to_owned())
                        .unwrap_or_default(),
                    amount: document
                        .child_text(item, "Amount")
                        .map(|text| text.trim().to_owned())
                        .unwrap_or_default(),
                };
            }
        }
        let influence_cost_type =
            or_default(text_at(&["Values", "Cost", "InfluenceCostType"]), "None");
        let influence_cost_points = text_at(&["Values", "Cost", "InfluenceCostPoints"]);

        // Flags.
        let boosted = text_at(&["Values", "Industrializable", "BoostedByIndustrialization"]);
        let boosted_industry = match kind {
            BuildingKind::Farm => !boosted.is_empty() && boosted != "0",
            // Factory treats an absent node as boosted (50836-50841).
            BuildingKind::Factory => boosted != "0",
        };
        let mandatory_industry =
            text_at(&["Values", "Industrializable", "MandatoryIndustrialization"]) == "1";
        let heated =
            has(&["Values", "Heated"]) && text_at(&["Values", "Heated", "RequiresHeat"]) != "0";
        let main_factory = text_at(&["Values", "FactoryBase", "IsMainFactory"])
            .parse::<i64>()
            .unwrap_or(0)
            == 1;
        let irrigation_enabled =
            text_at(&["Values", "ModuleOwner", "EnableIrrigationFertilizer"]) == "1";
        let irrigation = irrigation_enabled
            && !text_at(&["Values", "ModuleOwner", "IrrigationLevelsWorking"]).contains("NoWater");
        let irrigation_profit = irrigation_enabled
            && !text_at(&["Values", "ModuleOwner", "IrrigationLevelsBoosting"]).is_empty();
        let rail = text_at(&["Values", "LogisticNode", "PathLayers"]).contains("Railway");

        // Outputs / inputs / cycle time.
        let output_guid = text_at(&["Values", "FactoryBase", "FactoryOutputs", "Item", "Product"]);
        let output_amount = text_at(&["Values", "FactoryBase", "FactoryOutputs", "Item", "Amount"]);
        let output_storage = text_at(&[
            "Values",
            "FactoryBase",
            "FactoryOutputs",
            "Item",
            "StorageAmount",
        ]);
        let output =
            if !output_guid.is_empty() && !output_amount.is_empty() && !output_storage.is_empty() {
                OutputSlot {
                    guid: output_guid,
                    amount: output_amount,
                    storage: output_storage,
                }
            } else {
                OutputSlot::default()
            };
        let mut inputs: [OutputSlot; 2] = std::array::from_fn(|_| OutputSlot::default());
        if let Some(factory_inputs) =
            document.find_path(node, &["Values", "FactoryBase", "FactoryInputs"])
        {
            for (index, item) in document
                .children_named(factory_inputs, "Item")
                .take(2)
                .enumerate()
            {
                let guid = document
                    .child_text(item, "Product")
                    .map(|text| text.trim().to_owned())
                    .unwrap_or_default();
                let amount = document
                    .child_text(item, "Amount")
                    .map(|text| text.trim().to_owned())
                    .unwrap_or_default();
                let storage = document
                    .child_text(item, "StorageAmount")
                    .map(|text| text.trim().to_owned())
                    .unwrap_or_default();
                if guid.is_empty() || amount.is_empty() || storage.is_empty() {
                    break; // 50968
                }
                inputs[index] = OutputSlot {
                    guid,
                    amount,
                    storage,
                };
            }
        }
        let cycle_time = or_default(text_at(&["Values", "FactoryBase", "CycleTime"]), "30");
        let output_name = if output.guid.is_empty() {
            String::new()
        } else {
            texts.text_for_id(&output.guid)
        };

        // Farm production-type fields (51333-51571).
        let module_guid = text_at(&[
            "Values",
            "ModuleOwner",
            "ConstructionOptions",
            "Item",
            "ModuleGUID",
        ]);
        let has_modules = !module_guid.is_empty();
        let cut_tree = has(&["Values", "FreeAreaProductivity", "CutTree"])
            && text_at(&["Values", "FreeAreaProductivity", "CutTree"]) != "0";
        let hard_config_raw = text_at(&["Values", "ModuleOwner", "HardFarmsConfig"]);
        let hard_config = if hard_config_raw.is_empty() {
            "0".to_owned()
        } else {
            texts.text_for_id(&hard_config_raw)
        };

        // Factory slot / production chain.
        let work_area = text_at(&["Values", "Slot", "WorkArea"]);
        let work_area_index = WORK_AREAS
            .iter()
            .position(|(id, _)| !id.is_empty() && *id == work_area)
            .unwrap_or(0);
        let chain_guid = {
            let value = text_at(&["ModTool", "ModToolProductionChain"]);
            if value.is_empty() {
                if kind == BuildingKind::Factory {
                    free_guid(loaded)
                } else {
                    guid.clone()
                }
            } else {
                value
            }
        };

        let effect_rows = effect_rows_for(editor_files, &guid, texts, lang);

        // Incident infection chance factors (XMLREADINCIDENTINFECTABLE 50721-50799).
        let mut incident: [String; 19] = std::array::from_fn(|_| String::new());
        for (index, field) in INCIDENT_FIELDS.iter().enumerate() {
            incident[index] = text_at(&[
                "Values",
                "IncidentInfectable",
                "IncidentInfectionChanceFactors",
                field.group,
                field.element,
            ]);
        }
        let trigger = load_trigger_state(editor_files, &guid, texts);
        let add_to_productivity = is_productivity_boosted(editor_files, &guid);

        Ok(Self {
            kind,
            record_index,
            node,
            guid,
            name,
            baseline_description: description.clone(),
            description_guid_allocated: false,
            description,
            description_guid,
            template,
            object_id,
            icon_filename,
            model_filename,
            model_guid,
            sound_guid,
            participant,
            participant_index,
            regions,
            terrain_index,
            add_decal: false,
            fertility_guid: needed_fertility,
            fertility_index,
            ingredients,
            maintenance,
            influence_cost_type,
            influence_cost_points,
            boosted_industry,
            mandatory_industry,
            heated,
            main_factory,
            irrigation,
            irrigation_profit,
            add_to_productivity,
            rail,
            output,
            inputs,
            cycle_time,
            output_name,
            has_modules,
            influence_radius: text_at(&["Values", "FreeAreaProductivity", "InfluenceRadius"]),
            needed_area_percent: text_at(&["Values", "FreeAreaProductivity", "NeededAreaPercent"]),
            max_workers: text_at(&["Values", "FreeAreaProductivity", "MaxWorkerAmount"]),
            worker_pause: text_at(&["Values", "FreeAreaProductivity", "WorkerPause"]),
            num_modules: text_at(&["Values", "ModuleOwner", "ModuleLimits", "Main", "Limit"]),
            build_radius: text_at(&["Values", "ModuleOwner", "ModuleBuildRadius"]),
            worker_unit: text_at(&["Values", "FreeAreaProductivity", "WorkerUnit"]),
            motorizable_type: text_at(&["Values", "Motorizable", "MotorizableType"]),
            free_area_type: text_at(&["Values", "FreeAreaProductivity", "FreeAreaType"]),
            booster_guid: text_at(&["Values", "ModuleOwner", "AdditionalModule"]),
            obj_fert_guid: text_at(&["Values", "ModuleOwner", "FertilizerModuleData", "Module"]),
            module_guid,
            hard_config,
            cut_tree,
            work_area_index,
            chain_guid,
            tiers: Default::default(),
            build_menu_rows: Vec::new(),
            effect_rows,
            incident,
            trigger,
            cloned: false,
        })
    }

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

    /// Write the current value of an input/checkbox/combobox back into the
    /// model. `checked` is used for checkboxes and radio buttons.
    pub fn commit_var(&mut self, var: &str, value: &str, checked: bool) {
        let text = value.trim().to_owned();
        match var {
            "$INAME" => self.name = text,
            "$IDESC" => self.description = value.to_owned(),
            "$IRADIUS" => self.influence_radius = text,
            "$IAREA" => self.needed_area_percent = text,
            "$IMAXWORKERS" => self.max_workers = text,
            "$IWORKERPAUSE" => self.worker_pause = text,
            "$INUMMODULES" => self.num_modules = text,
            "$IFRADIUS" => self.build_radius = text,
            "$IWORKERUNIT" => self.worker_unit = text,
            "$IBOOSTERTYPE" => self.motorizable_type = text,
            "$IBOOSTERGUID" => self.booster_guid = text,
            "$IOBJFERTIGUID" => self.obj_fert_guid = text,
            "$IMODULEGUID" => self.module_guid = text,
            "$IFERTILITYGUID" => self.fertility_guid = text,
            "$IHARDCONFIG" => self.hard_config = text,
            "$IOUTPUTAMOUNT" => self.output.amount = text,
            "$IOUTPUTMAX" => self.output.storage = text,
            "$ICYCLETIME" => self.cycle_time = text,
            "$IOUTPUTGUID" => self.output.guid = text,
            "$IINPUTAMOUNT1" => self.inputs[0].amount = text,
            "$IINPUTAMOUNT2" => self.inputs[1].amount = text,
            "$IINPUTMAX1" => self.inputs[0].storage = text,
            "$IINPUTMAX2" => self.inputs[1].storage = text,
            "$IINPUTGUID1" => self.inputs[0].guid = text,
            "$IINPUTGUID2" => self.inputs[1].guid = text,
            "$IAMOUNT1" => self.ingredients[0].amount = text,
            "$IAMOUNT2" => self.ingredients[1].amount = text,
            "$IAMOUNT3" => self.ingredients[2].amount = text,
            "$IAMOUNT4" => self.ingredients[3].amount = text,
            "$IAMOUNT5" => self.ingredients[4].amount = text,
            "$IAMOUNT6" => self.ingredients[5].amount = text,
            "$IINGREDIENTGUID1" => self.ingredients[0].guid = text,
            "$IINGREDIENTGUID2" => self.ingredients[1].guid = text,
            "$IINGREDIENTGUID3" => self.ingredients[2].guid = text,
            "$IINGREDIENTGUID4" => self.ingredients[3].guid = text,
            "$IINGREDIENTGUID5" => self.ingredients[4].guid = text,
            "$IINGREDIENTGUID6" => self.ingredients[5].guid = text,
            "$IMAINTENANCEAMOUNT1" => self.maintenance[0].amount = text,
            "$IMAINTENANCEAMOUNT2" => self.maintenance[1].amount = text,
            "$IMAINTENANCEGUID1" => self.maintenance[0].guid = text,
            "$IMAINTENANCEGUID2" => self.maintenance[1].guid = text,
            "$IINFLUENCECOSTPOINTS" => self.influence_cost_points = text,
            "$LBFRESHPRODCHAIN" => self.chain_guid = text,
            "$IBUILDMENUGUID" => {}
            "$CMODERATE" => self.regions[0] = checked,
            "$CCOLONY01" => self.regions[1] = checked,
            "$CARCTIC" => self.regions[2] = checked,
            "$CAFRICA" => self.regions[3] = checked,
            "$CADDDECAL" => self.add_decal = checked,
            "$CELECTRICITYPROFIT" => self.boosted_industry = checked,
            "$CELECTRICITY" => self.mandatory_industry = checked,
            "$CHEAT" => self.heated = checked,
            "$MAINFACTORYCHECK" => self.main_factory = checked,
            "$CIRRIGATION" => self.irrigation = checked,
            "$CIRRIGATIONPROFIT" => self.irrigation_profit = checked,
            "$CADDTOPRODUCTIVITYINCREASE" => self.add_to_productivity = checked,
            "$CRAILROAD" => self.rail = checked,
            "$CHASMODULES" => {
                if checked {
                    self.has_modules = true;
                }
            }
            "$CHASRANGE" => {
                if checked {
                    self.has_modules = false;
                }
            }
            "$CCUTTREE" => self.cut_tree = checked,
            other => {
                if let Some(index) = INCIDENT_FIELDS.iter().position(|field| field.var == other) {
                    self.incident[index] = value.to_owned();
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Selection helpers used by the editor app
// ---------------------------------------------------------------------------

/// Friendly participant names in the original order (English default, German
/// when `--lang de` is active), `$ARRPARTICIPANTSFRIENDLY[_GER]` 39255-39256.
pub fn participant_names(lang: Lang) -> &'static [&'static str] {
    match lang {
        Lang::German => &PARTICIPANT_FRIENDLY_DE,
        _ => &PARTICIPANT_FRIENDLY_EN,
    }
}

/// `$ODICTPARTIMG`: participant archetype -> `<archetype>.jpg` in res/.
pub fn participant_image(index: usize) -> &'static str {
    const FILES: [&str; 12] = [
        "Resident_tier01_atWork.jpg",
        "Resident_tier02_atWork.jpg",
        "Resident_tier03_atWork.jpg",
        "Resident_tier04_atWork.jpg",
        "Resident_tier05_atWork.jpg",
        "SA_Resident_tier01_atWork.jpg",
        "SA_Resident_tier02_atWork.jpg",
        "Arctic_Resident_tier01_atWork.jpg",
        "Arctic_Resident_tier02_atWork.jpg",
        "Africa_Resident_tier01.jpg",
        "Africa_Resident_tier02.jpg",
        "Africa_Resident_tier03.jpg",
    ];
    FILES.get(index).copied().unwrap_or("")
}

/// `$QMININGAREASTAGS`: Slot/SlotType for a work area index.
pub fn work_area_tag(index: usize) -> &'static str {
    const TAGS: [&str; 14] = [
        "", "Clay", "Coal", "Iron", "Tin", "Copper", "Cement", "GoldOre", "GoldOre", "River",
        "River", "River", "SAGas", "Bauxite",
    ];
    TAGS.get(index).copied().unwrap_or("")
}

/// `FFILLFERTILITY` 62779-62787: "no fertility" plus one entry per line of
/// `EditorFiles/_lFertilityAll/xml.list`, labelled with `TEXTFORID(GUID)`.
pub fn fertility_entries(editor_files: Option<&Path>, texts: &GameTexts) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    let Some(editor_files) = editor_files else {
        return entries;
    };
    let Ok(contents) = fs::read_to_string(editor_files.join("_lFertilityAll").join("xml.list"))
    else {
        return entries;
    };
    for line in contents.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some((guid, _name)) = parse_list_file_name(line) {
            entries.push((guid.clone(), texts.text_for_id(&guid)));
        }
    }
    entries
}

/// Options for the `$CBFERTILITY` combo: no_fertility + fertility entries.
pub fn fertility_combo_items(
    editor_files: Option<&Path>,
    texts: &GameTexts,
    lang: Lang,
) -> Vec<(String, String)> {
    let mut items = vec![(String::new(), translate(lang, "no_fertility"))];
    items.extend(fertility_entries(editor_files, texts));
    items
}

/// `$CBPARTICIPANTS` items.
pub fn participant_combo_items(lang: Lang) -> Vec<String> {
    participant_names(lang)
        .iter()
        .map(|name| (*name).to_owned())
        .collect()
}

/// `$CBTERRAINTYPE` items (FARM_EDITOR 71802-71805).
pub fn terrain_combo_items(lang: Lang) -> Vec<String> {
    TERRAIN_OPTIONS
        .iter()
        .map(|(label, _)| translate(lang, label))
        .collect()
}

/// `$CBWORKAREAS` items (CREATEFACTORYGUI 62885-62889).
pub fn work_area_combo_items(lang: Lang) -> Vec<String> {
    WORK_AREAS
        .iter()
        .map(|(_, text)| translate(lang, text))
        .collect()
}

/// `CONVERTGUID` (57732): the workforce of a building in `region`, and the
/// participant this region belongs to. Goods that are no workforce stay; with
/// several regions the workforce is removed.
pub fn workforce_for_region(
    guid: &str,
    region: &str,
    workforce: &[String],
) -> (String, Option<usize>) {
    const REGIONS: [(&str, usize, &[&str]); 4] = [
        (
            "Moderate",
            0,
            &[
                "1010052", "1010115", "1010116", "1010117", "1010128", "124478",
            ],
        ),
        ("Colony01", 5, &["1010366", "1010367"]),
        ("Arctic", 7, &["112653", "112654"]),
        ("Africa", 9, &["114340", "114341"]),
    ];
    if !workforce.iter().any(|known| known == guid) {
        return (guid.to_owned(), None);
    }
    if region.contains(';') {
        return (String::new(), None);
    }
    match REGIONS.iter().find(|(name, ..)| *name == region) {
        Some((_, participant, own)) => {
            let new = if own.contains(&guid) { guid } else { own[0] };
            (new.to_owned(), Some(*participant))
        }
        None => (guid.to_owned(), None),
    }
}

/// `GETEFFECTLISTS` 47450-47471: scan `_lEffects/*.xml` for the object GUID and
/// return `TEXTFORID(id)|id` rows. The recovered cache directory is empty, so
/// this is empty unless the user populates it.
pub fn effect_rows_for(
    editor_files: Option<&Path>,
    object_guid: &str,
    texts: &GameTexts,
    _lang: Lang,
) -> Vec<[String; 2]> {
    let mut rows = Vec::new();
    let Some(editor_files) = editor_files else {
        return rows;
    };
    let Ok(entries) = fs::read_dir(editor_files.join("_lEffects")) else {
        return rows;
    };
    let needle = format!("<GUID>{object_guid}</GUID>");
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.ends_with(".xml") {
            continue;
        }
        let Ok(contents) = fs::read_to_string(entry.path()) else {
            continue;
        };
        if contents.contains(&needle) {
            let stem = name.trim_end_matches(".xml").to_owned();
            let id = stem.split(" [").next().unwrap_or(&stem).trim().to_owned();
            if !rows.iter().any(|row: &[String; 2]| row[1] == id) {
                rows.push([texts.text_for_id(&id), id]);
            }
        }
    }
    rows
}

/// The ModOps document of `SAVEFARM` (54053) / `SAVEFACTORY7` (53456) around
/// the asset: an original building is replaced, an own one is added.
pub fn modops_wrapper(kind: BuildingKind, guid: &str, author: &str, asset_xml: &str) -> String {
    let note = match kind {
        BuildingKind::Farm => "",
        BuildingKind::Factory => "<!-- ModTool Factory -->\n",
    };
    let own = guid
        .parse::<u64>()
        .is_ok_and(|value| value >= MOD_GUID_BASE);
    let open = if own {
        "<ModOp GUID='100451' Type=\"addNextSibling\">".to_owned()
    } else {
        format!("<ModOp GUID='{guid}' Type=\"replace\" Path=\"/\">")
    };
    let author = author.replace("--", "-");
    format!(
        "<?xml version=\"1.0\"?>\n<!-- Author: {author} -->\n<ModOps>\n{note}{open}\n{asset_xml}\n</ModOp>\n</ModOps>\n"
    )
}

fn or_default(value: String, default: &str) -> String {
    if value.is_empty() {
        default.to_owned()
    } else {
        value
    }
}

fn default_material(africa: bool, index: usize) -> &'static str {
    const MODERATE: [&str; 6] = [
        "1010017", "1010196", "1010205", "1010218", "1010207", "1010202",
    ];
    const AFRICA: [&str; 6] = [
        "1010017", "114356", "114402", "1010207", "1010218", "1010196",
    ];
    if africa {
        AFRICA.get(index).copied().unwrap_or("")
    } else {
        MODERATE.get(index).copied().unwrap_or("")
    }
}

// ---------------------------------------------------------------------------
// DOM helpers (same shape as product.rs, kept local to this module)
// ---------------------------------------------------------------------------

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constants_match_the_original_arrays() {
        assert_eq!(PARTICIPANT_ARCHETYPES.len(), 12);
        assert_eq!(participant_names(Lang::English)[0], "Farmer");
        assert_eq!(participant_names(Lang::German)[0], "Bauer");
        assert_eq!(participant_image(0), "Resident_tier01_atWork.jpg");
        assert_eq!(WORK_AREAS[1], ("100418", "clay"));
        assert_eq!(work_area_tag(9), "River");
        assert_eq!(TERRAIN_OPTIONS[3].1, "Water_Including_Coast");
        assert_eq!(INCIDENT_FIELDS.len(), 19);
        assert_eq!(INCIDENT_FIELDS[17].var, "$IILLNESSHAPPINESSMIN");
    }

    #[test]
    fn workforce_follows_the_region() {
        let list = ["1010052", "1010117", "114340"].map(str::to_owned);
        let convert = |guid, region| workforce_for_region(guid, region, &list);
        assert_eq!(convert("1010117", "Africa"), ("114340".into(), Some(9)));
        assert_eq!(convert("1010117", "Moderate"), ("1010117".into(), Some(0)));
        assert_eq!(convert("1010117", "Moderate;Africa"), (String::new(), None));
        assert_eq!(convert("1010017", "Africa"), ("1010017".into(), None));
        assert_eq!(convert("1010117", ""), ("1010117".into(), None));
    }
}

/// `ISPRODBOOSTENABLED` (66052): the workforce menu lists the factory.
fn is_productivity_boosted(editor_files: Option<&Path>, guid: &str) -> bool {
    editor_files
        .map(|dir| dir.join("WorkforceMenu/25000087 [WorkforceMenu].xml"))
        .and_then(|file| std::fs::read(file).ok())
        .is_some_and(|bytes| {
            String::from_utf8_lossy(&bytes).contains(&format!("<Factory>{guid}</Factory>"))
        })
}
