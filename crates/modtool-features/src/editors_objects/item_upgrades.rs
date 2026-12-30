//! Saving the upgrades of an item.

use super::*;

pub(super) fn patch_diving_bell(
    doc: &mut Document,
    values: NodeId,
    cur: &DivingBellUpgrade,
    base: &DivingBellUpgrade,
) -> EditorResult<bool> {
    let mut changed = false;
    let fields: [DivingBellField; 15] = [
        (
            &["DivingBellUpgrade", "RarityWeightUpgrade", "Uncommon"],
            "AdditionalWeight",
            &cur.rarity_uncommon,
            &base.rarity_uncommon,
        ),
        (
            &["DivingBellUpgrade", "RarityWeightUpgrade", "Rare"],
            "AdditionalWeight",
            &cur.rarity_rare,
            &base.rarity_rare,
        ),
        (
            &["DivingBellUpgrade", "RarityWeightUpgrade", "Epic"],
            "AdditionalWeight",
            &cur.rarity_epic,
            &base.rarity_epic,
        ),
        (
            &["DivingBellUpgrade", "RarityWeightUpgrade", "Legendary"],
            "AdditionalWeight",
            &cur.rarity_legendary,
            &base.rarity_legendary,
        ),
        (
            &["DivingBellUpgrade", "AllocationWeightUpgrade", "GuildHouse"],
            "AdditionalWeight",
            &cur.allocation_guild_house,
            &base.allocation_guild_house,
        ),
        (
            &["DivingBellUpgrade", "AllocationWeightUpgrade", "TownHall"],
            "AdditionalWeight",
            &cur.allocation_town_hall,
            &base.allocation_town_hall,
        ),
        (
            &[
                "DivingBellUpgrade",
                "AllocationWeightUpgrade",
                "HarborOffice",
            ],
            "AdditionalWeight",
            &cur.allocation_harbor_office,
            &base.allocation_harbor_office,
        ),
        (
            &["DivingBellUpgrade", "AllocationWeightUpgrade", "Ship"],
            "AdditionalWeight",
            &cur.allocation_ship,
            &base.allocation_ship,
        ),
        (
            &["DivingBellUpgrade", "AllocationWeightUpgrade", "SailShip"],
            "AdditionalWeight",
            &cur.allocation_sail_ship,
            &base.allocation_sail_ship,
        ),
        (
            &["DivingBellUpgrade", "AllocationWeightUpgrade", "SteamShip"],
            "AdditionalWeight",
            &cur.allocation_steam_ship,
            &base.allocation_steam_ship,
        ),
        (
            &["DivingBellUpgrade", "AllocationWeightUpgrade", "Warship"],
            "AdditionalWeight",
            &cur.allocation_warship,
            &base.allocation_warship,
        ),
        (
            &["DivingBellUpgrade", "AllocationWeightUpgrade", "Tradeship"],
            "AdditionalWeight",
            &cur.allocation_tradeship,
            &base.allocation_tradeship,
        ),
        (
            &["DivingBellUpgrade", "AllocationWeightUpgrade", "Museum"],
            "AdditionalWeight",
            &cur.allocation_museum,
            &base.allocation_museum,
        ),
        (
            &["DivingBellUpgrade", "AllocationWeightUpgrade", "Zoo"],
            "AdditionalWeight",
            &cur.allocation_zoo,
            &base.allocation_zoo,
        ),
        (
            &["DivingBellUpgrade", "ScrapAmountLevelUpgrade"],
            "Value",
            &cur.scrap_amount_level,
            &base.scrap_amount_level,
        ),
    ];
    for (path, field, current, baseline) in fields {
        // Legacy guards for DivingBellUpgrade are `Int($READ) > 0`.
        changed |= patch_text(
            doc,
            values,
            path,
            field,
            &normalized_positive(current),
            &normalized_positive(baseline),
        )?;
    }
    Ok(changed)
}

pub(super) fn patch_factory_upgrade(
    doc: &mut Document,
    values: NodeId,
    cur: &FactoryUpgrade,
    base: &FactoryUpgrade,
) -> EditorResult<bool> {
    let mut changed = false;
    changed |= patch_percental(
        doc,
        values,
        &["FactoryUpgrade", "ProductivityUpgrade"],
        "Value",
        &normalized_nonzero(&cur.productivity),
        &normalized_nonzero(&base.productivity),
        true,
    )?;
    changed |= patch_percental(
        doc,
        values,
        &["FactoryUpgrade", "NeededAreaPercentUpgrade"],
        "Value",
        &normalized_nonzero(&cur.needed_area_percent),
        &normalized_nonzero(&base.needed_area_percent),
        false,
    )?;
    changed |= patch_text(
        doc,
        values,
        &["FactoryUpgrade"],
        "AddedFertility",
        &normalized_nonzero(&cur.added_fertility),
        &normalized_nonzero(&base.added_fertility),
    )?;

    if cur.replace_inputs != base.replace_inputs {
        let list = &cur.replace_inputs;
        // Fixed defect: the AutoIt loop ran one past the end (`To $COUNT`).
        rebuild_item_list(
            doc,
            values,
            &["FactoryUpgrade", "ReplaceInputs"],
            list.is_empty(),
            |doc, parent| {
                for entry in list {
                    let item = append_child(doc, parent, "Item")?;
                    if let Some(old) = normalized_nonzero(&entry.old_input) {
                        append_leaf(doc, item, "OldInput", &old)?;
                    }
                    if let Some(new) = normalized_nonzero(&entry.new_input) {
                        append_leaf(doc, item, "NewInput", &new)?;
                    }
                }
                Ok(())
            },
        )?;
        changed = true;
    }

    if cur.input_amounts != base.input_amounts {
        let list = &cur.input_amounts;
        rebuild_item_list(
            doc,
            values,
            &["FactoryUpgrade", "InputAmountUpgrade"],
            list.is_empty(),
            |doc, parent| {
                for entry in list {
                    let item = append_child(doc, parent, "Item")?;
                    if let Some(product) = normalized_nonzero(&entry.product) {
                        append_leaf(doc, item, "Product", &product)?;
                    }
                    if let Some(amount) = normalize_opt(&entry.amount) {
                        append_leaf(doc, item, "Amount", &amount)?;
                    }
                }
                Ok(())
            },
        )?;
        changed = true;
    }

    if cur.additional_outputs != base.additional_outputs {
        let list = &cur.additional_outputs;
        rebuild_item_list(
            doc,
            values,
            &["FactoryUpgrade", "AdditionalOutput"],
            list.is_empty(),
            |doc, parent| {
                for entry in list {
                    let is_boost = entry.is_boost();
                    let amount = normalize_opt(&entry.amount);
                    let cycle = normalize_opt(&entry.additional_output_cycle);
                    let product = normalize_opt(&entry.product);
                    // Legacy only wrote the boost item when both amount and
                    // ratio were positive (56435–56440); regular rows need a
                    // product (56443–56449).
                    let write = if is_boost {
                        amount
                            .as_deref()
                            .map(|v| autoit_int(v) > 0)
                            .unwrap_or(false)
                            && cycle.as_deref().map(|v| autoit_int(v) > 0).unwrap_or(false)
                    } else {
                        product.is_some()
                    };
                    if !write {
                        continue;
                    }
                    let item = append_child(doc, parent, "Item")?;
                    if is_boost {
                        append_leaf(doc, item, "ForceProductSameAsFactoryOutput", "1")?;
                    } else if let Some(product) = &product {
                        append_leaf(doc, item, "Product", product)?;
                    }
                    if let Some(cycle) = &cycle {
                        append_leaf(doc, item, "AdditionalOutputCycle", cycle)?;
                    }
                    if let Some(amount) = &amount {
                        append_leaf(doc, item, "Amount", amount)?;
                    }
                }
                Ok(())
            },
        )?;
        changed = true;
    }
    Ok(changed)
}

pub(super) fn patch_residence(
    doc: &mut Document,
    values: NodeId,
    cur: &ResidenceUpgrade,
    base: &ResidenceUpgrade,
) -> EditorResult<bool> {
    let mut changed = false;
    changed |= patch_text(
        doc,
        values,
        &["ResidenceUpgrade"],
        "AdditionalHappiness",
        &normalized_nonzero(&cur.additional_happiness),
        &normalized_nonzero(&base.additional_happiness),
    )?;
    changed |= patch_text(
        doc,
        values,
        &["ResidenceUpgrade"],
        "WorkforceModifierInPercent",
        &normalized_nonzero(&cur.workforce_modifier_in_percent),
        &normalized_nonzero(&base.workforce_modifier_in_percent),
    )?;
    changed |= patch_text(
        doc,
        values,
        &["ResidenceUpgrade"],
        "TaxModifierInPercent",
        &normalized_nonzero(&cur.tax_modifier_in_percent),
        &normalized_nonzero(&base.tax_modifier_in_percent),
    )?;
    if cur.need_provides != base.need_provides {
        let list = &cur.need_provides;
        rebuild_item_list(
            doc,
            values,
            &["ResidenceUpgrade", "NeedProvideNeedUpgrade"],
            list.is_empty(),
            |doc, parent| {
                for entry in list {
                    let Some(provided) = normalized_nonzero(&entry.provided_need) else {
                        continue;
                    };
                    let Some(substitute) = normalized_nonzero(&entry.substitute_need) else {
                        continue;
                    };
                    let item = append_child(doc, parent, "Item")?;
                    append_leaf(doc, item, "ProvidedNeed", &provided)?;
                    append_leaf(doc, item, "SubstituteNeed", &substitute)?;
                }
                Ok(())
            },
        )?;
        changed = true;
    }
    if cur.good_consumptions != base.good_consumptions {
        let list = &cur.good_consumptions;
        // Fixed defect: AutoIt loaded only the last pair and its save loop ran
        // one past the end (`To $NEEDCOUNT`).
        rebuild_item_list(
            doc,
            values,
            &["ResidenceUpgrade", "GoodConsumptionUpgrade"],
            list.is_empty(),
            |doc, parent| {
                for entry in list {
                    let Some(need) = normalized_nonzero(&entry.provided_need) else {
                        continue;
                    };
                    let Some(amount) = normalize_opt(&entry.amount_in_percent) else {
                        continue;
                    };
                    let item = append_child(doc, parent, "Item")?;
                    append_leaf(doc, item, "ProvidedNeed", &need)?;
                    append_leaf(doc, item, "AmountInPercent", &amount)?;
                }
                Ok(())
            },
        )?;
        changed = true;
    }
    Ok(changed)
}

pub(super) fn patch_population(
    doc: &mut Document,
    values: NodeId,
    cur: &PopulationUpgrade,
    base: &PopulationUpgrade,
) -> EditorResult<bool> {
    let mut changed = false;
    changed |= patch_percental(
        doc,
        values,
        &["PopulationUpgrade", "ResidentsUpgrade"],
        "Value",
        &normalized_nonzero(&cur.residents_upgrade),
        &normalized_nonzero(&base.residents_upgrade),
        true,
    )?;
    changed |= patch_percental(
        doc,
        values,
        &["PopulationUpgrade", "StressUpgrade"],
        "Value",
        &normalized_nonzero(&cur.stress_upgrade),
        &normalized_nonzero(&base.stress_upgrade),
        true,
    )?;
    if cur.input_benefits != base.input_benefits {
        let list = &cur.input_benefits;
        rebuild_item_list(
            doc,
            values,
            &["PopulationUpgrade", "InputBenefitModifier"],
            list.is_empty(),
            |doc, parent| {
                for entry in list {
                    let Some(product) = normalized_nonzero(&entry.product) else {
                        continue;
                    };
                    let item = append_child(doc, parent, "Item")?;
                    append_leaf(doc, item, "Product", &product)?;
                    // Each entry keeps its own bonuses (fixed defect: the old
                    // code copied the last-loaded scalar values to every row).
                    for (field, value) in [
                        ("AdditionalMoney", &entry.additional_money),
                        ("AdditionalSupply", &entry.additional_supply),
                        ("AdditionalHappiness", &entry.additional_happiness),
                        ("AdditionalResearch", &entry.additional_research),
                    ] {
                        if let Some(value) = normalize_opt(value) {
                            append_leaf(doc, item, field, &value)?;
                        }
                    }
                }
                Ok(())
            },
        )?;
        changed = true;
    }
    Ok(changed)
}

pub(super) fn patch_attackable_upgrade(
    doc: &mut Document,
    values: NodeId,
    cur: &AttackableUpgradeFields,
    base: &AttackableUpgradeFields,
) -> EditorResult<bool> {
    let mut changed = false;
    // Active Healing: legacy load checked presence of the wrapper; save writes
    // Value=-100, Percental=1 when the box is ticked (56908–56913).
    if cur.active_healing != base.active_healing {
        if cur.active_healing {
            let value = Some("-100".to_string());
            let base_value = if base.active_healing {
                Some("-100".to_string())
            } else {
                None
            };
            changed |= patch_percental(
                doc,
                values,
                &["AttackableUpgrade", "SelfHealPausedTimeIfAttackedUpgrade"],
                "Value",
                &value,
                &base_value,
                true,
            )?;
        } else {
            remove_container(
                doc,
                values,
                &["AttackableUpgrade", "SelfHealPausedTimeIfAttackedUpgrade"],
            );
            changed = true;
        }
    }
    changed |= patch_percental(
        doc,
        values,
        &["AttackableUpgrade", "MaxHitpointsUpgrade"],
        "Value",
        &normalized_nonzero(&cur.max_hitpoints),
        &normalized_nonzero(&base.max_hitpoints),
        false,
    )?;
    changed |= patch_percental(
        doc,
        values,
        &["AttackableUpgrade", "SelfHealUpgrade"],
        "Value",
        &normalized_nonzero(&cur.self_heal),
        &normalized_nonzero(&base.self_heal),
        true,
    )?;
    changed |= patch_text(
        doc,
        values,
        &["AttackableUpgrade", "DamageReceiveFactor", "Normal"],
        "Factor",
        &cur.resist_ships,
        &base.resist_ships,
    )?;
    changed |= patch_text(
        doc,
        values,
        &["AttackableUpgrade", "DamageReceiveFactor", "Torpedo"],
        "Factor",
        &cur.resist_torpedo,
        &base.resist_torpedo,
    )?;
    changed |= patch_text(
        doc,
        values,
        &["AttackableUpgrade", "DamageReceiveFactor", "Cannon"],
        "Factor",
        &cur.resist_cannon,
        &base.resist_cannon,
    )?;
    changed |= patch_text(
        doc,
        values,
        &["AttackableUpgrade", "DamageReceiveFactor", "BigBertha"],
        "Factor",
        &cur.resist_big_bertha,
        &base.resist_big_bertha,
    )?;
    Ok(changed)
}

pub(super) fn patch_building_upgrade(
    doc: &mut Document,
    values: NodeId,
    cur: &BuildingUpgradeFields,
    base: &BuildingUpgradeFields,
) -> EditorResult<bool> {
    let mut changed = false;
    changed |= patch_percental(
        doc,
        values,
        &["BuildingUpgrade", "MaintenanceUpgrade"],
        "Value",
        &normalized_nonzero(&cur.maintenance),
        &normalized_nonzero(&base.maintenance),
        true,
    )?;
    changed |= patch_text(
        doc,
        values,
        &["BuildingUpgrade", "ResolverUnitCountUpgrade"],
        "Value",
        &normalized_nonzero(&cur.resolver_unit_count),
        &normalized_nonzero(&base.resolver_unit_count),
    )?;
    changed |= patch_percental(
        doc,
        values,
        &["BuildingUpgrade", "ResolverUnitDecreaseUpgrade"],
        "Value",
        &normalized_nonzero(&cur.resolver_unit_decrease),
        &normalized_nonzero(&base.resolver_unit_decrease),
        true,
    )?;
    changed |= patch_text(
        doc,
        values,
        &["BuildingUpgrade"],
        "ReplacingWorkforce",
        &normalized_nonzero(&cur.replacing_workforce),
        &normalized_nonzero(&base.replacing_workforce),
    )?;
    changed |= patch_percental(
        doc,
        values,
        &["BuildingUpgrade", "WorkforceAmountUpgrade"],
        "Value",
        &normalized_nonzero(&cur.workforce_amount),
        &normalized_nonzero(&base.workforce_amount),
        true,
    )?;

    // PublicService* distances: legacy only loaded the full distance and
    // wrote both from it (56988–56995).  We load both; a changed full distance
    // mirrors into the no-satisfaction field unless that field itself changed.
    let full_changed = normalized_nonzero(&cur.public_service_full_satisfaction_distance)
        != normalized_nonzero(&base.public_service_full_satisfaction_distance);
    let no_changed = normalized_nonzero(&cur.public_service_no_satisfaction_distance)
        != normalized_nonzero(&base.public_service_no_satisfaction_distance);
    if full_changed || no_changed {
        let new_full = normalized_nonzero(&cur.public_service_full_satisfaction_distance);
        let new_no = if no_changed {
            normalized_nonzero(&cur.public_service_no_satisfaction_distance)
        } else {
            normalized_nonzero(&cur.public_service_full_satisfaction_distance)
        };
        let base_full = normalized_nonzero(&base.public_service_full_satisfaction_distance);
        let base_no = if base.public_service_no_satisfaction_distance.is_some() {
            normalized_nonzero(&base.public_service_no_satisfaction_distance)
        } else {
            base_full.clone()
        };
        changed |= patch_percental(
            doc,
            values,
            &["BuildingUpgrade", "PublicServiceFullSatisfactionDistance"],
            "Value",
            &new_full,
            &base_full,
            true,
        )?;
        changed |= patch_percental(
            doc,
            values,
            &["BuildingUpgrade", "PublicServiceNoSatisfactionDistance"],
            "Value",
            &new_no,
            &base_no,
            true,
        )?;
    }
    Ok(changed)
}

pub(super) fn patch_repair_crane(
    doc: &mut Document,
    values: NodeId,
    cur: &RepairCraneUpgrade,
    base: &RepairCraneUpgrade,
) -> EditorResult<bool> {
    let mut changed = false;
    let radius_changed =
        normalized_nonzero(&cur.heal_radius) != normalized_nonzero(&base.heal_radius);
    let speed_changed =
        normalized_nonzero(&cur.heal_per_minute) != normalized_nonzero(&base.heal_per_minute);
    let buildings_changed = normalized_nonzero(&cur.heal_buildings_per_minute)
        != normalized_nonzero(&base.heal_buildings_per_minute);
    // Legacy replaces the whole RepairCraneUpgrade and only creates it when
    // radius or speed is nonzero (57005–57023).
    if radius_changed || speed_changed || buildings_changed {
        let new_radius = normalized_nonzero(&cur.heal_radius);
        let new_speed = normalized_nonzero(&cur.heal_per_minute);
        let new_buildings = if speed_changed {
            normalized_nonzero(&cur.heal_per_minute)
        } else {
            normalized_nonzero(&cur.heal_buildings_per_minute)
        };
        let base_radius = normalized_nonzero(&base.heal_radius);
        let base_speed = normalized_nonzero(&base.heal_per_minute);
        let base_buildings = normalized_nonzero(&base.heal_buildings_per_minute);
        if new_radius.is_none() && new_speed.is_none() && new_buildings.is_none() {
            remove_container(doc, values, &["RepairCraneUpgrade"]);
            return Ok(true);
        }
        changed |= patch_percental(
            doc,
            values,
            &["RepairCraneUpgrade", "HealRadiusUpgrade"],
            "Value",
            &new_radius,
            &base_radius,
            true,
        )?;
        changed |= patch_percental(
            doc,
            values,
            &["RepairCraneUpgrade", "HealPerMinuteUpgrade"],
            "Value",
            &new_speed,
            &base_speed,
            true,
        )?;
        changed |= patch_percental(
            doc,
            values,
            &["RepairCraneUpgrade", "HealBuildingsPerMinuteUpgrade"],
            "Value",
            &new_buildings,
            &base_buildings,
            true,
        )?;
    }
    Ok(changed)
}

pub(super) fn patch_incident_influencer(
    doc: &mut Document,
    values: NodeId,
    cur: &IncidentInfluencerUpgrade,
    base: &IncidentInfluencerUpgrade,
) -> EditorResult<bool> {
    let mut changed = false;
    let fields: [(&str, &Option<String>, &Option<String>); 4] = [
        (INFLUENCER_NAMES[0], &cur.riot, &base.riot),
        (INFLUENCER_NAMES[1], &cur.fire, &base.fire),
        (INFLUENCER_NAMES[2], &cur.illness, &base.illness),
        (
            INFLUENCER_NAMES[3],
            &cur.special_unit_happiness_threshold,
            &base.special_unit_happiness_threshold,
        ),
    ];
    for (field, current, baseline) in fields {
        // Save always writes Percental=1 for every existing value; cleared
        // values remove the field (legacy could not clear).
        changed |= patch_percental(
            doc,
            values,
            &["IncidentInfluencerUpgrade", field],
            "Value",
            &normalized_nonzero(current),
            &normalized_nonzero(baseline),
            true,
        )?;
    }
    Ok(changed)
}

pub(super) fn patch_incident_infectable(
    doc: &mut Document,
    values: NodeId,
    cur: &IncidentInfectableUpgrade,
    base: &IncidentInfectableUpgrade,
) -> EditorResult<bool> {
    let mut changed = false;
    let fields: [(&str, &Option<String>, &Option<String>); 5] = [
        (INCREASER_NAMES[0], &cur.riot, &base.riot),
        (INCREASER_NAMES[1], &cur.fire, &base.fire),
        (INCREASER_NAMES[2], &cur.illness, &base.illness),
        (
            INCREASER_NAMES[3],
            &cur.arctic_illness,
            &base.arctic_illness,
        ),
        (INCREASER_NAMES[4], &cur.explosion, &base.explosion),
    ];
    for (field, current, baseline) in fields {
        changed |= patch_percental(
            doc,
            values,
            &["IncidentInfectableUpgrade", field],
            "Value",
            &normalized_nonzero(current),
            &normalized_nonzero(baseline),
            true,
        )?;
    }
    Ok(changed)
}

/// `PassiveTradeGoodGenUpgrade` and its pool (57064–57079, 57130–57157).
///
/// The goods always go into a pool of the item's own, with a new GUID. Only an
/// unchanged list of a game pool keeps using that pool, with its amounts and
/// weights.
pub(super) fn patch_passive_trade(
    doc: &mut Document,
    values: NodeId,
    model: &ItemModel,
    baseline: &ItemModel,
    options: &ItemSaveOptions,
    model_out: &mut ItemModel,
    report: &mut ItemSaveReport,
) -> EditorResult<bool> {
    const SECTION: &[&str] = &["PassiveTradeGoodGenUpgrade"];
    let cur = model.passive_trade.clone().unwrap_or_default();
    let base = baseline.passive_trade.clone().unwrap_or_default();
    let own_pool = !cur.pool_items.is_empty()
        && cur
            .gen_pool
            .as_deref()
            .is_some_and(|pool| autoit_int(pool) >= i64::from(crate::export::BASE_GUID_LOWEST));
    if cur == base && !own_pool {
        return Ok(false);
    }
    let same_pool = cur.gen_pool.is_some() && !own_pool && cur.pool_items == base.pool_items;
    let probability = normalized_positive(&cur.probability);
    if probability.is_none() || (!same_pool && cur.pool_items.is_empty()) {
        if probability.is_some() {
            report
                .warnings
                .push("passive trade without goods is not saved (57132)".to_owned());
        }
        let existed = existing_container(doc, values, SECTION).is_some();
        remove_container(doc, values, SECTION);
        return Ok(existed);
    }
    let mut changed = patch_text(
        doc,
        values,
        SECTION,
        "GenProbability",
        &probability,
        &base.probability,
    )?;
    if same_pool {
        return Ok(changed);
    }
    let pool = normalize_opt(&options.new_pool_guid)
        .ok_or(EditorObjectError::MissingGuid("passive trade RewardPool"))?;
    report.companion_modops.push(ModOpRequest::new(
        "addnextSibling",
        REWARD_POOL_ANCHOR_GUID,
        "",
        reward_pool_xml(&pool, &cur.pool_items),
    ));
    let pool = Some(pool);
    changed |= patch_text(doc, values, SECTION, "GenPool", &pool, &base.gen_pool)?;
    model_out.passive_trade.get_or_insert_default().gen_pool = pool;
    Ok(changed)
}
