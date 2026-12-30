//! Farm / Factory data model over the new Rust engine.
//!
//! Field mapping follows `LOADFARMXML_INTERNAL` (51291-51628),
//! `LOADFACTORYXML_INTERNAL` (50839-51047), `XMLREADINCIDENTINFECTABLE`
//! (50721-50799), `FFILLFERTILITY` (62779-62787), `XMLGETCOSTSFARMSFACTORIES`
//! (51196-51256) and the XML writes of `SAVEFARM` (54004-54335) /
//! `SAVEFACTORY7` (53413-53738) / `XML_MAKESAVEINCIDENTINFECTABLE`
//! (53780-53885) / `XMLOUTPUTTERRAINTYPE` (59358-59388).
//!
//! Everything is read from and written to the `modtool-core` DOM; the model is
//! the editor's in-memory state until Export serializes the modified asset as
//! a ModOps XML file and opens the native F14 `CREATEMOD` dialog
//! (`createmod_ui::open_create_mod`, which packages the mod with `package_mod`
//! and optionally installs it). `--auto-save` writes only the raw ModOps XML.

use std::fs;
use std::path::Path;

use modtool_core::asset_xml::{Document, NodeId};

use crate::form::{Lang, translate};
use crate::loader::LoadedCatalog;
use crate::product::{
    TriggerState, find_text_element, free_guid, load_trigger_state, parse_list_file_name,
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
    pub description_node: Option<NodeId>,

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
        let merged = crate::loader::merged_asset(editor_files, &record.guid);
        let (document, node) = match &merged {
            Some((document, node)) => (document, *node),
            None => (&loaded.document, node),
        };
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
        let object_id = text_at(&["Values", "Standard", "ID"]);
        let icon_filename = text_at(&["Values", "Standard", "IconFilename"]);
        let description_guid = text_at(&["Values", "Standard", "InfoDescription"]);
        let description_node = find_text_element(loaded, &description_guid);
        let mut description = if description_guid.is_empty() {
            String::new()
        } else {
            texts.text_for_id(&description_guid)
        };
        if description == description_guid {
            description = description_node
                .and_then(|text_node| document.text_content(text_node))
                .map(|text| text.into_owned())
                .unwrap_or_default();
        }
        if description.trim().is_empty() {
            // `If GUICtrlRead($IDESC) = "" Then GUICtrlSetData($IDESC, TEXTFORID("11143"))`.
            description = texts.text_for_id("11143");
        }

        let mut regions = [false; 4];
        if has(&["Values", "Building", "AssociatedRegions"]) {
            let region_string = text_at(&["Values", "Building", "AssociatedRegions"]);
            if region_string.is_empty() {
                regions[2] = true; // SETREGIONSTRING("Arctic")
            } else {
                for (index, region) in REGION_NAMES.iter().enumerate() {
                    regions[index] = region_string.contains(region);
                }
            }
        }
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

        // Model: `GETMODELID($FILENAME)` uses the EditorFiles/_tAll cache; when
        // the cache is missing the filename is kept and displayed verbatim.
        let model_filename = text_at(&["Values", "Object", "Variations", "Item", "Filename"]);
        let model_guid = if model_filename.is_empty() {
            String::new()
        } else {
            resolve_model_guid(editor_files, &model_filename).unwrap_or_default()
        };
        let sound_guid = guid.clone();

        // Costs: XMLGETCOSTSFARMSFACTORIES 51196-51256.
        let mut ingredients: [CostSlot; 6] = std::array::from_fn(|_| CostSlot::default());
        let africa = regions[3];
        // The source reads Items by index; pick them directly from the DOM.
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
                ingredients[index] = CostSlot {
                    guid: ingredient,
                    amount: if amount.parse::<f64>().unwrap_or(0.0) == 0.0 {
                        String::new()
                    } else {
                        amount
                    },
                };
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
        let influence_cost_type = text_at(&["Values", "Cost", "InfluenceCostType"]);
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
                if !guid.is_empty() && !amount.is_empty() && !storage.is_empty() {
                    inputs[index] = OutputSlot {
                        guid,
                        amount,
                        storage,
                    };
                }
            }
        }
        let cycle_time = text_at(&["Values", "FactoryBase", "CycleTime"]);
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
            String::new()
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
            let value = text_at(&["Values", "ModTool", "ModToolProductionChain"]);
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

        let build_menu_rows =
            build_menu_rows_for(editor_files, &guid, &chain_guid, kind, texts, lang);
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
            description_node,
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
            build_menu_rows,
            effect_rows,
            incident,
            trigger,
            cloned: false,
        })
    }

    /// Write every mapped editor field into the bound DOM (the XML side of
    /// `SAVEFARM` / `SAVEFACTORY7`). Returns notes for source save steps that
    /// are not represented in this XML write (build-menu ModOps /
    /// `AddToProductivity`, `SoundEmitter` copy, region/fertility helpers);
    /// the F14 export flow (`createmod_ui` → `packaging::package_mod`)
    /// handles the mod folder, `modtool.tag`, icon copy and `SAVELANGUAGES`
    /// texts separately.
    pub fn write_all(&self, document: &mut Document) -> Result<Vec<String>, String> {
        let node = self.node;
        let mut notes: Vec<String> = Vec::new();

        // Standard/*.
        set_path_text(document, node, &["Values", "Standard", "GUID"], &self.guid)?;
        set_path_text(document, node, &["Values", "Standard", "Name"], &self.name)?;
        let clean_name = clean_icon_name(&self.name);
        set_path_text(
            document,
            node,
            &["Values", "Standard", "IconFilename"],
            &format!("data/modgraphics/icons/icon_{clean_name}.png"),
        )?;
        if !self.description_guid.is_empty() {
            set_path_text(
                document,
                node,
                &["Values", "Standard", "InfoDescription"],
                &self.description_guid,
            )?;
        }
        if self.object_id.is_empty() || self.object_id == "-" {
            remove_path(document, node, &["Values", "Standard", "ID"])?;
        } else {
            set_path_text(
                document,
                node,
                &["Values", "Standard", "ID"],
                &self.object_id,
            )?;
        }
        if let Some(description_node) = self.description_node {
            if !self.description.is_empty() {
                document
                    .set_text_content(description_node, &self.description)
                    .map_err(|error| error.to_string())?;
            }
        }
        // Template is kept from the loaded asset (SAVEFARM/SAVEFACTORY7 write
        // $LOADEDTEMPLATE or the default template for the editor).

        // Building/AssociatedRegions + terrain (XMLOUTPUTTERRAINTYPE).
        set_path_text(
            document,
            node,
            &["Values", "Building", "AssociatedRegions"],
            &self.region_string(),
        )?;
        set_path_text(
            document,
            node,
            &["Values", "Building", "TerrainType"],
            self.terrain_xml(),
        )?;
        let (decal, invisible, base_tiles) = if self.add_decal && self.terrain_index > 0 {
            if self.region_string().contains("Arctic") {
                ("114826", "113478", "1")
            } else {
                ("100446", "102459", "1")
            }
        } else {
            ("0", "0", "0")
        };
        set_path_text(
            document,
            node,
            &["Values", "Blocking", "GroundDecalAsset"],
            decal,
        )?;
        if self.add_decal && self.terrain_index > 0 {
            set_path_text(
                document,
                node,
                &["Values", "Blocking", "GroundDecalInvisible"],
                invisible,
            )?;
        } else {
            set_path_text(
                document,
                node,
                &["Values", "Blocking", "GroundDecalAssetExtra"],
                "0",
            )?;
            set_path_text(
                document,
                node,
                &["Values", "Blocking", "GroundDecalInvisible"],
                invisible,
            )?;
        }
        set_path_text(
            document,
            node,
            &["Values", "Blocking", "HasBuildingBaseTiles"],
            base_tiles,
        )?;

        // Cost/Costs rebuilt from the six ingredient slots.
        remove_path(document, node, &["Values", "Cost", "Costs"])?;
        let costs = ensure_path(document, node, &["Values", "Cost", "Costs"])?;
        for slot in &self.ingredients {
            if slot.guid.is_empty() {
                continue;
            }
            let item = append_item(document, costs, "Item")?;
            set_path_text(document, item, &["Ingredient"], &slot.guid)?;
            set_path_text(document, item, &["Amount"], &slot.amount)?;
        }
        if self.influence_cost_type.trim().is_empty() {
            remove_path(document, node, &["Values", "Cost", "InfluenceCostType"])?;
        } else {
            set_path_text(
                document,
                node,
                &["Values", "Cost", "InfluenceCostType"],
                &self.influence_cost_type,
            )?;
        }
        if self.influence_cost_points.trim().is_empty() {
            remove_path(document, node, &["Values", "Cost", "InfluenceCostPoints"])?;
        } else {
            set_path_text(
                document,
                node,
                &["Values", "Cost", "InfluenceCostPoints"],
                &self.influence_cost_points,
            )?;
        }

        // Object/Variations/Item/Filename (when a model is chosen).
        if !self.model_filename.is_empty() {
            remove_path(document, node, &["Values", "Object", "Variations"])?;
            let variations = ensure_path(document, node, &["Values", "Object", "Variations"])?;
            let item = append_item(document, variations, "Item")?;
            set_path_text(document, item, &["Filename"], &self.model_filename)?;
        }

        // Participant archetype.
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

        // Factory7/NeededFertility.
        if self.fertility_guid.is_empty() || self.fertility_index == 0 {
            remove_path(document, node, &["Values", "Factory7", "NeededFertility"])?;
        } else {
            set_path_text(
                document,
                node,
                &["Values", "Factory7", "NeededFertility"],
                &self.fertility_guid,
            )?;
        }

        // FactoryBase: IsMainFactory, FactoryOutputs, CycleTime, FactoryInputs.
        set_path_text(
            document,
            node,
            &["Values", "FactoryBase", "IsMainFactory"],
            if self.main_factory { "1" } else { "0" },
        )?;
        remove_path(document, node, &["Values", "FactoryBase", "FactoryOutputs"])?;
        let outputs = ensure_path(document, node, &["Values", "FactoryBase", "FactoryOutputs"])?;
        if !self.output.guid.is_empty() {
            let item = append_item(document, outputs, "Item")?;
            set_path_text(document, item, &["Product"], &self.output.guid)?;
            set_path_text(document, item, &["Amount"], &self.output.amount)?;
            set_path_text(document, item, &["StorageAmount"], &self.output.storage)?;
        }
        let cycle = if self.cycle_time.trim().is_empty() {
            "30"
        } else {
            self.cycle_time.as_str()
        };
        set_path_text(
            document,
            node,
            &["Values", "FactoryBase", "CycleTime"],
            cycle,
        )?;
        if self.kind == BuildingKind::Factory {
            remove_path(document, node, &["Values", "FactoryBase", "FactoryInputs"])?;
            let factory_inputs =
                ensure_path(document, node, &["Values", "FactoryBase", "FactoryInputs"])?;
            for input in &self.inputs {
                if input.guid.is_empty() {
                    continue;
                }
                let item = append_item(document, factory_inputs, "Item")?;
                set_path_text(document, item, &["Product"], &input.guid)?;
                set_path_text(document, item, &["Amount"], &input.amount)?;
                set_path_text(document, item, &["StorageAmount"], &input.storage)?;
            }
            // LogisticNode/PathLayers (SAVEFACTORY7 53613-53618).
            if self.rail {
                set_path_text(
                    document,
                    node,
                    &["Values", "LogisticNode", "PathLayers"],
                    "Street;Railway",
                )?;
            } else {
                remove_path(document, node, &["Values", "LogisticNode"])?;
                let logistic = ensure_path(document, node, &["Values", "LogisticNode"])?;
                let _ = logistic;
            }
            // Slot/WorkArea for SlotFactory templates (53550-53566).
            if self.template.contains("SlotFactoryBuilding7") {
                remove_path(document, node, &["Values", "Slot"])?;
                let slot = ensure_path(document, node, &["Values", "Slot"])?;
                if self.work_area_index != 0 {
                    if let Some((id, _)) = WORK_AREAS.get(self.work_area_index) {
                        let tag = work_area_tag(self.work_area_index);
                        set_path_text(document, slot, &["SlotType"], tag)?;
                        set_path_text(document, slot, &["WorkArea"], id)?;
                    }
                }
                match self.work_area_index {
                    10 | 11 => {
                        set_path_text(document, slot, &["WorkAreaPathSnapDummy"], "slot_main")?;
                        set_path_text(document, slot, &["WorkAreaSupportsLogistic"], "1")?;
                    }
                    9 => {
                        set_path_text(document, slot, &["WorkAreaPathSnapDummy"], "slot_station")?;
                        set_path_text(document, slot, &["SnapsToSlot"], "1")?;
                    }
                    _ => {}
                }
            }
        }

        // Maintenance/Maintenances rebuilt from two slots (InactiveAmount = Amount/2,
        // SAVEFARM 54253-54265 / SAVEFACTORY7 53622-53639).
        remove_path(document, node, &["Values", "Maintenance"])?;
        let maintenance = ensure_path(document, node, &["Values", "Maintenance", "Maintenances"])?;
        for slot in &self.maintenance {
            if slot.guid.is_empty() {
                continue;
            }
            let item = append_item(document, maintenance, "Item")?;
            set_path_text(document, item, &["Product"], &slot.guid)?;
            set_path_text(document, item, &["Amount"], &slot.amount)?;
            let inactive = slot.amount.parse::<f64>().unwrap_or(0.0) / 2.0;
            set_path_text(
                document,
                item,
                &["InactiveAmount"],
                &format!("{}", inactive.trunc() as i64),
            )?;
        }

        // Industrializable flags.
        ensure_path(document, node, &["Values", "Industrializable"])?;
        set_path_text(
            document,
            node,
            &["Values", "Industrializable", "MandatoryIndustrialization"],
            if self.mandatory_industry { "1" } else { "0" },
        )?;
        set_path_text(
            document,
            node,
            &["Values", "Industrializable", "BoostedByIndustrialization"],
            if self.boosted_industry { "1" } else { "0" },
        )?;

        // Heated.
        remove_path(document, node, &["Values", "Heated"])?;
        let heated = ensure_path(document, node, &["Values", "Heated"])?;
        if self.heated {
            set_path_text(document, heated, &["RequiresHeat"], "1")?;
            set_path_text(document, heated, &["MissingHeatInfolayer"], "116919")?;
        } else {
            set_path_text(document, heated, &["RequiresHeat"], "0")?;
        }

        // Farm production-type panel: ModuleOwner vs FreeAreaProductivity
        // (SAVEFARM 54159-54245).
        if self.kind == BuildingKind::Farm {
            if self.has_modules {
                remove_path(document, node, &["Values", "FreeAreaProductivity"])?;
                set_path_text(
                    document,
                    node,
                    &["Values", "ModuleOwner", "FertilizerModuleData", "Module"],
                    &self.obj_fert_guid,
                )?;
                if self.obj_fert_guid.is_empty() {
                    remove_path(
                        document,
                        node,
                        &["Values", "ModuleOwner", "FertilizerModuleData"],
                    )?;
                }
                if self.booster_guid.is_empty() {
                    remove_path(
                        document,
                        node,
                        &["Values", "ModuleOwner", "AdditionalModule"],
                    )?;
                } else {
                    set_path_text(
                        document,
                        node,
                        &["Values", "ModuleOwner", "AdditionalModule"],
                        &self.booster_guid,
                    )?;
                }
                let fr = if self.build_radius.parse::<i64>().unwrap_or(0) == 0 {
                    "0"
                } else {
                    self.build_radius.as_str()
                };
                set_path_text(
                    document,
                    node,
                    &["Values", "ModuleOwner", "ModuleBuildRadius"],
                    fr,
                )?;
                remove_path(document, node, &["Values", "ModuleOwner", "ModuleLimits"])?;
                set_path_text(
                    document,
                    node,
                    &["Values", "ModuleOwner", "ModuleLimits", "Main", "Limit"],
                    &self.num_modules,
                )?;
                remove_path(
                    document,
                    node,
                    &["Values", "ModuleOwner", "ConstructionOptions"],
                )?;
                set_path_text(
                    document,
                    node,
                    &[
                        "Values",
                        "ModuleOwner",
                        "ConstructionOptions",
                        "Item",
                        "ModuleGUID",
                    ],
                    &self.module_guid,
                )?;
                if !self.motorizable_type.is_empty() {
                    set_path_text(
                        document,
                        node,
                        &["Values", "Motorizable", "MotorizableType"],
                        &self.motorizable_type,
                    )?;
                } else {
                    remove_path(document, node, &["Values", "Motorizable"])?;
                }
                if self.irrigation {
                    set_path_text(
                        document,
                        node,
                        &["Values", "ModuleOwner", "EnableIrrigationFertilizer"],
                        "1",
                    )?;
                    set_path_text(
                        document,
                        node,
                        &["Values", "ModuleOwner", "IrrigationLevelsWorking"],
                        "LowWater;MediumWater;HighWater;FullWater",
                    )?;
                    set_path_text(
                        document,
                        node,
                        &[
                            "Values",
                            "ModuleOwner",
                            "AmountNonIrrigatedModulesRequiredForInfolayer",
                        ],
                        "4",
                    )?;
                    set_path_text(
                        document,
                        node,
                        &["Values", "ModuleOwner", "MissingIrrigationInfolayerIcon"],
                        "125036",
                    )?;
                    if self.irrigation_profit {
                        set_path_text(
                            document,
                            node,
                            &["Values", "ModuleOwner", "IrrigationLevelsBoosting"],
                            "LowWater;MediumWater;HighWater;FullWater",
                        )?;
                        set_path_text(
                            document,
                            node,
                            &[
                                "Values",
                                "ModuleOwner",
                                "MaxProductivityBoostForBoostedModules",
                            ],
                            "100",
                        )?;
                    } else {
                        remove_path(
                            document,
                            node,
                            &["Values", "ModuleOwner", "IrrigationLevelsBoosting"],
                        )?;
                    }
                } else {
                    set_path_text(
                        document,
                        node,
                        &["Values", "ModuleOwner", "EnableIrrigationFertilizer"],
                        "0",
                    )?;
                }
            } else {
                remove_path(document, node, &["Values", "ModuleOwner"])?;
                self.save_free_area(document)?;
                if !self.motorizable_type.is_empty() {
                    set_path_text(
                        document,
                        node,
                        &["Values", "Motorizable", "MotorizableType"],
                        &self.motorizable_type,
                    )?;
                } else {
                    remove_path(document, node, &["Values", "Motorizable"])?;
                }
            }
        }

        // IncidentInfectable rebuilt from the 19 fields
        // (XML_MAKESAVEINCIDENTINFECTABLE 53780-53885).
        remove_path(document, node, &["Values", "IncidentInfectable"])?;
        let incident = ensure_path(
            document,
            node,
            &[
                "Values",
                "IncidentInfectable",
                "IncidentInfectionChanceFactors",
            ],
        )?;
        for (index, field) in INCIDENT_FIELDS.iter().enumerate() {
            let value = self.incident[index].trim();
            if value.is_empty() {
                continue;
            }
            let group = ensure_child(document, incident, field.group)?;
            let element = ensure_child(document, group, field.element)?;
            document
                .set_text_content(element, value)
                .map_err(|error| error.to_string())?;
        }

        // Notes: source save steps not represented in this XML asset write.
        notes.push(
            "language text export (ADDTHISTEXT/SAVELANGUAGES) and new description GUID allocation"
                .to_owned(),
        );
        notes.push("mod folder creation (CREATEMOD), modtool.tag and icon export".to_owned());
        notes.push(
            "build-menu ModOps (Menu array / production chain ModOps) and AddToProductivity ModOp"
                .to_owned(),
        );
        notes.push("SoundEmitter copy from the selected sound asset (COPYSECTIONXML)".to_owned());
        notes.push("region/fertility helper ModOps and language/quick-save files".to_owned());
        Ok(notes)
    }

    fn save_free_area(&self, document: &mut Document) -> Result<bool, String> {
        let node = self.node;
        remove_path(document, node, &["Values", "FreeAreaProductivity"])?;
        let free = ensure_path(document, node, &["Values", "FreeAreaProductivity"])?;
        let set = |document: &mut Document,
                   parent: NodeId,
                   name: &str,
                   value: &str|
         -> Result<(), String> {
            let element = ensure_child(document, parent, name)?;
            document
                .set_text_content(element, value)
                .map_err(|error| error.to_string())
        };
        let num_or = |value: &str, default: &str| {
            if value.trim().is_empty() {
                default.to_owned()
            } else {
                value.trim().to_owned()
            }
        };
        set(
            document,
            free,
            "InfluenceRadius",
            &num_or(&self.influence_radius, "0"),
        )?;
        set(
            document,
            free,
            "NeededAreaPercent",
            &num_or(&self.needed_area_percent, "0"),
        )?;
        set(
            document,
            free,
            "MaxWorkerAmount",
            &num_or(&self.max_workers, "0"),
        )?;
        set(
            document,
            free,
            "WorkerPause",
            &num_or(&self.worker_pause, "0"),
        )?;
        if !self.worker_unit.is_empty() {
            set(document, free, "WorkerUnit", &self.worker_unit)?;
        }
        set(
            document,
            free,
            "FreeAreaType",
            &num_or(&self.free_area_type, "1"),
        )?;
        set(
            document,
            free,
            "CutTree",
            if self.cut_tree { "1" } else { "0" },
        )?;
        Ok(true)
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
        Lang::English => &PARTICIPANT_FRIENDLY_EN,
        Lang::German => &PARTICIPANT_FRIENDLY_DE,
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

/// `GETMODELID` 47529-47547: find `<GUID> [name].xml` under `_tAll` whose XML
/// contains `<Filename>{filename}</Filename>`. Returns the GUID, if cached.
fn resolve_model_guid(editor_files: Option<&Path>, filename: &str) -> Option<String> {
    let editor_files = editor_files?;
    let dir = editor_files.join("_tAll");
    let entries = fs::read_dir(&dir).ok()?;
    let needle = format!("<Filename>{filename}</Filename>");
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("xml") {
            continue;
        }
        let name = path.file_name()?.to_string_lossy().to_string();
        let Ok(contents) = fs::read_to_string(&path) else {
            continue;
        };
        if contents.contains(&needle) {
            return parse_list_file_name(&name).map(|(guid, _)| guid);
        }
    }
    None
}

/// `MENUSUSING` 47590-47622 + `GETPRODCHAIN`, using the recovered EditorFiles
/// caches. The shipped cache has `_lMenuAll/xml.list` but no menu XML files,
/// so this yields no rows unless the cache is populated (same as the original
/// in this distribution).
pub fn build_menu_rows_for(
    editor_files: Option<&Path>,
    object_guid: &str,
    chain_guid: &str,
    _kind: BuildingKind,
    texts: &GameTexts,
    lang: Lang,
) -> Vec<[String; 7]> {
    let mut rows = Vec::new();
    let Some(editor_files) = editor_files else {
        return rows;
    };
    let Ok(contents) = fs::read_to_string(editor_files.join("_lMenuAll").join("xml.list")) else {
        return rows;
    };
    let search = format!("<Building>{chain_guid}</Building>");
    for line in contents.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((menu_guid, _name)) = parse_list_file_name(line) else {
            continue;
        };
        let Some(xml) = find_cache_file(editor_files, &menu_guid) else {
            continue;
        };
        if !xml.contains(&search) {
            continue;
        }
        rows.push([
            texts.text_for_id(&menu_guid),
            translate(lang, "replace"),
            texts.text_for_id(chain_guid),
            menu_guid.clone(),
            chain_guid.to_owned(),
            "2".to_owned(),
            "1".to_owned(),
        ]);
    }
    let _ = object_guid;
    rows
}

/// Find a menu XML file by GUID in the EditorFiles cache layers the original
/// searches (`_lMenuAll`, `_lGlobalBuildMenu`, ...).
fn find_cache_file(editor_files: &Path, guid: &str) -> Option<String> {
    for layer in [
        "_lMenuAll",
        "_lGlobalBuildMenu",
        "_lMenuTown",
        "_lMenuGoods",
        "_lMenuMODs",
    ] {
        let dir = editor_files.join(layer);
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with(&format!("{guid} ["))
                && name.ends_with(".xml")
                && let Ok(contents) = fs::read_to_string(entry.path())
            {
                return Some(contents);
            }
        }
    }
    None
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

/// `CLEANSTRING` for the generated icon filename on save.
fn clean_icon_name(name: &str) -> String {
    name.chars()
        .map(|ch| {
            if ch.is_alphanumeric() || ch == '_' || ch == '-' {
                ch
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim_matches('_')
        .to_lowercase()
}

/// Wrap a serialized `<Asset>` in the ModOps envelope written by `SAVEFARM`
/// (54053-54059) / `SAVEFACTORY7` (53456-53463): existing assets use
/// `Type="replace" Path="/"`, mod-range GUIDs use
/// `Type="addNextSibling"` with anchor 100451.
pub fn modops_wrapper(kind: BuildingKind, guid: &str, asset_xml: &str) -> String {
    let mut output = String::new();
    output.push_str("<?xml version=\"1.0\"?>\n");
    output.push_str("<!-- Author: Pogobuckel -->\n");
    output.push_str("<ModOps>\n");
    if kind == BuildingKind::Factory {
        output.push_str("<!-- ModTool Factory -->\n");
    }
    let is_new = guid
        .parse::<u64>()
        .is_ok_and(|value| value >= 1_400_000_000);
    if is_new {
        output.push_str("<ModOp GUID='100451' Type=\"addNextSibling\">\n");
    } else {
        output.push_str(&format!(
            "<ModOp GUID='{guid}' Type=\"replace\" Path=\"/\">\n"
        ));
    }
    output.push_str(asset_xml);
    output.push_str("\n</ModOp>\n</ModOps>\n");
    output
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
    fn icon_name_cleaning_is_filename_safe() {
        assert_eq!(clean_icon_name("Grain Farm!"), "grain_farm");
        assert_eq!(clean_icon_name("agriculture_01"), "agriculture_01");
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
