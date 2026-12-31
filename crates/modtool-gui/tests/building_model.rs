//! Farm/Factory model tests: AutoIt load mapping, edits, Save-As XML writes
//! (SAVEFARM / SAVEFACTORY7 / XML_MAKESAVEINCIDENTINFECTABLE /
//! XMLOUTPUTTERRAINTYPE) and real retail binding.

use modtool_core::asset_xml::Document;
use std::fs;
use std::path::Path;

use modtool_gui::data::loader::{LoadedCatalog, load_assets_file};
use modtool_gui::data::texts::GameTexts;
use modtool_gui::editors::building::{
    BuildingKind, BuildingModel, fertility_combo_items, modops_wrapper, participant_combo_items,
    work_area_combo_items,
};
use modtool_gui::ui::form::Lang;

const TEXTS: &str = r#"<TextExport><Texts>
  <Text><GUID>1010262</GUID><Text>Grain Farm</Text></Text>
  <Text><GUID>1010280</GUID><Text>Concrete Factory</Text></Text>
  <Text><GUID>1010304</GUID><Text>Coal Mine</Text></Text>
  <Text><GUID>11787</GUID><Text>Produces goods.</Text></Text>
  <Text><GUID>11143</GUID><Text>Default description.</Text></Text>
  <Text><GUID>1010192</GUID><Text>Grain</Text></Text>
  <Text><GUID>1010202</GUID><Text>Reinforced Concrete</Text></Text>
  <Text><GUID>1010231</GUID><Text>Iron</Text></Text>
  <Text><GUID>1010219</GUID><Text>Coal</Text></Text>
  <Text><GUID>1010571</GUID><Text>Grain Fertility</Text></Text>
  <Text><GUID>1010052</GUID><Text>Farmer Workforce</Text></Text>
  <Text><GUID>1010117</GUID><Text>Engineer Workforce</Text></Text>
  <Text><GUID>25000189</GUID><Text>Farmers</Text></Text>
</Texts></TextExport>"#;

const FARM_ASSET: &str = r#"<Asset>
  <Template>FarmBuilding</Template>
  <Values>
    <Standard>
      <GUID>1010262</GUID><Name>agriculture_01</Name>
      <IconFilename>data/ui/2kimages/main/3dicons/icon_cereals_2.png</IconFilename>
      <InfoDescription>11787</InfoDescription>
    </Standard>
    <Building><AssociatedRegions>Moderate</AssociatedRegions></Building>
    <Blocking><GroundDecalAsset>0</GroundDecalAsset></Blocking>
    <Cost>
      <Costs>
        <Item><Ingredient>1010017</Ingredient><Amount>500</Amount></Item>
        <Item><Ingredient>1010196</Ingredient><Amount>4</Amount></Item>
        <Item><Ingredient>1010205</Ingredient></Item>
      </Costs>
    </Cost>
    <Object><Variations><Item><Filename>data/graphics/buildings/production/agriculture_01/agriculture_01.cfg</Filename></Item></Variations></Object>
    <Selection><ParticipantMessageArcheType>Resident_tier01_atWork</ParticipantMessageArcheType></Selection>
    <FactoryBase>
      <FactoryOutputs><Item><Product>1010192</Product><Amount>1</Amount><StorageAmount>2</StorageAmount></Item></FactoryOutputs>
      <CycleTime>60</CycleTime><IsMainFactory>1</IsMainFactory>
    </FactoryBase>
    <Factory7><NeededFertility>1010571</NeededFertility></Factory7>
    <LogisticNode />
    <ModuleOwner>
      <ModuleLimits><Main><Limit>144</Limit></Main></ModuleLimits>
      <ConstructionOptions><Item><ModuleGUID>1010270</ModuleGUID></Item></ConstructionOptions>
      <AdditionalModule>269839</AdditionalModule>
      <FertilizerModuleData><Module>25240</Module></FertilizerModuleData>
      <ModuleBuildRadius>0</ModuleBuildRadius>
      <HardFarmsConfig>1</HardFarmsConfig>
      <EnableIrrigationFertilizer>1</EnableIrrigationFertilizer>
      <IrrigationLevelsWorking>LowWater;MediumWater;HighWater;FullWater</IrrigationLevelsWorking>
      <IrrigationLevelsBoosting>LowWater;MediumWater;HighWater;FullWater</IrrigationLevelsBoosting>
    </ModuleOwner>
    <Maintenance><Maintenances>
      <Item><Product>1010017</Product><Amount>20</Amount><InactiveAmount>10</InactiveAmount></Item>
      <Item><Product>1010052</Product><Amount>20</Amount><ShutdownThreshold>0.2</ShutdownThreshold></Item>
    </Maintenances></Maintenance>
    <Industrializable />
    <Motorizable><MotorizableType>Tractor</MotorizableType></Motorizable>
    <IncidentInfectable><IncidentInfectionChanceFactors>
      <Fire><BaseChance>0.1</BaseChance><DensityDistance>20</DensityDistance></Fire>
      <Riot><FactoryOvertimeFactor>0.4</FactoryOvertimeFactor></Riot>
    </IncidentInfectionChanceFactors></IncidentInfectable>
  </Values>
</Asset>"#;

const FACTORY_ASSET: &str = r#"<Asset>
  <Template>SlotFactoryBuilding7</Template>
  <Values>
    <Standard>
      <GUID>1010304</GUID><Name>mining_01</Name>
      <IconFilename>data/ui/2kimages/main/3dicons/icon_coal.png</IconFilename>
      <InfoDescription>11787</InfoDescription>
    </Standard>
    <Building><AssociatedRegions>Arctic;Africa</AssociatedRegions><TerrainType>Coast</TerrainType></Building>
    <Cost><Costs><Item><Ingredient>1010017</Ingredient><Amount>15000</Amount></Item></Costs></Cost>
    <Object><Variations><Item><Filename>data/graphics/buildings/production/mining_01/mining_01.cfg</Filename></Item></Variations></Object>
    <Selection><ParticipantMessageArcheType>Africa_Resident_tier02</ParticipantMessageArcheType></Selection>
    <FactoryBase>
      <FactoryInputs>
        <Item><Product>1010231</Product><Amount>1</Amount><StorageAmount>3</StorageAmount></Item>
        <Item><Product>1010219</Product><Amount>1</Amount><StorageAmount>4</StorageAmount></Item>
      </FactoryInputs>
      <FactoryOutputs><Item><Product>1010202</Product><Amount>1</Amount><StorageAmount>2</StorageAmount></Item></FactoryOutputs>
      <CycleTime>30</CycleTime><IsMainFactory>0</IsMainFactory>
    </FactoryBase>
    <Factory7 />
    <LogisticNode><PathLayers>Street;Railway</PathLayers></LogisticNode>
    <Slot><SlotType>Coal</SlotType><WorkArea>1010542</WorkArea></Slot>
    <Maintenance><Maintenances>
      <Item><Product>1010017</Product><Amount>400</Amount><InactiveAmount>200</InactiveAmount></Item>
      <Item><Product>1010117</Product><Amount>75</Amount></Item>
    </Maintenances></Maintenance>
    <Industrializable><BoostedByIndustrialization>0</BoostedByIndustrialization></Industrializable>
    <Heated><RequiresHeat>0</RequiresHeat></Heated>
    <IncidentInfectable><IncidentInfectionChanceFactors>
      <Fire><DensityDistance>20</DensityDistance></Fire>
    </IncidentInfectionChanceFactors></IncidentInfectable>
  </Values>
</Asset>"#;

struct Fixture {
    _dir: tempfile::TempDir,
    assets_path: std::path::PathBuf,
    editor_files: std::path::PathBuf,
    texts: GameTexts,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let assets = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?><AssetList><Assets>{FARM_ASSET}{FACTORY_ASSET}<Asset><Template>Text</Template><Values><Standard><GUID>11787</GUID></Standard><Text><LocaText><English><Text>Produces goods.</Text></English></LocaText></Text></Values></Asset></Assets></AssetList>"
    );
    let assets_path = dir.path().join("assets.xml");
    fs::write(&assets_path, assets).unwrap();
    fs::write(dir.path().join("texts_english.xml"), TEXTS).unwrap();
    let editor_files = dir.path().join("EditorFiles");
    fs::create_dir_all(editor_files.join("_lFertilityAll")).unwrap();
    fs::write(
        editor_files.join("_lFertilityAll").join("xml.list"),
        "1010571 [Getreide-Fruchtbarkeit].xml\n",
    )
    .unwrap();
    fs::create_dir_all(editor_files.join("_lEffects")).unwrap();
    fs::create_dir_all(editor_files.join("_lMenuAll")).unwrap();
    fs::write(editor_files.join("_lMenuAll").join("xml.list"), "").unwrap();
    fs::create_dir_all(editor_files.join("_tAll")).unwrap();
    let texts = GameTexts::load(&dir.path().join("texts_english.xml")).unwrap();
    Fixture {
        _dir: dir,
        assets_path,
        editor_files,
        texts,
    }
}

fn load(fixture: &Fixture) -> (LoadedCatalog, BuildingModel, BuildingModel) {
    let loaded = load_assets_file(&fixture.assets_path, &mut |_| {}).expect("fixture loads");
    let farm_index = loaded
        .catalog
        .assets
        .iter()
        .position(|asset| asset.guid == "1010262")
        .unwrap();
    let factory_index = loaded
        .catalog
        .assets
        .iter()
        .position(|asset| asset.guid == "1010304")
        .unwrap();
    let farm = BuildingModel::load(
        &loaded,
        farm_index,
        BuildingKind::Farm,
        Some(&fixture.editor_files),
        &fixture.texts,
        Lang::English,
    )
    .unwrap();
    let factory = BuildingModel::load(
        &loaded,
        factory_index,
        BuildingKind::Factory,
        Some(&fixture.editor_files),
        &fixture.texts,
        Lang::English,
    )
    .unwrap();
    (loaded, farm, factory)
}

/// Writes the model into a copy of its asset, which `loaded` holds afterwards.
fn write_asset(loaded: &mut LoadedCatalog, model: &mut BuildingModel) {
    let xml = modtool_anno::splitter::serialize_asset_xml(&loaded.document, model.node).unwrap();
    let mut document = Document::parse(&xml).unwrap();
    model.node = document.root_element().unwrap();
    model.write_all(&mut document).unwrap();
    loaded.document = document.into();
}

fn text_at(loaded: &LoadedCatalog, model: &BuildingModel, path: &[&str]) -> String {
    loaded
        .document
        .path_text(model.node, path)
        .map(|text| text.trim().to_owned())
        .unwrap_or_default()
}

#[test]
fn farm_model_maps_autoit_fields() {
    let fixture = fixture();
    let (_loaded, model, _) = load(&fixture);
    assert_eq!(model.kind, BuildingKind::Farm);
    assert_eq!(model.guid, "1010262");
    assert_eq!(model.name, "Grain Farm");
    assert_eq!(model.description, "Produces goods.");
    assert_eq!(model.template, "FarmBuilding");
    assert_eq!(model.participant, "Resident_tier01_atWork");
    assert_eq!(model.participant_index, Some(0));
    assert_eq!(model.regions, [true, false, false, false]);
    assert_eq!(model.terrain_index, 0);
    assert_eq!(model.fertility_guid, "1010571");
    assert_eq!(model.fertility_index, 1, "no_fertility is index 0");
    assert_eq!(model.ingredients[0].guid, "1010017");
    assert_eq!(model.ingredients[0].amount, "500");
    assert_eq!(model.ingredients[1].guid, "1010196");
    assert_eq!(model.ingredients[1].amount, "4");
    assert_eq!(
        model.ingredients[2].guid, "",
        "a cost without an amount is not read"
    );

    assert_eq!(model.ingredients[3].guid, "");
    assert_eq!(model.maintenance[0].guid, "1010017");
    assert_eq!(model.maintenance[0].amount, "20");
    assert_eq!(model.maintenance[1].guid, "1010052");
    assert_eq!(model.maintenance[1].amount, "20");
    assert!(!model.boosted_industry);
    assert!(!model.mandatory_industry);
    assert!(!model.heated);
    assert!(model.main_factory);
    assert!(model.irrigation && model.irrigation_profit);
    assert!(!model.rail);
    assert_eq!(model.output.guid, "1010192");
    assert_eq!(model.output.amount, "1");
    assert_eq!(model.output.storage, "2");
    assert_eq!(model.output_name, "Grain");
    assert_eq!(model.cycle_time, "60");
    assert_eq!(
        model.model_filename,
        "data/graphics/buildings/production/agriculture_01/agriculture_01.cfg"
    );
    assert_eq!(model.model_guid, "1010262", "the farm owns the model");
    assert!(model.has_modules);
    assert_eq!(model.num_modules, "144");
    assert_eq!(model.build_radius, "0");
    assert_eq!(model.module_guid, "1010270");
    assert_eq!(model.booster_guid, "269839");
    assert_eq!(model.obj_fert_guid, "25240");
    assert_eq!(model.motorizable_type, "Tractor");
    assert_eq!(model.hard_config, "1");
    assert_eq!(
        model.chain_guid, "1010262",
        "Farm chain defaults to object GUID"
    );
    assert_eq!(model.incident[0], "0.1", "Fire.BaseChance");
    assert_eq!(model.incident[1], "20", "Fire.DensityDistance");
    assert_eq!(model.incident[9], "0.4", "Riot.FactoryOvertimeFactor");
    assert_eq!(model.incident[4], "", "Fire.FactoryOvertimeFactor absent");
    assert!(
        model.build_menu_rows.is_empty(),
        "empty cache -> empty list"
    );
    assert!(model.effect_rows.is_empty());
}

#[test]
fn farm_region_change_converts_harvester_module() {
    let fixture = fixture();
    let (mut loaded, mut farm, _) = load(&fixture);
    assert_eq!(farm.booster_guid, "269839");
    assert_eq!(farm.obj_fert_guid, "25240");

    // An unchanged farm is saved unchanged.
    let xml = modtool_anno::splitter::serialize_asset_xml(&loaded.document, farm.node).unwrap();
    let mut document = Document::parse(&xml).unwrap();
    let before = sections(&document);
    farm.write_all(&mut document).unwrap();
    assert_eq!(sections(&document), before);

    for (region, booster, fertilizer) in [
        ("Colony01", "269849", "25241"),
        ("Africa", "119027", "25242"),
        ("Moderate", "269839", "25240"),
    ] {
        farm.set_regions(region);
        let region = farm.region_string();
        farm.convert_farm_buildings(&region);
        assert_eq!(farm.booster_guid, booster, "{region}");
        assert_eq!(farm.motorizable_type, "Tractor", "{region}");
        assert_eq!(farm.obj_fert_guid, fertilizer, "{region}");
    }

    farm.set_regions("Africa");
    let region = farm.region_string();
    farm.convert_farm_buildings(&region);
    write_asset(&mut loaded, &mut farm);
    assert_eq!(
        text_at(
            &loaded,
            &farm,
            &["Values", "ModuleOwner", "AdditionalModule"]
        ),
        "119027"
    );
    assert_eq!(
        text_at(
            &loaded,
            &farm,
            &["Values", "ModuleOwner", "FertilizerModuleData", "Module"]
        ),
        "25242"
    );
    assert_eq!(
        text_at(&loaded, &farm, &["Values", "Building", "AssociatedRegions"]),
        "Africa"
    );
    assert_eq!(
        text_at(
            &loaded,
            &farm,
            &["Values", "Motorizable", "MotorizableType"]
        ),
        "Tractor"
    );
}

/// What the window does not show is not lost: the material without an amount
/// and the threshold of a workforce that another region replaces.
#[test]
fn hidden_cost_rows_and_the_shutdown_threshold_stay() {
    let fixture = fixture();
    let (mut loaded, mut farm, _) = load(&fixture);
    farm.ingredients[1].amount = "9".to_owned();
    farm.maintenance[1].guid = "1010366".to_owned();
    write_asset(&mut loaded, &mut farm);
    let rows = |list: &[&str], fields: &[&str]| -> Vec<Vec<String>> {
        let list = loaded.document.find_path(farm.node, list).unwrap();
        (loaded.document.children_named(list, "Item"))
            .map(|item| {
                let text = |field: &&str| loaded.document.child_text(item, field);
                (fields.iter().map(text))
                    .map(|text| text.map(|text| text.into_owned()).unwrap_or("-".to_owned()))
                    .collect()
            })
            .collect()
    };
    assert_eq!(
        rows(&["Values", "Cost", "Costs"], &["Ingredient", "Amount"]),
        [["1010017", "500"], ["1010196", "9"], ["1010205", "-"]]
    );
    assert_eq!(
        rows(
            &["Values", "Maintenance", "Maintenances"],
            &["Product", "Amount", "ShutdownThreshold"]
        ),
        [["1010017", "20", "-"], ["1010366", "20", "0.2"]]
    );

    // A row that the user empties goes.
    farm.ingredients[1] = Default::default();
    write_asset(&mut loaded, &mut farm);
    let list = loaded
        .document
        .find_path(farm.node, &["Values", "Cost", "Costs"])
        .unwrap();
    let left: Vec<_> = (loaded.document.children_named(list, "Item"))
        .filter_map(|item| loaded.document.child_text(item, "Ingredient"))
        .collect();
    assert_eq!(left, ["1010017", "1010205"]);
}

#[test]
fn harvester_conversion_leaves_other_farms_alone() {
    let fixture = fixture();
    let (_, mut farm, _) = load(&fixture);
    farm.set_regions("Africa");
    farm.booster_guid.clear();
    farm.motorizable_type.clear();
    farm.obj_fert_guid = "25240".to_owned();
    farm.convert_farm_buildings("Africa");
    assert_eq!(farm.booster_guid, "");
    assert_eq!(farm.motorizable_type, "");
    assert_eq!(farm.obj_fert_guid, "25242");

    for (start, region, expected) in [
        ("269837", "Colony01", "269848"),
        ("269837", "Africa", "119026"),
        ("269848", "Moderate", "269837"),
        ("119026", "Moderate", "269837"),
        ("269957", "Africa", "119025"),
        ("269958", "Moderate", "269957"),
        ("119025", "Colony01", "269958"),
        ("270041", "Africa", "270041"),
        ("25548", "Moderate", "25548"),
        ("", "Africa", ""),
    ] {
        farm.booster_guid = start.to_owned();
        farm.convert_farm_buildings(region);
        assert_eq!(farm.booster_guid, expected, "{start} -> {region}");
    }
}

#[test]
fn farm_save_writes_mapped_fields_and_free_area_branch() {
    let fixture = fixture();
    let (mut loaded, mut model, _) = load(&fixture);

    // Edit every mapped family through commit_var / fields.
    model.commit_var("$INAME", "My Farm", false);
    model.commit_var("$IDESC", "Edited description", false);
    model.commit_var("$CCOLONY01", "", true);
    model.commit_var("$CAFRICA", "", true);
    model.regions[0] = false;
    model.commit_var("$CBTERRAINTYPE", "", false);
    model.terrain_index = 2;
    model.add_decal = true;
    model.commit_var("$IINGREDIENTGUID3", "1010205", false);
    model.commit_var("$IAMOUNT3", "7", false);
    model.commit_var("$IOUTPUTAMOUNT", "3", false);
    model.commit_var("$ICYCLETIME", "45", false);
    model.commit_var("$MAINFACTORYCHECK", "", false);
    model.commit_var("$CELECTRICITYPROFIT", "", true);
    model.commit_var("$CELECTRICITY", "", true);
    model.commit_var("$CHEAT", "", true);
    model.commit_var("$IINPUTAMOUNT1", "9", false);
    model.commit_var("$IFIREBASECHANCE", "0.5", false);
    model.commit_var("$IILLNESSHAPPINESSMIN", "1", false);
    model.incident[9] = String::new();
    model.participant_index = Some(2);
    model.participant = "Resident_tier03_atWork".to_owned();
    model.influence_cost_type = "Influence".to_owned();
    model.influence_cost_points = "10".to_owned();
    model.irrigation = true;
    model.irrigation_profit = false;

    write_asset(&mut loaded, &mut model);
    assert_eq!(
        text_at(&loaded, &model, &["Values", "Standard", "Name"]),
        "My Farm"
    );
    assert_eq!(
        text_at(&loaded, &model, &["Values", "Standard", "IconFilename"]),
        "data/modgraphics/icons/icon_my_farm.png"
    );
    assert_eq!(
        text_at(&loaded, &model, &["Values", "Standard", "InfoDescription"]),
        "11787"
    );
    assert_eq!(
        text_at(
            &loaded,
            &model,
            &["Values", "Building", "AssociatedRegions"]
        ),
        "Colony01;Africa"
    );
    assert_eq!(
        text_at(&loaded, &model, &["Values", "Building", "TerrainType"]),
        "Water_Excluding_Coast"
    );
    assert_eq!(
        text_at(&loaded, &model, &["Values", "Blocking", "GroundDecalAsset"]),
        "100446",
        "non-Arctic decal choice"
    );
    assert_eq!(
        text_at(
            &loaded,
            &model,
            &["Values", "Blocking", "GroundDecalInvisible"]
        ),
        "102459"
    );
    assert_eq!(
        text_at(
            &loaded,
            &model,
            &["Values", "Blocking", "HasBuildingBaseTiles"]
        ),
        "1"
    );
    let costs = loaded
        .document
        .find_path(model.node, &["Values", "Cost", "Costs"])
        .unwrap();
    let items: Vec<_> = loaded.document.children_named(costs, "Item").collect();
    assert_eq!(items.len(), 3);
    assert_eq!(
        loaded
            .document
            .child_text(items[2], "Ingredient")
            .map(|t| t.into_owned()),
        Some("1010205".to_owned())
    );
    assert_eq!(
        loaded
            .document
            .child_text(items[2], "Amount")
            .map(|t| t.into_owned()),
        Some("7".to_owned())
    );
    assert_eq!(
        text_at(&loaded, &model, &["Values", "Cost", "InfluenceCostType"]),
        "Influence"
    );
    assert_eq!(
        text_at(&loaded, &model, &["Values", "Cost", "InfluenceCostPoints"]),
        "10"
    );
    assert_eq!(
        text_at(
            &loaded,
            &model,
            &["Values", "Object", "Variations", "Item", "Filename"]
        ),
        "data/graphics/buildings/production/agriculture_01/agriculture_01.cfg"
    );
    assert_eq!(
        text_at(
            &loaded,
            &model,
            &["Values", "Selection", "ParticipantMessageArcheType"]
        ),
        "Resident_tier03_atWork"
    );
    assert_eq!(
        text_at(&loaded, &model, &["Values", "Factory7", "NeededFertility"]),
        "1010571"
    );
    assert_eq!(
        text_at(&loaded, &model, &["Values", "FactoryBase", "IsMainFactory"]),
        "0"
    );
    assert_eq!(
        text_at(
            &loaded,
            &model,
            &["Values", "FactoryBase", "FactoryOutputs", "Item", "Amount"]
        ),
        "3"
    );
    assert_eq!(
        text_at(&loaded, &model, &["Values", "FactoryBase", "CycleTime"]),
        "45"
    );
    assert_eq!(
        text_at(
            &loaded,
            &model,
            &[
                "Values",
                "Maintenance",
                "Maintenances",
                "Item[1]",
                "InactiveAmount"
            ]
        ),
        "",
        "Item[1] XPath syntax is not used by path lookups"
    );
    let maintenances = loaded
        .document
        .find_path(model.node, &["Values", "Maintenance", "Maintenances"])
        .unwrap();
    let maintenance_items: Vec<_> = loaded
        .document
        .children_named(maintenances, "Item")
        .collect();
    assert_eq!(maintenance_items.len(), 2);
    assert_eq!(
        loaded
            .document
            .child_text(maintenance_items[0], "InactiveAmount")
            .map(|t| t.into_owned()),
        Some("10".to_owned()),
        "InactiveAmount = Amount / 2"
    );
    assert_eq!(
        text_at(
            &loaded,
            &model,
            &["Values", "Industrializable", "MandatoryIndustrialization"]
        ),
        "1"
    );
    assert_eq!(
        text_at(
            &loaded,
            &model,
            &["Values", "Industrializable", "BoostedByIndustrialization"]
        ),
        "1"
    );
    assert_eq!(
        text_at(&loaded, &model, &["Values", "Heated", "RequiresHeat"]),
        "1"
    );
    assert_eq!(
        text_at(
            &loaded,
            &model,
            &["Values", "Heated", "MissingHeatInfolayer"]
        ),
        "116919"
    );
    // ModuleOwner branch (has_modules = true).
    assert!(
        loaded
            .document
            .find_path(model.node, &["Values", "FreeAreaProductivity"])
            .is_none()
    );
    assert_eq!(
        text_at(
            &loaded,
            &model,
            &["Values", "ModuleOwner", "ModuleLimits", "Main", "Limit"]
        ),
        "144"
    );
    assert_eq!(
        text_at(
            &loaded,
            &model,
            &[
                "Values",
                "ModuleOwner",
                "ConstructionOptions",
                "Item",
                "ModuleGUID"
            ]
        ),
        "1010270"
    );
    assert_eq!(
        text_at(
            &loaded,
            &model,
            &["Values", "ModuleOwner", "EnableIrrigationFertilizer"]
        ),
        "1"
    );
    assert_eq!(
        text_at(
            &loaded,
            &model,
            &["Values", "ModuleOwner", "IrrigationLevelsWorking"]
        ),
        "LowWater;MediumWater;HighWater;FullWater"
    );
    assert!(
        loaded
            .document
            .find_path(
                model.node,
                &["Values", "ModuleOwner", "IrrigationLevelsBoosting"]
            )
            .is_none()
    );
    // Incident factors rebuilt: changed values present, cleared Riot node gone.
    assert_eq!(
        text_at(
            &loaded,
            &model,
            &[
                "Values",
                "IncidentInfectable",
                "IncidentInfectionChanceFactors",
                "Fire",
                "BaseChance"
            ]
        ),
        "0.5"
    );
    assert_eq!(
        text_at(
            &loaded,
            &model,
            &[
                "Values",
                "IncidentInfectable",
                "IncidentInfectionChanceFactors",
                "Illness",
                "HappinessMin"
            ]
        ),
        "1"
    );
    assert!(
        loaded
            .document
            .find_path(
                model.node,
                &[
                    "Values",
                    "IncidentInfectable",
                    "IncidentInfectionChanceFactors",
                    "Riot"
                ]
            )
            .is_some()
    );

    // Wrapper: existing GUID -> replace; Factory gets its comment.
    let asset_xml =
        modtool_anno::splitter::serialize_asset_xml(&loaded.document, model.node).unwrap();
    let wrapped = modops_wrapper(BuildingKind::Farm, "1010262", "Someone", &asset_xml);
    assert!(wrapped.contains("<ModOp GUID='1010262' Type=\"replace\" Path=\"/\">"));
    assert!(!wrapped.contains("ModTool Factory"));
    assert!(wrapped.contains("<!-- Author: Someone -->"));

    // Free-area branch (CHASRANGE): ModuleOwner removed, FreeAreaProductivity added.
    model.has_modules = false;
    model.influence_radius = "5".to_owned();
    model.needed_area_percent = "75".to_owned();
    model.max_workers = "8".to_owned();
    model.worker_pause = "2".to_owned();
    model.worker_unit = "1010052".to_owned();
    model.free_area_type = "1".to_owned();
    model.cut_tree = true;
    write_asset(&mut loaded, &mut model);
    assert!(
        loaded
            .document
            .find_path(model.node, &["Values", "ModuleOwner"])
            .is_none()
    );
    assert_eq!(
        text_at(
            &loaded,
            &model,
            &["Values", "FreeAreaProductivity", "InfluenceRadius"]
        ),
        "5"
    );
    assert_eq!(
        text_at(
            &loaded,
            &model,
            &["Values", "FreeAreaProductivity", "NeededAreaPercent"]
        ),
        "75"
    );
    assert_eq!(
        text_at(
            &loaded,
            &model,
            &["Values", "FreeAreaProductivity", "MaxWorkerAmount"]
        ),
        "8"
    );
    assert_eq!(
        text_at(
            &loaded,
            &model,
            &["Values", "FreeAreaProductivity", "WorkerPause"]
        ),
        "2"
    );
    assert_eq!(
        text_at(
            &loaded,
            &model,
            &["Values", "FreeAreaProductivity", "WorkerUnit"]
        ),
        "1010052"
    );
    assert_eq!(
        text_at(
            &loaded,
            &model,
            &["Values", "FreeAreaProductivity", "FreeAreaType"]
        ),
        "1"
    );
    assert_eq!(
        text_at(
            &loaded,
            &model,
            &["Values", "FreeAreaProductivity", "CutTree"]
        ),
        "",
        "cutting trees is the default"
    );
    assert_eq!(
        text_at(
            &loaded,
            &model,
            &["Values", "Motorizable", "MotorizableType"]
        ),
        "Tractor"
    );
}

#[test]
fn factory_model_maps_and_saves_with_slot_and_rail() {
    let fixture = fixture();
    let (mut loaded, _, mut model) = load(&fixture);
    assert_eq!(model.kind, BuildingKind::Factory);
    assert_eq!(model.guid, "1010304");
    assert_eq!(model.name, "Coal Mine");
    assert_eq!(model.template, "SlotFactoryBuilding7");
    assert_eq!(model.participant, "Africa_Resident_tier02");
    assert_eq!(model.participant_index, Some(10));
    assert_eq!(model.regions, [false, false, true, true]);
    assert_eq!(model.terrain_index, 1, "Coast");
    assert_eq!(model.work_area_index, 2, "coal");
    assert!(model.rail, "PathLayers contains Railway");
    assert!(!model.main_factory);
    assert!(!model.boosted_industry, "explicit 0");
    assert!(!model.heated, "RequiresHeat 0");
    assert_eq!(model.inputs[0].guid, "1010231");
    assert_eq!(model.inputs[0].amount, "1");
    assert_eq!(model.inputs[0].storage, "3");
    assert_eq!(model.inputs[1].guid, "1010219");
    assert_eq!(model.inputs[1].storage, "4");
    assert_eq!(model.output.guid, "1010202");
    assert_eq!(model.output.storage, "2");
    assert_eq!(model.cycle_time, "30");
    assert_eq!(model.maintenance[0].guid, "1010017");
    assert_eq!(model.maintenance[1].guid, "1010117");

    model.name = "My Mine".to_owned();
    model.regions = [true, false, false, true];
    model.terrain_index = 0;
    model.rail = false;
    model.work_area_index = 1;
    model.inputs[0].amount = "4".to_owned();
    model.output.amount = "2".to_owned();
    model.output.storage = "6".to_owned();
    model.cycle_time = String::new();
    model.main_factory = true;
    model.boosted_industry = true;
    model.mandatory_industry = true;
    model.heated = true;
    model.participant_index = Some(1);
    model.incident[16] = "1.5".to_owned(); // Illness.SatisfactionThreshold
    model.incident[18] = "0.25".to_owned(); // Illness.HappinessMax
    model.guid = "1400000000".to_owned();
    model.chain_guid = "1400000000".to_owned();
    write_asset(&mut loaded, &mut model);
    assert_eq!(
        text_at(&loaded, &model, &["Values", "Standard", "GUID"]),
        "1400000000"
    );
    assert_eq!(
        text_at(
            &loaded,
            &model,
            &["Values", "Building", "AssociatedRegions"]
        ),
        "Moderate;Africa"
    );
    assert_eq!(
        text_at(&loaded, &model, &["Values", "Building", "TerrainType"]),
        "Terrain"
    );
    assert_eq!(
        text_at(
            &loaded,
            &model,
            &["Values", "Selection", "ParticipantMessageArcheType"]
        ),
        "Resident_tier02_atWork"
    );
    assert_eq!(
        text_at(&loaded, &model, &["Values", "FactoryBase", "IsMainFactory"]),
        "1"
    );
    assert_eq!(
        text_at(
            &loaded,
            &model,
            &["Values", "FactoryBase", "FactoryOutputs", "Item", "Amount"]
        ),
        "2"
    );
    assert_eq!(
        text_at(
            &loaded,
            &model,
            &[
                "Values",
                "FactoryBase",
                "FactoryOutputs",
                "Item",
                "StorageAmount"
            ]
        ),
        "6"
    );
    assert_eq!(
        text_at(&loaded, &model, &["Values", "FactoryBase", "CycleTime"]),
        "30",
        "empty cycle time defaults to 30"
    );
    let inputs = loaded
        .document
        .find_path(model.node, &["Values", "FactoryBase", "FactoryInputs"])
        .unwrap();
    let input_items: Vec<_> = loaded.document.children_named(inputs, "Item").collect();
    assert_eq!(input_items.len(), 2);
    assert_eq!(
        loaded
            .document
            .child_text(input_items[0], "Product")
            .map(|t| t.into_owned()),
        Some("1010231".to_owned())
    );
    assert_eq!(
        loaded
            .document
            .child_text(input_items[0], "Amount")
            .map(|t| t.into_owned()),
        Some("4".to_owned())
    );
    assert_eq!(
        loaded
            .document
            .child_text(input_items[1], "Product")
            .map(|t| t.into_owned()),
        Some("1010219".to_owned())
    );
    assert!(
        loaded
            .document
            .find_path(model.node, &["Values", "LogisticNode", "PathLayers"])
            .is_none(),
        "rail unchecked -> LogisticNode recreated empty"
    );
    assert!(
        loaded
            .document
            .find_path(model.node, &["Values", "LogisticNode"])
            .is_some()
    );
    assert_eq!(
        text_at(&loaded, &model, &["Values", "Slot", "WorkArea"]),
        "100418"
    );
    assert_eq!(
        text_at(&loaded, &model, &["Values", "Slot", "SlotType"]),
        "Clay"
    );
    assert_eq!(
        text_at(
            &loaded,
            &model,
            &["Values", "Industrializable", "MandatoryIndustrialization"]
        ),
        "1"
    );
    assert_eq!(
        text_at(
            &loaded,
            &model,
            &["Values", "Industrializable", "BoostedByIndustrialization"]
        ),
        "1"
    );
    assert_eq!(
        text_at(&loaded, &model, &["Values", "Heated", "RequiresHeat"]),
        "1"
    );
    assert_eq!(
        text_at(
            &loaded,
            &model,
            &[
                "Values",
                "IncidentInfectable",
                "IncidentInfectionChanceFactors",
                "Illness",
                "SatisfactionThreshold"
            ]
        ),
        "1.5"
    );
    assert_eq!(
        text_at(
            &loaded,
            &model,
            &[
                "Values",
                "IncidentInfectable",
                "IncidentInfectionChanceFactors",
                "Illness",
                "HappinessMax"
            ]
        ),
        "0.25"
    );
    assert_eq!(
        text_at(
            &loaded,
            &model,
            &[
                "Values",
                "IncidentInfectable",
                "IncidentInfectionChanceFactors",
                "Fire",
                "DensityDistance"
            ]
        ),
        "20",
        "unchanged Fire factor"
    );
    assert!(
        loaded
            .document
            .find_path(
                model.node,
                &[
                    "Values",
                    "IncidentInfectable",
                    "IncidentInfectionChanceFactors",
                    "Riot"
                ]
            )
            .is_none(),
        "nothing was entered for it"
    );

    let asset_xml =
        modtool_anno::splitter::serialize_asset_xml(&loaded.document, model.node).unwrap();
    assert!(asset_xml.contains("<GUID>1400000000</GUID>"));
    let wrapped = modops_wrapper(BuildingKind::Factory, &model.guid, "Someone", &asset_xml);
    assert!(wrapped.contains("<!-- ModTool Factory -->"));
    assert!(wrapped.contains("<ModOp GUID='100451' Type=\"addNextSibling\">"));
    assert!(wrapped.ends_with("</ModOp>\n</ModOps>\n"));
}

#[test]
fn combo_items_follow_autoit_arrays() {
    let fixture = fixture();
    let participants = participant_combo_items(Lang::English);
    assert_eq!(participants.len(), 14);
    assert_eq!(participants[0], "Farmer");
    assert_eq!(participants[5], "Jornalero");
    assert_eq!(participants[11], "Scholar");
    assert_eq!(participants[12], "Artista");
    assert_eq!(participants[13], "Tourist");
    assert_eq!(participant_combo_items(Lang::German)[0], "Bauer");
    assert_eq!(participant_combo_items(Lang::German)[5], "Jornalero");
    assert_eq!(participant_combo_items(Lang::German)[13], "Tourist");
    let fertility =
        fertility_combo_items(Some(&fixture.editor_files), &fixture.texts, Lang::English);
    assert_eq!(fertility.len(), 2);
    assert_eq!(fertility[0].1, "no_fertility");
    assert_eq!(
        fertility[1],
        ("1010571".to_owned(), "Grain Fertility".to_owned())
    );
    let work = work_area_combo_items(Lang::English);
    assert_eq!(work.len(), 16);
    assert_eq!(work[0], "none");
    assert_eq!(work[2], "coal");
    assert_eq!(work[14], "DLC12Ore1");
    assert_eq!(work[15], "DLC12Ore2");
    let terrain = modtool_gui::editors::building::terrain_combo_items(Lang::English);
    assert_eq!(terrain.len(), 4);
    assert_eq!(terrain[0], "Solid ground");
}

#[test]
fn retail_farm_and_factory_bind_to_retail_data() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let assets = root.join("target/retail-current/data33/data/config/export/main/asset/assets.xml");
    let texts_path = root.join("target/retail-current/data33/data/config/gui/texts_english.xml");
    let editor_files = root.join("ModTool_5.5/ModTool/EditorFiles");
    if !assets.is_file() || !texts_path.is_file() {
        eprintln!("SKIP: retail-current assets.xml/texts not present");
        return;
    }
    let loaded = load_assets_file(&assets, &mut |_| {}).expect("retail assets load");
    let texts = GameTexts::load(&texts_path).expect("texts_english loads");
    let find = |guid: &str| {
        loaded
            .catalog
            .assets
            .iter()
            .position(|asset| asset.guid == guid)
            .unwrap_or_else(|| panic!("{guid} in catalog"))
    };
    let farm = BuildingModel::load(
        &loaded,
        find("1010262"),
        BuildingKind::Farm,
        Some(&editor_files),
        &texts,
        Lang::English,
    )
    .expect("retail grain farm binds");
    assert_eq!(farm.name, "Grain Farm");
    assert_eq!(farm.template, "FarmBuilding");
    assert_eq!(farm.guid, "1010262");
    assert_eq!(farm.participant_index, Some(0));
    assert_eq!(farm.regions, [true, false, false, false]);
    assert_eq!(farm.output.guid, "1010192");
    assert_eq!(farm.ingredients[0].guid, "1010017");
    assert_eq!(farm.ingredients[0].amount, "500");
    assert_eq!(farm.maintenance[0].guid, "1010017");
    assert!(farm.has_modules);
    assert_eq!(farm.module_guid, "1010270");
    assert_eq!(farm.fertility_guid, "1010571");
    assert_eq!(farm.cycle_time, "60");
    assert!(
        farm.description.contains("Produces"),
        "{}",
        farm.description
    );
    assert!(!farm.model_filename.is_empty());
    assert!(farm.trigger.mode == modtool_gui::editors::trigger_state::TriggerMode::Always);

    let factory = BuildingModel::load(
        &loaded,
        find("1010280"),
        BuildingKind::Factory,
        Some(&editor_files),
        &texts,
        Lang::English,
    )
    .expect("retail concrete factory binds");
    assert_eq!(factory.name, "Concrete Factory");
    assert_eq!(factory.template, "FactoryBuilding7");
    assert_eq!(factory.participant_index, Some(3));
    assert_eq!(factory.output.guid, "1010202");
    assert_eq!(factory.inputs[0].guid, "1010231");
    assert_eq!(factory.inputs[1].guid, "1010219");
    assert_eq!(factory.maintenance[1].guid, "1010117");
    assert!(
        factory.boosted_industry,
        "absent BoostedByIndustrialization defaults checked for Factory"
    );
    assert_eq!(factory.cycle_time, "60");
    assert_eq!(factory.incident[1], "20");
    assert_eq!(factory.incident[9], "0.4");

    // Slot factory (Coal Mine 1010304): work area + rail bound from the asset.
    let mine = BuildingModel::load(
        &loaded,
        find("1010304"),
        BuildingKind::Factory,
        Some(&editor_files),
        &texts,
        Lang::English,
    )
    .expect("retail coal mine binds");
    assert_eq!(mine.template, "SlotFactoryBuilding7");
    assert_eq!(mine.work_area_index, 2, "Slot/WorkArea 1010542 = coal");
    assert!(!mine.rail, "Coal Mine has no Railway in PathLayers");
}

#[test]
fn tourist_participant_loads_and_saves_its_key() {
    let participant_path = ["Values", "Selection", "ParticipantMessageArcheType"];
    for spelling in ["Resident_Tourist", "Resident_Tourist_atWork"] {
        let first = fixture();
        let assets = fs::read_to_string(&first.assets_path).unwrap();
        let assets = assets.replace("Resident_tier01_atWork", spelling);
        fs::write(&first.assets_path, &assets).unwrap();
        let loaded = load_assets_file(&first.assets_path, &mut |_| {}).unwrap();
        let farm = loaded
            .catalog
            .assets
            .iter()
            .position(|asset| asset.guid == "1010262")
            .unwrap();
        let model = BuildingModel::load(
            &loaded,
            farm,
            BuildingKind::Farm,
            Some(&first.editor_files),
            &first.texts,
            Lang::English,
        )
        .unwrap();
        assert_eq!(model.participant, spelling);
        assert_eq!(model.participant_index, Some(13), "{spelling}");

        // Saving without choosing another participant keeps the own spelling.
        let mut loaded = loaded;
        let mut untouched = model;
        write_asset(&mut loaded, &mut untouched);
        assert_eq!(text_at(&loaded, &untouched, &participant_path), spelling);
    }

    // Selecting Tourist saves the key, not the friendly label.
    let normal = fixture();
    let (mut loaded, _, mut model) = load(&normal);
    model.participant_index = Some(13);
    write_asset(&mut loaded, &mut model);
    assert_eq!(
        text_at(&loaded, &model, &participant_path),
        "Resident_Tourist_atWork"
    );
}

#[test]
fn dlc12_work_areas_load_choose_and_unknown_value_survives_saving() {
    let fixture = fixture();
    let load_with_slot = |slot: &str| -> (LoadedCatalog, BuildingModel) {
        let assets = fs::read_to_string(&fixture.assets_path).unwrap();
        let assets = assets.replace(
            "<Slot><SlotType>Coal</SlotType><WorkArea>1010542</WorkArea></Slot>",
            slot,
        );
        let path = fixture._dir.path().join("assets-slot.xml");
        fs::write(&path, assets).unwrap();
        let loaded = load_assets_file(&path, &mut |_| {}).expect("slot fixture loads");
        let index = loaded
            .catalog
            .assets
            .iter()
            .position(|asset| asset.guid == "1010304")
            .unwrap();
        let model = BuildingModel::load(
            &loaded,
            index,
            BuildingKind::Factory,
            Some(&fixture.editor_files),
            &fixture.texts,
            Lang::English,
        )
        .unwrap();
        (loaded, model)
    };

    let (_, model) =
        load_with_slot("<Slot><SlotType>DLC12Ore1</SlotType><WorkArea>1389</WorkArea></Slot>");
    assert_eq!(model.work_area_index, 14);
    let (_, model) =
        load_with_slot("<Slot><SlotType>DLC12Ore2</SlotType><WorkArea>1391</WorkArea></Slot>");
    assert_eq!(model.work_area_index, 15);

    // Choosing a new work area writes its SlotType and WorkArea.
    let (mut loaded, mut model) =
        load_with_slot("<Slot><SlotType>DLC12Ore2</SlotType><WorkArea>1391</WorkArea></Slot>");
    model.work_area_index = 14;
    write_asset(&mut loaded, &mut model);
    assert_eq!(
        text_at(&loaded, &model, &["Values", "Slot", "SlotType"]),
        "DLC12Ore1"
    );
    assert_eq!(
        text_at(&loaded, &model, &["Values", "Slot", "WorkArea"]),
        "1389"
    );

    // What the window does not show stays when the work area is changed.
    let (mut loaded, mut model) = load_with_slot(
        "<Slot><SnapsToSlot>1</SnapsToSlot><SlotType>DLC12Ore2</SlotType><WorkArea>1391</WorkArea><SlotCategoryName>12718</SlotCategoryName><AutoChangeVariation>117744</AutoChangeVariation></Slot>",
    );
    model.work_area_index = 14;
    write_asset(&mut loaded, &mut model);
    for (name, text) in [
        ("SnapsToSlot", "1"),
        ("SlotCategoryName", "12718"),
        ("AutoChangeVariation", "117744"),
        ("WorkArea", "1389"),
    ] {
        assert_eq!(
            text_at(&loaded, &model, &["Values", "Slot", name]),
            text,
            "{name}"
        );
    }

    // A WorkArea that the list does not know stays exactly as the game has it.
    let (mut loaded, mut model) =
        load_with_slot("<Slot><SlotType>MysteryOre</SlotType><WorkArea>999999</WorkArea></Slot>");
    assert_eq!(model.work_area_index, 0);
    model.name = "Changed".to_owned();
    write_asset(&mut loaded, &mut model);
    assert_eq!(
        text_at(&loaded, &model, &["Values", "Slot", "SlotType"]),
        "MysteryOre"
    );
    assert_eq!(
        text_at(&loaded, &model, &["Values", "Slot", "WorkArea"]),
        "999999"
    );
}

/// The irrigation of a farm stays as the game has it when another value of
/// its modules is changed (114439 "Sanga" and 114456 have their own icon).
#[test]
fn the_irrigation_stays_when_the_modules_are_changed() {
    let fixture = fixture();
    let (mut loaded, mut model, _) = load(&fixture);
    assert!(model.irrigation);
    model.num_modules = "77".to_owned();
    write_asset(&mut loaded, &mut model);
    let owner = |name: &'static str| ["Values", "ModuleOwner", name];
    assert_eq!(
        text_at(&loaded, &model, &owner("EnableIrrigationFertilizer")),
        "1"
    );
    for name in [
        "MissingIrrigationInfolayerIcon",
        "AmountNonIrrigatedModulesRequiredForInfolayer",
    ] {
        let node = loaded.document.find_path(model.node, &owner(name));
        assert!(node.is_none(), "{name} was added");
    }
}

/// `_XMLREPLACE` puts a changed entry at the end. The 0 of 54203 is written; the original loses it,
/// as `_XMLCREATECHILDNODE` takes the number for no text.
#[test]
fn farm_entries_have_the_order_of_the_original() {
    let fixture = fixture();
    let (mut loaded, mut model, _) = load(&fixture);
    model.irrigation = false;
    model.irrigation_profit = false;
    write_asset(&mut loaded, &mut model);
    let document = &loaded.document;
    let names = |path: &str| -> Vec<String> {
        let parent = document.select(path)[0];
        document
            .children(parent)
            .filter_map(|child| document.name(child).map(str::to_owned))
            .collect()
    };
    assert_eq!(names("Asset"), ["Values", "Template"]);
    let standard = names("Asset/Values/Standard");
    assert!(
        standard
            .join(" ")
            .contains("GUID Name IconFilename InfoDescription")
    );
    let owner = names("Asset/Values/ModuleOwner").join(" ");
    let order = "ModuleBuildRadius ModuleLimits ConstructionOptions AdditionalModule EnableIrrigationFertilizer";
    assert!(owner.ends_with(order), "{owner}");
    assert_eq!(
        text_at(
            &loaded,
            &model,
            &["Values", "ModuleOwner", "EnableIrrigationFertilizer"]
        ),
        "0"
    );
}

/// Every farm and factory of the game loses nothing when it is saved without a change; only the
/// head gets the name, picture and text of the mod.
#[test]
fn every_building_of_the_game_can_be_saved() {
    let Some(path) = std::env::var_os("MODTOOL_ASSETS_XML").map(std::path::PathBuf::from) else {
        eprintln!("SKIP: MODTOOL_ASSETS_XML is not set");
        return;
    };
    let texts = GameTexts::default();
    let loaded = load_assets_file(&path, &mut |_| {}).unwrap();
    let mut count = 0;
    for (index, asset) in loaded.catalog.assets.iter().enumerate() {
        let kind = match asset.effective_template.as_str() {
            "FarmBuilding" | "FarmBuilding_Arctic" | "FreeAreaBuilding" => BuildingKind::Farm,
            template if template.contains("FactoryBuilding7") => BuildingKind::Factory,
            _ => continue,
        };
        let model = BuildingModel::load(&loaded, index, kind, None, &texts, Lang::English)
            .unwrap_or_else(|error| panic!("{}: {error}", asset.guid));
        let xml =
            modtool_anno::splitter::serialize_asset_xml(&loaded.document, model.node).unwrap();
        let mut document = Document::parse(&xml).unwrap();
        let before = sections(&document);
        model.write_all(&mut document).unwrap();
        assert_eq!(sections(&document), before, "{}", asset.guid);
        count += 1;
    }
    assert!(count > 100, "{count} buildings");
}

/// The field of a farm is changed only when the farm needs it (54301-54320).
#[test]
fn the_field_of_the_game_is_changed_only_when_the_farm_needs_it() {
    let Some(path) = std::env::var_os("MODTOOL_ASSETS_XML").map(std::path::PathBuf::from) else {
        eprintln!("SKIP: MODTOOL_ASSETS_XML is not set");
        return;
    };
    let texts = GameTexts::default();
    let loaded = load_assets_file(&path, &mut |_| {}).unwrap();
    let farm = loaded.record_of("1010262", false).unwrap();
    let kind = BuildingKind::Farm;
    let mut model = BuildingModel::load(&loaded, farm, kind, None, &texts, Lang::English).unwrap();
    let extras = |model: &BuildingModel| {
        modtool_gui::editors::building::building_extras(kind, model, &loaded, false).unwrap()
    };
    // The grain field 1010270 has the region of the farm and no irrigation.
    assert_eq!(model.module_guid, "1010270");
    assert_eq!(extras(&model), "");
    // In all four regions the field has to follow.
    model.regions = [true; 4];
    let xml = extras(&model);
    assert!(xml.contains("Type=\"replace\" GUID=\"1010270\""), "{xml}");
    assert!(!xml.contains("ModuleIrrigation"), "{xml}");
    // A field that needs irrigation loses it outside Africa.
    model.module_guid = "13991".to_owned();
    let xml = extras(&model);
    assert!(
        xml.contains("GUID=\"13991\" Path=\"/Values/ModuleIrrigation\""),
        "{xml}"
    );
}

/// The sections of an asset without its head.
fn sections(document: &Document) -> Vec<String> {
    let root = document.root_element().unwrap();
    let values = document.find_path(root, &["Values"]).unwrap();
    document
        .child_elements(values)
        .filter(|&section| document.name(section) != Some("Standard"))
        .map(|section| document.subtree_to_string(section))
        .collect()
}
