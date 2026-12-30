//! Library of the Farm and Factory editors: chains, farm fields, fertilities and
//! regions, with small examples and with the files of the game when present.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use modtool_core::asset_xml::{Document, NodeId};
use modtool_features::editors::{
    ChainSelection, EditorError, FactoryIndex, FertilityCheck, FertilityChecks, NameMap,
    RESIDENT_POPULATION_FILES, RegionDictionary, RegionSet, Tier2Branch, clean_string,
    clone_farm_field_wrapper, copy_sound_emitter, create_tiers, farm_field_clone_folder,
    fert_close_farm_fix_mod, fert_get_check_pos, fert_restore, fert_save, fert_update,
    filename_wild, first_asset, fix_main_factory, get_max_res, get_max_res_for_population,
    get_max_res_xml, get_output, get_region, get_region_internal, get_region_num,
    mod_icon_filename, parse_list_ids, recurse_tiers, refresh_tab_residents, text_for_id,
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
    let names = names_from(&[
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
    ]);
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

// ---------------------------------------------------------------------------
// Zeroing / defaults
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Farm load / round-trip / surgical save
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Factory load / round-trip / surgical save
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// SlotFactoryBuilding7 / CHECKSLOTOPTIONS / work areas
// ---------------------------------------------------------------------------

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
    assert_eq!(farm_field_clone_folder("My Field"), "field_my_field");
    assert_eq!(
        farm_field_clone_folder("Ärger / Test"),
        "field_aerger___test"
    );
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
fn create_tiers_follows_the_producers() {
    let index = tier_index();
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
    // Empty inputs / unknown inputs yield an empty recipe.
    let empty = create_tiers(&index, "", "", &selection);
    assert!(empty.recipe.branches.is_empty());
}

#[test]
fn fix_main_factory_compares_whole_guids() {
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
fn fertility_tables() {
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
fn get_region_num_returns_the_highest_checked_region() {
    let set = |moderate, colony01, arctic, africa| RegionSet {
        moderate,
        colony01,
        arctic,
        africa,
    };
    assert_eq!(get_region_num(RegionSet::new()), 0);
    let cases = [
        (set(true, false, false, false), 1),
        (set(false, true, false, false), 2),
        // Legacy overwrote $REGION, so the highest checked index wins.
        (set(true, true, false, false), 2),
        (set(false, false, true, false), 3),
        (set(true, false, true, false), 3),
        (set(false, false, false, true), 4),
        (set(true, true, true, false), 3),
        (set(true, true, true, true), 4),
    ];
    for (regions, number) in cases {
        assert_eq!(get_region_num(regions), number, "{regions:?}");
    }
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
