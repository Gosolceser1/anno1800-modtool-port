use super::*;

// ---------------------------------------------------------------------------
// Synthetic: every supported template/family and its main fields
// ---------------------------------------------------------------------------

#[test]
fn synthetic_projections_cover_all_supported_templates_and_families() {
    let document = parse_xml(FAMILY_XML);
    let catalog = build_catalog_from_document(&document);
    assert!(catalog.duplicate_guids.is_empty());
    assert_eq!(catalog.asset_count, 18);
    let nodes = node_map(&document);

    let expectations = [
        ("100", "Product", AssetFamily::Product),
        ("200", "FarmBuilding", AssetFamily::Farm),
        ("201", "Farmfield", AssetFamily::Farm),
        ("300", "FactoryBuilding7", AssetFamily::Factory),
        ("400", "SlotFactoryBuilding7", AssetFamily::Factory),
        ("500", "HeavyFactoryBuilding", AssetFamily::Factory),
        ("600", "GuildhouseItem", AssetFamily::Item),
        ("601", "TownhallItem", AssetFamily::Item),
        ("602", "CultureItem", AssetFamily::Item),
        ("603", "HarborOfficeItem", AssetFamily::Item),
        ("604", "QuestItem", AssetFamily::Item),
        ("605", "VehicleItem", AssetFamily::Item),
        ("606", "FluffItem", AssetFamily::Item),
        ("700", "TradeShip", AssetFamily::Ship),
        ("800", "WarShip", AssetFamily::Ship),
        ("900", "WorldMapShip", AssetFamily::Ship),
        ("1000", "EventTradeShip", AssetFamily::Ship),
        ("1100", "PublicServiceBuilding", AssetFamily::PublicBuilding),
    ];
    // The catalog's family helper classifies every listed template as expected.
    for (_, template, family) in expectations {
        assert_eq!(family_for_template(template), family, "template {template}");
    }
    for (guid, template, family) in expectations {
        let node = *nodes.get(guid).unwrap_or_else(|| panic!("asset {guid}"));
        let view = AssetView::new(&document, node, Some(&catalog)).unwrap();
        assert_eq!(view.declared_template(), template, "guid {guid}");
        assert_eq!(view.effective_template(), template, "guid {guid}");
        assert_eq!(view.family(), family, "guid {guid}");
        assert!(!view.inherited(), "guid {guid}");
        let projection = view.project();
        assert_eq!(projection.family, family, "guid {guid}");
        assert_eq!(projection.effective_template, template, "guid {guid}");
        assert!(!projection.inherited, "guid {guid}");
        assert_eq!(projection.standard.guid, guid);
        assert_eq!(projection.declared_template, template);
        assert!(projection.section("Standard").is_some());
        let report = view.validate();
        assert!(
            report.diagnostics.is_empty(),
            "synthetic {template} ({guid}) should validate cleanly: {report:?}"
        );
        assert!(report.is_valid());
    }

    // ----- Product -----
    let product = AssetView::for_guid(&document, Some(&catalog), "100")
        .unwrap()
        .project();
    assert_eq!(product.standard.name, "Synthetic Product");
    assert_eq!(
        product.standard.icon_filename.as_deref(),
        Some("data/icons/product.png")
    );
    assert_eq!(product.standard.info_description.as_deref(), Some("11742"));
    assert_eq!(product.standard.id.as_deref(), Some("ProductSynthetic"));
    let fields = as_product(&product);
    assert_eq!(fields.base_price, Some(7));
    assert_eq!(fields.product_category.as_deref(), Some("11707"));
    assert_eq!(fields.civ_level, Some(2));
    assert_eq!(fields.associated_regions, vec!["Moderate", "Colony01"]);
    assert_eq!(fields.storage_level.as_deref(), Some("Building"));
    assert_eq!(fields.path_layers, vec!["Railway", "Street"]);
    assert_eq!(fields.is_abstract, Some(true));
    assert_eq!(fields.is_strategic_resource, Some(false));
    assert_eq!(fields.is_workforce, Some(false));
    assert_eq!(fields.can_be_negative, Some(false));
    assert_eq!(fields.delta_only, Some(false));
    assert_eq!(fields.product_color.as_deref(), Some("#FFAA00"));
    assert_eq!(fields.production_regions, vec!["Moderate", "Arctic"]);
    assert_eq!(fields.expedition.base_morale, Some(5));
    assert_eq!(fields.expedition.attributes.len(), 2);
    assert_eq!(
        fields.expedition.attributes[0].attribute.as_deref(),
        Some("Crafting")
    );
    assert_eq!(fields.expedition.attributes[0].amount, Some(20));
    assert_eq!(
        fields.expedition.attributes[1].attribute.as_deref(),
        Some("Navigation")
    );
    assert_eq!(fields.expedition.attributes[1].amount, Some(10));
    assert_eq!(
        fields.expedition.item_difficulties.as_deref(),
        Some("Easy;Average")
    );
    assert_eq!(
        fields.expedition.item_regions.as_deref(),
        Some("NorthernEurope")
    );
    assert_eq!(fields.expedition.fluff_text.as_deref(), Some("11742"));
    // Generic views: remaining sections and extra asset-level children.
    assert_eq!(
        product
            .remaining_sections()
            .iter()
            .map(|section| section.name.as_str())
            .collect::<Vec<_>>(),
        vec!["Custom"]
    );
    assert!(!product.is_mapped_section("Custom"));
    assert!(product.is_mapped_section("Product"));
    let custom = product.section("Custom").unwrap();
    assert_eq!(custom.path.to_string(), "Values/Custom");
    assert_eq!(custom.value, None);
    assert_eq!(
        section_at(custom, &["Thing"]).unwrap().value.as_deref(),
        Some("abc")
    );
    assert_eq!(
        product
            .asset_children
            .iter()
            .map(|section| section.name.as_str())
            .collect::<Vec<_>>(),
        vec!["ExtraAssetChild"]
    );
    assert_eq!(
        product.asset_children[0].path.to_string(),
        "ExtraAssetChild"
    );
    assert_eq!(product.asset_children[0].value.as_deref(), Some("z"));
    // JSON round-trip of a projection (serde support for CLI/GUI transport).
    let json = serde_json::to_string(&product).unwrap();
    let decoded: AssetProjection = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, product);

    // Product read helpers on the same synthetic view.
    let product_view = AssetView::for_guid(&document, Some(&catalog), "100").unwrap();
    assert_eq!(
        product_view.read_i64(&p(paths::PRODUCT_BASE_PRICE)),
        Ok(Some(7))
    );
    assert_eq!(
        product_view.read_f64(&p(paths::PRODUCT_CIV_LEVEL)),
        Ok(Some(2.0))
    );
    assert_eq!(
        product_view.read_bool(&p("Values/Product/IsAbstract")),
        Ok(Some(true))
    );
    assert_eq!(
        product_view.read_text(&p(paths::STANDARD_NAME)).as_deref(),
        Some("Synthetic Product")
    );
    let region_entries = product_view.read_list(&p("Values/Product/ProductionRegions"), "Item");
    assert_eq!(region_entries.len(), 2);
    assert_eq!(region_entries[0].get("RegionType"), Some("Moderate"));
    assert_eq!(region_entries[1].get("RegionType"), Some("Arctic"));

    // ----- FarmBuilding / Farmfield -----
    let farm = AssetView::for_guid(&document, Some(&catalog), "200")
        .unwrap()
        .project();
    let fields = as_building(&farm);
    assert_eq!(fields.associated_regions, vec!["Moderate"]);
    assert_eq!(fields.build_mode_random_rotation, Some(90));
    assert_eq!(fields.terrain_type.as_deref(), Some("Coast"));
    assert_eq!(
        fields.model_filenames,
        vec!["data/graphics/buildings/farm.cfg"]
    );
    assert_eq!(fields.costs.len(), 2);
    assert_eq!(fields.costs[0].ingredient.as_deref(), Some("1010017"));
    assert_eq!(fields.costs[0].amount, Some(500));
    assert_eq!(fields.costs[1].ingredient.as_deref(), Some("1010196"));
    assert_eq!(fields.costs[1].amount, None);
    assert_eq!(fields.influence_cost_type.as_deref(), Some("Farm"));
    assert_eq!(fields.influence_cost_points, Some(3));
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
    assert!(fields.factory_inputs.is_empty());
    assert_eq!(fields.cycle_time, Some(60));
    assert_eq!(fields.needed_fertility.as_deref(), Some("1010571"));
    assert!(fields.public_service.is_none());
    assert!(fields.slot_type.is_none());
    // Shared building struct is reused across families; remaining sections still visible.
    assert!(farm.is_mapped_section("FactoryBase"));
    assert!(!farm.is_mapped_section("SoundEmitter"));
    assert_eq!(
        farm.remaining_sections()
            .iter()
            .map(|section| section.name.as_str())
            .collect::<Vec<_>>(),
        vec!["SoundEmitter"]
    );
    assert_eq!(
        section_at(
            farm.section("SoundEmitter").unwrap(),
            &["ActiveSounds", "Item", "Sound"]
        )
        .unwrap()
        .value
        .as_deref(),
        Some("214800")
    );

    let field = AssetView::for_guid(&document, Some(&catalog), "201")
        .unwrap()
        .project();
    let fields = as_building(&field);
    assert_eq!(fields.associated_regions, vec!["Colony01"]);
    assert_eq!(fields.cycle_time, Some(30));
    assert_eq!(fields.costs.len(), 1);
    assert_eq!(fields.costs[0].amount, Some(5));
    assert!(fields.maintenance.is_empty());
    assert!(fields.needed_fertility.is_none());

    // ----- Factory family -----
    let factory = AssetView::for_guid(&document, Some(&catalog), "300")
        .unwrap()
        .project();
    let fields = as_building(&factory);
    assert_eq!(fields.associated_regions, vec!["Moderate"]);
    assert_eq!(fields.build_mode_random_rotation, Some(180));
    assert_eq!(fields.terrain_type.as_deref(), Some("Land"));
    assert_eq!(fields.cycle_time, Some(120));
    assert_eq!(fields.is_main_factory, Some(true));
    assert_eq!(fields.needed_fertility.as_deref(), Some("120017"));
    assert_eq!(fields.factory_inputs.len(), 2);
    assert_eq!(fields.factory_inputs[0].product.as_deref(), Some("1010219"));
    assert_eq!(fields.factory_inputs[0].amount, Some(1));
    assert_eq!(fields.factory_inputs[0].storage_amount, Some(4));
    assert_eq!(fields.factory_inputs[1].product.as_deref(), Some("1010222"));
    assert_eq!(fields.factory_inputs[1].storage_amount, Some(2));
    assert_eq!(fields.factory_outputs.len(), 1);
    assert_eq!(
        fields.factory_outputs[0].product.as_deref(),
        Some("1010223")
    );
    assert_eq!(fields.maintenance.len(), 2);
    assert_eq!(fields.maintenance[1].product.as_deref(), Some("1010115"));

    let slot = AssetView::for_guid(&document, Some(&catalog), "400")
        .unwrap()
        .project();
    let fields = as_building(&slot);
    assert_eq!(fields.slot_type.as_deref(), Some("Iron"));
    assert_eq!(fields.work_area.as_deref(), Some("1010543"));
    assert_eq!(fields.cycle_time, Some(15));
    assert_eq!(
        fields.factory_outputs[0].product.as_deref(),
        Some("1010227")
    );

    let heavy = AssetView::for_guid(&document, Some(&catalog), "500")
        .unwrap()
        .project();
    let fields = as_building(&heavy);
    assert_eq!(fields.factory_inputs.len(), 2);
    assert_eq!(
        fields.factory_outputs[0].product.as_deref(),
        Some("1010223")
    );
    assert_eq!(fields.factory_outputs[0].amount, Some(120));
    assert_eq!(fields.cycle_time, Some(120));
    assert_eq!(fields.maintenance[0].product.as_deref(), Some("1010117"));

    // ----- Item family -----
    let guildhouse = AssetView::for_guid(&document, Some(&catalog), "600")
        .unwrap()
        .project();
    let fields = as_item(&guildhouse);
    assert_eq!(fields.max_stack_size, Some(1));
    assert_eq!(fields.rarity.as_deref(), Some("Legendary"));
    assert_eq!(fields.item_type.as_deref(), Some("Specialist"));
    assert_eq!(fields.trade_price, Some(750_000));
    assert_eq!(fields.allocation.as_deref(), Some("Guildhouse"));
    assert_eq!(fields.item_set.as_deref(), Some("191117"));
    assert_eq!(fields.exclusive_group.as_deref(), Some("190000"));
    assert_eq!(fields.flotsam.as_deref(), Some("100554"));
    assert_eq!(fields.has_action, Some(true));
    assert_eq!(fields.effect_targets, vec!["1010296", "1010299"]);
    let action = &fields.action;
    assert_eq!(action.item_action.as_deref(), Some("Buff"));
    assert_eq!(action.action_target.as_deref(), Some("2001744"));
    assert_eq!(action.item_target.as_deref(), Some("TargetA"));
    assert_eq!(action.item_scope.as_deref(), Some("ScopeA"));
    assert_eq!(action.active_buff.as_deref(), Some("123"));
    assert_eq!(action.charges, Some(3));
    assert_eq!(action.action_duration, Some(30));
    assert_eq!(action.action_cooldown, Some(2000));
    assert_eq!(action.action_distance, Some(10));
    assert_eq!(action.action_description.as_deref(), Some("19180"));
    assert_eq!(action.is_destroyed_after_cooldown, Some(true));
    assert_eq!(action.can_end_item_action, Some(false));
    assert_eq!(action.stop_movement_on_interaction, Some(true));
    assert_eq!(action.repair_speed, Some(15.0));
    assert_eq!(fields.expedition.base_morale, Some(0));
    assert_eq!(fields.expedition.attributes.len(), 1);
    assert_eq!(
        fields.expedition.attributes[0].attribute.as_deref(),
        Some("Crafting")
    );
    assert_eq!(fields.expedition.attributes[0].amount, Some(50));
    assert_eq!(fields.expedition.item_difficulties.as_deref(), Some("Hard"));
    assert_eq!(fields.expedition.fluff_text.as_deref(), Some("12587"));
    assert_eq!(
        fields
            .upgrades
            .iter()
            .map(|upgrade| upgrade.name.as_str())
            .collect::<Vec<_>>(),
        vec!["FactoryUpgrade", "BuildingUpgrade", "CultureUpgrade"]
    );
    assert!(guildhouse.is_mapped_section("FactoryUpgrade"));
    let factory_upgrade = guildhouse.section("FactoryUpgrade").unwrap();
    assert_eq!(factory_upgrade.path.to_string(), "Values/FactoryUpgrade");
    assert_eq!(
        section_at(factory_upgrade, &["ProductivityUpgrade", "Value"])
            .unwrap()
            .value
            .as_deref(),
        Some("50")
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
        guildhouse
            .remaining_sections()
            .iter()
            .map(|section| section.name.as_str())
            .collect::<Vec<_>>(),
        vec!["Locked"]
    );

    let townhall = AssetView::for_guid(&document, Some(&catalog), "601")
        .unwrap()
        .project();
    let fields = as_item(&townhall);
    assert_eq!(fields.rarity.as_deref(), Some("Rare"));
    assert_eq!(fields.trade_price, Some(123_000));
    assert_eq!(fields.effect_targets, vec!["190762"]);
    assert_eq!(
        fields
            .upgrades
            .iter()
            .map(|upgrade| upgrade.name.as_str())
            .collect::<Vec<_>>(),
        vec!["ResidenceUpgrade"]
    );

    let culture = AssetView::for_guid(&document, Some(&catalog), "602")
        .unwrap()
        .project();
    let fields = as_item(&culture);
    assert_eq!(fields.item_set.as_deref(), Some("191117"));
    assert_eq!(fields.trade_price, Some(65_000));
    assert_eq!(fields.upgrades.len(), 1);
    assert_eq!(fields.upgrades[0].name, "CultureUpgrade");
    // Cost on an item is preserved as a remaining section, not dropped.
    assert!(culture.section("Cost").is_some());
    assert!(
        culture
            .remaining_sections()
            .iter()
            .any(|section| section.name == "Cost")
    );

    let harbor = AssetView::for_guid(&document, Some(&catalog), "603")
        .unwrap()
        .project();
    let fields = as_item(&harbor);
    assert_eq!(fields.rarity.as_deref(), Some("Legendary"));
    assert_eq!(fields.trade_price, Some(990_000));
    assert_eq!(fields.upgrades[0].name, "ShipyardUpgrade");
    assert_eq!(
        section_at(&fields.upgrades[0], &["ConstructionCostInPercent"])
            .unwrap()
            .value
            .as_deref(),
        Some("-35")
    );

    let quest = AssetView::for_guid(&document, Some(&catalog), "604")
        .unwrap()
        .project();
    let fields = as_item(&quest);
    assert_eq!(fields.flotsam.as_deref(), Some("100554"));
    assert_eq!(fields.rarity, None);
    assert_eq!(fields.trade_price, None);
    assert!(fields.effect_targets.is_empty());
    assert!(fields.upgrades.is_empty());
    assert_eq!(fields.action.item_action, None);

    let vehicle = AssetView::for_guid(&document, Some(&catalog), "605")
        .unwrap()
        .project();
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

    let fluff = AssetView::for_guid(&document, Some(&catalog), "606")
        .unwrap()
        .project();
    let fields = as_item(&fluff);
    assert_eq!(fields.rarity, None);
    assert_eq!(fields.trade_price, None);
    assert!(fields.effect_targets.is_empty());
    assert!(fields.upgrades.is_empty());
    assert_eq!(fields.expedition.base_morale, Some(0));

    // ----- Ship family -----
    let trade_ship = AssetView::for_guid(&document, Some(&catalog), "700")
        .unwrap()
        .project();
    let fields = as_ship(&trade_ship);
    assert_eq!(
        fields.model_filenames,
        vec!["data/graphics/vehicle/trader/trader.cfg"]
    );
    assert_eq!(fields.mesh_placement.as_deref(), Some("Dynamic"));
    assert_eq!(fields.walking.forward_speed, Some(5.2));
    assert_eq!(fields.walking.acceleration, Some(0.5));
    assert_eq!(fields.walking.deceleration, Some(1.0));
    assert_eq!(fields.walking.turn_radius, Some(8.0));
    assert_eq!(fields.walking.turn_speed, Some(20.0));
    assert_eq!(fields.walking.turn_around_radius, Some(8.0));
    assert_eq!(fields.walking.turn_speed_in_place, Some(20.0));
    assert_eq!(fields.walking.reservation_length, Some(16.0));
    assert_eq!(fields.walking.reservation_width, Some(6.0));
    assert_eq!(fields.walking.leaning_max_angle, Some(-10.0));
    assert_eq!(fields.walking.wind_min_slowdown_factor, Some(1.0));
    assert_eq!(fields.walking.wind_max_speedup_factor, Some(1.0));
    assert_eq!(fields.walking.cargo_full_factor, Some(0.8));
    assert_eq!(fields.walking.path_planner_layer.as_deref(), Some("Water"));
    assert_eq!(fields.attackable.maximum_hit_points, Some(5000));
    assert_eq!(fields.attackable.self_heal_per_heal_tick, Some(5.0));
    assert_eq!(
        fields.attackable.self_heal_paused_time_if_attacked,
        Some(60_000)
    );
    assert_eq!(fields.attackable.hp_bar_offset, Some(4.5));
    assert_eq!(fields.attackable.alert_range, Some(150.0));
    assert_eq!(fields.attackable.armor_type.as_deref(), Some("Light"));
    assert!(fields.attacker.is_none());
    assert_eq!(fields.item_container.socket_count, Some(3));
    assert_eq!(fields.item_container.slot_count, Some(6));
    assert_eq!(
        fields.item_container.socket_allocation,
        vec!["Ship", "SteamShip", "Tradeship"]
    );
    assert_eq!(fields.item_container.stack_limit, Some(100));
    assert_eq!(
        fields.item_container.fixed_slot_content.as_deref(),
        Some("0")
    );
    assert_eq!(fields.ship_maintenance, Some(100));
    assert_eq!(fields.costs.len(), 2);
    assert_eq!(fields.costs[0].ingredient.as_deref(), Some("1010218"));
    assert_eq!(fields.costs[0].amount, Some(20));
    assert_eq!(fields.influence_cost_type.as_deref(), Some("TradeShip"));
    assert_eq!(fields.influence_cost_points, Some(12));
    assert_eq!(fields.expedition.base_morale, Some(70));
    assert!(fields.trade_route_vehicle);
    assert!(!fields.event_trader);
    assert!(trade_ship.is_mapped_section("Walking"));
    assert!(!trade_ship.is_mapped_section("Stance"));
    assert_eq!(
        trade_ship
            .remaining_sections()
            .iter()
            .map(|section| section.name.as_str())
            .collect::<Vec<_>>(),
        vec!["Stance"]
    );
    assert_eq!(
        trade_ship.section("Stance").unwrap().value.as_deref(),
        Some("")
    );
    let json = serde_json::to_string(&trade_ship).unwrap();
    assert_eq!(
        serde_json::from_str::<AssetProjection>(&json).unwrap(),
        trade_ship
    );

    let war_ship = AssetView::for_guid(&document, Some(&catalog), "800")
        .unwrap()
        .project();
    let fields = as_ship(&war_ship);
    let attacker = fields.attacker.as_ref().expect("warship attacker");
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
    assert_eq!(attacker.full_volley_time_max, Some(1.2));
    assert_eq!(fields.attackable.maximum_hit_points, Some(2000));
    assert_eq!(fields.attackable.self_heal_per_heal_tick, Some(1.389));
    assert_eq!(fields.item_container.socket_count, Some(2));
    assert_eq!(fields.item_container.slot_count, Some(3));
    assert!(fields.item_container.socket_allocation.is_empty());
    assert!(fields.trade_route_vehicle);
    assert!(!fields.event_trader);
    assert!(!war_ship.is_mapped_section("Stance"));

    let world_ship = AssetView::for_guid(&document, Some(&catalog), "900")
        .unwrap()
        .project();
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
    assert_eq!(
        world_ship
            .remaining_sections()
            .iter()
            .map(|section| section.name.as_str())
            .collect::<Vec<_>>(),
        vec!["WorldMapSound"]
    );

    let event_ship = AssetView::for_guid(&document, Some(&catalog), "1000")
        .unwrap()
        .project();
    let fields = as_ship(&event_ship);
    assert_eq!(fields.item_container.socket_count, Some(1));
    assert_eq!(fields.item_container.slot_count, Some(3));
    assert!(fields.trade_route_vehicle);
    assert!(fields.event_trader);
    assert!(fields.model_filenames.is_empty());
    assert_eq!(fields.costs[0].ingredient.as_deref(), Some("1010196"));

    // ----- PublicServiceBuilding -----
    let public = AssetView::for_guid(&document, Some(&catalog), "1100")
        .unwrap()
        .project();
    let fields = as_building(&public);
    assert_eq!(fields.associated_regions, vec!["Moderate"]);
    assert_eq!(fields.build_mode_random_rotation, Some(90));
    let service = fields
        .public_service
        .as_ref()
        .expect("public service block");
    assert_eq!(service.full_satisfaction_distance, Some(35));
    assert_eq!(service.no_satisfaction_distance, Some(70));
    assert_eq!(service.outputs, vec!["1010355"]);
    assert_eq!(fields.maintenance[0].product.as_deref(), Some("1010017"));
    assert_eq!(fields.maintenance[0].amount, Some(350));
    assert_eq!(fields.maintenance[0].inactive_amount, Some(175));
    assert_eq!(fields.costs[0].ingredient.as_deref(), Some("1010017"));
    assert_eq!(fields.costs[0].amount, Some(50_000));
    assert_eq!(
        fields.model_filenames,
        vec!["data/graphics/buildings/public/club.cfg"]
    );
}
