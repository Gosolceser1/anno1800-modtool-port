//! Tests for `modtool_anno::typed`: synthetic inheritance/editing/diagnostics
//! plus real retail assets from `target/retail-sample2` (skipped gracefully when
//! the sample is absent).

mod diagnostics;
mod edit;
mod inherit;
mod projections;
mod real_diagnostics;
mod real_edit;
mod real_projections;

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use modtool_anno::catalog::{
    AssetCatalog, AssetFamily, AssetRecord, asset_definition_nodes, build_catalog_from_document,
    family_for_template,
};
use modtool_anno::typed::{
    AssetEditor, AssetPath, AssetProjection, AssetView, BuildingFields, DiagnosticCode,
    FamilyFields, ItemFields, ProductFields, SectionView, Severity, ShipFields, TypedError, paths,
    workforce_region_for_product,
};
use modtool_core::asset_xml::{Document, NodeId};

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

fn p(path: &str) -> AssetPath {
    AssetPath::parse(path).unwrap_or_else(|error| panic!("invalid test path {path:?}: {error}"))
}

fn parse_xml(xml: &str) -> Document {
    Document::parse(xml).unwrap_or_else(|error| panic!("test XML failed to parse: {error}"))
}

fn node_map(document: &Document) -> HashMap<String, NodeId> {
    asset_definition_nodes(document)
        .into_iter()
        .filter_map(|node| {
            let guid = document
                .path_text(node, &["Values", "Standard", "GUID"])
                .map(|text| text.trim().to_owned())?;
            Some((guid, node))
        })
        .collect()
}

fn as_product(projection: &AssetProjection) -> &ProductFields {
    match &projection.fields {
        FamilyFields::Product(fields) => fields,
        other => panic!("expected product fields, got {other:?}"),
    }
}

fn as_building(projection: &AssetProjection) -> &BuildingFields {
    match &projection.fields {
        FamilyFields::Farm(fields)
        | FamilyFields::Factory(fields)
        | FamilyFields::PublicBuilding(fields) => fields,
        other => panic!("expected building fields, got {other:?}"),
    }
}

fn as_item(projection: &AssetProjection) -> &ItemFields {
    match &projection.fields {
        FamilyFields::Item(fields) => fields,
        other => panic!("expected item fields, got {other:?}"),
    }
}

fn as_ship(projection: &AssetProjection) -> &ShipFields {
    match &projection.fields {
        FamilyFields::Ship(fields) => fields,
        other => panic!("expected ship fields, got {other:?}"),
    }
}

fn section_at<'a>(section: &'a SectionView, path: &[&str]) -> Option<&'a SectionView> {
    let mut current = section;
    for name in path {
        current = current.children.iter().find(|child| child.name == *name)?;
    }
    Some(current)
}

fn diagnostic_paths(report: &modtool_anno::typed::ValidationReport) -> BTreeSet<String> {
    report
        .diagnostics
        .iter()
        .filter_map(|diagnostic| diagnostic.path.as_ref().map(ToString::to_string))
        .collect()
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn rfind_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .rposition(|window| window == needle)
}

/// Byte span of the `<Asset>...</Asset>` block whose Standard GUID matches.
/// Nesting-aware so scalar `<Asset>123</Asset>` references cannot confuse it.
fn asset_span(bytes: &[u8], guid: &str) -> (usize, usize) {
    let marker = format!("<GUID>{guid}</GUID>");
    let position = find_bytes(bytes, marker.as_bytes()).expect("GUID marker in assets.xml");
    let start = rfind_bytes(&bytes[..position], b"<Asset>").expect("opening <Asset>");
    let mut depth = 0usize;
    let mut cursor = start;
    loop {
        let open = find_bytes(&bytes[cursor..], b"<Asset>").map(|offset| cursor + offset);
        let close = find_bytes(&bytes[cursor..], b"</Asset>").map(|offset| cursor + offset);
        match (open, close) {
            (Some(open), Some(close)) if open < close => {
                depth += 1;
                cursor = open + b"<Asset>".len();
            }
            (_, Some(close)) => {
                depth = depth.saturating_sub(1);
                cursor = close + b"</Asset>".len();
                if depth == 0 {
                    return (start, cursor);
                }
            }
            _ => panic!("unterminated asset block for GUID {guid}"),
        }
    }
}

fn between<'a>(bytes: &'a [u8], open: &[u8], close: &[u8]) -> &'a [u8] {
    let start = find_bytes(bytes, open).expect("opening marker");
    let end = find_bytes(&bytes[start..], close).expect("closing marker") + start + close.len();
    &bytes[start..end]
}

const EDIT_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<!-- prefix marker: must survive byte-exact -->
<Assets>
  <Asset>
    <Template>Product</Template>
    <Values>
      <Standard>
        <GUID>10</GUID>
        <Name>Timber</Name>
        <IconFilename>data/icons/timber.png</IconFilename>
      </Standard>
      <Custom>
        <Thing>abc</Thing>
      </Custom>
      <Product>
        <BasePrice>5</BasePrice>
        <CivLevel>1</CivLevel>
        <AssociatedRegion>Moderate;Colony01</AssociatedRegion>
        <IsAbstract>0</IsAbstract>
      </Product>
      <ExpeditionAttribute>
        <BaseMorale>0</BaseMorale>
        <ExpeditionAttributes>
          <Item>
            <Attribute>Crafting</Attribute>
            <Amount>20</Amount>
          </Item>
        </ExpeditionAttributes>
      </ExpeditionAttribute>
    </Values>
  </Asset>
  <Asset>
    <Template>Product</Template>
    <Values>
      <Standard>
        <GUID>11</GUID>
        <Name>Sibling</Name>
      </Standard>
    </Values>
  </Asset>
</Assets>
"#;

const INHERIT_XML: &str = r#"<Assets>
  <Asset><Template>Product</Template><Values><Standard><GUID>1</GUID><Name>Root Product</Name></Standard><Product><BasePrice>10</BasePrice></Product></Values></Asset>
  <Asset><BaseAssetGUID>1</BaseAssetGUID><Values><Standard><GUID>2</GUID><Name>Child Product</Name></Standard><Product><BasePrice>12</BasePrice></Product></Values></Asset>
  <Asset><BaseAssetGUID>2</BaseAssetGUID><Values><Standard><GUID>3</GUID><Name>Grandchild Product</Name></Standard></Values></Asset>
  <Asset><BaseAssetGUID>999</BaseAssetGUID><Values><Standard><GUID>4</GUID><Name>Orphan Asset</Name></Standard></Values></Asset>
</Assets>"#;

const FAMILY_XML: &str = r#"<Assets>
  <Asset>
    <Template>Product</Template>
    <Values>
      <Standard><GUID>100</GUID><Name>Synthetic Product</Name><IconFilename>data/icons/product.png</IconFilename><InfoDescription>11742</InfoDescription><ID>ProductSynthetic</ID></Standard>
      <Product>
        <StorageLevel>Building</StorageLevel>
        <ProductCategory>11707</ProductCategory>
        <BasePrice>7</BasePrice>
        <CivLevel>2</CivLevel>
        <AssociatedRegion>Moderate;Colony01</AssociatedRegion>
        <PathLayer>Railway;Street</PathLayer>
        <IsAbstract>1</IsAbstract>
        <IsStrategicResource>0</IsStrategicResource>
        <IsWorkforce>0</IsWorkforce>
        <CanBeNegative>0</CanBeNegative>
        <DeltaOnly>0</DeltaOnly>
        <ProductColor>#FFAA00</ProductColor>
        <ProductionRegions>
          <Item><RegionType>Moderate</RegionType></Item>
          <Item><RegionType>Arctic</RegionType></Item>
        </ProductionRegions>
      </Product>
      <ExpeditionAttribute>
        <BaseMorale>5</BaseMorale>
        <ExpeditionAttributes>
          <Item><Attribute>Crafting</Attribute><Amount>20</Amount></Item>
          <Item><Attribute>Navigation</Attribute><Amount>10</Amount></Item>
        </ExpeditionAttributes>
        <ItemDifficulties>Easy;Average</ItemDifficulties>
        <ItemRegions>NorthernEurope</ItemRegions>
        <FluffText>11742</FluffText>
      </ExpeditionAttribute>
      <Custom><Thing>abc</Thing></Custom>
    </Values>
    <ExtraAssetChild>z</ExtraAssetChild>
  </Asset>
  <Asset>
    <Template>FarmBuilding</Template>
    <Values>
      <Standard><GUID>200</GUID><Name>Synthetic Farm</Name></Standard>
      <Building><BuildModeRandomRotation>90</BuildModeRandomRotation><AssociatedRegions>Moderate</AssociatedRegions><TerrainType>Coast</TerrainType></Building>
      <Cost><Costs>
        <Item><Ingredient>1010017</Ingredient><Amount>500</Amount></Item>
        <Item><Ingredient>1010196</Ingredient></Item>
      </Costs><InfluenceCostType>Farm</InfluenceCostType><InfluenceCostPoints>3</InfluenceCostPoints></Cost>
      <Maintenance><Maintenances>
        <Item><Product>1010017</Product><Amount>20</Amount><InactiveAmount>10</InactiveAmount></Item>
        <Item><Product>1010052</Product><Amount>20</Amount></Item>
      </Maintenances></Maintenance>
      <FactoryBase>
        <FactoryOutputs><Item><Product>1010192</Product><Amount>1</Amount><StorageAmount>2</StorageAmount></Item></FactoryOutputs>
        <CycleTime>60</CycleTime>
      </FactoryBase>
      <Factory7><NeededFertility>1010571</NeededFertility></Factory7>
      <Object><Variations><Item><Filename>data/graphics/buildings/farm.cfg</Filename></Item></Variations></Object>
      <SoundEmitter><ActiveSounds><Item><Sound>214800</Sound></Item></ActiveSounds></SoundEmitter>
    </Values>
  </Asset>
  <Asset>
    <Template>Farmfield</Template>
    <Values>
      <Standard><GUID>201</GUID><Name>Synthetic Field</Name></Standard>
      <Building><AssociatedRegions>Colony01</AssociatedRegions></Building>
      <FactoryBase>
        <FactoryOutputs><Item><Product>1010192</Product><Amount>1</Amount><StorageAmount>1</StorageAmount></Item></FactoryOutputs>
        <CycleTime>30</CycleTime>
      </FactoryBase>
      <Cost><Costs><Item><Ingredient>1010017</Ingredient><Amount>5</Amount></Item></Costs></Cost>
    </Values>
  </Asset>
  <Asset>
    <Template>FactoryBuilding7</Template>
    <Values>
      <Standard><GUID>300</GUID><Name>Synthetic Factory</Name></Standard>
      <Building><BuildModeRandomRotation>180</BuildModeRandomRotation><AssociatedRegions>Moderate</AssociatedRegions><TerrainType>Land</TerrainType></Building>
      <Cost><Costs><Item><Ingredient>1010017</Ingredient><Amount>1000</Amount></Item></Costs></Cost>
      <Maintenance><Maintenances>
        <Item><Product>1010017</Product><Amount>100</Amount></Item>
        <Item><Product>1010115</Product><Amount>25</Amount></Item>
      </Maintenances></Maintenance>
      <FactoryBase>
        <FactoryInputs>
          <Item><Product>1010219</Product><Amount>1</Amount><StorageAmount>4</StorageAmount></Item>
          <Item><Product>1010222</Product><Amount>1</Amount><StorageAmount>2</StorageAmount></Item>
        </FactoryInputs>
        <FactoryOutputs><Item><Product>1010223</Product><Amount>1</Amount><StorageAmount>1</StorageAmount></Item></FactoryOutputs>
        <CycleTime>120</CycleTime>
        <IsMainFactory>1</IsMainFactory>
      </FactoryBase>
      <Factory7><NeededFertility>120017</NeededFertility></Factory7>
      <Object><Variations><Item><Filename>data/graphics/buildings/factory.cfg</Filename></Item></Variations></Object>
    </Values>
  </Asset>
  <Asset>
    <Template>SlotFactoryBuilding7</Template>
    <Values>
      <Standard><GUID>400</GUID><Name>Synthetic Mine</Name></Standard>
      <Building><AssociatedRegions>Moderate</AssociatedRegions></Building>
      <Slot><SlotType>Iron</SlotType><WorkArea>1010543</WorkArea></Slot>
      <FactoryBase>
        <FactoryOutputs><Item><Product>1010227</Product><Amount>1</Amount><StorageAmount>8</StorageAmount></Item></FactoryOutputs>
        <CycleTime>15</CycleTime>
      </FactoryBase>
      <Maintenance><Maintenances><Item><Product>1010115</Product><Amount>50</Amount></Item></Maintenances></Maintenance>
      <Cost><Costs><Item><Ingredient>1010017</Ingredient><Amount>250</Amount></Item></Costs></Cost>
    </Values>
  </Asset>
  <Asset>
    <Template>HeavyFactoryBuilding</Template>
    <Values>
      <Standard><GUID>500</GUID><Name>Synthetic Heavy Factory</Name></Standard>
      <Building><AssociatedRegions>Moderate</AssociatedRegions></Building>
      <FactoryBase>
        <FactoryInputs>
          <Item><Product>1010219</Product><Amount>1</Amount><StorageAmount>4</StorageAmount></Item>
          <Item><Product>1010222</Product><Amount>1</Amount><StorageAmount>2</StorageAmount></Item>
        </FactoryInputs>
        <FactoryOutputs><Item><Product>1010223</Product><Amount>120</Amount><StorageAmount>1</StorageAmount></Item></FactoryOutputs>
        <CycleTime>120</CycleTime>
      </FactoryBase>
      <Maintenance><Maintenances><Item><Product>1010117</Product><Amount>250</Amount></Item></Maintenances></Maintenance>
      <Cost><Costs><Item><Ingredient>1010221</Ingredient><Amount>15</Amount></Item></Costs></Cost>
    </Values>
  </Asset>
  <Asset>
    <Template>GuildhouseItem</Template>
    <Values>
      <Standard><GUID>600</GUID><Name>Synthetic Specialist</Name><IconFilename>data/icons/specialist.png</IconFilename><InfoDescription>12587</InfoDescription></Standard>
      <Item><MaxStackSize>1</MaxStackSize><Rarity>Legendary</Rarity><ItemType>Specialist</ItemType><TradePrice>750000</TradePrice><Allocation>Guildhouse</Allocation><ItemSet>191117</ItemSet><ExclusiveGroup>190000</ExclusiveGroup><Flotsam>100554</Flotsam><HasAction>1</HasAction></Item>
      <ItemEffect><EffectTargets><Item><GUID>1010296</GUID></Item><Item><GUID>1010299</GUID></Item></EffectTargets></ItemEffect>
      <ItemAction><ItemAction>Buff</ItemAction><ActionTarget>2001744</ActionTarget><ItemTarget>TargetA</ItemTarget><ItemScope>ScopeA</ItemScope><ActiveBuff>123</ActiveBuff><Charges>3</Charges><ActionDuration>30</ActionDuration><ActionCooldown>2000</ActionCooldown><ActionDistance>10</ActionDistance><ActionDescription>19180</ActionDescription><IsDestroyedAfterCooldown>1</IsDestroyedAfterCooldown><CanEndItemAction>0</CanEndItemAction><StopMovementOnInteraction>1</StopMovementOnInteraction><RepairSpeed>15</RepairSpeed></ItemAction>
      <ExpeditionAttribute><BaseMorale>0</BaseMorale><ExpeditionAttributes><Item><Attribute>Crafting</Attribute><Amount>50</Amount></Item></ExpeditionAttributes><ItemDifficulties>Hard</ItemDifficulties><FluffText>12587</FluffText></ExpeditionAttribute>
      <FactoryUpgrade><ProductivityUpgrade><Value>50</Value><Percental>1</Percental></ProductivityUpgrade></FactoryUpgrade>
      <BuildingUpgrade><MaintenanceUpgrade><Value>-75</Value><Percental>1</Percental></MaintenanceUpgrade></BuildingUpgrade>
      <CultureUpgrade><AttractivenessUpgrade><Value>-50</Value></AttractivenessUpgrade></CultureUpgrade>
      <Locked />
    </Values>
  </Asset>
  <Asset>
    <Template>TownhallItem</Template>
    <Values>
      <Standard><GUID>601</GUID><Name>Synthetic Townhall Item</Name></Standard>
      <Item><MaxStackSize>1</MaxStackSize><Rarity>Rare</Rarity><ItemType>Specialist</ItemType><TradePrice>123000</TradePrice></Item>
      <ItemEffect><EffectTargets><Item><GUID>190762</GUID></Item></EffectTargets></ItemEffect>
      <ResidenceUpgrade><WorkforceModifierInPercent>15</WorkforceModifierInPercent></ResidenceUpgrade>
    </Values>
  </Asset>
  <Asset>
    <Template>CultureItem</Template>
    <Values>
      <Standard><GUID>602</GUID><Name>Synthetic Culture Item</Name></Standard>
      <Item><Rarity>Rare</Rarity><ItemSet>191117</ItemSet><TradePrice>65000</TradePrice></Item>
      <CultureUpgrade><AttractivenessUpgrade><Value>30</Value></AttractivenessUpgrade></CultureUpgrade>
      <Cost><Costs><Item><Ingredient>1010017</Ingredient><Amount>10</Amount></Item></Costs></Cost>
    </Values>
  </Asset>
  <Asset>
    <Template>HarborOfficeItem</Template>
    <Values>
      <Standard><GUID>603</GUID><Name>Synthetic Harbor Item</Name></Standard>
      <Item><MaxStackSize>1</MaxStackSize><Rarity>Legendary</Rarity><ItemType>Specialist</ItemType><TradePrice>990000</TradePrice></Item>
      <ShipyardUpgrade><ConstructionCostInPercent>-35</ConstructionCostInPercent></ShipyardUpgrade>
    </Values>
  </Asset>
  <Asset>
    <Template>QuestItem</Template>
    <Values>
      <Standard><GUID>604</GUID><Name>Synthetic Quest Item</Name></Standard>
      <Item><Flotsam>100554</Flotsam></Item>
      <ItemAction />
    </Values>
  </Asset>
  <Asset>
    <Template>VehicleItem</Template>
    <Values>
      <Standard><GUID>605</GUID><Name>Synthetic Vehicle Item</Name></Standard>
      <Item><MaxStackSize>1</MaxStackSize><Rarity>Rare</Rarity><TradePrice>87500</TradePrice></Item>
      <VehicleUpgrade><ForwardSpeedUpgrade><Value>-5</Value><Percental>1</Percental></ForwardSpeedUpgrade></VehicleUpgrade>
    </Values>
  </Asset>
  <Asset>
    <Template>FluffItem</Template>
    <Values>
      <Standard><GUID>606</GUID><Name>Synthetic Fluff Item</Name></Standard>
      <Item />
      <ExpeditionAttribute><BaseMorale>0</BaseMorale></ExpeditionAttribute>
    </Values>
  </Asset>
  <Asset>
    <Template>TradeShip</Template>
    <Values>
      <Standard><GUID>700</GUID><Name>Synthetic Trade Ship</Name><IconFilename>data/icons/ship.png</IconFilename><InfoDescription>1089</InfoDescription></Standard>
      <Object><Variations><Item><Filename>data/graphics/vehicle/trader/trader.cfg</Filename></Item></Variations></Object>
      <Mesh><MeshPlacement>Dynamic</MeshPlacement></Mesh>
      <Walking><ForwardSpeed>5.2</ForwardSpeed><Acceleration>0.5</Acceleration><Deceleration>1</Deceleration><TurnRadius>8</TurnRadius><TurnSpeed>20</TurnSpeed><TurnAroundRadius>8</TurnAroundRadius><TurnSpeedInPlace>20</TurnSpeedInPlace><ReservationLength>16</ReservationLength><ReservationWidth>6</ReservationWidth><LeaningMaxAngle>-10</LeaningMaxAngle><WindMinSlowdownFactor>1</WindMinSlowdownFactor><WindMaxSpeedupFactor>1</WindMaxSpeedupFactor><CargoFullFactor>0.8</CargoFullFactor><PathPlannerLayer>Water</PathPlannerLayer></Walking>
      <Attackable><MaximumHitPoints>5000</MaximumHitPoints><SelfHealPerHealTick>5</SelfHealPerHealTick><SelfHealPausedTimeIfAttacked>60000</SelfHealPausedTimeIfAttacked><HPBarOffset>4.5</HPBarOffset><AlertRange>150</AlertRange><ArmorType>Light</ArmorType></Attackable>
      <ItemContainer><SocketCount>3</SocketCount><SlotCount>6</SlotCount><SocketAllocation>Ship;SteamShip;Tradeship</SocketAllocation><StackLimit>100</StackLimit><FixedSlotContent>0</FixedSlotContent></ItemContainer>
      <ShipMaintenance><Maintenance>100</Maintenance></ShipMaintenance>
      <Cost><Costs><Item><Ingredient>1010218</Ingredient><Amount>20</Amount></Item><Item><Ingredient>1010224</Ingredient><Amount>20</Amount></Item></Costs><InfluenceCostType>TradeShip</InfluenceCostType><InfluenceCostPoints>12</InfluenceCostPoints></Cost>
      <ExpeditionAttribute><BaseMorale>70</BaseMorale></ExpeditionAttribute>
      <TradeRouteVehicle />
      <Stance />
    </Values>
  </Asset>
  <Asset>
    <Template>WarShip</Template>
    <Values>
      <Standard><GUID>800</GUID><Name>Synthetic War Ship</Name></Standard>
      <Object><Variations><Item><Filename>data/graphics/vehicle/frigate/frigate.cfg</Filename></Item></Variations></Object>
      <Walking><ForwardSpeed>5.2</ForwardSpeed></Walking>
      <Attackable><MaximumHitPoints>2000</MaximumHitPoints><SelfHealPerHealTick>1.389</SelfHealPerHealTick></Attackable>
      <Attacker><AttackRange>55</AttackRange><LineOfSightRange>100</LineOfSightRange><ReloadTime>50</ReloadTime><ProjectileAsset>102032</ProjectileAsset><ProjectileCount>14</ProjectileCount><BaseDamage>140</BaseDamage><AccuracyBase>3</AccuracyBase><AccuracyIncreaseOverDistance>90</AccuracyIncreaseOverDistance><AccuracySpeedDecay>20</AccuracySpeedDecay><TargetAngleVariation>50</TargetAngleVariation><FullVolleyTimeMin>0.4</FullVolleyTimeMin><FullVolleyTimeMax>1.2</FullVolleyTimeMax></Attacker>
      <ItemContainer><SocketCount>2</SocketCount><SlotCount>3</SlotCount></ItemContainer>
      <ShipMaintenance><Maintenance>100</Maintenance></ShipMaintenance>
      <Cost><Costs><Item><Ingredient>1010196</Ingredient><Amount>40</Amount></Item></Costs></Cost>
      <TradeRouteVehicle />
    </Values>
  </Asset>
  <Asset>
    <Template>WorldMapShip</Template>
    <Values>
      <Standard><GUID>900</GUID><Name>Synthetic World Map Ship</Name><ID>WorldMapSessionAsset</ID></Standard>
      <Object><Type>NotSerialized</Type></Object>
      <WorldMapSound><UIClickEvent>9818389</UIClickEvent></WorldMapSound>
    </Values>
  </Asset>
  <Asset>
    <Template>EventTradeShip</Template>
    <Values>
      <Standard><GUID>1000</GUID><Name>Synthetic Event Trader</Name></Standard>
      <ItemContainer><SocketCount>1</SocketCount><SlotCount>3</SlotCount></ItemContainer>
      <TradeRouteVehicle />
      <EventTrader />
      <Cost><Costs><Item><Ingredient>1010196</Ingredient><Amount>20</Amount></Item></Costs></Cost>
    </Values>
  </Asset>
  <Asset>
    <Template>PublicServiceBuilding</Template>
    <Values>
      <Standard><GUID>1100</GUID><Name>Synthetic Public Building</Name></Standard>
      <Building><BuildModeRandomRotation>90</BuildModeRandomRotation><AssociatedRegions>Moderate</AssociatedRegions></Building>
      <Cost><Costs><Item><Ingredient>1010017</Ingredient><Amount>50000</Amount></Item></Costs></Cost>
      <Maintenance><Maintenances><Item><Product>1010017</Product><Amount>350</Amount><InactiveAmount>175</InactiveAmount></Item></Maintenances></Maintenance>
      <PublicService><FullSatisfactionDistance>35</FullSatisfactionDistance><NoSatisfactionDistance>70</NoSatisfactionDistance><PublicServiceOutputs><Item><Product>1010355</Product></Item></PublicServiceOutputs></PublicService>
      <Object><Variations><Item><Filename>data/graphics/buildings/public/club.cfg</Filename></Item></Variations></Object>
    </Values>
  </Asset>
</Assets>"#;

const DIAGNOSTIC_XML: &str = r#"<Assets>
  <Asset>
    <Template>Product</Template>
    <Values><Standard><GUID>10</GUID><Name>Valid Product</Name></Standard><Product><BasePrice>5</BasePrice><CivLevel>1</CivLevel></Product></Values>
  </Asset>
  <Asset>
    <Values><Standard><Name>No Guid Or Template</Name></Standard></Values>
  </Asset>
  <Asset>
    <Template></Template>
    <Values><Standard><GUID></GUID><Name>   </Name></Standard></Values>
  </Asset>
  <Asset>
    <Template>Product</Template>
    <Values><Standard><GUID>12x</GUID><Name>Bad Guid</Name></Standard></Values>
  </Asset>
  <Asset>
    <Template>MysteryTemplate</Template>
    <Values><Standard><GUID>20</GUID><Name>Mystery Asset</Name></Standard><Custom><Thing>1</Thing></Custom></Values>
  </Asset>
  <Asset>
    <BaseAssetGUID>999</BaseAssetGUID>
    <Values><Standard><GUID>30</GUID><Name>Orphan Asset</Name></Standard></Values>
  </Asset>
  <Asset>
    <Template>Product</Template>
    <Values>
      <Standard><GUID>40</GUID><Name>Bad Numbers</Name></Standard>
      <Product><BasePrice>abc</BasePrice><CivLevel>2</CivLevel></Product>
      <ExpeditionAttribute><BaseMorale>many</BaseMorale></ExpeditionAttribute>
      <Cost><Costs><Item><Ingredient>1010017</Ingredient><Amount>5</Amount></Item><Item><Ingredient>1010196</Ingredient><Amount>oops</Amount></Item></Costs></Cost>
    </Values>
  </Asset>
  <Asset>
    <Template>Product</Template>
    <Values><Standard><GUID>50</GUID><Name>Duplicate A</Name></Standard></Values>
  </Asset>
  <Asset>
    <Template>Product</Template>
    <Values><Standard><GUID>50</GUID><Name>Duplicate B</Name></Standard></Values>
  </Asset>
  <Asset>
    <Template>FarmBuilding</Template>
    <Values>
      <Standard><GUID>60</GUID><Name>Wrong Region Farm</Name></Standard>
      <Building><AssociatedRegions>Colony01</AssociatedRegions></Building>
      <Maintenance><Maintenances><Item><Product>1010115</Product><Amount>20</Amount></Item></Maintenances></Maintenance>
    </Values>
  </Asset>
  <Asset>
    <Template>FarmBuilding</Template>
    <Values>
      <Standard><GUID>61</GUID><Name>Right Region Farm</Name></Standard>
      <Building><AssociatedRegions>Moderate;Colony01</AssociatedRegions></Building>
      <Maintenance><Maintenances><Item><Product>1010115</Product><Amount>20</Amount></Item></Maintenances></Maintenance>
    </Values>
  </Asset>
  <Asset>
    <Template>FarmBuilding</Template>
    <Values>
      <Standard><GUID>62</GUID><Name>Regionless Farm</Name></Standard>
      <Maintenance><Maintenances><Item><Product>1010115</Product><Amount>20</Amount></Item></Maintenances></Maintenance>
    </Values>
  </Asset>
  <Asset>
    <Template>FactoryBuilding7</Template>
    <Values>
      <Standard><GUID>63</GUID><Name>Arctic Factory</Name></Standard>
      <Building><AssociatedRegions>Arctic</AssociatedRegions></Building>
      <Maintenance><Maintenances><Item><Product>1010017</Product><Amount>20</Amount></Item></Maintenances></Maintenance>
    </Values>
  </Asset>
  <Asset>
    <Template>PublicServiceBuilding</Template>
    <Values>
      <Standard><GUID>64</GUID><Name>Public Colony</Name></Standard>
      <Building><AssociatedRegions>Colony01</AssociatedRegions></Building>
      <Maintenance><Maintenances><Item><Product>1010115</Product><Amount>20</Amount></Item></Maintenances></Maintenance>
    </Values>
  </Asset>
  <Asset>
    <Template>Product</Template>
    <Values><Standard><GUID>70</GUID><Name>Empty Numeric</Name></Standard><Product><BasePrice /></Product></Values>
  </Asset>
  <Asset />
</Assets>"#;

// ---------------------------------------------------------------------------
// Real retail sample helpers
// ---------------------------------------------------------------------------

struct Retail {
    document: Document,
    catalog: AssetCatalog,
}

static RETAIL: OnceLock<Option<Retail>> = OnceLock::new();

fn retail_assets_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/retail-sample2/data/config/export/main/asset/assets.xml")
}

fn retail() -> Option<&'static Retail> {
    RETAIL
        .get_or_init(|| {
            let path = retail_assets_path();
            if !path.is_file() {
                eprintln!(
                    "skipping real retail asset tests: {} is absent",
                    path.display()
                );
                return None;
            }
            let bytes = fs::read(&path).expect("read retail assets.xml");
            let document = Document::parse_bytes(&bytes).expect("parse retail assets.xml");
            let catalog = build_catalog_from_document(&document);
            Some(Retail { document, catalog })
        })
        .as_ref()
}

fn retail_view<'a>(retail: &'a Retail, guid: &str) -> AssetView<'a> {
    AssetView::for_guid(&retail.document, Some(&retail.catalog), guid)
        .unwrap_or_else(|error| panic!("retail GUID {guid}: {error}"))
}

fn retail_projection(retail: &Retail, guid: &str) -> AssetProjection {
    retail_view(retail, guid).project()
}
