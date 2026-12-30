//! Saving an item.

use super::*;

/// Options for [`ItemEditor::save`]/[`ItemEditor::render_new_asset`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ItemSaveOptions {
    /// Newly allocated GUID for a passive-trade `RewardPool` asset.  Required
    /// when passive-trade goods/probability create a pool that does not exist
    /// yet (`GETFREEGUID` in SAVEITEM 57069).  May be any unused mod GUID.
    pub new_pool_guid: Option<String>,
    /// Lists of the game that already contain the item.
    pub known: KnownOrigins,
}

/// Where the game itself already offers one of its own items. Those entries
/// are not added a second time.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KnownOrigins {
    /// Reward pools (and the item's weight in them).
    pub rows: Vec<OriginRow>,
    /// Trelawney's crafting list (77).
    pub trelawney: bool,
    /// The Arctic crafting list (117422).
    pub arctic: bool,
}

/// Result of saving an item.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ItemSaveReport {
    /// Whether the model differed from the baseline / assets were produced.
    pub changed: bool,
    /// Companion `<ModOp>` requests (origin pools, craftable regions, passive
    /// reward pool).
    pub companion_modops: Vec<ModOpRequest>,
    /// Non-fatal notes (e.g. a pool could not be regenerated).
    pub warnings: Vec<String>,
}

/// Read `RewardPool/ItemsPool/Item` entries from a pool asset node.
pub fn read_reward_pool_items(doc: &Document, asset: NodeId) -> Vec<RewardPoolItem> {
    let mut out = Vec::new();
    let Some(values) = values_of(doc, asset) else {
        return out;
    };
    let Some(pool) = doc.child(values, "RewardPool") else {
        return out;
    };
    let Some(items) = doc.child(pool, "ItemsPool") else {
        return out;
    };
    for item in doc.children_named(items, "Item") {
        let entry = RewardPoolItem {
            item_link: leaf_value(doc, item, "ItemLink"),
            min_amount: leaf_value(doc, item, "MinAmount"),
            max_amount: leaf_value(doc, item, "MaxAmount"),
            weight: leaf_value(doc, item, "Weight"),
        };
        if entry.item_link.is_some()
            || entry.min_amount.is_some()
            || entry.max_amount.is_some()
            || entry.weight.is_some()
        {
            out.push(entry);
        }
    }
    out
}

/// The raw `<Asset Template="RewardPool">` markup for a passive-trade pool
/// (used both by [`reward_pool_asset`] and the companion ModOp plan).
pub fn reward_pool_xml(guid: &str, items: &[RewardPoolItem]) -> String {
    let mut xml = String::new();
    xml.push_str("<Asset><Template>RewardPool</Template><Values><Standard>");
    xml.push_str(&format!("<GUID>{}</GUID>", escape_xml_text(guid)));
    xml.push_str("<Name>reward pool</Name></Standard><RewardPool><ItemsPool>");
    let default_weight = if items.is_empty() {
        0
    } else {
        100 / items.len() as i64
    };
    for item in items {
        let Some(link) = &item.item_link else {
            continue;
        };
        xml.push_str("<Item>");
        xml.push_str(&format!("<ItemLink>{}</ItemLink>", escape_xml_text(link)));
        xml.push_str(&format!(
            "<MinAmount>{}</MinAmount>",
            escape_xml_text(item.min_amount.as_deref().unwrap_or("5"))
        ));
        xml.push_str(&format!(
            "<MaxAmount>{}</MaxAmount>",
            escape_xml_text(item.max_amount.as_deref().unwrap_or("5"))
        ));
        let weight = item
            .weight
            .clone()
            .unwrap_or_else(|| default_weight.to_string());
        xml.push_str(&format!("<Weight>{}</Weight>", escape_xml_text(&weight)));
        xml.push_str("</Item>");
    }
    xml.push_str("</ItemsPool><GenerateUniqueRewards>0</GenerateUniqueRewards></RewardPool></Values></Asset>");
    xml
}

/// Apply the item model to an existing asset node.  Shared by
/// [`ItemEditor::save`] and [`ItemEditor::render_new_asset`]; `model` may be
/// updated (new pool GUID allocation).
pub(super) fn apply_item(
    doc: &mut Document,
    asset: NodeId,
    values: NodeId,
    model: &ItemModel,
    baseline: &ItemModel,
    options: &ItemSaveOptions,
    model_out: &mut ItemModel,
) -> EditorResult<ItemSaveReport> {
    let mut report = ItemSaveReport::default();
    let mut changed = false;
    let (model, baseline) = (&without_zeros(model), &without_zeros(baseline));

    // Template / GUID standard fields.  For an existing asset only patch when
    // the model changed; `render_new_asset` passes baseline values equal to
    // the shell.
    if normalize_opt(&Some(model.template.clone()))
        != normalize_opt(&Some(baseline.template.clone()))
    {
        // `Template` is a direct child of `<Asset>`.
        let template = model.template.as_str();
        if let Some(existing) = doc.child(asset, "Template") {
            doc.set_text_content(existing, template)?;
        } else {
            let node = doc.new_element("Template")?;
            doc.set_text_content(node, template)?;
            doc.prepend_child(asset, node)?;
        }
        changed = true;
    }
    if normalize_opt(&Some(model.guid.clone())) != normalize_opt(&Some(baseline.guid.clone())) {
        let guid = Some(model.guid.clone());
        let old = Some(baseline.guid.clone());
        changed |= patch_text(doc, values, &["Standard"], "GUID", &guid, &old)?;
    }
    changed |= patch_standard(doc, values, &model.standard, &baseline.standard, true)?;

    // ---- Item section -----------------------------------------------------
    {
        let cur = &model.item;
        let base = &baseline.item;
        changed |= patch_text(
            doc,
            values,
            &["Item"],
            "MaxStackSize",
            &cur.max_stack_size,
            &base.max_stack_size,
        )?;
        changed |= patch_text(doc, values, &["Item"], "Rarity", &cur.rarity, &base.rarity)?;
        changed |= patch_text(
            doc,
            values,
            &["Item"],
            "ItemType",
            &cur.item_type,
            &base.item_type,
        )?;
        changed |= patch_text(
            doc,
            values,
            &["Item"],
            "Allocation",
            &cur.allocation,
            &base.allocation,
        )?;
        changed |= patch_text(
            doc,
            values,
            &["Item"],
            "TradePrice",
            &cur.trade_price,
            &base.trade_price,
        )?;
    }

    // ---- ItemAction (only for ItemSpecialAction) --------------------------
    if model.template == "ItemSpecialAction" {
        let cur = &model.item_action;
        let base = &baseline.item_action;
        changed |= patch_text(
            doc,
            values,
            &["ItemAction"],
            "ActiveBuff",
            &cur.active_buff,
            &base.active_buff,
        )?;
        changed |= patch_text(
            doc,
            values,
            &["ItemAction"],
            "ItemAction",
            &cur.item_action,
            &base.item_action,
        )?;
        // Fixed defect: load/schema use ActionTarget/ActionScope.
        changed |= patch_text(
            doc,
            values,
            &["ItemAction"],
            "ActionTarget",
            &cur.action_target,
            &base.action_target,
        )?;
        changed |= patch_text(
            doc,
            values,
            &["ItemAction"],
            "ActionScope",
            &cur.action_scope,
            &base.action_scope,
        )?;
        changed |= patch_bool(
            doc,
            values,
            &["ItemAction"],
            "IsDestroyedAfterCooldown",
            cur.is_destroyed_after_cooldown,
            base.is_destroyed_after_cooldown,
            "1",
            false,
        )?;
        changed |= patch_bool(
            doc,
            values,
            &["ItemAction"],
            "CanEndItemAction",
            cur.can_end_item_action,
            base.can_end_item_action,
            "1",
            false,
        )?;
        changed |= patch_bool(
            doc,
            values,
            &["ItemAction"],
            "StopMovementOnInteraction",
            cur.stop_movement_on_interaction,
            base.stop_movement_on_interaction,
            "1",
            false,
        )?;
        changed |= patch_text(
            doc,
            values,
            &["ItemAction"],
            "Charges",
            &cur.charges,
            &base.charges,
        )?;
        // Fixed defect: duration is its own field (legacy used charges).
        // GUI values are `m:ss`; save as milliseconds.
        let duration = cur
            .action_duration
            .as_deref()
            .and_then(minutes_seconds_to_ms)
            .map(|ms| ms.to_string());
        let base_duration = base
            .action_duration
            .as_deref()
            .and_then(minutes_seconds_to_ms)
            .map(|ms| ms.to_string());
        if normalize_opt(&cur.action_duration) != normalize_opt(&base.action_duration) {
            changed |= patch_text(
                doc,
                values,
                &["ItemAction"],
                "ActionDuration",
                &duration,
                &base_duration,
            )?;
        }
        let cooldown = cur
            .action_cooldown
            .as_deref()
            .and_then(minutes_seconds_to_ms)
            .map(|ms| ms.to_string());
        let base_cooldown = base
            .action_cooldown
            .as_deref()
            .and_then(minutes_seconds_to_ms)
            .map(|ms| ms.to_string());
        if normalize_opt(&cur.action_cooldown) != normalize_opt(&base.action_cooldown) {
            changed |= patch_text(
                doc,
                values,
                &["ItemAction"],
                "ActionCooldown",
                &cooldown,
                &base_cooldown,
            )?;
        }
        changed |= patch_text(
            doc,
            values,
            &["ItemAction"],
            "ActionDistance",
            &cur.action_distance,
            &base.action_distance,
        )?;
    }

    // ---- DivingBellUpgrade ------------------------------------------------
    changed |= patch_diving_bell(doc, values, &model.diving_bell, &baseline.diving_bell)?;

    // ---- FactoryUpgrade ---------------------------------------------------
    changed |= patch_factory_upgrade(doc, values, &model.factory, &baseline.factory)?;

    // ---- ItemEffect/EffectTargets ----------------------------------------
    if model.item_effect.targets != baseline.item_effect.targets {
        let targets = &model.item_effect.targets;
        rebuild_item_list(
            doc,
            values,
            &["ItemEffect", "EffectTargets"],
            targets.is_empty(),
            |doc, parent| {
                for target in targets {
                    let item = append_child(doc, parent, "Item")?;
                    append_leaf(doc, item, "GUID", target)?;
                }
                Ok(())
            },
        )?;
        changed = true;
    }

    // ---- ExpeditionAttribute ---------------------------------------------
    changed |= model
        .expedition
        .patch(&baseline.expedition, doc, values, false)?;

    // ---- ResidenceUpgrade -------------------------------------------------
    changed |= patch_residence(doc, values, &model.residence, &baseline.residence)?;

    // ---- PopulationUpgrade ------------------------------------------------
    changed |= patch_population(doc, values, &model.population, &baseline.population)?;

    // ---- CraftableItem/CraftingCosts -------------------------------------
    if model.crafting_costs != baseline.crafting_costs {
        let costs = &model.crafting_costs;
        if costs.is_empty() {
            // Keep an empty `<CraftableItem/>` when it already existed; remove
            // only the costs list.
            if existing_container(doc, values, &["CraftableItem"]).is_some() {
                remove_container(doc, values, &["CraftableItem", "CraftingCosts"]);
            }
        } else {
            ensure_section(doc, values, "CraftableItem")?;
            rebuild_named_list(
                doc,
                values,
                &["CraftableItem", "CraftingCosts"],
                "Item",
                false,
                |doc, parent| {
                    for cost in costs {
                        let item = append_child(doc, parent, "Item")?;
                        if let Some(product) = &cost.product {
                            append_leaf(doc, item, "Product", product)?;
                        }
                        if let Some(amount) = &cost.amount {
                            append_leaf(doc, item, "Amount", amount)?;
                        }
                    }
                    Ok(())
                },
            )?;
        }
        changed = true;
    }

    // ---- TradeShipUpgrade -------------------------------------------------
    {
        let cur = &model.trade_ship;
        let base = &baseline.trade_ship;
        if normalize_opt(&cur.active_trade_price_in_percent)
            != normalize_opt(&base.active_trade_price_in_percent)
        {
            // Display value = XML - 100; write scalar leaf (fixed defect).
            let raw = normalize_opt(&cur.active_trade_price_in_percent)
                .and_then(|display| autoit_number(&display))
                .map(|number| format_autoit_number(number + 100.0));
            let base_raw = normalize_opt(&base.active_trade_price_in_percent)
                .and_then(|display| autoit_number(&display))
                .map(|number| format_autoit_number(number + 100.0));
            changed |= patch_text(
                doc,
                values,
                &["TradeShipUpgrade"],
                "ActiveTradePriceInPercent",
                &raw,
                &base_raw,
            )?;
        }
        changed |= patch_percental(
            doc,
            values,
            &["TradeShipUpgrade", "LoadingSpeedUpgrade"],
            "Value",
            &cur.loading_speed,
            &base.loading_speed,
            true,
        )?;
    }

    // ---- VehicleUpgrade ---------------------------------------------------
    {
        let cur = &model.vehicle;
        let base = &baseline.vehicle;
        changed |= patch_percental(
            doc,
            values,
            &["VehicleUpgrade", "MaintainanceUpgrade"],
            "Value",
            &cur.maintainance,
            &base.maintainance,
            true,
        )?;
        changed |= patch_percental(
            doc,
            values,
            &["VehicleUpgrade", "IgnoreDamageFactorUpgrade"],
            "Value",
            &cur.ignore_damage_factor,
            &base.ignore_damage_factor,
            true,
        )?;
        changed |= patch_percental(
            doc,
            values,
            &["VehicleUpgrade", "IgnoreWeightFactorUpgrade"],
            "Value",
            &cur.ignore_weight_factor,
            &base.ignore_weight_factor,
            true,
        )?;
        changed |= patch_percental(
            doc,
            values,
            &["VehicleUpgrade", "ForwardSpeedUpgrade"],
            "Value",
            &cur.forward_speed,
            &base.forward_speed,
            true,
        )?;
    }

    // ---- AttackerUpgrade --------------------------------------------------
    {
        let cur = &model.attacker;
        let base = &baseline.attacker;
        // Flame-thrower checkbox: `UseProjectile == 111134`; when unticked
        // the legacy code removed only that value.  We keep a non-111134 value
        // untouched because the checkbox stays false in both baseline/current.
        changed |= patch_bool(
            doc,
            values,
            &["AttackerUpgrade"],
            "UseProjectile",
            cur.flamethrower,
            base.flamethrower,
            "111134",
            true,
        )?;
        changed |= patch_text(
            doc,
            values,
            &["AttackerUpgrade", "DamageFactor", "Building"],
            "Factor",
            &cur.damage_building,
            &base.damage_building,
        )?;
        changed |= patch_text(
            doc,
            values,
            &["AttackerUpgrade", "DamageFactor", "SailShip"],
            "Factor",
            &cur.damage_sail_ship,
            &base.damage_sail_ship,
        )?;
        // Fixed defect: SteamShip, not DamageSteamShip.
        changed |= patch_text(
            doc,
            values,
            &["AttackerUpgrade", "DamageFactor", "SteamShip"],
            "Factor",
            &cur.damage_steam_ship,
            &base.damage_steam_ship,
        )?;
        changed |= patch_percental(
            doc,
            values,
            &["AttackerUpgrade", "AccuracyUpgrade"],
            "Value",
            &cur.accuracy,
            &base.accuracy,
            true,
        )?;
        changed |= patch_percental(
            doc,
            values,
            &["AttackerUpgrade", "AttackRangeUpgrade"],
            "Value",
            &cur.attack_range,
            &base.attack_range,
            true,
        )?;
        // 56852: a new attack range is also the line of sight.
        let line_of_sight = if cur.attack_range != base.attack_range
            && cur.line_of_sight_range == base.line_of_sight_range
        {
            &cur.attack_range
        } else {
            &cur.line_of_sight_range
        };
        changed |= patch_percental(
            doc,
            values,
            &["AttackerUpgrade", "LineOfSightRangeUpgrade"],
            "Value",
            line_of_sight,
            &base.line_of_sight_range,
            true,
        )?;
        model_out.attacker.line_of_sight_range = line_of_sight.clone();
        changed |= patch_percental(
            doc,
            values,
            &["AttackerUpgrade", "BaseDamageUpgrade"],
            "Value",
            &cur.base_damage,
            &base.base_damage,
            true,
        )?;
    }

    // ---- AttackableUpgrade ------------------------------------------------
    changed |= patch_attackable_upgrade(doc, values, &model.attackable, &baseline.attackable)?;

    // ---- BuildingUpgrade --------------------------------------------------
    changed |= patch_building_upgrade(doc, values, &model.building, &baseline.building)?;

    // ---- ModuleOwnerUpgrade ----------------------------------------------
    changed |= patch_text(
        doc,
        values,
        &["ModuleOwnerUpgrade"],
        "ModuleLimitPercent",
        &model.module_limit_percent,
        &baseline.module_limit_percent,
    )?;

    // ---- InfluenceSourceUpgrade ------------------------------------------
    changed |= patch_percental(
        doc,
        values,
        &["InfluenceSourceUpgrade", "InfluenceAmounUpgrade"],
        "Value",
        &model.influence_amount,
        &baseline.influence_amount,
        false,
    )?;

    // ---- PowerplantUpgrade ------------------------------------------------
    changed |= patch_percental(
        doc,
        values,
        &["PowerplantUpgrade", "IndustrializationRangeUpgrade"],
        "Value",
        &model.powerplant_industrialization_range,
        &baseline.powerplant_industrialization_range,
        true,
    )?;

    // ---- CultureUpgrade ---------------------------------------------------
    changed |= patch_text(
        doc,
        values,
        &["CultureUpgrade", "AttractivenessUpgrade"],
        "Value",
        &model.attractiveness,
        &baseline.attractiveness,
    )?;

    // ---- VisitorHarborUpgrade --------------------------------------------
    changed |= patch_percental(
        doc,
        values,
        &["VisitorHarborUpgrade", "SpawnProbabilityFactor"],
        "Value",
        &model.visitor_harbor_spawn_probability,
        &baseline.visitor_harbor_spawn_probability,
        true,
    )?;

    // ---- KontorUpgrade ----------------------------------------------------
    {
        let cur = &model.kontor;
        let base = &baseline.kontor;
        changed |= patch_bool(
            doc,
            values,
            &["KontorUpgrade"],
            "HappinessIgnoresMorale",
            cur.happiness_ignores_morale,
            base.happiness_ignores_morale,
            "1",
            true,
        )?;
        changed |= patch_bool(
            doc,
            values,
            &["KontorUpgrade"],
            "BlockBuyShare",
            cur.block_buy_share,
            base.block_buy_share,
            "1",
            true,
        )?;
        changed |= patch_bool(
            doc,
            values,
            &["KontorUpgrade"],
            "BlockHostileTakeover",
            cur.block_hostile_takeover,
            base.block_hostile_takeover,
            "1",
            true,
        )?;
    }

    // ---- RepairCraneUpgrade ----------------------------------------------
    changed |= patch_repair_crane(doc, values, &model.repair_crane, &baseline.repair_crane)?;

    // ---- IndustrializableUpgrade / ItemContainerUpgrade -------------------
    changed |= patch_bool(
        doc,
        values,
        &["IndustrializableUpgrade"],
        "ProvideIndustrialization",
        model.provide_industrialization,
        baseline.provide_industrialization,
        "1",
        false,
    )?;
    if model.socket_count_upgrade != baseline.socket_count_upgrade {
        if model.socket_count_upgrade {
            changed |= patch_percental(
                doc,
                values,
                &["ItemContainerUpgrade", "SocketCountUpgrade"],
                "Value",
                &Some("1".to_string()),
                &None,
                false,
            )?;
        } else {
            remove_container(doc, values, &["ItemContainerUpgrade", "SocketCountUpgrade"]);
            changed = true;
        }
    }

    // ---- HeaterUpgrade / IrrigationUpgrade / PierUpgrade ------------------
    changed |= patch_percental(
        doc,
        values,
        &["HeaterUpgrade", "HeatRangeUpgrade"],
        "Value",
        &model.heater_range,
        &baseline.heater_range,
        true,
    )?;
    changed |= patch_text(
        doc,
        values,
        &["IrrigationUpgrade", "PipeCapacityUpgrade"],
        "Value",
        &model.irrigation_pipe_capacity,
        &baseline.irrigation_pipe_capacity,
    )?;
    changed |= patch_percental(
        doc,
        values,
        &["PierUpgrade", "PierSpeedUpgrade"],
        "Value",
        &model.pier_speed,
        &baseline.pier_speed,
        true,
    )?;

    // ---- ShipyardUpgrade/AddAssemblyOptions ------------------------------
    if model.shipyard_assembly_options != baseline.shipyard_assembly_options {
        let options_list = &model.shipyard_assembly_options;
        if options_list.is_empty() {
            // Legacy recreates an empty ShipyardUpgrade/AddAssemblyOptions.
            ensure_section(doc, values, "ShipyardUpgrade")?;
            ensure_path(doc, values, &["ShipyardUpgrade", "AddAssemblyOptions"])?;
            remove_children_named(
                doc,
                existing_container(doc, values, &["ShipyardUpgrade", "AddAssemblyOptions"])
                    .expect("just ensured"),
                "Item",
            );
        } else {
            rebuild_item_list(
                doc,
                values,
                &["ShipyardUpgrade", "AddAssemblyOptions"],
                false,
                |doc, parent| {
                    for option in options_list {
                        let item = append_child(doc, parent, "Item")?;
                        append_leaf(doc, item, "NewOption", option)?;
                    }
                    Ok(())
                },
            )?;
        }
        changed = true;
    }

    // ---- PassiveTradeGoodGenUpgrade --------------------------------------
    changed |= patch_passive_trade(
        doc,
        values,
        model,
        baseline,
        options,
        model_out,
        &mut report,
    )?;

    // ---- IncidentInfluencerUpgrade / IncidentInfectableUpgrade -----------
    changed |= patch_incident_influencer(
        doc,
        values,
        &model.incident_influencer,
        &baseline.incident_influencer,
    )?;
    changed |= patch_incident_infectable(
        doc,
        values,
        &model.incident_infectable,
        &baseline.incident_infectable,
    )?;

    // ---- Companion origin/craftable ModOps --------------------------------
    report
        .companion_modops
        .extend(item_origin_modops(model, &options.known));
    // The legacy saver also copies referenced ItemEffectTargetPool assets and
    // language text; those are export-module concerns (see module docs).
    report.changed = changed || report.changed;
    Ok(report)
}

/// The model without the zeros `SAVEITEM` leaves out (`If Int($READ) <> 0`,
/// 56452–57033).
fn without_zeros(model: &ItemModel) -> ItemModel {
    let mut model = model.clone();
    for field in [
        &mut model.item_action.charges,
        &mut model.item_action.action_distance,
        &mut model.item_action.active_buff,
        &mut model.trade_ship.active_trade_price_in_percent,
        &mut model.trade_ship.loading_speed,
        &mut model.vehicle.maintainance,
        &mut model.vehicle.ignore_damage_factor,
        &mut model.vehicle.ignore_weight_factor,
        &mut model.vehicle.forward_speed,
        &mut model.attacker.damage_building,
        &mut model.attacker.damage_sail_ship,
        &mut model.attacker.damage_steam_ship,
        &mut model.attacker.accuracy,
        &mut model.attacker.attack_range,
        &mut model.attacker.line_of_sight_range,
        &mut model.attacker.base_damage,
        &mut model.module_limit_percent,
        &mut model.influence_amount,
        &mut model.powerplant_industrialization_range,
        &mut model.attractiveness,
        &mut model.visitor_harbor_spawn_probability,
        &mut model.heater_range,
        &mut model.irrigation_pipe_capacity,
        &mut model.pier_speed,
    ] {
        *field = normalized_nonzero(field);
    }
    model
}

/// Normalize a value for fields written only when nonzero
/// (`Int($READ) <> 0`): zero becomes `None`.
pub(super) fn normalized_nonzero(value: &Option<String>) -> Option<String> {
    match normalize_opt(value) {
        Some(text) if autoit_int(&text) != 0 => Some(text),
        _ => None,
    }
}

/// Normalize a value for fields written only when positive
/// (`Int($READ) > 0`): zero/negative becomes `None`.
pub(super) fn normalized_positive(value: &Option<String>) -> Option<String> {
    match normalize_opt(value) {
        Some(text) if autoit_int(&text) > 0 => Some(text),
        _ => None,
    }
}

/// `(path, field, current, baseline)` row of the `DivingBellUpgrade` patch table.
pub(super) type DivingBellField<'a> = (
    &'a [&'a str],
    &'a str,
    &'a Option<String>,
    &'a Option<String>,
);

/// Build the item-origin companion ModOps (`SAVEITEM` 57159–57207).
///
/// * research list types (`123536..=123704` or `120303..=120305`) are grouped
///   into one `add` ModOp of `<Item><Asset>GUID</Asset></Item>` entries
///   appended to `/Values/AssetPool/AssetList` (57167–57189);
/// * list type `77` is skipped here (NATE crafting is handled separately);
/// * other list types become one `add` ModOp per origin, appending
///   `<Item><ItemLink>GUID</ItemLink>[<Weight>w</Weight>]</Item>` to
///   `/Values/RewardPool/ItemsPool` (57172–57180).  A `Weight` is written when
///   the origin row carries one (the list-view helper adds `|50` for
///   `RewardItemPool` rows, 49358–49360);
/// * when the item is craftable and NATE Trelawney/Arctic is ticked, the item
///   is added to item crafter 77 / 117422 (57192–57207);
/// * lists of the game that already contain a game item (`known`) are not
///   extended again, only a changed weight is written.
pub fn item_origin_modops(model: &ItemModel, known: &KnownOrigins) -> Vec<ModOpRequest> {
    let mut requests = Vec::new();
    let guid = model.guid.as_str();
    let mut research: Vec<String> = Vec::new();
    for row in &model.origins {
        let list_type = row.list_type.trim();
        if list_type.is_empty() {
            continue;
        }
        let number = autoit_int(list_type);
        let is_research =
            (123_536..=123_704).contains(&number) || (120_303..=120_305).contains(&number);
        if is_research {
            research.push(list_type.to_string());
            continue;
        }
        if list_type == "77" {
            continue;
        }
        let weight = normalize_opt(&row.weight)
            .map(|weight| format!("<Weight>{}</Weight>", escape_xml_text(&weight)));
        let same_list = |known: &&OriginRow| known.list_type.trim() == list_type;
        if let Some(known) = known.rows.iter().find(same_list) {
            if known.weight != row.weight
                && let Some(weight) = weight
            {
                requests.push(ModOpRequest::new(
                    "replace",
                    list_type,
                    &format!("/Values/RewardPool/ItemsPool/Item[ItemLink='{guid}']/Weight"),
                    weight,
                ));
            }
            continue;
        }
        let payload = format!(
            "<Item><ItemLink>{}</ItemLink>{}</Item>",
            escape_xml_text(guid),
            weight.unwrap_or_default()
        );
        requests.push(ModOpRequest::new(
            "add",
            list_type,
            "/Values/RewardPool/ItemsPool",
            payload,
        ));
    }
    if !research.is_empty() {
        let payload = format!("<Item><Asset>{}</Asset></Item>", escape_xml_text(guid));
        requests.push(ModOpRequest::new(
            "add",
            &research.join(","),
            "/Values/AssetPool/AssetList",
            payload,
        ));
    }
    if model.is_craftable() {
        for (enabled, list_guid, path) in [
            (
                model.nate_trelawney && !known.trelawney,
                "77",
                "/Values/ItemCrafter/CraftableItemsInRegion/Moderate/CraftableItems",
            ),
            (
                model.nate_arctic && !known.arctic,
                "117422",
                "/Values/ItemCrafter/CraftableItemsInRegion/Arctic/CraftableItems",
            ),
        ] {
            if enabled {
                requests.push(ModOpRequest::new(
                    "add",
                    list_guid,
                    path,
                    format!("<Item><Item>{}</Item></Item>", escape_xml_text(guid)),
                ));
            }
        }
    }
    requests
}

/// Build an `ItemEffectTargetPool` asset (used by `EFFECTLISTTOARRAY`,
/// 68054–68122).
///
/// The legacy function writes the asset into a new mod folder and two cache
/// folders; this builder produces the exact `<Asset>` content so the export
/// layer can write it.  `name` is the list name (the original cleaned it with
/// `CLEANSTRING` for `<Name>`/mod name).  The GUID must be freshly allocated
/// by the caller (legacy `GETFREEGUID`).
pub fn effect_list_asset(guid: &str, name: &str, guids: &[String]) -> EditorResult<Document> {
    let clean = clean_string(name, 1);
    let mut xml = String::new();
    xml.push_str("<Asset><Template>ItemEffectTargetPool</Template><Values><Standard>");
    xml.push_str(&format!("<GUID>{}</GUID>", escape_xml_text(guid)));
    xml.push_str(&format!("<Name>{}</Name>", escape_xml_text(&clean)));
    xml.push_str(
        "<IconFilename>data/ui/2kimages/main/icons/icon_arrowpoint_right.png</IconFilename>",
    );
    xml.push_str("</Standard><Text><LocaText><English><Text>Effect List</Text><Status>Exported</Status><ExportCount>1</ExportCount></English></LocaText><LineID>15231</LineID></Text>");
    xml.push_str("<ItemEffectTargetPool><EffectTargetGUIDs>");
    for target in guids {
        let target = target.trim();
        if target.is_empty() {
            continue;
        }
        xml.push_str(&format!(
            "<Item><GUID>{}</GUID></Item>",
            escape_xml_text(target)
        ));
    }
    xml.push_str("</EffectTargetGUIDs></ItemEffectTargetPool></Values></Asset>");
    Document::parse(&xml).map_err(EditorObjectError::from)
}

// The remaining Item helper implementations live below in the vehicle/public
// sections or in dedicated impl blocks further down this file.

/// Error raised by [`ShipyardState`] helpers (kept separate so callers can
/// treat "not in yard" as a normal case).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ShipyardError {
    /// The shipyard has no resolvable asset GUID.
    #[error("shipyard has no yard GUID")]
    NoYardGuid,
    /// The vehicle is not listed in the yard's `AssemblyOptions`.
    #[error("vehicle {0} is not in the shipyard assembly list")]
    NotInYard(String),
}

impl From<ShipyardError> for EditorObjectError {
    fn from(value: ShipyardError) -> Self {
        EditorObjectError::Shipyard(value.to_string())
    }
}

/// No-op placeholder impl kept so the item section compiles independently.
impl ItemModel {
    /// Convenience accessor: the first boost output entry.
    pub fn boost_output(&self) -> Option<&AdditionalOutput> {
        self.factory.boost_output()
    }
}
