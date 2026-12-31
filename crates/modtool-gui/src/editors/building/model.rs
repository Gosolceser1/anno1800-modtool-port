//! What the Farm and Factory editors know about the open building, and how it
//! is read (`LOADFARMXML_INTERNAL` 51291, `LOADFACTORYXML_INTERNAL` 50839).

use std::path::Path;

use modtool_core::asset_xml::{Document, NodeId};
use modtool_features::costs::shown_cost;
use modtool_features::triggers::participant_num_for_name;

use super::lists::*;
use crate::data::guid_allocator::free_guid;
use crate::data::loader::LoadedCatalog;
use crate::data::texts::GameTexts;
use crate::editors::product::find_text_element;
use crate::editors::region_workforce::RegionWorkforce;
use crate::editors::trigger_state::{TriggerState, load_trigger_state};
use crate::ui::form::Lang;

/// Default asset opened by the Farm editor (`agriculture_01 (Grain Farm)`).
pub const DEFAULT_FARM_GUID: &str = "1010262";
/// Default asset opened by the Factory editor (`factory_01 (Concrete Factory)`).
pub const DEFAULT_FACTORY_GUID: &str = "1010280";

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

/// The factory's production-chain values as the game has them (see
/// `SAVEFACTORY7` 53478-53495 and `OUTPUTPRODUCTIONCHAIN` 54442-54473).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChainBaseline {
    pub guid: String,
    pub chain_guid: String,
    pub had_chain: bool,
    pub name: String,
    pub output_guid: String,
    pub inputs: [String; 2],
    pub tiers: [String; 14],
    pub needs_chain: bool,
    pub regions: [bool; 4],
    pub participant_index: Option<usize>,
    pub provisional_chain_guid: String,
}

/// The factory's build-menu rows as the game has them (`MENUSUSING` /
/// `GETPRODCHAIN`, 47590-47601).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MenuBaseline {
    pub guid: String,
    pub chain_guid: String,
    pub rows: Vec<[String; 7]>,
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
    /// The asset has a description of its own.
    described: bool,
    pub(super) parked_workforce: RegionWorkforce,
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
    /// The output and the mark of a main factory as they were loaded.
    pub loaded_main_factory: (String, bool),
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
    /// The game's chain values, for leaving an unchanged chain alone.
    pub chain_baseline: Option<ChainBaseline>,
    /// The free chain GUID taken at load only to show one (51034).
    pub chain_provisional: bool,
    /// `ModToolProductionChain` carries an own chain of a saved mod.
    pub persisted_chain: bool,
    /// The game's build menus, for leaving them alone.
    pub menu_baseline: Option<MenuBaseline>,
    /// Buildings on the chain buttons, in the order of `ModToolTiers` (48791).
    pub tiers: [String; 14],
    pub build_menu_rows: Vec<[String; 7]>,
    pub effect_rows: Vec<[String; 2]>,
    pub incident: [String; 19],
    pub trigger: TriggerState,
    pub cloned: bool,
}

fn chain_baseline_of(
    loaded: &LoadedCatalog,
    record_index: usize,
    editor_files: Option<&Path>,
    texts: &GameTexts,
    lang: Lang,
    model: &BuildingModel,
) -> Option<(ChainBaseline, MenuBaseline)> {
    if model.kind != BuildingKind::Factory {
        return None;
    }
    let game_record = loaded.record_of(&model.guid, false)?;
    if loaded.is_mod_record(game_record) {
        return None;
    }
    let document = &loaded.document;
    let (guid, name, output_guid, inputs, regions, participant_index, game_chain_guid) =
        if game_record == record_index {
            (
                model.guid.clone(),
                model.name.clone(),
                model.output.guid.clone(),
                [model.inputs[0].guid.clone(), model.inputs[1].guid.clone()],
                model.regions,
                model.participant_index,
                model.chain_guid.clone(),
            )
        } else {
            let node = loaded.node_of(game_record)?;
            let game = BuildingModel::from_xml(document, node, model.kind);
            let mut name = texts.text_for_id(&model.guid);
            if name.trim().is_empty() || name == model.guid {
                let xml_name = document
                    .path_text(node, &["Values", "Standard", "Name"])
                    .map(|text| text.trim().to_owned())
                    .unwrap_or_default();
                if !xml_name.is_empty() {
                    name = xml_name;
                } else if let Some(asset) = loaded.catalog.assets.get(game_record) {
                    name = asset.name.clone();
                }
            }
            (
                if game.guid.is_empty() {
                    model.guid.clone()
                } else {
                    game.guid
                },
                name,
                game.output.guid,
                [game.inputs[0].guid.clone(), game.inputs[1].guid.clone()],
                game.regions,
                game.participant_index,
                game.chain_guid,
            )
        };
    let menus =
        crate::editors::menu_panel::menu_use_game(loaded, editor_files, &guid, true, texts, lang);
    let had_chain =
        !crate::editors::menu_panel::game_chains(loaded, &guid).is_empty() || menus.chain.is_some();
    let chain_guid = menus.chain.unwrap_or(game_chain_guid);
    let needs_chain = inputs.iter().any(|guid| !guid.trim().is_empty());
    let baseline = ChainBaseline {
        guid: guid.clone(),
        chain_guid: chain_guid.clone(),
        had_chain,
        name,
        output_guid,
        inputs,
        tiers: Default::default(),
        needs_chain,
        regions,
        participant_index,
        provisional_chain_guid: String::new(),
    };
    let menu_baseline = MenuBaseline {
        guid,
        chain_guid,
        rows: menus.rows,
    };
    Some((baseline, menu_baseline))
}

impl BuildingModel {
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

    /// `CONVERTREGION` 57775-57843: tractor, harvester, silo and fertilizer of
    /// the region.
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
        if convert(&mut self.booster_guid, ["269839", "269849", "119027"]) {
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
        let mut model = Self::from_xml(document, node, kind);
        model.record_index = record_index;
        if model.guid.is_empty() {
            model.guid.clone_from(&record.guid);
        }
        model.name = texts.text_for_id(&model.guid);
        if model.name.trim().is_empty() || model.name == model.guid {
            // TEXTFORID fallback when the game text cache lacks the key.
            let xml_name = document
                .path_text(node, &["Values", "Standard", "Name"])
                .map(|text| text.trim().to_owned())
                .unwrap_or_default();
            if !xml_name.is_empty() {
                model.name = xml_name;
            } else if !record.name.is_empty() {
                model.name.clone_from(&record.name);
            }
        }
        if model.template.is_empty() {
            model.template.clone_from(&record.effective_template);
        }
        if model.description_guid.is_empty() {
            // A building without a description gets a new text GUID (50883).
            model.description_guid = free_guid(loaded);
        } else {
            let guid = &model.description_guid;
            model.description = texts.text_for_id(guid);
            if model.description == *guid {
                model.description = find_text_element(loaded, guid)
                    .and_then(|node| document.text_content(node))
                    .map(|text| text.into_owned())
                    .unwrap_or_default();
            }
        }
        if model.description.trim().is_empty() {
            // `If GUICtrlRead($IDESC) = "" Then GUICtrlSetData($IDESC, TEXTFORID("11143"))`.
            model.description = texts.text_for_id("11143");
        }
        model.baseline_description.clone_from(&model.description);

        // Fertility list from EditorFiles/_lFertilityAll/xml.list (FFILLFERTILITY).
        if !model.fertility_guid.is_empty() {
            model.fertility_index = fertility_entries(editor_files, texts)
                .iter()
                .position(|(guid, _)| *guid == model.fertility_guid)
                .map_or(0, |index| index + 1);
        }
        if !model.model_filename.is_empty() {
            let file = &model.model_filename;
            model.model_guid =
                crate::editors::editor_tools::model_guid_for_file(loaded, editor_files, file)
                    .unwrap_or_default();
        }
        model.sound_guid.clone_from(&model.guid);
        if !model.output.guid.is_empty() {
            model.output_name = texts.text_for_id(&model.output.guid);
        }
        let config = document
            .path_text(node, &["Values", "ModuleOwner", "HardFarmsConfig"])
            .map(|text| text.trim().to_owned())
            .unwrap_or_default();
        model.hard_config = match config.as_str() {
            "" => "0".to_owned(),
            config => texts.text_for_id(config),
        };
        // Without one the editor asks the menus, then takes a free one (51034).
        if model.chain_guid.is_empty() && kind == BuildingKind::Farm {
            model.chain_guid.clone_from(&model.guid);
        }
        if kind == BuildingKind::Factory {
            let raw_chain = model.chain_guid.trim().to_owned();
            model.persisted_chain = super::is_own(&raw_chain) && raw_chain != model.guid;
            if !raw_chain.is_empty() && raw_chain == model.guid {
                model.chain_guid.clear();
            }
            if let Some((chain, menus)) =
                chain_baseline_of(loaded, record_index, editor_files, texts, lang, &model)
            {
                model.chain_baseline = Some(chain);
                model.menu_baseline = Some(menus);
            }
        }
        model.effect_rows = effect_rows_for(editor_files, &model.guid, texts, lang);
        model.trigger = load_trigger_state(editor_files, &model.guid, texts);
        model.add_to_productivity = is_productivity_boosted(editor_files, &model.guid);
        Ok(model)
    }

    /// What the window shows of the asset `node`, without names and lists.
    pub(super) fn from_xml(document: &Document, node: NodeId, kind: BuildingKind) -> Self {
        let text_at = |path: &[&str]| -> String {
            document
                .path_text(node, path)
                .map(|text| text.trim().to_owned())
                .unwrap_or_default()
        };
        let has = |path: &[&str]| document.find_path(node, path).is_some();

        // SETREGIONSTRING (47650). Without regions the game takes those of the template or of
        // properties.xml; the original shows Arctic for both (50912).
        let region_string = text_at(&["Values", "Building", "AssociatedRegions"]);
        let arctic = text_at(&["Template"]).ends_with("_Arctic");
        let regions = if region_string.is_empty() {
            [!arctic, !arctic, true, false]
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
        let participant_index = participant_num_for_name(&participant);

        // The ground of a harbour building.
        let decal = text_at(&["Values", "Blocking", "GroundDecalAsset"]);
        let add_decal = terrain_index > 0 && !matches!(decal.as_str(), "" | "0");

        let needed_fertility = {
            let value = text_at(&["Values", "Factory7", "NeededFertility"]);
            if value == "0" { String::new() } else { value }
        };
        // Costs: XMLGETCOSTSFARMSFACTORIES 51196-51256.
        let mut ingredients: [CostSlot; 6] = std::array::from_fn(|_| CostSlot::default());
        let africa = region_string == "Africa"; // 51214
        if let Some(costs) = document.find_path(node, &["Values", "Cost", "Costs"]) {
            let items: Vec<NodeId> = document.children_named(costs, "Item").collect();
            for (index, item) in items.iter().take(6).enumerate() {
                let text = |name| {
                    document
                        .child_text(*item, name)
                        .map(|text| text.trim().to_owned())
                        .unwrap_or_default()
                };
                if let Some(slot) = shown_cost(&text("Ingredient"), &text("Amount"), africa, index)
                {
                    ingredients[index] = CostSlot {
                        guid: slot.ingredient,
                        amount: slot.amount,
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
                let text = |name| {
                    document
                        .child_text(item, name)
                        .map(|text| text.trim().to_owned())
                        .unwrap_or_default()
                };
                // 51249
                if !text("Product").is_empty() {
                    maintenance[index] = CostSlot {
                        guid: text("Product"),
                        amount: text("Amount"),
                    };
                }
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
        // 51485
        let irrigation_enabled = text_at(&["Values", "ModuleOwner", "EnableIrrigationFertilizer"])
            == "1"
            && has(&["Values", "ModuleOwner", "IrrigationLevelsWorking"]);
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
        // Farm production-type fields (51333-51571).
        let module_guid = text_at(&[
            "Values",
            "ModuleOwner",
            "ConstructionOptions",
            "Item",
            "ModuleGUID",
        ]);
        let has_modules = !module_guid.is_empty();
        // On when it is missing (properties.xml); the original shows it as off (51526).
        let cut_tree = text_at(&["Values", "FreeAreaProductivity", "CutTree"]) != "0";
        let work_area = text_at(&["Values", "Slot", "WorkArea"]);
        let work_area_index = WORK_AREAS
            .iter()
            .position(|(id, _)| !id.is_empty() && *id == work_area)
            .unwrap_or(0);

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
        Self {
            kind,
            record_index: 0,
            node,
            guid: text_at(&["Values", "Standard", "GUID"]),
            name: String::new(),
            baseline_description: String::new(),
            description_guid_allocated: false,
            described: !text_at(&["Values", "Standard", "InfoDescription"]).is_empty(),
            parked_workforce: Default::default(),
            description: String::new(),
            description_guid: text_at(&["Values", "Standard", "InfoDescription"]),
            template: text_at(&["Template"]),
            // ZEROFARM (48472) and ZEROFACTORY (50592)
            object_id: or_default(
                text_at(&["Values", "Standard", "ID"]),
                match kind {
                    BuildingKind::Farm => "",
                    BuildingKind::Factory => "-",
                },
            ),
            icon_filename: text_at(&["Values", "Standard", "IconFilename"]),
            model_filename: text_at(&["Values", "Object", "Variations", "Item", "Filename"]),
            model_guid: String::new(),
            sound_guid: String::new(),
            participant,
            participant_index,
            regions,
            terrain_index,
            add_decal,
            fertility_guid: needed_fertility,
            fertility_index: 0,
            ingredients,
            maintenance,
            influence_cost_type,
            influence_cost_points,
            boosted_industry,
            mandatory_industry,
            heated,
            main_factory,
            loaded_main_factory: (output.guid.clone(), main_factory),
            irrigation,
            irrigation_profit,
            add_to_productivity: false,
            rail,
            output,
            inputs,
            cycle_time,
            output_name: String::new(),
            has_modules,
            influence_radius: text_at(&["Values", "FreeAreaProductivity", "InfluenceRadius"]),
            needed_area_percent: text_at(&["Values", "FreeAreaProductivity", "NeededAreaPercent"]),
            max_workers: text_at(&["Values", "FreeAreaProductivity", "MaxWorkerAmount"]),
            worker_pause: text_at(&["Values", "FreeAreaProductivity", "WorkerPause"]),
            num_modules: text_at(&["Values", "ModuleOwner", "ModuleLimits", "Main", "Limit"]),
            build_radius: {
                let radius = text_at(&["Values", "ModuleOwner", "ModuleBuildRadius"]);
                let template = text_at(&["Template"]);
                // Two templates have a radius for farms without one.
                match template.trim() {
                    "FarmBuilding_Electrifiable" | "FarmBuilding_Arctic" if radius.is_empty() => {
                        "10".to_owned()
                    }
                    _ => radius,
                }
            },
            worker_unit: text_at(&["Values", "FreeAreaProductivity", "WorkerUnit"]),
            motorizable_type: text_at(&["Values", "Motorizable", "MotorizableType"]),
            free_area_type: text_at(&["Values", "FreeAreaProductivity", "FreeAreaType"]),
            booster_guid: text_at(&["Values", "ModuleOwner", "AdditionalModule"]),
            obj_fert_guid: text_at(&["Values", "ModuleOwner", "FertilizerModuleData", "Module"]),
            module_guid,
            hard_config: String::new(),
            cut_tree,
            work_area_index,
            chain_guid: text_at(&["ModTool", "ModToolProductionChain"]),
            chain_baseline: None,
            chain_provisional: false,
            persisted_chain: false,
            menu_baseline: None,
            tiers: Default::default(),
            build_menu_rows: Vec::new(),
            effect_rows: Vec::new(),
            incident,
            trigger: TriggerState::default(),
            cloned: false,
        }
    }

    /// The text GUID to save; empty while an object without a description shows only the text
    /// that the window has for it.
    pub(super) fn saved_description_guid(&self) -> &str {
        if self.described || self.description != self.baseline_description {
            &self.description_guid
        } else {
            ""
        }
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

fn or_default(value: String, default: &str) -> String {
    if value.is_empty() {
        default.to_owned()
    } else {
        value
    }
}

/// `ISPRODBOOSTENABLED` (66052): whether production can be boosted. The mod
/// that the object comes from decides first, then the game.
pub(super) fn is_productivity_boosted(editor_files: Option<&Path>, guid: &str) -> bool {
    let own = editor_files
        .and_then(|files| {
            let prefer_mods = crate::windows::quickload::memory().prefer_mods;
            crate::data::load_helpers::object_file(files, guid, prefer_mods)
        })
        .filter(|file| file.to_string_lossy().contains("_MOD].xml"))
        .and_then(|file| std::fs::read(file).ok());
    if let Some(own) = own {
        let own = String::from_utf8_lossy(&own);
        if own.contains(&format!("<Factory>{guid}</Factory>")) {
            return true;
        }
        if own.contains(&boost_item(guid)) {
            return false;
        }
    }
    boosted_by_the_game(editor_files, guid)
}

/// Whether the workforce menu of the installed game lists the building. The
/// original reads its own copy of 2022, in which 38 of 197 are missing.
pub(super) fn boosted_by_the_game(editor_files: Option<&Path>, guid: &str) -> bool {
    let Some(files) = editor_files else {
        return false;
    };
    crate::data::load_helpers::object_file(files, "25000087", false)
        .or_else(|| Some(files.join("WorkforceMenu/25000087 [WorkforceMenu].xml")))
        .and_then(|file| std::fs::read(file).ok())
        .is_some_and(|bytes| {
            String::from_utf8_lossy(&bytes).contains(&format!("<Factory>{guid}</Factory>"))
        })
}

/// Path of the building in the workforce menu.
pub(super) fn boost_item(guid: &str) -> String {
    format!("/Values/WorkforceMenu/BoostableFactories/Item[Factory='{guid}']")
}
