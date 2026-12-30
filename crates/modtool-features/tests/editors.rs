//! English integration tests for the Farm/Factory editor backend
//! (`crates/modtool-features/src/editors.rs`).
//!
//! Coverage:
//! * synthetic fixtures for every ported function — load, zeroing, surgical
//!   save, clearing, incident, terrain/decal, production boost, tiers,
//!   `GETOUTPUT`, `RECURSETIERS`, `CREATETIERS`, `CREATETIERDATA`,
//!   `FIXMAINFACTORY`, `PC_CHOOSE_DOUBLE`, `REFRESHTABRESIDENTS`,
//!   `CHECKSLOTOPTIONS`, `CLONEFARMFIELD`, fertility list/update/save/restore,
//!   farm-field module ModOps, sound-emitter copy, build-menu rows;
//! * real shipped ModTool fertility data (`EditorFiles/Fertility`,
//!   `_lFertilityAll/xml.list`, `_tFarmfieldsAll/xml.list`);
//! * the live retail `assets.xml` under `target/retail-live` (all 173
//!   Farm/Factory/SlotFactory assets round-trip without a single byte change;
//!   real region assets feed the fertility matrix; a real farm field is cloned).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use modtool_core::asset_xml::{Document, NodeId, NodeKind};
use modtool_features::editors::{
    ChainSelection, CostItem, DEFAULT_CYCLE_TIME, EditorError, EditorLookups, FactoryIndex,
    FactoryItem, FactoryModel, FarmAreaMode, FarmModel, FertilityCheck, FertilityChecks,
    IncidentFactors, MaintenanceItem, NameMap, PRODUCT_EXPEDITION_SLOTS, PRODUCT_PRODPOP_VALUES,
    ProductZeroDefaults, RESIDENT_POPULATION_FILES, RegionDictionary, RegionSet, TerrainOutput,
    TerrainType, Tier1Branch, Tier2Branch, TierRecipe, autoit_int, check_slot_options,
    clean_string, clone_farm_field_wrapper, copy_sound_emitter, create_tier_data, create_tiers,
    default_build_menu_guid_for_region, factory_build_menu_rows, farm_build_menu_rows,
    farm_field_asset_insert_modop, farm_field_clone_folder, farm_field_list_entries,
    farm_field_module_modops, fert_close_farm_fix_mod, fert_create_farm_fix_mod,
    fert_get_check_pos, fert_restore, fert_save, fert_update, ff_fill_fertility, filename_wild,
    find_asset_by_guid, first_asset, fix_main_factory, get_max_res, get_max_res_for_population,
    get_max_res_xml, get_output, get_region, get_region_internal, get_region_num,
    handle_farm_area_radio, inactive_amount_for, is_prod_boost_enabled, is_prod_boost_enabled_doc,
    load_factory_xml, load_farm_xml, mod_icon_filename, name_map_from_texts_doc, parse_list_ids,
    participant_num_for_name, pc_choose_double, prod_boost_modop, recurse_tiers,
    refresh_tab_residents, render_tier_level, text_for_id, update_fertility, work_area_index,
    xml_make_save_incident_infectable, xml_output_terrain_type, xml_output_upgrades,
    xml_read_incident_infectable, zero_product_defaults,
};
use modtool_features::translation::GuiTranslations;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn workspace_root() -> PathBuf {
    // Works from crates/modtool-features (real test run) as well as from the
    // scratch harness under target/tmp/editors-farmfactory/harness.
    let mut dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    loop {
        if dir.join("crates").join("modtool-features").is_dir() && dir.join("target").is_dir() {
            return dir;
        }
        if !dir.pop() {
            panic!(
                "cannot locate workspace root above {}",
                env!("CARGO_MANIFEST_DIR")
            );
        }
    }
}

fn real_app_dir() -> Option<PathBuf> {
    let app = workspace_root().join("ModTool_5.5").join("ModTool");
    app.join("EditorFiles")
        .join("_lFertilityAll")
        .join("xml.list")
        .is_file()
        .then_some(app)
}

fn find_retail_assets() -> Option<PathBuf> {
    let root = workspace_root();
    [
        root.join("target/retail-live/data/config/export/main/asset/assets.xml"),
        root.join("target/retail-current/data33/data/config/export/main/asset/assets.xml"),
    ]
    .into_iter()
    .find(|path| path.is_file())
}

fn parse(text: &str) -> Document {
    Document::parse(text).expect("parse synthetic XML")
}

fn asset_node(doc: &Document) -> NodeId {
    first_asset(doc).expect("asset node")
}

fn path_text(doc: &Document, node: NodeId, path: &[&str]) -> Option<String> {
    doc.find_path(node, path)
        .and_then(|id| doc.text_content(id))
        .map(|value| value.trim().to_owned())
}

fn attr(doc: &Document, node: NodeId, name: &str) -> Option<String> {
    doc.attr(node, name).map(|value| value.into_owned())
}

fn item_children(doc: &Document, parent: NodeId, name: &str) -> Vec<NodeId> {
    doc.children_named(parent, name).collect()
}

fn names_from(pairs: &[(&str, &str)]) -> NameMap {
    pairs
        .iter()
        .map(|(id, text)| ((*id).to_owned(), (*text).to_owned()))
        .collect()
}

/// Deterministic English names for the 21 editable farm fields (used in
/// farm-fix comments). Extended from `texts_english.xml` when present.
fn real_names() -> NameMap {
    let mut names = names_from(&[
        ("1010273", "Potato Field"),
        ("100656", "Pepper Field"),
        ("1010270", "Grain Field"),
        ("1010272", "Hop Field"),
        ("1010334", "Sugar Cane Field"),
        ("1010338", "Caoutchouc Field"),
        ("1010337", "Cocoa Field"),
        ("1010336", "Cotton Field"),
        ("1010335", "Tobacco Field"),
        ("1010559", "Hunting Grounds"),
        ("1010274", "Wood Field"),
        ("114490", "Linen Field"),
        ("114492", "Teff Grass Field"),
        ("114494", "Indigo Field"),
        ("114495", "Spices Field"),
        ("114496", "Honeycomb Field"),
        ("114488", "Hibiscus Field"),
        ("100657", "Vines"),
        ("101282", "Corn Field"),
        ("101253", "Coffee Field"),
        ("101280", "Banana Field"),
        ("1010569", "Potato Fertility"),
    ]);
    let texts = workspace_root().join("target/retail-live/data/config/gui/texts_english.xml");
    if texts.is_file()
        && let Ok(doc) = Document::parse_bytes(&fs::read(&texts).expect("read texts"))
    {
        for (key, value) in name_map_from_texts_doc(&doc) {
            names.entry(key).or_insert(value);
        }
    }
    names
}

// ---------------------------------------------------------------------------
// Synthetic fixtures
// ---------------------------------------------------------------------------

const SYNTH_FARM: &str = r#"<Asset>
  <!-- keep: top comment -->
  <Template>FarmBuilding</Template>
  <Values>
    <Standard>
      <GUID>1400000100</GUID>
      <Name>agriculture_test (Test Farm)</Name>
      <IconFilename>data/ui/test_icon.png</IconFilename>
      <InfoDescription>1400000101</InfoDescription>
      <ID>TestFarm</ID>
    </Standard>
    <Building>
      <AssociatedRegions>Moderate;Colony01</AssociatedRegions>
      <TerrainType>Coast</TerrainType>
      <BuildModeRandomRotation>180</BuildModeRandomRotation>
    </Building>
    <Blocking>
      <GroundDecalAsset>100446</GroundDecalAsset>
      <GroundDecalInvisible>101008</GroundDecalInvisible>
      <GroundDecalAssetExtra>100691</GroundDecalAssetExtra>
      <HasBuildingBaseTiles>1</HasBuildingBaseTiles>
    </Blocking>
    <Cost>
      <Costs>
        <Item>
          <Ingredient>1010017</Ingredient>
          <Amount>500</Amount>
        </Item>
        <Item>
          <Ingredient>1010196</Ingredient>
          <Amount>4</Amount>
        </Item>
        <Item>
          <Ingredient>1010205</Ingredient>
        </Item>
        <Item>
          <VectorElement>
            <InheritedIndex>2</InheritedIndex>
          </VectorElement>
          <Amount>250</Amount>
        </Item>
        <Item>
          <VectorElement>
            <InheritedIndex>3</InheritedIndex>
          </VectorElement>
        </Item>
        <!-- keep: cost comment -->
      </Costs>
    </Cost>
    <Object>
      <Variations>
        <Item>
          <Filename>data/graphics/buildings/test/test.cfg</Filename>
        </Item>
      </Variations>
    </Object>
    <Selection>
      <ParticipantMessageArcheType>Resident_tier02_atWork</ParticipantMessageArcheType>
      <Colors>
        <WeakSelectionColorType>NoColor</WeakSelectionColorType>
      </Colors>
    </Selection>
    <Factory7>
      <NeededFertility>1010571</NeededFertility>
      <IsAgriculture>1</IsAgriculture>
    </Factory7>
    <FactoryBase>
      <FactoryOutputs>
        <Item>
          <Product>1010192</Product>
          <Amount>1</Amount>
          <StorageAmount>2</StorageAmount>
        </Item>
      </FactoryOutputs>
      <CycleTime>60</CycleTime>
      <IsMainFactory>1</IsMainFactory>
    </FactoryBase>
    <ModuleOwner>
      <ModuleLimits>
        <Main>
          <Limit>144</Limit>
        </Main>
      </ModuleLimits>
      <ConstructionOptions>
        <Item>
          <ModuleGUID>1010270</ModuleGUID>
        </Item>
      </ConstructionOptions>
      <AdditionalModule>269839</AdditionalModule>
      <FertilizerModuleData>
        <Module>25240</Module>
      </FertilizerModuleData>
      <ModuleBuildRadius>0</ModuleBuildRadius>
      <HardFarmsConfig>1</HardFarmsConfig>
      <FarmType>PlantFarm</FarmType>
    </ModuleOwner>
    <Maintenance>
      <Maintenances>
        <Item>
          <Product>1010017</Product>
          <Amount>20</Amount>
          <InactiveAmount>10</InactiveAmount>
        </Item>
        <Item>
          <VectorElement>
            <InheritedIndex>1</InheritedIndex>
          </VectorElement>
          <Product>1010052</Product>
          <Amount>20</Amount>
          <InactiveAmount>10</InactiveAmount>
          <ShutdownThreshold>0.2</ShutdownThreshold>
        </Item>
      </Maintenances>
    </Maintenance>
    <IncidentInfectable>
      <Infectable>
        <Illness>
          <Escalated>0</Escalated>
        </Illness>
      </Infectable>
      <IncidentInfectionChanceFactors>
        <Fire>
          <DensityFactor>0.025</DensityFactor>
          <DensityDistance>20</DensityDistance>
          <FactoryProductivityFactor>0.1</FactoryProductivityFactor>
          <FactoryUndertimeFactor>0.05</FactoryUndertimeFactor>
        </Fire>
        <Riot>
          <FactoryOvertimeFactor>0.4</FactoryOvertimeFactor>
          <FactoryHappinessFactor>0.2</FactoryHappinessFactor>
          <HappinessThreshold>20</HappinessThreshold>
        </Riot>
      </IncidentInfectionChanceFactors>
    </IncidentInfectable>
    <Industrializable>
      <BoostedByIndustrialization>0</BoostedByIndustrialization>
    </Industrializable>
    <Heated>
      <RequiresHeat>1</RequiresHeat>
      <MissingHeatInfolayer>116919</MissingHeatInfolayer>
    </Heated>
    <LogisticNode>
      <PathLayers>Street;Railway</PathLayers>
      <OilPumpsNeeded>1</OilPumpsNeeded>
    </LogisticNode>
    <Motorizable>
      <MotorizableType>Tractor</MotorizableType>
    </Motorizable>
    <CustomThing>keep me</CustomThing>
  </Values>
</Asset>"#;

const SYNTH_FACTORY: &str = r#"<Asset>
  <Template>FactoryBuilding7</Template>
  <Values>
    <Standard>
      <GUID>1400000200</GUID>
      <Name>factory_test (Test Factory)</Name>
      <IconFilename>data/ui/factory.png</IconFilename>
      <InfoDescription>1400000201</InfoDescription>
      <ID>TestFactory</ID>
    </Standard>
    <Building>
      <TerrainType>Water_Including_Coast</TerrainType>
      <AssociatedRegions>Moderate</AssociatedRegions>
    </Building>
    <Blocking>
      <GroundDecalAsset>100446</GroundDecalAsset>
      <GroundDecalInvisible>101008</GroundDecalInvisible>
      <GroundDecalAssetExtra>100691</GroundDecalAssetExtra>
      <HasBuildingBaseTiles>1</HasBuildingBaseTiles>
    </Blocking>
    <Cost>
      <Costs>
        <Item>
          <Ingredient>1010017</Ingredient>
          <Amount>100</Amount>
        </Item>
        <Item>
          <Ingredient>1010196</Ingredient>
        </Item>
        <Item>
          <VectorElement>
            <InheritedIndex>2</InheritedIndex>
          </VectorElement>
        </Item>
      </Costs>
    </Cost>
    <Object>
      <Variations>
        <Item>
          <Filename>data/graphics/buildings/test/factory.cfg</Filename>
        </Item>
      </Variations>
    </Object>
    <Selection>
      <ParticipantMessageArcheType>Resident_tier03_atWork</ParticipantMessageArcheType>
    </Selection>
    <Factory7>
      <NeededFertility>1010571</NeededFertility>
    </Factory7>
    <FactoryBase>
      <FactoryInputs>
        <Item>
          <Product>1010236</Product>
          <Amount>1</Amount>
          <StorageAmount>6</StorageAmount>
        </Item>
        <Item>
          <Product>1591</Product>
          <StorageAmount>12</StorageAmount>
        </Item>
      </FactoryInputs>
      <FactoryOutputs>
        <Item>
          <Product>120032</Product>
          <Amount>1</Amount>
          <StorageAmount>4</StorageAmount>
        </Item>
        <Item>
          <Product>120033</Product>
          <Amount>2</Amount>
          <StorageAmount>5</StorageAmount>
        </Item>
      </FactoryOutputs>
      <CycleTime>60</CycleTime>
      <IsMainFactory>1</IsMainFactory>
    </FactoryBase>
    <LogisticNode></LogisticNode>
    <Maintenance>
      <Maintenances>
        <Item>
          <Product>1010017</Product>
          <Amount>40</Amount>
          <InactiveAmount>20</InactiveAmount>
        </Item>
      </Maintenances>
    </Maintenance>
    <IncidentInfectable>
      <IncidentInfectionChanceFactors>
        <Fire>
          <BaseChance>2.5</BaseChance>
          <FactoryUndertimeFactor>0.05</FactoryUndertimeFactor>
        </Fire>
        <Riot>
          <FactoryOvertimeFactor>0.4</FactoryOvertimeFactor>
          <FactoryHappinessFactor>0.2</FactoryHappinessFactor>
          <HappinessThreshold>20</HappinessThreshold>
        </Riot>
      </IncidentInfectionChanceFactors>
    </IncidentInfectable>
    <Industrializable>
      <MandatoryIndustrialization>1</MandatoryIndustrialization>
      <BoostedByIndustrialization>1</BoostedByIndustrialization>
    </Industrializable>
    <Heated></Heated>
    <CustomThing>factory keep</CustomThing>
  </Values>
</Asset>"#;

const SYNTH_SLOT: &str = r#"<Asset>
  <Template>SlotFactoryBuilding7</Template>
  <Values>
    <Standard>
      <GUID>1400000300</GUID>
      <Name>mining_test (Test Mine)</Name>
    </Standard>
    <Building>
      <AssociatedRegions>Moderate</AssociatedRegions>
    </Building>
    <FactoryBase>
      <FactoryInputs>
        <Item>
          <Product>1591</Product>
          <StorageAmount>12</StorageAmount>
        </Item>
      </FactoryInputs>
      <FactoryOutputs>
        <Item>
          <Product>1010226</Product>
          <Amount>1</Amount>
          <StorageAmount>8</StorageAmount>
        </Item>
      </FactoryOutputs>
      <CycleTime>15</CycleTime>
      <IsMainFactory>1</IsMainFactory>
    </FactoryBase>
    <Slot>
      <SlotType>Coal</SlotType>
      <WorkArea>1010542</WorkArea>
    </Slot>
  </Values>
</Asset>"#;

const SYNTH_RIVER_SLOT: &str = r#"<Asset>
  <Template>SlotFactoryBuilding7</Template>
  <Values>
    <Standard>
      <GUID>1400000301</GUID>
      <Name>river_test</Name>
    </Standard>
    <Building>
      <AssociatedRegions>Moderate</AssociatedRegions>
    </Building>
    <FactoryBase>
      <FactoryOutputs>
        <Item>
          <Product>1010226</Product>
          <Amount>1</Amount>
          <StorageAmount>8</StorageAmount>
        </Item>
      </FactoryOutputs>
      <CycleTime>15</CycleTime>
    </FactoryBase>
    <Slot>
      <SlotType>River</SlotType>
      <WorkArea>120274</WorkArea>
      <WorkAreaPathSnapDummy>slot_main</WorkAreaPathSnapDummy>
      <WorkAreaSupportsLogistic>1</WorkAreaSupportsLogistic>
    </Slot>
  </Values>
</Asset>"#;

// ---------------------------------------------------------------------------
// Zeroing / defaults
// ---------------------------------------------------------------------------

#[test]
fn zero_models_and_zeroing_helpers_match_autoit_defaults() {
    let farm = FarmModel::zero();
    assert_eq!(farm.template, "FarmBuilding");
    assert_eq!(farm.cycle_time, "30");
    assert_eq!(farm.object_id, None);
    assert_eq!(farm.area_mode, FarmAreaMode::Range);
    assert_eq!(farm.module.module_build_radius, "0");
    assert!(!farm.is_main_factory);
    assert!(!farm.production_boost);
    assert!(farm.costs.is_empty() && farm.maintenance.is_empty());
    assert!(farm.incident.is_empty());
    assert!(!farm.show_decals_offshore);

    let factory = FactoryModel::zero();
    assert_eq!(factory.template, "FactoryBuilding7");
    assert_eq!(factory.cycle_time, DEFAULT_CYCLE_TIME);
    assert!(factory.outputs.is_empty() && factory.inputs.is_empty());
    assert!(factory.incident.is_empty());

    // ZEROINGREDIENTS (48518-48531): clears all six ingredient slots and
    // resets the influence cost controls.
    let mut farm = FarmModel::zero();
    farm.costs = vec![
        CostItem::new("1010017", "500"),
        CostItem::new("1010196", "4"),
    ];
    farm.influence_cost_type = Some("Influence".to_owned());
    farm.influence_cost_points = Some("20".to_owned());
    farm.zero_ingredients(0, 5);
    assert!(farm.costs.is_empty());
    assert_eq!(farm.influence_cost_type, None);
    assert_eq!(farm.influence_cost_points, None);

    let mut factory = FactoryModel::zero();
    factory.costs = vec![CostItem::new("1010017", "500")];
    factory.influence_cost_type = Some("None".to_owned());
    factory.zero_ingredients(0, 5);
    assert!(factory.costs.is_empty());
    assert_eq!(factory.influence_cost_type, None);

    // Incident zeroing clears all 19 editable fields but nothing else.
    assert!(IncidentFactors::zero().is_empty());

    // HANDLEFARMAREARADIO (51048-51097) data view.
    let range = handle_farm_area_radio(FarmAreaMode::Range);
    assert!(range.range && !range.modules && !range.clone_field_button);
    let modules = handle_farm_area_radio(FarmAreaMode::Modules);
    assert!(modules.modules && !modules.range && modules.clone_field_button);
    assert!(!modules.edit_fields_button && !range.edit_fields_button);

    // Int(Amount / 2) (53628-53629).
    assert_eq!(inactive_amount_for("21"), "10");
    assert_eq!(inactive_amount_for("20"), "10");
    assert_eq!(inactive_amount_for("0"), "0");
    assert_eq!(inactive_amount_for(""), "0");
    assert_eq!(inactive_amount_for("abc"), "0");

    // AutoIt Int() helper used throughout.
    assert_eq!(autoit_int(" 1010569 [Potato].xml"), 1010569);
    assert_eq!(autoit_int("-5"), -5);
    assert_eq!(autoit_int("abc"), 0);
    assert_eq!(
        mod_icon_filename("Grain Farm"),
        "data/modgraphics/icons/icon_grain_farm.png"
    );

    // Default cost ingredient table (Africa exact match => MATERIAL_AFRICA;
    // anything else, including "Moderate;Africa", => MATERIAL_MODERATE).
    let mut farm = FarmModel::zero();
    farm.costs = vec![
        CostItem {
            ingredient: None,
            amount: Some("10".into()),
        },
        CostItem {
            ingredient: None,
            amount: Some("5".into()),
        },
    ];
    farm.regions = RegionSet {
        africa: true,
        ..RegionSet::new()
    };
    assert_eq!(farm.cost_display_ingredient(0).as_deref(), Some("1010017"));
    assert_eq!(farm.cost_display_ingredient(1).as_deref(), Some("114356"));
    farm.regions = RegionSet {
        moderate: true,
        africa: true,
        ..RegionSet::new()
    };
    assert_eq!(farm.cost_display_ingredient(1).as_deref(), Some("1010196"));
}

// ---------------------------------------------------------------------------
// Farm load / round-trip / surgical save
// ---------------------------------------------------------------------------

#[test]
fn farm_load_reads_all_autoit_loaded_fields() {
    let doc = parse(SYNTH_FARM);
    let asset = asset_node(&doc);
    let farm = FarmModel::load(&doc, asset).expect("load farm");
    assert_eq!(farm.guid, "1400000100");
    assert_eq!(farm.template, "FarmBuilding");
    assert_eq!(farm.name.as_deref(), Some("agriculture_test (Test Farm)"));
    assert_eq!(farm.icon_filename.as_deref(), Some("data/ui/test_icon.png"));
    assert_eq!(farm.info_description.as_deref(), Some("1400000101"));
    assert_eq!(farm.object_id.as_deref(), Some("TestFarm"));
    assert_eq!(
        farm.regions,
        RegionSet {
            moderate: true,
            colony01: true,
            ..RegionSet::new()
        }
    );
    assert_eq!(farm.terrain, TerrainType::Coast);
    assert!(farm.show_decals_offshore);
    assert_eq!(
        farm.costs,
        vec![
            CostItem {
                ingredient: Some("1010017".into()),
                amount: Some("500".into())
            },
            CostItem {
                ingredient: Some("1010196".into()),
                amount: Some("4".into())
            },
            CostItem {
                ingredient: Some("1010205".into()),
                amount: None
            },
            CostItem {
                ingredient: None,
                amount: Some("250".into())
            },
            CostItem {
                ingredient: None,
                amount: None
            },
        ]
    );
    assert_eq!(farm.cost_display_ingredient(0).as_deref(), Some("1010017"));
    // Inherited amount without an ingredient resolves through MATERIAL_MODERATE.
    assert_eq!(farm.cost_display_ingredient(3).as_deref(), Some("1010218"));
    assert_eq!(farm.cost_display_ingredient(4), None);
    assert_eq!(farm.maintenance.len(), 2);
    assert_eq!(
        farm.maintenance[1].shutdown_threshold.as_deref(),
        Some("0.2")
    );
    assert_eq!(farm.influence_cost_type, None);
    assert_eq!(
        farm.participant_archetype.as_deref(),
        Some("Resident_tier02_atWork")
    );
    assert_eq!(
        farm.factory_outputs,
        vec![FactoryItem::new("1010192", "1", "2")]
    );
    assert_eq!(farm.cycle_time, "60");
    assert!(farm.is_main_factory);
    assert_eq!(farm.needed_fertility.as_deref(), Some("1010571"));
    assert_eq!(
        farm.model_filename.as_deref(),
        Some("data/graphics/buildings/test/test.cfg")
    );
    assert!(!farm.mandatory_industrialization);
    assert!(!farm.boosted_by_industrialization);
    assert!(farm.requires_heat);
    assert_eq!(farm.area_mode, FarmAreaMode::Modules);
    assert_eq!(farm.module.fertilizer_module.as_deref(), Some("25240"));
    assert_eq!(farm.module.additional_module.as_deref(), Some("269839"));
    assert_eq!(farm.module.module_guid.as_deref(), Some("1010270"));
    assert_eq!(farm.module.module_limit.as_deref(), Some("144"));
    assert_eq!(farm.module.module_build_radius, "0");
    assert_eq!(farm.module.hard_farms_config.as_deref(), Some("1"));
    assert!(!farm.module.irrigation && !farm.module.irrigation_profit);
    assert_eq!(farm.free_area, Default::default());
    assert_eq!(farm.motorizable_type.as_deref(), Some("Tractor"));
    assert_eq!(farm.incident.fire.base_chance, None);
    assert_eq!(farm.incident.fire.density_distance.as_deref(), Some("20"));
    assert_eq!(
        farm.incident.fire.factory_productivity_factor.as_deref(),
        Some("0.1")
    );
    assert_eq!(
        farm.incident.fire.factory_undertime_factor.as_deref(),
        Some("0.05")
    );
    assert_eq!(
        farm.incident.riot.factory_overtime_factor.as_deref(),
        Some("0.4")
    );
    assert_eq!(farm.incident.explosion, Default::default());
    assert_eq!(farm.incident.illness, Default::default());
    assert!(!farm.production_boost);
    assert_eq!(farm.sound_guid.as_deref(), Some("1400000100"));
    assert_eq!(farm.display_name, None);
    assert!(farm.build_menu.is_empty() && farm.effects.is_empty());

    // XMLREADINCIDENTINFECTABLE standalone equals the embedded load.
    assert_eq!(xml_read_incident_infectable(&doc, asset), farm.incident);

    // LOADFARMXML / find_asset_by_guid convenience wrappers.
    let parsed = load_farm_xml(SYNTH_FARM).expect("load_farm_xml");
    assert_eq!(parsed.guid, "1400000100");
    let list = parse(&format!(
        "<AssetList>{SYNTH_FARM}{SYNTH_FACTORY}</AssetList>"
    ));
    let found = find_asset_by_guid(&list, "1400000200").expect("find GUID");
    assert_eq!(
        path_text(&list, found, &["Template"]).as_deref(),
        Some("FactoryBuilding7")
    );
    assert!(find_asset_by_guid(&list, "999").is_none());
}

#[test]
fn farm_load_with_lookups_fills_external_metadata() {
    let doc = parse(SYNTH_FARM);
    let asset = asset_node(&doc);
    let names = names_from(&[
        ("1400000100", "Test Farm Display"),
        ("900", "Test Menu"),
        ("999", "Chain Object"),
    ]);
    let menus = vec!["900".to_owned()];
    let effects = vec!["effect_a".to_owned(), "effect_b".to_owned()];
    let workforce = parse(
        "<ModOps><ModOp><Asset><Values><WorkforceMenu><BoostableFactories>\
         <Item><Factory>1400000100</Factory></Item>\
         <Item><Factory>100451</Factory></Item>\
         </BoostableFactories></WorkforceMenu></Values></Asset></ModOp></ModOps>",
    );
    let mut lookups = EditorLookups::empty();
    lookups.names = Some(&names);
    lookups.menus_using = &menus;
    lookups.effects = &effects;
    lookups.workforce_menu = Some(&workforce);
    let farm = FarmModel::load_with_lookups(&doc, asset, &lookups).expect("load farm");
    assert_eq!(farm.display_name.as_deref(), Some("Test Farm Display"));
    assert!(farm.production_boost);
    assert_eq!(farm.effects, effects);
    assert_eq!(
        farm.build_menu,
        vec![modtool_features::editors::BuildMenuRow {
            menu_name: "Test Menu".to_owned(),
            position: "replace".to_owned(),
            object_name: "Test Farm Display".to_owned(),
            menu_guid: "900".to_owned(),
            chain_guid: "1400000100".to_owned(),
            position_flag: 2,
            default_position: 1,
        }]
    );
    assert_eq!(
        farm.build_menu[0].list_view_text(),
        "Test Menu|replace|Test Farm Display|900|1400000100|2|1"
    );

    // ISPRODBOOSTENABLED text/file helpers agree with the lookup.
    let wf_xml = workforce.to_string();
    assert!(is_prod_boost_enabled(&wf_xml, "1400000100").unwrap());
    assert!(!is_prod_boost_enabled(&wf_xml, "1400000999").unwrap());
    assert!(is_prod_boost_enabled_doc(&workforce, "100451"));
}

#[test]
fn farm_unchanged_round_trip_is_byte_identical() {
    let mut doc = parse(SYNTH_FARM);
    let asset = asset_node(&doc);
    let farm = FarmModel::load(&doc, asset).expect("load");
    let changed = farm.apply(&mut doc, asset).expect("apply");
    assert_eq!(changed, 0, "unchanged farm save must not patch the DOM");
    assert_eq!(doc.to_string(), SYNTH_FARM);
}

#[test]
fn farm_edits_patch_only_changed_fields_and_preserve_unknowns() {
    let mut doc = parse(SYNTH_FARM);
    let asset = asset_node(&doc);
    let mut farm = FarmModel::load(&doc, asset).expect("load");
    farm.name = Some("Custom Farm".to_owned());
    farm.icon_filename = Some("data/modgraphics/icons/icon_custom_farm.png".to_owned());
    farm.info_description = Some("1400000999".to_owned());
    farm.object_id = Some("CustomID".to_owned());
    farm.regions = RegionSet {
        moderate: true,
        africa: true,
        ..RegionSet::new()
    };
    farm.set_cost(0, Some("1010017".into()), Some("600".into()));
    farm.set_cost(2, Some("1010205".into()), Some("5".into()));
    farm.push_cost(CostItem::new("114356", "9"));
    farm.set_maintenance(0, Some("1010017".into()), Some("40".into()));
    farm.set_maintenance(1, Some("1010052".into()), Some("30".into()));
    farm.influence_cost_type = Some("Influence".to_owned());
    farm.influence_cost_points = Some("50".to_owned());
    farm.participant_archetype = Some("Resident_tier05_atWork".to_owned());
    farm.factory_outputs[0] = FactoryItem::new("1010193", "2", "3");
    farm.factory_outputs
        .push(FactoryItem::new("1010194", "1", "2"));
    farm.cycle_time = "45".to_owned();
    farm.is_main_factory = false;
    farm.needed_fertility = Some("120017".to_owned());
    farm.model_filename = Some("data/graphics/new.cfg".to_owned());
    farm.mandatory_industrialization = true;
    farm.boosted_by_industrialization = true;
    farm.requires_heat = false;
    farm.module.fertilizer_module = Some("25242".to_owned());
    farm.module.additional_module = Some("269999".to_owned());
    farm.module.module_guid = Some("1010271".to_owned());
    farm.module.module_limit = Some("88".to_owned());
    farm.module.module_build_radius = "7".to_owned();
    farm.module.hard_farms_config = Some("2".to_owned());
    farm.module.irrigation = true;
    farm.module.irrigation_profit = false;
    farm.motorizable_type = Some("Silo".to_owned());
    farm.incident.fire.base_chance = Some("2.5".to_owned());
    farm.incident.fire.density_distance = None;
    farm.incident.riot.base_chance = Some("1.0".to_owned());
    farm.incident.explosion.base_chance = Some("4".to_owned());
    farm.incident.illness.happiness_min = Some("5".to_owned());

    let changed = farm.apply(&mut doc, asset).expect("apply");
    assert!(changed > 20, "expected many patches, got {changed}");

    assert_eq!(
        path_text(&doc, asset, &["Values", "Standard", "Name"]).as_deref(),
        Some("Custom Farm")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Standard", "IconFilename"]).as_deref(),
        Some("data/modgraphics/icons/icon_custom_farm.png")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Standard", "InfoDescription"]).as_deref(),
        Some("1400000999")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Standard", "ID"]).as_deref(),
        Some("CustomID")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Building", "AssociatedRegions"]).as_deref(),
        Some("Moderate;Africa")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Building", "TerrainType"]).as_deref(),
        Some("Coast")
    );
    // Region changed while the decal is on: original decal branch values.
    assert_eq!(
        path_text(&doc, asset, &["Values", "Blocking", "GroundDecalAsset"]).as_deref(),
        Some("100446")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Blocking", "GroundDecalInvisible"]).as_deref(),
        Some("102459")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &["Values", "Blocking", "GroundDecalAssetExtra"]
        )
        .as_deref(),
        Some("100691")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Blocking", "HasBuildingBaseTiles"]).as_deref(),
        Some("1")
    );

    // Costs: edited values patched in place, placeholders/Vectors/comments kept.
    let costs = doc
        .find_path(asset, &["Values", "Cost", "Costs"])
        .expect("Costs");
    let items = item_children(&doc, costs, "Item");
    assert_eq!(items.len(), 6);
    assert_eq!(
        path_text(&doc, items[0], &["Ingredient"]).as_deref(),
        Some("1010017")
    );
    assert_eq!(
        path_text(&doc, items[0], &["Amount"]).as_deref(),
        Some("600")
    );
    assert_eq!(
        path_text(&doc, items[2], &["Ingredient"]).as_deref(),
        Some("1010205")
    );
    assert_eq!(path_text(&doc, items[2], &["Amount"]).as_deref(), Some("5"));
    // Unedited VectorElement items keep their structure.
    assert!(
        doc.find_path(items[3], &["VectorElement", "InheritedIndex"])
            .is_some()
    );
    assert_eq!(
        path_text(&doc, items[3], &["Amount"]).as_deref(),
        Some("250")
    );
    assert!(doc.find_path(items[4], &["VectorElement"]).is_some());
    assert_eq!(
        path_text(&doc, items[5], &["Ingredient"]).as_deref(),
        Some("114356")
    );
    assert_eq!(path_text(&doc, items[5], &["Amount"]).as_deref(), Some("9"));
    assert!(
        doc.children(costs)
            .any(|child| doc.comment(child) == Some(" keep: cost comment ")
                || doc.comment(child).map(|c| c.trim()) == Some("keep: cost comment"))
    );

    // Maintenance: InactiveAmount recomputed, VectorElement/ShutdownThreshold kept.
    let maint = doc
        .find_path(asset, &["Values", "Maintenance", "Maintenances"])
        .expect("Maintenances");
    let maint_items = item_children(&doc, maint, "Item");
    assert_eq!(maint_items.len(), 2);
    assert_eq!(
        path_text(&doc, maint_items[0], &["Amount"]).as_deref(),
        Some("40")
    );
    assert_eq!(
        path_text(&doc, maint_items[0], &["InactiveAmount"]).as_deref(),
        Some("20")
    );
    assert_eq!(
        path_text(&doc, maint_items[1], &["Amount"]).as_deref(),
        Some("30")
    );
    assert_eq!(
        path_text(&doc, maint_items[1], &["InactiveAmount"]).as_deref(),
        Some("15")
    );
    assert_eq!(
        path_text(&doc, maint_items[1], &["ShutdownThreshold"]).as_deref(),
        Some("0.2")
    );
    assert!(
        doc.find_path(maint_items[1], &["VectorElement", "InheritedIndex"])
            .is_some()
    );

    assert_eq!(
        path_text(&doc, asset, &["Values", "Cost", "InfluenceCostType"]).as_deref(),
        Some("Influence")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Cost", "InfluenceCostPoints"]).as_deref(),
        Some("50")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &["Values", "Selection", "ParticipantMessageArcheType"]
        )
        .as_deref(),
        Some("Resident_tier05_atWork")
    );
    let outputs = doc
        .find_path(asset, &["Values", "FactoryBase", "FactoryOutputs"])
        .expect("FactoryOutputs");
    let output_items = item_children(&doc, outputs, "Item");
    assert_eq!(output_items.len(), 2);
    assert_eq!(
        path_text(&doc, output_items[0], &["Product"]).as_deref(),
        Some("1010193")
    );
    assert_eq!(
        path_text(&doc, output_items[0], &["StorageAmount"]).as_deref(),
        Some("3")
    );
    assert_eq!(
        path_text(&doc, output_items[1], &["Product"]).as_deref(),
        Some("1010194")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "FactoryBase", "CycleTime"]).as_deref(),
        Some("45")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "FactoryBase", "IsMainFactory"]).as_deref(),
        Some("0")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Factory7", "NeededFertility"]).as_deref(),
        Some("120017")
    );
    // Sibling in Factory7 is preserved.
    assert_eq!(
        path_text(&doc, asset, &["Values", "Factory7", "IsAgriculture"]).as_deref(),
        Some("1")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &["Values", "Object", "Variations", "Item", "Filename"]
        )
        .as_deref(),
        Some("data/graphics/new.cfg")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &["Values", "Industrializable", "MandatoryIndustrialization"]
        )
        .as_deref(),
        Some("1")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &["Values", "Industrializable", "BoostedByIndustrialization"]
        )
        .as_deref(),
        Some("1")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Heated", "RequiresHeat"]).as_deref(),
        Some("0")
    );
    assert!(
        doc.find_path(asset, &["Values", "Heated", "MissingHeatInfolayer"])
            .is_none()
    );
    // Farm save never touches LogisticNode (the Farm loader/saver has no
    // railway field; only the factory editor does). Both children survive.
    assert_eq!(
        path_text(&doc, asset, &["Values", "LogisticNode", "PathLayers"]).as_deref(),
        Some("Street;Railway")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "LogisticNode", "OilPumpsNeeded"]).as_deref(),
        Some("1")
    );
    // ModuleOwner edits.
    assert_eq!(
        path_text(
            &doc,
            asset,
            &["Values", "ModuleOwner", "FertilizerModuleData", "Module"]
        )
        .as_deref(),
        Some("25242")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "ModuleOwner", "AdditionalModule"]).as_deref(),
        Some("269999")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &[
                "Values",
                "ModuleOwner",
                "ConstructionOptions",
                "Item",
                "ModuleGUID"
            ]
        )
        .as_deref(),
        Some("1010271")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &["Values", "ModuleOwner", "ModuleLimits", "Main", "Limit"]
        )
        .as_deref(),
        Some("88")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "ModuleOwner", "ModuleBuildRadius"]).as_deref(),
        Some("7")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "ModuleOwner", "HardFarmsConfig"]).as_deref(),
        Some("2")
    );
    // Africa + irrigation on: original branch 1 configuration.
    assert_eq!(
        path_text(
            &doc,
            asset,
            &["Values", "ModuleOwner", "EnableIrrigationFertilizer"]
        )
        .as_deref(),
        Some("1")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &["Values", "ModuleOwner", "IrrigationLevelsWorking"]
        )
        .as_deref(),
        Some("LowWater;MediumWater;HighWater;FullWater")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &[
                "Values",
                "ModuleOwner",
                "AmountNonIrrigatedModulesRequiredForInfolayer"
            ]
        )
        .as_deref(),
        Some("4")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &["Values", "ModuleOwner", "MissingIrrigationInfolayerIcon"]
        )
        .as_deref(),
        Some("125036")
    );
    assert!(
        doc.find_path(
            asset,
            &["Values", "ModuleOwner", "IrrigationLevelsBoosting"]
        )
        .is_none()
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Motorizable", "MotorizableType"]).as_deref(),
        Some("Silo")
    );
    // Incident: patched fields plus untouched unknown siblings.
    assert_eq!(
        path_text(
            &doc,
            asset,
            &[
                "Values",
                "IncidentInfectable",
                "IncidentInfectionChanceFactors",
                "Fire",
                "BaseChance"
            ]
        )
        .as_deref(),
        Some("2.5")
    );
    assert!(
        doc.find_path(
            asset,
            &[
                "Values",
                "IncidentInfectable",
                "IncidentInfectionChanceFactors",
                "Fire",
                "DensityDistance"
            ]
        )
        .is_none()
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &[
                "Values",
                "IncidentInfectable",
                "IncidentInfectionChanceFactors",
                "Fire",
                "DensityFactor"
            ]
        )
        .as_deref(),
        Some("0.025")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &[
                "Values",
                "IncidentInfectable",
                "IncidentInfectionChanceFactors",
                "Fire",
                "FactoryProductivityFactor"
            ]
        )
        .as_deref(),
        Some("0.1")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &[
                "Values",
                "IncidentInfectable",
                "IncidentInfectionChanceFactors",
                "Riot",
                "BaseChance"
            ]
        )
        .as_deref(),
        Some("1.0")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &[
                "Values",
                "IncidentInfectable",
                "IncidentInfectionChanceFactors",
                "Riot",
                "FactoryHappinessFactor"
            ]
        )
        .as_deref(),
        Some("0.2")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &[
                "Values",
                "IncidentInfectable",
                "IncidentInfectionChanceFactors",
                "Riot",
                "HappinessThreshold"
            ]
        )
        .as_deref(),
        Some("20")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &[
                "Values",
                "IncidentInfectable",
                "IncidentInfectionChanceFactors",
                "Explosion",
                "BaseChance"
            ]
        )
        .as_deref(),
        Some("4")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &[
                "Values",
                "IncidentInfectable",
                "IncidentInfectionChanceFactors",
                "Illness",
                "HappinessMin"
            ]
        )
        .as_deref(),
        Some("5")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &[
                "Values",
                "IncidentInfectable",
                "Infectable",
                "Illness",
                "Escalated"
            ]
        )
        .as_deref(),
        Some("0")
    );
    // Unknown XML, comments and untouched sections survive.
    assert_eq!(
        path_text(&doc, asset, &["Values", "CustomThing"]).as_deref(),
        Some("keep me")
    );
    assert_eq!(
        item_children(&doc, doc.root_element().unwrap(), "Template").len(),
        1
    );
    assert_eq!(
        item_children(&doc, doc.root_element().unwrap(), "Values").len(),
        1
    );
    assert!(
        doc.to_string().contains("<!-- keep: top comment -->")
            || doc.to_string().contains("keep: top comment")
    );

    // Re-loading the patched asset reproduces the model.
    let reloaded = FarmModel::load(&doc, asset).expect("reload");
    assert_eq!(reloaded.name, farm.name);
    assert_eq!(reloaded.icon_filename, farm.icon_filename);
    assert_eq!(reloaded.info_description, farm.info_description);
    assert_eq!(reloaded.object_id, farm.object_id);
    assert_eq!(reloaded.regions, farm.regions);
    assert_eq!(reloaded.terrain, farm.terrain);
    assert_eq!(reloaded.show_decals_offshore, farm.show_decals_offshore);
    assert_eq!(reloaded.costs, farm.costs);
    assert_eq!(reloaded.maintenance, farm.maintenance);
    assert_eq!(reloaded.influence_cost_type, farm.influence_cost_type);
    assert_eq!(reloaded.influence_cost_points, farm.influence_cost_points);
    assert_eq!(reloaded.participant_archetype, farm.participant_archetype);
    assert_eq!(reloaded.factory_outputs, farm.factory_outputs);
    assert_eq!(reloaded.cycle_time, farm.cycle_time);
    assert_eq!(reloaded.is_main_factory, farm.is_main_factory);
    assert_eq!(reloaded.needed_fertility, farm.needed_fertility);
    assert_eq!(reloaded.model_filename, farm.model_filename);
    assert_eq!(
        reloaded.mandatory_industrialization,
        farm.mandatory_industrialization
    );
    assert_eq!(
        reloaded.boosted_by_industrialization,
        farm.boosted_by_industrialization
    );
    assert_eq!(reloaded.requires_heat, farm.requires_heat);
    assert_eq!(reloaded.area_mode, farm.area_mode);
    assert_eq!(reloaded.module, farm.module);
    assert_eq!(reloaded.motorizable_type, farm.motorizable_type);
    assert_eq!(reloaded.incident, farm.incident);
    assert_eq!(reloaded, farm);
}

#[test]
fn farm_clear_fields_and_switch_area_modes() {
    let mut doc = parse(SYNTH_FARM);
    let asset = asset_node(&doc);
    let mut farm = FarmModel::load(&doc, asset).expect("load");
    farm.name = None;
    farm.icon_filename = None;
    farm.info_description = None;
    farm.object_id = None;
    farm.participant_archetype = None;
    farm.needed_fertility = None;
    farm.regions = RegionSet::new();
    farm.costs.clear();
    farm.maintenance.clear();
    farm.factory_outputs.clear();
    farm.cycle_time = String::new();
    farm.is_main_factory = false;
    farm.mandatory_industrialization = false;
    farm.boosted_by_industrialization = true;
    farm.requires_heat = false;
    farm.incident = IncidentFactors::zero();
    farm.area_mode = FarmAreaMode::Range;
    farm.free_area.max_worker_amount = Some("10".to_owned());
    farm.free_area.needed_area_percent = Some("25".to_owned());
    farm.free_area.influence_radius = Some("30".to_owned());
    farm.free_area.worker_pause = Some("5".to_owned());
    farm.free_area.worker_unit = Some("1010052".to_owned());
    farm.free_area.free_area_type = Some("PlantFarm".to_owned());
    farm.free_area.cut_tree = true;
    // `motorizable_type` is left at "Tractor": the Range branch never touches
    // Motorizable (original SAVEFARM 54213-54245), so it must survive.
    let changed = farm.apply(&mut doc, asset).expect("apply");
    assert!(changed > 10);

    assert!(path_text(&doc, asset, &["Values", "Standard", "Name"]).is_none());
    assert!(path_text(&doc, asset, &["Values", "Standard", "IconFilename"]).is_none());
    assert!(path_text(&doc, asset, &["Values", "Standard", "InfoDescription"]).is_none());
    assert!(path_text(&doc, asset, &["Values", "Standard", "ID"]).is_none());
    assert!(
        path_text(
            &doc,
            asset,
            &["Values", "Selection", "ParticipantMessageArcheType"]
        )
        .is_none()
    );
    assert!(path_text(&doc, asset, &["Values", "Factory7", "NeededFertility"]).is_none());
    assert_eq!(
        path_text(&doc, asset, &["Values", "Factory7", "IsAgriculture"]).as_deref(),
        Some("1"),
        "clearing NeededFertility must not delete sibling Factory7 children"
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Building", "AssociatedRegions"]).as_deref(),
        Some("")
    );
    let costs = doc
        .find_path(asset, &["Values", "Cost", "Costs"])
        .expect("Costs");
    assert!(item_children(&doc, costs, "Item").is_empty());
    assert!(
        doc.children(costs)
            .any(|child| doc.comment(child).map(|c| c.trim()) == Some("keep: cost comment")),
        "cost comment survives removing all items"
    );
    let maint = doc
        .find_path(asset, &["Values", "Maintenance", "Maintenances"])
        .expect("Maintenances");
    assert!(item_children(&doc, maint, "Item").is_empty());
    let outputs = doc
        .find_path(asset, &["Values", "FactoryBase", "FactoryOutputs"])
        .expect("FactoryOutputs");
    assert!(item_children(&doc, outputs, "Item").is_empty());
    assert_eq!(
        path_text(&doc, asset, &["Values", "FactoryBase", "CycleTime"]).as_deref(),
        Some("30")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "FactoryBase", "IsMainFactory"]).as_deref(),
        Some("0")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &["Values", "Industrializable", "BoostedByIndustrialization"]
        )
        .as_deref(),
        Some("1")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Heated", "RequiresHeat"]).as_deref(),
        Some("0")
    );
    assert!(
        doc.find_path(asset, &["Values", "Heated", "MissingHeatInfolayer"])
            .is_none()
    );
    assert!(doc.find_path(asset, &["Values", "ModuleOwner"]).is_none());
    assert_eq!(
        path_text(&doc, asset, &["Values", "LogisticNode", "PathLayers"]).as_deref(),
        Some("Street;Railway")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "LogisticNode", "OilPumpsNeeded"]).as_deref(),
        Some("1")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Motorizable", "MotorizableType"]).as_deref(),
        Some("Tractor")
    );
    // FreeAreaProductivity created with all fields, CutTree=1 (fix: original
    // never wrote 1).
    for (field, value) in [
        ("MaxWorkerAmount", "10"),
        ("NeededAreaPercent", "25"),
        ("InfluenceRadius", "30"),
        ("WorkerPause", "5"),
        ("WorkerUnit", "1010052"),
        ("FreeAreaType", "PlantFarm"),
        ("CutTree", "1"),
    ] {
        assert_eq!(
            path_text(&doc, asset, &["Values", "FreeAreaProductivity", field]).as_deref(),
            Some(value),
            "{field}"
        );
    }
    // Incident known fields cleared, unknown factor fields and Infectable kept.
    let factors = doc
        .find_path(
            asset,
            &[
                "Values",
                "IncidentInfectable",
                "IncidentInfectionChanceFactors",
            ],
        )
        .expect("factors");
    let fire = doc.child(factors, "Fire").expect("Fire");
    assert!(doc.child(fire, "DensityDistance").is_none());
    assert!(doc.child(fire, "FactoryProductivityFactor").is_none());
    assert!(doc.child(fire, "FactoryUndertimeFactor").is_none());
    assert_eq!(
        path_text(&doc, fire, &["DensityFactor"]).as_deref(),
        Some("0.025")
    );
    let riot = doc.child(factors, "Riot").expect("Riot");
    assert!(doc.child(riot, "FactoryOvertimeFactor").is_none());
    assert_eq!(
        path_text(&doc, riot, &["FactoryHappinessFactor"]).as_deref(),
        Some("0.2")
    );
    assert_eq!(
        path_text(&doc, riot, &["HappinessThreshold"]).as_deref(),
        Some("20")
    );
    assert!(
        doc.find_path(
            asset,
            &[
                "Values",
                "IncidentInfectable",
                "Infectable",
                "Illness",
                "Escalated"
            ]
        )
        .is_some()
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "CustomThing"]).as_deref(),
        Some("keep me")
    );

    let reloaded = FarmModel::load(&doc, asset).expect("reload");
    assert_eq!(reloaded.name, None);
    assert_eq!(reloaded.icon_filename, None);
    assert_eq!(reloaded.info_description, None);
    assert_eq!(reloaded.object_id, None);
    assert_eq!(reloaded.participant_archetype, None);
    assert_eq!(reloaded.needed_fertility, None);
    assert_eq!(reloaded.regions, RegionSet::new());
    assert_eq!(reloaded.terrain, TerrainType::Coast);
    assert!(reloaded.show_decals_offshore);
    assert!(reloaded.costs.is_empty());
    assert!(reloaded.maintenance.is_empty());
    assert!(reloaded.factory_outputs.is_empty());
    assert_eq!(reloaded.cycle_time, "30");
    assert!(!reloaded.is_main_factory);
    assert!(!reloaded.mandatory_industrialization);
    assert!(reloaded.boosted_by_industrialization);
    assert!(!reloaded.requires_heat);
    assert_eq!(reloaded.area_mode, FarmAreaMode::Range);
    assert_eq!(reloaded.module, Default::default());
    assert_eq!(reloaded.free_area, farm.free_area);
    assert_eq!(reloaded.motorizable_type.as_deref(), Some("Tractor"));
    assert_eq!(reloaded.incident, IncidentFactors::zero());

    // CutTree true -> false writes "0"; a second unchanged apply is a no-op.
    let mut farm = reloaded;
    farm.free_area.cut_tree = false;
    let changed = farm.apply(&mut doc, asset).expect("apply cut tree off");
    assert_eq!(changed, 1);
    assert_eq!(
        path_text(&doc, asset, &["Values", "FreeAreaProductivity", "CutTree"]).as_deref(),
        Some("0")
    );
    assert_eq!(farm.apply(&mut doc, asset).expect("idempotent apply"), 0);

    // Switch Range -> Modules: FreeAreaProductivity is removed, ModuleOwner
    // rebuilt, both irrigation branches (working + profit) written.
    let mut farm = FarmModel::load(&doc, asset).expect("reload range");
    farm.area_mode = FarmAreaMode::Modules;
    farm.module.fertilizer_module = Some("25240".to_owned());
    farm.module.additional_module = Some("269839".to_owned());
    farm.module.module_guid = Some("1010270".to_owned());
    farm.module.module_limit = Some("144".to_owned());
    farm.module.module_build_radius = "5".to_owned();
    farm.module.hard_farms_config = Some("1".to_owned());
    farm.module.irrigation = true;
    farm.module.irrigation_profit = true;
    farm.regions = RegionSet {
        africa: true,
        ..RegionSet::new()
    };
    let changed = farm.apply(&mut doc, asset).expect("apply modules");
    assert!(changed > 5);
    assert!(
        doc.find_path(asset, &["Values", "FreeAreaProductivity"])
            .is_none()
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &["Values", "ModuleOwner", "ModuleLimits", "Main", "Limit"]
        )
        .as_deref(),
        Some("144")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "ModuleOwner", "ModuleBuildRadius"]).as_deref(),
        Some("5")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &["Values", "ModuleOwner", "EnableIrrigationFertilizer"]
        )
        .as_deref(),
        Some("1")
    );
    for (field, value) in [
        (
            "IrrigationLevelsWorking",
            "LowWater;MediumWater;HighWater;FullWater",
        ),
        ("AmountNonIrrigatedModulesRequiredForInfolayer", "4"),
        ("MissingIrrigationInfolayerIcon", "125036"),
        (
            "IrrigationLevelsBoosting",
            "LowWater;MediumWater;HighWater;FullWater",
        ),
        ("MaxProductivityBoostForBoostedModules", "100"),
    ] {
        assert_eq!(
            path_text(&doc, asset, &["Values", "ModuleOwner", field]).as_deref(),
            Some(value),
            "{field}"
        );
    }
    let reloaded = FarmModel::load(&doc, asset).expect("reload modules");
    assert_eq!(reloaded.area_mode, FarmAreaMode::Modules);
    assert!(reloaded.module.irrigation && reloaded.module.irrigation_profit);
    assert_eq!(reloaded.module.module_guid.as_deref(), Some("1010270"));
    assert!(
        farm.apply(&mut doc, asset)
            .expect("idempotent modules apply")
            == 0
    );
}

#[test]
fn list_removals_and_insertions_keep_inherited_metadata_aligned() {
    // Remove cost/maintenance slots from SYNTH_FARM: the surviving items keep
    // their VectorElement/ShutdownThreshold children in place instead of
    // shifting metadata to a different model entry.
    let mut doc = parse(SYNTH_FARM);
    let asset = asset_node(&doc);
    let mut farm = FarmModel::load(&doc, asset).expect("load");
    farm.set_cost(0, None, None);
    farm.set_maintenance(0, None, None);
    farm.apply(&mut doc, asset).expect("apply removals");
    let costs = doc
        .find_path(asset, &["Values", "Cost", "Costs"])
        .expect("Costs");
    let items = item_children(&doc, costs, "Item");
    assert_eq!(items.len(), 4, "old slot 0 removed; 4 items remain");
    assert_eq!(
        path_text(&doc, items[0], &["Ingredient"]).as_deref(),
        Some("1010196")
    );
    assert_eq!(path_text(&doc, items[0], &["Amount"]).as_deref(), Some("4"));
    assert_eq!(
        path_text(&doc, items[1], &["Ingredient"]).as_deref(),
        Some("1010205")
    );
    assert_eq!(
        path_text(&doc, items[2], &["VectorElement", "InheritedIndex"]).as_deref(),
        Some("2")
    );
    assert_eq!(
        path_text(&doc, items[2], &["Amount"]).as_deref(),
        Some("250")
    );
    assert_eq!(
        path_text(&doc, items[3], &["VectorElement", "InheritedIndex"]).as_deref(),
        Some("3")
    );
    assert_eq!(
        reloaded_costs(&doc, asset),
        farm.costs,
        "reloaded cost list equals the model after removal"
    );
    let maint = doc
        .find_path(asset, &["Values", "Maintenance", "Maintenances"])
        .expect("Maintenances");
    let maint_items = item_children(&doc, maint, "Item");
    assert_eq!(maint_items.len(), 1);
    assert_eq!(
        path_text(&doc, maint_items[0], &["Product"]).as_deref(),
        Some("1010052")
    );
    assert_eq!(
        path_text(&doc, maint_items[0], &["VectorElement", "InheritedIndex"]).as_deref(),
        Some("1")
    );
    assert_eq!(
        path_text(&doc, maint_items[0], &["ShutdownThreshold"]).as_deref(),
        Some("0.2")
    );
    let reloaded = FarmModel::load(&doc, asset).expect("reload");
    assert_eq!(reloaded.costs, farm.costs);
    assert_eq!(reloaded.maintenance, farm.maintenance);

    // Insert a cost item in the middle: old items keep their metadata and the
    // new item is placed between them in DOM order.
    let mut doc = parse(SYNTH_FARM);
    let asset = asset_node(&doc);
    let mut farm = FarmModel::load(&doc, asset).expect("load");
    farm.costs.insert(1, CostItem::new("999", "1"));
    farm.apply(&mut doc, asset).expect("apply insertion");
    let costs = doc
        .find_path(asset, &["Values", "Cost", "Costs"])
        .expect("Costs");
    let items = item_children(&doc, costs, "Item");
    assert_eq!(items.len(), 6);
    assert_eq!(
        path_text(&doc, items[0], &["Ingredient"]).as_deref(),
        Some("1010017")
    );
    assert_eq!(
        path_text(&doc, items[1], &["Ingredient"]).as_deref(),
        Some("999")
    );
    assert_eq!(
        path_text(&doc, items[2], &["Ingredient"]).as_deref(),
        Some("1010196")
    );
    assert_eq!(
        path_text(&doc, items[3], &["VectorElement", "InheritedIndex"]).as_deref(),
        None,
        "old item 2 is the ingredient-only placeholder"
    );
    assert_eq!(
        path_text(&doc, items[4], &["VectorElement", "InheritedIndex"]).as_deref(),
        Some("2")
    );
    assert_eq!(
        path_text(&doc, items[5], &["VectorElement", "InheritedIndex"]).as_deref(),
        Some("3")
    );
    assert_eq!(reloaded_costs(&doc, asset), farm.costs);

    // Factory inputs/outputs use the same alignment: prepend an output.
    let mut doc = parse(SYNTH_FACTORY);
    let asset = asset_node(&doc);
    let mut factory = FactoryModel::load(&doc, asset).expect("load");
    factory
        .outputs
        .insert(0, FactoryItem::new("120099", "4", "5"));
    factory.inputs.remove(0);
    factory
        .apply(&mut doc, asset)
        .expect("apply factory list edits");
    let outputs = doc
        .find_path(asset, &["Values", "FactoryBase", "FactoryOutputs"])
        .expect("FactoryOutputs");
    let output_items = item_children(&doc, outputs, "Item");
    assert_eq!(output_items.len(), 3);
    assert_eq!(
        path_text(&doc, output_items[0], &["Product"]).as_deref(),
        Some("120099")
    );
    assert_eq!(
        path_text(&doc, output_items[1], &["Product"]).as_deref(),
        Some("120032")
    );
    assert_eq!(
        path_text(&doc, output_items[2], &["Product"]).as_deref(),
        Some("120033")
    );
    let inputs = doc
        .find_path(asset, &["Values", "FactoryBase", "FactoryInputs"])
        .expect("FactoryInputs");
    let input_items = item_children(&doc, inputs, "Item");
    assert_eq!(input_items.len(), 1);
    assert_eq!(
        path_text(&doc, input_items[0], &["Product"]).as_deref(),
        Some("1591")
    );
    assert_eq!(
        path_text(&doc, input_items[0], &["StorageAmount"]).as_deref(),
        Some("12")
    );
    let reloaded = FactoryModel::load(&doc, asset).expect("reload");
    assert_eq!(reloaded.outputs, factory.outputs);
    assert_eq!(reloaded.inputs, factory.inputs);
}

fn reloaded_costs(doc: &Document, asset: NodeId) -> Vec<CostItem> {
    let Some(costs) = doc.find_path(asset, &["Values", "Cost", "Costs"]) else {
        return Vec::new();
    };
    item_children(doc, costs, "Item")
        .into_iter()
        .map(|item| CostItem {
            ingredient: path_text(doc, item, &["Ingredient"]).filter(|v| !v.is_empty()),
            amount: path_text(doc, item, &["Amount"]).filter(|v| !v.is_empty()),
        })
        .collect()
}

#[test]
fn terrain_and_decal_are_surgical_and_preserve_base_tiles() {
    let solid = r#"<Asset>
  <Template>FarmBuilding</Template>
  <Values>
    <Standard>
      <GUID>1400000110</GUID>
      <Name>solid_farm</Name>
    </Standard>
    <Building>
      <AssociatedRegions>Moderate</AssociatedRegions>
    </Building>
    <Blocking>
      <HasBuildingBaseTiles>1</HasBuildingBaseTiles>
    </Blocking>
    <FactoryBase>
      <FactoryOutputs>
        <Item>
          <Product>1010192</Product>
          <Amount>1</Amount>
          <StorageAmount>2</StorageAmount>
        </Item>
      </FactoryOutputs>
      <CycleTime>60</CycleTime>
    </FactoryBase>
  </Values>
</Asset>"#;
    let mut doc = parse(solid);
    let asset = asset_node(&doc);
    let mut farm = FarmModel::load(&doc, asset).expect("load");
    assert_eq!(farm.terrain, TerrainType::Terrain);
    assert!(!farm.show_decals_offshore);
    assert_eq!(farm.apply(&mut doc, asset).unwrap(), 0);
    assert_eq!(
        doc.to_string(),
        solid,
        "no TerrainType/Blocking default is invented"
    );

    // Region change alone does not trigger the decal branch while decals are
    // off, and HasBuildingBaseTiles is never zeroed.
    farm.regions = RegionSet {
        arctic: true,
        ..RegionSet::new()
    };
    farm.apply(&mut doc, asset).unwrap();
    assert_eq!(
        path_text(&doc, asset, &["Values", "Building", "AssociatedRegions"]).as_deref(),
        Some("Arctic")
    );
    assert!(
        doc.find_path(asset, &["Values", "Building", "TerrainType"])
            .is_none()
    );
    assert!(
        doc.find_path(asset, &["Values", "Blocking", "GroundDecalAsset"])
            .is_none()
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Blocking", "HasBuildingBaseTiles"]).as_deref(),
        Some("1")
    );

    // Choosing Coast auto-ticks the decal; Arctic uses the Arctic decal ids.
    farm.set_terrain_type(TerrainType::Coast);
    assert!(farm.show_decals_offshore);
    farm.apply(&mut doc, asset).unwrap();
    assert_eq!(
        path_text(&doc, asset, &["Values", "Building", "TerrainType"]).as_deref(),
        Some("Coast")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Blocking", "GroundDecalAsset"]).as_deref(),
        Some("114826")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Blocking", "GroundDecalInvisible"]).as_deref(),
        Some("113478")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Blocking", "HasBuildingBaseTiles"]).as_deref(),
        Some("1")
    );
    // Untouched sibling fields were not added by the decal branch.
    assert!(
        doc.find_path(asset, &["Values", "Blocking", "GroundDecalAssetExtra"])
            .is_none()
    );

    // Turning the decal off zeroes the three decal fields but keeps base tiles.
    farm.show_decals_offshore = false;
    farm.apply(&mut doc, asset).unwrap();
    for field in [
        "GroundDecalAsset",
        "GroundDecalAssetExtra",
        "GroundDecalInvisible",
    ] {
        assert_eq!(
            path_text(&doc, asset, &["Values", "Blocking", field]).as_deref(),
            Some("0"),
            "{field}"
        );
    }
    assert_eq!(
        path_text(&doc, asset, &["Values", "Blocking", "HasBuildingBaseTiles"]).as_deref(),
        Some("1")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Building", "TerrainType"]).as_deref(),
        Some("Coast")
    );
    // No more changes on an unchanged re-apply.
    assert_eq!(farm.apply(&mut doc, asset).unwrap(), 0);

    // XMLOUTPUTTERRAINTYPE targets (59358–59388) exposed as a pure value.
    let arctic = RegionSet {
        arctic: true,
        ..RegionSet::new()
    };
    assert_eq!(
        xml_output_terrain_type(TerrainType::Coast, true, arctic),
        TerrainOutput {
            terrain_type: "Coast",
            ground_decal_asset: "114826",
            ground_decal_invisible: "113478",
            ground_decal_asset_extra: None,
            has_building_base_tiles: Some("1"),
        }
    );
    let moderate = RegionSet {
        moderate: true,
        ..RegionSet::new()
    };
    assert_eq!(
        xml_output_terrain_type(TerrainType::WaterExcludingCoast, true, moderate),
        TerrainOutput {
            terrain_type: "Water_Excluding_Coast",
            ground_decal_asset: "100446",
            ground_decal_invisible: "102459",
            ground_decal_asset_extra: None,
            has_building_base_tiles: Some("1"),
        }
    );
    let no_decals = TerrainOutput {
        terrain_type: "Coast",
        ground_decal_asset: "0",
        ground_decal_invisible: "0",
        ground_decal_asset_extra: Some("0"),
        has_building_base_tiles: None,
    };
    assert_eq!(
        xml_output_terrain_type(TerrainType::Coast, false, arctic),
        no_decals
    );
    assert_eq!(
        xml_output_terrain_type(TerrainType::Terrain, true, arctic),
        TerrainOutput {
            terrain_type: "Terrain",
            ..no_decals
        }
    );
}

#[test]
fn incident_factors_patch_and_preserve_unknown_fields() {
    let mut doc = parse(SYNTH_FACTORY);
    let asset = asset_node(&doc);
    let mut factory = FactoryModel::load(&doc, asset).expect("load");
    assert_eq!(factory.incident.fire.base_chance.as_deref(), Some("2.5"));
    assert_eq!(
        factory.incident.fire.factory_undertime_factor.as_deref(),
        Some("0.05")
    );
    assert_eq!(
        factory.incident.riot.factory_overtime_factor.as_deref(),
        Some("0.4")
    );
    assert_eq!(factory.incident.explosion, Default::default());
    assert_eq!(xml_read_incident_infectable(&doc, asset), factory.incident);
    assert_eq!(factory.apply(&mut doc, asset).unwrap(), 0);
    assert_eq!(doc.to_string(), SYNTH_FACTORY);

    factory.incident.fire.base_chance = None;
    factory.incident.fire.factory_productivity_factor = Some("0.3".to_owned());
    factory.incident.riot.residence_happiness_factor = Some("0.2".to_owned());
    factory.incident.explosion.base_chance = Some("4".to_owned());
    factory.incident.explosion.satisfaction_threshold = Some("0".to_owned());
    factory.incident.illness.happiness_max = Some("10".to_owned());
    let changed = factory.apply(&mut doc, asset).expect("apply incident");
    assert!(changed >= 6);
    let factors = [
        "Values",
        "IncidentInfectable",
        "IncidentInfectionChanceFactors",
    ];
    assert!(
        doc.find_path(
            asset,
            &[factors[0], factors[1], factors[2], "Fire", "BaseChance"]
        )
        .is_none()
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &[
                factors[0],
                factors[1],
                factors[2],
                "Fire",
                "FactoryProductivityFactor"
            ]
        )
        .as_deref(),
        Some("0.3")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &[
                factors[0],
                factors[1],
                factors[2],
                "Riot",
                "ResidenceHappinessFactor"
            ]
        )
        .as_deref(),
        Some("0.2")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &[
                factors[0],
                factors[1],
                factors[2],
                "Riot",
                "FactoryHappinessFactor"
            ]
        )
        .as_deref(),
        Some("0.2")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &[
                factors[0],
                factors[1],
                factors[2],
                "Riot",
                "HappinessThreshold"
            ]
        )
        .as_deref(),
        Some("20")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &[
                factors[0],
                factors[1],
                factors[2],
                "Explosion",
                "BaseChance"
            ]
        )
        .as_deref(),
        Some("4")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &[
                factors[0],
                factors[1],
                factors[2],
                "Explosion",
                "SatisfactionThreshold"
            ]
        )
        .as_deref(),
        Some("0")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &[
                factors[0],
                factors[1],
                factors[2],
                "Illness",
                "HappinessMax"
            ]
        )
        .as_deref(),
        Some("10")
    );
    // No IncidentInfectable/Infectable container is invented.
    assert!(
        doc.find_path(asset, &["Values", "IncidentInfectable", "Infectable"])
            .is_none()
    );
    let reloaded = FactoryModel::load(&doc, asset).expect("reload");
    assert_eq!(reloaded.incident, factory.incident);
    assert_eq!(xml_read_incident_infectable(&doc, asset), factory.incident);

    // Standalone save helper: zeroing removes the known fields only.
    let mut standalone = parse(SYNTH_FACTORY);
    let standalone_asset = asset_node(&standalone);
    let changed = xml_make_save_incident_infectable(
        &IncidentFactors::zero(),
        &mut standalone,
        standalone_asset,
    )
    .expect("zero incident");
    assert_eq!(changed, 3);
    assert!(
        standalone
            .find_path(
                standalone_asset,
                &[factors[0], factors[1], factors[2], "Fire", "BaseChance"]
            )
            .is_none()
    );
    assert!(
        standalone
            .find_path(
                standalone_asset,
                &[
                    factors[0],
                    factors[1],
                    factors[2],
                    "Fire",
                    "FactoryUndertimeFactor"
                ]
            )
            .is_none()
    );
    assert!(
        standalone
            .find_path(
                standalone_asset,
                &[
                    factors[0],
                    factors[1],
                    factors[2],
                    "Riot",
                    "FactoryOvertimeFactor"
                ]
            )
            .is_none()
    );
    assert_eq!(
        path_text(
            &standalone,
            standalone_asset,
            &[
                factors[0],
                factors[1],
                factors[2],
                "Riot",
                "FactoryHappinessFactor"
            ]
        )
        .as_deref(),
        Some("0.2")
    );
}

// ---------------------------------------------------------------------------
// Factory load / round-trip / surgical save
// ---------------------------------------------------------------------------

#[test]
fn factory_load_reads_inputs_outputs_and_round_trips() {
    let doc = parse(SYNTH_FACTORY);
    let asset = asset_node(&doc);
    let factory = FactoryModel::load(&doc, asset).expect("load factory");
    assert_eq!(factory.guid, "1400000200");
    assert_eq!(factory.template, "FactoryBuilding7");
    assert_eq!(factory.name.as_deref(), Some("factory_test (Test Factory)"));
    assert_eq!(
        factory.icon_filename.as_deref(),
        Some("data/ui/factory.png")
    );
    assert_eq!(factory.info_description.as_deref(), Some("1400000201"));
    assert_eq!(factory.object_id.as_deref(), Some("TestFactory"));
    assert_eq!(
        factory.regions,
        RegionSet {
            moderate: true,
            ..RegionSet::new()
        }
    );
    assert_eq!(factory.terrain, TerrainType::WaterIncludingCoast);
    assert!(factory.show_decals_offshore);
    // Input 2 has Product+StorageAmount but no Amount: the original dropped
    // it (deviation 2); the port keeps it.
    assert_eq!(
        factory.inputs,
        vec![
            FactoryItem::new("1010236", "1", "6"),
            FactoryItem {
                product: Some("1591".into()),
                amount: None,
                storage_amount: Some("12".into()),
            },
        ]
    );
    // Both outputs are loaded (original only read the first).
    assert_eq!(
        factory.outputs,
        vec![
            FactoryItem::new("120032", "1", "4"),
            FactoryItem::new("120033", "2", "5"),
        ]
    );
    assert_eq!(factory.work_area, None);
    assert_eq!(factory.cycle_time, "60");
    assert!(factory.is_main_factory);
    assert_eq!(factory.needed_fertility.as_deref(), Some("1010571"));
    assert_eq!(
        factory.model_filename.as_deref(),
        Some("data/graphics/buildings/test/factory.cfg")
    );
    assert!(factory.mandatory_industrialization);
    assert!(factory.boosted_by_industrialization);
    assert!(
        factory.requires_heat,
        "an empty existing <Heated> counts as heated"
    );
    assert!(!factory.railway);
    assert_eq!(factory.costs.len(), 3);
    assert_eq!(factory.maintenance.len(), 1);
    assert_eq!(factory.sound_guid.as_deref(), Some("1400000200"));
    assert_eq!(factory.incident.fire.base_chance.as_deref(), Some("2.5"));
    assert!(factory.tiers.branches.is_empty());
    assert_eq!(factory.production_chain_guid, None);

    let parsed = load_factory_xml(SYNTH_FACTORY).expect("load_factory_xml");
    assert_eq!(parsed.guid, "1400000200");

    let mut doc = doc;
    let factory = FactoryModel::load(&doc, asset).expect("load");
    assert_eq!(factory.apply(&mut doc, asset).unwrap(), 0);
    assert_eq!(doc.to_string(), SYNTH_FACTORY);
}

#[test]
fn factory_load_with_lookups_builds_tiers_and_menu_rows() {
    let doc = parse(SYNTH_FACTORY);
    let asset = asset_node(&doc);
    let names = names_from(&[
        ("1400000200", "Test Factory Display"),
        ("700", "Factory Menu"),
        ("710", "Prod Chain 710"),
        ("1010236", "Input A"),
        ("1591", "Input B"),
    ]);
    let menus = vec!["700".to_owned()];
    let effects = vec!["fx".to_owned()];
    let mut index = FactoryIndex::new();
    index
        .outputs
        .insert("1010236".to_owned(), vec!["1400000900".to_owned()]);
    index
        .outputs
        .insert("1591".to_owned(), vec!["1400000901".to_owned()]);
    index
        .inputs
        .insert("1400000900".to_owned(), vec!["42".to_owned()]);
    index.inputs.insert("1400000901".to_owned(), Vec::new());
    index
        .outputs
        .insert("42".to_owned(), vec!["1400000902".to_owned()]);
    index
        .regions
        .insert("1400000900".to_owned(), "Moderate".to_owned());
    index
        .regions
        .insert("1400000901".to_owned(), "Moderate".to_owned());
    index
        .regions
        .insert("1400000902".to_owned(), "Moderate".to_owned());
    let selection = ChainSelection {
        regions: RegionSet {
            moderate: true,
            ..RegionSet::new()
        },
        participants: 0,
    };
    let resolve = |menu: &str| -> Option<String> { (menu == "700").then(|| "710".to_owned()) };
    let workforce = parse(
        "<ModOps><ModOp><Asset><Values><WorkforceMenu><BoostableFactories>\
         <Item><Factory>1400000200</Factory></Item>\
         </BoostableFactories></WorkforceMenu></Values></Asset></ModOp></ModOps>",
    );
    let mut lookups = EditorLookups::empty();
    lookups.names = Some(&names);
    lookups.menus_using = &menus;
    lookups.production_chain_for_menu = Some(&resolve);
    lookups.effects = &effects;
    lookups.factory_index = Some(&index);
    lookups.chain_selection = Some(&selection);
    lookups.workforce_menu = Some(&workforce);
    let factory = FactoryModel::load_with_lookups(&doc, asset, &lookups).expect("load");
    assert_eq!(
        factory.display_name.as_deref(),
        Some("Test Factory Display")
    );
    assert!(factory.production_boost);
    assert_eq!(factory.effects, effects);
    assert_eq!(factory.production_chain_guid.as_deref(), Some("710"));
    assert_eq!(factory.mod_tool_production_chain, None);
    assert_eq!(
        factory.build_menu,
        vec![modtool_features::editors::BuildMenuRow {
            menu_name: "Factory Menu".to_owned(),
            position: "replace".to_owned(),
            object_name: "Prod Chain 710".to_owned(),
            menu_guid: "700".to_owned(),
            chain_guid: "710".to_owned(),
            position_flag: 2,
            default_position: 1,
        }]
    );
    // CREATETIERS on load: input 1010236 -> 1400000900 -> input 42 ->
    // 1400000902 (tier 3); input 1591 -> 1400000901 (no inputs => no Tier2).
    assert_eq!(factory.tiers.branches.len(), 2);
    assert_eq!(factory.tiers.branches[0].building, "1400000900");
    assert!(factory.tiers.branches[0].tier2_emitted);
    assert_eq!(
        factory.tiers.branches[0].tier2,
        vec![Tier2Branch {
            building: "1400000902".to_owned(),
            tier3: Vec::new(),
            tier3_emitted: false,
        }]
    );
    assert_eq!(factory.tiers.branches[1].building, "1400000901");
    // $ODICTINPUTS exists with an empty list: the original still emits an
    // empty <Tier2></Tier2>, so tier2_emitted is true with no items.
    assert!(factory.tiers.branches[1].tier2_emitted);
    assert!(factory.tiers.branches[1].tier2.is_empty());
}

#[test]
fn factory_edits_patch_only_changed_fields_and_preserve_unknowns() {
    let mut doc = parse(SYNTH_FACTORY);
    let asset = asset_node(&doc);
    let mut factory = FactoryModel::load(&doc, asset).expect("load");
    factory.name = Some("Custom Factory".to_owned());
    factory.icon_filename = Some("data/modgraphics/icons/icon_custom_factory.png".to_owned());
    factory.info_description = Some("1400000299".to_owned());
    factory.object_id = Some("CustomFactoryID".to_owned());
    factory.regions = RegionSet {
        moderate: true,
        arctic: true,
        ..RegionSet::new()
    };
    factory.set_cost(0, Some("1010017".into()), Some("120".into()));
    factory.costs.push(CostItem::new("114356", "5"));
    factory.set_maintenance(0, Some("1010017".into()), Some("50".into()));
    factory.influence_cost_type = Some("Influence".to_owned());
    factory.influence_cost_points = Some("30".to_owned());
    factory.participant_archetype = Some("Resident_tier04_atWork".to_owned());
    factory.inputs[1].amount = Some("2".to_owned());
    factory.inputs[1].storage_amount = Some("14".to_owned());
    factory.outputs[1].amount = Some("3".to_owned());
    factory.cycle_time = "90".to_owned();
    factory.is_main_factory = false;
    factory.needed_fertility = None;
    factory.model_filename = Some("data/graphics/buildings/new/factory.cfg".to_owned());
    factory.mandatory_industrialization = false;
    factory.boosted_by_industrialization = false;
    factory.requires_heat = false;
    factory.railway = true;
    factory.incident.fire.base_chance = None;
    factory.incident.explosion.base_chance = Some("3".to_owned());
    factory.production_boost = true;
    let changed = factory.apply(&mut doc, asset).expect("apply");
    assert!(changed > 15);

    assert_eq!(
        path_text(&doc, asset, &["Values", "Standard", "Name"]).as_deref(),
        Some("Custom Factory")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Standard", "IconFilename"]).as_deref(),
        Some("data/modgraphics/icons/icon_custom_factory.png")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Standard", "InfoDescription"]).as_deref(),
        Some("1400000299")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Standard", "ID"]).as_deref(),
        Some("CustomFactoryID")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Building", "AssociatedRegions"]).as_deref(),
        Some("Moderate;Arctic")
    );
    // Arctic region + offshore decal => Arctic decal ids, Extra untouched.
    assert_eq!(
        path_text(&doc, asset, &["Values", "Blocking", "GroundDecalAsset"]).as_deref(),
        Some("114826")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Blocking", "GroundDecalInvisible"]).as_deref(),
        Some("113478")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &["Values", "Blocking", "GroundDecalAssetExtra"]
        )
        .as_deref(),
        Some("100691")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Blocking", "HasBuildingBaseTiles"]).as_deref(),
        Some("1")
    );
    let costs = doc
        .find_path(asset, &["Values", "Cost", "Costs"])
        .expect("Costs");
    let cost_items = item_children(&doc, costs, "Item");
    assert_eq!(cost_items.len(), 4);
    assert_eq!(
        path_text(&doc, cost_items[0], &["Amount"]).as_deref(),
        Some("120")
    );
    assert!(doc.find_path(cost_items[2], &["VectorElement"]).is_some());
    assert_eq!(
        path_text(&doc, cost_items[3], &["Ingredient"]).as_deref(),
        Some("114356")
    );
    let maint = doc
        .find_path(asset, &["Values", "Maintenance", "Maintenances"])
        .expect("Maintenances");
    let maint_items = item_children(&doc, maint, "Item");
    assert_eq!(maint_items.len(), 1);
    assert_eq!(
        path_text(&doc, maint_items[0], &["Amount"]).as_deref(),
        Some("50")
    );
    assert_eq!(
        path_text(&doc, maint_items[0], &["InactiveAmount"]).as_deref(),
        Some("25")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Cost", "InfluenceCostType"]).as_deref(),
        Some("Influence")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Cost", "InfluenceCostPoints"]).as_deref(),
        Some("30")
    );
    let inputs = doc
        .find_path(asset, &["Values", "FactoryBase", "FactoryInputs"])
        .expect("FactoryInputs");
    let input_items = item_children(&doc, inputs, "Item");
    assert_eq!(input_items.len(), 2);
    assert_eq!(
        path_text(&doc, input_items[1], &["Product"]).as_deref(),
        Some("1591")
    );
    assert_eq!(
        path_text(&doc, input_items[1], &["Amount"]).as_deref(),
        Some("2")
    );
    assert_eq!(
        path_text(&doc, input_items[1], &["StorageAmount"]).as_deref(),
        Some("14")
    );
    let outputs = doc
        .find_path(asset, &["Values", "FactoryBase", "FactoryOutputs"])
        .expect("FactoryOutputs");
    let output_items = item_children(&doc, outputs, "Item");
    assert_eq!(output_items.len(), 2);
    assert_eq!(
        path_text(&doc, output_items[1], &["Amount"]).as_deref(),
        Some("3")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "FactoryBase", "CycleTime"]).as_deref(),
        Some("90")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "FactoryBase", "IsMainFactory"]).as_deref(),
        Some("0")
    );
    assert!(
        doc.find_path(asset, &["Values", "Factory7", "NeededFertility"])
            .is_none()
    );
    assert!(doc.find_path(asset, &["Values", "Factory7"]).is_some());
    assert_eq!(
        path_text(
            &doc,
            asset,
            &["Values", "Object", "Variations", "Item", "Filename"]
        )
        .as_deref(),
        Some("data/graphics/buildings/new/factory.cfg")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &["Values", "Industrializable", "MandatoryIndustrialization"]
        )
        .as_deref(),
        Some("0")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &["Values", "Industrializable", "BoostedByIndustrialization"]
        )
        .as_deref(),
        Some("0")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Heated", "RequiresHeat"]).as_deref(),
        Some("0")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "LogisticNode", "PathLayers"]).as_deref(),
        Some("Street;Railway")
    );
    assert!(
        doc.find_path(
            asset,
            &[
                "Values",
                "IncidentInfectable",
                "IncidentInfectionChanceFactors",
                "Fire",
                "BaseChance"
            ]
        )
        .is_none()
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &[
                "Values",
                "IncidentInfectable",
                "IncidentInfectionChanceFactors",
                "Explosion",
                "BaseChance"
            ]
        )
        .as_deref(),
        Some("3")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &[
                "Values",
                "IncidentInfectable",
                "IncidentInfectionChanceFactors",
                "Riot",
                "FactoryHappinessFactor"
            ]
        )
        .as_deref(),
        Some("0.2")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "CustomThing"]).as_deref(),
        Some("factory keep")
    );

    // Everything except the external production_boost flag reloads exactly.
    let mut reloaded = FactoryModel::load(&doc, asset).expect("reload");
    reloaded.production_boost = true;
    assert_eq!(reloaded, factory);

    // Production boost is an extra ModOp, not an asset field (53662-53668).
    let boost = prod_boost_modop("1400000200").expect("boost modop");
    let modop = boost
        .descendants_named(boost.root(), "ModOp")
        .next()
        .expect("ModOp");
    assert_eq!(attr(&boost, modop, "Type").as_deref(), Some("Add"));
    assert_eq!(attr(&boost, modop, "GUID").as_deref(), Some("25000087"));
    assert_eq!(
        attr(&boost, modop, "Path").as_deref(),
        Some("/Values/WorkforceMenu/BoostableFactories")
    );
    assert_eq!(
        path_text(&boost, modop, &["Item", "Factory"]).as_deref(),
        Some("1400000200")
    );
}

#[test]
fn non_slot_work_area_does_not_create_or_rewrite_slot() {
    let mut doc = parse(SYNTH_FACTORY);
    let asset = asset_node(&doc);
    let mut factory = FactoryModel::load(&doc, asset).expect("load");
    factory.work_area = Some("1010542".to_owned());
    assert_eq!(factory.apply(&mut doc, asset).unwrap(), 0);
    assert!(doc.find_path(asset, &["Values", "Slot"]).is_none());
    assert_eq!(doc.to_string(), SYNTH_FACTORY);
    assert!(!factory.work_area_enabled());
}

#[test]
fn factory_clear_fields_behaviour() {
    let mut doc = parse(SYNTH_FACTORY);
    let asset = asset_node(&doc);
    let mut factory = FactoryModel::load(&doc, asset).expect("load");
    factory.name = None;
    factory.icon_filename = None;
    factory.info_description = None;
    factory.object_id = None;
    factory.regions = RegionSet::new();
    factory.costs.clear();
    factory.maintenance.clear();
    factory.inputs.clear();
    factory.outputs.clear();
    factory.cycle_time = String::new();
    factory.is_main_factory = false;
    factory.needed_fertility = None;
    factory.participant_archetype = None;
    factory.model_filename = None;
    factory.mandatory_industrialization = false;
    factory.boosted_by_industrialization = false;
    factory.requires_heat = false;
    factory.railway = false;
    factory.incident = IncidentFactors::zero();
    let changed = factory.apply(&mut doc, asset).expect("apply");
    assert!(changed > 8);
    assert!(path_text(&doc, asset, &["Values", "Standard", "Name"]).is_none());
    assert!(path_text(&doc, asset, &["Values", "Standard", "IconFilename"]).is_none());
    assert!(path_text(&doc, asset, &["Values", "Standard", "InfoDescription"]).is_none());
    assert!(path_text(&doc, asset, &["Values", "Standard", "ID"]).is_none());
    assert_eq!(
        path_text(&doc, asset, &["Values", "Building", "AssociatedRegions"]).as_deref(),
        Some("")
    );
    let cost_items = item_children(
        &doc,
        doc.find_path(asset, &["Values", "Cost", "Costs"]).unwrap(),
        "Item",
    );
    assert!(cost_items.is_empty());
    let maint_items = item_children(
        &doc,
        doc.find_path(asset, &["Values", "Maintenance", "Maintenances"])
            .unwrap(),
        "Item",
    );
    assert!(maint_items.is_empty());
    let input_items = item_children(
        &doc,
        doc.find_path(asset, &["Values", "FactoryBase", "FactoryInputs"])
            .unwrap(),
        "Item",
    );
    assert!(input_items.is_empty());
    let output_items = item_children(
        &doc,
        doc.find_path(asset, &["Values", "FactoryBase", "FactoryOutputs"])
            .unwrap(),
        "Item",
    );
    assert!(output_items.is_empty());
    assert_eq!(
        path_text(&doc, asset, &["Values", "FactoryBase", "CycleTime"]).as_deref(),
        Some("30")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "FactoryBase", "IsMainFactory"]).as_deref(),
        Some("0")
    );
    assert!(
        doc.find_path(asset, &["Values", "Factory7", "NeededFertility"])
            .is_none()
    );
    assert!(
        doc.find_path(
            asset,
            &["Values", "Selection", "ParticipantMessageArcheType"]
        )
        .is_none()
    );
    // Clearing the model filename leaves the old Variations (original
    // behaviour, deviation 16); changing it patches in place (tested above).
    assert_eq!(
        path_text(
            &doc,
            asset,
            &["Values", "Object", "Variations", "Item", "Filename"]
        )
        .as_deref(),
        Some("data/graphics/buildings/test/factory.cfg")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &["Values", "Industrializable", "MandatoryIndustrialization"]
        )
        .as_deref(),
        Some("0")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &["Values", "Industrializable", "BoostedByIndustrialization"]
        )
        .as_deref(),
        Some("0")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Heated", "RequiresHeat"]).as_deref(),
        Some("0")
    );
    for field in ["Fire", "Riot"] {
        let node = doc
            .find_path(
                asset,
                &[
                    "Values",
                    "IncidentInfectable",
                    "IncidentInfectionChanceFactors",
                    field,
                ],
            )
            .unwrap();
        assert_eq!(path_text(&doc, node, &["BaseChance"]), None);
        assert_eq!(path_text(&doc, node, &["FactoryUndertimeFactor"]), None);
        assert_eq!(path_text(&doc, node, &["FactoryOvertimeFactor"]), None);
    }
    assert_eq!(
        path_text(
            &doc,
            asset,
            &[
                "Values",
                "IncidentInfectable",
                "IncidentInfectionChanceFactors",
                "Riot",
                "FactoryHappinessFactor"
            ]
        )
        .as_deref(),
        Some("0.2")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "CustomThing"]).as_deref(),
        Some("factory keep")
    );
    // Second apply is a no-op.
    assert_eq!(factory.apply(&mut doc, asset).unwrap(), 0);
}

// ---------------------------------------------------------------------------
// SlotFactoryBuilding7 / CHECKSLOTOPTIONS / work areas
// ---------------------------------------------------------------------------

#[test]
fn slot_factory_work_area_selection_and_snap_fields() {
    assert!(!check_slot_options("FactoryBuilding7"));
    assert!(check_slot_options("SlotFactoryBuilding7"));
    assert!(check_slot_options("SlotFactoryBuilding7_Arctic"));
    assert_eq!(work_area_index("1010542"), Some(2));
    assert_eq!(work_area_index("120274"), Some(11));
    assert_eq!(work_area_index("not-a-work-area"), None);

    let mut doc = parse(SYNTH_SLOT);
    let asset = asset_node(&doc);
    let mut factory = FactoryModel::load(&doc, asset).expect("load slot");
    assert_eq!(factory.work_area.as_deref(), Some("1010542"));
    assert_eq!(factory.work_area_combo_index(), Some(2));
    assert!(factory.work_area_enabled());
    assert_eq!(
        factory.inputs,
        vec![FactoryItem {
            product: Some("1591".into()),
            amount: None,
            storage_amount: Some("12".into()),
        }]
    );
    assert_eq!(factory.apply(&mut doc, asset).unwrap(), 0);
    assert_eq!(doc.to_string(), SYNTH_SLOT);

    // 1010542 -> 1010543 (Iron): SlotType/WorkArea follow the combo table.
    factory.work_area = Some("1010543".to_owned());
    factory.apply(&mut doc, asset).unwrap();
    assert_eq!(
        path_text(&doc, asset, &["Values", "Slot", "SlotType"]).as_deref(),
        Some("Iron")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Slot", "WorkArea"]).as_deref(),
        Some("1010543")
    );
    assert!(
        doc.find_path(asset, &["Values", "Slot", "WorkAreaPathSnapDummy"])
            .is_none()
    );
    assert!(
        doc.find_path(asset, &["Values", "Slot", "WorkAreaSupportsLogistic"])
            .is_none()
    );
    let reloaded = FactoryModel::load(&doc, asset).expect("reload");
    assert_eq!(reloaded, factory);

    // 120274 (index 11): river slot with snap dummy + logistics.
    factory.work_area = Some("120274".to_owned());
    factory.apply(&mut doc, asset).unwrap();
    assert_eq!(
        path_text(&doc, asset, &["Values", "Slot", "SlotType"]).as_deref(),
        Some("River")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Slot", "WorkArea"]).as_deref(),
        Some("120274")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Slot", "WorkAreaPathSnapDummy"]).as_deref(),
        Some("slot_main")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Slot", "WorkAreaSupportsLogistic"]).as_deref(),
        Some("1")
    );
    assert!(
        doc.find_path(asset, &["Values", "Slot", "SnapsToSlot"])
            .is_none()
    );
    assert_eq!(FactoryModel::load(&doc, asset).unwrap(), factory);

    // 120271 (index 9): station slot with SnapDummy + SnapsToSlot, and no
    // SlotType/WorkArea children.
    factory.work_area = Some("120271".to_owned());
    factory.apply(&mut doc, asset).unwrap();
    assert!(
        doc.find_path(asset, &["Values", "Slot", "SlotType"])
            .is_none()
    );
    assert!(
        doc.find_path(asset, &["Values", "Slot", "WorkArea"])
            .is_none()
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Slot", "WorkAreaPathSnapDummy"]).as_deref(),
        Some("slot_station")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Slot", "SnapsToSlot"]).as_deref(),
        Some("1")
    );
    assert!(
        doc.find_path(asset, &["Values", "Slot", "WorkAreaSupportsLogistic"])
            .is_none()
    );

    // Back to Coal: station fields removed, table values restored.
    factory.work_area = Some("1010542".to_owned());
    factory.apply(&mut doc, asset).unwrap();
    assert_eq!(
        path_text(&doc, asset, &["Values", "Slot", "SlotType"]).as_deref(),
        Some("Coal")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Slot", "WorkArea"]).as_deref(),
        Some("1010542")
    );
    assert!(
        doc.find_path(asset, &["Values", "Slot", "SnapsToSlot"])
            .is_none()
    );
    assert!(
        doc.find_path(asset, &["Values", "Slot", "WorkAreaPathSnapDummy"])
            .is_none()
    );

    // Unknown WorkArea: preserve the current Slot instead of blanking it.
    factory.work_area = Some("999999".to_owned());
    assert_eq!(factory.apply(&mut doc, asset).unwrap(), 0);
    assert_eq!(
        path_text(&doc, asset, &["Values", "Slot", "SlotType"]).as_deref(),
        Some("Coal")
    );

    // River slot loaded with existing snap/logistic fields round-trips, and
    // switching to a normal work area removes those fields.
    let mut river = parse(SYNTH_RIVER_SLOT);
    let river_asset = asset_node(&river);
    let mut model = FactoryModel::load(&river, river_asset).expect("load river");
    assert_eq!(model.work_area.as_deref(), Some("120274"));
    assert_eq!(model.apply(&mut river, river_asset).unwrap(), 0);
    assert_eq!(river.to_string(), SYNTH_RIVER_SLOT);
    model.work_area = Some("1010542".to_owned());
    model.apply(&mut river, river_asset).unwrap();
    assert!(
        river
            .find_path(river_asset, &["Values", "Slot", "WorkAreaPathSnapDummy"])
            .is_none()
    );
    assert!(
        river
            .find_path(river_asset, &["Values", "Slot", "WorkAreaSupportsLogistic"])
            .is_none()
    );
    assert_eq!(
        path_text(&river, river_asset, &["Values", "Slot", "SlotType"]).as_deref(),
        Some("Coal")
    );
}

#[test]
fn slot_template_without_slot_round_trips() {
    let xml = r#"<Asset>
  <Template>SlotFactoryBuilding7</Template>
  <Values>
    <Standard>
      <GUID>1400000310</GUID>
      <Name>empty_slot</Name>
    </Standard>
    <FactoryBase>
      <FactoryOutputs>
        <Item><Product>1</Product><Amount>1</Amount><StorageAmount>1</StorageAmount></Item>
      </FactoryOutputs>
    </FactoryBase>
  </Values>
</Asset>"#;
    let mut doc = parse(xml);
    let asset = asset_node(&doc);
    let factory = FactoryModel::load(&doc, asset).expect("load");
    assert_eq!(factory.work_area, None);
    assert_eq!(factory.apply(&mut doc, asset).unwrap(), 0);
    assert_eq!(doc.to_string(), xml);
    assert!(doc.find_path(asset, &["Values", "Slot"]).is_none());
}

// ---------------------------------------------------------------------------
// Text/table helpers
// ---------------------------------------------------------------------------

#[test]
fn autoit_text_and_table_helpers() {
    let names = names_from(&[
        ("1", "One &amp; Two"),
        ("1400000100", "Grain Farm"),
        ("no_fertility", "No fertility"),
        ("900", "Menu A"),
        ("710", "Chain B"),
    ]);
    assert_eq!(text_for_id(&names, "1"), "One & Two");
    assert_eq!(text_for_id(&names, "0"), "");
    assert_eq!(text_for_id(&names, "42"), "42");
    assert_eq!(text_for_id(&names, "no_fertility"), "No fertility");
    assert_eq!(clean_string("Grain Farm", 1), "grain_farm");
    assert_eq!(clean_string("Größe 2", 1), "groesse_2");
    assert_eq!(clean_string("Ärger/Test?", 1), "aerger_test");
    assert_eq!(clean_string("Grain Farm", 2), "Grain Farm");
    assert_eq!(clean_string("Grain Farm", 0), "Grain Farm");
    assert_eq!(clean_string("a@b.c", 0), "a_b_c");
    assert_eq!(
        clean_string("a|b?c\\d/e\"f*g'h<i=j>k:l,m", 0),
        "abcd-efghijklm"
    );
    assert_eq!(
        mod_icon_filename("Grain Farm"),
        "data/modgraphics/icons/icon_grain_farm.png"
    );
    assert_eq!(
        parse_list_ids("1010569 [Potato].xml\n5000000 [Old World].xml\n"),
        vec!["1010569", "5000000"]
    );
    assert_eq!(parse_list_ids("header\n\n"), Vec::<String>::new());
    assert_eq!(participant_num_for_name("Africa_Resident_tier02"), Some(10));
    assert_eq!(participant_num_for_name("Resident_tier01"), Some(0));
    assert_eq!(participant_num_for_name("nope"), None);
    assert_eq!(
        modtool_features::editors::participant_archetype(5),
        Some("SA_Resident_tier01_atWork")
    );
    assert_eq!(modtool_features::editors::participant_archetype(12), None);
    assert_eq!(farm_field_clone_folder("My Field"), "field_my_field");
    assert_eq!(
        farm_field_clone_folder("Ärger / Test"),
        "field_aerger___test"
    );

    // Farm field list (CLONEFARMFIELD dialog rows).
    let entries = farm_field_list_entries(
        "1010273 [Kartoffelfeld].xml\n1010270 [Getreidefeld].xml\n",
        &names_from(&[("1010273", "Potato Field")]),
    );
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].id, "1010273");
    assert_eq!(entries[0].name, "Potato Field");
    assert_eq!(entries[0].list_view_text, "Potato Field|1010273");
    assert_eq!(entries[1].list_view_text, "1010270|1010270");
}

#[test]
fn clean_string_keeps_xml_suffix_and_mode_edges() {
    // CLEANSTRING maps '.' -> '_' at 44146 before the dead ".xml" removal at
    // 44150/44170: the source order is kept, so ".xml" survives as "_xml" in
    // every mode (parity with translation::clean_string).
    assert_eq!(clean_string("My Fancy Icon.xml", 1), "my_fancy_icon_xml");
    assert_eq!(clean_string("My Fancy Icon.xml", 2), "My Fancy Icon_xml");
    assert_eq!(clean_string("My Fancy Icon.xml", 0), "My Fancy Icon_xml");
    assert_eq!(clean_string("A.B.xml", 1), "a_b_xml");
    assert_eq!(clean_string("A.B.xml", 2), "A_B_xml");
    assert_eq!(clean_string("x.XML", 1), "x_xml");
    assert_eq!(clean_string("x.XML", 2), "x_XML");
    assert_eq!(clean_string("x.xml", 2), "x_xml");
    assert_eq!(clean_string("x.xml", 3), "x_xml");

    // LOW=1: punctuation table, spaces, umlaut/é transliteration, lower-case,
    // then every character outside [0-9a-z_] becomes '_'.
    assert_eq!(clean_string("Ärger/Über?*", 1), "aerger_ueber");
    assert_eq!(clean_string("ÄPFEL 2.XML", 1), "aepfel_2_xml");
    assert_eq!(clean_string("ÄÖÜäöüßé", 1), "aeoeueaeoeuesse");
    assert_eq!(clean_string("Name ", 1), "name_");
    assert_eq!(clean_string("  Name  ", 1), "__name__");
    assert_eq!(clean_string("a/b", 1), "a_b");
    assert_eq!(clean_string("É", 1), "_");
    assert_eq!(clean_string("中文", 1), "__");

    // LOW=2: punctuation table + umlaut/é transliteration only; keeps case,
    // spaces, trailing spaces and other characters without sanitisation.
    assert_eq!(clean_string("Ärger Über.xml", 2), "Aerger Ueber_xml");
    assert_eq!(clean_string("ÄÖÜäöüßé", 2), "AeOeUeaeoeuesse");
    assert_eq!(clean_string("Farm.Icon.XML", 2), "Farm_Icon_XML");
    assert_eq!(clean_string("Name ", 2), "Name ");
    assert_eq!(clean_string("  Name  ", 2), "  Name  ");
    assert_eq!(clean_string("a/b", 2), "a-b");
    assert_eq!(clean_string("É", 2), "É");
    assert_eq!(clean_string("中文", 2), "中文");

    // LOW=0 (and any value outside 1/2): generic punctuation table only.
    assert_eq!(clean_string("Ärger Über.xml", 0), "Ärger Über_xml");
    assert_eq!(clean_string("a/b*c?.xml", 0), "a-bc_xml");
    assert_eq!(clean_string("A B", 0), "A B");
    assert_eq!(clean_string("Name ", 0), "Name ");
    assert_eq!(clean_string("ÄÖÜ", 0), "ÄÖÜ");
    assert_eq!(clean_string("x.xml", 3), "x_xml");
    assert_eq!(clean_string("Farm.Icon.XML", 3), "Farm_Icon_XML");

    // Empty strings stay empty in every mode.
    assert_eq!(clean_string("", 0), "");
    assert_eq!(clean_string("", 1), "");
    assert_eq!(clean_string("", 2), "");
    assert_eq!(clean_string("", 3), "");
}

// ---------------------------------------------------------------------------
// Factory index / GETOUTPUT / tiers
// ---------------------------------------------------------------------------

fn chain_selection(
    moderate: bool,
    colony: bool,
    arctic: bool,
    participants: usize,
) -> ChainSelection {
    ChainSelection {
        regions: RegionSet {
            moderate,
            colony01: colony,
            arctic,
            ..RegionSet::new()
        },
        participants,
    }
}

#[test]
fn factory_index_from_cache_and_assets() {
    let index = FactoryIndex::from_cache_text(
        "100->1;2\n200->3\nbad-line\n",
        "1->10;20\n2->30\n10->40;40\n",
        "10->Moderate\n",
    );
    assert_eq!(
        index.inputs.get("100"),
        Some(&vec!["1".to_owned(), "2".to_owned()])
    );
    assert_eq!(index.inputs.get("200"), Some(&vec!["3".to_owned()]));
    assert_eq!(
        index.outputs.get("1"),
        Some(&vec!["10".to_owned(), "20".to_owned()])
    );
    assert_eq!(index.outputs.get("2"), Some(&vec!["30".to_owned()]));
    // Duplicate factories in one output list are de-duplicated like DOREFRESH.
    assert_eq!(index.outputs.get("10"), Some(&vec!["40".to_owned()]));

    let xml = format!("<AssetList>{}{}</AssetList>", SYNTH_FACTORY, SYNTH_SLOT);
    let doc = parse(&xml);
    let from_assets = FactoryIndex::from_document(&doc);
    assert_eq!(
        from_assets.outputs.get("120032"),
        Some(&vec!["1400000200".to_owned()])
    );
    assert_eq!(
        from_assets.outputs.get("1010226"),
        Some(&vec!["1400000300".to_owned()])
    );
    assert_eq!(
        from_assets.inputs.get("1400000200"),
        Some(&vec!["1010236".to_owned(), "1591".to_owned()])
    );
    assert_eq!(
        from_assets.inputs.get("1400000300"),
        Some(&vec!["1591".to_owned()])
    );
    assert_eq!(
        from_assets.regions.get("1400000200").map(String::as_str),
        Some("Moderate")
    );
}

#[test]
fn get_output_region_participant_and_special_cases() {
    let mut index = FactoryIndex::new();
    index.outputs.insert(
        "P1".to_owned(),
        vec!["A1".to_owned(), "A2".to_owned(), "A3".to_owned()],
    );
    index.regions.insert("A1".to_owned(), "Moderate".to_owned());
    index.regions.insert("A2".to_owned(), "Arctic".to_owned());
    index
        .regions
        .insert("A3".to_owned(), "Moderate;Colony01".to_owned());
    index.outputs.insert(
        "P2".to_owned(),
        vec![
            "124737".to_owned(),
            "124738".to_owned(),
            "124739".to_owned(),
            "2000006000".to_owned(),
            "F1".to_owned(),
        ],
    );
    index.regions.insert("F1".to_owned(), "Arctic".to_owned());
    index
        .outputs
        .insert("P3".to_owned(), vec!["1010304".to_owned()]);
    index
        .regions
        .insert("1010304".to_owned(), "Moderate".to_owned());
    index
        .outputs
        .insert("P4".to_owned(), vec!["1010298".to_owned()]);
    index
        .regions
        .insert("1010298".to_owned(), "Moderate".to_owned());
    index.outputs.insert("EMPTY".to_owned(), Vec::new());

    assert_eq!(
        get_output(&index, "P1", &chain_selection(true, false, false, 0)).as_deref(),
        Some("A1")
    );
    assert_eq!(
        get_output(&index, "P1", &chain_selection(false, false, true, 0)).as_deref(),
        Some("A2")
    );
    assert_eq!(
        get_output(&index, "P1", &chain_selection(false, true, false, 0)).as_deref(),
        Some("A3")
    );
    // No region ticked: the first candidate is kept.
    assert_eq!(
        get_output(&index, "P1", &chain_selection(false, false, false, 0)).as_deref(),
        Some("A1")
    );
    // Special GUIDs are skipped when another candidate matches; without a
    // matching region the initial first candidate (124737) is returned.
    assert_eq!(
        get_output(&index, "P2", &chain_selection(false, false, true, 0)).as_deref(),
        Some("F1")
    );
    assert_eq!(
        get_output(&index, "P2", &chain_selection(false, false, false, 0)).as_deref(),
        Some("124737")
    );
    // Coal mine participant swap (48554-48558).
    assert_eq!(
        get_output(&index, "P3", &chain_selection(true, false, false, 0)).as_deref(),
        Some("1010298")
    );
    assert_eq!(
        get_output(&index, "P3", &chain_selection(true, false, false, 1)).as_deref(),
        Some("1010298")
    );
    assert_eq!(
        get_output(&index, "P3", &chain_selection(true, false, false, 2)).as_deref(),
        Some("1010304")
    );
    assert_eq!(
        get_output(&index, "P3", &chain_selection(true, false, false, 4)).as_deref(),
        Some("1010304")
    );
    assert_eq!(
        get_output(&index, "P3", &chain_selection(true, false, false, 5)).as_deref(),
        Some("1010304")
    );
    assert_eq!(
        get_output(&index, "P4", &chain_selection(true, false, false, 0)).as_deref(),
        Some("1010298")
    );
    assert_eq!(
        get_output(&index, "P4", &chain_selection(true, false, false, 2)).as_deref(),
        Some("1010304")
    );
    assert_eq!(
        get_output(&index, "P4", &chain_selection(true, false, false, 5)).as_deref(),
        Some("1010298")
    );
    assert_eq!(
        get_output(&index, "UNKNOWN", &chain_selection(true, false, false, 0)),
        None
    );
    assert_eq!(
        get_output(&index, "EMPTY", &chain_selection(true, false, false, 0)),
        None
    );
}

fn tier_index() -> FactoryIndex {
    let mut index = FactoryIndex::new();
    for (product, factory) in [
        ("1001", "2001"),
        ("1002", "2002"),
        ("1003", "2003"),
        ("1004", "2004"),
        ("1005", "2005"),
        ("1006", "2006"),
    ] {
        index
            .outputs
            .insert(product.to_owned(), vec![factory.to_owned()]);
        index
            .regions
            .insert(factory.to_owned(), "Moderate".to_owned());
    }
    index.inputs.insert(
        "2001".to_owned(),
        vec!["1002".to_owned(), "1004".to_owned()],
    );
    index
        .inputs
        .insert("2002".to_owned(), vec!["1003".to_owned()]);
    index
        .inputs
        .insert("2004".to_owned(), vec!["1005".to_owned()]);
    index
        .inputs
        .insert("2005".to_owned(), vec!["1006".to_owned()]);
    index
}

#[test]
fn recurse_tiers_builds_depth_limited_tree_and_marks_overflow() {
    let index = tier_index();
    let names = names_from(&[
        ("2002", "Factory Two"),
        ("2003", "Factory Three"),
        ("2004", "Factory Four"),
        ("2005", "Factory Five"),
    ]);
    let selection = chain_selection(true, false, false, 0);
    // Depth 2 over 2001's inputs 1002;1004:
    //   1002 -> 2002 -> inputs 1003 -> 2003 (no further inputs)
    //   1004 -> 2004 -> inputs 1005 -> 2005 -> inputs 1006 -> 2006 would be
    //   depth 4: overflow.
    let outcome = recurse_tiers(&index, "1002;1004", 2, &selection);
    assert!(outcome.overflow, "depth 4 must set $FLCHAINOVERFLOW");
    let level = outcome.level.expect("depth 2 level");
    assert_eq!(level.depth, 2);
    assert_eq!(level.items.len(), 2);
    assert_eq!(level.items[0].building, "2002");
    let child = level.items[0].children.as_ref().expect("2002 child level");
    assert_eq!(child.depth, 3);
    assert_eq!(child.items.len(), 1);
    assert_eq!(child.items[0].building, "2003");
    // 2003 has no ODICTINPUTS entry: no Tier4 is attempted.
    assert!(child.items[0].children.is_none());
    assert_eq!(level.items[1].building, "2004");
    let child = level.items[1].children.as_ref().expect("2004 child level");
    assert_eq!(child.items.len(), 1);
    assert_eq!(child.items[0].building, "2005");
    assert!(child.items[0].children.is_none());
    assert_eq!(
        render_tier_level(&level, &names),
        "<Tier2>\n<Item>\n<Building>2002</Building>\n<!-- Factory Two -->\n<Tier3>\n<Item>\n<Building>2003</Building>\n<!-- Factory Three -->\n</Item>\n</Tier3>\n</Item>\n<Item>\n<Building>2004</Building>\n<!-- Factory Four -->\n<Tier3>\n<Item>\n<Building>2005</Building>\n<!-- Factory Five -->\n</Item>\n</Tier3>\n</Item>\n</Tier2>\n"
    );
    // Depth > 3 emits nothing and flags overflow.
    let overflow = recurse_tiers(&index, "1005", 4, &selection);
    assert!(overflow.level.is_none());
    assert!(overflow.overflow);
    // Non-positive/non-numeric producers are skipped (Int($DICTOUT) > 0).
    let mut weird = FactoryIndex::new();
    weird.outputs.insert(
        "p".to_owned(),
        vec!["abc".to_owned(), "0".to_owned(), "55".to_owned()],
    );
    weird.regions.insert("55".to_owned(), "Moderate".to_owned());
    let level = recurse_tiers(&weird, "p", 2, &selection);
    assert!(!level.overflow);
    let items = level.level.unwrap().items;
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].building, "55");
}

#[test]
fn create_tiers_and_create_tier_data_render_expected_xml() {
    let index = tier_index();
    let names = names_from(&[
        ("2002", "Factory Two"),
        ("2003", "Factory Three"),
        ("p", "Product P"),
    ]);
    let selection = chain_selection(true, false, false, 0);
    // Input 1002 -> producer 2002 -> inputs 1003 -> 2003 (no further inputs).
    let outcome = create_tiers(&index, "1002", "", &selection);
    assert!(!outcome.overflow);
    assert_eq!(outcome.recipe.branches.len(), 1);
    let branch = &outcome.recipe.branches[0];
    assert_eq!(branch.building, "2002");
    assert!(branch.tier2_emitted);
    assert_eq!(
        branch.tier2,
        vec![Tier2Branch {
            building: "2003".to_owned(),
            tier3: Vec::new(),
            tier3_emitted: false,
        }]
    );
    let rendered = create_tier_data(&outcome.recipe, &names);
    assert_eq!(
        rendered,
        "<Tier1>\n<Item>\n<!-- Factory Two -->\n<Building>2002</Building>\n<Tier2>\n<Item>\n<!-- Factory Three -->\n<Building>2003</Building>\n</Item>\n</Tier2>\n</Item>\n</Tier1>\n"
    );
    let doc = parse(&rendered);
    assert!(doc.is_well_formed());
    let root = doc.root_element().unwrap();
    assert_eq!(doc.name(root), Some("Tier1"));
    let item = doc.child(root, "Item").unwrap();
    assert_eq!(
        path_text(&doc, item, &["Building"]).as_deref(),
        Some("2002")
    );
    // Comments: before Building for tiers 1/2.
    let comments: Vec<String> = doc
        .children(item)
        .filter_map(|child| doc.comment(child).map(|text| text.trim().to_owned()))
        .collect();
    assert_eq!(comments, vec!["Factory Two"]);
    assert_eq!(
        path_text(&doc, item, &["Tier2", "Item", "Building"]).as_deref(),
        Some("2003")
    );

    // Empty inputs / unknown inputs yield an empty recipe and empty string.
    let empty = create_tiers(&index, "", "", &selection);
    assert!(empty.recipe.branches.is_empty());
    assert_eq!(create_tier_data(&empty.recipe, &names), "");

    // Manual tier recipe with tier 3 and comment sanitisation.
    let names = names_from(&[("10", "A--B-"), ("20", "T2"), ("30", "T3"), ("31", "T31")]);
    let recipe = TierRecipe {
        branches: vec![Tier1Branch {
            building: "10".to_owned(),
            tier2: vec![Tier2Branch {
                building: "20".to_owned(),
                tier3: vec!["30".to_owned(), "31".to_owned()],
                tier3_emitted: true,
            }],
            tier2_emitted: true,
        }],
    };
    let xml = create_tier_data(&recipe, &names);
    let doc = parse(&xml);
    assert!(doc.is_well_formed());
    let root = doc.root_element().unwrap();
    let item = doc.child(root, "Item").unwrap();
    let comments: Vec<String> = doc
        .children(item)
        .filter_map(|child| doc.comment(child).map(|text| text.trim().to_owned()))
        .collect();
    assert_eq!(
        comments,
        vec!["A- -B-"],
        "comment sanitised: no '--', trailing '-' spaced"
    );
    let tier3_items: Vec<NodeId> = doc
        .find_path(item, &["Tier2", "Item", "Tier3"])
        .map(|tier3| item_children(&doc, tier3, "Item"))
        .unwrap_or_default();
    assert_eq!(tier3_items.len(), 2);
    assert_eq!(
        path_text(&doc, tier3_items[0], &["Building"]).as_deref(),
        Some("30")
    );
    // Tier-3 comment is emitted after Building.
    let children: Vec<String> = doc
        .children(tier3_items[0])
        .map(|child| match doc.node_kind(child) {
            Some(NodeKind::Element) => format!("el:{}", doc.name(child).unwrap_or("")),
            Some(NodeKind::Comment) => {
                format!("comment:{}", doc.comment(child).unwrap_or("").trim())
            }
            Some(NodeKind::Text) => String::new(),
            _ => String::new(),
        })
        .filter(|entry| !entry.is_empty())
        .collect();
    assert_eq!(children, vec!["el:Building", "comment:T3"]);
    // buildmenu conversion picks the same branches for OUTPUTPRODUCTIONCHAIN.
    let converted = recipe.to_build_menu_tiers();
    assert_eq!(converted.branches.len(), 1);
    assert_eq!(converted.branches[0].building, "10");
    assert_eq!(converted.branches[0].tier2[0].tier3, vec!["30", "31"]);
    let buildmenu_xml = modtool_features::buildmenu::render_tier_data(
        &converted,
        &modtool_features::buildmenu::NameTable::from_pairs(names.clone()),
    )
    .expect("buildmenu render");
    let buildmenu_doc = parse(&buildmenu_xml);
    assert!(buildmenu_doc.is_well_formed());
}

#[test]
fn fix_main_factory_and_pc_choose_double_use_exact_guids() {
    let mut index = FactoryIndex::new();
    index
        .outputs
        .insert("P".to_owned(), vec!["F1".to_owned(), "F2".to_owned()]);
    index.outputs.insert(
        "LONG".to_owned(),
        vec!["1400000001".to_owned(), "1400000002".to_owned()],
    );
    assert_eq!(fix_main_factory("P", "F1", &index, true), Some(true));
    assert_eq!(fix_main_factory("P", "F2", &index, true), Some(true));
    assert_eq!(fix_main_factory("P", "F3", &index, true), Some(false));
    assert_eq!(fix_main_factory("NEW", "F1", &index, true), Some(true));
    assert_eq!(fix_main_factory("P", "F1", &index, false), None);
    // Exact token membership, not StringInStr substring.
    assert_eq!(
        fix_main_factory("LONG", "140000000", &index, true),
        Some(false)
    );
    // Model convenience wrappers read FactoryOutputs / outputs first item.
    let mut farm = FarmModel::zero();
    farm.guid = "F1".to_owned();
    farm.factory_outputs = vec![FactoryItem::new("P", "1", "1")];
    assert_eq!(farm.suggested_main_factory(&index, true), Some(true));
    let mut factory = FactoryModel::zero();
    factory.guid = "F3".to_owned();
    factory.outputs = vec![FactoryItem::new("P", "1", "1")];
    assert_eq!(factory.suggested_main_factory(&index, true), Some(false));
    assert_eq!(factory.suggested_main_factory(&index, false), None);

    let names = names_from(&[
        ("B1", "One"),
        ("B2", "Two"),
        ("B3", "Three"),
        ("B4", "Four"),
    ]);
    let mut index = FactoryIndex::new();
    index.outputs.insert(
        "P1".to_owned(),
        vec!["B1".to_owned(), "B2".to_owned(), "B3".to_owned()],
    );
    index.outputs.insert("P2".to_owned(), vec!["B4".to_owned()]);
    let choose = pc_choose_double(&index, "B2", |guid| guid != "B3", &names);
    assert_eq!(choose.candidates, vec!["B1", "B2"]);
    assert_eq!(choose.list_entries, vec!["B1 [One].xml", "B2 [Two].xml"]);
    assert!(choose.needs_choice);
    // Single compatible candidate: no dialog needed.
    let single = pc_choose_double(&index, "B4", |_| true, &names);
    assert_eq!(single.candidates, vec!["B4"]);
    assert!(!single.needs_choice);
    // Substring must not match.
    assert!(
        pc_choose_double(&index, "B", |_| true, &names)
            .candidates
            .is_empty()
    );
    // Per-candidate compatibility filtering: an incompatible clicked GUID is
    // dropped while compatible siblings of its producer list remain.
    let partial = pc_choose_double(&index, "B3", |guid| guid != "B3", &names);
    assert_eq!(partial.candidates, vec!["B1", "B2"]);
    // If no candidate in the matching list is compatible, skip that list;
    // no other list contains B2 -> empty.
    assert!(
        pc_choose_double(&index, "B2", |guid| guid.starts_with("B4"), &names)
            .candidates
            .is_empty()
    );
    assert!(
        pc_choose_double(&index, "", |_| true, &names)
            .candidates
            .is_empty()
    );
}

#[test]
fn refresh_tab_residents_guards_division_and_rounds() {
    assert_eq!(refresh_tab_residents(5, "2", "10"), Some(100));
    assert_eq!(refresh_tab_residents(1, "1", "3"), Some(33));
    assert_eq!(refresh_tab_residents(1, "1", "8"), Some(13)); // 12.5 -> 13
    assert_eq!(refresh_tab_residents(0, "1", "10"), Some(0));
    assert_eq!(refresh_tab_residents(5, "0", "10"), None);
    assert_eq!(refresh_tab_residents(5, "-2", "10"), None);
    assert_eq!(refresh_tab_residents(5, "2", "0"), None);
    assert_eq!(refresh_tab_residents(5, "", ""), None);
    // Int() semantics on text controls.
    assert_eq!(refresh_tab_residents(5, "2.9", "10"), Some(100));
}

#[test]
fn build_menu_rows_for_farm_and_factory() {
    let names = names_from(&[
        ("900", "Menu A"),
        ("901", "Menu B"),
        ("F", "Building F"),
        ("CH", "Production Chain"),
    ]);
    let farm_rows = farm_build_menu_rows("F", &["900".to_owned(), "901".to_owned()], &names);
    assert_eq!(farm_rows.len(), 2);
    assert_eq!(farm_rows[0].menu_name, "Menu A");
    assert_eq!(farm_rows[0].object_name, "Building F");
    assert_eq!(farm_rows[0].menu_guid, "900");
    assert_eq!(farm_rows[0].chain_guid, "F");
    assert_eq!(farm_rows[0].position_flag, 2);
    assert_eq!(farm_rows[0].default_position, 1);
    assert_eq!(
        farm_rows[1].list_view_text(),
        "Menu B|replace|Building F|901|F|2|1"
    );

    let resolve = |menu: &str| -> Option<String> { (menu == "900").then(|| "CH".to_owned()) };
    let (rows, chain) = factory_build_menu_rows(
        "F",
        &["900".to_owned(), "901".to_owned()],
        &names,
        Some(&resolve),
    );
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].chain_guid, "CH");
    assert_eq!(rows[0].object_name, "Production Chain");
    assert_eq!(
        rows[1].chain_guid, "F",
        "no production chain -> building GUID"
    );
    // The loop re-assigns $CGUID = $CHAIN per row; the last row wins.
    assert_eq!(chain.as_deref(), Some("F"));
}

#[test]
fn production_boost_file_and_modop() {
    let xml = "<ModOps><ModOp><Asset><Values><WorkforceMenu><BoostableFactories>\
               <Item><Factory>100451</Factory></Item>\
               <Item><Factory>1010278</Factory></Item>\
               </BoostableFactories></WorkforceMenu></Values></Asset></ModOp></ModOps>";
    assert!(is_prod_boost_enabled(xml, "1010278").unwrap());
    assert!(!is_prod_boost_enabled(xml, "1010279").unwrap());
    let boost = prod_boost_modop("1400000001").unwrap();
    assert!(boost.is_well_formed());
    let modop = boost
        .descendants_named(boost.root(), "ModOp")
        .next()
        .unwrap();
    let factory = boost.descendants_named(modop, "Factory").next().unwrap();
    assert_eq!(boost.text_content(factory).as_deref(), Some("1400000001"));
    // Original file in the supplied distribution, when present.
    if let Some(app) = real_app_dir() {
        let path = app
            .join("EditorFiles")
            .join("WorkforceMenu")
            .join("25000087 [WorkforceMenu].xml");
        if path.is_file() {
            assert!(
                modtool_features::editors::is_prod_boost_enabled_file(&path, "1010278").unwrap()
            );
            assert!(
                !modtool_features::editors::is_prod_boost_enabled_file(&path, "1400000001")
                    .unwrap()
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Sound emitter copy (COPYSECTIONXML)
// ---------------------------------------------------------------------------

#[test]
fn sound_emitter_is_copied_before_maintenance_and_removed_when_absent() {
    let mut target = parse(SYNTH_FARM);
    let asset = asset_node(&target);
    let source = parse(
        "<ModOps><ModOp><Asset><Template>Other</Template><Values>\
         <Standard><GUID>555</GUID></Standard>\
         <SoundEmitter><ActiveSounds><Item><Sound>999</Sound></Item></ActiveSounds><Note>src</Note></SoundEmitter>\
         <Maintenance><Maintenances/></Maintenance>\
         </Values></Asset></ModOp></ModOps>",
    );
    assert_eq!(copy_sound_emitter(&mut target, asset, &source).unwrap(), 1);
    assert_eq!(
        path_text(&target, asset, &["Values", "SoundEmitter", "Note"]).as_deref(),
        Some("src")
    );
    assert_eq!(
        path_text(
            &target,
            asset,
            &["Values", "SoundEmitter", "ActiveSounds", "Item", "Sound"]
        )
        .as_deref(),
        Some("999")
    );
    // Inserted before <Maintenance>, like COPYSECTIONXML(..., "<Maintenance>").
    let values = target.find_path(asset, &["Values"]).unwrap();
    let names: Vec<String> = target
        .child_elements(values)
        .filter_map(|child| target.name(child).map(str::to_owned))
        .collect();
    let sound_pos = names.iter().position(|n| n == "SoundEmitter").unwrap();
    let maint_pos = names.iter().position(|n| n == "Maintenance").unwrap();
    assert!(
        sound_pos < maint_pos,
        "SoundEmitter before Maintenance: {names:?}"
    );
    // Unknown siblings untouched.
    assert_eq!(
        path_text(&target, asset, &["Values", "CustomThing"]).as_deref(),
        Some("keep me")
    );

    // Source without SoundEmitter removes the target section (original
    // deletes it before copying nothing).
    let empty_source = parse(
        "<ModOps><ModOp><Asset><Template>Other</Template><Values>\
         <Standard><GUID>556</GUID></Standard></Values></Asset></ModOp></ModOps>",
    );
    assert_eq!(
        copy_sound_emitter(&mut target, asset, &empty_source).unwrap(),
        1
    );
    assert!(
        target
            .find_path(asset, &["Values", "SoundEmitter"])
            .is_none()
    );
    assert_eq!(
        copy_sound_emitter(&mut target, asset, &empty_source).unwrap(),
        0
    );
    assert_eq!(
        path_text(&target, asset, &["Values", "CustomThing"]).as_deref(),
        Some("keep me")
    );
}

// ---------------------------------------------------------------------------
// Farm field clone / module ModOps
// ---------------------------------------------------------------------------

fn synthetic_field_wrapper() -> String {
    "<ModOps><ModOp GUID=\"1010273\" Type=\"replace\" Path=\"/\"><Asset>\
     <Template>Farmfield</Template><Values>\
     <Standard><GUID>1010273</GUID><Name>agriculture_04_field (Potato Field)</Name><ID>PotatoField</ID></Standard>\
     <Building><AssociatedRegions>Moderate;Colony01</AssociatedRegions></Building>\
     <Cost><Costs><Item><Ingredient>1010017</Ingredient><Amount>1</Amount></Item></Costs></Cost>\
     <ModuleIrrigation></ModuleIrrigation>\
     <Locked><DefaultLockedState>1</DefaultLockedState></Locked>\
     <Custom>keep-clone</Custom>\
     </Values></Asset></ModOp></ModOps>"
        .to_owned()
}

#[test]
fn clone_farm_field_applies_modclone_and_field_patches() {
    let wrapper = synthetic_field_wrapper();
    let result = clone_farm_field_wrapper(
        wrapper.as_bytes(),
        "1400000500",
        "My Field (ä!)",
        RegionSet {
            moderate: true,
            ..RegionSet::new()
        },
    )
    .expect("clone");
    assert_eq!(result.old_guid, "1010273");
    assert_eq!(result.new_guid, "1400000500");
    assert_eq!(result.mod_folder, "field_my_field__ae__");
    assert_eq!(result.display_name, "My Field (ä!)");
    let doc = Document::parse_bytes(&result.xml).expect("parse clone");
    let root = doc.root_element().unwrap();
    assert_eq!(doc.name(root), Some("ModOps"));
    let modop = doc.child(root, "ModOp").unwrap();
    assert_eq!(attr(&doc, modop, "Type").as_deref(), Some("addnextsibling"));
    assert_eq!(attr(&doc, modop, "GUID").as_deref(), Some("130248"));
    assert_eq!(attr(&doc, modop, "Path"), None);
    let asset = first_asset(&doc).unwrap();
    assert_eq!(
        path_text(&doc, asset, &["Values", "Standard", "GUID"]).as_deref(),
        Some("1400000500")
    );
    // MODCLONE: Standard/ID removed, Locked rebuilt with DefaultLockedState=0.
    assert!(
        doc.find_path(asset, &["Values", "Standard", "ID"])
            .is_none()
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Locked", "DefaultLockedState"]).as_deref(),
        Some("0")
    );
    // CLONEFARMFIELD patches.
    assert_eq!(
        path_text(&doc, asset, &["Values", "Building", "AssociatedRegions"]).as_deref(),
        Some("Moderate;Colony01;Africa;Arctic")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &["Values", "ModuleIrrigation", "RequiresIrrigation"]
        )
        .as_deref(),
        Some("0")
    );
    // Everything else preserved.
    assert_eq!(
        path_text(&doc, asset, &["Values", "Custom"]).as_deref(),
        Some("keep-clone")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &["Values", "Cost", "Costs", "Item", "Ingredient"]
        )
        .as_deref(),
        Some("1010017")
    );

    // Current region Africa: the original skips the RequiresIrrigation patch.
    let africa = clone_farm_field_wrapper(
        wrapper.as_bytes(),
        "1400000501",
        "Field Africa",
        RegionSet {
            africa: true,
            ..RegionSet::new()
        },
    )
    .expect("clone africa");
    let doc = Document::parse_bytes(&africa.xml).expect("parse clone");
    let asset = first_asset(&doc).unwrap();
    assert!(
        doc.find_path(asset, &["Values", "ModuleIrrigation", "RequiresIrrigation"])
            .is_none()
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Building", "AssociatedRegions"]).as_deref(),
        Some("Moderate;Colony01;Africa;Arctic")
    );

    // Errors: empty name, invalid GUID, same GUID, non-wrapper source.
    let empty_name =
        clone_farm_field_wrapper(wrapper.as_bytes(), "1400000502", "  ", RegionSet::new());
    assert!(matches!(empty_name, Err(EditorError::Invalid(_))));
    let bad_guid =
        clone_farm_field_wrapper(wrapper.as_bytes(), "not-a-guid", "Name", RegionSet::new());
    assert!(matches!(bad_guid, Err(EditorError::InvalidGuid(_))));
    let same = clone_farm_field_wrapper(wrapper.as_bytes(), "1010273", "Name", RegionSet::new());
    assert!(matches!(same, Err(EditorError::Clone(_))));
    let bad_source =
        clone_farm_field_wrapper(b"<NotModOps/>", "1400000503", "Name", RegionSet::new());
    assert!(matches!(bad_source, Err(EditorError::Clone(_))));
}

#[test]
fn farm_field_module_modops_match_safefarm_lines() {
    let regions = RegionSet {
        moderate: true,
        ..RegionSet::new()
    };
    let doc = farm_field_module_modops("1010270", regions, true)
        .expect("modops")
        .expect("base field returns modops");
    let root = doc.root_element().unwrap();
    let modops: Vec<NodeId> = doc.children_named(root, "ModOp").collect();
    assert_eq!(modops.len(), 3);
    assert_eq!(attr(&doc, modops[0], "Type").as_deref(), Some("replace"));
    assert_eq!(attr(&doc, modops[0], "GUID").as_deref(), Some("1010270"));
    assert_eq!(
        attr(&doc, modops[0], "Path").as_deref(),
        Some("/Values/Building/AssociatedRegions")
    );
    assert_eq!(
        path_text(&doc, modops[0], &["AssociatedRegions"]).as_deref(),
        Some("Moderate;Colony01;Africa;Arctic")
    );
    assert_eq!(attr(&doc, modops[1], "Type").as_deref(), Some("add"));
    assert_eq!(attr(&doc, modops[1], "Path").as_deref(), Some("/Values"));
    assert!(doc.child(modops[1], "ModuleIrrigation").is_some());
    assert_eq!(attr(&doc, modops[2], "Type").as_deref(), Some("remove"));
    assert_eq!(
        attr(&doc, modops[2], "Path").as_deref(),
        Some("/Values/ModuleIrrigation")
    );

    // Exactly "Africa" (the original GETREGIONSTRING comparison): only the
    // AssociatedRegions replace; "Moderate;Africa" is not "Africa".
    let africa = farm_field_module_modops(
        "1010270",
        RegionSet {
            africa: true,
            ..RegionSet::new()
        },
        true,
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        africa
            .children_named(africa.root_element().unwrap(), "ModOp")
            .count(),
        1
    );
    let mixed = farm_field_module_modops(
        "1010270",
        RegionSet {
            moderate: true,
            africa: true,
            ..RegionSet::new()
        },
        true,
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        mixed
            .children_named(mixed.root_element().unwrap(), "ModOp")
            .count(),
        3
    );

    assert!(
        farm_field_module_modops("1010270", regions, false)
            .unwrap()
            .is_none()
    );
    assert!(
        farm_field_module_modops("", regions, true)
            .unwrap()
            .is_none()
    );
    assert!(
        farm_field_module_modops("1400000500", regions, true)
            .unwrap()
            .is_none(),
        "custom field GUIDs take the COPYSECTIONXML branch"
    );
}

#[test]
fn farm_field_asset_insert_modop_wraps_the_cached_asset() {
    let wrapper = parse(&synthetic_field_wrapper());
    let out = farm_field_asset_insert_modop(&wrapper).expect("insert modop");
    let root = out.root_element().unwrap();
    assert_eq!(out.name(root), Some("ModOps"));
    let modop = out.child(root, "ModOp").unwrap();
    assert_eq!(attr(&out, modop, "Type").as_deref(), Some("addNextSibling"));
    assert_eq!(attr(&out, modop, "GUID").as_deref(), Some("502338"));
    assert_eq!(attr(&out, modop, "Path"), None);
    // The cached <Asset> is copied intact with its original GUID.
    let asset = out.child(modop, "Asset").expect("copied Asset");
    assert_eq!(
        path_text(&out, asset, &["Template"]).as_deref(),
        Some("Farmfield")
    );
    assert_eq!(
        path_text(&out, asset, &["Values", "Standard", "GUID"]).as_deref(),
        Some("1010273")
    );
    assert_eq!(
        path_text(&out, asset, &["Values", "Standard", "ID"]).as_deref(),
        Some("PotatoField")
    );
    assert_eq!(
        path_text(&out, asset, &["Values", "Custom"]).as_deref(),
        Some("keep-clone")
    );
    assert_eq!(
        path_text(&out, asset, &["Values", "Building", "AssociatedRegions"]).as_deref(),
        Some("Moderate;Colony01")
    );
    assert!(
        out.find_path(asset, &["Values", "Locked", "DefaultLockedState"])
            .is_some()
    );
}

// ---------------------------------------------------------------------------
// Fertility editor — synthetic
// ---------------------------------------------------------------------------

fn region_modops(region_id: &str, fertilities: &[&str]) -> String {
    let mut xml = format!(
        "<ModOps><ModOp GUID=\"{region_id}\" Type=\"replace\" Path=\"//AllowedFertilities\"><AllowedFertilities>\n"
    );
    for fertility in fertilities {
        if *fertility == "1010569" {
            xml.push_str(&format!(
                "  <Item><Fertility>{fertility}</Fertility><!-- Potato --></Item>\n"
            ));
        } else {
            xml.push_str(&format!(
                "  <Item><Fertility>{fertility}</Fertility></Item>\n"
            ));
        }
    }
    xml.push_str("</AllowedFertilities></ModOp></ModOps>");
    xml
}

fn synthetic_fertility_docs() -> Vec<Document> {
    vec![
        parse(&region_modops("5000000", &["1010569", "1010571", "6250"])),
        parse(&region_modops("5000001", &["120040", "6250"])),
        parse(&region_modops("160001", &["114236", "115264"])),
        parse(&region_modops(
            "114327",
            &["114343", "114352", "114345", "118727"],
        )),
    ]
}

fn synthetic_farm_fix() -> Document {
    // 114490 (row 14 / flax) and 114488 (row 19 / hibiscus) require
    // irrigation; 1010273 (row 0) does not. A bogus GUID "28" mirrors the
    // original FERTFIELDS[0] probe for unknown fertilities.
    parse(
        "<ModOps>\
         <ModOp GUID=\"114490\" Type=\"add\" Path=\"/Values\"><ModuleIrrigation><RequiresIrrigation>1</RequiresIrrigation></ModuleIrrigation></ModOp>\
         <ModOp GUID=\"114488\" Type=\"add\" Path=\"/Values\"><ModuleIrrigation><RequiresIrrigation>1</RequiresIrrigation></ModuleIrrigation></ModOp>\
         <ModOp GUID=\"1010273\" Type=\"add\" Path=\"/Values\"><ModuleIrrigation><RequiresIrrigation>0</RequiresIrrigation></ModuleIrrigation></ModOp>\
         <ModOp GUID=\"28\" Type=\"add\" Path=\"/Values\"><ModuleIrrigation><RequiresIrrigation>1</RequiresIrrigation></ModuleIrrigation></ModOp>\
         </ModOps>",
    )
}

fn allowed_list(doc: &Document) -> Vec<String> {
    let mut values = Vec::new();
    for container in doc.descendants_named(doc.root(), "AllowedFertilities") {
        for item in doc.children_named(container, "Item") {
            if let Some(value) = doc.child_text(item, "Fertility") {
                values.push(value.trim().to_owned());
            }
        }
    }
    values
}

type FarmFixSignature = Vec<(String, String, String, Vec<(String, String)>)>;

fn farm_fix_signature(doc: &Document) -> FarmFixSignature {
    let root = doc.root_element().unwrap();
    doc.children_named(root, "ModOp")
        .map(|modop| {
            let guid = attr(doc, modop, "GUID").unwrap_or_default();
            let kind = attr(doc, modop, "Type").unwrap_or_default();
            let path = attr(doc, modop, "Path").unwrap_or_default();
            let mut children = Vec::new();
            for child in doc.child_elements(modop) {
                let name = doc.name(child).unwrap_or("").to_owned();
                if name == "AssociatedRegions" {
                    children.push((
                        name,
                        doc.text_content(child)
                            .unwrap_or_default()
                            .trim()
                            .to_owned(),
                    ));
                } else if name == "ModuleIrrigation" {
                    for grandchild in doc.child_elements(child) {
                        children.push((
                            doc.name(grandchild).unwrap_or("").to_owned(),
                            doc.text_content(grandchild)
                                .unwrap_or_default()
                                .trim()
                                .to_owned(),
                        ));
                    }
                } else {
                    children.push((
                        name,
                        doc.text_content(child)
                            .unwrap_or_default()
                            .trim()
                            .to_owned(),
                    ));
                }
            }
            (guid, kind, path, children)
        })
        .collect()
}

/// The shipped `000000 [FarmFix].xml` predates the current FERTSAVE line
/// 58101, which always writes `Moderate;Colony01;Africa;Arctic` into the
/// `replace //AssociatedRegions` ModOps; the stale fixture carries the
/// per-field region string instead. Normalise only that value so the rest of
/// the structure (field order, ModOp types/paths, irrigation bits) can be
/// compared exactly.
fn normalize_farm_fix_regions(signature: FarmFixSignature) -> FarmFixSignature {
    signature
        .into_iter()
        .map(|(guid, kind, path, children)| {
            let children = if kind == "replace" {
                vec![(
                    "AssociatedRegions".to_owned(),
                    "Moderate;Colony01;Africa;Arctic".to_owned(),
                )]
            } else {
                children
            };
            (guid, kind, path, children)
        })
        .collect()
}

#[test]
fn fertility_helpers_tables_and_combo() {
    assert_eq!(fert_get_check_pos("1010569"), Some(0));
    assert_eq!(fert_get_check_pos("1010571"), Some(2));
    assert_eq!(fert_get_check_pos("120017"), Some(27));
    assert_eq!(fert_get_check_pos("6250"), None);
    assert_eq!(
        fert_get_check_pos(" 1010273 "),
        None,
        "GUIDs are not field GUIDs"
    );
    assert_eq!(modtool_features::editors::FERTILITY_FIELDS[0], "1010273");
    assert_eq!(modtool_features::editors::FERTILITY_FIELDS[14], "114490");
    assert_eq!(modtool_features::editors::FERTILITY_FIELDS[21], "");
    assert_eq!(modtool_features::editors::FERTILITY_GUIDS[27], "120017");
    assert_eq!(
        FertilityCheck::from_autoit_state(0),
        FertilityCheck::Unchecked
    );
    assert_eq!(
        FertilityCheck::from_autoit_state(1),
        FertilityCheck::Checked
    );
    assert_eq!(
        FertilityCheck::from_autoit_state(2),
        FertilityCheck::Irrigation
    );
    assert_eq!(FertilityCheck::Irrigation.autoit_state(), 2);

    let names = names_from(&[
        ("no_fertility", "No fertility"),
        ("1010569", "Potato Fertility"),
    ]);
    let list = "1010569 [Potato].xml\n1010571 [Grain].xml\n";
    let choices = ff_fill_fertility(list, &names);
    assert_eq!(choices.len(), 3);
    assert_eq!(choices[0].guid, None);
    assert_eq!(choices[0].label, "No fertility");
    assert_eq!(choices[1].guid.as_deref(), Some("1010569"));
    assert_eq!(choices[1].label, "Potato Fertility");
    assert_eq!(choices[2].guid.as_deref(), Some("1010571"));
    assert_eq!(
        choices[2].label, "1010571",
        "unknown text id falls back to GUID"
    );
    // Missing list -> only the no-fertility row; missing translation -> key.
    assert_eq!(ff_fill_fertility("", &NameMap::new()).len(), 1);
    assert_eq!(
        ff_fill_fertility("", &NameMap::new())[0].label,
        "no_fertility"
    );

    // UPDATEFERTILITY: index 0 is the no-fertility row and yields None (fix).
    assert_eq!(update_fertility(list, 0), None);
    assert_eq!(update_fertility(list, 1).as_deref(), Some("1010569"));
    assert_eq!(update_fertility(list, 2).as_deref(), Some("1010571"));
    assert_eq!(update_fertility(list, 3), None);
    assert_eq!(update_fertility("", 1), None);
}

#[test]
fn fertility_update_and_save_patch_regions_and_build_farm_fix() {
    let mut docs = synthetic_fertility_docs();
    let farm_fix = synthetic_farm_fix();
    let checks = fert_update(&docs, Some(&farm_fix)).expect("fert_update");
    assert_eq!(checks.get(0, 0), FertilityCheck::Checked);
    assert_eq!(checks.get(0, 2), FertilityCheck::Checked);
    assert_eq!(checks.get(0, 1), FertilityCheck::Unchecked);
    assert_eq!(checks.get(1, 26), FertilityCheck::Checked);
    assert_eq!(checks.get(2, 13), FertilityCheck::Checked);
    assert_eq!(checks.get(2, 20), FertilityCheck::Checked);
    assert_eq!(checks.get(3, 14), FertilityCheck::Irrigation);
    assert_eq!(checks.get(3, 19), FertilityCheck::Irrigation);
    assert_eq!(checks.get(3, 15), FertilityCheck::Checked);
    assert_eq!(checks.get(3, 21), FertilityCheck::Checked);
    // Unknown fertility 6250/6251 are ignored; missing docs are skipped.
    let partial = fert_update(&docs[..2], None).expect("partial update");
    assert_eq!(partial.get(2, 13), FertilityCheck::Unchecked);
    assert_eq!(partial.get(3, 14), FertilityCheck::Unchecked);
    assert_eq!(partial.get(0, 0), FertilityCheck::Checked);

    let names = real_names();
    let originals: Vec<String> = docs.iter().map(|doc| doc.to_string()).collect();
    let outcome = fert_save(&checks, &mut docs, &names).expect("fert_save");
    assert_eq!(outcome.patched_regions, 4);
    // Unchanged selection leaves region docs byte-identical (surgical,
    // order-preserving; original delete/re-append reordered them).
    for (index, doc) in docs.iter().enumerate() {
        assert_eq!(
            doc.to_string(),
            originals[index],
            "region {index} unchanged"
        );
    }
    assert!(docs[0].to_string().contains("<!-- Potato -->"));
    assert_eq!(outcome.region_strings[0], "Moderate");
    assert_eq!(outcome.region_strings[2], "Moderate");
    assert_eq!(outcome.region_strings[13], "Arctic");
    assert_eq!(outcome.region_strings[14], "Africa");
    assert_eq!(outcome.region_strings[15], "Africa");
    assert_eq!(outcome.region_strings[19], "Africa");
    assert_eq!(outcome.region_strings[20], "Arctic");
    assert_eq!(outcome.region_strings[21], "Africa");
    assert_eq!(outcome.region_strings[21], "Africa");
    assert_eq!(outcome.region_strings[26], "Colony01");
    assert!(outcome.irrigation[14] && outcome.irrigation[19]);
    assert!(!outcome.irrigation[15] && !outcome.irrigation[21]);
    let emitted: Vec<&str> = outcome
        .region_strings
        .iter()
        .enumerate()
        .filter(|(row, value)| {
            !value.is_empty() && !modtool_features::editors::FERTILITY_FIELDS[*row].is_empty()
        })
        .map(|(row, _)| modtool_features::editors::FERTILITY_FIELDS[row])
        .collect();
    assert_eq!(
        emitted,
        vec![
            "1010273", "1010270", "1010274", "114490", "114492", "114488", "101280"
        ]
    );
    let fix = &outcome.farm_fix;
    let root = fix.root_element().unwrap();
    assert_eq!(fix.name(root), Some("ModOps"));
    assert!(
        fix.xml_declaration().is_some(),
        "farm-fix keeps the XML declaration"
    );
    let modops: Vec<NodeId> = fix.children_named(root, "ModOp").collect();
    assert_eq!(modops.len(), 7 * 4);
    let signature = farm_fix_signature(fix);
    // First field: 1010273, no irrigation, FARM_FIELD_REGIONS constant.
    assert_eq!(signature[0].0, "1010273");
    assert_eq!(signature[0].1, "replace");
    assert_eq!(signature[0].2, "//AssociatedRegions");
    assert_eq!(
        signature[0].3,
        vec![(
            "AssociatedRegions".to_owned(),
            "Moderate;Colony01;Africa;Arctic".to_owned()
        )]
    );
    assert_eq!(signature[1].1, "add");
    assert!(signature[1].3.is_empty(), "empty ModuleIrrigation add");
    assert_eq!(signature[2].1, "remove");
    assert_eq!(signature[3].1, "add");
    assert_eq!(
        signature[3].3,
        vec![
            ("BoostedByIrrigation".to_owned(), "0".to_owned()),
            ("RequiresIrrigation".to_owned(), "0".to_owned()),
        ]
    );
    // 114490's full add has 1/1.
    let flax_index = signature
        .iter()
        .position(|entry| entry.0 == "114490")
        .unwrap();
    assert_eq!(
        signature[flax_index + 3].3,
        vec![
            ("BoostedByIrrigation".to_owned(), "1".to_owned()),
            ("RequiresIrrigation".to_owned(), "1".to_owned()),
        ]
    );
    // Comments carry the cleaned display names of the fields.
    let comment_texts: Vec<String> = fix
        .children(root)
        .filter_map(|child| fix.comment(child).map(|text| text.trim().to_owned()))
        .collect();
    assert!(
        comment_texts.iter().any(|text| text == "Linen Field"),
        "{comment_texts:?}"
    );
    assert!(comment_texts.iter().any(|text| text == "Potato Field"));
    assert_eq!(comment_texts.len(), 7);
    let closed = fert_close_farm_fix_mod(fix);
    assert!(closed.contains("<ModOps>") && closed.contains("</ModOps>"));
    let empty_fix = fert_create_farm_fix_mod().unwrap();
    assert_eq!(
        empty_fix.root_element().map(|r| empty_fix.name(r)),
        Some(Some("ModOps"))
    );
    assert_eq!(
        empty_fix
            .descendants_named(empty_fix.root(), "ModOp")
            .count(),
        0
    );

    // Now modify: uncheck potato in Moderate, add flax to Moderate, change
    // Africa flax from irrigation to plain, remove Africa seafood, add potato
    // to Colony01.
    let mut docs = synthetic_fertility_docs();
    let mut changed_checks = checks.clone();
    changed_checks.set(0, 0, FertilityCheck::Unchecked);
    changed_checks.set(0, 14, FertilityCheck::Checked);
    changed_checks.set(1, 0, FertilityCheck::Checked);
    changed_checks.set(3, 14, FertilityCheck::Checked);
    changed_checks.set(3, 21, FertilityCheck::Unchecked);
    let outcome = fert_save(&changed_checks, &mut docs, &names).expect("fert_save changed");
    assert_eq!(allowed_list(&docs[0]), vec!["1010571", "6250", "114343"]);
    assert_eq!(allowed_list(&docs[1]), vec!["120040", "6250", "1010569"]);
    assert_eq!(allowed_list(&docs[2]), vec!["114236", "115264"]);
    assert_eq!(allowed_list(&docs[3]), vec!["114343", "114352", "114345"]);
    // The comment inside the removed potato item is removed with it; the
    // appended items have no comment.
    assert!(!docs[0].to_string().contains("<!-- Potato -->"));
    // Region strings and irrigation for the modified state.
    assert_eq!(outcome.region_strings[0], "Colony01");
    assert_eq!(outcome.region_strings[14], "Moderate;Africa");
    assert!(
        !outcome.irrigation[14],
        "Africa flax is no longer irrigation"
    );
    assert_eq!(outcome.region_strings[21], "");
    let signature = farm_fix_signature(&outcome.farm_fix);
    let flax_index = signature
        .iter()
        .position(|entry| entry.0 == "114490")
        .unwrap();
    assert_eq!(
        signature[flax_index + 3].3,
        vec![
            ("BoostedByIrrigation".to_owned(), "0".to_owned()),
            ("RequiresIrrigation".to_owned(), "0".to_owned()),
        ]
    );
    // 1010273 still emitted (now Colony01).
    assert!(signature.iter().any(|entry| entry.0 == "1010273"));

    // Missing region documents are skipped like the original ContinueLoop.
    let mut partial_docs = synthetic_fertility_docs();
    partial_docs.truncate(2);
    let partial_outcome = fert_save(&checks, &mut partial_docs, &names).expect("partial save");
    assert_eq!(partial_outcome.patched_regions, 2);
    assert_eq!(partial_outcome.region_strings[13], "");
    assert_eq!(partial_outcome.region_strings[14], "");
    assert!(!partial_outcome.irrigation[14]);
    assert_eq!(
        allowed_list(&partial_docs[0]),
        vec!["1010569", "1010571", "6250"]
    );

    // A region document without AllowedFertilities errors only when it would
    // have to add one.
    let mut no_container = vec![parse("<ModOps><ModOp GUID=\"5000000\"></ModOp></ModOps>")];
    let err = fert_save(&checks, &mut no_container, &names).unwrap_err();
    assert!(matches!(err, EditorError::MissingAllowedFertilities));
    let mut empty_checks = FertilityChecks::new();
    empty_checks.set(0, 0, FertilityCheck::Checked);
    let mut no_container = vec![parse("<ModOps><ModOp GUID=\"5000000\"></ModOp></ModOps>")];
    assert!(fert_save(&empty_checks, &mut no_container, &names).is_err());
    let all_unchecked = FertilityChecks::new();
    assert!(fert_save(&all_unchecked, &mut no_container, &names).is_ok());
}

// ---------------------------------------------------------------------------
// Retail corpus extraction (target/retail-live assets.xml)
// ---------------------------------------------------------------------------

const RETAIL_TEMPLATES: &[&str] = &[
    "FarmBuilding",
    "FarmBuilding_Electrifiable",
    "FarmBuilding_Arctic",
    "FarmBuilding_BuildPermit",
    "FactoryBuilding7",
    "FactoryBuilding7_Arctic",
    "FactoryBuilding7_BuildPermit",
    "SlotFactoryBuilding7",
    "SlotFactoryBuilding7_Arctic",
    "Region",
    "Farmfield",
    "Fertility",
];

struct RetailCorpus {
    blocks: Vec<(String, String)>,
}

static RETAIL: OnceLock<Option<RetailCorpus>> = OnceLock::new();

fn retail() -> Option<&'static RetailCorpus> {
    RETAIL
        .get_or_init(|| {
            let path = find_retail_assets()?;
            Some(extract_blocks(&path))
        })
        .as_ref()
}

/// Extract top-level `<Asset>` blocks for [`RETAIL_TEMPLATES`] using the same
/// line/indent structure as the trigger tests. Only matched assets are
/// buffered; the 289 MB file is streamed line by line.
fn extract_blocks(path: &Path) -> RetailCorpus {
    let content = fs::read_to_string(path).expect("read retail assets.xml");
    let mut blocks = Vec::new();
    let mut pending: Option<(String, String)> = None;
    let mut collecting: Option<(String, Vec<String>)> = None;
    for line in content.lines() {
        let trimmed = line.trim();
        let indent_len = line.len() - line.trim_start().len();
        let indent = &line[..indent_len];
        if let Some((collect_indent, buffer)) = collecting.as_mut() {
            buffer.push(line.to_owned());
            if trimmed == "</Asset>" && indent == collect_indent.as_str() {
                let (_, buffer) = collecting.take().expect("collecting state");
                let template = buffer
                    .iter()
                    .skip(1)
                    .take(4)
                    .find_map(|candidate| {
                        candidate
                            .trim()
                            .strip_prefix("<Template>")
                            .and_then(|rest| rest.strip_suffix("</Template>"))
                            .map(str::to_owned)
                    })
                    .unwrap_or_default();
                if RETAIL_TEMPLATES.contains(&template.as_str()) {
                    blocks.push((template, buffer.join("\n")));
                }
            }
            continue;
        }
        if let Some((pending_indent, first_line)) = pending.take() {
            if let Some(template) = trimmed
                .strip_prefix("<Template>")
                .and_then(|rest| rest.strip_suffix("</Template>"))
            {
                if RETAIL_TEMPLATES.contains(&template) {
                    collecting = Some((pending_indent, vec![first_line, line.to_owned()]));
                }
                continue;
            }
            if trimmed == "<Asset>" {
                pending = Some((indent.to_owned(), line.to_owned()));
            }
            continue;
        }
        if trimmed == "<Asset>" {
            pending = Some((indent.to_owned(), line.to_owned()));
        }
    }
    RetailCorpus { blocks }
}

fn blocks_for<'a>(corpus: &'a RetailCorpus, templates: &[&str]) -> Vec<(&'a str, &'a str)> {
    corpus
        .blocks
        .iter()
        .filter(|(template, _)| templates.contains(&template.as_str()))
        .map(|(template, xml)| (template.as_str(), xml.as_str()))
        .collect()
}

fn block_with_guid<'a>(corpus: &'a RetailCorpus, guid: &str) -> Option<(&'a str, &'a str)> {
    let needle = format!("<GUID>{guid}</GUID>");
    corpus
        .blocks
        .iter()
        .find(|(_, xml)| xml.contains(&needle))
        .map(|(template, xml)| (template.as_str(), xml.as_str()))
}

// ---------------------------------------------------------------------------
// Real retail assets
// ---------------------------------------------------------------------------

#[test]
fn real_retail_farm_factory_assets_round_trip_byte_identically() {
    let Some(corpus) = retail() else {
        eprintln!("skipping retail farm/factory test: no retail assets.xml under target/");
        return;
    };
    let farm_templates = [
        "FarmBuilding",
        "FarmBuilding_Electrifiable",
        "FarmBuilding_Arctic",
        "FarmBuilding_BuildPermit",
    ];
    let factory_templates = [
        "FactoryBuilding7",
        "FactoryBuilding7_Arctic",
        "FactoryBuilding7_BuildPermit",
        "SlotFactoryBuilding7",
        "SlotFactoryBuilding7_Arctic",
    ];
    let farms = blocks_for(corpus, &farm_templates);
    let factories = blocks_for(corpus, &factory_templates);
    assert!(
        farms.len() >= 30,
        "expected retail farms, got {}",
        farms.len()
    );
    assert!(
        factories.len() >= 120,
        "expected retail factories, got {}",
        factories.len()
    );
    for (template, xml) in &farms {
        let mut doc = Document::parse(xml).expect("parse farm block");
        let asset = asset_node(&doc);
        let model = FarmModel::load(&doc, asset)
            .unwrap_or_else(|error| panic!("load {template} asset: {error}\n{xml}"));
        assert!(!model.guid.is_empty());
        assert_eq!(model.template, *template);
        let changed = model
            .apply(&mut doc, asset)
            .unwrap_or_else(|error| panic!("apply {template} {}: {error}", model.guid));
        assert_eq!(
            changed, 0,
            "unchanged Farm apply must not edit DOM: {template} {}",
            model.guid
        );
        assert_eq!(
            doc.to_string(),
            *xml,
            "Farm round-trip changed bytes: {template} {}",
            model.guid
        );
    }
    for (template, xml) in &factories {
        let mut doc = Document::parse(xml).expect("parse factory block");
        let asset = asset_node(&doc);
        let model = FactoryModel::load(&doc, asset)
            .unwrap_or_else(|error| panic!("load {template} asset: {error}\n{xml}"));
        assert!(!model.guid.is_empty());
        assert_eq!(model.template, *template);
        let changed = model
            .apply(&mut doc, asset)
            .unwrap_or_else(|error| panic!("apply {template} {}: {error}", model.guid));
        assert_eq!(
            changed, 0,
            "unchanged Factory apply must not edit DOM: {template} {}",
            model.guid
        );
        assert_eq!(
            doc.to_string(),
            *xml,
            "Factory round-trip changed bytes: {template} {}",
            model.guid
        );
    }
    eprintln!(
        "real retail round-trip: {} farms + {} factories byte-identical",
        farms.len(),
        factories.len()
    );
}

#[test]
fn real_retail_assets_expose_expected_fields_and_bugs_are_fixed() {
    let Some(corpus) = retail() else {
        eprintln!("skipping retail field test: no retail assets.xml under target/");
        return;
    };
    // 1010262 Grain Farm.
    let (template, xml) = block_with_guid(corpus, "1010262").expect("1010262 present");
    assert_eq!(template, "FarmBuilding");
    let doc = Document::parse(xml).unwrap();
    let asset = asset_node(&doc);
    let farm = FarmModel::load(&doc, asset).unwrap();
    assert_eq!(farm.name.as_deref(), Some("agriculture_01 (Grain Farm)"));
    assert_eq!(
        farm.regions,
        RegionSet {
            moderate: true,
            ..RegionSet::new()
        }
    );
    assert_eq!(farm.terrain, TerrainType::Terrain);
    assert!(!farm.show_decals_offshore);
    assert_eq!(
        farm.costs.len(),
        6,
        "all six cost items incl. ingredient-only placeholders"
    );
    assert_eq!(farm.costs[0], CostItem::new("1010017", "500"));
    assert_eq!(
        farm.costs[2],
        CostItem {
            ingredient: Some("1010205".into()),
            amount: None
        }
    );
    assert_eq!(
        farm.costs[3],
        CostItem {
            ingredient: Some("1010218".into()),
            amount: None
        }
    );
    assert_eq!(
        farm.costs[4],
        CostItem {
            ingredient: Some("1010207".into()),
            amount: None
        }
    );
    assert_eq!(
        farm.costs[5],
        CostItem {
            ingredient: Some("1010202".into()),
            amount: None
        }
    );
    assert_eq!(farm.cost_display_ingredient(0).as_deref(), Some("1010017"));
    // Ingredient-only entries do not fill a GUI slot (no Amount).
    assert_eq!(farm.cost_display_ingredient(2), None);
    assert_eq!(farm.maintenance.len(), 2);
    assert_eq!(
        farm.maintenance[0],
        MaintenanceItem {
            product: Some("1010017".into()),
            amount: Some("20".into()),
            inactive_amount: Some("10".into()),
            shutdown_threshold: None,
        }
    );
    assert_eq!(farm.maintenance[1].inactive_amount, None);
    assert_eq!(farm.module.module_guid.as_deref(), Some("1010270"));
    assert_eq!(farm.module.module_limit.as_deref(), Some("144"));
    assert_eq!(farm.module.fertilizer_module.as_deref(), Some("25240"));
    assert_eq!(farm.module.additional_module.as_deref(), Some("269839"));
    assert_eq!(farm.module.module_build_radius, "0");
    assert_eq!(farm.module.hard_farms_config.as_deref(), Some("1"));
    assert_eq!(farm.area_mode, FarmAreaMode::Modules);
    assert_eq!(farm.motorizable_type.as_deref(), Some("Tractor"));
    assert_eq!(farm.needed_fertility.as_deref(), Some("1010571"));
    assert_eq!(
        farm.factory_outputs,
        vec![FactoryItem::new("1010192", "1", "2")]
    );
    assert_eq!(farm.cycle_time, "60");
    assert!(farm.is_main_factory);
    // Missing BoostedByIndustrialization means checked (51366-51374).
    assert!(farm.boosted_by_industrialization);
    assert!(!farm.mandatory_industrialization);
    assert!(!farm.requires_heat);
    assert_eq!(
        farm.participant_archetype.as_deref(),
        Some("Resident_tier01_atWork")
    );
    assert_eq!(farm.incident.fire.density_distance.as_deref(), Some("20"));
    assert_eq!(farm.incident.fire.base_chance, None);
    assert_eq!(
        farm.incident.riot.factory_overtime_factor.as_deref(),
        Some("0.4")
    );
    assert_eq!(
        farm.model_filename.as_deref(),
        Some("data/graphics/buildings/production/agriculture_01/agriculture_01.cfg")
    );

    // 1010278 Fishery: absent CycleTime => semantic default 30 (not written
    // on unchanged save, so the byte round-trip above holds), IsMainFactory.
    let (_, xml) = block_with_guid(corpus, "1010278").unwrap();
    let doc = Document::parse(xml).unwrap();
    let factory = FactoryModel::load(&doc, asset_node(&doc)).unwrap();
    assert_eq!(factory.terrain, TerrainType::WaterIncludingCoast);
    assert!(factory.show_decals_offshore);
    assert_eq!(factory.cycle_time, "30");
    assert!(factory.is_main_factory);
    assert!(!factory.boosted_by_industrialization, "explicit 0");
    assert!(!factory.mandatory_industrialization);
    assert!(!factory.requires_heat);
    assert_eq!(factory.outputs, vec![FactoryItem::new("1010200", "1", "4")]);
    assert!(factory.inputs.is_empty());
    assert_eq!(factory.costs.len(), 6);

    // 1010304 Coal Mine: factory input Product+StorageAmount without Amount
    // (the original required all three and would drop the input on save).
    let (template, xml) = block_with_guid(corpus, "1010304").unwrap();
    assert_eq!(template, "SlotFactoryBuilding7");
    let doc = Document::parse(xml).unwrap();
    let factory = FactoryModel::load(&doc, asset_node(&doc)).unwrap();
    assert_eq!(factory.work_area.as_deref(), Some("1010542"));
    assert_eq!(factory.work_area_combo_index(), Some(2));
    assert!(factory.work_area_enabled());
    assert_eq!(
        factory.inputs,
        vec![FactoryItem {
            product: Some("1591".into()),
            amount: None,
            storage_amount: Some("12".into()),
        }]
    );
    assert_eq!(factory.outputs, vec![FactoryItem::new("1010226", "1", "8")]);
    assert_eq!(factory.cycle_time, "15");
    assert!(factory.is_main_factory);
    assert!(factory.boosted_by_industrialization);
    assert_eq!(factory.incident.illness, Default::default());
    assert_eq!(factory.incident.explosion.base_chance.as_deref(), Some("4"));

    // 1010310 Saltpetre Works: NeededFertility 120017.
    let (_, xml) = block_with_guid(corpus, "1010310").unwrap();
    let doc = Document::parse(xml).unwrap();
    let factory = FactoryModel::load(&doc, asset_node(&doc)).unwrap();
    assert_eq!(factory.needed_fertility.as_deref(), Some("120017"));
    assert_eq!(factory.cycle_time, "120");
    assert!(
        factory
            .outputs
            .iter()
            .any(|item| item.product.as_deref() == Some("1010232"))
    );

    // 112666 Arctic Whale Coast Building: Arctic fallback region, Coast,
    // Heated present without RequiresHeat => heated; explicit zero factors.
    let (template, xml) = block_with_guid(corpus, "112666").unwrap();
    assert_eq!(template, "FactoryBuilding7_Arctic");
    let doc = Document::parse(xml).unwrap();
    let factory = FactoryModel::load(&doc, asset_node(&doc)).unwrap();
    assert_eq!(
        factory.regions,
        RegionSet {
            arctic: true,
            ..RegionSet::new()
        }
    );
    assert_eq!(factory.terrain, TerrainType::Coast);
    assert!(factory.show_decals_offshore);
    assert!(factory.requires_heat);
    assert_eq!(factory.needed_fertility.as_deref(), Some("115264"));
    assert_eq!(
        factory.incident.riot.factory_overtime_factor.as_deref(),
        Some("0")
    );
    assert_eq!(
        factory
            .incident
            .illness
            .residence_satisfaction_factor
            .as_deref(),
        Some("0")
    );

    // 112676 Arctic Goose Farm: inherited cost amount 200 without ingredient,
    // ShutdownThreshold on maintenance, module build radius 7.
    let (template, xml) = block_with_guid(corpus, "112676").unwrap();
    assert_eq!(template, "FarmBuilding_Arctic");
    let doc = Document::parse(xml).unwrap();
    let farm = FarmModel::load(&doc, asset_node(&doc)).unwrap();
    assert_eq!(
        farm.regions,
        RegionSet {
            arctic: true,
            ..RegionSet::new()
        }
    );
    assert_eq!(farm.terrain, TerrainType::Terrain);
    assert_eq!(
        farm.costs[0],
        CostItem {
            ingredient: None,
            amount: Some("200".into())
        }
    );
    assert_eq!(farm.cost_display_ingredient(0).as_deref(), Some("1010017"));
    assert_eq!(
        farm.maintenance[1].shutdown_threshold.as_deref(),
        Some("0.2")
    );
    assert_eq!(farm.module.module_build_radius, "7");
    assert_eq!(farm.module.module_guid.as_deref(), Some("112677"));
    assert_eq!(farm.module.module_limit.as_deref(), Some("5"));
    assert_eq!(
        farm.needed_fertility, None,
        "Factory7 exists without NeededFertility"
    );
    assert!(farm.requires_heat);

    // 124738 Moderate Coffee Maker (BuildPermit): mandatory industrialization
    // with default boosted=true, inputs/outputs and custom ID.
    let (template, xml) = block_with_guid(corpus, "124738").unwrap();
    assert_eq!(template, "FactoryBuilding7_BuildPermit");
    let doc = Document::parse(xml).unwrap();
    let factory = FactoryModel::load(&doc, asset_node(&doc)).unwrap();
    assert_eq!(factory.object_id.as_deref(), Some("LOL_Coffee"));
    assert!(factory.mandatory_industrialization);
    assert!(factory.boosted_by_industrialization);
    assert_eq!(factory.inputs, vec![FactoryItem::new("1010236", "1", "6")]);
    assert_eq!(factory.outputs, vec![FactoryItem::new("120032", "1", "4")]);
    assert_eq!(factory.cycle_time, "60");
    assert!(!factory.is_main_factory);
    assert_eq!(factory.costs.len(), 6);
    assert_eq!(factory.costs[0], CostItem::new("1010017", "12000"));
    // Cost item 4 is VectorElement+Amount only: kept, default resolved.
    assert_eq!(
        factory.costs[3],
        CostItem {
            ingredient: None,
            amount: Some("20".into())
        }
    );
    assert_eq!(
        factory.cost_display_ingredient(3).as_deref(),
        Some("1010218")
    );
}

#[test]
fn real_retail_farm_edit_round_trip_preserves_unknown_fields() {
    let Some(corpus) = retail() else {
        eprintln!("skipping retail edit test: no retail assets.xml under target/");
        return;
    };
    let (_, xml) = block_with_guid(corpus, "1010262").expect("1010262 present");
    let mut doc = Document::parse(xml).unwrap();
    let asset = asset_node(&doc);
    let mut farm = FarmModel::load(&doc, asset).unwrap();
    farm.regions = RegionSet {
        moderate: true,
        arctic: true,
        ..RegionSet::new()
    };
    farm.incident.fire.base_chance = Some("2.5".to_owned());
    farm.incident.fire.density_distance = None;
    farm.incident.riot.base_chance = Some("1".to_owned());
    farm.requires_heat = true;
    farm.set_cost(0, Some("1010017".into()), Some("750".into()));
    farm.set_maintenance(0, Some("1010017".into()), Some("30".into()));
    farm.cycle_time = "45".to_owned();
    farm.needed_fertility = Some("120017".to_owned());
    farm.motorizable_type = Some("Silo".to_owned());
    let changed = farm.apply(&mut doc, asset).expect("apply real farm edits");
    assert!(changed > 5);
    let factors = [
        "Values",
        "IncidentInfectable",
        "IncidentInfectionChanceFactors",
    ];
    assert_eq!(
        path_text(
            &doc,
            asset,
            &[factors[0], factors[1], factors[2], "Fire", "BaseChance"]
        )
        .as_deref(),
        Some("2.5")
    );
    assert!(
        doc.find_path(
            asset,
            &[
                factors[0],
                factors[1],
                factors[2],
                "Fire",
                "DensityDistance"
            ]
        )
        .is_none()
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &[factors[0], factors[1], factors[2], "Fire", "DensityFactor"]
        )
        .as_deref(),
        Some("0.025")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &[
                factors[0],
                factors[1],
                factors[2],
                "Riot",
                "FactoryHappinessFactor"
            ]
        )
        .as_deref(),
        Some("0.2")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &[
                factors[0],
                factors[1],
                factors[2],
                "Riot",
                "HappinessThreshold"
            ]
        )
        .as_deref(),
        Some("20")
    );
    // Heated did not exist before: created with RequiresHeat=1 and the icon.
    assert_eq!(
        path_text(&doc, asset, &["Values", "Heated", "RequiresHeat"]).as_deref(),
        Some("1")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Heated", "MissingHeatInfolayer"]).as_deref(),
        Some("116919")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Building", "AssociatedRegions"]).as_deref(),
        Some("Moderate;Arctic")
    );
    // Solid-ground farm: region change must not invent TerrainType/decal.
    assert!(
        doc.find_path(asset, &["Values", "Building", "TerrainType"])
            .is_none()
    );
    assert!(
        doc.find_path(asset, &["Values", "Blocking", "GroundDecalAsset"])
            .is_none()
    );
    // Cost list keeps the four placeholders after the edited slot 0.
    let costs = doc.find_path(asset, &["Values", "Cost", "Costs"]).unwrap();
    let cost_items = item_children(&doc, costs, "Item");
    assert_eq!(cost_items.len(), 6);
    assert_eq!(
        path_text(&doc, cost_items[0], &["Amount"]).as_deref(),
        Some("750")
    );
    assert_eq!(
        path_text(&doc, cost_items[2], &["Ingredient"]).as_deref(),
        Some("1010205")
    );
    assert!(doc.find_path(cost_items[3], &["Amount"]).is_none());
    // Maintenance recomputed while keeping the second product.
    let maint = doc
        .find_path(asset, &["Values", "Maintenance", "Maintenances"])
        .unwrap();
    let maint_items = item_children(&doc, maint, "Item");
    assert_eq!(
        path_text(&doc, maint_items[0], &["Amount"]).as_deref(),
        Some("30")
    );
    assert_eq!(
        path_text(&doc, maint_items[0], &["InactiveAmount"]).as_deref(),
        Some("15")
    );
    let maint_text = doc.to_string();
    for preserved in [
        "<FarmType>PlantFarm</FarmType>",
        "<HardFarmsConfig>1</HardFarmsConfig>",
        "<BuildModeRandomRotation>180</BuildModeRandomRotation>",
        "<DefaultSkinName>1010262</DefaultSkinName>",
        "<LineID>5232</LineID>",
        "<BuildMoveSuccess>",
        "<ActiveSounds>",
        "<MonoCulture />",
    ] {
        assert!(
            maint_text.contains(preserved),
            "missing preserved {preserved}"
        );
    }
    let reloaded = FarmModel::load(&doc, asset).unwrap();
    assert_eq!(reloaded.regions, farm.regions);
    assert_eq!(reloaded.incident, farm.incident);
    assert_eq!(reloaded.costs, farm.costs);
    assert_eq!(reloaded.maintenance, farm.maintenance);
    assert_eq!(reloaded.cycle_time, "45");
    assert_eq!(reloaded.needed_fertility.as_deref(), Some("120017"));
    assert_eq!(reloaded.motorizable_type.as_deref(), Some("Silo"));
    assert!(reloaded.requires_heat);
    assert_eq!(reloaded, farm);
    // Second apply is a no-op; a second load/apply round-trip is too.
    assert_eq!(farm.apply(&mut doc, asset).unwrap(), 0);
    let mut again = Document::parse(&doc.to_string()).unwrap();
    let again_asset = asset_node(&again);
    let model = FarmModel::load(&again, again_asset).unwrap();
    assert_eq!(model.apply(&mut again, again_asset).unwrap(), 0);
    assert_eq!(again.to_string(), doc.to_string());
}

fn read_shipped_region_docs(app: &Path) -> ([Document; 4], Document) {
    let dir = app.join("EditorFiles").join("Fertility");
    let mut by_prefix = BTreeMap::new();
    for entry in fs::read_dir(&dir).expect("read Fertility dir") {
        let entry = entry.expect("dir entry");
        let name = entry.file_name().to_string_lossy().into_owned();
        let prefix = name.split(' ').next().unwrap_or("").to_owned();
        by_prefix.insert(prefix, entry.path());
    }
    let load = |prefix: &str| -> Document {
        let path = by_prefix.get(prefix).unwrap_or_else(|| {
            panic!(
                "missing shipped fertility file {prefix} in {}",
                dir.display()
            )
        });
        Document::parse_bytes(&fs::read(path).expect("read fertility file"))
            .expect("parse fertility")
    };
    let docs = [
        load("5000000"),
        load("5000001"),
        load("160001"),
        load("114327"),
    ];
    let farm_fix = load("000000");
    (docs, farm_fix)
}

#[test]
fn real_shipped_fertility_sources_update_save_and_restore() {
    let Some(app) = real_app_dir() else {
        eprintln!("skipping shipped fertility test: ModTool_5.5/ModTool not present");
        return;
    };
    let dir = app.join("EditorFiles").join("Fertility");
    let (mut docs, shipped_fix) = read_shipped_region_docs(&app);
    let region_bytes: Vec<Vec<u8>> = ["5000000", "5000001", "160001", "114327"]
        .iter()
        .map(|prefix| {
            let entry = fs::read_dir(&dir).unwrap().find_map(|entry| {
                let entry = entry.ok()?;
                let name = entry.file_name().to_string_lossy().into_owned();
                name.starts_with(prefix)
                    .then(|| fs::read(entry.path()).unwrap())
            });
            entry.unwrap_or_else(|| panic!("missing {prefix}"))
        })
        .collect();

    let names = real_names();
    let checks = fert_update(&docs, Some(&shipped_fix)).expect("fert_update shipped");
    // Expected masks derived independently from EditorFiles/Fertility:
    // Moderate: 1010569,1010571,1010572,1010570,1010581,120017,120013
    for row in [0usize, 1, 2, 3, 9, 22, 27] {
        assert_eq!(
            checks.get(0, row),
            FertilityCheck::Checked,
            "moderate row {row}"
        );
    }
    assert_eq!(checks.get(0, 14), FertilityCheck::Unchecked);
    // Colony01: 1010573..1010577,120038,120039,120040,120018 (6250/6251 ignored)
    for row in [4usize, 5, 6, 7, 8, 23, 24, 25, 26] {
        assert_eq!(
            checks.get(1, row),
            FertilityCheck::Checked,
            "colony row {row}"
        );
    }
    // Arctic: 1010581,112858,112859,112860,114236,115264
    for row in [9usize, 10, 11, 12, 13, 20] {
        assert_eq!(
            checks.get(2, row),
            FertilityCheck::Checked,
            "arctic row {row}"
        );
    }
    // Africa: six field fertilities are irrigation (shipped FarmFix has 1/1),
    // 118727 (row 21) has no farm field and is plain Checked.
    for row in [14usize, 15, 16, 17, 18, 19] {
        assert_eq!(
            checks.get(3, row),
            FertilityCheck::Irrigation,
            "africa row {row}"
        );
    }
    assert_eq!(checks.get(3, 21), FertilityCheck::Checked);
    let counts: [usize; 4] = std::array::from_fn(|tab| {
        (0..28)
            .filter(|row| checks.get(tab, *row) != FertilityCheck::Unchecked)
            .count()
    });
    assert_eq!(counts, [7, 9, 6, 7]);

    let outcome = fert_save(&checks, &mut docs, &names).expect("fert_save shipped");
    assert_eq!(outcome.patched_regions, 4);
    for (index, doc) in docs.iter().enumerate() {
        assert_eq!(
            doc.to_bytes(),
            region_bytes[index],
            "unchanged fertility save must be byte-identical for region {index}"
        );
    }
    // Region strings for the 21 editable farm fields match the shipped
    // FarmFix exactly.
    let expected_regions = [
        "Moderate",
        "Moderate",
        "Moderate",
        "Moderate",
        "Colony01",
        "Colony01",
        "Colony01",
        "Colony01",
        "Colony01",
        "Moderate;Arctic",
        "Arctic",
        "Arctic",
        "Arctic",
        "Arctic",
        "Africa",
        "Africa",
        "Africa",
        "Africa",
        "Africa",
        "Africa",
        "Arctic",
        "Africa",
        "Moderate",
        "Colony01",
        "Colony01",
        "Colony01",
        "Colony01",
        "Moderate",
    ];
    for (row, region) in expected_regions.iter().enumerate() {
        assert_eq!(&outcome.region_strings[row], region, "row {row}");
    }
    assert!(outcome.irrigation[14]);
    assert!(outcome.irrigation[19]);
    assert!(outcome.irrigation[15]);
    assert!(!outcome.irrigation[0]);
    assert!(!outcome.irrigation[21]);
    // Farm-fix ModOps are semantically identical to the shipped file
    // (comments added by 58099 are ignored by the signature).
    let generated_fix = farm_fix_signature(&outcome.farm_fix);
    assert!(
        generated_fix
            .iter()
            .filter(|entry| entry.1 == "replace")
            .all(|entry| {
                entry.3
                    == vec![(
                        "AssociatedRegions".to_owned(),
                        "Moderate;Colony01;Africa;Arctic".to_owned(),
                    )]
            })
    );
    assert_eq!(
        normalize_farm_fix_regions(generated_fix),
        normalize_farm_fix_regions(farm_fix_signature(&shipped_fix)),
        "generated farm-fix must match shipped 000000 [FarmFix].xml apart from the \
         current-code AssociatedRegions constant"
    );
    let fix_text = outcome.farm_fix.to_string();
    assert!(fix_text.contains("<!-- Linen Field -->"));
    assert!(fix_text.contains("<BoostedByIrrigation>1</BoostedByIrrigation>"));

    // Modified selection on fresh copies: edits reach the right regions.
    let (mut docs, _) = read_shipped_region_docs(&app);
    let mut changed_checks = checks.clone();
    changed_checks.set(0, 0, FertilityCheck::Unchecked); // potato off in Moderate
    changed_checks.set(0, 14, FertilityCheck::Checked); // flax on in Moderate
    changed_checks.set(3, 14, FertilityCheck::Checked); // flax plain in Africa
    changed_checks.set(3, 21, FertilityCheck::Unchecked); // seafood off in Africa
    let outcome = fert_save(&changed_checks, &mut docs, &names).expect("fert_save changed");
    let moderate: Vec<String> = allowed_list(&docs[0]);
    assert_eq!(
        moderate,
        vec![
            "1010571", "1010572", "1010570", "1010581", "120017", "120013", "114343"
        ]
    );
    assert_eq!(
        allowed_list(&docs[1]),
        vec![
            "120040", "1010573", "1010576", "1010574", "120038", "120039", "120018", "1010577",
            "1010575",
        ],
        "Colony01 untouched (shipped EditorFiles copy has no 6250/6251)"
    );
    assert_eq!(
        allowed_list(&docs[2]),
        vec!["114236", "115264", "112858", "112860", "112859", "1010581"]
    );
    assert_eq!(
        allowed_list(&docs[3]),
        vec!["114343", "114352", "114345", "114347", "114348", "114349"]
    );
    // 1010273 loses its region string (no region allows potato anymore) and
    // is omitted from the farm-fix; 114490 stays (Moderate;Africa) with 0/0.
    assert_eq!(outcome.region_strings[0], "");
    assert_eq!(outcome.region_strings[14], "Moderate;Africa");
    assert!(!outcome.irrigation[14]);
    let signature = farm_fix_signature(&outcome.farm_fix);
    assert!(!signature.iter().any(|entry| entry.0 == "1010273"));
    let flax_index = signature
        .iter()
        .position(|entry| entry.0 == "114490")
        .unwrap();
    assert_eq!(
        signature[flax_index + 3].3,
        vec![
            ("BoostedByIrrigation".to_owned(), "0".to_owned()),
            ("RequiresIrrigation".to_owned(), "0".to_owned()),
        ]
    );
    assert_eq!(
        signature
            .iter()
            .filter(|entry| entry.1 == "replace")
            .count(),
        20,
        "one field no longer has any region"
    );

    // FERTRESTORE: copy the pristine directory, mutate, restore.
    let temp = tempfile::TempDir::new().unwrap();
    let work = temp.path().join("Fertility");
    fert_restore(&dir, &work).expect("fert_restore");
    for entry in fs::read_dir(&dir).unwrap() {
        let entry = entry.unwrap();
        let target = work.join(entry.file_name());
        assert_eq!(fs::read(entry.path()).unwrap(), fs::read(&target).unwrap());
    }
    let victim = fs::read_dir(&work)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("5000000")
        })
        .expect("region file copied");
    fs::write(&victim, b"corrupted").unwrap();
    fert_restore(&dir, &work).expect("fert_restore again");
    for entry in fs::read_dir(&dir).unwrap() {
        let entry = entry.unwrap();
        assert_eq!(
            fs::read(entry.path()).unwrap(),
            fs::read(work.join(entry.file_name())).unwrap()
        );
    }
}

#[test]
fn real_retail_region_assets_feed_fertility_matrix() {
    let Some(corpus) = retail() else {
        eprintln!("skipping retail region test: no retail assets.xml under target/");
        return;
    };
    let Some(app) = real_app_dir() else {
        eprintln!("skipping retail region test: no ModTool_5.5/ModTool data");
        return;
    };
    let mut docs = Vec::new();
    let mut originals = Vec::new();
    for guid in ["5000000", "5000001", "160001", "114327"] {
        let (template, xml) = block_with_guid(corpus, guid)
            .unwrap_or_else(|| panic!("region asset {guid} missing from retail corpus"));
        assert_eq!(template, "Region");
        let doc = Document::parse(xml).unwrap();
        assert_eq!(doc.to_string(), xml);
        originals.push(xml.to_owned());
        docs.push(doc);
    }
    let (_, shipped_fix) = read_shipped_region_docs(&app);
    let checks = fert_update(&docs, Some(&shipped_fix)).expect("update from live Region assets");
    let counts: [usize; 4] = std::array::from_fn(|tab| {
        (0..28)
            .filter(|row| checks.get(tab, *row) != FertilityCheck::Unchecked)
            .count()
    });
    // 5000001 lists 6250/6251 in addition to the 9 editable fertilities.
    assert_eq!(counts, [7, 9, 6, 7]);
    assert_eq!(checks.get(3, 14), FertilityCheck::Irrigation);
    let names = real_names();
    let outcome = fert_save(&checks, &mut docs, &names).expect("save live Region assets");
    for (index, doc) in docs.iter().enumerate() {
        assert_eq!(
            doc.to_string(),
            originals[index],
            "live Region {index} round-trip must be identical"
        );
    }
    assert_eq!(
        normalize_farm_fix_regions(farm_fix_signature(&outcome.farm_fix)),
        normalize_farm_fix_regions(farm_fix_signature(&shipped_fix)),
        "live Region assets produce the same farm-fix as shipped fertility files"
    );
}

#[test]
fn real_farm_field_clone_and_asset_insert_from_retail() {
    let Some(corpus) = retail() else {
        eprintln!("skipping retail farm-field clone test: no retail assets.xml under target/");
        return;
    };
    let (template, xml) = block_with_guid(corpus, "1010273").expect("1010273 field present");
    assert_eq!(template, "Farmfield");
    let wrapper = format!(
        "<ModOps><ModOp GUID=\"1010273\" Type=\"replace\" Path=\"/\">{xml}</ModOp></ModOps>"
    );
    let regions = RegionSet {
        moderate: true,
        ..RegionSet::new()
    };
    let clone = clone_farm_field_wrapper(
        wrapper.as_bytes(),
        "1400000600",
        "Potato Clone Field",
        regions,
    )
    .expect("clone retail farm field");
    assert_eq!(clone.old_guid, "1010273");
    assert_eq!(clone.new_guid, "1400000600");
    assert_eq!(clone.mod_folder, "field_potato_clone_field");
    let doc = Document::parse_bytes(&clone.xml).unwrap();
    assert!(doc.is_well_formed());
    let root = doc.root_element().unwrap();
    assert_eq!(doc.name(root), Some("ModOps"));
    let modop = doc.child(root, "ModOp").unwrap();
    assert_eq!(attr(&doc, modop, "Type").as_deref(), Some("addnextsibling"));
    assert_eq!(attr(&doc, modop, "GUID").as_deref(), Some("130248"));
    assert_eq!(attr(&doc, modop, "Path"), None);
    let asset = first_asset(&doc).unwrap();
    assert_eq!(
        path_text(&doc, asset, &["Values", "Standard", "GUID"]).as_deref(),
        Some("1400000600")
    );
    assert!(
        doc.find_path(asset, &["Values", "Standard", "ID"])
            .is_none()
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Locked", "DefaultLockedState"]).as_deref(),
        Some("0")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Building", "AssociatedRegions"]).as_deref(),
        Some("Moderate;Colony01;Africa;Arctic")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &["Values", "ModuleIrrigation", "RequiresIrrigation"]
        )
        .as_deref(),
        Some("0")
    );
    // Retail fields survive: six cost items, ten model variations, ... .
    assert_eq!(
        doc.find_path(asset, &["Values", "Cost", "Costs"])
            .map(|costs| item_children(&doc, costs, "Item").len()),
        Some(6)
    );
    assert_eq!(
        doc.find_path(asset, &["Values", "Object", "Variations"])
            .map(|variations| item_children(&doc, variations, "Item").len()),
        Some(10)
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &["Values", "AmbientMoodProvider", "AmbientMood"]
        )
        .as_deref(),
        Some("PotatoField")
    );

    // Africa current region: the RequiresIrrigation patch is skipped.
    let clone_africa = clone_farm_field_wrapper(
        wrapper.as_bytes(),
        "1400000601",
        "Potato Africa",
        RegionSet {
            africa: true,
            ..RegionSet::new()
        },
    )
    .expect("clone africa");
    let doc = Document::parse_bytes(&clone_africa.xml).unwrap();
    let asset = first_asset(&doc).unwrap();
    assert!(
        doc.find_path(asset, &["Values", "ModuleIrrigation", "RequiresIrrigation"])
            .is_none()
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Building", "AssociatedRegions"]).as_deref(),
        Some("Moderate;Colony01;Africa;Arctic")
    );

    // SAVEFARM custom field branch: the cached wrapper goes verbatim into
    // addNextSibling GUID=502338.
    let wrapper_doc = Document::parse(&wrapper).unwrap();
    let insert = farm_field_asset_insert_modop(&wrapper_doc).expect("insert modop");
    let root = insert.root_element().unwrap();
    let modop = insert.child(root, "ModOp").unwrap();
    assert_eq!(
        attr(&insert, modop, "Type").as_deref(),
        Some("addNextSibling")
    );
    assert_eq!(attr(&insert, modop, "GUID").as_deref(), Some("502338"));
    let inserted_asset = insert.child(modop, "Asset").unwrap();
    assert_eq!(
        path_text(&insert, inserted_asset, &["Values", "Standard", "GUID"]).as_deref(),
        Some("1010273")
    );
    assert_eq!(
        path_text(
            &insert,
            inserted_asset,
            &["Values", "Standard", "IconFilename"]
        )
        .as_deref(),
        Some("data/ui/2kimages/main/3dicons/icon_farmfield_module.png")
    );
    assert_eq!(
        insert
            .find_path(inserted_asset, &["Values", "Cost", "Costs"])
            .map(|costs| item_children(&insert, costs, "Item").len()),
        Some(6)
    );
}

#[test]
fn real_farm_field_and_fertility_lists_parse() {
    let Some(app) = real_app_dir() else {
        eprintln!("skipping list test: ModTool_5.5/ModTool not present");
        return;
    };
    let names = real_names();
    let fertility_list = fs::read_to_string(
        app.join("EditorFiles")
            .join("_lFertilityAll")
            .join("xml.list"),
    )
    .expect("read fertility list");
    let ids = parse_list_ids(&fertility_list);
    assert_eq!(ids.len(), 28);
    assert_eq!(ids[0], "1010569");
    assert_eq!(ids[27], "120017");
    let choices = ff_fill_fertility(&fertility_list, &names);
    assert_eq!(choices.len(), 29);
    assert_eq!(choices[1].guid.as_deref(), Some("1010569"));
    assert_eq!(choices[1].label, "Potato Fertility");
    assert_eq!(choices[28].guid.as_deref(), Some("120017"));
    assert_eq!(update_fertility(&fertility_list, 0), None);
    assert_eq!(
        update_fertility(&fertility_list, 1).as_deref(),
        Some("1010569")
    );
    assert_eq!(
        update_fertility(&fertility_list, 28).as_deref(),
        Some("120017")
    );

    let field_list = fs::read_to_string(
        app.join("EditorFiles")
            .join("_tFarmfieldsAll")
            .join("xml.list"),
    )
    .expect("read farm field list");
    let fields = farm_field_list_entries(&field_list, &names);
    assert!(fields.len() >= 30);
    assert!(
        fields
            .iter()
            .any(|entry| entry.id == "1010273" && entry.name == "Potato Field")
    );
    assert!(
        fields
            .iter()
            .any(|entry| entry.id == "114488" && entry.name == "Hibiscus Field")
    );
    // Every listed farm field maps to a real retail Farmfield asset.
    if let Some(corpus) = retail() {
        let known: Vec<String> = blocks_for(corpus, &["Farmfield"])
            .iter()
            .filter_map(|(_, xml)| {
                let doc = Document::parse(xml).ok()?;
                path_text(&doc, first_asset(&doc)?, &["Values", "Standard", "GUID"])
            })
            .collect();
        // Two list rows are BuffFactoryModule assets and 101281 inherits its
        // template through BaseAssetGUID (no explicit <Template> line); the
        // rest are explicit retail Farmfield assets.
        let found = fields
            .iter()
            .filter(|entry| known.contains(&entry.id))
            .count();
        assert!(
            found >= 29,
            "only {found} of {} listed fields found in retail",
            fields.len()
        );
        assert!(
            fields
                .iter()
                .all(|entry| entry.id != "101281" || !known.contains(&entry.id))
        );
    }
}

#[test]
fn region_dictionary_cache_translation_and_get_region_lookup() {
    // regions.cache parsing (44356–44365): GUID->REGIONS, first duplicate wins.
    let mut regions = RegionDictionary::from_cache_text(
        "1010017->Moderate;Colony01\n\
         bad line without arrow\n\
         1010017->Arctic\n\
         0->Moderate\n\
         \n",
    );
    assert_eq!(regions.len(), 2);
    assert_eq!(regions.get("1010017"), Some("Moderate;Colony01"));
    assert_eq!(
        regions.to_cache_text(),
        "0->Moderate\n1010017->Moderate;Colony01\n"
    );

    // DICTREPLACE / UPDATEREGIONSDICT: Int(id) > 0 inserts/replaces, otherwise removes.
    assert!(regions.set("1010343", "Moderate"));
    assert!(regions.set("1010343", "Arctic;Africa"));
    assert_eq!(regions.get("1010343"), Some("Arctic;Africa"));
    assert!(!regions.set("0", "Moderate"));
    assert!(!regions.contains("0"), "zero GUID removes existing entry");
    assert!(!regions.set("not-a-guid", "Moderate"));
    assert!(!regions.contains("not-a-guid"));
    assert_eq!(regions.remove("1010343"), Some("Arctic;Africa".to_owned()));
    assert_eq!(regions.len(), 1);

    // GETREGION_INTERNAL raw / translated (47290–47305).
    assert_eq!(
        get_region_internal(&regions, "1010017", false, None),
        "Moderate;Colony01"
    );
    assert_eq!(
        get_region_internal(&regions, "1010017", true, None),
        "Moderate, Colony01"
    );
    assert_eq!(get_region_internal(&regions, "missing", true, None), "");
    let temp = tempfile::TempDir::new().unwrap();
    let trans_path = temp.path().join("trans_ger.xml");
    fs::write(
        &trans_path,
        "<Translations>\
         <Item><gui>Moderate</gui><trans>Alte Welt</trans></Item>\
         <Item><gui>Colony01</gui><trans>Neue Welt</trans></Item>\
         <Item><gui>Arctic</gui><trans>Arktis</trans></Item>\
         <Item><gui>Africa</gui><trans>Enbesa</trans></Item>\
         </Translations>",
    )
    .unwrap();
    let gui = GuiTranslations::load(&trans_path).unwrap();
    assert_eq!(
        get_region_internal(&regions, "1010017", true, Some(&gui)),
        "Alte Welt, Neue Welt"
    );

    // GETREGION (47265–47273): resolves _tAll wrappers (FILENAMEWILD subset).
    let t_all = temp.path().join("EditorFiles/_tAll");
    fs::create_dir_all(&t_all).unwrap();
    let wrapper = t_all.join("1010017 [Kartoffel].xml");
    let mod_wrapper = t_all.join("1010017 [Kartoffel_MOD].xml");
    fs::write(&wrapper, "<ModOps/>").unwrap();
    fs::write(&mod_wrapper, "<ModOps/>").unwrap();
    assert_eq!(
        filename_wild(&format!("{}\\1010017", t_all.display()), &t_all, false),
        Some(wrapper.clone())
    );
    assert_eq!(
        filename_wild(&format!("{}\\1010017", t_all.display()), &t_all, true),
        Some(mod_wrapper.clone())
    );
    // Numeric GUID resolved through _tAll, dictionary keyed by GUID (the
    // legacy passed the path to the GUID-keyed dictionary and always missed).
    let mut by_guid = RegionDictionary::new();
    by_guid.set("1010017", "Moderate;Colony01");
    assert_eq!(
        get_region(&by_guid, "1010017", false, None, &t_all, false),
        "Moderate;Colony01"
    );
    assert_eq!(
        get_region(
            &by_guid,
            "1010017 [Kartoffel].xml",
            true,
            Some(&gui),
            &t_all,
            false
        ),
        "Alte Welt, Neue Welt"
    );
    // Path-keyed dictionary: prefer_mods switches to the _MOD wrapper.
    let mut cache = String::new();
    cache.push_str(&format!("{}->Moderate\n", wrapper.display()));
    cache.push_str(&format!("{}->Arktis\n", mod_wrapper.display()));
    let by_path = RegionDictionary::from_cache_text(&cache);
    assert_eq!(
        get_region(&by_path, "1010017", false, None, &t_all, false),
        "Moderate"
    );
    assert_eq!(
        get_region(&by_path, "1010017", false, None, &t_all, true),
        "Arktis"
    );
    // Non-numeric direct file path input resolves the file itself.
    assert_eq!(
        get_region(
            &by_path,
            wrapper.to_string_lossy().as_ref(),
            false,
            None,
            &t_all,
            false
        ),
        "Moderate"
    );
    // Missing wrapper still falls back to the GUID key; unknown id is "".
    let no_t_all = temp.path().join("missing_t_all");
    assert_eq!(
        get_region(&by_guid, "1010017", false, None, &no_t_all, false),
        "Moderate;Colony01"
    );
    assert_eq!(
        get_region(&by_guid, "999999", false, None, &t_all, false),
        ""
    );
}

#[test]
fn get_region_num_returns_highest_checked_region_and_default_menu_guid() {
    let set = |moderate, colony01, arctic, africa| RegionSet {
        moderate,
        colony01,
        arctic,
        africa,
    };
    assert_eq!(get_region_num(RegionSet::new()), 0);
    assert_eq!(default_build_menu_guid_for_region(RegionSet::new()), None);
    let cases = [
        (set(true, false, false, false), 1, "25000189"),
        (set(false, true, false, false), 2, "25000193"),
        // Legacy overwrote $REGION, so the highest checked index wins.
        (set(true, true, false, false), 2, "25000193"),
        (set(false, false, true, false), 3, "112790"),
        (set(true, false, true, false), 3, "112790"),
        (set(false, false, false, true), 4, "114553"),
        (set(true, true, true, false), 3, "112790"),
        (set(true, true, true, true), 4, "114553"),
    ];
    for (regions, number, menu_guid) in cases {
        assert_eq!(get_region_num(regions), number, "{regions:?}");
        assert_eq!(
            default_build_menu_guid_for_region(regions),
            Some(menu_guid),
            "{regions:?}"
        );
    }
}

#[test]
fn zero_product_defaults_match_zeroproduct_controls() {
    let defaults = zero_product_defaults();
    assert_eq!(defaults, ProductZeroDefaults::default());
    assert_eq!(PRODUCT_EXPEDITION_SLOTS, 6);
    assert_eq!(PRODUCT_PRODPOP_VALUES, 10);
    assert!(defaults.description.is_empty());
    assert!(defaults.name.is_empty());
    assert!(defaults.guid_label.is_empty());
    assert!(defaults.storage_level.is_empty());
    assert!(defaults.object_id.is_empty());
    assert!(!defaults.rail);
    assert!(!defaults.street);
    assert!(!defaults.strategic);
    assert!(!defaults.abstract_good);
    assert!(defaults.expedition_base_morale.is_empty());
    assert_eq!(defaults.expedition_buttons.len(), 6);
    assert_eq!(defaults.expedition_guids.len(), 6);
    assert_eq!(defaults.expedition_amounts.len(), 6);
    assert!(defaults.expedition_buttons.iter().all(String::is_empty));
    assert!(defaults.expedition_guids.iter().all(String::is_empty));
    assert!(defaults.expedition_amounts.iter().all(String::is_empty));
    assert_eq!(defaults.demand_values.len(), 10);
    assert!(defaults.demand_values.iter().all(String::is_empty));
    assert!(defaults.demand_resident_rows.is_empty());
    // Serializes for GUI/report embedding.
    let json = serde_json::to_value(&defaults).unwrap();
    assert_eq!(json["rail"], false);
    assert_eq!(json["demand_values"].as_array().unwrap().len(), 10);
    assert_eq!(json["expedition_buttons"].as_array().unwrap().len(), 6);
}

#[test]
fn xml_output_upgrades_is_the_legacy_zero_guid_stub() {
    assert_eq!(xml_output_upgrades(""), None);
    assert_eq!(xml_output_upgrades("   "), None);
    assert_eq!(xml_output_upgrades("0"), None);
    assert_eq!(xml_output_upgrades("000"), None);
    assert_eq!(xml_output_upgrades("not-a-guid"), None);
    let output = xml_output_upgrades(" 1400000777 ").expect("non-zero GUID branch");
    assert_eq!(output.guid, "1400000777");
    assert!(output.modops.is_empty());
    let leading = xml_output_upgrades("601470 [something]").unwrap();
    assert_eq!(leading.guid, "601470 [something]");
    assert!(leading.modops.is_empty());
}

#[test]
fn get_max_res_reads_population_files_and_rejects_traversal() {
    let temp = tempfile::TempDir::new().unwrap();
    let population = temp.path().join("Population");
    fs::create_dir_all(&population).unwrap();
    fs::write(
        population.join(RESIDENT_POPULATION_FILES[0]),
        "<ModOps><ModOp GUID=\"1\" Type=\"replace\" Path=\"/\">\
         <ResidentMax>250</ResidentMax></ModOp></ModOps>",
    )
    .unwrap();
    fs::write(
        population.join(RESIDENT_POPULATION_FILES[12]),
        "<ModOps><ModOp><ResidentMax>300</ResidentMax></ModOp></ModOps>",
    )
    .unwrap();
    fs::write(
        temp.path().join("outside.xml"),
        "<ModOp><ResidentMax>999</ResidentMax></ModOp>",
    )
    .unwrap();

    assert_eq!(get_max_res_for_population(&population, 0), 250);
    assert_eq!(get_max_res_for_population(&population, 12), 300);
    assert_eq!(get_max_res_for_population(&population, 1), 0); // missing file
    assert_eq!(get_max_res_for_population(&population, 99), 0); // out of range
    assert_eq!(get_max_res(&population, "../../outside.xml"), 0);
    assert_eq!(get_max_res(&population, "sub/file.xml"), 0);
    assert_eq!(get_max_res(&population, ""), 0);
    assert_eq!(get_max_res(&population, "  "), 0);
    assert_eq!(
        get_max_res_xml("<ModOps><ModOp><ResidentMax> 42 </ResidentMax></ModOp></ModOps>"),
        42
    );
    assert_eq!(
        get_max_res_xml(
            "<ModOps><ModOp><ResidentMax>7</ResidentMax></ModOp>\
             <ModOp><ResidentMax>9</ResidentMax></ModOp></ModOps>"
        ),
        7
    );
    assert_eq!(
        get_max_res_xml("<ModOp><ResidentMax>5</ResidentMax></ModOp>"),
        5
    );
    assert_eq!(
        get_max_res_xml("<ModOps><ModOp><Other>1</Other></ModOp></ModOps>"),
        0
    );
    assert_eq!(
        get_max_res_xml("<ModOps><ModOp><ResidentMax>abc</ResidentMax></ModOp></ModOps>"),
        0
    );
    assert_eq!(get_max_res_xml("not xml at all"), 0);
    assert_eq!(get_max_res_xml(""), 0);
}
