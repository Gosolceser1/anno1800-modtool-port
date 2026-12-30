use super::*;

// ---------------------------------------------------------------------------
// Real retail: family classification and field reads
// ---------------------------------------------------------------------------

#[test]
fn real_retail_family_projections_and_fields() {
    let Some(retail) = retail() else {
        return;
    };
    let catalog = &retail.catalog;

    // Every supported template is present and classifies into its family; the
    // projection agrees with the catalog's effective template.
    for (template, family) in [
        ("Product", AssetFamily::Product),
        ("FarmBuilding", AssetFamily::Farm),
        ("Farmfield", AssetFamily::Farm),
        ("FactoryBuilding7", AssetFamily::Factory),
        ("SlotFactoryBuilding7", AssetFamily::Factory),
        ("HeavyFactoryBuilding", AssetFamily::Factory),
        ("GuildhouseItem", AssetFamily::Item),
        ("TownhallItem", AssetFamily::Item),
        ("CultureItem", AssetFamily::Item),
        ("HarborOfficeItem", AssetFamily::Item),
        ("QuestItem", AssetFamily::Item),
        ("VehicleItem", AssetFamily::Item),
        ("FluffItem", AssetFamily::Item),
        ("TradeShip", AssetFamily::Ship),
        ("WarShip", AssetFamily::Ship),
        ("WorldMapShip", AssetFamily::Ship),
        ("EventTradeShip", AssetFamily::Ship),
        ("PublicServiceBuilding", AssetFamily::PublicBuilding),
    ] {
        let record = catalog
            .by_template(template)
            .next()
            .unwrap_or_else(|| panic!("retail template {template} missing from catalog"));
        let view = retail_view(retail, &record.guid);
        assert_eq!(view.declared_template(), template);
        assert_eq!(view.effective_template(), template);
        assert_eq!(view.family(), family, "template {template}");
        assert!(!view.inherited());
        let projection = view.project();
        assert_eq!(projection.family, family, "template {template}");
        assert_eq!(projection.effective_template, template);
        assert!(!projection.inherited);
        assert_eq!(projection.standard.guid, record.guid);
        assert_eq!(projection.declared_template, template);
        assert!(projection.section("Standard").is_some());
        assert!(!projection.sections.is_empty());
    }

    // ----- Product: 1010196 timber -----
    let timber = retail_projection(retail, "1010196");
    assert_eq!(timber.family, AssetFamily::Product);
    assert_eq!(timber.declared_template, "Product");
    assert_eq!(timber.effective_template, "Product");
    assert!(!timber.inherited);
    assert_eq!(timber.standard.guid, "1010196");
    assert_eq!(timber.standard.name, "timber");
    assert_eq!(
        timber.standard.icon_filename.as_deref(),
        Some("data/ui/2kimages/main/3dicons/icon_wooden_planks.png")
    );
    assert_eq!(timber.standard.info_description.as_deref(), Some("11742"));
    assert_eq!(timber.standard.id.as_deref(), Some("ProductTimber"));
    let fields = as_product(&timber);
    assert_eq!(fields.base_price, Some(5));
    assert_eq!(fields.product_category.as_deref(), Some("11707"));
    assert_eq!(fields.civ_level, Some(1));
    assert_eq!(fields.associated_regions, vec!["Moderate", "Colony01"]);
    assert_eq!(fields.storage_level.as_deref(), Some("Building"));
    assert!(fields.path_layers.is_empty());
    assert!(fields.production_regions.is_empty());
    assert_eq!(fields.expedition.base_morale, Some(0));
    assert_eq!(fields.expedition.attributes.len(), 1);
    assert_eq!(
        fields.expedition.attributes[0].attribute.as_deref(),
        Some("Crafting")
    );
    assert_eq!(fields.expedition.attributes[0].amount, Some(20));
    assert!(timber.is_mapped_section("Product"));
    assert!(timber.is_mapped_section("ExpeditionAttribute"));
    // Text is intentionally left generic; Locked is generic as well.
    assert!(timber.remaining_sections().iter().any(|s| s.name == "Text"));
    assert!(
        timber
            .remaining_sections()
            .iter()
            .any(|s| s.name == "Locked")
    );
    assert!(timber.section("Text").is_some());

    // Money is a Product without price/category; fields must stay optional.
    let money = retail_projection(retail, "1010017");
    let fields = as_product(&money);
    assert_eq!(money.standard.name, "Money");
    assert_eq!(fields.base_price, None);
    assert_eq!(fields.civ_level, None);
    assert_eq!(fields.associated_regions, Vec::<String>::new());

    // ----- FarmBuilding: 1010262 Grain Farm -----
    let grain = retail_projection(retail, "1010262");
    assert_eq!(grain.family, AssetFamily::Farm);
    assert_eq!(grain.standard.name, "agriculture_01 (Grain Farm)");
    let fields = as_building(&grain);
    assert_eq!(fields.associated_regions, vec!["Moderate"]);
    assert_eq!(fields.costs.len(), 6);
    assert_eq!(fields.costs[0].ingredient.as_deref(), Some("1010017"));
    assert_eq!(fields.costs[0].amount, Some(500));
    assert_eq!(fields.costs[1].ingredient.as_deref(), Some("1010196"));
    assert_eq!(fields.costs[1].amount, Some(4));
    assert_eq!(fields.costs[2].ingredient.as_deref(), Some("1010205"));
    assert_eq!(fields.costs[2].amount, None);
    assert_eq!(fields.maintenance.len(), 2);
    assert_eq!(fields.maintenance[0].product.as_deref(), Some("1010017"));
    assert_eq!(fields.maintenance[0].amount, Some(20));
    assert_eq!(fields.maintenance[0].inactive_amount, Some(10));
    assert_eq!(fields.maintenance[1].product.as_deref(), Some("1010052"));
    assert_eq!(fields.maintenance[1].amount, Some(20));
    assert_eq!(fields.maintenance[1].inactive_amount, None);
    assert_eq!(fields.factory_outputs.len(), 1);
    assert_eq!(
        fields.factory_outputs[0].product.as_deref(),
        Some("1010192")
    );
    assert_eq!(fields.factory_outputs[0].amount, Some(1));
    assert_eq!(fields.factory_outputs[0].storage_amount, Some(2));
    assert_eq!(fields.cycle_time, Some(60));
    assert_eq!(fields.needed_fertility.as_deref(), Some("1010571"));
    assert_eq!(
        fields.model_filenames,
        vec!["data/graphics/buildings/production/agriculture_01/agriculture_01.cfg"]
    );
    assert!(fields.factory_inputs.is_empty());
    assert!(fields.public_service.is_none());

    // ----- FactoryBuilding7: 1010310 Niter Coast Building -----
    let niter = retail_projection(retail, "1010310");
    assert_eq!(niter.family, AssetFamily::Factory);
    let fields = as_building(&niter);
    assert_eq!(fields.associated_regions, vec!["Moderate"]);
    assert_eq!(fields.terrain_type.as_deref(), Some("Coast"));
    assert_eq!(fields.build_mode_random_rotation, None);
    assert_eq!(fields.costs.len(), 6);
    assert_eq!(fields.costs[0].ingredient.as_deref(), Some("1010017"));
    assert_eq!(fields.costs[0].amount, Some(12_500));
    assert_eq!(fields.maintenance.len(), 2);
    assert_eq!(fields.maintenance[0].product.as_deref(), Some("1010017"));
    assert_eq!(fields.maintenance[0].amount, Some(500));
    assert_eq!(fields.maintenance[0].inactive_amount, Some(250));
    assert_eq!(fields.maintenance[1].product.as_deref(), Some("1010115"));
    assert_eq!(fields.maintenance[1].amount, Some(25));
    assert_eq!(fields.factory_outputs.len(), 1);
    assert_eq!(
        fields.factory_outputs[0].product.as_deref(),
        Some("1010232")
    );
    assert_eq!(fields.factory_outputs[0].amount, Some(1));
    assert_eq!(fields.factory_outputs[0].storage_amount, Some(1));
    assert_eq!(fields.cycle_time, Some(120));
    assert_eq!(fields.needed_fertility.as_deref(), Some("120017"));

    // ----- SlotFactoryBuilding7: 1010305 Iron Mine -----
    let mine = retail_projection(retail, "1010305");
    assert_eq!(mine.family, AssetFamily::Factory);
    assert_eq!(mine.standard.name, "mining_02 (Iron Mine)");
    let fields = as_building(&mine);
    assert_eq!(fields.slot_type.as_deref(), Some("Iron"));
    assert_eq!(fields.work_area.as_deref(), Some("1010543"));
    assert_eq!(fields.associated_regions, vec!["Moderate"]);
    assert_eq!(fields.cycle_time, Some(15));
    assert_eq!(
        fields.factory_outputs[0].product.as_deref(),
        Some("1010227")
    );
    assert_eq!(fields.maintenance.len(), 2);

    // ----- HeavyFactoryBuilding: 1010301 Advanced Weapons -----
    let heavy = retail_projection(retail, "1010301");
    assert_eq!(heavy.family, AssetFamily::Factory);
    assert_eq!(
        heavy.standard.name,
        "heavy_06 (Advanced Weapons Heavy Industry)"
    );
    let fields = as_building(&heavy);
    assert_eq!(fields.associated_regions, vec!["Moderate"]);
    assert_eq!(fields.factory_inputs.len(), 2);
    assert_eq!(fields.factory_inputs[0].product.as_deref(), Some("1010219"));
    assert_eq!(fields.factory_inputs[0].amount, Some(1));
    assert_eq!(fields.factory_inputs[0].storage_amount, Some(4));
    assert_eq!(fields.factory_inputs[1].product.as_deref(), Some("1010222"));
    assert_eq!(fields.factory_inputs[1].storage_amount, Some(2));
    assert_eq!(
        fields.factory_outputs[0].product.as_deref(),
        Some("1010223")
    );
    assert_eq!(fields.factory_outputs[0].amount, Some(1));
    assert_eq!(fields.cycle_time, Some(120));
    assert_eq!(fields.maintenance.len(), 2);
    assert_eq!(fields.maintenance[0].product.as_deref(), Some("1010017"));
    assert_eq!(fields.maintenance[0].amount, Some(2200));
    assert_eq!(fields.maintenance[0].inactive_amount, Some(1100));
    assert_eq!(fields.maintenance[1].product.as_deref(), Some("1010117"));
    assert_eq!(fields.maintenance[1].amount, Some(250));
    assert!(fields.slot_type.is_none());

    // ----- Items -----
    let guildhouse = retail_projection(retail, "190705");
    assert_eq!(guildhouse.family, AssetFamily::Item);
    assert_eq!(guildhouse.standard.name, "Henri Zanchi, Man of Steel");
    let fields = as_item(&guildhouse);
    assert_eq!(fields.max_stack_size, Some(1));
    assert_eq!(fields.rarity.as_deref(), Some("Legendary"));
    assert_eq!(fields.item_type.as_deref(), Some("Specialist"));
    assert_eq!(fields.trade_price, Some(750_000));
    assert_eq!(fields.effect_targets, vec!["1010296", "1010299", "1010301"]);
    assert_eq!(fields.expedition.base_morale, Some(0));
    assert_eq!(fields.expedition.attributes.len(), 4);
    assert_eq!(
        fields.expedition.attributes[0].attribute.as_deref(),
        Some("PerkMale")
    );
    assert_eq!(fields.expedition.attributes[0].amount, Some(1));
    assert_eq!(
        fields.expedition.attributes[1].attribute.as_deref(),
        Some("Crafting")
    );
    assert_eq!(fields.expedition.attributes[1].amount, Some(50));
    assert_eq!(fields.expedition.item_difficulties.as_deref(), Some("Hard"));
    assert_eq!(fields.expedition.fluff_text.as_deref(), Some("12587"));
    for upgrade in [
        "FactoryUpgrade",
        "CultureUpgrade",
        "BuildingUpgrade",
        "ModuleOwnerUpgrade",
        "IncidentInfluencerUpgrade",
        "IncidentInfectableUpgrade",
        "ResidenceUpgrade",
        "PopulationUpgrade",
        "ElectricUpgrade",
        "ItemGeneratorUpgrade",
    ] {
        assert!(
            fields
                .upgrades
                .iter()
                .any(|section| section.name == upgrade),
            "missing upgrade {upgrade}"
        );
        assert!(guildhouse.is_mapped_section(upgrade));
    }
    assert_eq!(
        section_at(
            guildhouse.section("FactoryUpgrade").unwrap(),
            &["ProductivityUpgrade", "Value"]
        )
        .unwrap()
        .value
        .as_deref(),
        Some("50")
    );
    assert_eq!(
        section_at(
            guildhouse.section("CultureUpgrade").unwrap(),
            &["AttractivenessUpgrade", "Value"]
        )
        .unwrap()
        .value
        .as_deref(),
        Some("-50")
    );
    assert_eq!(
        section_at(
            guildhouse.section("BuildingUpgrade").unwrap(),
            &["MaintenanceUpgrade", "Value"]
        )
        .unwrap()
        .value
        .as_deref(),
        Some("-75")
    );

    let townhall = retail_projection(retail, "190677");
    assert_eq!(townhall.family, AssetFamily::Item);
    assert_eq!(townhall.standard.name, "Lecturer");
    let fields = as_item(&townhall);
    assert_eq!(fields.rarity.as_deref(), Some("Rare"));
    assert_eq!(fields.trade_price, Some(123_000));
    assert_eq!(fields.item_type.as_deref(), Some("Specialist"));
    assert_eq!(fields.max_stack_size, Some(1));
    assert_eq!(fields.effect_targets, vec!["190762"]);
    assert!(
        fields
            .upgrades
            .iter()
            .any(|section| section.name == "ResidenceUpgrade")
    );
    assert_eq!(
        section_at(
            townhall.section("ResidenceUpgrade").unwrap(),
            &["WorkforceModifierInPercent"]
        )
        .unwrap()
        .value
        .as_deref(),
        Some("15")
    );

    let culture = retail_projection(retail, "190449");
    assert_eq!(culture.family, AssetFamily::Item);
    assert_eq!(culture.standard.name, "common dolphin");
    let fields = as_item(&culture);
    assert_eq!(fields.rarity.as_deref(), Some("Rare"));
    assert_eq!(fields.trade_price, Some(65_000));
    assert_eq!(fields.item_set.as_deref(), Some("191117"));
    assert_eq!(fields.expedition.attributes.len(), 2);
    assert_eq!(
        fields.expedition.attributes[0].attribute.as_deref(),
        Some("Navigation")
    );
    assert_eq!(fields.expedition.attributes[0].amount, Some(15));
    assert_eq!(
        fields.expedition.attributes[1].attribute.as_deref(),
        Some("Faith")
    );
    assert_eq!(fields.expedition.attributes[1].amount, Some(5));
    assert_eq!(
        section_at(
            culture.section("CultureUpgrade").unwrap(),
            &["AttractivenessUpgrade", "Value"]
        )
        .unwrap()
        .value
        .as_deref(),
        Some("30")
    );

    let harbor = retail_projection(retail, "190698");
    assert_eq!(harbor.family, AssetFamily::Item);
    assert_eq!(harbor.standard.name, "Rohit Bhargava, the Naval Architect");
    let fields = as_item(&harbor);
    assert_eq!(fields.rarity.as_deref(), Some("Legendary"));
    assert_eq!(fields.trade_price, Some(990_000));
    assert_eq!(fields.item_type.as_deref(), Some("Specialist"));
    assert_eq!(
        section_at(
            harbor.section("ShipyardUpgrade").unwrap(),
            &["ConstructionCostInPercent"]
        )
        .unwrap()
        .value
        .as_deref(),
        Some("-35")
    );
    assert_eq!(
        section_at(
            harbor.section("BuildingUpgrade").unwrap(),
            &["WorkforceAmountUpgrade", "Value"]
        )
        .unwrap()
        .value
        .as_deref(),
        Some("-50")
    );

    let quest = retail_projection(retail, "100712");
    assert_eq!(quest.family, AssetFamily::Item);
    assert_eq!(quest.standard.name, "CQO_Prisoner_Item");
    let fields = as_item(&quest);
    assert_eq!(fields.flotsam.as_deref(), Some("100554"));
    assert_eq!(fields.rarity, None);
    assert_eq!(fields.trade_price, None);
    assert!(fields.effect_targets.is_empty());
    assert!(fields.upgrades.is_empty());
    assert_eq!(fields.action.item_action, None);

    let vehicle = retail_projection(retail, "191849");
    assert_eq!(vehicle.family, AssetFamily::Item);
    assert_eq!(vehicle.standard.name, "Steel Plating");
    let fields = as_item(&vehicle);
    assert_eq!(fields.rarity.as_deref(), Some("Rare"));
    assert_eq!(fields.trade_price, Some(87_500));
    assert_eq!(fields.upgrades[0].name, "VehicleUpgrade");
    assert_eq!(
        section_at(&fields.upgrades[0], &["ForwardSpeedUpgrade", "Value"])
            .unwrap()
            .value
            .as_deref(),
        Some("-5")
    );

    let fluff = retail_projection(retail, "192214");
    assert_eq!(fluff.family, AssetFamily::Item);
    assert_eq!(
        fluff.standard.name,
        "Blueprints for an enormous cruiser liner"
    );
    let fields = as_item(&fluff);
    assert_eq!(fields.rarity, None);
    assert_eq!(fields.trade_price, None);
    assert!(fields.effect_targets.is_empty());
    assert!(fields.upgrades.is_empty());
    assert_eq!(fields.expedition.base_morale, Some(0));

    // ----- Ships -----
    let trade_ship = retail_projection(retail, "102455");
    assert_eq!(trade_ship.family, AssetFamily::Ship);
    assert_eq!(trade_ship.standard.name, "Anno Union Ship - For Sale");
    let fields = as_ship(&trade_ship);
    assert_eq!(
        fields.model_filenames,
        vec!["data/graphics/vehicle/anno_union_ship/anno_union_ship.cfg"]
    );
    assert_eq!(fields.walking.forward_speed, Some(5.2));
    assert_eq!(fields.attackable.maximum_hit_points, Some(5000));
    assert_eq!(fields.attackable.self_heal_per_heal_tick, Some(5.0));
    assert!(fields.attacker.is_none());
    assert_eq!(fields.item_container.socket_count, Some(3));
    assert_eq!(fields.item_container.slot_count, Some(6));
    assert_eq!(
        fields.item_container.socket_allocation,
        vec!["Ship", "SteamShip", "Tradeship"]
    );
    assert_eq!(fields.ship_maintenance, Some(100));
    assert_eq!(fields.costs.len(), 2);
    assert_eq!(fields.costs[0].ingredient.as_deref(), Some("1010218"));
    assert_eq!(fields.costs[0].amount, Some(20));
    assert_eq!(fields.costs[1].ingredient.as_deref(), Some("1010224"));
    assert_eq!(fields.costs[1].amount, Some(20));
    assert_eq!(fields.influence_cost_type.as_deref(), Some("TradeShip"));
    assert_eq!(fields.influence_cost_points, Some(12));
    assert_eq!(fields.expedition.base_morale, Some(70));
    assert_eq!(fields.expedition.attributes.len(), 4);
    assert_eq!(
        fields.expedition.attributes[0].attribute.as_deref(),
        Some("Might")
    );
    assert_eq!(fields.expedition.attributes[0].amount, None);
    assert_eq!(
        fields.expedition.attributes[1].attribute.as_deref(),
        Some("Navigation")
    );
    assert_eq!(fields.expedition.attributes[1].amount, Some(20));
    assert!(fields.trade_route_vehicle);
    assert!(!fields.event_trader);
    assert!(trade_ship.is_mapped_section("Walking"));
    assert!(
        trade_ship
            .remaining_sections()
            .iter()
            .any(|s| s.name == "SoundEmitter")
    );

    let war_ship = retail_projection(retail, "100439");
    assert_eq!(war_ship.family, AssetFamily::Ship);
    assert_eq!(war_ship.standard.name, "Frigate (Military)");
    let fields = as_ship(&war_ship);
    assert_eq!(
        fields.model_filenames,
        vec!["data/graphics/vehicle/frigate/frigate.cfg"]
    );
    assert_eq!(fields.walking.forward_speed, Some(5.2));
    assert_eq!(fields.attackable.maximum_hit_points, Some(2000));
    let attacker = fields.attacker.as_ref().expect("Frigate attacker stats");
    assert_eq!(attacker.attack_range, Some(55.0));
    assert_eq!(attacker.line_of_sight_range, Some(100.0));
    assert_eq!(attacker.reload_time, Some(50.0));
    assert_eq!(attacker.projectile_asset.as_deref(), Some("102032"));
    assert_eq!(attacker.projectile_count, Some(14));
    assert_eq!(attacker.base_damage, Some(140.0));
    assert_eq!(attacker.accuracy_base, Some(3.0));
    assert_eq!(attacker.accuracy_increase_over_distance, Some(90.0));
    assert_eq!(attacker.accuracy_speed_decay, Some(20.0));
    assert_eq!(attacker.target_angle_variation, Some(50.0));
    assert_eq!(attacker.full_volley_time_min, Some(0.4));
    assert_eq!(fields.item_container.socket_count, Some(2));
    assert_eq!(fields.item_container.slot_count, Some(3));
    assert!(fields.item_container.socket_allocation.is_empty());
    assert_eq!(fields.ship_maintenance, Some(100));
    assert!(fields.trade_route_vehicle);
    assert!(!fields.event_trader);

    let world_ship = retail_projection(retail, "101211");
    assert_eq!(world_ship.family, AssetFamily::Ship);
    assert_eq!(world_ship.standard.name, "WorldMapSessionAsset");
    let fields = as_ship(&world_ship);
    assert_eq!(fields.object_type.as_deref(), Some("NotSerialized"));
    assert_eq!(fields.walking.forward_speed, None);
    assert_eq!(fields.attackable.maximum_hit_points, None);
    assert!(fields.attacker.is_none());
    assert_eq!(fields.item_container.socket_count, None);
    assert_eq!(fields.ship_maintenance, None);
    assert!(fields.costs.is_empty());
    assert!(!fields.trade_route_vehicle);
    assert!(!fields.event_trader);

    let event_ship = retail_projection(retail, "100828");
    assert_eq!(event_ship.family, AssetFamily::Ship);
    assert_eq!(event_ship.standard.name, "CQO_Schooner (EventTrader)");
    let fields = as_ship(&event_ship);
    assert_eq!(
        fields.model_filenames,
        vec!["data/graphics/vehicle/schooner/schooner.cfg"]
    );
    assert_eq!(fields.item_container.socket_count, Some(1));
    assert_eq!(fields.item_container.slot_count, Some(3));
    assert!(fields.trade_route_vehicle);
    assert!(fields.event_trader);
    assert_eq!(fields.costs.len(), 2);
    assert_eq!(fields.costs[0].ingredient.as_deref(), Some("1010196"));
    assert_eq!(fields.costs[0].amount, Some(20));
    assert_eq!(fields.costs[1].ingredient.as_deref(), Some("1010210"));
    assert_eq!(fields.costs[1].amount, Some(15));
    assert_eq!(fields.ship_maintenance, None);

    // ----- PublicServiceBuilding: 1010364 Club House -----
    let public = retail_projection(retail, "1010364");
    assert_eq!(public.family, AssetFamily::PublicBuilding);
    assert_eq!(public.standard.name, "service_09 (Club House)");
    let fields = as_building(&public);
    assert_eq!(fields.associated_regions, vec!["Moderate"]);
    let service = fields
        .public_service
        .as_ref()
        .expect("Club House public service");
    assert_eq!(service.full_satisfaction_distance, Some(35));
    assert_eq!(service.no_satisfaction_distance, Some(70));
    assert_eq!(service.outputs, vec!["1010355"]);
    assert_eq!(fields.maintenance.len(), 1);
    assert_eq!(fields.maintenance[0].product.as_deref(), Some("1010017"));
    assert_eq!(fields.maintenance[0].amount, Some(350));
    assert_eq!(fields.maintenance[0].inactive_amount, Some(175));
    assert_eq!(fields.costs.len(), 6);
    assert_eq!(fields.costs[0].ingredient.as_deref(), Some("1010017"));
    assert_eq!(fields.costs[0].amount, Some(50_000));
    assert_eq!(
        fields.model_filenames,
        vec!["data/graphics/buildings/public/service_09/service_09.cfg"]
    );

    // ----- Inherited assets: resolved via catalog, classified by effective template -----
    let cattle = retail_projection(retail, "101269");
    assert_eq!(cattle.declared_template, "");
    assert_eq!(cattle.base_asset_guid.as_deref(), Some("1010263"));
    assert_eq!(cattle.effective_template, "FarmBuilding");
    assert_eq!(cattle.family, AssetFamily::Farm);
    assert!(cattle.inherited);
    assert_eq!(
        cattle.standard.name,
        "agriculture_colony01_09 (Cattle Farm)"
    );
    let fields = as_building(&cattle);
    assert_eq!(fields.associated_regions, vec!["Colony01"]);
    assert!(
        fields
            .model_filenames
            .iter()
            .any(|filename| filename.contains("agriculture_colony01_09")),
        "inherited farm model: {:?}",
        fields.model_filenames
    );
    // Inherited cost entries may be placeholders with no Ingredient but an
    // InheritedIndex; the typed list keeps them instead of treating them as corrupt.
    assert!(!fields.costs.is_empty());
    assert!(
        fields
            .costs
            .iter()
            .any(|cost| cost.inherited_index.is_some()),
        "expected inheriting cost placeholders, got {:?}",
        fields.costs
    );

    let niter_colony = retail_projection(retail, "101303");
    assert_eq!(niter_colony.declared_template, "");
    assert_eq!(niter_colony.base_asset_guid.as_deref(), Some("1010310"));
    assert_eq!(niter_colony.effective_template, "FactoryBuilding7");
    assert_eq!(niter_colony.family, AssetFamily::Factory);
    assert!(niter_colony.inherited);
    assert_eq!(
        as_building(&niter_colony).associated_regions,
        vec!["Colony01"]
    );

    let pirate = retail_projection(retail, "102430");
    assert_eq!(pirate.declared_template, "");
    assert_eq!(pirate.base_asset_guid.as_deref(), Some("100439"));
    assert_eq!(pirate.effective_template, "WarShip");
    assert_eq!(pirate.family, AssetFamily::Ship);
    assert!(pirate.inherited);
    assert_eq!(pirate.standard.name, "Pirate Frigate");
    let fields = as_ship(&pirate);
    assert!(
        fields
            .model_filenames
            .iter()
            .any(|filename| filename.contains("pirate_frigate.cfg")),
        "model: {:?}",
        fields.model_filenames
    );
    assert_eq!(fields.walking.cargo_full_factor, Some(1.0));
    // Empty inherited sections stay empty rather than fabricating values: the
    // inherited `<Attacker />` marker is present, but it carries no stats.
    assert_eq!(fields.attackable.maximum_hit_points, None);
    let attacker = fields
        .attacker
        .as_ref()
        .expect("inherited empty Attacker section");
    assert_eq!(attacker.attack_range, None);
    assert_eq!(attacker.base_damage, None);
    assert_eq!(attacker.projectile_count, None);
    assert_eq!(fields.ship_maintenance, None);

    let chapel = retail_projection(retail, "101258");
    assert_eq!(chapel.declared_template, "");
    assert_eq!(chapel.base_asset_guid.as_deref(), Some("1010359"));
    assert_eq!(chapel.effective_template, "PublicServiceBuilding");
    assert_eq!(chapel.family, AssetFamily::PublicBuilding);
    assert!(chapel.inherited);
    assert_eq!(as_building(&chapel).associated_regions, vec!["Colony01"]);
}
