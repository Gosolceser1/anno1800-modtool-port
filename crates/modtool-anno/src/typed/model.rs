//! Fills the typed fields of an `<Asset>` node.

use std::collections::HashMap;

use modtool_core::asset_xml::{Document, NodeId};

use crate::catalog::AssetFamily;

use super::fields::*;
use super::path::AssetPath;
use super::util::{
    child_i64, child_text_trimmed, child_usize_at, list_field_texts, opt_bool_at, opt_f64_at,
    opt_i64_at, split_semicolon_list, text_at,
};

pub(super) fn is_mapped_section(family: AssetFamily, name: &str) -> bool {
    match family {
        AssetFamily::Product => matches!(name, "Standard" | "Product" | "ExpeditionAttribute"),
        AssetFamily::Farm => matches!(
            name,
            "Standard"
                | "Building"
                | "Cost"
                | "Maintenance"
                | "FactoryBase"
                | "Factory7"
                | "Object"
                | "PublicService"
        ),
        AssetFamily::Factory => matches!(
            name,
            "Standard"
                | "Building"
                | "Cost"
                | "Maintenance"
                | "FactoryBase"
                | "Factory7"
                | "Slot"
                | "Object"
                | "PublicService"
        ),
        AssetFamily::PublicBuilding => matches!(
            name,
            "Standard" | "Building" | "Cost" | "Maintenance" | "Object" | "PublicService"
        ),
        AssetFamily::Item => {
            matches!(
                name,
                "Standard" | "Item" | "ItemEffect" | "ItemAction" | "ExpeditionAttribute"
            ) || name.ends_with("Upgrade")
        }
        AssetFamily::Ship => matches!(
            name,
            "Standard"
                | "Object"
                | "Mesh"
                | "Walking"
                | "Attackable"
                | "Attacker"
                | "ItemContainer"
                | "ShipMaintenance"
                | "Cost"
                | "ExpeditionAttribute"
                | "TradeRouteVehicle"
                | "EventTrader"
        ),
        AssetFamily::Other => false,
    }
}

/// Build the projection for one asset node. The caller supplies the already
/// resolved identity (declared template, base GUID, effective template and
/// family) so catalog resolution is not repeated for every field.
pub(crate) fn project_asset(
    document: &Document,
    asset: NodeId,
    declared_template: &str,
    base_asset_guid: Option<&str>,
    effective_template: &str,
    family: AssetFamily,
) -> AssetProjection {
    let standard = StandardFields {
        guid: text_at(document, asset, &["Values", "Standard", "GUID"]).unwrap_or_default(),
        name: text_at(document, asset, &["Values", "Standard", "Name"]).unwrap_or_default(),
        icon_filename: text_at(document, asset, &["Values", "Standard", "IconFilename"]),
        info_description: text_at(document, asset, &["Values", "Standard", "InfoDescription"]),
        id: text_at(document, asset, &["Values", "Standard", "ID"]),
    };
    let sections = values_sections(document, asset);
    let asset_children = direct_sections(
        document,
        asset,
        &AssetPath::root(),
        &["Template", "BaseAssetGUID", "Values"],
    );
    let fields = match family {
        AssetFamily::Product => FamilyFields::Product(product_fields(document, asset)),
        AssetFamily::Farm => FamilyFields::Farm(building_fields(document, asset)),
        AssetFamily::Factory => FamilyFields::Factory(building_fields(document, asset)),
        AssetFamily::Item => FamilyFields::Item(item_fields(document, asset, &sections)),
        AssetFamily::Ship => FamilyFields::Ship(ship_fields(document, asset)),
        AssetFamily::PublicBuilding => {
            FamilyFields::PublicBuilding(building_fields(document, asset))
        }
        AssetFamily::Other => FamilyFields::Other,
    };
    AssetProjection {
        standard,
        declared_template: declared_template.to_owned(),
        base_asset_guid: base_asset_guid.map(str::to_owned),
        effective_template: effective_template.to_owned(),
        family,
        inherited: declared_template.is_empty() && !effective_template.is_empty(),
        fields,
        sections,
        asset_children,
    }
}

fn values_sections(document: &Document, asset: NodeId) -> Vec<SectionView> {
    let Some(values) = document.child(asset, "Values") else {
        return Vec::new();
    };
    direct_sections(document, values, &AssetPath::from_names(["Values"]), &[])
}

fn direct_sections(
    document: &Document,
    parent: NodeId,
    parent_path: &AssetPath,
    skip: &[&str],
) -> Vec<SectionView> {
    let mut counters: HashMap<String, usize> = HashMap::new();
    let mut sections = Vec::new();
    for child in document.child_elements(parent) {
        let Some(name) = document.name(child) else {
            continue;
        };
        if skip.contains(&name) {
            continue;
        }
        let index = counters.get(name).copied().unwrap_or(0);
        counters.insert(name.to_owned(), index + 1);
        let mut path = parent_path.clone();
        path.push_segment(name, index);
        sections.push(build_section(document, child, path));
    }
    sections
}

fn build_section(document: &Document, node: NodeId, path: AssetPath) -> SectionView {
    let name = document.name(node).unwrap_or_default().to_owned();
    let attributes = document
        .attrs(node)
        .iter()
        .map(|attribute| FieldValue {
            name: attribute.name().to_owned(),
            value: attribute.value().into_owned(),
        })
        .collect();
    let children = direct_sections(document, node, &path, &[]);
    let value = if children.is_empty() {
        Some(
            document
                .text_content(node)
                .map(|text| text.trim().to_owned())
                .unwrap_or_default(),
        )
    } else {
        None
    };
    SectionView {
        name,
        path,
        value,
        attributes,
        children,
    }
}

fn product_fields(document: &Document, asset: NodeId) -> ProductFields {
    ProductFields {
        base_price: opt_i64_at(document, asset, &["Values", "Product", "BasePrice"]),
        product_category: text_at(document, asset, &["Values", "Product", "ProductCategory"]),
        civ_level: opt_i64_at(document, asset, &["Values", "Product", "CivLevel"]),
        associated_regions: text_at(document, asset, &["Values", "Product", "AssociatedRegion"])
            .map(|value| split_semicolon_list(&value))
            .unwrap_or_default(),
        storage_level: text_at(document, asset, &["Values", "Product", "StorageLevel"]),
        path_layers: text_at(document, asset, &["Values", "Product", "PathLayer"])
            .map(|value| split_semicolon_list(&value))
            .unwrap_or_default(),
        is_abstract: opt_bool_at(document, asset, &["Values", "Product", "IsAbstract"]),
        is_strategic_resource: opt_bool_at(
            document,
            asset,
            &["Values", "Product", "IsStrategicResource"],
        ),
        is_workforce: opt_bool_at(document, asset, &["Values", "Product", "IsWorkforce"]),
        can_be_negative: opt_bool_at(document, asset, &["Values", "Product", "CanBeNegative"]),
        delta_only: opt_bool_at(document, asset, &["Values", "Product", "DeltaOnly"]),
        product_color: text_at(document, asset, &["Values", "Product", "ProductColor"]),
        production_regions: list_field_texts(
            document,
            asset,
            &["Values", "Product", "ProductionRegions"],
            "Item",
            "RegionType",
        ),
        expedition: expedition_fields(document, asset),
    }
}

fn building_fields(document: &Document, asset: NodeId) -> BuildingFields {
    let costs = cost_entries(document, asset);
    let (influence_cost_type, influence_cost_points) = influence_cost(document, asset);
    let maintenance = maintenance_entries(document, asset);
    let (factory_inputs, factory_outputs) = factory_items(document, asset);
    let public_service = document
        .find_path(asset, &["Values", "PublicService"])
        .map(|_| public_service_fields(document, asset));
    BuildingFields {
        associated_regions: text_at(
            document,
            asset,
            &["Values", "Building", "AssociatedRegions"],
        )
        .map(|value| split_semicolon_list(&value))
        .unwrap_or_default(),
        build_mode_random_rotation: opt_i64_at(
            document,
            asset,
            &["Values", "Building", "BuildModeRandomRotation"],
        ),
        terrain_type: text_at(document, asset, &["Values", "Building", "TerrainType"]),
        building_type: text_at(document, asset, &["Values", "Building", "BuildingType"]),
        building_category_name: text_at(
            document,
            asset,
            &["Values", "Building", "BuildingCategoryName"],
        ),
        model_filenames: model_filenames(document, asset),
        costs,
        influence_cost_type,
        influence_cost_points,
        maintenance,
        factory_inputs,
        factory_outputs,
        cycle_time: opt_i64_at(document, asset, &["Values", "FactoryBase", "CycleTime"]),
        is_main_factory: opt_bool_at(document, asset, &["Values", "FactoryBase", "IsMainFactory"]),
        needed_fertility: text_at(document, asset, &["Values", "Factory7", "NeededFertility"]),
        slot_type: text_at(document, asset, &["Values", "Slot", "SlotType"]),
        work_area: text_at(document, asset, &["Values", "Slot", "WorkArea"]),
        public_service,
    }
}

fn public_service_fields(document: &Document, asset: NodeId) -> PublicServiceFields {
    PublicServiceFields {
        full_satisfaction_distance: opt_i64_at(
            document,
            asset,
            &["Values", "PublicService", "FullSatisfactionDistance"],
        ),
        no_satisfaction_distance: opt_i64_at(
            document,
            asset,
            &["Values", "PublicService", "NoSatisfactionDistance"],
        ),
        outputs: list_field_texts(
            document,
            asset,
            &["Values", "PublicService", "PublicServiceOutputs"],
            "Item",
            "Product",
        ),
    }
}

fn item_fields(document: &Document, asset: NodeId, sections: &[SectionView]) -> ItemFields {
    let mut effect_targets = Vec::new();
    if let Some(targets) = document.find_path(asset, &["Values", "ItemEffect", "EffectTargets"]) {
        for item in document.children_named(targets, "Item") {
            if let Some(guid) = child_text_trimmed(document, item, "GUID").filter(|g| !g.is_empty())
            {
                effect_targets.push(guid);
            }
        }
    }
    let upgrades = sections
        .iter()
        .filter(|section| section.name.ends_with("Upgrade"))
        .cloned()
        .collect();
    let action_base = |name: &str| opt_i64_at(document, asset, &["Values", "ItemAction", name]);
    ItemFields {
        max_stack_size: opt_i64_at(document, asset, &["Values", "Item", "MaxStackSize"]),
        rarity: text_at(document, asset, &["Values", "Item", "Rarity"]),
        item_type: text_at(document, asset, &["Values", "Item", "ItemType"]),
        trade_price: opt_i64_at(document, asset, &["Values", "Item", "TradePrice"]),
        allocation: text_at(document, asset, &["Values", "Item", "Allocation"]),
        item_set: text_at(document, asset, &["Values", "Item", "ItemSet"]),
        exclusive_group: text_at(document, asset, &["Values", "Item", "ExclusiveGroup"]),
        flotsam: text_at(document, asset, &["Values", "Item", "Flotsam"]),
        has_action: opt_bool_at(document, asset, &["Values", "Item", "HasAction"]),
        effect_targets,
        action: ItemActionFields {
            item_action: text_at(document, asset, &["Values", "ItemAction", "ItemAction"]),
            action_target: text_at(document, asset, &["Values", "ItemAction", "ActionTarget"]),
            item_target: text_at(document, asset, &["Values", "ItemAction", "ItemTarget"]),
            item_scope: text_at(document, asset, &["Values", "ItemAction", "ItemScope"]),
            active_buff: text_at(document, asset, &["Values", "ItemAction", "ActiveBuff"]),
            charges: action_base("Charges"),
            action_duration: action_base("ActionDuration"),
            action_cooldown: action_base("ActionCooldown"),
            action_distance: action_base("ActionDistance"),
            action_description: text_at(
                document,
                asset,
                &["Values", "ItemAction", "ActionDescription"],
            ),
            is_destroyed_after_cooldown: opt_bool_at(
                document,
                asset,
                &["Values", "ItemAction", "IsDestroyedAfterCooldown"],
            ),
            can_end_item_action: opt_bool_at(
                document,
                asset,
                &["Values", "ItemAction", "CanEndItemAction"],
            ),
            stop_movement_on_interaction: opt_bool_at(
                document,
                asset,
                &["Values", "ItemAction", "StopMovementOnInteraction"],
            ),
            repair_speed: opt_f64_at(document, asset, &["Values", "ItemAction", "RepairSpeed"]),
        },
        expedition: expedition_fields(document, asset),
        upgrades,
    }
}

fn ship_fields(document: &Document, asset: NodeId) -> ShipFields {
    let costs = cost_entries(document, asset);
    let (influence_cost_type, influence_cost_points) = influence_cost(document, asset);
    let attacker = document
        .find_path(asset, &["Values", "Attacker"])
        .map(|_| AttackerFields {
            attack_range: opt_f64_at(document, asset, &["Values", "Attacker", "AttackRange"]),
            line_of_sight_range: opt_f64_at(
                document,
                asset,
                &["Values", "Attacker", "LineOfSightRange"],
            ),
            reload_time: opt_f64_at(document, asset, &["Values", "Attacker", "ReloadTime"]),
            projectile_asset: text_at(document, asset, &["Values", "Attacker", "ProjectileAsset"]),
            projectile_count: opt_i64_at(
                document,
                asset,
                &["Values", "Attacker", "ProjectileCount"],
            ),
            base_damage: opt_f64_at(document, asset, &["Values", "Attacker", "BaseDamage"]),
            accuracy_base: opt_f64_at(document, asset, &["Values", "Attacker", "AccuracyBase"]),
            accuracy_increase_over_distance: opt_f64_at(
                document,
                asset,
                &["Values", "Attacker", "AccuracyIncreaseOverDistance"],
            ),
            accuracy_speed_decay: opt_f64_at(
                document,
                asset,
                &["Values", "Attacker", "AccuracySpeedDecay"],
            ),
            target_angle_variation: opt_f64_at(
                document,
                asset,
                &["Values", "Attacker", "TargetAngleVariation"],
            ),
            full_volley_time_min: opt_f64_at(
                document,
                asset,
                &["Values", "Attacker", "FullVolleyTimeMin"],
            ),
            full_volley_time_max: opt_f64_at(
                document,
                asset,
                &["Values", "Attacker", "FullVolleyTimeMax"],
            ),
        });
    ShipFields {
        model_filenames: model_filenames(document, asset),
        object_type: text_at(document, asset, &["Values", "Object", "Type"]),
        mesh_placement: text_at(document, asset, &["Values", "Mesh", "MeshPlacement"]),
        walking: WalkingFields {
            forward_speed: opt_f64_at(document, asset, &["Values", "Walking", "ForwardSpeed"]),
            acceleration: opt_f64_at(document, asset, &["Values", "Walking", "Acceleration"]),
            deceleration: opt_f64_at(document, asset, &["Values", "Walking", "Deceleration"]),
            turn_radius: opt_f64_at(document, asset, &["Values", "Walking", "TurnRadius"]),
            turn_speed: opt_f64_at(document, asset, &["Values", "Walking", "TurnSpeed"]),
            turn_around_radius: opt_f64_at(
                document,
                asset,
                &["Values", "Walking", "TurnAroundRadius"],
            ),
            turn_speed_in_place: opt_f64_at(
                document,
                asset,
                &["Values", "Walking", "TurnSpeedInPlace"],
            ),
            reservation_length: opt_f64_at(
                document,
                asset,
                &["Values", "Walking", "ReservationLength"],
            ),
            reservation_width: opt_f64_at(
                document,
                asset,
                &["Values", "Walking", "ReservationWidth"],
            ),
            leaning_max_angle: opt_f64_at(
                document,
                asset,
                &["Values", "Walking", "LeaningMaxAngle"],
            ),
            wind_min_slowdown_factor: opt_f64_at(
                document,
                asset,
                &["Values", "Walking", "WindMinSlowdownFactor"],
            ),
            wind_max_speedup_factor: opt_f64_at(
                document,
                asset,
                &["Values", "Walking", "WindMaxSpeedupFactor"],
            ),
            cargo_full_factor: opt_f64_at(
                document,
                asset,
                &["Values", "Walking", "CargoFullFactor"],
            ),
            path_planner_layer: text_at(
                document,
                asset,
                &["Values", "Walking", "PathPlannerLayer"],
            ),
            special_movement_type: text_at(
                document,
                asset,
                &["Values", "Walking", "SpecialMovementType"],
            ),
        },
        attackable: AttackableFields {
            maximum_hit_points: opt_i64_at(
                document,
                asset,
                &["Values", "Attackable", "MaximumHitPoints"],
            ),
            self_heal_per_heal_tick: opt_f64_at(
                document,
                asset,
                &["Values", "Attackable", "SelfHealPerHealTick"],
            ),
            self_heal_paused_time_if_attacked: opt_i64_at(
                document,
                asset,
                &["Values", "Attackable", "SelfHealPausedTimeIfAttacked"],
            ),
            hp_bar_offset: opt_f64_at(document, asset, &["Values", "Attackable", "HPBarOffset"]),
            alert_range: opt_f64_at(document, asset, &["Values", "Attackable", "AlertRange"]),
            armor_type: text_at(document, asset, &["Values", "Attackable", "ArmorType"]),
        },
        attacker,
        item_container: ItemContainerFields {
            socket_count: opt_i64_at(document, asset, &["Values", "ItemContainer", "SocketCount"]),
            slot_count: opt_i64_at(document, asset, &["Values", "ItemContainer", "SlotCount"]),
            socket_allocation: text_at(
                document,
                asset,
                &["Values", "ItemContainer", "SocketAllocation"],
            )
            .map(|value| split_semicolon_list(&value))
            .unwrap_or_default(),
            stack_limit: opt_i64_at(document, asset, &["Values", "ItemContainer", "StackLimit"]),
            fixed_slot_content: text_at(
                document,
                asset,
                &["Values", "ItemContainer", "FixedSlotContent"],
            ),
        },
        ship_maintenance: opt_i64_at(
            document,
            asset,
            &["Values", "ShipMaintenance", "Maintenance"],
        ),
        costs,
        influence_cost_type,
        influence_cost_points,
        expedition: expedition_fields(document, asset),
        trade_route_vehicle: document
            .find_path(asset, &["Values", "TradeRouteVehicle"])
            .is_some(),
        event_trader: document
            .find_path(asset, &["Values", "EventTrader"])
            .is_some(),
    }
}

fn expedition_fields(document: &Document, asset: NodeId) -> ExpeditionFields {
    let mut attributes = Vec::new();
    if let Some(container) = document.find_path(
        asset,
        &["Values", "ExpeditionAttribute", "ExpeditionAttributes"],
    ) {
        for item in document.children_named(container, "Item") {
            let attribute =
                child_text_trimmed(document, item, "Attribute").filter(|a| !a.is_empty());
            let amount = child_i64(document, item, "Amount");
            if attribute.is_none() && amount.is_none() {
                // Empty trailing `<Item />` placeholders are common in retail data.
                continue;
            }
            attributes.push(ExpeditionAttributeEntry { attribute, amount });
        }
    }
    ExpeditionFields {
        base_morale: opt_i64_at(
            document,
            asset,
            &["Values", "ExpeditionAttribute", "BaseMorale"],
        ),
        attributes,
        item_difficulties: text_at(
            document,
            asset,
            &["Values", "ExpeditionAttribute", "ItemDifficulties"],
        ),
        item_regions: text_at(
            document,
            asset,
            &["Values", "ExpeditionAttribute", "ItemRegions"],
        ),
        fluff_text: text_at(
            document,
            asset,
            &["Values", "ExpeditionAttribute", "FluffText"],
        ),
    }
}

fn cost_entries(document: &Document, asset: NodeId) -> Vec<CostEntry> {
    let Some(container) = document.find_path(asset, &["Values", "Cost", "Costs"]) else {
        return Vec::new();
    };
    document
        .children_named(container, "Item")
        .filter_map(|item| {
            let entry = CostEntry {
                ingredient: child_text_trimmed(document, item, "Ingredient"),
                amount: child_i64(document, item, "Amount"),
                inherited_index: child_usize_at(
                    document,
                    item,
                    &["VectorElement", "InheritedIndex"],
                ),
            };
            if entry.ingredient.is_some()
                || entry.amount.is_some()
                || entry.inherited_index.is_some()
            {
                Some(entry)
            } else {
                None
            }
        })
        .collect()
}

fn maintenance_entries(document: &Document, asset: NodeId) -> Vec<MaintenanceEntry> {
    let Some(container) = document.find_path(asset, &["Values", "Maintenance", "Maintenances"])
    else {
        return Vec::new();
    };
    document
        .children_named(container, "Item")
        .filter_map(|item| {
            let entry = MaintenanceEntry {
                product: child_text_trimmed(document, item, "Product"),
                amount: child_i64(document, item, "Amount"),
                inactive_amount: child_i64(document, item, "InactiveAmount"),
                inherited_index: child_usize_at(
                    document,
                    item,
                    &["VectorElement", "InheritedIndex"],
                ),
            };
            if entry.product.is_some()
                || entry.amount.is_some()
                || entry.inactive_amount.is_some()
                || entry.inherited_index.is_some()
            {
                Some(entry)
            } else {
                None
            }
        })
        .collect()
}

fn factory_items(document: &Document, asset: NodeId) -> (Vec<FactoryItem>, Vec<FactoryItem>) {
    let read = |section: &str| {
        let Some(container) = document.find_path(asset, &["Values", "FactoryBase", section]) else {
            return Vec::new();
        };
        document
            .children_named(container, "Item")
            .filter_map(|item| {
                let entry = FactoryItem {
                    product: child_text_trimmed(document, item, "Product"),
                    amount: child_i64(document, item, "Amount"),
                    storage_amount: child_i64(document, item, "StorageAmount"),
                    inherited_index: child_usize_at(
                        document,
                        item,
                        &["VectorElement", "InheritedIndex"],
                    ),
                };
                if entry.product.is_some()
                    || entry.amount.is_some()
                    || entry.storage_amount.is_some()
                    || entry.inherited_index.is_some()
                {
                    Some(entry)
                } else {
                    None
                }
            })
            .collect()
    };
    (read("FactoryInputs"), read("FactoryOutputs"))
}

fn influence_cost(document: &Document, asset: NodeId) -> (Option<String>, Option<i64>) {
    (
        text_at(document, asset, &["Values", "Cost", "InfluenceCostType"]),
        opt_i64_at(document, asset, &["Values", "Cost", "InfluenceCostPoints"]),
    )
}

fn model_filenames(document: &Document, asset: NodeId) -> Vec<String> {
    list_field_texts(
        document,
        asset,
        &["Values", "Object", "Variations"],
        "Item",
        "Filename",
    )
}
