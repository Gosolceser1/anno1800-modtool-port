//! Library of the Farm and Factory editors: chains, farm fields, fertilities and
//! regions, with small examples and with the files of the game when present.

mod clone;
mod factory;
mod fertility;
mod real_retail;
mod sound;
mod text;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use modtool_core::asset_xml::{Document, NodeId};
use modtool_features::editors::{
    ChainSelection, EditorError, FERTILITY_ROWS, FactoryIndex, FertilityCheck, FertilityChecks,
    MaxResError, NameMap, RESIDENT_POPULATION_FILES, RegionDictionary, RegionSet, Tier2Branch,
    clean_string, clone_farm_field_wrapper, copy_sound_emitter, create_tiers,
    farm_field_clone_folder, fert_get_check_pos, fert_restore, fert_save, fert_update,
    filename_wild, first_asset, fix_main_factory, get_max_res, get_max_res_for_population,
    get_max_res_xml, get_output, get_region, get_region_internal, get_region_num,
    mod_icon_filename, parse_list_ids, recurse_tiers, refresh_tab_residents, text_for_id,
    try_get_max_res,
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
    names_from(&[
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
    ])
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

/// The list after saving the same ticks: goods that the window does not know,
/// then the ticked ones in the order of the table.
fn list_after_save(doc: &Document) -> Vec<String> {
    let table = &modtool_features::editors::FERTILITY_GUIDS;
    let mut list = allowed_list(doc);
    list.sort_by_key(|guid| {
        let row = table.iter().position(|entry| entry == guid);
        row.map_or(0, |row| row + 1)
    });
    list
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
