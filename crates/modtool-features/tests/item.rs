//! Reading and writing of items (`LOADITEMXML_INTERNAL`, `SAVEITEM`).

use modtool_core::asset_xml::Document;
use modtool_features::item::*;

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

const VALUES: &str = "ModOps/ModOp[1]/Asset/Values";

fn item(xml: &str) -> ItemModel {
    ItemModel::read(&Document::parse(xml).unwrap()).unwrap()
}

/// The mod file around an asset, without the space between its elements.
fn mod_file(xml: &str) -> Document {
    let xml: String = xml.lines().map(str::trim).collect();
    Document::parse(&format!("<ModOps><ModOp>{xml}</ModOp></ModOps>")).unwrap()
}

/// `model` written over `xml`.
fn saved(xml: &str, model: &ItemModel) -> Document {
    let mut document = mod_file(xml);
    model.write(&mut document, "1400000009").unwrap();
    document
}

fn some(value: &str) -> Option<String> {
    Some(value.to_owned())
}

/// The names of the elements below `path`.
fn names(document: &Document, path: &str) -> Vec<String> {
    let nodes = document.select(&format!("{path}/*"));
    let names = nodes.into_iter().filter_map(|node| document.name(node));
    names.map(str::to_owned).collect()
}

/// The asset of a mod file as a document of its own.
fn asset(document: &Document) -> ItemModel {
    let node = document.select("ModOps/ModOp[1]/Asset")[0];
    item(&modtool_anno::splitter::serialize_asset_xml(document, node).unwrap())
}

#[test]
fn every_field_is_read() {
    let m = &item(ITEM_FIXTURE);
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
    assert_eq!(m.passive_trade.probability.as_deref(), Some("10"));
    assert_eq!(m.passive_trade.gen_pool.as_deref(), Some("190802"));
}

#[test]
fn an_unchanged_item_keeps_its_values() {
    let mut model = item(ITEM_FIXTURE);
    model.passive_trade.pool_items = vec![RewardPoolItem {
        item_link: some("1010192"),
        ..Default::default()
    }];
    let document = saved(ITEM_FIXTURE, &model);
    let mut again = asset(&document);
    // What saving changes: 56398, 57069; an attribute without an amount is
    // left out (56645).
    assert_eq!(again.standard.name.take().as_deref(), Some("test_item"));
    assert_eq!(
        again.passive_trade.gen_pool.take().as_deref(),
        Some("1400000009")
    );
    again.standard.name = model.standard.name.clone();
    again.passive_trade.gen_pool = model.passive_trade.gen_pool.clone();
    again.passive_trade.pool_items = model.passive_trade.pool_items.clone();
    model.expedition.attributes.truncate(1);
    // The first output is the one with an own field.
    assert_eq!(again, model);
    // 56656
    let expedition = format!("{VALUES}/ExpeditionAttribute");
    assert_eq!(
        document
            .value(&format!("{expedition}/ItemDifficulties"))
            .as_deref(),
        Some("Hard")
    );
    assert_eq!(
        document
            .value(&format!("{expedition}/FluffText"))
            .as_deref(),
        Some("900001")
    );
    // Not in the window, so it stays.
    let decoration = document.value(&format!("{VALUES}/ItemEffect/BuildingDecoration"));
    assert_eq!(decoration.as_deref(), Some("888"));
}

/// Order and empty groups of a file of the original (item 190615).
#[test]
fn an_empty_item_has_the_groups_of_the_original() {
    let xml = "<Asset><Template>GuildhouseItem</Template><Values>\
        <Standard><GUID>1</GUID><Name>A</Name><Other>2</Other></Standard><Item/>\
        <CultureUpgrade><ChangeModule>1010481</ChangeModule><HideBuff>0</HideBuff></CultureUpgrade>\
        <PierUpgrade><PierSpeedUpgrade><Value>0</Value></PierSpeedUpgrade></PierUpgrade>\
        </Values></Asset>";
    let document = saved(xml, &item(xml));
    assert_eq!(
        names(&document, "ModOps/ModOp[1]/Asset"),
        ["Values", "Template"]
    );
    assert_eq!(
        names(&document, &format!("{VALUES}/Standard")),
        ["Other", "GUID", "Name"]
    );
    assert_eq!(
        names(&document, VALUES),
        [
            "Standard",
            "Item",
            "InfluenceSourceUpgrade",
            "FactoryUpgrade",
            "DivingBellUpgrade",
            "ItemEffect",
            "ExpeditionAttribute",
            "ResidenceUpgrade",
            "PopulationUpgrade",
            "IndustrializableUpgrade",
            "ItemContainerUpgrade",
            "HeaterUpgrade",
            "PowerplantUpgrade",
            "IrrigationUpgrade",
            "VehicleUpgrade",
            "TradeShipUpgrade",
            "AttackerUpgrade",
            "AttackableUpgrade",
            "BuildingUpgrade",
            "CultureUpgrade",
            "KontorUpgrade",
            "CraftableItem",
            "IncidentInfluencerUpgrade",
            "IncidentInfectableUpgrade",
            "ShipyardUpgrade",
        ]
    );
    for (group, children) in [
        (
            "FactoryUpgrade",
            &["InputAmountUpgrade", "ReplaceInputs"][..],
        ),
        (
            "DivingBellUpgrade",
            &["RarityWeightUpgrade", "AllocationWeightUpgrade"],
        ),
        ("ResidenceUpgrade", &[]),
        ("IndustrializableUpgrade", &["ProvideIndustrialization"]),
        ("AttackableUpgrade", &["DamageReceiveFactor"]),
        ("BuildingUpgrade", &[]),
        // The module of a zoo animal is not lost.
        ("CultureUpgrade", &["ChangeModule"]),
        ("ShipyardUpgrade", &["AddAssemblyOptions"]),
    ] {
        assert_eq!(
            names(&document, &format!("{VALUES}/{group}")),
            children,
            "{group}"
        );
    }
}

#[test]
fn emptied_fields_are_gone() {
    let full = item(ITEM_FIXTURE);
    let empty = ItemModel {
        guid: full.guid.clone(),
        template: full.template.clone(),
        standard: full.standard.clone(),
        item: full.item.clone(),
        ..Default::default()
    };
    let mut again = asset(&saved(ITEM_FIXTURE, &empty));
    again.standard = full.standard;
    // Only templates for special actions have these fields.
    again.item_action = ItemActionFields::default();
    assert_eq!(again, empty);
}

#[test]
fn special_actions_use_the_names_of_the_game() {
    let mut model = item(ITEM_SPECIAL_FIXTURE);
    assert_eq!(model.item_action.action_duration.as_deref(), Some("0:02"));
    model.item_action = ItemActionFields {
        active_buff: some("193242"),
        item_action: some("HEAL_INCIDENT"),
        action_target: some("2001750"),
        action_scope: some("TargetRadius"),
        is_destroyed_after_cooldown: true,
        can_end_item_action: true,
        stop_movement_on_interaction: true,
        charges: some("4"),
        action_duration: some("1:03"),
        action_cooldown: some("0:08"),
        action_distance: some("55"),
    };
    let document = saved(ITEM_SPECIAL_FIXTURE, &model);
    assert_eq!(asset(&document).item_action, model.item_action);
    let duration = document.value(&format!("{VALUES}/ItemAction/ActionDuration"));
    assert_eq!(duration.as_deref(), Some("63000"));
    model.item_action = ItemActionFields::default();
    let document = saved(ITEM_SPECIAL_FIXTURE, &model);
    assert_eq!(
        names(&document, &format!("{VALUES}/ItemAction")),
        [
            "IsDestroyedAfterCooldown",
            "CanEndItemAction",
            "StopMovementOnInteraction"
        ]
    );
}

#[test]
fn linked_values_follow_only_a_changed_field() {
    let loaded = item(ITEM_FIXTURE);
    let mut model = loaded.clone();
    model.follow_changes(&loaded);
    assert_eq!(model, loaded);
    model.attacker.attack_range = some("40");
    model.building.public_service_full_satisfaction_distance = some("15");
    model.repair_crane.heal_per_minute = some("5");
    model.follow_changes(&loaded);
    assert_eq!(model.attacker.line_of_sight_range.as_deref(), Some("40"));
    let building = &model.building;
    assert_eq!(
        building.public_service_no_satisfaction_distance.as_deref(),
        Some("15")
    );
    assert_eq!(
        model.repair_crane.heal_buildings_per_minute.as_deref(),
        Some("5")
    );
}

/// 57130-57207
#[test]
fn the_lists_of_the_game_get_the_item() {
    let origin = |list: &str, weight: Option<&str>| OriginRow {
        name: None,
        list_type: list.to_owned(),
        weight: weight.map(str::to_owned),
    };
    let good = |guid: &str| RewardPoolItem {
        item_link: some(guid),
        ..Default::default()
    };
    let mut model = ItemModel {
        guid: "7".to_owned(),
        origins: vec![
            origin("192728", None),
            origin("123536", None),
            origin("77", None),
            origin("120303", None),
            origin("190802", Some("20")),
        ],
        nate_trelawney: true,
        nate_arctic: true,
        ..Default::default()
    };
    model.passive_trade.probability = some("10");
    model.passive_trade.pool_items = vec![good("1"), good("2"), good("3")];
    let lists = |model: &ItemModel| {
        let mut document = Document::parse("<ModOps/>").unwrap();
        let template = |guid: &str| {
            if guid == "190802" {
                "RewardItemPool"
            } else {
                ""
            }
        };
        let template = |guid: &str| template(guid).to_owned();
        model.write_lists(&mut document, "8", &template).unwrap();
        document.to_string()
    };
    let goods: String = ["1", "2", "3"]
        .map(|guid| {
            format!(
                "<Item><ItemLink>{guid}</ItemLink><MinAmount>5</MinAmount>\
                 <MaxAmount>5</MaxAmount><Weight>33</Weight></Item>"
            )
        })
        .concat();
    let pool = format!(
        "<ModOp Type=\"addnextSibling\" GUID=\"193483\" Path=\"\"><Asset>\
         <Template>RewardPool</Template><Values><Standard><GUID>8</GUID>\
         <Name>reward pool</Name></Standard><RewardPool><ItemsPool>{goods}</ItemsPool>\
         <GenerateUniqueRewards>0</GenerateUniqueRewards></RewardPool></Values></Asset></ModOp>"
    );
    let origins = "<ModOp Type=\"add\" GUID=\"192728\" Path=\"/Values/RewardPool/ItemsPool\">\
         <Item><ItemLink>7</ItemLink></Item></ModOp>\
         <ModOp Type=\"add\" GUID=\"190802\" Path=\"/Values/RewardPool/ItemsPool\">\
         <Item><ItemLink>7</ItemLink><Weight>20</Weight></Item></ModOp>\
         <ModOp Type=\"add\" GUID=\"123536,120303\" Path=\"/Values/AssetPool/AssetList\">\
         <Item><Asset>7</Asset></Item></ModOp>";
    assert_eq!(lists(&model), format!("<ModOps>{pool}{origins}</ModOps>"));

    // Goods without a probability; the crafters need an item with a price.
    model.passive_trade.probability = some("0");
    model.crafting_costs = vec![CraftableCost::default()];
    model.origins.clear();
    let crafter = |guid: &str, region: &str| {
        format!(
            "<ModOp Type=\"add\" GUID=\"{guid}\" Path=\"/Values/ItemCrafter/\
             CraftableItemsInRegion/{region}/CraftableItems\"><Item><Item>7</Item></Item></ModOp>"
        )
    };
    let crafters = crafter("77", "Moderate") + &crafter("117422", "Arctic");
    assert_eq!(lists(&model), format!("<ModOps>{crafters}</ModOps>"));
}

#[test]
fn effect_lists_and_residents() {
    let list = effect_list_asset("5", "My List", &["1".into(), " ".into(), "2".into()]).unwrap();
    let targets = "Asset/Values/ItemEffectTargetPool/EffectTargetGUIDs/Item";
    assert_eq!(
        list.value("Asset/Values/Standard/Name").as_deref(),
        Some("my_list")
    );
    assert_eq!(list.select(targets).len(), 2);
    assert_eq!(
        list.value(&format!("{targets}[2]/GUID")).as_deref(),
        Some("2")
    );
    for (stages, supply, base, goods, expected) in [
        (1, "10", "100", 2, "20"),
        (2, "10", "100", 2, "10"),
        (0, "10", "100", 2, "10"),
        (1, "0", "100", 2, "0"),
        (1, "10", "0", 2, "0"),
    ] {
        assert_eq!(item_handle_calc(stages, supply, base, goods), expected);
    }
}

/// Every item of the game, saved and read again, still does the same.
#[test]
fn items_of_the_game_survive_saving() {
    const TEMPLATES: [&str; 8] = [
        "GuildhouseItem",
        "HarborOfficeItem",
        "ShipSpecialist",
        "TownhallItem",
        "VehicleItem",
        "CultureItem",
        "QuestItem",
        "ItemSpecialAction",
    ];
    let Some(path) = std::env::var_os("MODTOOL_ASSETS_XML") else {
        eprintln!("SKIP: MODTOOL_ASSETS_XML is not set");
        return;
    };
    let game = Document::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut count = 0;
    for node in game.descendants_named(game.root_element().unwrap(), "Asset") {
        let template = game.child(node, "Template");
        let template = template.and_then(|template| game.text_content(template));
        if !template.is_some_and(|name| TEMPLATES.contains(&name.trim())) {
            continue;
        }
        let xml = modtool_anno::splitter::serialize_asset_xml(&game, node).unwrap();
        let mut model = item(&xml);
        let mut again = asset(&saved(&xml, &model));
        again.standard.name = model.standard.name.clone();
        // The goods are in another asset.
        again.passive_trade = PassiveTradeGen::default();
        model.passive_trade = PassiveTradeGen::default();
        model.expedition.attributes.retain(|entry| {
            entry
                .amount
                .as_deref()
                .is_some_and(|amount| !matches!(amount, "" | "0"))
        });
        assert_eq!(again, model, "{}", model.guid);
        count += 1;
    }
    assert!(count > 1500, "{count}");
}
