//! Tests for the Item / Ship / Public editor backend port.
//!
//! Synthetic fixtures cover every field group, the fixed AutoIt defects and
//! the cross-asset plan builders.  The real-data test reads the live retail
//! extraction (`target/retail-live/data/config/export/main/asset/assets.xml`)
//! and skips gracefully when it is not present: it round-trips all 2,805
//! handled assets byte-for-byte and then exercises every editor on real
//! assets (with line references to the defects documented in
//! `editors_objects.rs`).

use std::collections::BTreeMap;
use std::path::PathBuf;

use modtool_core::asset_xml::{Document, NodeId};
use modtool_features::editors_objects::*;

// ---------------------------------------------------------------------------
// Test helpers
// ---------------------------------------------------------------------------

fn parse(xml: &str) -> Document {
    Document::parse(xml).expect("synthetic fixture parses")
}

fn root(doc: &Document) -> NodeId {
    doc.root_element().expect("root element")
}

fn asset(doc: &Document, guid: &str) -> NodeId {
    find_asset(doc, guid).unwrap_or_else(|| panic!("asset {guid} present"))
}

fn text_at(doc: &Document, node: NodeId, path: &[&str]) -> Option<String> {
    doc.path_text(node, path)
        .map(|value| value.trim().to_string())
}

fn descendants_with_text(doc: &Document, node: NodeId, name: &str, value: &str) -> usize {
    doc.descendants_named(node, name)
        .filter(|id| {
            doc.text_content(*id)
                .map(|t| t.trim() == value)
                .unwrap_or(false)
        })
        .count()
}

fn retail_assets_path() -> Option<PathBuf> {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let candidates = [
        std::env::var_os("MODTOOL_ASSETS_XML")
            .map(PathBuf::from)
            .unwrap_or_default(),
        manifest.join("../../target/retail-live/data/config/export/main/asset/assets.xml"),
        PathBuf::from("target/retail-live/data/config/export/main/asset/assets.xml"),
        manifest.join("../../target/retail-sample2/data/config/export/main/asset/assets.xml"),
        PathBuf::from("target/retail-sample2/data/config/export/main/asset/assets.xml"),
    ];
    candidates.into_iter().find(|path| path.exists())
}

fn bundled_item_dict_path() -> Option<PathBuf> {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let candidates = [
        manifest.join("../../ModTool_5.5/ModTool/res/item_dict.txt"),
        PathBuf::from("ModTool_5.5/ModTool/res/item_dict.txt"),
        manifest.join("../../ModTool_5.5/ModTool_5.5/ModTool/res/item_dict.txt"),
    ];
    candidates.into_iter().find(|path| path.exists())
}

// ---------------------------------------------------------------------------
// Synthetic fixtures
// ---------------------------------------------------------------------------

const ITEM_FIXTURE: &str = r#"<Asset>
  <Template>GuildhouseItem</Template>
  <Values>
    <Standard>
      <GUID>1900000001</GUID>
      <Name>Test Item</Name>
      <IconFilename>data/ui/icon_test.png</IconFilename>
      <InfoDescription>900001</InfoDescription>
    </Standard>
    <Item>
      <Allocation>Guildhouse</Allocation>
      <MaxStackSize>5</MaxStackSize>
      <Rarity>Uncommon</Rarity>
      <ItemType>Specialist</ItemType>
      <TradePrice>1234</TradePrice>
      <ReapplyEffects>SomeDlc</ReapplyEffects>
    </Item>
    <FactoryUpgrade>
      <ProductivityUpgrade><Value>25</Value><Percental>1</Percental></ProductivityUpgrade>
      <ReplaceInputs><Item><OldInput>111</OldInput><NewInput>222</NewInput></Item></ReplaceInputs>
      <InputAmountUpgrade><Item><Product>333</Product><Amount>-1</Amount></Item></InputAmountUpgrade>
      <AdditionalOutput><Item><Product>444</Product><AdditionalOutputCycle>4</AdditionalOutputCycle><Amount>1</Amount></Item></AdditionalOutput>
      <NeededAreaPercentUpgrade><Value>-10</Value></NeededAreaPercentUpgrade>
      <AddedFertility>555</AddedFertility>
    </FactoryUpgrade>
    <ItemEffect>
      <EffectTargets><Item><GUID>777</GUID></Item></EffectTargets>
      <BuildingDecoration>888</BuildingDecoration>
    </ItemEffect>
    <ItemAction>
      <ActionTarget>12</ActionTarget>
      <ActionDuration>2000</ActionDuration>
      <ActionCooldown>10000</ActionCooldown>
      <ActionScope>Target</ActionScope>
      <Charges>3</Charges>
      <IsDestroyedAfterCooldown>1</IsDestroyedAfterCooldown>
      <StopMovementOnInteraction>0</StopMovementOnInteraction>
      <ActiveBuff>99</ActiveBuff>
    </ItemAction>
    <ExpeditionAttribute>
      <BaseMorale>10</BaseMorale>
      <ExpeditionAttributes>
        <Item><Attribute>Might</Attribute><Amount>20</Amount></Item>
        <Item><Attribute>Navigation</Attribute></Item>
      </ExpeditionAttributes>
      <ItemDifficulties>Easy;Average</ItemDifficulties>
      <FluffText>900001</FluffText>
    </ExpeditionAttribute>
    <ResidenceUpgrade>
      <AdditionalHappiness>10</AdditionalHappiness>
      <NeedProvideNeedUpgrade>
        <Item><ProvidedNeed>101</ProvidedNeed><SubstituteNeed>102</SubstituteNeed></Item>
        <Item><ProvidedNeed>103</ProvidedNeed><SubstituteNeed>104</SubstituteNeed></Item>
      </NeedProvideNeedUpgrade>
      <GoodConsumptionUpgrade><Item><ProvidedNeed>105</ProvidedNeed><AmountInPercent>25</AmountInPercent></Item></GoodConsumptionUpgrade>
    </ResidenceUpgrade>
    <PopulationUpgrade>
      <ResidentsUpgrade><Value>10</Value><Percental>1</Percental></ResidentsUpgrade>
      <StressUpgrade><Value>-35</Value><Percental>1</Percental></StressUpgrade>
      <InputBenefitModifier>
        <Item><Product>201</Product><AdditionalSupply>2</AdditionalSupply></Item>
        <Item><Product>202</Product><AdditionalMoney>3</AdditionalMoney></Item>
      </InputBenefitModifier>
    </PopulationUpgrade>
    <CraftableItem><CraftingCosts><Item><Product>301</Product><Amount>5</Amount></Item></CraftingCosts></CraftableItem>
    <TradeShipUpgrade>
      <ActiveTradePriceInPercent>85</ActiveTradePriceInPercent>
      <LoadingSpeedUpgrade><Value>15</Value><Percental>1</Percental></LoadingSpeedUpgrade>
    </TradeShipUpgrade>
    <VehicleUpgrade><MaintainanceUpgrade><Value>-40</Value><Percental>1</Percental></MaintainanceUpgrade></VehicleUpgrade>
    <AttackerUpgrade>
      <UseProjectile>111134</UseProjectile>
      <DamageFactor><SailShip><Factor>1.1</Factor></SailShip><SteamShip><Factor>1.5</Factor></SteamShip></DamageFactor>
      <AccuracyUpgrade><Value>-20</Value></AccuracyUpgrade>
      <AttackRangeUpgrade><Value>10</Value><Percental>1</Percental></AttackRangeUpgrade>
      <LineOfSightRangeUpgrade><Value>30</Value><Percental>1</Percental></LineOfSightRangeUpgrade>
      <BaseDamageUpgrade><Value>50</Value><Percental>1</Percental></BaseDamageUpgrade>
    </AttackerUpgrade>
    <AttackableUpgrade>
      <SelfHealPausedTimeIfAttackedUpgrade><Value>-100</Value><Percental>1</Percental></SelfHealPausedTimeIfAttackedUpgrade>
      <MaxHitpointsUpgrade><Value>1000</Value></MaxHitpointsUpgrade>
      <SelfHealUpgrade><Value>100</Value><Percental>1</Percental></SelfHealUpgrade>
      <DamageReceiveFactor><Normal><Factor>0.8</Factor></Normal></DamageReceiveFactor>
    </AttackableUpgrade>
    <BuildingUpgrade>
      <MaintenanceUpgrade><Value>-10</Value><Percental>1</Percental></MaintenanceUpgrade>
      <ResolverUnitCountUpgrade><Value>1</Value></ResolverUnitCountUpgrade>
      <ResolverUnitDecreaseUpgrade><Value>-5</Value><Percental>1</Percental></ResolverUnitDecreaseUpgrade>
      <ReplacingWorkforce>123</ReplacingWorkforce>
      <WorkforceAmountUpgrade><Value>-40</Value><Percental>1</Percental></WorkforceAmountUpgrade>
      <PublicServiceFullSatisfactionDistance><Value>12</Value><Percental>1</Percental></PublicServiceFullSatisfactionDistance>
      <PublicServiceNoSatisfactionDistance><Value>12</Value><Percental>1</Percental></PublicServiceNoSatisfactionDistance>
    </BuildingUpgrade>
    <ModuleOwnerUpgrade><ModuleLimitPercent>-10</ModuleLimitPercent></ModuleOwnerUpgrade>
    <InfluenceSourceUpgrade><InfluenceAmounUpgrade><Value>5</Value></InfluenceAmounUpgrade></InfluenceSourceUpgrade>
    <PowerplantUpgrade><IndustrializationRangeUpgrade><Value>10</Value><Percental>1</Percental></IndustrializationRangeUpgrade></PowerplantUpgrade>
    <CultureUpgrade><AttractivenessUpgrade><Value>8</Value></AttractivenessUpgrade></CultureUpgrade>
    <VisitorHarborUpgrade><SpawnProbabilityFactor><Value>100</Value><Percental>1</Percental></SpawnProbabilityFactor></VisitorHarborUpgrade>
    <KontorUpgrade><HappinessIgnoresMorale>1</HappinessIgnoresMorale><BlockBuyShare>1</BlockBuyShare></KontorUpgrade>
    <RepairCraneUpgrade>
      <HealRadiusUpgrade><Value>25</Value><Percental>1</Percental></HealRadiusUpgrade>
      <HealPerMinuteUpgrade><Value>-10</Value><Percental>1</Percental></HealPerMinuteUpgrade>
      <HealBuildingsPerMinuteUpgrade><Value>-10</Value><Percental>1</Percental></HealBuildingsPerMinuteUpgrade>
    </RepairCraneUpgrade>
    <IndustrializableUpgrade><ProvideIndustrialization>1</ProvideIndustrialization></IndustrializableUpgrade>
    <ItemContainerUpgrade><SocketCountUpgrade><Value>1</Value></SocketCountUpgrade></ItemContainerUpgrade>
    <HeaterUpgrade><HeatRangeUpgrade><Value>20</Value><Percental>1</Percental></HeatRangeUpgrade></HeaterUpgrade>
    <IrrigationUpgrade><PipeCapacityUpgrade><Value>20</Value></PipeCapacityUpgrade></IrrigationUpgrade>
    <PierUpgrade><PierSpeedUpgrade><Value>100</Value><Percental>1</Percental></PierSpeedUpgrade></PierUpgrade>
    <ShipyardUpgrade><AddAssemblyOptions><Item><NewOption>100438</NewOption></Item><Item><NewOption>100437</NewOption></Item></AddAssemblyOptions></ShipyardUpgrade>
    <IncidentInfluencerUpgrade>
      <RiotInfluenceUpgrade><Value>-5</Value><Percental>1</Percental></RiotInfluenceUpgrade>
      <SpecialUnitHappinessThresholdUpgrade><Value>-10</Value></SpecialUnitHappinessThresholdUpgrade>
    </IncidentInfluencerUpgrade>
    <IncidentInfectableUpgrade>
      <IncidentFireIncreaseUpgrade><Value>15</Value></IncidentFireIncreaseUpgrade>
      <IncidentExplosionIncreaseUpgrade><Value>-4</Value></IncidentExplosionIncreaseUpgrade>
    </IncidentInfectableUpgrade>
    <PassiveTradeGoodGenUpgrade><GenProbability>10</GenProbability><GenPool>190802</GenPool></PassiveTradeGoodGenUpgrade>
    <DivingBellUpgrade><RarityWeightUpgrade><Rare><AdditionalWeight>5</AdditionalWeight></Rare></RarityWeightUpgrade></DivingBellUpgrade>
  </Values>
</Asset>"#;

const ITEM_SPECIAL_FIXTURE: &str = r#"<Asset>
  <Template>ItemSpecialAction</Template>
  <Values>
    <Standard><GUID>1900000002</GUID><Name>Dynamite</Name><InfoDescription>900002</InfoDescription></Standard>
    <Item><Allocation>Ship</Allocation><MaxStackSize>5</MaxStackSize><Rarity>Uncommon</Rarity><TradePrice>5000</TradePrice></Item>
    <ItemEffect />
    <ItemAction>
      <ActionTarget>2001747</ActionTarget>
      <ActionDistance>40</ActionDistance>
      <ActionCooldown>10000</ActionCooldown>
      <ActionDuration>2000</ActionDuration>
      <CanEndItemAction>0</CanEndItemAction>
      <StopMovementOnInteraction>0</StopMovementOnInteraction>
    </ItemAction>
    <ExpeditionAttribute><BaseMorale>10</BaseMorale><ItemDifficulties>Easy</ItemDifficulties></ExpeditionAttribute>
  </Values>
</Asset>"#;

const VEHICLE_FIXTURE: &str = r#"<Asset>
  <Template>TradeShip</Template>
  <Values>
    <Standard><GUID>1900000010</GUID><Name>Test Schooner</Name><IconFilename>data/ui/icon_ship.png</IconFilename><InfoDescription>900010</InfoDescription></Standard>
    <Object>
      <Variations><Item><Filename>data/graphics/vehicle/test/test.cfg</Filename></Item></Variations>
      <Skins>
        <DefaultSkinName>100438</DefaultSkinName>
        <DefaultSkinCategoryName>7312</DefaultSkinCategoryName>
        <SkinList><Item><SkinAssetGuid>133393</SkinAssetGuid></Item></SkinList>
      </Skins>
    </Object>
    <Mesh><MeshPlacement>OnWaterSlope</MeshPlacement></Mesh>
    <Selection><Selectable>1</Selectable><MultiSelectable>1</MultiSelectable><GUIType>Vehicle</GUIType></Selection>
    <Walking>
      <ForwardSpeed>4.4</ForwardSpeed>
      <Acceleration>2</Acceleration>
      <TurnRadius>4</TurnRadius>
      <TurnSpeed>75</TurnSpeed>
      <LeaningMaxAngle>-35</LeaningMaxAngle>
      <WindMinSlowdownFactor>0.5</WindMinSlowdownFactor>
      <WindMaxSpeedupFactor>1.8</WindMaxSpeedupFactor>
      <CargoFullFactor>0.8</CargoFullFactor>
    </Walking>
    <ItemContainer><SocketCount>1</SocketCount><SlotCount>2</SlotCount></ItemContainer>
    <Attackable><MaximumHitPoints>1000</MaximumHitPoints><AlertRange>150</AlertRange><SelfHealPausedTimeIfAttacked>60000</SelfHealPausedTimeIfAttacked></Attackable>
    <Attacker><BaseDamage>175</BaseDamage><ReloadTime>40</ReloadTime><AttackRange>55</AttackRange><ProjectileAsset>11478</ProjectileAsset></Attacker>
    <Cost>
      <Costs>
        <Item><VectorElement><InheritedIndex>0</InheritedIndex></VectorElement><Amount>25</Amount></Item>
        <Item><Ingredient>1010196</Ingredient><Amount>20</Amount></Item>
      </Costs>
      <InfluenceCostType>TradeShip</InfluenceCostType>
      <InfluenceCostPoints>2</InfluenceCostPoints>
    </Cost>
    <Craftable><CraftingTime>180000</CraftingTime></Craftable>
    <TradeRouteVehicle />
    <Locked />
    <ExpeditionAttribute>
      <BaseMorale>10</BaseMorale>
      <ExpeditionAttributes>
        <Item><Attribute>Might</Attribute></Item>
        <Item><Attribute>Navigation</Attribute><Amount>20</Amount></Item>
        <Item><Attribute>PerkTradeShip</Attribute><Amount>1</Amount></Item>
      </ExpeditionAttributes>
      <ItemDifficulties>Easy</ItemDifficulties>
      <FluffText>900010</FluffText>
    </ExpeditionAttribute>
    <ShipMaintenance><Maintenance>15</Maintenance></ShipMaintenance>
    <BuildPermit />
  </Values>
</Asset>"#;

const PUBLIC_WAREHOUSE_FIXTURE: &str = r#"<Asset>
  <Template>HarborWarehouseStrategic</Template>
  <Values>
    <Standard><GUID>1900000020</GUID><Name>Test Warehouse</Name><IconFilename>data/ui/icon_wh.png</IconFilename><InfoDescription>900020</InfoDescription></Standard>
    <Building><BuildingType>Logistic</BuildingType><AssociatedRegions>Moderate</AssociatedRegions></Building>
    <Blocking><HasBuildingBaseTiles>1</HasBuildingBaseTiles></Blocking>
    <Cost>
      <Costs>
        <Item><Ingredient>1010017</Ingredient><Amount>2500</Amount></Item>
        <Item><VectorElement><InheritedIndex>1</InheritedIndex></VectorElement><Amount>10</Amount></Item>
        <Item><Ingredient>1010205</Ingredient></Item>
      </Costs>
      <InfluenceCostType>Logistic</InfluenceCostType>
      <InfluenceCostPoints>3</InfluenceCostPoints>
    </Cost>
    <Maintenance><Maintenances><Item><Product>1010017</Product><Amount>20</Amount><InactiveAmount>20</InactiveAmount></Item></Maintenances></Maintenance>
    <Warehouse><WarehouseStorage><StorageMax>500</StorageMax></WarehouseStorage></Warehouse>
    <LogisticNode />
    <Upgradable />
  </Values>
</Asset>"#;

const PUBLIC_GUILDHOUSE_FIXTURE: &str = r#"<Asset>
  <Template>Guildhouse</Template>
  <Values>
    <Standard><GUID>1900000021</GUID><Name>Trade Union</Name><InfoDescription>900021</InfoDescription></Standard>
    <Building><AssociatedRegions>Moderate</AssociatedRegions></Building>
    <Cost><Costs><Item><Ingredient>1010017</Ingredient><Amount>2500</Amount></Item></Costs><InfluenceCostPoints>2</InfluenceCostPoints></Cost>
    <Maintenance><Maintenances><Item><Product>1010017</Product><Amount>50</Amount><InactiveAmount>25</InactiveAmount></Item></Maintenances></Maintenance>
    <ItemContainer><SocketScopeRadius>15</SocketScopeRadius><UnsocketSound>247106</UnsocketSound></ItemContainer>
    <IncidentInfluencer />
  </Values>
</Asset>"#;

const PUBLIC_CITY_FIXTURE: &str = r#"<Asset>
  <Template>CityInstitutionBuildingHeated</Template>
  <Values>
    <Standard><GUID>1900000022</GUID><Name>Test Fire Station</Name><InfoDescription>900022</InfoDescription></Standard>
    <Building><AssociatedRegions>Arctic</AssociatedRegions></Building>
    <IncidentResolver>
      <ResolverUnit>114895</ResolverUnit>
      <SpecialUnit>114896</SpecialUnit>
      <ResolvableIncidents>Riot</ResolvableIncidents>
      <DuringConstructionText>116231</DuringConstructionText>
      <DuringIncidentHeadlineIcon>116232</DuringIncidentHeadlineIcon>
    </IncidentResolver>
    <IncidentInfluencer><Influence><Riot><Influence>-7</Influence><Distance>15</Distance></Riot></Influence></IncidentInfluencer>
  </Values>
</Asset>"#;

const PUBLIC_SHIPYARD_FIXTURE: &str = r#"<Asset>
  <Template>Monument_with_Shipyard</Template>
  <Values>
    <Standard><GUID>1900000023</GUID><Name>Test Shipyard</Name><InfoDescription>900023</InfoDescription></Standard>
    <Building><TerrainType>Water_Including_Coast</TerrainType><AssociatedRegions>Moderate</AssociatedRegions></Building>
    <Blocking><GroundDecalAsset>100446</GroundDecalAsset><GroundDecalInvisible>101008</GroundDecalInvisible><GroundDecalAssetExtra>100691</GroundDecalAssetExtra><HasBuildingBaseTiles>1</HasBuildingBaseTiles></Blocking>
    <Shipyard><AssemblyOptions><Item><Vehicle>100438</Vehicle></Item><Item><Vehicle>100437</Vehicle></Item></AssemblyOptions></Shipyard>
    <Industrializable><MandatoryIndustrialization>1</MandatoryIndustrialization></Industrializable>
  </Values>
</Asset>"#;

const PUBLIC_WORKFORCE_FIXTURE: &str = r#"<Asset>
  <Template>WorkforceConnector</Template>
  <Values>
    <Standard><GUID>1900000024</GUID><Name>Commuter Pier</Name><InfoDescription>900024</InfoDescription></Standard>
    <Building />
  </Values>
</Asset>"#;

const WORLD_MAP_SHIP_FIXTURE: &str = r#"<Asset>
  <Template>WorldMapShip</Template>
  <Values>
    <Standard><GUID>1900000011</GUID><Name>Map Ship</Name><InfoDescription>900011</InfoDescription></Standard>
    <Mesh><ObjectPosition>Dynamic</ObjectPosition><MeshPlacement>Default</MeshPlacement></Mesh>
    <Selection><GUIType>Vehicle</GUIType></Selection>
  </Values>
</Asset>"#;

// ---------------------------------------------------------------------------
// Pure helper tests
// ---------------------------------------------------------------------------

#[test]
fn clean_string_matches_autoit_rules() {
    // Table + lower-case + non-alphanumeric -> '_' (44131–44168).
    assert_eq!(clean_string("My Item: Test/Name", 1), "my_item_test_name");
    assert_eq!(clean_string("Größe & Co", 1), "groesse___co");
    assert_eq!(clean_string("A|B?C\\D<E>F=G", 1), "abcdefg");
    assert_eq!(clean_string("a.b,c@d", 1), "a_bc_d");
    assert_eq!(clean_string("ÄÖÜäöüßé", 1), "aeoeueaeoeuesse");
    // LOW=2: generic replacements + .xml removal + umlauts, no lower-case/sanitise.
    // The `.xml` removal is also dead here because '.' was already mapped to
    // '_' by the unconditional replacement table.
    assert_eq!(clean_string("A/B.xml", 2), "A-B_xml");
    assert_eq!(clean_string("Äpfel", 2), "Aepfel");
    // LOW=0: only generic replacements.
    assert_eq!(clean_string("A/B", 0), "A-B");
    assert_eq!(clean_string("A B", 0), "A B");
    // `.xml` removal in LOW=1 is dead in the original because '.' was
    // already mapped to '_'; the port reproduces that.
    assert_eq!(clean_string("x.xml", 1), "x_xml");
    assert_eq!(
        mod_icon_filename("My Item"),
        "data/modgraphics/icons/icon_my_item.png"
    );
    assert_eq!(cleaned_asset_name("My Item"), "my_item");
}

#[test]
fn numeric_and_time_helpers() {
    assert_eq!(autoit_int("  -12x"), -12);
    assert_eq!(autoit_int("3.9"), 3);
    assert_eq!(autoit_int(""), 0);
    assert_eq!(autoit_int("abc"), 0);
    assert_eq!(format_autoit_number(10.0), "10");
    assert_eq!(format_autoit_number(-7.5), "-7.5");
    // SECTOMIN / MINTOSEC (69376–69390).
    assert_eq!(ms_to_minutes_seconds("2000").as_deref(), Some("0:02"));
    assert_eq!(ms_to_minutes_seconds("90000").as_deref(), Some("1:30"));
    assert_eq!(ms_to_minutes_seconds("0"), None);
    assert_eq!(ms_to_minutes_seconds("999"), None);
    assert_eq!(minutes_seconds_to_ms("1:30"), Some(90000));
    assert_eq!(minutes_seconds_to_ms("0:02"), Some(2000));
    assert_eq!(minutes_seconds_to_ms("2"), Some(120000));
    assert_eq!(minutes_seconds_to_ms(""), None);
    assert_eq!(minutes_seconds_to_ms("0:00"), None);
    assert_eq!(minutes_seconds_to_ms("0:05"), Some(5000));
    // AutoIt's separator set includes ':', '.', ' ', '-', ',', ';'.
    assert_eq!(minutes_seconds_to_ms("1;05"), Some(65000));
}

#[test]
fn item_handle_calc_matches_source() {
    // ITEMHANDLECALC (66764–66790).
    assert_eq!(item_handle_calc(1, "10", "100", 2), "20");
    assert_eq!(item_handle_calc(2, "10", "100", 2), "10");
    assert_eq!(item_handle_calc(0, "10", "100", 2), "10");
    assert_eq!(item_handle_calc(1, "10", "100", 0), "0");
    assert_eq!(item_handle_calc(1, "0", "100", 2), "0");
    // No zero division: base 0 returns 0.
    assert_eq!(item_handle_calc(1, "10", "0", 2), "0");
}

#[test]
fn object_pickers_model_by_ref_results() {
    // GETOBJECTPERCENT (55646–55711) / GETOBJECTREPLACE (55712–55785).
    let p = ObjectPercent::new("120020", "50", true);
    assert_eq!(p.confirm().unwrap().percent, "50");
    assert!(ObjectPercent::new("", "5", false).confirm().is_none());
    let mut craft = CraftableCost::default();
    p.apply_to_craft_row(&mut craft);
    assert_eq!(craft.product.as_deref(), Some("120020"));
    assert_eq!(craft.amount.as_deref(), Some("50"));
    let mut need = GoodConsumption::default();
    p.apply_to_good_consumption_row(&mut need);
    assert_eq!(need.provided_need.as_deref(), Some("120020"));
    assert_eq!(need.amount_in_percent.as_deref(), Some("50"));

    let r = ObjectReplace::new("100", "200");
    assert_eq!(r.to_semicolon_string(), "100;200");
    assert_eq!(ObjectReplace::parse("100;200"), Some(r.clone()));
    assert_eq!(ObjectReplace::parse("100"), None);
    assert!(ObjectReplace::new("", "200").confirm().is_none());
    let mut replace = ReplaceInput::default();
    r.apply_to_replace_input(&mut replace);
    assert_eq!(replace.old_input.as_deref(), Some("100"));
    assert_eq!(replace.new_input.as_deref(), Some("200"));
}

#[test]
fn semicolon_origin_and_passive_rows() {
    let names = |g: &str| Some(format!("name-{g}"));
    let templates = |g: &str| {
        if g == "190802" {
            Some("RewardItemPool".to_string())
        } else {
            None
        }
    };
    let rows = parse_semicolon_rows("A->1;B->2;190802", false, true, &templates, &names);
    assert_eq!(rows.rows.len(), 3);
    assert_eq!(rows.rows[0].columns, vec!["A", "1"]);
    assert_eq!(rows.rows[1].columns, vec!["B", "2"]);
    // Bare GUID gets TEXTFORID fallback, reward pool gets |50 (49358–49360).
    assert_eq!(rows.rows[2].columns, vec!["name-190802", "190802", "50"]);
    // Non-raw mode (`SCOLONSTRINGTOLISTVIEW(..., 0, 0)`): name|GUID|50.
    let target = parse_target_rows("Some object->190802;Other->123", &templates, &names);
    assert_eq!(target.rows[0].columns, vec!["name-190802", "190802", "50"]);
    assert_eq!(target.rows[1].columns, vec!["name-123", "123"]);
    // GETUSAGELISTS weight suffix `#25` and `].xml` stripping.
    let origin_rows = parse_origin_rows("Pool->190802#25].xml;Research->123536;77;Named->abc|50");
    assert_eq!(origin_rows.len(), 4);
    assert_eq!(origin_rows[0].list_type, "190802");
    assert_eq!(origin_rows[0].weight.as_deref(), Some("25"));
    assert_eq!(origin_rows[1].list_type, "123536");
    assert_eq!(origin_rows[2].list_type, "77");
    assert_eq!(origin_rows[3].weight.as_deref(), Some("50"));

    let passive = passive_trade_rows("120020;120021;", &names);
    assert_eq!(passive.len(), 2);
    assert_eq!(passive[0].name, "name-120020");
    assert_eq!(passive[1].guid, "120021");
}

#[test]
fn item_dict_parser_reads_real_and_synthetic() {
    let synthetic = "header->00010#Upgrades\npercent->//FactoryUpgrade/ProductivityUpgrade/Value#Productivity\nno arrow line\nplain->value\n";
    let dict = parse_item_dict(synthetic);
    assert_eq!(
        dict.get("header->00010").map(String::as_str),
        Some("Upgrades")
    );
    assert_eq!(
        dict.get("percent->//FactoryUpgrade/ProductivityUpgrade/Value")
            .map(String::as_str),
        Some("Productivity")
    );
    assert_eq!(
        dict.get("plain->value").map(String::as_str),
        Some("plain->value")
    );
    assert!(!dict.contains_key("no arrow line"));

    // Bundled real dictionary (read-only, optional).
    let Some(path) = bundled_item_dict_path() else {
        return;
    };
    let text = std::fs::read_to_string(path).expect("item_dict readable");
    let dict = parse_item_dict(&text);
    assert!(dict.len() > 20);
    assert_eq!(
        dict.get("percent->//FactoryUpgrade/ProductivityUpgrade/Value")
            .map(String::as_str),
        Some("Productivity")
    );
    assert_eq!(
        dict.get("header->00010").map(String::as_str),
        Some("Upgrades")
    );
}

#[test]
fn expedition_selection_and_display() {
    // SETEXPEDITION (49320–49334).
    let mut reverse = BTreeMap::new();
    reverse.insert("display-perk".to_string(), "PerkMale".to_string());
    let selected = resolve_expedition_selection("display-perk", &reverse).unwrap();
    assert_eq!(selected.attribute, "PerkMale");
    assert_eq!(selected.amount, "1");
    let selected = resolve_expedition_selection("Might", &reverse).unwrap();
    assert_eq!(selected.attribute, "Might");
    assert_eq!(selected.amount, "15");
    assert!(resolve_expedition_selection("", &reverse).is_none());

    // XMLREADEXPEDITION display mapping (61463–61467).
    let fields = ExpeditionFields {
        attributes: vec![
            ExpeditionAttribute {
                attribute: Some("Might".into()),
                amount: Some("20".into()),
            },
            ExpeditionAttribute {
                attribute: Some("UnknownAttr".into()),
                amount: None,
            },
        ],
        ..ExpeditionFields::default()
    };
    let display = fields.display_attributes(|key| (key == "Might").then(|| "Might".to_string()));
    assert_eq!(display[0], ("Might".to_string(), "20".to_string()));
    assert_eq!(display[1], ("<<UnknownAttr>>".to_string(), String::new()));
    let slots = fields.six_slots();
    assert_eq!(slots.len(), 6);
    assert!(slots[2].is_none());
}

#[test]
fn dlc_dependency_paths() {
    assert_eq!(
        dlc_dependency_from_path(r"data\dlc03\graphics\x.cfg").as_deref(),
        Some("dlc03")
    );
    assert_eq!(
        dlc_dependency_from_path("data/cdlc04/graphics/x.cfg").as_deref(),
        Some("cdlc04")
    );
    assert_eq!(dlc_dependency_from_path("data/graphics/x.cfg"), None);
    assert_eq!(
        dlc_dependency_from_paths(["data/graphics/x.cfg", "data/dlc11/y"]).as_deref(),
        Some("dlc11")
    );
    let all = dlc_dependencies_from_paths(["data/dlc03/a", "data/cdlc04/b", "data/x"]);
    assert_eq!(all.len(), 2);
    assert!(all.contains("dlc03") && all.contains("cdlc04"));
}

#[test]
fn shipyard_grid_move_replace_and_list() {
    // Real Shipyard 1010520 shape (also covered by the retail test).
    let doc = parse(PUBLIC_SHIPYARD_FIXTURE);
    let ed = PublicEditor::load(&doc, "1900000023").unwrap();
    let yard = ed.model.shipyard.clone().unwrap();
    assert_eq!(yard.yard_guid.as_deref(), Some("1900000023"));
    assert_eq!(yard.vehicles, vec!["100438", "100437"]);
    let grid = yard.grid(0, BASE_GUID_LOWEST);
    assert_eq!(grid.len(), 9);
    assert_eq!(grid[0].as_ref().unwrap().vehicle_guid, "100438");
    assert!(!grid[0].as_ref().unwrap().is_mod);
    assert!(grid[2].is_none() && grid[8].is_none());
    let grid_page = yard.grid(1, BASE_GUID_LOWEST);
    assert_eq!(grid_page[0].as_ref().unwrap().vehicle_guid, "100437");

    // First vehicle moves before the second.
    let mv = yard.reposition_modops("100438", "").unwrap();
    assert_eq!(mv.requests.len(), 3);
    assert_eq!(mv.requests[0].op_type, "add");
    assert_eq!(mv.requests[1].op_type, "remove");
    assert_eq!(mv.requests[2].op_type, "addprevsibling");
    assert_eq!(
        mv.requests[2].path,
        "/Values/Shipyard/AssemblyOptions/Item[Vehicle='100437']"
    );
    assert_eq!(mv.yard_data, "1900000023;100438;0;100437;");
    // Last vehicle moves after the previous one.
    let mv_last = yard.reposition_modops("100437", "").unwrap();
    assert_eq!(mv_last.requests[2].op_type, "addnextsibling");
    assert_eq!(
        mv_last.requests[2].path,
        "/Values/Shipyard/AssemblyOptions/Item[Vehicle='100438']"
    );
    assert_eq!(mv_last.yard_data, "1900000023;100437;0;100438;");
    // Not in yard is reported instead of being silently ignored.
    assert!(matches!(
        yard.reposition_modops("999", ""),
        Err(ShipyardError::NotInYard(_))
    ));
    // One-vehicle yard: the legacy code indexed past the array end; no-op.
    let mut one = yard.clone();
    one.vehicles = vec!["100438".into()];
    let single = one.reposition_modops("100438", "").unwrap();
    assert!(single.requests.is_empty());
    assert_eq!(single.yard_data, "1900000023;100438;");
    // SAVESHIPYARDS emits one replace.
    let replace = yard.replace_modops().unwrap();
    assert_eq!(replace.len(), 1);
    assert_eq!(replace[0].op_type, "replace");
    assert_eq!(replace[0].path, "/Values/Shipyard/AssemblyOptions");
    assert_eq!(
        replace[0].payload,
        "<AssemblyOptions><Item><Vehicle>100438</Vehicle></Item><Item><Vehicle>100437</Vehicle></Item></AssemblyOptions>"
    );
    // Mod GUID background marker in SHIPYARDDRAW.
    let mut mod_yard = yard.clone();
    mod_yard.vehicles = vec!["1400000001".into()];
    assert!(
        mod_yard.grid(0, BASE_GUID_LOWEST)[0]
            .as_ref()
            .unwrap()
            .is_mod
    );

    // LISTSHIPYARDMODS (73503–73532).
    let mods = list_shipyard_mods(&[
        ("1010520".into(), "Shipyard".into()),
        ("1".into(), "Warehouse".into()),
        ("42".into(), "Shipyard".into()),
    ]);
    assert_eq!(mods.len(), SHIPYARD_MOD_IDS.len() + 2);
    assert_eq!(mods[0], "1010520");
    assert_eq!(mods[SHIPYARD_MOD_IDS.len()], "1010520");
    assert_eq!(mods[SHIPYARD_MOD_IDS.len() + 1], "42");
}

#[test]
fn global_trade_settings_and_auto_cargo() {
    let defaults = GlobalTradeSettings::defaults();
    assert_eq!(defaults.max_good_transfer_amount_normal, "50");
    assert_eq!(defaults.max_trade_actions_per_station_normal, "8");
    assert_eq!(defaults.max_good_transfer_amount_oil, "400");
    assert_eq!(defaults.max_trade_actions_per_station_oil, "1");
    assert_eq!(defaults.max_good_transfer_amount_charter, "40");
    assert_eq!(defaults.harbour_range, "28");
    assert_eq!(defaults.trader_reroll_interval, "300000");
    assert_eq!(defaults.trader_reroll_cost_base, "5000");
    assert_eq!(defaults.trader_reroll_cost_increase, "5000");
    assert_eq!(defaults, GlobalTradeSettings::default());
    assert_eq!(defaults.auto_cargo_stack_limit(None), "50");
    assert_eq!(defaults.auto_cargo_stack_limit(Some("0")), "50");
    assert_eq!(defaults.auto_cargo_stack_limit(Some("1010566")), "400");

    // UPDATEAUTOCARGO on a vehicle model with/without fixed cargo.
    let mut doc = parse(VEHICLE_FIXTURE);
    let mut ed = VehicleEditor::load(&doc, "1900000010").unwrap();
    assert_eq!(ed.model.stack_limit.as_deref(), Some("50"));
    let update = ed.update_auto_cargo(true, &defaults);
    assert!(update.adjusted);
    assert_eq!(update.stack_limit.as_deref(), Some("50"));
    ed.model.fixed_slot_content = Some("1010566".into());
    let update = ed.update_auto_cargo(true, &defaults);
    assert_eq!(update.stack_limit.as_deref(), Some("400"));
    assert_eq!(ed.model.stack_limit.as_deref(), Some("400"));
    let before = doc.to_string();
    let rep = ed.save(&mut doc, &VehicleSaveOptions::default()).unwrap();
    assert!(rep.changed);
    assert_ne!(before, doc.to_string());
    assert_eq!(
        text_at(&doc, root(&doc), &["Values", "ItemContainer", "StackLimit"]).as_deref(),
        Some("400")
    );
    assert_eq!(
        text_at(
            &doc,
            root(&doc),
            &["Values", "ItemContainer", "FixedSlotContent"]
        )
        .as_deref(),
        Some("1010566")
    );
    // Auto cargo off: no adjustment.
    let no_update = ed.update_auto_cargo(false, &defaults);
    assert!(!no_update.adjusted);
}

#[test]
fn item_origin_effect_list_and_reward_pool_plans() {
    // SAVEITEM origin ModOps (57159–57207).
    let mut model = ItemModel::new_item("GuildhouseItem", "1400000001", true);
    model.origins = vec![
        OriginRow {
            name: None,
            list_type: "190802".into(),
            weight: Some("50".into()),
        },
        OriginRow {
            name: None,
            list_type: "123536".into(),
            weight: None,
        },
        OriginRow {
            name: None,
            list_type: "120303".into(),
            weight: None,
        },
        OriginRow {
            name: None,
            list_type: "77".into(),
            weight: None,
        },
    ];
    model.crafting_costs = vec![CraftableCost {
        product: Some("1010196".into()),
        amount: Some("5".into()),
    }];
    model.nate_trelawney = true;
    let own = KnownOrigins::default();
    let ops = item_origin_modops(&model, &own);
    assert_eq!(ops.len(), 3, "{ops:?}");
    assert_eq!(ops[0].op_type, "add");
    assert_eq!(ops[0].guid, "190802");
    assert_eq!(ops[0].path, "/Values/RewardPool/ItemsPool");
    assert_eq!(
        ops[0].payload,
        "<Item><ItemLink>1400000001</ItemLink><Weight>50</Weight></Item>"
    );
    assert_eq!(ops[1].guid, "123536,120303");
    assert_eq!(ops[1].path, "/Values/AssetPool/AssetList");
    assert_eq!(ops[1].payload, "<Item><Asset>1400000001</Asset></Item>");
    assert_eq!(ops[2].guid, "77");
    assert_eq!(
        ops[2].path,
        "/Values/ItemCrafter/CraftableItemsInRegion/Moderate/CraftableItems"
    );
    assert_eq!(ops[2].payload, "<Item><Item>1400000001</Item></Item>");
    // What the game already contains is not added a second time; a changed
    // weight is replaced.
    let mut known = KnownOrigins {
        rows: vec![model.origins[0].clone()],
        trelawney: true,
        arctic: false,
    };
    let ops = item_origin_modops(&model, &known);
    assert_eq!(ops.len(), 1, "{ops:?}");
    assert_eq!(ops[0].guid, "123536,120303");
    known.rows[0].weight = Some("15".into());
    let ops = item_origin_modops(&model, &known);
    assert_eq!(ops[0].op_type, "replace");
    assert_eq!(
        ops[0].path,
        "/Values/RewardPool/ItemsPool/Item[ItemLink='1400000001']/Weight"
    );
    assert_eq!(ops[0].payload, "<Weight>50</Weight>");
    // Without crafting costs the NATE ModOps are not emitted (57192–57207).
    model.crafting_costs.clear();
    let ops = item_origin_modops(&model, &own);
    assert!(ops.iter().all(|op| op.guid != "77"));

    // EFFECTLISTTOARRAY (68054–68122).
    let asset_doc = effect_list_asset("1400000002", "My List", &["1".into(), "2".into()]).unwrap();
    let s = asset_doc.to_string();
    assert!(s.contains("<Template>ItemEffectTargetPool</Template>"));
    assert!(s.contains("<GUID>1400000002</GUID>"));
    assert!(s.contains("<Name>my_list</Name>"));
    assert!(s.contains(
        "<IconFilename>data/ui/2kimages/main/icons/icon_arrowpoint_right.png</IconFilename>"
    ));
    assert!(s.contains("<Item><GUID>1</GUID></Item><Item><GUID>2</GUID></Item>"));
    let modop = effect_list_modop("1400000002", &["1".into()]);
    assert_eq!(modop.op_type, "AddNextSibling");
    assert_eq!(modop.guid, "6000018");

    // RewardPool builder (57138–57156).
    let items = vec![
        RewardPoolItem {
            item_link: Some("1010192".into()),
            min_amount: Some("5".into()),
            max_amount: Some("5".into()),
            weight: Some("25".into()),
        },
        RewardPoolItem {
            item_link: Some("1010194".into()),
            min_amount: None,
            max_amount: None,
            weight: None,
        },
    ];
    let pool = reward_pool_asset("190802", &items).unwrap();
    let s = pool.to_string();
    assert!(s.contains("<Template>RewardPool</Template>"));
    assert!(s.contains("<Weight>25</Weight>"));
    // A missing weight gets Int(100 / count) = 50.
    assert!(s.contains("<Weight>50</Weight>"));
    assert!(s.contains("<MinAmount>5</MinAmount><MaxAmount>5</MaxAmount>"));
    assert!(s.contains("<GenerateUniqueRewards>0</GenerateUniqueRewards>"));
}

#[test]
fn public_build_menu_helpers() {
    let rows = vec![
        PublicBuildMenuRow {
            menu_guid: "25000189".into(),
            position_guid: "1000178".into(),
            mode: MenuMode::Before,
            emergency_position: 1,
        },
        PublicBuildMenuRow {
            menu_guid: "25000190".into(),
            position_guid: "1000178".into(),
            mode: MenuMode::After,
            emergency_position: 2,
        },
        PublicBuildMenuRow {
            menu_guid: "25000191".into(),
            position_guid: "1000178".into(),
            mode: MenuMode::Replace,
            emergency_position: 1,
        },
    ];
    let out = render_public_build_menu(&rows, "1400000001", 5);
    assert_eq!(out.rows_written, 3);
    assert!(out.xml.contains(
        "Type=\"addPrevSibling\" GUID='25000189' Path=\"/Values/ConstructionCategory/BuildingList/Item[Building='1000178' or (position()=1 and (not(../Item[Building='1000178']))))]\""
    ), "{}", out.xml);
    // Comment only on the before-insert branch (54570 vs 54578).
    assert_eq!(out.xml.matches("<!-- Build Menu -->").count(), 1);
    assert!(out.xml.contains(
        "Type=\"addNextSibling\" GUID='25000190' Path=\"/Values/ConstructionCategory/BuildingList/Item[Building='1000178' or (position()=2 and (not(../Item[Building='1000178']))))]\""
    ));
    assert!(out.xml.contains("<!-- replace building:"));
    assert!(out.xml.contains("<Building>1000178</Building>"));
    assert!(
        out.menu_string.starts_with(
            "prev;25000189;1000178;5;next;25000190;1000178;5;replace;25000191;1000178;5"
        )
    );
    // A replace row targeting the object itself emits nothing (54588).
    let self_row = vec![PublicBuildMenuRow::for_building("25000189", "1400000001")];
    let out_self = render_public_build_menu(&self_row, "1400000001", 1);
    assert_eq!(out_self.rows_written, 0);
    assert!(out_self.xml.is_empty());
    assert!(out_self.menu_string.is_empty());

    // SETBUILDMENUENTRIES / SETBUILDMENUPOS (60595–60638).
    let mut rows_mut = rows.clone();
    let ui = apply_build_menu_mode(&mut rows_mut, MenuMode::Replace, AppMode::Public).unwrap();
    assert_eq!(ui.label, "replace");
    assert_eq!(ui.check_state, CheckState::Indeterminate);
    assert_eq!(ui.icon, "bt_menu_replace.bmp");
    assert!(rows_mut.iter().all(|row| row.mode == MenuMode::Replace));
    assert!(apply_build_menu_mode(&mut rows_mut, MenuMode::Before, AppMode::Item).is_none());
    assert_eq!(
        build_menu_position_ui(AppMode::Public, MenuMode::After)
            .unwrap()
            .check_state,
        CheckState::Checked
    );
    assert_eq!(
        build_menu_position_ui(AppMode::Public, MenuMode::Before)
            .unwrap()
            .icon,
        "bt_menu_prev.bmp"
    );
    assert!(build_menu_position_ui(AppMode::Ship, MenuMode::Before).is_none());
    assert_eq!(MenuMode::from_flag(0), MenuMode::Before);
    assert_eq!(MenuMode::from_flag(1), MenuMode::After);
    assert_eq!(MenuMode::from_flag(2), MenuMode::Replace);
    assert_eq!(MenuMode::Replace.flag(), 2);
    assert!(build_menu_entries_enabled(AppMode::Factory));
    assert!(build_menu_entries_enabled(AppMode::Farm));
    assert!(!build_menu_entries_enabled(AppMode::Product));

    // LOADPUBLICXML rows from MENUSUSING (60321–60332).
    let built = build_menu_rows_from_menus(&["25000189".into(), "25000190".into()], "1400000001");
    assert_eq!(built.len(), 2);
    assert_eq!(built[0].position_guid, "1400000001");
    assert_eq!(built[0].mode, MenuMode::Replace);
    assert_eq!(built[0].emergency_position, 1);
}

#[test]
fn public_family_ui_profile_and_reset_helpers() {
    // Family classification (consistent load/save/UI; defect 47).
    assert_eq!(PublicFamily::of("Warehouse"), PublicFamily::Warehouse);
    assert_eq!(
        PublicFamily::of("HarborWarehouse7"),
        PublicFamily::Warehouse
    );
    assert_eq!(
        PublicFamily::of("HarborWarehouseStrategic"),
        PublicFamily::Warehouse
    );
    assert_eq!(PublicFamily::of("HarborDepot"), PublicFamily::Warehouse);
    assert_eq!(
        PublicFamily::of("DocklandStorageModule"),
        PublicFamily::Warehouse
    );
    assert_eq!(
        PublicFamily::of("HarborLandingStage7"),
        PublicFamily::LandingPier
    );
    assert_eq!(
        PublicFamily::of("HarborLandingStage7_BuildPermit"),
        PublicFamily::LandingPier
    );
    assert_eq!(
        PublicFamily::of("DocklandPierModule"),
        PublicFamily::LandingPier
    );
    assert_eq!(PublicFamily::of("CultureBuilding"), PublicFamily::Culture);
    assert_eq!(
        PublicFamily::of("CultureBuildingColony"),
        PublicFamily::Culture
    );
    assert_eq!(
        PublicFamily::of("CityInstitutionBuilding"),
        PublicFamily::CityInstitution
    );
    assert_eq!(
        PublicFamily::of("CityInstitutionBuildingAdvanced"),
        PublicFamily::CityInstitution
    );
    assert_eq!(
        PublicFamily::of("CityInstitutionBuildingHeated"),
        PublicFamily::CityInstitution
    );
    assert_eq!(
        PublicFamily::of("CityInstitutionBuilding_Africa"),
        PublicFamily::CityInstitution
    );
    assert_eq!(
        PublicFamily::of("PowerplantBuilding"),
        PublicFamily::Powerplant
    );
    assert_eq!(
        PublicFamily::of("Heater_Arctic"),
        PublicFamily::HeaterArctic
    );
    assert_eq!(
        PublicFamily::of("PublicServiceBuilding"),
        PublicFamily::PublicService
    );
    assert_eq!(
        PublicFamily::of("PublicServiceBuildingWithBus"),
        PublicFamily::PublicService
    );
    assert_eq!(PublicFamily::of("Market"), PublicFamily::Market);
    assert_eq!(PublicFamily::of("Guildhouse"), PublicFamily::GuildhouseLike);
    assert_eq!(
        PublicFamily::of("HarborOffice"),
        PublicFamily::GuildhouseLike
    );
    assert_eq!(
        PublicFamily::of("DocklandMain"),
        PublicFamily::GuildhouseLike
    );
    assert_eq!(PublicFamily::of("Shipyard"), PublicFamily::Shipyard);
    assert_eq!(
        PublicFamily::of("Monument_with_Shipyard"),
        PublicFamily::Shipyard
    );
    assert_eq!(PublicFamily::of("WorkforceConnector"), PublicFamily::Other);
    assert!(PublicFamily::Warehouse.is_warehouse_family());
    assert!(PublicFamily::LandingPier.is_warehouse_family());
    assert!(!PublicFamily::Shipyard.is_warehouse_family());

    // UPDATEPUBLICGUI profile (59997–60208).
    let ui = PublicUiProfile::for_template("Warehouse");
    assert_eq!(ui.family, PublicFamily::Warehouse);
    assert_eq!(ui.label_warehouse1, "Storage bonus");
    assert_eq!(ui.label_warehouse2, "Processing queue");
    assert!(ui.show_warehouse1 && ui.show_warehouse2 && ui.show_culture);
    assert!(ui.warehouse2_enabled);
    let ui = PublicUiProfile::for_template("HarborDepot");
    assert!(!ui.warehouse2_enabled);
    assert_eq!(ui.label_warehouse1, "Storage bonus");
    let ui = PublicUiProfile::for_template("DocklandStorageModule");
    assert!(!ui.warehouse2_enabled);
    let ui = PublicUiProfile::for_template("HarborLandingStage7");
    assert_eq!(ui.family, PublicFamily::LandingPier);
    assert_eq!(ui.label_warehouse1, "Loading speed");
    assert_eq!(ui.label_warehouse2, "Piers");
    let ui = PublicUiProfile::for_template("Guildhouse");
    assert_eq!(ui.label_full_satisfaction, "Item effect range");
    assert_eq!(ui.label_no_satisfaction, "Socket count (max. 4)");
    assert_eq!(ui.label_warehouse3, "Allow overlapping");
    assert!(ui.show_warehouse3_checkbox);
    let ui = PublicUiProfile::for_template("CultureBuilding");
    assert_eq!(ui.effects_label, "Modules");
    assert_eq!(ui.label_full_satisfaction, "Module build radius");
    let ui = PublicUiProfile::for_template("CityInstitutionBuildingAdvanced");
    assert_eq!(ui.family, PublicFamily::CityInstitution);
    assert!(ui.show_resolver && ui.show_service_slots);
    assert_eq!(ui.effects_label, "Effect");
    let ui = PublicUiProfile::for_template("PowerplantBuilding");
    assert!(ui.show_output_power && ui.show_input1 && ui.show_storage1 && ui.show_output);
    assert_eq!(ui.effects_label, "Inputs");
    let ui = PublicUiProfile::for_template("PublicServiceBuildingWithBus");
    assert_eq!(ui.effects_label, "Effect");
    assert_eq!(ui.label_full_satisfaction, "Full satisfaction range");
    let ui = PublicUiProfile::for_template("Heater_Arctic");
    assert_eq!(ui.label_full_satisfaction, "Heat range");
    assert!(ui.show_input1 && ui.show_output);
    let ui = PublicUiProfile::for_template("Shipyard");
    assert!(ui.show_assembly);
    let ui = PublicUiProfile::for_template("ResearchCenter");
    assert!(ui.hide_effect_list);

    // RESETPUBLICSETTINGS (59119–59156) / ENABLEPUBLICRANGE (60576–60594).
    let reset = PublicSettingsReset::defaults();
    assert_eq!(reset.guildhouse.range, "15");
    assert_eq!(reset.guildhouse.scope, "Radius");
    assert_eq!(reset.guildhouse.overlap, "Guildhouse");
    assert_eq!(reset.townhall.range, "20");
    assert_eq!(reset.harbor_office.range, "20");
    assert_eq!(reset.dockland.range, "30");
    assert_eq!(reset.dockland.overlap, "HarborOffice");
    assert!(reset.guildhouse.visible);
    assert!(!reset.townhall.visible);
    assert!(!reset.harbor_office.visible);
    assert!(!reset.dockland.visible);
    assert_eq!(reset.selected_tab, "Guildhouse");
    assert!(reset.range_enabled(&reset.guildhouse));
    assert!(range_enabled_for_scope("Radius"));
    assert!(!range_enabled_for_scope("Area"));
    assert!(!range_enabled_for_scope("Local"));
}

#[test]
fn region_and_terrain_helpers() {
    let flags = RegionFlags::from_legacy("Moderate;Colony01;Arctic");
    assert!(flags.moderate && flags.colony01 && flags.arctic && !flags.africa);
    assert_eq!(flags.to_legacy(), "Moderate;Colony01;Arctic");
    assert_eq!(RegionFlags::default().to_legacy(), "");
    assert_eq!(
        object_region("Heater_Arctic", None),
        RegionFlags {
            arctic: true,
            ..Default::default()
        }
    );
    assert!(object_region("Warehouse", Some("Africa")).africa);
    assert_eq!(
        object_region("Market", Some("Moderate;Colony01")).to_legacy(),
        "Moderate;Colony01"
    );

    assert_eq!(TerrainType::from_xml("Coast"), TerrainType::Coast);
    assert_eq!(
        TerrainType::from_xml("Water_Excluding_Coast"),
        TerrainType::WaterExcludingCoast
    );
    assert_eq!(
        TerrainType::from_xml("Water_Including_Coast"),
        TerrainType::WaterIncludingCoast
    );
    assert_eq!(
        TerrainType::from_xml("something else"),
        TerrainType::Terrain
    );
    assert_eq!(TerrainType::Coast.as_xml(), "Coast");
    assert_eq!(TerrainType::Coast.combo_index(), 1);
    assert_eq!(
        TerrainType::from_combo_index(3),
        TerrainType::WaterIncludingCoast
    );
    assert_eq!(TerrainType::from_combo_index(9), TerrainType::Terrain);
    assert!(TerrainType::Coast.is_water());
    assert!(!TerrainType::Terrain.is_water());
}

#[test]
fn public_settings_and_effect_forward_plans() {
    let mut model = zero_public("Guildhouse", "1010516");
    model.full_satisfaction_distance = Some("30".into());
    let ops = effect_forward_modops(&model);
    assert_eq!(ops.len(), 2);
    assert_eq!(ops[0].op_type, "remove");
    assert_eq!(ops[0].path, "/Values/EffectForward/ForwardEffectRange");
    assert!(ops[0].guid.starts_with("249965,269198,"));
    assert_eq!(ops[1].op_type, "add");
    assert_eq!(ops[1].path, "/Values/EffectForward");
    assert_eq!(
        ops[1].payload,
        "<ForwardEffectRange>30</ForwardEffectRange>"
    );
    // Other GUID groups.
    let mut harbor = zero_public("HarborOffice", "100586");
    harbor.full_satisfaction_distance = Some("22".into());
    let ops = effect_forward_modops(&harbor);
    assert_eq!(ops[0].guid, "269217,269218,269219,269220");
    let mut dockland = zero_public("DocklandMain", "601470");
    dockland.full_satisfaction_distance = Some("18".into());
    assert_eq!(
        effect_forward_modops(&dockland)[0].guid,
        "279226,279227,279228,279229"
    );
    assert!(effect_forward_modops(&zero_public("Guildhouse", "1")).is_empty());

    // WorkforceConnector (60989–61016).
    let mut connector = zero_public("WorkforceConnector", "101642");
    connector.region = RegionFlags {
        colony01: true,
        arctic: true,
        ..Default::default()
    };
    let mo = workforce_connector_modop(&connector);
    assert_eq!(mo.op_type, "add");
    assert_eq!(mo.guid, "501065");
    assert_eq!(
        mo.path,
        "/Values/ObjectmenuCommuterHarbourScene/WorkforceToRegion"
    );
    assert_eq!(
        mo.payload,
        "<Colony01><WorkforceList><Item><Workforce>1010366</Workforce></Item><Item><Workforce>1010367</Workforce></Item></WorkforceList></Colony01><Arctic><WorkforceList><Item><Workforce>112653</Workforce></Item><Item><Workforce>112654</Workforce></Item></WorkforceList></Arctic>"
    );
    connector.region = RegionFlags {
        africa: true,
        ..Default::default()
    };
    let mo = workforce_connector_modop(&connector);
    assert!(mo.payload.contains("<Africa><WorkforceList>"));
    assert!(mo.payload.contains("<Workforce>114340</Workforce>"));
    assert!(mo.payload.contains("<Workforce>114341</Workforce>"));
    // ModOp rendering (quotes/casing preserved).
    let rendered = ModOpRequest::new(
        "addprevsibling",
        "1010520",
        "/Values/Shipyard/AssemblyOptions/Item[Vehicle='100438']",
        "<Item><Vehicle>100439</Vehicle></Item>",
    )
    .to_xml();
    assert_eq!(
        rendered,
        "<ModOp Type=\"addprevsibling\" GUID=\"1010520\" Path=\"/Values/Shipyard/AssemblyOptions/Item[Vehicle='100438']\"><Item><Vehicle>100439</Vehicle></Item></ModOp>"
    );
    let remove = ModOpRequest::new("remove", "1", "/x", "");
    assert_eq!(
        remove.to_xml(),
        "<ModOp Type=\"remove\" GUID=\"1\" Path=\"/x\" />"
    );
}

// ---------------------------------------------------------------------------
// Synthetic Item editor tests
// ---------------------------------------------------------------------------

#[test]
fn synthetic_item_roundtrip_and_field_edits() {
    let mut doc = parse(ITEM_FIXTURE);
    let original = doc.to_string();
    let mut ed = ItemEditor::load(&doc, "1900000001").unwrap();
    assert!(!ed.is_dirty());
    let m = &ed.model;
    assert_eq!(m.item.max_stack_size.as_deref(), Some("5"));
    assert_eq!(m.item.rarity.as_deref(), Some("Uncommon"));
    assert_eq!(m.item.allocation.as_deref(), Some("Guildhouse"));
    assert_eq!(m.factory.productivity.as_deref(), Some("25"));
    assert_eq!(m.factory.replace_inputs.len(), 1);
    assert_eq!(
        m.factory.replace_inputs[0].old_input.as_deref(),
        Some("111")
    );
    assert_eq!(m.factory.input_amounts[0].product.as_deref(), Some("333"));
    assert_eq!(m.factory.additional_outputs.len(), 1);
    assert_eq!(
        m.factory.additional_outputs[0]
            .additional_output_cycle
            .as_deref(),
        Some("4")
    );
    assert_eq!(m.factory.needed_area_percent.as_deref(), Some("-10"));
    assert_eq!(m.factory.added_fertility.as_deref(), Some("555"));
    assert_eq!(m.item_effect.targets, vec!["777"]);
    assert_eq!(m.expedition.base_morale.as_deref(), Some("10"));
    assert_eq!(m.expedition.attributes.len(), 2);
    assert_eq!(
        m.expedition.attributes[1].attribute.as_deref(),
        Some("Navigation")
    );
    assert_eq!(m.expedition.attributes[1].amount, None);
    assert_eq!(
        m.expedition.item_difficulties.as_deref(),
        Some("Easy;Average")
    );
    assert_eq!(m.expedition.fluff_text.as_deref(), Some("900001"));
    assert_eq!(m.residence.need_provides.len(), 2);
    assert_eq!(m.residence.good_consumptions.len(), 1);
    assert_eq!(m.population.residents_upgrade.as_deref(), Some("10"));
    assert_eq!(m.population.stress_upgrade.as_deref(), Some("-35"));
    assert_eq!(m.population.input_benefits.len(), 2);
    assert_eq!(
        m.population.input_benefits[1].additional_money.as_deref(),
        Some("3")
    );
    assert_eq!(m.crafting_costs.len(), 1);
    // Display value = XML - 100 (85 -> -15).
    assert_eq!(
        m.trade_ship.active_trade_price_in_percent.as_deref(),
        Some("-15")
    );
    assert_eq!(m.vehicle.maintainance.as_deref(), Some("-40"));
    assert!(m.attacker.flamethrower);
    assert_eq!(m.attacker.damage_steam_ship.as_deref(), Some("1.5"));
    assert!(m.attackable.active_healing);
    assert_eq!(m.attackable.resist_ships.as_deref(), Some("0.8"));
    assert_eq!(m.building.replacing_workforce.as_deref(), Some("123"));
    assert_eq!(m.module_limit_percent.as_deref(), Some("-10"));
    assert_eq!(m.influence_amount.as_deref(), Some("5"));
    assert_eq!(m.powerplant_industrialization_range.as_deref(), Some("10"));
    assert_eq!(m.attractiveness.as_deref(), Some("8"));
    assert_eq!(m.visitor_harbor_spawn_probability.as_deref(), Some("100"));
    assert!(m.kontor.happiness_ignores_morale && m.kontor.block_buy_share);
    assert!(!m.kontor.block_hostile_takeover);
    assert_eq!(m.repair_crane.heal_radius.as_deref(), Some("25"));
    assert!(m.provide_industrialization);
    assert!(m.socket_count_upgrade);
    assert_eq!(m.heater_range.as_deref(), Some("20"));
    assert_eq!(m.irrigation_pipe_capacity.as_deref(), Some("20"));
    assert_eq!(m.pier_speed.as_deref(), Some("100"));
    assert_eq!(m.shipyard_assembly_options, vec!["100438", "100437"]);
    // Incident scaling when Percental != 1 (49989–50055).
    assert_eq!(m.incident_influencer.riot.as_deref(), Some("-5"));
    assert_eq!(
        m.incident_influencer
            .special_unit_happiness_threshold
            .as_deref(),
        Some("-10")
    );
    assert_eq!(m.incident_infectable.fire.as_deref(), Some("150"));
    assert_eq!(m.incident_infectable.explosion.as_deref(), Some("-40"));
    // Passive trade with a pool attached.
    assert_eq!(
        m.passive_trade.as_ref().unwrap().probability.as_deref(),
        Some("10")
    );
    assert_eq!(
        m.passive_trade.as_ref().unwrap().gen_pool.as_deref(),
        Some("190802")
    );
    assert!(!ed.nate_controls_enabled());
    ed.model.nate_arctic = true;
    assert!(ed.nate_controls_enabled());
    ed.model.nate_arctic = false;

    // Unchanged save is byte-identical.
    let rep = ed.save(&mut doc, &ItemSaveOptions::default()).unwrap();
    assert!(!rep.changed);
    assert_eq!(original, doc.to_string());
    assert!(!ed.is_dirty());

    // ---- Edit a broad selection of fields ----
    ed.model.standard.name = Some("Renamed Item".into());
    ed.model.item.trade_price = Some("2000".into());
    ed.model.item.rarity = Some("Legendary".into());
    ed.model.factory.productivity = Some("50".into());
    ed.model.factory.replace_inputs.push(ReplaceInput {
        old_input: Some("111".into()),
        new_input: Some("333".into()),
    });
    ed.model.factory.input_amounts[0].amount = Some("-2".into());
    ed.model.factory.additional_outputs.push(AdditionalOutput {
        product: Some("445".into()),
        force_same_as_factory_output: false,
        additional_output_cycle: Some("6".into()),
        amount: Some("2".into()),
    });
    ed.model.factory.needed_area_percent = Some("-20".into());
    ed.model.factory.added_fertility = None;
    ed.model.item_effect.targets = vec!["778".into(), "779".into()];
    ed.model.expedition.base_morale = Some("15".into());
    ed.model.residence.additional_happiness = Some("20".into());
    ed.model.population.stress_upgrade = Some("-50".into());
    ed.model.population.input_benefits[0].additional_supply = Some("9".into());
    ed.model.crafting_costs.push(CraftableCost {
        product: Some("302".into()),
        amount: Some("7".into()),
    });
    ed.model.trade_ship.active_trade_price_in_percent = Some("0".into());
    ed.model.attacker.damage_steam_ship = Some("2".into());
    ed.model.attacker.line_of_sight_range = Some("35".into());
    ed.model.attackable.max_hitpoints = Some("1500".into());
    let rep = ed.save(&mut doc, &ItemSaveOptions::default()).unwrap();
    assert!(rep.changed);
    let after = doc.to_string();
    // A new name does not change the icon by itself.
    assert!(after.contains("<Name>renamed_item</Name>"), "{after}");
    assert!(after.contains("<IconFilename>data/ui/icon_test.png</IconFilename>"));
    assert!(after.contains("<TradePrice>2000</TradePrice>"));
    assert!(after.contains("<Rarity>Legendary</Rarity>"));
    // Factory upgrade.
    assert!(after.contains(
        "<ProductivityUpgrade><Value>50</Value><Percental>1</Percental></ProductivityUpgrade>"
    ));
    assert!(after.contains("<OldInput>111</OldInput><NewInput>333</NewInput>"));
    assert!(after.contains("<Amount>-2</Amount>"));
    assert!(after.contains("<Product>445</Product>"));
    assert!(
        after.contains("<NeededAreaPercentUpgrade><Value>-20</Value></NeededAreaPercentUpgrade>")
    );
    assert!(!after.contains("<AddedFertility>"));
    // Effect targets rebuilt; sibling BuildingDecoration preserved (defect 11).
    assert!(after.contains(
        "<EffectTargets><Item><GUID>778</GUID></Item><Item><GUID>779</GUID></Item></EffectTargets>"
    ));
    assert!(after.contains("<BuildingDecoration>888</BuildingDecoration>"));
    // Expedition: only BaseMorale changed; other fields preserved (defects 9/10).
    assert!(after.contains("<BaseMorale>15</BaseMorale>"));
    assert!(after.contains("<ItemDifficulties>Easy;Average</ItemDifficulties>"));
    assert!(after.contains("<FluffText>900001</FluffText>"));
    assert!(after.contains("<Attribute>Might</Attribute><Amount>20</Amount>"));
    // Population: first benefit gets its own supply; second keeps money (defect 8).
    assert_eq!(
        after
            .matches("<AdditionalSupply>9</AdditionalSupply>")
            .count(),
        1
    );
    assert!(after.contains("<Product>202</Product><AdditionalMoney>3</AdditionalMoney>"));
    assert!(
        after.contains("<StressUpgrade><Value>-50</Value><Percental>1</Percental></StressUpgrade>")
    );
    // Active trade price 0 -> raw 100 scalar leaf, never nested (defect 5).
    // 0 is left out (56831).
    assert!(!after.contains("<ActiveTradePriceInPercent>"));
    // SteamShip target (defect 2).
    assert!(after.contains("<SteamShip><Factor>2</Factor></SteamShip>"));
    assert!(!after.contains("DamageSteamShip"));
    // Line of sight independent from attack range (defect 4).
    assert!(after.contains("<LineOfSightRangeUpgrade><Value>35</Value><Percental>1</Percental></LineOfSightRangeUpgrade>"));
    assert!(after.contains(
        "<AttackRangeUpgrade><Value>10</Value><Percental>1</Percental></AttackRangeUpgrade>"
    ));
    // Crafting costs rebuilt.
    assert!(after.contains("<Product>302</Product><Amount>7</Amount>"));
    // MaxHitpoints has no Percental written (legacy shape).
    assert!(after.contains("<MaxHitpointsUpgrade><Value>1500</Value></MaxHitpointsUpgrade>"));
    // Real estate for the added item row is still valid XML.
    assert!(Document::parse(&after).is_ok());
}

#[test]
fn synthetic_item_list_rebuilds_and_mirroring() {
    let mut doc = parse(ITEM_FIXTURE);
    let mut ed = ItemEditor::load(&doc, "1900000001").unwrap();
    // Edit one of two NeedProvideNeed entries -> both preserved, no off-by-one.
    ed.model.residence.need_provides[1].substitute_need = Some("204".into());
    ed.model.residence.good_consumptions[0].amount_in_percent = Some("30".into());
    ed.save(&mut doc, &ItemSaveOptions::default()).unwrap();
    let s = doc.to_string();
    assert!(s.contains("<ProvidedNeed>101</ProvidedNeed><SubstituteNeed>102</SubstituteNeed>"));
    assert!(s.contains("<ProvidedNeed>103</ProvidedNeed><SubstituteNeed>204</SubstituteNeed>"));
    assert!(s.contains("<ProvidedNeed>105</ProvidedNeed><AmountInPercent>30</AmountInPercent>"));
    assert_eq!(s.matches("<NeedProvideNeedUpgrade>").count(), 1);
    assert_eq!(s.matches("<GoodConsumptionUpgrade>").count(), 1);

    // Expedition: adding the missing amount rebuilds attributes and keeps order.
    let mut ed = ItemEditor::load(&doc, "1900000001").unwrap();
    ed.model.expedition.attributes[1].amount = Some("5".into());
    ed.save(&mut doc, &ItemSaveOptions::default()).unwrap();
    let s = doc.to_string();
    assert!(s.contains("<Item><Attribute>Might</Attribute><Amount>20</Amount></Item><Item><Attribute>Navigation</Attribute><Amount>5</Amount></Item>"));

    // RepairCrane: radius-only edit leaves both speed fields untouched.
    let mut ed = ItemEditor::load(&doc, "1900000001").unwrap();
    ed.model.repair_crane.heal_radius = Some("30".into());
    ed.save(&mut doc, &ItemSaveOptions::default()).unwrap();
    let s = doc.to_string();
    assert!(s.contains(
        "<HealRadiusUpgrade><Value>30</Value><Percental>1</Percental></HealRadiusUpgrade>"
    ));
    assert!(s.contains(
        "<HealPerMinuteUpgrade><Value>-10</Value><Percental>1</Percental></HealPerMinuteUpgrade>"
    ));
    assert!(s.contains("<HealBuildingsPerMinuteUpgrade><Value>-10</Value><Percental>1</Percental></HealBuildingsPerMinuteUpgrade>"));

    // RepairCrane: changing heal_per_minute mirrors into heal_buildings.
    let mut ed = ItemEditor::load(&doc, "1900000001").unwrap();
    ed.model.repair_crane.heal_per_minute = Some("5".into());
    ed.save(&mut doc, &ItemSaveOptions::default()).unwrap();
    let s = doc.to_string();
    assert!(s.contains(
        "<HealPerMinuteUpgrade><Value>5</Value><Percental>1</Percental></HealPerMinuteUpgrade>"
    ));
    assert!(s.contains("<HealBuildingsPerMinuteUpgrade><Value>5</Value><Percental>1</Percental></HealBuildingsPerMinuteUpgrade>"));

    // BuildingUpgrade: changing only public full distance mirrors to no-satisfaction (56988–56995).
    let mut ed = ItemEditor::load(&doc, "1900000001").unwrap();
    ed.model.building.public_service_full_satisfaction_distance = Some("15".into());
    ed.save(&mut doc, &ItemSaveOptions::default()).unwrap();
    let s = doc.to_string();
    assert!(s.contains("<PublicServiceFullSatisfactionDistance><Value>15</Value><Percental>1</Percental></PublicServiceFullSatisfactionDistance>"));
    assert!(s.contains("<PublicServiceNoSatisfactionDistance><Value>15</Value><Percental>1</Percental></PublicServiceNoSatisfactionDistance>"));

    // BuildingUpgrade: editing only the no-satisfaction value leaves the full value alone.
    let mut ed = ItemEditor::load(&doc, "1900000001").unwrap();
    ed.model.building.public_service_no_satisfaction_distance = Some("20".into());
    ed.save(&mut doc, &ItemSaveOptions::default()).unwrap();
    let s = doc.to_string();
    assert!(s.contains("<PublicServiceFullSatisfactionDistance><Value>15</Value><Percental>1</Percental></PublicServiceFullSatisfactionDistance>"));
    assert!(s.contains("<PublicServiceNoSatisfactionDistance><Value>20</Value><Percental>1</Percental></PublicServiceNoSatisfactionDistance>"));

    // Incident scaling: untouched scaled field keeps raw; edited field writes
    // the display value with Percental=1.
    let mut ed = ItemEditor::load(&doc, "1900000001").unwrap();
    assert_eq!(ed.model.incident_infectable.fire.as_deref(), Some("150"));
    ed.model.incident_infectable.explosion = Some("-20".into());
    ed.save(&mut doc, &ItemSaveOptions::default()).unwrap();
    let s = doc.to_string();
    assert!(
        s.contains("<IncidentFireIncreaseUpgrade><Value>15</Value></IncidentFireIncreaseUpgrade>")
    );
    assert!(s.contains("<IncidentExplosionIncreaseUpgrade><Value>-20</Value><Percental>1</Percental></IncidentExplosionIncreaseUpgrade>"));
    let mut ed = ItemEditor::load(&doc, "1900000001").unwrap();
    ed.model.incident_infectable.fire = Some("200".into());
    ed.save(&mut doc, &ItemSaveOptions::default()).unwrap();
    assert!(doc.to_string().contains("<IncidentFireIncreaseUpgrade><Value>200</Value><Percental>1</Percental></IncidentFireIncreaseUpgrade>"));
}

#[test]
fn synthetic_item_clear_operations_and_checks() {
    let mut doc = parse(ITEM_FIXTURE);
    let mut ed = ItemEditor::load(&doc, "1900000001").unwrap();
    // Clear fields that legacy could not clear or wrote empty.
    ed.model.item.trade_price = None;
    ed.model.item.item_type = None;
    ed.model.factory.productivity = None;
    ed.model.factory.additional_outputs.clear();
    ed.model.factory.input_amounts.clear();
    ed.model.factory.replace_inputs.clear();
    ed.model.attackable.active_healing = false;
    ed.model.kontor.block_buy_share = false;
    ed.model.kontor.happiness_ignores_morale = false;
    ed.model.provide_industrialization = false;
    ed.model.socket_count_upgrade = false;
    ed.model.heater_range = None;
    ed.model.irrigation_pipe_capacity = None;
    ed.model.pier_speed = None;
    ed.model.influence_amount = None;
    ed.model.powerplant_industrialization_range = None;
    ed.model.attractiveness = None;
    ed.model.visitor_harbor_spawn_probability = None;
    ed.model.module_limit_percent = None;
    ed.save(&mut doc, &ItemSaveOptions::default()).unwrap();
    let s = doc.to_string();
    assert!(!s.contains("<TradePrice>"));
    assert!(!s.contains("<ItemType>"));
    assert!(!s.contains("<ProductivityUpgrade>"));
    assert!(!s.contains("<AdditionalOutput>"));
    assert!(!s.contains("<InputAmountUpgrade>"));
    assert!(!s.contains("<ReplaceInputs>"));
    assert!(!s.contains("<SelfHealPausedTimeIfAttackedUpgrade>"));
    assert!(!s.contains("<KontorUpgrade><HappinessIgnoresMorale>"));
    assert!(s.contains("<ProvideIndustrialization>0</ProvideIndustrialization>"));
    assert!(!s.contains("<SocketCountUpgrade>"));
    assert!(!s.contains("<HeatRangeUpgrade>"));
    assert!(!s.contains("<PipeCapacityUpgrade>"));
    assert!(!s.contains("<PierSpeedUpgrade>"));
    assert!(!s.contains("<InfluenceAmounUpgrade>"));
    assert!(!s.contains("<IndustrializationRangeUpgrade>"));
    assert!(!s.contains("<AttractivenessUpgrade>"));
    assert!(!s.contains("<SpawnProbabilityFactor>"));
    assert!(!s.contains("<ModuleLimitPercent>"));
    // Unrelated data survives.
    assert!(s.contains("<MaxStackSize>5</MaxStackSize>"));
    assert!(s.contains("<Rarity>Uncommon</Rarity>"));
    assert!(s.contains("<BuildingDecoration>888</BuildingDecoration>"));
    assert!(Document::parse(&s).is_ok());

    // Toggle fields back on from an empty baseline -> 1 / -100 / Percental.
    let mut ed = ItemEditor::load(&doc, "1900000001").unwrap();
    ed.model.attackable.active_healing = true;
    ed.model.provide_industrialization = true;
    ed.model.socket_count_upgrade = true;
    ed.model.kontor.happiness_ignores_morale = true;
    ed.save(&mut doc, &ItemSaveOptions::default()).unwrap();
    let s = doc.to_string();
    assert!(s.contains("<SelfHealPausedTimeIfAttackedUpgrade><Value>-100</Value><Percental>1</Percental></SelfHealPausedTimeIfAttackedUpgrade>"));
    assert!(s.contains("<ProvideIndustrialization>1</ProvideIndustrialization>"));
    assert!(s.contains("<SocketCountUpgrade><Value>1</Value></SocketCountUpgrade>"));
    assert!(s.contains("<HappinessIgnoresMorale>1</HappinessIgnoresMorale>"));
}

#[test]
fn synthetic_item_action_roundtrip_and_fixes() {
    let mut doc = parse(ITEM_SPECIAL_FIXTURE);
    let original = doc.to_string();
    let mut ed = ItemEditor::load(&doc, "1900000002").unwrap();
    assert!(!ed.is_dirty());
    ed.save(&mut doc, &ItemSaveOptions::default()).unwrap();
    assert_eq!(original, doc.to_string());

    // Edit all action fields.
    ed.model.item_action.action_scope = Some("TargetRadius".into());
    ed.model.item_action.action_target = Some("2001750".into());
    ed.model.item_action.action_duration = Some("0:03".into());
    ed.model.item_action.action_cooldown = Some("0:08".into());
    ed.model.item_action.charges = Some("4".into());
    ed.model.item_action.can_end_item_action = true;
    ed.model.item_action.is_destroyed_after_cooldown = true;
    ed.model.item_action.stop_movement_on_interaction = true;
    ed.model.item_action.active_buff = Some("193242".into());
    ed.model.item_action.item_action = Some("HEAL_INCIDENT".into());
    ed.model.item_action.action_distance = Some("55".into());
    ed.save(&mut doc, &ItemSaveOptions::default()).unwrap();
    let s = doc.to_string();
    // Fixed target names (defects 1) and duration (defect 3).
    assert!(s.contains("<ActionScope>TargetRadius</ActionScope>"), "{s}");
    assert!(s.contains("<ActionTarget>2001750</ActionTarget>"));
    assert!(s.contains("<ActionDuration>3000</ActionDuration>"));
    assert!(s.contains("<ActionCooldown>8000</ActionCooldown>"));
    assert!(s.contains("<Charges>4</Charges>"));
    assert!(s.contains("<ActionDistance>55</ActionDistance>"));
    assert!(s.contains("<ActiveBuff>193242</ActiveBuff>"));
    assert!(s.contains("<ItemAction>HEAL_INCIDENT</ItemAction>"));
    assert!(s.contains("<CanEndItemAction>1</CanEndItemAction>"));
    assert!(s.contains("<IsDestroyedAfterCooldown>1</IsDestroyedAfterCooldown>"));
    assert!(s.contains("<StopMovementOnInteraction>1</StopMovementOnInteraction>"));
    assert!(!s.contains("<ItemTarget>"));
    assert!(!s.contains("<ItemScope>"));

    // Clear everything; legacy could not clear ActiveBuff/Charges/Distance.
    let mut ed = ItemEditor::load(&doc, "1900000002").unwrap();
    ed.model.item_action = ItemActionFields {
        is_destroyed_after_cooldown: false,
        can_end_item_action: false,
        stop_movement_on_interaction: false,
        ..Default::default()
    };
    ed.save(&mut doc, &ItemSaveOptions::default()).unwrap();
    let s = doc.to_string();
    assert!(!s.contains("<ActiveBuff>"));
    assert!(!s.contains("<Charges>"));
    assert!(!s.contains("<ActionDistance>"));
    assert!(!s.contains("<ActionScope>"));
    assert!(!s.contains("<ActionTarget>"));
    assert!(!s.contains("<ActionDuration>"));
    assert!(!s.contains("<ItemAction>HEAL_INCIDENT</ItemAction>"));
    // Flags are explicitly 0, like the legacy save.
    assert!(s.contains("<IsDestroyedAfterCooldown>0</IsDestroyedAfterCooldown>"));
    assert!(s.contains("<CanEndItemAction>0</CanEndItemAction>"));
    assert!(s.contains("<StopMovementOnInteraction>0</StopMovementOnInteraction>"));

    // Non-ItemSpecialAction templates ignore ItemAction edits (legacy guard 56452).
    let mut doc = parse(ITEM_FIXTURE);
    let original = doc.to_string();
    let mut ed = ItemEditor::load(&doc, "1900000001").unwrap();
    ed.model.item_action.action_target = Some("999".into());
    ed.model.item_action.action_duration = Some("0:09".into());
    ed.model.item_action.can_end_item_action = true;
    let rep = ed.save(&mut doc, &ItemSaveOptions::default()).unwrap();
    assert!(rep.changed);
    assert_eq!(original, doc.to_string());
}

#[test]
fn synthetic_passive_trade_plans() {
    let mut doc = parse(ITEM_FIXTURE);
    let mut ed = ItemEditor::load(&doc, "1900000001").unwrap();
    let good = |guid: &str, weight: &str| RewardPoolItem {
        item_link: Some(guid.into()),
        min_amount: Some("5".into()),
        max_amount: Some("5".into()),
        weight: Some(weight.into()),
    };
    ed.attach_passive_pool_items(vec![good("1010192", "25"), good("1010194", "75")]);
    let new_pool = |guid: &str| ItemSaveOptions {
        new_pool_guid: Some(guid.into()),
        ..Default::default()
    };
    // Unchanged attached pool -> no-op.
    let before = doc.to_string();
    let rep = ed.save(&mut doc, &ItemSaveOptions::default()).unwrap();
    assert!(!rep.changed);
    assert!(rep.companion_modops.is_empty());
    assert_eq!(before, doc.to_string());

    // Only another probability: the game's pool 190802 stays in use.
    ed.model.passive_trade.as_mut().unwrap().probability = Some("20".into());
    let rep = ed.save(&mut doc, &new_pool("1400000998")).unwrap();
    let s = doc.to_string();
    assert!(s.contains("<GenProbability>20</GenProbability>"));
    assert!(s.contains("<GenPool>190802</GenPool>"));
    assert!(rep.companion_modops.is_empty());

    // Other goods: a pool of its own (57069), never a change of the game's.
    let link = |guid: &str| RewardPoolItem {
        item_link: Some(guid.into()),
        ..Default::default()
    };
    ed.model.passive_trade.as_mut().unwrap().pool_items =
        vec![link("1010192"), link("1010194"), link("1010193")];
    let err = ed.save(&mut doc, &ItemSaveOptions::default());
    assert!(matches!(err, Err(EditorObjectError::MissingGuid(_))));
    let rep = ed.save(&mut doc, &new_pool("1400000998")).unwrap();
    assert!(doc.to_string().contains("<GenPool>1400000998</GenPool>"));
    assert_eq!(rep.companion_modops.len(), 1);
    let mo = &rep.companion_modops[0];
    assert_eq!(
        (mo.op_type.as_str(), mo.guid.as_str()),
        ("addnextSibling", "193483")
    );
    assert!(mo.payload.contains("<GUID>1400000998</GUID>"));
    assert_eq!(mo.payload.matches("<Weight>33</Weight>").count(), 3);
    // The pool belongs to the mod, so every export writes it again.
    let rep = ed.save(&mut doc, &new_pool("1400000999")).unwrap();
    assert!(doc.to_string().contains("<GenPool>1400000999</GenPool>"));
    assert_eq!(rep.companion_modops.len(), 1);

    // Without goods there is no pool to point to (57132).
    ed.model.passive_trade.as_mut().unwrap().pool_items.clear();
    let rep = ed.save(&mut doc, &new_pool("1400000999")).unwrap();
    assert!(rep.companion_modops.is_empty());
    assert_eq!(rep.warnings.len(), 1);
    assert!(!doc.to_string().contains("<PassiveTradeGoodGenUpgrade>"));

    // Probability 0 removes the section (57064–57068).
    let mut doc = parse(ITEM_FIXTURE);
    let mut ed = ItemEditor::load(&doc, "1900000001").unwrap();
    ed.attach_passive_pool_items(vec![good("1010192", "25")]);
    ed.model.passive_trade.as_mut().unwrap().probability = Some("0".into());
    let rep = ed.save(&mut doc, &ItemSaveOptions::default()).unwrap();
    assert!(rep.companion_modops.is_empty());
    assert!(!doc.to_string().contains("<PassiveTradeGoodGenUpgrade>"));
}

#[test]
fn new_item_render_defaults() {
    let mut ed = ItemEditor::new("GuildhouseItem", "1400000100");
    ed.model.standard.name = Some("My Test Item".into());
    ed.model.standard.info_description = Some("1400000101".into());
    ed.model.item.trade_price = Some("1234".into());
    ed.model.item.rarity = Some("Rare".into());
    let doc = ed.render_new_asset(&ItemSaveOptions::default()).unwrap();
    let s = doc.to_string();
    assert!(s.contains("<Template>GuildhouseItem</Template>"));
    assert!(s.contains("<GUID>1400000100</GUID>"));
    assert!(s.contains("<Name>my_test_item</Name>"), "{s}");
    assert!(
        s.contains("<IconFilename>data/modgraphics/icons/icon_my_test_item.png</IconFilename>")
    );
    assert!(s.contains("<Allocation>Guildhouse</Allocation>"));
    assert!(s.contains("<ItemType>Specialist</ItemType>"));
    assert!(s.contains("<MaxStackSize>1</MaxStackSize>"));
    assert!(s.contains("<TradePrice>1234</TradePrice>"));
    assert!(s.contains("<Rarity>Rare</Rarity>"));
    // Legacy defaults for a new item: ItemDifficulties Hard and FluffText=GUID_D.
    assert!(
        s.contains("<ItemDifficulties>Hard</ItemDifficulties>"),
        "{s}"
    );
    assert!(s.contains("<FluffText>1400000101</FluffText>"));
    // Save is not available for a new object until it is inserted.
    let mut copy = parse(&s);
    let err = ed
        .save(&mut copy, &ItemSaveOptions::default())
        .expect_err("new editor has no asset");
    assert!(matches!(err, EditorObjectError::InvalidValue(_)));
}

// ---------------------------------------------------------------------------
// Synthetic Vehicle editor tests
// ---------------------------------------------------------------------------

#[test]
fn synthetic_vehicle_roundtrip_and_fixes() {
    let mut doc = parse(VEHICLE_FIXTURE);
    let original = doc.to_string();
    let mut ed = VehicleEditor::load(&doc, "1900000010").unwrap();
    assert!(!ed.is_dirty());
    let m = &ed.model;
    assert_eq!(m.template, "TradeShip");
    assert_eq!(m.projectile_asset.as_deref(), Some("11478"));
    assert_eq!(m.skins, vec!["133393"]);
    assert_eq!(
        m.model_filename.as_deref(),
        Some("data/graphics/vehicle/test/test.cfg")
    );
    assert_eq!(m.selectable, Some(true));
    assert_eq!(m.multi_selectable, Some(true));
    assert!(!m.air_constant_height);
    assert_eq!(m.mesh_placement.as_deref(), Some("OnWaterSlope"));
    // Effective defaults for absent fields.
    assert_eq!(m.socket_count.as_deref(), Some("1"));
    assert_eq!(m.slot_count.as_deref(), Some("2"));
    assert_eq!(m.stack_limit.as_deref(), Some("50"));
    assert_eq!(m.ship_maintenance.as_deref(), Some("15"));
    assert_eq!(m.influence_cost_type.as_deref(), Some("TradeShip"));
    assert_eq!(m.influence_cost_points.as_deref(), Some("2"));
    assert_eq!(m.crafting_time_seconds.as_deref(), Some("180"));
    assert_eq!(m.walking.forward_speed.as_deref(), Some("4.4"));
    assert_eq!(m.walking.turn_speed_in_place, None);
    assert_eq!(m.attacker.base_damage.as_deref(), Some("175"));
    assert_eq!(
        m.attackable.self_heal_paused_time_if_attacked.as_deref(),
        Some("60")
    );
    assert_eq!(m.expedition.attributes.len(), 3);
    assert_eq!(m.expedition.attributes[0].amount, None);
    assert_eq!(m.expedition.attributes[1].amount.as_deref(), Some("20"));
    // VectorElement cost item is preserved as an empty entry.
    assert_eq!(m.costs.len(), 2);
    assert_eq!(m.costs[0].ingredient, None);
    assert_eq!(m.costs[0].amount.as_deref(), Some("25"));
    assert_eq!(m.costs[1].ingredient.as_deref(), Some("1010196"));
    assert_eq!(m.maintenances.len(), 0);

    // Unchanged save byte-identical; no empty Walking fields injected.
    ed.save(&mut doc, &VehicleSaveOptions::default()).unwrap();
    assert_eq!(original, doc.to_string());
    assert!(doc.to_string().contains("<ForwardSpeed>4.4</ForwardSpeed>"));

    // ---- Broad edit ----
    ed.model.selectable = Some(false);
    ed.model.multi_selectable = Some(false);
    ed.model.skins.push("133404".into());
    ed.model.stack_limit = Some("100".into());
    ed.model.fixed_slot_content = Some("1010566".into());
    ed.model.attackable.self_heal_paused_time_if_attacked = Some("45".into());
    ed.model.attacker.base_damage = Some("200".into());
    ed.model.walking.forward_speed = Some("5.5".into());
    ed.model.crafting_time_seconds = Some("200".into());
    ed.model.influence_cost_points = Some("4".into());
    ed.model.costs[0].amount = Some("30".into());
    ed.model.expedition.attributes[0].amount = Some("15".into());
    ed.model.mesh_placement = Some("---".into());
    let rep = ed.save(&mut doc, &VehicleSaveOptions::default()).unwrap();
    assert!(rep.changed);
    let s = doc.to_string();
    assert!(s.contains("<Selectable>0</Selectable>"));
    assert!(s.contains("<MultiSelectable>0</MultiSelectable>"));
    assert!(
        s.contains("<DefaultSkinName>100438</DefaultSkinName>"),
        "skins siblings preserved (defect 23)"
    );
    assert!(s.contains("<SkinAssetGuid>133393</SkinAssetGuid><Item><SkinAssetGuid>133404</SkinAssetGuid></Item>")
        || s.contains("<SkinAssetGuid>133404</SkinAssetGuid>"));
    assert!(s.contains("<StackLimit>100</StackLimit>"));
    assert!(s.contains("<FixedSlotContent>1010566</FixedSlotContent>"));
    assert!(s.contains("<SelfHealPausedTimeIfAttacked>45000</SelfHealPausedTimeIfAttacked>"));
    assert!(s.contains("<BaseDamage>200</BaseDamage>"));
    assert!(
        s.contains("<ShootingTracking>Front</ShootingTracking>"),
        "added with positive base damage (59806–59811)"
    );
    assert!(s.contains("<ForwardSpeed>5.5</ForwardSpeed>"));
    assert!(s.contains("<CraftingTime>200000</CraftingTime>"));
    assert!(s.contains("<InfluenceCostPoints>4</InfluenceCostPoints>"));
    assert!(
        s.contains("<InfluenceCostType>TradeShip</InfluenceCostType>"),
        "vehicle saver no longer drops it (defect 28)"
    );
    // VectorElement was preserved when the cost item was edited.
    assert!(s.contains(
        "<VectorElement><InheritedIndex>0</InheritedIndex></VectorElement><Amount>30</Amount>"
    ));
    assert!(
        !s.contains("<Ingredient>1010017</Ingredient>"),
        "no default material injected"
    );
    // Expedition rebuilt with amount on the first item; other amounts intact.
    assert!(s.contains("<Attribute>Might</Attribute><Amount>15</Amount>"));
    assert!(s.contains("<Attribute>Navigation</Attribute><Amount>20</Amount>"));
    // MeshPlacement "---" clears the element (59503–59508).
    assert!(!s.contains("<MeshPlacement>"));
    // Existing extra walking child preserved.
    assert!(s.contains("<CargoFullFactor>0.8</CargoFullFactor>"));
    // BuildPermit untouched (defect 24).
    assert!(s.contains("<BuildPermit />"));
    // Unknown node GUIType untouched.
    assert!(s.contains("<GUIType>Vehicle</GUIType>"));
    assert!(Document::parse(&s).is_ok());

    // Setting BaseDamage on a ship without ShootingTracking from a fresh
    // baseline where BaseDamage is already 175 behaves only when changed.
    let mut doc = parse(VEHICLE_FIXTURE);
    let mut ed = VehicleEditor::load(&doc, "1900000010").unwrap();
    ed.model.walking.acceleration = Some("3".into());
    ed.save(&mut doc, &VehicleSaveOptions::default()).unwrap();
    assert!(
        !doc.to_string().contains("<ShootingTracking>"),
        "no ShootingTracking injected when BaseDamage unchanged"
    );
}

#[test]
fn synthetic_vehicle_absent_fields_and_selection_fix() {
    // TradeShip-like asset without Selectable and without ForwardSpeed: the
    // legacy save would write Selectable=0 and <ForwardSpeed/> (defects 21/25).
    let xml = r#"<Asset><Template>WarShip</Template><Values>
      <Standard><GUID>1900000012</GUID><Name>Test WarShip</Name><InfoDescription>900012</InfoDescription></Standard>
      <Selection><MultiSelectable>1</MultiSelectable></Selection>
      <Walking><TurnRadius>6</TurnRadius></Walking>
      <Attackable><MaximumHitPoints>2000</MaximumHitPoints></Attackable>
      <Attacker><BaseDamage>175</BaseDamage></Attacker>
      <ItemContainer><SocketCount>2</SocketCount></ItemContainer>
      <Cost><Costs><Item><Ingredient>1010017</Ingredient><Amount>100</Amount></Item></Costs><InfluenceCostPoints>0</InfluenceCostPoints></Cost>
      <Locked/>
      <ExpeditionAttribute/>
    </Values></Asset>"#;
    let mut doc = parse(xml);
    let original = doc.to_string();
    let mut ed = VehicleEditor::load(&doc, "1900000012").unwrap();
    assert_eq!(ed.model.selectable, None);
    assert_eq!(ed.model.multi_selectable, Some(true));
    assert_eq!(ed.model.walking.forward_speed, None);
    // Unchanged save: no Selectable, no <ForwardSpeed/>, no StackLimit.
    ed.save(&mut doc, &VehicleSaveOptions::default()).unwrap();
    assert_eq!(original, doc.to_string());
    let s = doc.to_string();
    assert!(!s.contains("<Selectable>"));
    assert!(!s.contains("<ForwardSpeed"));
    assert!(!s.contains("<StackLimit>"));
    // Unchecking MultiSelectable writes 0 and still leaves absent Selectable absent.
    let mut ed = VehicleEditor::load(&doc, "1900000012").unwrap();
    ed.model.multi_selectable = Some(false);
    ed.save(&mut doc, &VehicleSaveOptions::default()).unwrap();
    let s = doc.to_string();
    assert!(s.contains("<MultiSelectable>0</MultiSelectable>"));
    assert!(!s.contains("<Selectable>"));

    // WorldMapShip with ObjectPosition=Dynamic and no SpecialMovementType: an
    // unrelated edit must not delete ObjectPosition (defect 22).
    let mut doc = parse(WORLD_MAP_SHIP_FIXTURE);
    let mut ed = VehicleEditor::load(&doc, "1900000011").unwrap();
    assert_eq!(ed.model.object_position.as_deref(), Some("Dynamic"));
    assert!(!ed.model.air_constant_height);
    ed.model.stack_limit = Some("100".into());
    ed.save(&mut doc, &VehicleSaveOptions::default()).unwrap();
    let s = doc.to_string();
    assert!(
        s.contains("<ObjectPosition>Dynamic</ObjectPosition>"),
        "{s}"
    );
    assert!(s.contains("<StackLimit>100</StackLimit>"));

    // Toggling the airship flag on writes ObjectPosition/SpecialMovementType;
    // toggling it off removes both.
    let mut ed = VehicleEditor::load(&doc, "1900000011").unwrap();
    ed.model.air_constant_height = true;
    ed.save(&mut doc, &VehicleSaveOptions::default()).unwrap();
    let s = doc.to_string();
    assert!(s.contains("<ObjectPosition>Dynamic</ObjectPosition>"));
    assert!(s.contains("<SpecialMovementType>AirConstantHeight</SpecialMovementType>"));
    let mut ed = VehicleEditor::load(&doc, "1900000011").unwrap();
    assert!(ed.model.air_constant_height);
    ed.model.air_constant_height = false;
    ed.save(&mut doc, &VehicleSaveOptions::default()).unwrap();
    let s = doc.to_string();
    assert!(!s.contains("<SpecialMovementType>"));
    assert!(!s.contains("<ObjectPosition>"));
}

#[test]
fn synthetic_vehicle_model_filename_and_dlc() {
    let xml = r#"<Asset><Template>AirShip</Template><Values>
      <Standard><GUID>1900000013</GUID><Name>Test Air</Name><InfoDescription>900013</InfoDescription></Standard>
      <Object>
        <Variations><Item><Filename>data/dlc03/graphics/airship.cfg</Filename></Item></Variations>
        <Skins><SkinList><Item><SkinAssetGuid>1900000014</SkinAssetGuid></Item></SkinList></Skins>
      </Object>
    </Values></Asset>
    <Asset><Template>Skin</Template><Values>
      <Standard><GUID>1900000014</GUID><Name>Test Skin</Name><IconFilename>data/icon.png</IconFilename><ID>SomeSkin</ID></Standard>
      <Skin><SkinVariations><Item><FileName>data/cdlc04/graphics/skin.cfg</FileName></Item></SkinVariations></Skin>
      <Locked/>
    </Values></Asset>"#;
    let mut doc = parse(xml);
    let ed = VehicleEditor::load(&doc, "1900000013").unwrap();
    assert_eq!(
        ed.model.model_filename.as_deref(),
        Some("data/dlc03/graphics/airship.cfg")
    );
    let deps = ed.dlc_dependencies(&doc);
    assert!(deps.contains("dlc03"), "{deps:?}");
    assert!(deps.contains("cdlc04"), "{deps:?}");
    assert_eq!(
        dlc_dependency_of_asset(&doc, "1900000013").as_deref(),
        Some("dlc03")
    );
    assert_eq!(
        dlc_dependency_of_asset(&doc, "1900000014").as_deref(),
        Some("cdlc04")
    );
    let info = SkinAssetInfo::from_document(&doc, "1900000014").unwrap();
    assert_eq!(info.template.as_deref(), Some("Skin"));
    assert_eq!(info.icon_filename.as_deref(), Some("data/icon.png"));
    assert_eq!(
        info.variation_file_names,
        vec!["data/cdlc04/graphics/skin.cfg"]
    );

    // Model GUID change with a resolved filename patches the variation.
    let mut ed = VehicleEditor::load(&doc, "1900000013").unwrap();
    ed.model.model_guid = Some("1400000500".into());
    ed.set_model(Some("1400000500".into()), None);
    let rep = ed
        .save(
            &mut doc,
            &VehicleSaveOptions {
                model_filename_for_guid: Some("data/dlc11/graphics/new.cfg".into()),
            },
        )
        .unwrap();
    assert!(rep.changed);
    assert!(
        doc.to_string()
            .contains("<Filename>data/dlc11/graphics/new.cfg</Filename>"),
        "{}",
        doc.to_string()
    );
    assert_eq!(
        ed.model.model_filename.as_deref(),
        Some("data/dlc11/graphics/new.cfg")
    );
}

#[test]
fn synthetic_vehicle_shipyard_and_new_asset() {
    // Vehicle save with attached shipyard emits reposition ModOps.
    let mut doc = parse(VEHICLE_FIXTURE);
    let mut ed = VehicleEditor::load(&doc, "1900000010").unwrap();
    let mut yard = ShipyardState {
        yard_guid: Some("1010520".into()),
        vehicles: vec!["100438".into(), "1900000010".into()],
    };
    ed.set_shipyard(Some(yard.clone()));
    ed.model.stack_limit = Some("60".into());
    let rep = ed.save(&mut doc, &VehicleSaveOptions::default()).unwrap();
    assert_eq!(rep.companion_modops.len(), 3, "{:?}", rep.companion_modops);
    assert_eq!(rep.companion_modops[2].op_type, "addnextsibling");
    // A yard that does not contain the vehicle emits nothing and no warning.
    yard.vehicles = vec!["100438".into()];
    ed.set_shipyard(Some(yard));
    let mut ed = VehicleEditor::load(&doc, "1900000010").unwrap();
    ed.set_shipyard(Some(ShipyardState {
        yard_guid: Some("1010520".into()),
        vehicles: vec!["100438".into()],
    }));
    ed.model.stack_limit = Some("70".into());
    let rep = ed.save(&mut doc, &VehicleSaveOptions::default()).unwrap();
    assert!(rep.companion_modops.is_empty());

    // New vehicle rendering.
    let mut ed = VehicleEditor::new("TradeShip", "1400000200");
    ed.model.standard.name = Some("Test Ship".into());
    ed.model.standard.info_description = Some("1400000201".into());
    ed.model.socket_count = Some("3".into());
    let doc = ed.render_new_asset(&VehicleSaveOptions::default()).unwrap();
    let s = doc.to_string();
    assert!(s.contains("<Name>Test Ship</Name>"));
    assert!(s.contains("<IconFilename>data/modgraphics/icons/icon_test_ship.png</IconFilename>"));
    assert!(s.contains("<SocketCount>3</SocketCount>"));
    assert!(s.contains("<StackLimit>50</StackLimit>"));
    assert!(s.contains("<ItemDifficulties>Hard</ItemDifficulties>"));
    assert!(s.contains("<FluffText>1400000201</FluffText>"));
    assert!(!s.contains("<Selectable>"));
    assert!(!s.contains("<BuildPermit"));
    assert!(Document::parse(&s).is_ok());
}

// ---------------------------------------------------------------------------
// Synthetic Public editor tests
// ---------------------------------------------------------------------------

#[test]
fn synthetic_public_warehouse_upgrade_cost_and_maintenance() {
    let mut doc = parse(PUBLIC_WAREHOUSE_FIXTURE);
    let original = doc.to_string();
    let mut ed = PublicEditor::load(&doc, "1900000020").unwrap();
    let m = &ed.model;
    assert_eq!(m.family(), PublicFamily::Warehouse);
    assert_eq!(m.storage_max.as_deref(), Some("500"));
    assert_eq!(m.processing_queue_parallel, None);
    assert_eq!(m.upgrade_guid, None);
    assert_eq!(m.current_tier, None);
    assert!(m.region.moderate);
    // Raw costs with an inherited placeholder kept; effective materials exposed.
    assert_eq!(m.costs.len(), 3);
    assert_eq!(m.costs[0].ingredient.as_deref(), Some("1010017"));
    assert_eq!(m.costs[1].ingredient, None);
    assert_eq!(m.costs[1].amount.as_deref(), Some("10"));
    assert_eq!(
        effective_cost_ingredient(false, 1, &m.costs[1]).as_deref(),
        Some("1010196")
    );
    assert_eq!(
        effective_cost_ingredient(true, 1, &m.costs[1]).as_deref(),
        Some("114356")
    );
    assert_eq!(m.maintenances.len(), 1);
    assert_eq!(m.maintenances[0].inactive_amount.as_deref(), Some("20"));

    // Unchanged save: byte-identical (HarborWarehouseStrategic branch included).
    ed.save(&mut doc, &PublicSaveOptions::default()).unwrap();
    assert_eq!(original, doc.to_string());

    // Edit storage max only: no costs/maintenance/LogisticNode churn.
    ed.model.storage_max = Some("750".into());
    ed.save(&mut doc, &PublicSaveOptions::default()).unwrap();
    let s = doc.to_string();
    assert!(s.contains("<StorageMax>750</StorageMax>"));
    assert!(s.contains("<InactiveAmount>20</InactiveAmount>"));
    assert!(!s.contains("<PathLayers>"));
    assert!(Document::parse(&s).is_ok());

    // Set NextGUID on an asset whose Upgradable was empty: creates NextGUID
    // and an UpgradeCost from the ingredient controls (amount * 2, 60802–60812).
    let mut ed = PublicEditor::load(&doc, "1900000020").unwrap();
    ed.model.upgrade_guid = Some("1010519".into());
    ed.model.picking_asset = Some("1010518".into());
    ed.model.current_tier = Some("2".into());
    ed.model.loading_speed = Some("99".into()); // LandingPier only; must be ignored for Warehouse
    ed.save(&mut doc, &PublicSaveOptions::default()).unwrap();
    let s = doc.to_string();
    assert!(s.contains("<NextGUID>1010519</NextGUID>"));
    assert!(s.contains("<PickingAsset>1010518</PickingAsset>"));
    assert!(s.contains("<CurrentTier>2</CurrentTier>"));
    assert!(s.contains("<UpgradeCost><Item><Amount>5000</Amount><Ingredient>1010017</Ingredient></Item><Item><Amount>20</Amount><Ingredient>1010196</Ingredient></Item>"), "{s}");
    // Third cost has no Amount -> no third UpgradeCost item.
    assert_eq!(s.matches("<Amount>5000</Amount>").count(), 1);
    assert!(!s.contains("<LoadingPier>"));
    // Maintenance still untouched 20/20 (legacy halved it; defect 46).
    assert!(s.contains("<InactiveAmount>20</InactiveAmount>"));
    assert!(!s.contains("<InactiveAmount>10</InactiveAmount>"));

    // Changing a cost entry preserves the VectorElement placeholder and
    // rebuilds nothing else.
    let mut ed = PublicEditor::load(&doc, "1900000020").unwrap();
    ed.model.costs[1].amount = Some("99".into());
    ed.save(&mut doc, &PublicSaveOptions::default()).unwrap();
    let s = doc.to_string();
    assert!(
        s.contains(
            "<VectorElement><InheritedIndex>1</InheritedIndex></VectorElement><Amount>99</Amount>"
        ),
        "{s}"
    );
    assert!(s.contains("<Ingredient>1010017</Ingredient><Amount>2500</Amount>"));
    // Initial Upgradable/UpgradeCost preserved (only NextGUID/CurrentTier patched).
    assert!(s.contains("<UpgradeCost><Item><Amount>5000</Amount>"));
}

#[test]
fn synthetic_public_guildhouse_terrain_city_and_shipyard() {
    // ---- Guildhouse overlap uncheck (60965–60979) ----
    let mut doc = parse(PUBLIC_GUILDHOUSE_FIXTURE);
    let original = doc.to_string();
    let mut ed = PublicEditor::load(&doc, "1900000021").unwrap();
    assert_eq!(ed.model.full_satisfaction_distance.as_deref(), Some("15"));
    assert_eq!(ed.model.no_satisfaction_distance.as_deref(), Some("3"));
    assert!(!ed.model.overlap_none);
    ed.save(&mut doc, &PublicSaveOptions::default()).unwrap();
    assert_eq!(original, doc.to_string());
    ed.model.overlap_none = true;
    ed.model.full_satisfaction_distance = Some("25".into());
    ed.model.no_satisfaction_distance = Some("2".into());
    ed.save(&mut doc, &PublicSaveOptions::default()).unwrap();
    let s = doc.to_string();
    assert!(s.contains("<SocketScopeRadius>25</SocketScopeRadius>"));
    assert!(s.contains("<SocketCount>2</SocketCount>"));
    assert!(
        s.contains("<SocketScopeRadiusOverlapCategory>none</SocketScopeRadiusOverlapCategory>")
    );
    assert!(
        s.contains("<UnsocketSound>247106</UnsocketSound>"),
        "siblings preserved"
    );
    assert!(!s.contains("<TerrainType>"));
    // Unchecking removes the category element (legacy could never remove it).
    let mut ed = PublicEditor::load(&doc, "1900000021").unwrap();
    assert!(ed.model.overlap_none);
    ed.model.overlap_none = false;
    ed.save(&mut doc, &PublicSaveOptions::default()).unwrap();
    assert!(
        !doc.to_string()
            .contains("<SocketScopeRadiusOverlapCategory>")
    );

    // ---- Terrain / decal toggles (XMLOUTPUTTERRAINTYPE 59358–59388) ----
    let mut doc = parse(PUBLIC_SHIPYARD_FIXTURE);
    let mut ed = PublicEditor::load(&doc, "1900000023").unwrap();
    assert_eq!(ed.model.family(), PublicFamily::Shipyard);
    assert_eq!(ed.model.terrain, Some(TerrainType::WaterIncludingCoast));
    assert!(ed.model.add_decal);
    assert_eq!(
        ed.model.shipyard.as_ref().unwrap().vehicles,
        vec!["100438", "100437"]
    );
    assert_eq!(ed.model.mandatory_industrialization, Some(true));
    ed.save(&mut doc, &PublicSaveOptions::default()).unwrap();
    // Unchanged save preserves the extra decal and terrain.
    let before_edit = doc.to_string();
    assert!(before_edit.contains("<GroundDecalAssetExtra>100691</GroundDecalAssetExtra>"));
    // Coast + Arctic region selects the Arctic decal IDs (61072–61077).
    ed.model.region = RegionFlags {
        arctic: true,
        ..Default::default()
    };
    ed.model.terrain = Some(TerrainType::Coast);
    ed.model.add_decal = true;
    ed.model
        .shipyard
        .as_mut()
        .unwrap()
        .vehicles
        .push("114166".into());
    ed.model.mandatory_industrialization = Some(false);
    ed.save(&mut doc, &PublicSaveOptions::default()).unwrap();
    let s = doc.to_string();
    assert!(s.contains("<TerrainType>Coast</TerrainType>"));
    assert!(s.contains("<GroundDecalAsset>114826</GroundDecalAsset>"));
    assert!(s.contains("<GroundDecalInvisible>113478</GroundDecalInvisible>"));
    assert!(s.contains("<HasBuildingBaseTiles>1</HasBuildingBaseTiles>"));
    assert!(s.contains("<AssociatedRegions>Arctic</AssociatedRegions>"));
    assert!(s.contains("<Vehicle>114166</Vehicle>"));
    assert!(s.contains("<MandatoryIndustrialization>0</MandatoryIndustrialization>"));
    // Turn decal off and terrain to default: zeros written, extra decal reset.
    let mut ed = PublicEditor::load(&doc, "1900000023").unwrap();
    ed.model.terrain = Some(TerrainType::Terrain);
    ed.model.add_decal = false;
    ed.save(&mut doc, &PublicSaveOptions::default()).unwrap();
    let s = doc.to_string();
    assert!(s.contains("<TerrainType>Terrain</TerrainType>"));
    assert!(s.contains("<GroundDecalAsset>0</GroundDecalAsset>"));
    assert!(s.contains("<GroundDecalAssetExtra>0</GroundDecalAssetExtra>"));
    assert!(s.contains("<GroundDecalInvisible>0</GroundDecalInvisible>"));
    assert!(s.contains("<HasBuildingBaseTiles>0</HasBuildingBaseTiles>"));

    // ---- CityInstitution resolver / service / incident logic ----
    let mut doc = parse(PUBLIC_CITY_FIXTURE);
    let original = doc.to_string();
    let mut ed = PublicEditor::load(&doc, "1900000022").unwrap();
    assert_eq!(ed.model.resolver_kind, ResolverKind::Arctic);
    assert_eq!(ed.model.resolver_unit.as_deref(), Some("114895"));
    assert_eq!(ed.model.resolver_unit_count.as_deref(), Some("1"));
    assert_eq!(ed.model.resolvable_incidents.as_deref(), Some("Riot"));
    assert_eq!(ed.model.services[2].value.as_deref(), Some("-7"));
    ed.save(&mut doc, &PublicSaveOptions::default()).unwrap();
    assert_eq!(original, doc.to_string());

    // Count only: identity text is preserved (no full rebuild; defect 43).
    let mut ed = PublicEditor::load(&doc, "1900000022").unwrap();
    ed.model.resolver_unit_count = Some("3".into());
    ed.save(&mut doc, &PublicSaveOptions::default()).unwrap();
    let s = doc.to_string();
    assert!(s.contains("<ResolverUnitCount>3</ResolverUnitCount>"));
    assert!(s.contains("<DuringConstructionText>116231</DuringConstructionText>"));
    assert!(!s.contains("<DuringIncidentHeadline>"));
    // Switch to hospital: legacy identity block, ResolvableIncidents recomputed.
    let mut ed = PublicEditor::load(&doc, "1900000022").unwrap();
    ed.model.resolver_kind = ResolverKind::Hospital;
    ed.model.services[0] = ServiceInfluence {
        value: Some("-5".into()),
        distance: Some("10".into()),
    };
    ed.model.services[3] = ServiceInfluence {
        value: Some("5".into()),
        distance: Some("5".into()),
    };
    ed.save(&mut doc, &PublicSaveOptions::default()).unwrap();
    let s = doc.to_string();
    assert!(s.contains("<ResolverUnit>100583</ResolverUnit>"));
    assert!(s.contains("<SpecialUnit>100584</SpecialUnit>"));
    assert!(
        s.contains("<ResolvableIncidents>Illness;Riot</ResolvableIncidents>"),
        "{s}"
    );
    assert!(s.contains("<DuringConstructionText>15224</DuringConstructionText>"));
    assert!(s.contains("<DuringIncidentHeadline>3781</DuringIncidentHeadline>"));
    assert!(s.contains("<ActionButtonText>3690</ActionButtonText>"));
    assert!(s.contains("<DuringIncidentHeadlineIcon>501922</DuringIncidentHeadlineIcon>"));
    // Explosion is saved as an influence but excluded from incident list.
    assert!(s.contains("<Explosion><Influence>5</Influence><Distance>5</Distance></Explosion>"));
    // Switch to Arctic: no DuringIncidentHeadline / ActionButtonText (else branch).
    let mut ed = PublicEditor::load(&doc, "1900000022").unwrap();
    ed.model.resolver_kind = ResolverKind::Arctic;
    ed.save(&mut doc, &PublicSaveOptions::default()).unwrap();
    let s = doc.to_string();
    assert!(s.contains("<ResolverUnit>114895</ResolverUnit>"));
    assert!(!s.contains("<DuringIncidentHeadline>"));
    assert!(!s.contains("<ActionButtonText>"));
    assert!(s.contains("<DuringConstructionText>116231</DuringConstructionText>"));
    // Switching to None removes the identity block but keeps the count.
    let mut ed = PublicEditor::load(&doc, "1900000022").unwrap();
    ed.model.resolver_kind = ResolverKind::None;
    ed.save(&mut doc, &PublicSaveOptions::default()).unwrap();
    let s = doc.to_string();
    assert!(!s.contains("<ResolverUnit>"));
    assert!(!s.contains("<SpecialUnit>"));
    assert!(!s.contains("<ResolvableIncidents>"));
    assert!(s.contains("<ResolverUnitCount>3</ResolverUnitCount>"));

    // ---- WorkforceConnector companion ModOp ----
    let mut doc = parse(PUBLIC_WORKFORCE_FIXTURE);
    let mut ed = PublicEditor::load(&doc, "1900000024").unwrap();
    ed.model.region.colony01 = true;
    ed.model.region.arctic = true;
    let rep = ed.save(&mut doc, &PublicSaveOptions::default()).unwrap();
    assert!(
        doc.to_string()
            .contains("<AssociatedRegions>Colony01;Arctic</AssociatedRegions>")
    );
    assert_eq!(rep.companion_modops.len(), 1);
    assert_eq!(rep.companion_modops[0].guid, "501065");
    assert!(rep.companion_modops[0].payload.contains("<Colony01>"));
    assert!(rep.companion_modops[0].payload.contains("<Arctic>"));
    assert!(!rep.companion_modops[0].payload.contains("<Africa>"));
}

#[test]
fn synthetic_public_build_menu_load_and_new_render() {
    // LOADPUBLICXML with cache lookups: MENUSUSING rows, model fallback, effects.
    let mut doc = parse(PUBLIC_GUILDHOUSE_FIXTURE);
    let ed = PublicEditor::load_with_lookup(
        &doc,
        "1900000021",
        |guid| {
            assert_eq!(guid, "1900000021");
            vec!["25000189".into()]
        },
        |_| None,
        |_| vec!["190001".into()],
    )
    .unwrap();
    assert_eq!(ed.model.build_menu.len(), 1);
    assert_eq!(ed.model.build_menu[0].menu_guid, "25000189");
    assert_eq!(ed.model.build_menu[0].position_guid, "1900000021");
    assert_eq!(ed.model.build_menu[0].mode, MenuMode::Replace);
    assert_eq!(
        ed.model.model_guid.as_deref(),
        Some("1900000021"),
        "fallback own GUID"
    );
    assert_eq!(ed.model.effect_lists, vec!["190001"]);

    // A user-configured before-insert row produces build-menu ModOps + menu string.
    let mut ed = PublicEditor::load(&doc, "1900000021").unwrap();
    ed.model.build_menu = vec![PublicBuildMenuRow {
        menu_guid: "25000189".into(),
        position_guid: "1000178".into(),
        mode: MenuMode::Before,
        emergency_position: 1,
    }];
    let rep = ed
        .save(
            &mut doc,
            &PublicSaveOptions {
                cursor_position: 4,
                ..Default::default()
            },
        )
        .unwrap();
    assert!(rep.changed);
    assert!(rep.build_menu_xml.contains(
        "<ModOp Type=\"addPrevSibling\" GUID='25000189' Path=\"/Values/ConstructionCategory/BuildingList/Item[Building='1000178' or (position()=1 and (not(../Item[Building='1000178']))))]\">"
    ), "{}", rep.build_menu_xml);
    assert!(
        rep.build_menu_xml
            .contains("<Building>1900000021</Building>")
    );
    assert_eq!(rep.menu_string, "prev;25000189;1000178;4");

    // Standard save on public writes the raw display name (60750).
    let mut ed = PublicEditor::load(&doc, "1900000021").unwrap();
    ed.model.standard.name = Some("My Guild".into());
    ed.save(&mut doc, &PublicSaveOptions::default()).unwrap();
    assert!(doc.to_string().contains("<Name>My Guild</Name>"));

    // New public render: ZEROPUBLIC defaults + guildhouse branch values.
    let mut ed = PublicEditor::new("Guildhouse", "1400000300");
    ed.model.standard.name = Some("Test Guild".into());
    ed.model.standard.info_description = Some("1400000301".into());
    let doc = ed.render_new_asset(&PublicSaveOptions::default()).unwrap();
    let s = doc.to_string();
    assert!(s.contains("<Name>Test Guild</Name>"));
    assert!(s.contains("<IconFilename>data/modgraphics/icons/icon_test_guild.png</IconFilename>"));
    assert!(s.contains("<TerrainType>Terrain</TerrainType>"), "{s}");
    assert!(s.contains("<AssociatedRegions>Moderate</AssociatedRegions>"));
    assert!(
        s.contains("<SocketScopeRadius>50</SocketScopeRadius>"),
        "{s}"
    );
    assert!(s.contains("<SocketCount>4</SocketCount>"), "{s}");
    assert!(Document::parse(&s).is_ok());
}

#[test]
fn synthetic_skin_merge_and_sanitize() {
    let target = parse(
        r#"<ModOps><ModOp Type="Replace" GUID="1" Path="/"><Asset><Template>TradeShip</Template><Values><Standard><GUID>1</GUID></Standard></Values></Asset></ModOp></ModOps>"#,
    );
    let skin = parse(
        r#"<ModOps><ModOp Type="Replace" GUID="133393" Path="/"><Asset><Template>Skin</Template><Values>
        <Standard><GUID>133393</GUID><Name>Test Skin</Name><ID>SomeSkinId</ID></Standard>
        <Skin><SkinVariations><Item><FileName>data/cdlc04/graphics/skin.cfg</FileName></Item></SkinVariations></Skin>
        <Locked/></Values></Asset></ModOp></ModOps>"#,
    );
    let (merged, report) = merge_skin_assets(&target, &[skin]).unwrap();
    let s = merged.to_string();
    assert_eq!(report.merged_assets, 1);
    assert_eq!(report.sanitized_skin_assets, 1);
    assert!(s.contains("<Template>Skin</Template>"));
    assert!(!s.contains("<ID>SomeSkinId</ID>"), "{s}");
    assert!(s.contains("<DefaultLockedState>0</DefaultLockedState>"));
    // The original docs are untouched.
    assert!(
        target
            .to_string()
            .contains("<Template>TradeShip</Template>")
    );
    // Wrong target root is rejected.
    let asset_doc = parse("<Asset><Template>TradeShip</Template><Values /></Asset>");
    assert!(merge_skin_assets(&asset_doc, &[]).is_err());

    // sanitize_skin_assets only touches Template=Skin assets and is idempotent.
    let mut only_ship = parse(
        r#"<AssetList><Asset><Template>TradeShip</Template><Values><Standard><GUID>2</GUID><ID>Keep</ID></Standard><Locked/></Values></Asset></AssetList>"#,
    );
    assert_eq!(sanitize_skin_assets(&mut only_ship).unwrap(), 0);
    assert!(only_ship.to_string().contains("<ID>Keep</ID>"));
    let mut skins = parse(
        r#"<AssetList><Asset><Template>Skin</Template><Values><Standard><GUID>3</GUID><ID>Drop</ID></Standard><Locked><DefaultLockedState>1</DefaultLockedState></Locked></Values></Asset><Asset><Template>Skin</Template><Values><Standard><GUID>4</GUID><ID>Drop2</ID></Standard><Locked/></Values></Asset></AssetList>"#,
    );
    assert_eq!(sanitize_skin_assets(&mut skins).unwrap(), 2);
    let s = skins.to_string();
    assert!(!s.contains("<ID>Drop"));
    assert_eq!(
        s.matches("<DefaultLockedState>0</DefaultLockedState>")
            .count(),
        2
    );
    assert_eq!(sanitize_skin_assets(&mut skins).unwrap(), 2);
}

// ---------------------------------------------------------------------------
// Real retail data test
// ---------------------------------------------------------------------------

#[test]
fn real_retail_full_roundtrip_and_edits() {
    let Some(path) = retail_assets_path() else {
        eprintln!("SKIP: retail assets.xml not present");
        return;
    };
    let text = std::fs::read_to_string(&path).expect("retail assets.xml readable");
    let mut doc = Document::parse(&text).expect("retail assets.xml parses");
    let before = doc.to_string();
    let root = root(&doc);
    let assets: Vec<NodeId> = doc
        .descendants_named(root, "Asset")
        .filter(|node| {
            doc.parent(*node)
                .map(|parent| doc.name(parent) == Some("Assets"))
                .unwrap_or(false)
        })
        .collect();
    assert!(assets.len() > 10_000, "retail asset count {}", assets.len());

    // ---- 1. Round-trip every handled asset unchanged ----------------------
    let mut handled = 0usize;
    let mut item_count = 0usize;
    let mut vehicle_count = 0usize;
    let mut public_count = 0usize;
    let mut dirty_assets: Vec<String> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    for node in &assets {
        let Some(template) = asset_template_name(&doc, *node) else {
            continue;
        };
        let Some(guid) = asset_guid_value(&doc, *node) else {
            continue;
        };
        let kind = if ITEM_TEMPLATES.contains(&template.as_str()) {
            item_count += 1;
            "item"
        } else if VEHICLE_TEMPLATES.contains(&template.as_str()) {
            vehicle_count += 1;
            "vehicle"
        } else if PUBLIC_TEMPLATES.contains(&template.as_str())
            || PublicFamily::of(&template) != PublicFamily::Other
        {
            public_count += 1;
            "public"
        } else {
            continue;
        };
        handled += 1;
        let outcome: Result<bool, EditorObjectError> = match kind {
            "item" => match ItemEditor::load_node(&doc, *node) {
                Ok(mut editor) => {
                    let dirty = editor.is_dirty();
                    editor
                        .save_node(&mut doc, *node, &ItemSaveOptions::default())
                        .map(|_| dirty)
                }
                Err(error) => Err(error),
            },
            "vehicle" => match VehicleEditor::load_node(&doc, *node) {
                Ok(mut editor) => {
                    let dirty = editor.is_dirty();
                    editor
                        .save_node(&mut doc, *node, &VehicleSaveOptions::default())
                        .map(|_| dirty)
                }
                Err(error) => Err(error),
            },
            _ => match PublicEditor::load_node(&doc, *node) {
                Ok(mut editor) => {
                    let dirty = editor.is_dirty();
                    editor
                        .save_node(&mut doc, *node, &PublicSaveOptions::default())
                        .map(|_| dirty)
                }
                Err(error) => Err(error),
            },
        };
        match outcome {
            Ok(false) => {}
            Ok(true) => dirty_assets.push(format!("{kind} {template} {guid}")),
            Err(error) => errors.push(format!("{kind} {template} {guid}: {error}")),
        }
    }
    assert!(item_count >= 2_000, "item assets {item_count}");
    assert!(vehicle_count >= 100, "vehicle assets {vehicle_count}");
    assert!(public_count >= 50, "public assets {public_count}");
    assert!(handled >= 2_500, "handled assets {handled}");
    assert!(
        dirty_assets.is_empty(),
        "dirty on unchanged load: {dirty_assets:?}"
    );
    assert!(errors.is_empty(), "load/save errors: {errors:?}");
    // The strongest real-data invariant: no node was dirtied anywhere in the
    // 289 MB document by loading and saving all 2,805 handled assets.
    let after = doc.to_string();
    let changed = before.lines().zip(after.lines()).enumerate();
    let changed: Vec<_> = changed
        .filter(|(_, (old, new))| old != new)
        .take(5)
        .collect();
    assert!(
        changed.is_empty(),
        "changed by an unchanged save: {changed:?}"
    );
    assert!(before == after, "the document has another length");
    eprintln!(
        "real retail round-trip: {handled} handled assets ({item_count} item, {vehicle_count} vehicle, {public_count} public), byte-identical"
    );

    // ---- 2. Real semantic assertions (load only) --------------------------
    let ed = ItemEditor::load(&doc, "191481").expect("ItemSpecialAction 191481");
    assert_eq!(
        ed.model.item_action.action_target.as_deref(),
        Some("2001747")
    );
    assert_eq!(
        ed.model.item_action.action_duration.as_deref(),
        Some("0:02")
    );
    assert_eq!(
        ed.model.item_action.action_cooldown.as_deref(),
        Some("0:10")
    );
    let ed = ItemEditor::load(&doc, "190658").expect("GuildhouseItem 190658");
    assert_eq!(ed.model.population.input_benefits.len(), 9);
    assert_eq!(
        ed.model.population.input_benefits[0].product.as_deref(),
        Some("120020")
    );
    assert_eq!(
        ed.model.population.input_benefits[0]
            .additional_supply
            .as_deref(),
        Some("1")
    );
    let ed = ItemEditor::load(&doc, "191596").expect("ShipSpecialist 191596");
    assert_eq!(ed.model.attacker.damage_sail_ship.as_deref(), Some("1.1"));
    let ed = ItemEditor::load(&doc, "190717").expect("GuildhouseItem 190717");
    // The old loader kept only the last of three pairs in two scalar controls.
    assert_eq!(ed.model.residence.need_provides.len(), 3);
    assert_eq!(
        ed.model.residence.need_provides[2].provided_need.as_deref(),
        Some("1010214")
    );
    let ed = ItemEditor::load(&doc, "190193").expect("TownhallItem 190193");
    assert_eq!(ed.model.incident_infectable.illness.as_deref(), Some("-50"));
    assert_eq!(ed.model.incident_infectable.riot.as_deref(), Some("-50"));
    let ed = VehicleEditor::load(&doc, "100438").expect("TradeShip 100438");
    // Attribute/Amount pairing with a missing amount (defect 9).
    let attrs = &ed.model.expedition.attributes;
    assert_eq!(attrs.len(), 4);
    assert_eq!(attrs[0].attribute.as_deref(), Some("Might"));
    assert_eq!(attrs[0].amount, None);
    assert_eq!(attrs[1].attribute.as_deref(), Some("Navigation"));
    assert_eq!(attrs[1].amount.as_deref(), Some("20"));
    assert_eq!(attrs[3].attribute.as_deref(), Some("PerkSailingShip"));
    assert_eq!(attrs[3].amount.as_deref(), Some("1"));
    assert_eq!(ed.model.selectable, None);
    assert_eq!(ed.model.multi_selectable, Some(true));
    assert_eq!(ed.model.stack_limit.as_deref(), Some("50"));
    let ed = VehicleEditor::load(&doc, "101121").expect("WarShip 101121");
    assert_eq!(ed.model.walking.forward_speed, None);
    assert_eq!(ed.model.shooting_tracking, None);
    assert_eq!(
        ed.model
            .attackable
            .self_heal_paused_time_if_attacked
            .as_deref(),
        Some("60")
    );
    let ed = VehicleEditor::load(&doc, "114166").expect("AirShip 114166");
    assert_eq!(
        ed.model.costs.len(),
        4,
        "VectorElement placeholders preserved"
    );
    assert_eq!(ed.model.costs[0].ingredient, None);
    assert_eq!(
        effective_cost_ingredient(false, 0, &ed.model.costs[0]).as_deref(),
        Some("1010017")
    );
    assert_eq!(
        ed.model.model_filename.as_deref(),
        Some("data/dlc03/graphics/vehicles/airships/airships.cfg")
    );
    assert!(ed.dlc_dependencies(&doc).contains("dlc03"));
    assert_eq!(
        dlc_dependency_of_asset(&doc, "114166").as_deref(),
        Some("dlc03")
    );
    // Skin DLC dependency (SAVESKINS).
    let skin_info = SkinAssetInfo::from_document(&doc, "133393").expect("Skin 133393");
    assert_eq!(skin_info.template.as_deref(), Some("Skin"));
    assert_eq!(skin_info.dlc_dependency.as_deref(), Some("cdlc04"));
    assert_eq!(
        dlc_dependency_of_asset(&doc, "133393").as_deref(),
        Some("cdlc04")
    );

    // Passive-trade pool lookup (GETFREEGUID/GenPool, 498.../57069).
    let pool_node = asset(&doc, "190802");
    let pool_items = read_reward_pool_items(&doc, pool_node);
    assert_eq!(pool_items.len(), 5);
    assert_eq!(pool_items[0].item_link.as_deref(), Some("1010192"));
    assert_eq!(pool_items[0].weight.as_deref(), Some("25"));
    let ed = ItemEditor::load(&doc, "190664").expect("HarborOfficeItem 190664");
    assert!(ed.model.passive_trade.is_some());
    assert_eq!(
        ed.model.passive_trade.as_ref().unwrap().gen_pool.as_deref(),
        Some("190802")
    );

    // Public loading semantics.
    let ed = PublicEditor::load(&doc, "1010371").expect("Warehouse 1010371");
    assert_eq!(ed.model.storage_max.as_deref(), Some("0"));
    assert_eq!(ed.model.upgrade_guid.as_deref(), Some("100516"));
    assert_eq!(ed.model.current_tier.as_deref(), Some("1"));
    assert_eq!(ed.model.maintenances.len(), 1);
    assert_eq!(
        ed.model.maintenances[0].inactive_amount.as_deref(),
        Some("20")
    );
    let ed = PublicEditor::load(&doc, "1010516").expect("Guildhouse 1010516");
    assert_eq!(ed.model.full_satisfaction_distance.as_deref(), Some("15"));
    assert_eq!(ed.model.no_satisfaction_distance.as_deref(), Some("3"));
    assert_eq!(
        ed.model.maintenances[0].inactive_amount.as_deref(),
        Some("25")
    );
    let ed = PublicEditor::load(&doc, "100780").expect("Powerplant 100780");
    assert_eq!(ed.model.full_satisfaction_distance.as_deref(), Some("50"));
    // Fixed: effective range comes from Powerplant/IndustrializationDistance, not 100.
    assert_eq!(ed.model.no_satisfaction_distance.as_deref(), Some("35"));
    assert_eq!(ed.model.industrialization_distance.as_deref(), Some("35"));
    assert_eq!(ed.model.electricity_distance, None);
    assert_eq!(ed.model.factory_input_product.as_deref(), Some("1010566"));
    assert_eq!(ed.model.factory_input_storage.as_deref(), Some("100"));
    assert_eq!(ed.model.public_service_output_product, None);
    let ed = PublicEditor::load(&doc, "1010462").expect("CityInstitution 1010462");
    assert_eq!(ed.model.resolver_kind, ResolverKind::Police);
    assert_eq!(ed.model.resolver_unit.as_deref(), Some("100581"));
    assert_eq!(ed.model.resolver_unit_count.as_deref(), Some("1"));
    assert_eq!(ed.model.resolvable_incidents.as_deref(), Some("Riot"));
    assert_eq!(ed.model.services[2].value.as_deref(), Some("-7"));
    assert_eq!(ed.model.services[2].distance.as_deref(), Some("15"));
    let ed = PublicEditor::load(&doc, "1010358").expect("PublicServiceBuilding 1010358");
    assert_eq!(ed.model.full_satisfaction_distance.as_deref(), Some("30"));
    assert_eq!(ed.model.no_satisfaction_distance.as_deref(), Some("60"));
    assert_eq!(
        ed.model.public_service_output_product.as_deref(),
        Some("1010349")
    );
    let ed = PublicEditor::load(&doc, "114751").expect("Heater_Arctic 114751");
    assert!(ed.model.region.arctic);
    assert_eq!(ed.model.factory_input_product.as_deref(), Some("1010226"));
    assert_eq!(ed.model.heat_range, None);
    assert_eq!(ed.model.full_satisfaction_distance.as_deref(), Some("50"));
    let ed = PublicEditor::load(&doc, "1010470").expect("CultureBuilding 1010470");
    assert_eq!(ed.model.full_satisfaction_distance.as_deref(), Some("0"));
    assert_eq!(ed.model.no_satisfaction_distance.as_deref(), Some("500"));
    assert_eq!(ed.model.culture_kind, CultureKind::Zoo);
    let ed = PublicEditor::load(&doc, "1010520").expect("Shipyard 1010520");
    assert_eq!(ed.model.shipyard.as_ref().unwrap().vehicles.len(), 6);
    assert_eq!(
        ed.model.shipyard.as_ref().unwrap().yard_guid.as_deref(),
        Some("1010520")
    );
    let ed = PublicEditor::load(&doc, "100781").expect("HarborWarehouseStrategic 100781");
    assert_eq!(ed.model.family(), PublicFamily::Warehouse);
    assert_eq!(ed.model.upgrade_guid, None);
    assert_eq!(ed.model.storage_max.as_deref(), Some("500"));
    let ed = PublicEditor::load(&doc, "601463").expect("DocklandStorageModule 601463");
    assert_eq!(ed.model.costs.len(), 6);
    assert_eq!(ed.model.costs[0].ingredient, None);
    assert_eq!(ed.model.maintenances[0].amount.as_deref(), Some("25"));
    assert_eq!(
        ed.model.maintenances[0].inactive_amount.as_deref(),
        Some("10")
    );
    let ed = PublicEditor::load(&doc, "112685").expect("Monument_with_Shipyard 112685");
    assert_eq!(ed.model.family(), PublicFamily::Shipyard);
    assert!(
        ed.model.shipyard.is_none(),
        "empty <Shipyard/> has no AssemblyOptions"
    );
    assert_eq!(ed.model.mandatory_industrialization, None);

    // ---- 3. Real edits ----------------------------------------------------
    // 3a. ItemSpecialAction: fixed target names, duration, clearing.
    {
        let mut ed = ItemEditor::load(&doc, "191481").unwrap();
        ed.model.item_action.action_scope = Some("Target".into());
        ed.model.item_action.action_target = Some("2001750".into());
        ed.model.item_action.action_duration = Some("0:03".into());
        ed.model.item_action.action_cooldown = Some("0:08".into());
        ed.model.item_action.charges = Some("4".into());
        ed.model.item_action.can_end_item_action = true;
        ed.model.item_action.is_destroyed_after_cooldown = true;
        ed.model.item_action.stop_movement_on_interaction = true;
        let rep = ed.save(&mut doc, &ItemSaveOptions::default()).unwrap();
        assert!(rep.changed);
        let node = asset(&doc, "191481");
        assert_eq!(
            text_at(&doc, node, &["Values", "ItemAction", "ActionScope"]).as_deref(),
            Some("Target")
        );
        assert_eq!(
            text_at(&doc, node, &["Values", "ItemAction", "ActionTarget"]).as_deref(),
            Some("2001750")
        );
        assert_eq!(
            text_at(&doc, node, &["Values", "ItemAction", "ActionDuration"]).as_deref(),
            Some("3000")
        );
        assert_eq!(
            text_at(&doc, node, &["Values", "ItemAction", "ActionCooldown"]).as_deref(),
            Some("8000")
        );
        assert_eq!(
            text_at(&doc, node, &["Values", "ItemAction", "Charges"]).as_deref(),
            Some("4")
        );
        assert_eq!(
            text_at(&doc, node, &["Values", "ItemAction", "CanEndItemAction"]).as_deref(),
            Some("1")
        );
        assert!(doc.descendants_named(node, "ItemTarget").next().is_none());
        assert!(doc.descendants_named(node, "ItemScope").next().is_none());
        assert!(
            doc.descendants_named(node, "ActionDuration")
                .next()
                .is_some()
        );
    }
    // 3b. GuildhouseItem 190658: per-product input benefits, residents shape.
    {
        let mut ed = ItemEditor::load(&doc, "190658").unwrap();
        ed.model.population.input_benefits[0].additional_supply = Some("7".into());
        ed.model.population.residents_upgrade = Some("25".into());
        ed.save(&mut doc, &ItemSaveOptions::default()).unwrap();
        let node = asset(&doc, "190658");
        assert_eq!(
            descendants_with_text(&doc, node, "AdditionalSupply", "7"),
            1
        );
        assert_eq!(
            descendants_with_text(&doc, node, "AdditionalSupply", "1"),
            8
        );
        // Single-level ResidentsUpgrade (the old saver wrote it nested twice).
        let residents = doc
            .descendants_named(node, "ResidentsUpgrade")
            .next()
            .expect("ResidentsUpgrade");
        assert_eq!(text_at(&doc, residents, &["Value"]).as_deref(), Some("25"));
        assert_eq!(
            text_at(&doc, residents, &["Percental"]).as_deref(),
            Some("1")
        );
        assert!(
            doc.descendants_named(residents, "ResidentsUpgrade")
                .next()
                .is_none()
        );
        // The sibling products are still all present.
        assert_eq!(descendants_with_text(&doc, node, "Product", "120020"), 1);
        assert_eq!(descendants_with_text(&doc, node, "Product", "1010258"), 1);
    }
    // 3c. ShipSpecialist 191596: SteamShip + independent LineOfSightRange.
    {
        let mut ed = ItemEditor::load(&doc, "191596").unwrap();
        ed.model.attacker.damage_steam_ship = Some("2".into());
        ed.model.attacker.attack_range = Some("10".into());
        ed.model.attacker.line_of_sight_range = Some("30".into());
        ed.save(&mut doc, &ItemSaveOptions::default()).unwrap();
        let node = asset(&doc, "191596");
        assert_eq!(
            text_at(
                &doc,
                node,
                &[
                    "Values",
                    "AttackerUpgrade",
                    "DamageFactor",
                    "SteamShip",
                    "Factor"
                ]
            )
            .as_deref(),
            Some("2")
        );
        assert!(
            doc.descendants_named(node, "DamageSteamShip")
                .next()
                .is_none()
        );
        assert_eq!(
            text_at(
                &doc,
                node,
                &[
                    "Values",
                    "AttackerUpgrade",
                    "LineOfSightRangeUpgrade",
                    "Value"
                ]
            )
            .as_deref(),
            Some("30")
        );
        assert_eq!(
            text_at(
                &doc,
                node,
                &["Values", "AttackerUpgrade", "AttackRangeUpgrade", "Value"]
            )
            .as_deref(),
            Some("10")
        );
        assert_eq!(
            text_at(
                &doc,
                node,
                &[
                    "Values",
                    "AttackerUpgrade",
                    "LineOfSightRangeUpgrade",
                    "Percental"
                ]
            )
            .as_deref(),
            Some("1")
        );
    }
    // 3d. TownhallItem 190193: scaled incident values write Percental=1.
    {
        let mut ed = ItemEditor::load(&doc, "190193").unwrap();
        assert_eq!(ed.model.incident_infectable.illness.as_deref(), Some("-50"));
        ed.model.incident_infectable.illness = Some("-30".into());
        ed.save(&mut doc, &ItemSaveOptions::default()).unwrap();
        let node = asset(&doc, "190193");
        assert_eq!(
            text_at(
                &doc,
                node,
                &[
                    "Values",
                    "IncidentInfectableUpgrade",
                    "IncidentIllnessIncreaseUpgrade",
                    "Value"
                ]
            )
            .as_deref(),
            Some("-30")
        );
        assert_eq!(
            text_at(
                &doc,
                node,
                &[
                    "Values",
                    "IncidentInfectableUpgrade",
                    "IncidentIllnessIncreaseUpgrade",
                    "Percental"
                ]
            )
            .as_deref(),
            Some("1")
        );
    }
    // 3e. TradeShip 100438: flags, skins, expedition amount, cargo, projectile.
    {
        let mut ed = VehicleEditor::load(&doc, "100438").unwrap();
        ed.model.expedition.attributes[0].amount = Some("15".into());
        ed.model.multi_selectable = Some(false);
        ed.model.skins.push("133405".into());
        ed.model.stack_limit = Some("100".into());
        ed.model.projectile_asset = Some("11478".into());
        let rep = ed.save(&mut doc, &VehicleSaveOptions::default()).unwrap();
        assert!(rep.changed);
        let node = asset(&doc, "100438");
        assert_eq!(
            text_at(&doc, node, &["Values", "Selection", "MultiSelectable"]).as_deref(),
            Some("0")
        );
        assert!(text_at(&doc, node, &["Values", "Selection", "Selectable"]).is_none());
        assert_eq!(
            text_at(
                &doc,
                node,
                &["Values", "Object", "Skins", "DefaultSkinName"]
            )
            .as_deref(),
            Some("100438")
        );
        assert_eq!(doc.descendants_named(node, "SkinAssetGuid").count(), 3);
        assert_eq!(
            text_at(&doc, node, &["Values", "ItemContainer", "StackLimit"]).as_deref(),
            Some("100")
        );
        assert_eq!(
            text_at(&doc, node, &["Values", "Attacker", "ProjectileAsset"]).as_deref(),
            Some("11478")
        );
        // First expedition attribute now has an amount; the rest keep theirs.
        let amounts: Vec<String> = doc
            .descendants_named(node, "Amount")
            .filter_map(|id| doc.text_content(id).map(|t| t.trim().to_string()))
            .collect();
        assert!(amounts.contains(&"15".to_string()));
        assert!(amounts.contains(&"20".to_string()));
    }
    // 3f. WarShip 101121: no absent walking fields/Selectable injected;
    // ShootingTracking added on a base-damage edit; seconds -> milliseconds.
    {
        let mut ed = VehicleEditor::load(&doc, "101121").unwrap();
        ed.model.attacker.base_damage = Some("200".into());
        ed.model.attackable.self_heal_paused_time_if_attacked = Some("45".into());
        ed.model.walking.forward_speed = Some("5.5".into());
        ed.save(&mut doc, &VehicleSaveOptions::default()).unwrap();
        let node = asset(&doc, "101121");
        assert_eq!(
            text_at(&doc, node, &["Values", "Attacker", "BaseDamage"]).as_deref(),
            Some("200")
        );
        assert_eq!(
            text_at(&doc, node, &["Values", "Attacker", "ShootingTracking"]).as_deref(),
            Some("Front")
        );
        assert_eq!(
            text_at(
                &doc,
                node,
                &["Values", "Attackable", "SelfHealPausedTimeIfAttacked"]
            )
            .as_deref(),
            Some("45000")
        );
        assert_eq!(
            text_at(&doc, node, &["Values", "Walking", "ForwardSpeed"]).as_deref(),
            Some("5.5")
        );
        assert!(text_at(&doc, node, &["Values", "Walking", "TurnSpeedInPlace"]).is_none());
        assert!(text_at(&doc, node, &["Values", "Selection", "Selectable"]).is_none());
        assert!(text_at(&doc, node, &["Values", "ItemContainer", "StackLimit"]).is_none());
    }
    // 3g. AirShip 114166: editing a cost amount keeps VectorElement, adds no
    // default Ingredient; influence data preserved.
    {
        let mut ed = VehicleEditor::load(&doc, "114166").unwrap();
        ed.model.costs[0].amount = Some("30".into());
        ed.save(&mut doc, &VehicleSaveOptions::default()).unwrap();
        let node = asset(&doc, "114166");
        // 4 cost placeholders + 2 variation inheritance nodes remain.
        assert_eq!(doc.descendants_named(node, "VectorElement").count(), 6);
        // Real 114166 has no `InfluenceCostType` (only `InfluenceCostPoints=6`,
        // same as the legacy vehicle form which has no cost-type button); an
        // unrelated cost edit must not invent one and must keep the points.
        assert!(text_at(&doc, node, &["Values", "Cost", "InfluenceCostType"]).is_none());
        assert_eq!(
            text_at(&doc, node, &["Values", "Cost", "InfluenceCostPoints"]).as_deref(),
            Some("6")
        );
        assert_eq!(
            text_at(&doc, node, &["Values", "Cost", "Costs", "Item", "Amount"]).as_deref(),
            Some("30")
        );
        // The edited first item still has no Ingredient (no default material
        // was materialised); its sibling VectorElement is preserved.
        assert!(
            text_at(
                &doc,
                node,
                &["Values", "Cost", "Costs", "Item", "Ingredient"]
            )
            .is_none()
        );
        assert!(
            doc.descendants_named(node, "Cost")
                .next()
                .and_then(|cost| doc.children_named(cost, "Costs").next())
                .and_then(|costs| doc.children_named(costs, "Item").next())
                .and_then(|item| doc.child(item, "VectorElement"))
                .is_some()
        );
    }
    // 3h. Warehouse 1010371: maintenance untouched, no logistic injection.
    {
        let mut ed = PublicEditor::load(&doc, "1010371").unwrap();
        ed.model.storage_max = Some("500".into());
        let rep = ed.save(&mut doc, &PublicSaveOptions::default()).unwrap();
        assert!(rep.changed);
        let node = asset(&doc, "1010371");
        assert_eq!(
            text_at(
                &doc,
                node,
                &["Values", "Warehouse", "WarehouseStorage", "StorageMax"]
            )
            .as_deref(),
            Some("500")
        );
        assert_eq!(
            text_at(
                &doc,
                node,
                &[
                    "Values",
                    "Maintenance",
                    "Maintenances",
                    "Item",
                    "InactiveAmount"
                ]
            )
            .as_deref(),
            Some("20")
        );
        assert!(text_at(&doc, node, &["Values", "LogisticNode", "PathLayers"]).is_none());
        assert!(text_at(&doc, node, &["Values", "Building", "TerrainType"]).is_none());
    }
    // 3i. Guildhouse 1010516: guildhouse range/count/overlap; EffectForward plan;
    // maintenance 50/50 must not be halved.
    {
        let mut ed = PublicEditor::load(&doc, "1010516").unwrap();
        ed.model.full_satisfaction_distance = Some("25".into());
        ed.model.no_satisfaction_distance = Some("2".into());
        ed.model.overlap_none = true;
        let rep = ed.save(&mut doc, &PublicSaveOptions::default()).unwrap();
        assert!(rep.changed);
        let node = asset(&doc, "1010516");
        assert_eq!(
            text_at(
                &doc,
                node,
                &["Values", "ItemContainer", "SocketScopeRadius"]
            )
            .as_deref(),
            Some("25")
        );
        assert_eq!(
            text_at(&doc, node, &["Values", "ItemContainer", "SocketCount"]).as_deref(),
            Some("2")
        );
        assert_eq!(
            text_at(
                &doc,
                node,
                &[
                    "Values",
                    "ItemContainer",
                    "SocketScopeRadiusOverlapCategory"
                ]
            )
            .as_deref(),
            Some("none")
        );
        assert!(text_at(&doc, node, &["Values", "LogisticNode", "PathLayers"]).is_none());
        assert_eq!(
            text_at(
                &doc,
                node,
                &[
                    "Values",
                    "Maintenance",
                    "Maintenances",
                    "Item",
                    "InactiveAmount"
                ]
            )
            .as_deref(),
            Some("25")
        );
        // EffectForward companion fix for the hard-coded GUID (61017–61024).
        assert_eq!(rep.companion_modops.len(), 2, "{:?}", rep.companion_modops);
        assert_eq!(rep.companion_modops[0].op_type, "remove");
        assert_eq!(
            rep.companion_modops[0].guid,
            "249965,269198,269203,269204,269205,269492,269493,269494,269495,269496,269497,269498,269499,269500,269501,269701,269702,269703,269704,269705,269706,269707,269708,269709,269710,269711,269712,269713,269714,269715,279502"
        );
        assert!(
            rep.companion_modops[1]
                .payload
                .contains("<ForwardEffectRange>25</ForwardEffectRange>")
        );
    }
    // 3j. Powerplant 100780: input edit keeps PublicServiceOutputs absent and
    // the powerplant distance; editing the range writes all three fields.
    {
        let mut ed = PublicEditor::load(&doc, "100780").unwrap();
        ed.model.factory_input_product = Some("1010567".into());
        ed.model.factory_input_amount = Some("2".into());
        let rep = ed.save(&mut doc, &PublicSaveOptions::default()).unwrap();
        assert!(rep.changed);
        let node = asset(&doc, "100780");
        assert_eq!(
            text_at(
                &doc,
                node,
                &["Values", "FactoryBase", "FactoryInputs", "Item", "Product"]
            )
            .as_deref(),
            Some("1010567")
        );
        assert_eq!(
            text_at(
                &doc,
                node,
                &["Values", "Powerplant", "IndustrializationDistance"]
            )
            .as_deref(),
            Some("35")
        );
        assert!(
            text_at(
                &doc,
                node,
                &["Values", "PublicService", "PublicServiceOutputs"]
            )
            .is_none()
        );
        let mut ed = PublicEditor::load(&doc, "100780").unwrap();
        ed.model.no_satisfaction_distance = Some("40".into());
        ed.save(&mut doc, &PublicSaveOptions::default()).unwrap();
        let node = asset(&doc, "100780");
        assert_eq!(
            text_at(
                &doc,
                node,
                &["Values", "PublicService", "NoSatisfactionDistance"]
            )
            .as_deref(),
            Some("40")
        );
        assert_eq!(
            text_at(
                &doc,
                node,
                &["Values", "Powerplant", "IndustrializationDistance"]
            )
            .as_deref(),
            Some("40")
        );
        assert_eq!(
            text_at(&doc, node, &["Values", "Powerplant", "ElectricityDistance"]).as_deref(),
            Some("40")
        );
        // Terrain/region were never injected.
        assert!(text_at(&doc, node, &["Values", "Building", "TerrainType"]).is_none());
        assert_eq!(
            text_at(&doc, node, &["Values", "Building", "AssociatedRegions"]).as_deref(),
            Some("Moderate")
        );
    }
    // 3k. CityInstitution 1010462: count-only keeps identity; type change
    // rewrites identity; explosion excluded from incidents.
    {
        let mut ed = PublicEditor::load(&doc, "1010462").unwrap();
        ed.model.resolver_unit_count = Some("3".into());
        ed.save(&mut doc, &PublicSaveOptions::default()).unwrap();
        let node = asset(&doc, "1010462");
        assert_eq!(
            text_at(
                &doc,
                node,
                &["Values", "IncidentResolver", "ResolverUnitCount"]
            )
            .as_deref(),
            Some("3")
        );
        // Identity text untouched by a count-only edit (defect 43).
        assert_eq!(
            text_at(
                &doc,
                node,
                &["Values", "IncidentResolver", "DuringConstructionText"]
            )
            .as_deref(),
            Some("17464")
        );
        assert_eq!(
            text_at(&doc, node, &["Values", "IncidentResolver", "ResolverUnit"]).as_deref(),
            Some("100581")
        );
        assert_eq!(
            text_at(
                &doc,
                node,
                &["Values", "IncidentResolver", "ResolvableIncidents"]
            )
            .as_deref(),
            Some("Riot")
        );

        let mut ed = PublicEditor::load(&doc, "1010462").unwrap();
        ed.model.resolver_kind = ResolverKind::Hospital;
        ed.model.services[0] = ServiceInfluence {
            value: Some("-5".into()),
            distance: Some("10".into()),
        };
        ed.model.services[3] = ServiceInfluence {
            value: Some("5".into()),
            distance: Some("5".into()),
        };
        ed.save(&mut doc, &PublicSaveOptions::default()).unwrap();
        let node = asset(&doc, "1010462");
        assert_eq!(
            text_at(&doc, node, &["Values", "IncidentResolver", "ResolverUnit"]).as_deref(),
            Some("100583")
        );
        assert_eq!(
            text_at(&doc, node, &["Values", "IncidentResolver", "SpecialUnit"]).as_deref(),
            Some("100584")
        );
        assert_eq!(
            text_at(
                &doc,
                node,
                &["Values", "IncidentResolver", "ResolvableIncidents"]
            )
            .as_deref(),
            Some("Illness;Riot")
        );
        assert_eq!(
            text_at(
                &doc,
                node,
                &["Values", "IncidentResolver", "DuringConstructionText"]
            )
            .as_deref(),
            Some("15224")
        );
        assert_eq!(
            text_at(
                &doc,
                node,
                &["Values", "IncidentResolver", "DuringIncidentHeadline"]
            )
            .as_deref(),
            Some("3781")
        );
        assert_eq!(
            text_at(
                &doc,
                node,
                &["Values", "IncidentResolver", "ActionButtonText"]
            )
            .as_deref(),
            Some("3690")
        );
        assert_eq!(
            text_at(
                &doc,
                node,
                &["Values", "IncidentResolver", "DuringIncidentHeadlineIcon"]
            )
            .as_deref(),
            Some("501922")
        );
        // Explosion is saved as an influence but excluded from the incident list.
        assert_eq!(
            text_at(
                &doc,
                node,
                &[
                    "Values",
                    "IncidentInfluencer",
                    "Influence",
                    "Explosion",
                    "Influence"
                ]
            )
            .as_deref(),
            Some("5")
        );
        assert_eq!(
            text_at(
                &doc,
                node,
                &[
                    "Values",
                    "IncidentInfluencer",
                    "Influence",
                    "Illness",
                    "Distance"
                ]
            )
            .as_deref(),
            Some("10")
        );
        assert!(
            text_at(
                &doc,
                node,
                &["Values", "IncidentInfluencer", "Influence", "Fire"]
            )
            .is_none()
        );
    }
    // 3l. PublicServiceBuilding 1010358: ranges and output product.
    {
        let mut ed = PublicEditor::load(&doc, "1010358").unwrap();
        ed.model.full_satisfaction_distance = Some("40".into());
        ed.model.no_satisfaction_distance = Some("80".into());
        ed.model.public_service_output_product = Some("1010350".into());
        let rep = ed.save(&mut doc, &PublicSaveOptions::default()).unwrap();
        assert!(rep.changed);
        let node = asset(&doc, "1010358");
        assert_eq!(
            text_at(
                &doc,
                node,
                &["Values", "PublicService", "FullSatisfactionDistance"]
            )
            .as_deref(),
            Some("40")
        );
        assert_eq!(
            text_at(
                &doc,
                node,
                &["Values", "PublicService", "NoSatisfactionDistance"]
            )
            .as_deref(),
            Some("80")
        );
        assert_eq!(
            text_at(
                &doc,
                node,
                &[
                    "Values",
                    "PublicService",
                    "PublicServiceOutputs",
                    "Item",
                    "Product"
                ]
            )
            .as_deref(),
            Some("1010350")
        );
        // No logistic/tarrain/region injection for a public-service building.
        assert!(text_at(&doc, node, &["Values", "LogisticNode", "PathLayers"]).is_none());
        assert!(text_at(&doc, node, &["Values", "Building", "TerrainType"]).is_none());
    }
    // 3m. Heater_Arctic 114751: heat range added from the full-satisfaction field.
    {
        let mut ed = PublicEditor::load(&doc, "114751").unwrap();
        ed.model.full_satisfaction_distance = Some("65".into());
        ed.save(&mut doc, &PublicSaveOptions::default()).unwrap();
        let node = asset(&doc, "114751");
        assert_eq!(
            text_at(&doc, node, &["Values", "HeatProvider", "HeatRange"]).as_deref(),
            Some("65")
        );
        assert_eq!(
            text_at(
                &doc,
                node,
                &["Values", "FactoryBase", "FactoryInputs", "Item", "Product"]
            )
            .as_deref(),
            Some("1010226")
        );
        // Existing TransporterCountMax preserved (was already 1).
        assert_eq!(
            text_at(
                &doc,
                node,
                &["Values", "LogisticNode", "TransporterCountMax"]
            )
            .as_deref(),
            Some("1")
        );
    }
    // 3n. CultureBuilding 1010470: module radius and connector limit.
    {
        let mut ed = PublicEditor::load(&doc, "1010470").unwrap();
        ed.model.full_satisfaction_distance = Some("12".into());
        ed.model.no_satisfaction_distance = Some("6".into());
        let rep = ed.save(&mut doc, &PublicSaveOptions::default()).unwrap();
        assert!(rep.changed);
        let node = asset(&doc, "1010470");
        assert_eq!(
            text_at(&doc, node, &["Values", "ModuleOwner", "ModuleBuildRadius"]).as_deref(),
            Some("12")
        );
        assert_eq!(
            text_at(
                &doc,
                node,
                &[
                    "Values",
                    "ModuleOwner",
                    "ModuleLimits",
                    "Connector",
                    "Limit"
                ]
            )
            .as_deref(),
            Some("6")
        );
        assert!(text_at(&doc, node, &["Values", "LogisticNode", "PathLayers"]).is_none());
        assert_eq!(
            text_at(&doc, node, &["Values", "Building", "AssociatedRegions"]).as_deref(),
            Some("Moderate")
        );
    }
    // 3o. Shipyard 1010520: mandatory industrialization + assembly list.
    {
        let mut ed = PublicEditor::load(&doc, "1010520").unwrap();
        ed.model.mandatory_industrialization = Some(true);
        ed.model
            .shipyard
            .as_mut()
            .unwrap()
            .vehicles
            .push("114166".into());
        let rep = ed.save(&mut doc, &PublicSaveOptions::default()).unwrap();
        assert!(rep.changed);
        let node = asset(&doc, "1010520");
        assert_eq!(
            text_at(
                &doc,
                node,
                &["Values", "Industrializable", "MandatoryIndustrialization"]
            )
            .as_deref(),
            Some("1")
        );
        let vehicles: Vec<String> = doc
            .descendants_named(node, "Vehicle")
            .filter_map(|id| doc.text_content(id).map(|t| t.trim().to_string()))
            .collect();
        assert_eq!(vehicles.len(), 7, "{vehicles:?}");
        assert!(vehicles.contains(&"114166".to_string()));
        // Terrain and region of the real shipyard are preserved, not injected.
        assert_eq!(
            text_at(&doc, node, &["Values", "Building", "TerrainType"]).as_deref(),
            Some("Water_Including_Coast")
        );
        assert!(text_at(&doc, node, &["Values", "LogisticNode", "PathLayers"]).is_none());
    }
    // 3p. HarborWarehouseStrategic 100781: next GUID on empty Upgradable creates
    // an UpgradeCost from the (effective) ingredient controls.
    {
        let mut ed = PublicEditor::load(&doc, "100781").unwrap();
        ed.model.upgrade_guid = Some("1010518".into());
        let rep = ed.save(&mut doc, &PublicSaveOptions::default()).unwrap();
        assert!(rep.changed);
        let node = asset(&doc, "100781");
        assert_eq!(
            text_at(&doc, node, &["Values", "Upgradable", "NextGUID"]).as_deref(),
            Some("1010518")
        );
        let upgrade_costs: Vec<String> = doc
            .descendants_named(node, "UpgradeCost")
            .flat_map(|cost| doc.children_named(cost, "Item"))
            .filter_map(|item| {
                Some(format!(
                    "{}:{}",
                    doc.child_text(item, "Ingredient")?.trim(),
                    doc.child_text(item, "Amount")?.trim()
                ))
            })
            .collect();
        assert_eq!(
            upgrade_costs,
            vec![
                "1010017:20000",
                "1010196:40",
                "1010205:50",
                "1010218:40",
                "1010207:30",
                "1010202:30"
            ],
            "{upgrade_costs:?}"
        );
    }
    // 3q. DocklandStorageModule 601463: cost edit preserves VectorElement,
    // maintenance 25/10 is not re-halved.
    {
        let mut ed = PublicEditor::load(&doc, "601463").unwrap();
        ed.model.costs[0].amount = Some("6000".into());
        let rep = ed.save(&mut doc, &PublicSaveOptions::default()).unwrap();
        assert!(rep.changed);
        let node = asset(&doc, "601463");
        assert!(doc.descendants_named(node, "VectorElement").count() >= 6);
        assert_eq!(
            text_at(&doc, node, &["Values", "Cost", "Costs", "Item", "Amount"]).as_deref(),
            Some("6000")
        );
        assert_eq!(
            text_at(
                &doc,
                node,
                &[
                    "Values",
                    "Maintenance",
                    "Maintenances",
                    "Item",
                    "InactiveAmount"
                ]
            )
            .as_deref(),
            Some("10")
        );
    }
    // 3r. HarborDepot 1010519: upgrade creation with only three amounts present.
    {
        let mut ed = PublicEditor::load(&doc, "1010519").unwrap();
        assert_eq!(ed.model.upgrade_guid, None);
        ed.model.upgrade_guid = Some("1010518".into());
        ed.model.storage_max = Some("60".into());
        let rep = ed.save(&mut doc, &PublicSaveOptions::default()).unwrap();
        assert!(rep.changed);
        let node = asset(&doc, "1010519");
        assert_eq!(
            text_at(&doc, node, &["Values", "Upgradable", "NextGUID"]).as_deref(),
            Some("1010518")
        );
        let amounts: Vec<String> = doc
            .descendants_named(node, "UpgradeCost")
            .flat_map(|cost| doc.children_named(cost, "Item"))
            .filter_map(|item| doc.child_text(item, "Amount").map(|t| t.trim().to_string()))
            .collect();
        assert_eq!(amounts, vec!["5000", "20", "20"]);
        assert_eq!(
            text_at(
                &doc,
                node,
                &["Values", "Warehouse", "WarehouseStorage", "StorageMax"]
            )
            .as_deref(),
            Some("60")
        );
    }
    // 3s. Monument_with_Shipyard 112685: configuring a shipyard creates the
    // AssemblyOptions list and MandatoryIndustrialization.
    {
        let mut ed = PublicEditor::load(&doc, "112685").unwrap();
        ed.model.mandatory_industrialization = Some(true);
        ed.model.shipyard = Some(ShipyardState {
            yard_guid: Some("112685".into()),
            vehicles: vec!["100438".into(), "100437".into()],
        });
        let rep = ed.save(&mut doc, &PublicSaveOptions::default()).unwrap();
        assert!(rep.changed);
        let node = asset(&doc, "112685");
        assert_eq!(
            text_at(
                &doc,
                node,
                &["Values", "Industrializable", "MandatoryIndustrialization"]
            )
            .as_deref(),
            Some("1")
        );
        let vehicles: Vec<String> = doc
            .descendants_named(node, "Vehicle")
            .filter_map(|id| doc.text_content(id).map(|t| t.trim().to_string()))
            .collect();
        assert_eq!(vehicles, vec!["100438", "100437"]);
    }
    // 3t. WorkforceConnector 101642: region edit + workforce ModOp.
    {
        let mut ed = PublicEditor::load(&doc, "101642").unwrap();
        assert_eq!(ed.model.region, RegionFlags::default());
        ed.model.region.colony01 = true;
        ed.model.region.arctic = true;
        let rep = ed.save(&mut doc, &PublicSaveOptions::default()).unwrap();
        assert!(rep.changed);
        let node = asset(&doc, "101642");
        assert_eq!(
            text_at(&doc, node, &["Values", "Building", "AssociatedRegions"]).as_deref(),
            Some("Colony01;Arctic")
        );
        assert_eq!(rep.companion_modops.len(), 1);
        let mo = &rep.companion_modops[0];
        assert_eq!(mo.op_type, "add");
        assert_eq!(mo.guid, "501065");
        assert_eq!(
            mo.path,
            "/Values/ObjectmenuCommuterHarbourScene/WorkforceToRegion"
        );
        assert!(mo.payload.contains("<Colony01><WorkforceList>"));
        assert!(mo.payload.contains("<Arctic><WorkforceList>"));
        assert!(!mo.payload.contains("<Africa>"));
    }
    // 3u. Passive trade on HarborOfficeItem 190664 + real pool 190802.
    {
        let pool_items = read_reward_pool_items(&doc, asset(&doc, "190802"));
        let mut ed = ItemEditor::load(&doc, "190664").unwrap();
        ed.attach_passive_pool_items(pool_items);
        assert_eq!(ed.model.passive_trade.as_ref().unwrap().pool_items.len(), 5);
        let before = ed.model.clone();
        ed.save(&mut doc, &ItemSaveOptions::default()).unwrap();
        assert_eq!(ed.model, before, "unchanged attached pool must be a no-op");
        let rep = ed.save(&mut doc, &ItemSaveOptions::default()).unwrap();
        assert!(!rep.changed);
        ed.model.passive_trade.as_mut().unwrap().probability = Some("20".into());
        ed.model
            .passive_trade
            .as_mut()
            .unwrap()
            .pool_items
            .push(RewardPoolItem {
                item_link: Some("1010193".into()),
                ..Default::default()
            });
        let options = ItemSaveOptions {
            new_pool_guid: Some("1400000999".into()),
            ..Default::default()
        };
        let rep = ed.save(&mut doc, &options).unwrap();
        assert!(rep.changed);
        let node = asset(&doc, "190664");
        assert_eq!(
            text_at(
                &doc,
                node,
                &["Values", "PassiveTradeGoodGenUpgrade", "GenProbability"]
            )
            .as_deref(),
            Some("20")
        );
        assert_eq!(
            text_at(
                &doc,
                node,
                &["Values", "PassiveTradeGoodGenUpgrade", "GenPool"]
            )
            .as_deref(),
            Some("1400000999")
        );
        assert_eq!(rep.companion_modops.len(), 1);
        let mo = &rep.companion_modops[0];
        assert_eq!(mo.op_type, "addnextSibling");
        assert_eq!(mo.guid, "193483");
        assert!(mo.payload.contains("<GUID>1400000999</GUID>"));
        assert!(
            mo.payload.contains("<Weight>16</Weight>"),
            "100/6 for the new entry"
        );
    }
    // 3v. SAVESKINS post-processing on all real Skin assets (59685–59688).
    {
        let count = sanitize_skin_assets(&mut doc).unwrap();
        assert!(count > 0, "skin assets sanitized");
        let node = asset(&doc, "133393");
        assert!(text_at(&doc, node, &["Values", "Standard", "ID"]).is_none());
        assert_eq!(
            text_at(&doc, node, &["Values", "Locked", "DefaultLockedState"]).as_deref(),
            Some("0")
        );
        // Idempotent on a second pass.
        let again = sanitize_skin_assets(&mut doc).unwrap();
        assert_eq!(again, count);
    }
}
