//! Saving a ship.

use super::*;

/// Build the ghost `VehicleModel` for a test/editor without touching a DOM.
fn patch_vehicle_walking(
    doc: &mut Document,
    values: NodeId,
    cur: &WalkingProperties,
    base: &WalkingProperties,
) -> EditorResult<bool> {
    let mut changed = false;
    let fields: [(&str, &Option<String>, &Option<String>); 9] = [
        (
            WALKING_PROPERTY_TAGS[0],
            &cur.forward_speed,
            &base.forward_speed,
        ),
        (
            WALKING_PROPERTY_TAGS[1],
            &cur.acceleration,
            &base.acceleration,
        ),
        (
            WALKING_PROPERTY_TAGS[2],
            &cur.deceleration,
            &base.deceleration,
        ),
        (
            WALKING_PROPERTY_TAGS[3],
            &cur.turn_radius,
            &base.turn_radius,
        ),
        (WALKING_PROPERTY_TAGS[4], &cur.turn_speed, &base.turn_speed),
        (
            WALKING_PROPERTY_TAGS[5],
            &cur.turn_speed_in_place,
            &base.turn_speed_in_place,
        ),
        (
            WALKING_PROPERTY_TAGS[6],
            &cur.leaning_max_angle,
            &base.leaning_max_angle,
        ),
        (
            WALKING_PROPERTY_TAGS[7],
            &cur.wind_min_slowdown_factor,
            &base.wind_min_slowdown_factor,
        ),
        (
            WALKING_PROPERTY_TAGS[8],
            &cur.wind_max_speedup_factor,
            &base.wind_max_speedup_factor,
        ),
    ];
    for (tag, current, baseline) in fields {
        changed |= patch_text(doc, values, &["Walking"], tag, current, baseline)?;
    }
    Ok(changed)
}

#[allow(clippy::too_many_arguments)]
fn patch_ship_attacker(
    doc: &mut Document,
    values: NodeId,
    cur: &ShipAttackerFields,
    base: &ShipAttackerFields,
    projectile_asset: &Option<String>,
    base_projectile: &Option<String>,
    shooting_tracking: &Option<String>,
    base_shooting_tracking: &Option<String>,
) -> EditorResult<bool> {
    let mut changed = false;
    let fields: [(&str, &Option<String>, &Option<String>); 8] = [
        (
            ATTACKER_PROPERTY_TAGS[0],
            &cur.attack_range,
            &base.attack_range,
        ),
        (
            ATTACKER_PROPERTY_TAGS[1],
            &cur.line_of_sight_range,
            &base.line_of_sight_range,
        ),
        (
            ATTACKER_PROPERTY_TAGS[2],
            &cur.reload_time,
            &base.reload_time,
        ),
        (
            ATTACKER_PROPERTY_TAGS[3],
            &cur.base_damage,
            &base.base_damage,
        ),
        (
            ATTACKER_PROPERTY_TAGS[4],
            &cur.accuracy_base,
            &base.accuracy_base,
        ),
        (
            ATTACKER_PROPERTY_TAGS[5],
            &cur.accuracy_increase_over_distance,
            &base.accuracy_increase_over_distance,
        ),
        (
            ATTACKER_PROPERTY_TAGS[6],
            &cur.accuracy_speed_decay,
            &base.accuracy_speed_decay,
        ),
        (
            ATTACKER_PROPERTY_TAGS[7],
            &cur.projectile_count,
            &base.projectile_count,
        ),
    ];
    for (tag, current, baseline) in fields {
        changed |= patch_text(doc, values, &["Attacker"], tag, current, baseline)?;
    }
    changed |= patch_text(
        doc,
        values,
        &["Attacker"],
        "ProjectileAsset",
        projectile_asset,
        base_projectile,
    )?;
    // Legacy: when BaseDamage > 0 and ShootingTracking is missing, add
    // `Front` (59806–59811).  Only trigger this on an edited BaseDamage so an
    // untouched ship keeps its inherited state.
    let base_damage_changed = normalize_opt(&cur.base_damage) != normalize_opt(&base.base_damage);
    let desired_tracking = if base_damage_changed
        && shooting_tracking.is_none()
        && base_shooting_tracking.is_none()
        && cur
            .base_damage
            .as_deref()
            .map(|value| autoit_int(value) > 0)
            .unwrap_or(false)
    {
        Some("Front".to_string())
    } else {
        shooting_tracking.clone()
    };
    changed |= patch_text(
        doc,
        values,
        &["Attacker"],
        "ShootingTracking",
        &desired_tracking,
        base_shooting_tracking,
    )?;
    Ok(changed)
}

fn patch_ship_attackable(
    doc: &mut Document,
    values: NodeId,
    cur: &ShipAttackableFields,
    base: &ShipAttackableFields,
) -> EditorResult<bool> {
    let mut changed = false;
    let fields: [(&str, &Option<String>, &Option<String>); 6] = [
        (
            ATTACKABLE_PROPERTY_TAGS[0],
            &cur.maximum_hit_points,
            &base.maximum_hit_points,
        ),
        (
            ATTACKABLE_PROPERTY_TAGS[1],
            &cur.self_heal_per_heal_tick,
            &base.self_heal_per_heal_tick,
        ),
        (
            ATTACKABLE_PROPERTY_TAGS[2],
            &cur.accuracy_width,
            &base.accuracy_width,
        ),
        (
            ATTACKABLE_PROPERTY_TAGS[3],
            &cur.alert_range,
            &base.alert_range,
        ),
        (
            ATTACKABLE_PROPERTY_TAGS[4],
            &cur.self_heal_paused_time_if_attacked,
            &base.self_heal_paused_time_if_attacked,
        ),
        (
            ATTACKABLE_PROPERTY_TAGS[5],
            &cur.can_be_attacked_by_player,
            &base.can_be_attacked_by_player,
        ),
    ];
    for (tag, current, baseline) in fields {
        if tag == "SelfHealPausedTimeIfAttacked" {
            // GUI seconds -> XML milliseconds (59820).
            let current_ms = normalize_opt(current).and_then(|value| multiply_by_1000(&value));
            let base_ms = normalize_opt(baseline).and_then(|value| multiply_by_1000(&value));
            changed |= patch_text(doc, values, &["Attackable"], tag, &current_ms, &base_ms)?;
        } else {
            changed |= patch_text(doc, values, &["Attackable"], tag, current, baseline)?;
        }
    }
    Ok(changed)
}

/// Patch a positional cost item list.  Existing `<Item>` nodes are reused so
/// unknown children such as `VectorElement`/`InheritanceMapV2` survive;
/// `Ingredient`/`Amount` are added, updated or removed in place.
fn patch_cost_items(
    doc: &mut Document,
    values: NodeId,
    container_path: &[&str],
    cur: &[CostItem],
    base: &[CostItem],
) -> EditorResult<bool> {
    if cur == base {
        return Ok(false);
    }
    let existing = existing_container(doc, values, container_path);
    let container = match existing {
        Some(node) => node,
        None => {
            if cur.is_empty() {
                return Ok(false);
            }
            ensure_path(doc, values, container_path)?
        }
    };
    let items: Vec<NodeId> = doc.children_named(container, "Item").collect();
    // Patch existing positions.
    for (index, current) in cur.iter().enumerate() {
        let item = if let Some(node) = items.get(index) {
            *node
        } else {
            append_child(doc, container, "Item")?
        };
        patch_child_text(doc, item, "Ingredient", &current.ingredient)?;
        patch_child_text(doc, item, "Amount", &current.amount)?;
        // Update `items` length for later indexes when appending.
        if index >= items.len() {
            // (items is only read for indexes already present)
        }
    }
    // Remove tail items that are no longer present.
    for node in items.iter().skip(cur.len()) {
        let _ = doc.remove(*node);
    }
    // If the list became empty, legacy keeps `<Costs/>` when it existed; we
    // keep the container but empty (no need to delete `Cost`).
    Ok(true)
}

/// Set or remove a direct leaf child inside an existing item node without
/// pruning the item itself.
fn patch_child_text(
    doc: &mut Document,
    parent: NodeId,
    field: &str,
    value: &Option<String>,
) -> EditorResult<bool> {
    let normalized = normalize_opt(value);
    match normalized {
        Some(text) => {
            if let Some(existing) = doc.child(parent, field) {
                if doc.text_content(existing).as_deref() != Some(text.as_str()) {
                    doc.set_text_content(existing, &text)?;
                    return Ok(true);
                }
                Ok(false)
            } else {
                append_leaf(doc, parent, field, &text)?;
                Ok(true)
            }
        }
        None => {
            let targets: Vec<NodeId> = doc.children_named(parent, field).collect();
            let changed = !targets.is_empty();
            for node in targets {
                doc.remove(node)?;
            }
            Ok(changed)
        }
    }
}

/// Patch maintenance entries: existing `<Item>` nodes are reused and unknown
/// children preserved; `InactiveAmount` is only computed for new/absent
/// entries (legacy halved product `1010017` unconditionally, which changed
/// Warehouse 1010371's `20/20` to `20/10`).
fn patch_maintenance_items(
    doc: &mut Document,
    values: NodeId,
    cur: &[MaintenanceItem],
    base: &[MaintenanceItem],
) -> EditorResult<bool> {
    if cur == base {
        return Ok(false);
    }
    let container_path = ["Maintenance", "Maintenances"];
    let existing = existing_container(doc, values, &container_path);
    let container = match existing {
        Some(node) => node,
        None => {
            if cur.is_empty() {
                return Ok(false);
            }
            ensure_path(doc, values, &container_path)?
        }
    };
    let items: Vec<NodeId> = doc.children_named(container, "Item").collect();
    for (index, current) in cur.iter().enumerate() {
        let item = if let Some(node) = items.get(index) {
            *node
        } else {
            append_child(doc, container, "Item")?
        };
        patch_child_text(doc, item, "Product", &current.product)?;
        patch_child_text(doc, item, "Amount", &current.amount)?;
        let base_entry = base.get(index);
        let inactive = if let Some(existing_inactive) = &current.inactive_amount {
            Some(existing_inactive.clone())
        } else if base_entry
            .map(|entry| entry.inactive_amount.is_some())
            .unwrap_or(true)
            && current
                .product
                .as_deref()
                .map(|product| product.trim() == "1010017")
                .unwrap_or(false)
        {
            current
                .amount
                .as_deref()
                .and_then(autoit_number)
                .map(|amount| format_autoit_number((amount / 2.0).floor()))
        } else {
            None
        };
        if inactive.is_some() {
            patch_child_text(doc, item, "InactiveAmount", &inactive)?;
        }
    }
    for node in items.iter().skip(cur.len()) {
        let _ = doc.remove(*node);
    }
    Ok(true)
}

/// Apply the vehicle model to an asset node.
pub(super) fn apply_vehicle(
    doc: &mut Document,
    asset: NodeId,
    values: NodeId,
    model: &VehicleModel,
    baseline: &VehicleModel,
    options: &VehicleSaveOptions,
    model_out: &mut VehicleModel,
) -> EditorResult<VehicleSaveReport> {
    let mut report = VehicleSaveReport::default();
    let mut changed = false;

    // Template / GUID.
    if normalize_opt(&Some(model.template.clone()))
        != normalize_opt(&Some(baseline.template.clone()))
    {
        if let Some(existing) = doc.child(asset, "Template") {
            doc.set_text_content(existing, &model.template)?;
        } else {
            let node = doc.new_element("Template")?;
            doc.set_text_content(node, &model.template)?;
            doc.prepend_child(asset, node)?;
        }
        changed = true;
    }
    if normalize_opt(&Some(model.guid.clone())) != normalize_opt(&Some(baseline.guid.clone())) {
        changed |= patch_text(
            doc,
            values,
            &["Standard"],
            "GUID",
            &Some(model.guid.clone()),
            &Some(baseline.guid.clone()),
        )?;
    }
    changed |= patch_standard(doc, values, &model.standard, &baseline.standard, false)?;

    // ---- Model variation filename ----------------------------------------
    {
        let mut desired = model.model_filename.clone();
        if model.model_guid != baseline.model_guid && desired == baseline.model_filename {
            if let Some(resolved) = &options.model_filename_for_guid {
                desired = Some(resolved.clone());
                model_out.model_filename = Some(resolved.clone());
            } else {
                report.warnings.push(
                    "model GUID changed but no resolved model filename was supplied; the variation filename was not written"
                        .to_string(),
                );
            }
        }
        if normalize_opt(&desired) != normalize_opt(&baseline.model_filename) {
            changed |= patch_text(
                doc,
                values,
                &["Object", "Variations", "Item"],
                "Filename",
                &desired,
                &baseline.model_filename,
            )?;
        }
    }

    // ---- Object/Skins/SkinList -------------------------------------------
    if model.skins != baseline.skins {
        let skins = &model.skins;
        rebuild_item_list(
            doc,
            values,
            &["Object", "Skins", "SkinList"],
            skins.is_empty(),
            |doc, parent| {
                for skin in skins {
                    let item = append_child(doc, parent, "Item")?;
                    append_leaf(doc, item, "SkinAssetGuid", skin)?;
                }
                Ok(())
            },
        )?;
        changed = true;
    }

    // ---- Selection --------------------------------------------------------
    changed |= patch_optional_bool(
        doc,
        values,
        &["Selection"],
        "Selectable",
        model.selectable,
        baseline.selectable,
    )?;
    changed |= patch_optional_bool(
        doc,
        values,
        &["Selection"],
        "MultiSelectable",
        model.multi_selectable,
        baseline.multi_selectable,
    )?;

    // ---- Mesh / airship movement -----------------------------------------
    {
        let air_changed = model.air_constant_height != baseline.air_constant_height;
        if air_changed {
            if model.air_constant_height {
                let dynamic = Some("Dynamic".to_string());
                changed |= patch_text(
                    doc,
                    values,
                    &["Mesh"],
                    "ObjectPosition",
                    &dynamic,
                    &baseline.object_position,
                )?;
                changed |= patch_text(
                    doc,
                    values,
                    &["Walking"],
                    "SpecialMovementType",
                    &Some("AirConstantHeight".to_string()),
                    &None,
                )?;
            } else {
                // Only remove an ObjectPosition that belonged to the airship
                // configuration; never strip a preserved `Dynamic` on a ship
                // whose airship flag did not change (WorldMapShip fix).
                let base_position = baseline.object_position.clone();
                changed |= patch_text(
                    doc,
                    values,
                    &["Mesh"],
                    "ObjectPosition",
                    &None,
                    &base_position,
                )?;
                changed |= patch_text(
                    doc,
                    values,
                    &["Walking"],
                    "SpecialMovementType",
                    &None,
                    &Some("AirConstantHeight".to_string()),
                )?;
            }
        } else if model.object_position != baseline.object_position {
            changed |= patch_text(
                doc,
                values,
                &["Mesh"],
                "ObjectPosition",
                &model.object_position,
                &baseline.object_position,
            )?;
        }
        // MeshPlacement: legacy wrote the value, or removed it for "---".
        let current_mesh = normalize_opt(&model.mesh_placement).filter(|value| value != "---");
        let base_mesh = normalize_opt(&baseline.mesh_placement).filter(|value| value != "---");
        if current_mesh != base_mesh
            || normalize_opt(&model.mesh_placement) != normalize_opt(&baseline.mesh_placement)
        {
            changed |= patch_text(
                doc,
                values,
                &["Mesh"],
                "MeshPlacement",
                &current_mesh,
                &base_mesh,
            )?;
        }
    }

    // ---- ItemContainer ----------------------------------------------------
    {
        let cur = &model;
        let base = &baseline;
        let current_socket = normalized_positive(&cur.socket_count);
        let base_socket = normalized_positive(&base.socket_count);
        if current_socket != base_socket {
            changed |= patch_text(
                doc,
                values,
                &["ItemContainer"],
                "SocketCount",
                &current_socket,
                &base_socket,
            )?;
        }
        if normalize_opt(&cur.slot_count) != normalize_opt(&base.slot_count) {
            changed |= patch_text(
                doc,
                values,
                &["ItemContainer"],
                "SlotCount",
                &cur.slot_count,
                &base.slot_count,
            )?;
        }
        if normalize_opt(&cur.stack_limit) != normalize_opt(&base.stack_limit) {
            changed |= patch_text(
                doc,
                values,
                &["ItemContainer"],
                "StackLimit",
                &cur.stack_limit,
                &base.stack_limit,
            )?;
        }
        changed |= patch_text(
            doc,
            values,
            &["ItemContainer"],
            "FixedSlotContent",
            &cur.fixed_slot_content,
            &base.fixed_slot_content,
        )?;
    }

    // ---- ShipMaintenance / Craftable --------------------------------------
    changed |= patch_text(
        doc,
        values,
        &["ShipMaintenance"],
        "Maintenance",
        &model.ship_maintenance,
        &baseline.ship_maintenance,
    )?;
    {
        // Legacy always wrote CraftingTime (even 0).  Keep that for edited
        // values, but do not materialise it on untouched ships.
        if normalize_opt(&model.crafting_time_seconds)
            != normalize_opt(&baseline.crafting_time_seconds)
        {
            let current_ms = normalize_opt(&model.crafting_time_seconds)
                .and_then(|value| multiply_by_1000(&value))
                .or_else(|| {
                    baseline
                        .crafting_time_seconds
                        .as_ref()
                        .map(|_| "0".to_string())
                });
            let base_ms = normalize_opt(&baseline.crafting_time_seconds)
                .and_then(|value| multiply_by_1000(&value));
            changed |= patch_text(
                doc,
                values,
                &["Craftable"],
                "CraftingTime",
                &current_ms,
                &base_ms,
            )?;
        }
    }

    // ---- Walking / Attacker / Attackable ---------------------------------
    changed |= patch_vehicle_walking(doc, values, &model.walking, &baseline.walking)?;
    changed |= patch_text(
        doc,
        values,
        &["Walking"],
        "PathPlannerLayer",
        &model.path_planner_layer,
        &baseline.path_planner_layer,
    )?;
    changed |= patch_ship_attacker(
        doc,
        values,
        &model.attacker,
        &baseline.attacker,
        &model.projectile_asset,
        &baseline.projectile_asset,
        &model.shooting_tracking,
        &baseline.shooting_tracking,
    )?;
    changed |= patch_ship_attackable(doc, values, &model.attackable, &baseline.attackable)?;

    // ---- Cost / influence / maintenance ----------------------------------
    changed |= patch_text(
        doc,
        values,
        &["Cost"],
        "InfluenceCostPoints",
        &model.influence_cost_points,
        &baseline.influence_cost_points,
    )?;
    changed |= patch_text(
        doc,
        values,
        &["Cost"],
        "InfluenceCostType",
        &model.influence_cost_type,
        &baseline.influence_cost_type,
    )?;
    changed |= patch_cost_items(
        doc,
        values,
        &["Cost", "Costs"],
        &model.costs,
        &baseline.costs,
    )?;
    changed |= patch_maintenance_items(doc, values, &model.maintenances, &baseline.maintenances)?;

    // ---- ExpeditionAttribute ---------------------------------------------
    changed |= model
        .expedition
        .patch(&baseline.expedition, doc, values, false)?;

    report.changed = changed;
    Ok(report)
}
