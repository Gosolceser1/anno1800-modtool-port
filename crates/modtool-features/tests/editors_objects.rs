//! Tests for the Item / Ship editor backend port.
//!
//! Synthetic fixtures cover every field group, the fixed AutoIt defects and
//! the cross-asset plan builders.  The real-data test reads the live retail
//! extraction (`target/retail-live/data/config/export/main/asset/assets.xml`)
//! and skips gracefully when it is not present: it round-trips all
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
    let mut item_count = 0usize;
    let mut dirty_assets: Vec<String> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    for node in &assets {
        let Some(template) = asset_template_name(&doc, *node) else {
            continue;
        };
        let Some(guid) = asset_guid_value(&doc, *node) else {
            continue;
        };
        if !ITEM_TEMPLATES.contains(&template.as_str()) {
            continue;
        }
        item_count += 1;
        let outcome = ItemEditor::load_node(&doc, *node).and_then(|mut editor| {
            let dirty = editor.is_dirty();
            editor
                .save_node(&mut doc, *node, &ItemSaveOptions::default())
                .map(|_| dirty)
        });
        match outcome {
            Ok(false) => {}
            Ok(true) => dirty_assets.push(format!("{template} {guid}")),
            Err(error) => errors.push(format!("{template} {guid}: {error}")),
        }
    }
    assert!(item_count >= 2_000, "item assets {item_count}");
    assert!(
        dirty_assets.is_empty(),
        "dirty on unchanged load: {dirty_assets:?}"
    );
    assert!(errors.is_empty(), "load/save errors: {errors:?}");
    // The strongest real-data invariant: no node was dirtied anywhere in the
    // 289 MB document by loading and saving all handled assets.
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
}
