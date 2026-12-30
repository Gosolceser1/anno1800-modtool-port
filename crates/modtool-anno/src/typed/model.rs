//! Typed family projections over an `<Asset>` node.
//!
//! Every projection is a lossless-enough *view*: mapped fields are parsed into
//! typed structs, while [`AssetProjection::sections`] keeps a generic tree of
//! every top-level `Values` section (including unknown or unmapped ones) so the
//! GUI/CLI never loses access to fields the typed structs do not name.
//!
//! Field selection follows the recovered editors: the Standard block, the
//! Product fields rewritten by `SAVEPRODUCT`, the building/cost/worker/
//! production sections rewritten by `SAVEFARM` / `SAVEFACTORY7` / `SAVEPUBLIC`,
//! item data + effects + upgrade sections from `SAVEITEM`, and the ship stats
//! (walking, hit points, armament, cargo sockets, maintenance, cost) from
//! `SAVEVEHICLE`. Values absent on an asset (notably on inherited assets that
//! only override some fields) stay `None`/empty.

use std::collections::HashMap;

use modtool_core::asset_xml::{Document, NodeId};
use serde::{Deserialize, Serialize};

use crate::catalog::AssetFamily;

use super::path::AssetPath;
use super::util::{
    child_i64, child_text_trimmed, child_usize_at, list_field_texts, opt_bool_at, opt_f64_at,
    opt_i64_at, split_semicolon_list, text_at,
};

/// One `name`/`value` pair, used for list-item fields and section attributes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldValue {
    pub name: String,
    pub value: String,
}

/// The `<Values>/<Standard>` identity block shared by every family.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StandardFields {
    pub guid: String,
    pub name: String,
    pub icon_filename: Option<String>,
    pub info_description: Option<String>,
    pub id: Option<String>,
}

/// One `<Cost>/<Costs>/<Item>` entry.
///
/// Inherited assets can replace only some values of the base entry through a
/// `<VectorElement>` placeholder; in that case `ingredient` is `None` and
/// `inherited_index` records the base index that supplies it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CostEntry {
    pub ingredient: Option<String>,
    pub amount: Option<i64>,
    pub inherited_index: Option<usize>,
}

/// One `<Maintenance>/<Maintenances>/<Item>` entry. The `product` GUID may be
/// a workforce product (see [`super::workforce_region_for_product`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaintenanceEntry {
    pub product: Option<String>,
    pub amount: Option<i64>,
    pub inactive_amount: Option<i64>,
    pub inherited_index: Option<usize>,
}

/// One `<FactoryBase>/<FactoryInputs|FactoryOutputs>/<Item>` entry.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FactoryItem {
    pub product: Option<String>,
    pub amount: Option<i64>,
    pub storage_amount: Option<i64>,
    pub inherited_index: Option<usize>,
}

/// One `<ExpeditionAttribute>/<ExpeditionAttributes>/<Item>` entry.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExpeditionAttributeEntry {
    pub attribute: Option<String>,
    pub amount: Option<i64>,
}

/// The `<ExpeditionAttribute>` block used by products, items and ships.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExpeditionFields {
    pub base_morale: Option<i64>,
    pub attributes: Vec<ExpeditionAttributeEntry>,
    pub item_difficulties: Option<String>,
    pub item_regions: Option<String>,
    pub fluff_text: Option<String>,
}

/// Product projection (`Template=Product`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProductFields {
    pub base_price: Option<i64>,
    pub product_category: Option<String>,
    pub civ_level: Option<i64>,
    /// `Product/AssociatedRegion`, split on `;` (`Moderate`, `Colony01`, ...).
    pub associated_regions: Vec<String>,
    pub storage_level: Option<String>,
    /// `Product/PathLayer`, split on `;` (`Railway`, `Street`).
    pub path_layers: Vec<String>,
    pub is_abstract: Option<bool>,
    pub is_strategic_resource: Option<bool>,
    pub is_workforce: Option<bool>,
    pub can_be_negative: Option<bool>,
    pub delta_only: Option<bool>,
    pub product_color: Option<String>,
    /// `Product/ProductionRegions/Item/RegionType` values written by the
    /// product editor.
    pub production_regions: Vec<String>,
    pub expedition: ExpeditionFields,
}

/// `<PublicService>` block of a public-service building.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicServiceFields {
    pub full_satisfaction_distance: Option<i64>,
    pub no_satisfaction_distance: Option<i64>,
    /// Product GUIDs from `PublicService/PublicServiceOutputs/Item/Product`.
    pub outputs: Vec<String>,
}

/// Shared building projection for the Farm, Factory and PublicServiceBuilding
/// families. Each family only populates the sections its templates carry, so
/// e.g. `slot_type` is set on `SlotFactoryBuilding7` and `public_service` on
/// `PublicServiceBuilding`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildingFields {
    /// `Building/AssociatedRegions` split on `;`.
    pub associated_regions: Vec<String>,
    pub build_mode_random_rotation: Option<i64>,
    pub terrain_type: Option<String>,
    pub building_type: Option<String>,
    pub building_category_name: Option<String>,
    /// `Object/Variations/Item/Filename` values.
    pub model_filenames: Vec<String>,
    pub costs: Vec<CostEntry>,
    pub influence_cost_type: Option<String>,
    pub influence_cost_points: Option<i64>,
    pub maintenance: Vec<MaintenanceEntry>,
    pub factory_inputs: Vec<FactoryItem>,
    pub factory_outputs: Vec<FactoryItem>,
    pub cycle_time: Option<i64>,
    pub is_main_factory: Option<bool>,
    /// `Factory7/NeededFertility` (farm fertility GUID).
    pub needed_fertility: Option<String>,
    /// `Slot/SlotType` (`SlotFactoryBuilding7`, e.g. `Iron`).
    pub slot_type: Option<String>,
    /// `Slot/WorkArea` (work-area GUID).
    pub work_area: Option<String>,
    pub public_service: Option<PublicServiceFields>,
}

/// `<ItemAction>` block of an item (`ItemSpecialAction`-style fields).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ItemActionFields {
    pub item_action: Option<String>,
    pub action_target: Option<String>,
    pub item_target: Option<String>,
    pub item_scope: Option<String>,
    pub active_buff: Option<String>,
    pub charges: Option<i64>,
    pub action_duration: Option<i64>,
    pub action_cooldown: Option<i64>,
    pub action_distance: Option<i64>,
    pub action_description: Option<String>,
    pub is_destroyed_after_cooldown: Option<bool>,
    pub can_end_item_action: Option<bool>,
    pub stop_movement_on_interaction: Option<bool>,
    pub repair_speed: Option<f64>,
}

/// Item projection (`GuildhouseItem`, `TownhallItem`, `CultureItem`,
/// `HarborOfficeItem`, `QuestItem`, `VehicleItem`, `FluffItem`, ...).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ItemFields {
    pub max_stack_size: Option<i64>,
    pub rarity: Option<String>,
    pub item_type: Option<String>,
    pub trade_price: Option<i64>,
    pub allocation: Option<String>,
    pub item_set: Option<String>,
    pub exclusive_group: Option<String>,
    pub flotsam: Option<String>,
    pub has_action: Option<bool>,
    /// `ItemEffect/EffectTargets/Item/GUID` values.
    pub effect_targets: Vec<String>,
    pub action: ItemActionFields,
    pub expedition: ExpeditionFields,
    /// Every top-level `Values` section whose name ends in `Upgrade`
    /// (`FactoryUpgrade`, `CultureUpgrade`, `BuildingUpgrade`, ...), as generic
    /// trees. Their leaf paths can be edited with [`super::AssetEditor::set_text`].
    pub upgrades: Vec<SectionView>,
}

/// Ship movement stats (`Walking`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WalkingFields {
    pub forward_speed: Option<f64>,
    pub acceleration: Option<f64>,
    pub deceleration: Option<f64>,
    pub turn_radius: Option<f64>,
    pub turn_speed: Option<f64>,
    pub turn_around_radius: Option<f64>,
    pub turn_speed_in_place: Option<f64>,
    pub reservation_length: Option<f64>,
    pub reservation_width: Option<f64>,
    pub leaning_max_angle: Option<f64>,
    pub wind_min_slowdown_factor: Option<f64>,
    pub wind_max_speedup_factor: Option<f64>,
    pub cargo_full_factor: Option<f64>,
    pub path_planner_layer: Option<String>,
    pub special_movement_type: Option<String>,
}

/// Damage/health stats (`Attackable`); used by ships and buildings.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AttackableFields {
    pub maximum_hit_points: Option<i64>,
    pub self_heal_per_heal_tick: Option<f64>,
    pub self_heal_paused_time_if_attacked: Option<i64>,
    /// Fractional in retail data (e.g. `4.5`).
    pub hp_bar_offset: Option<f64>,
    pub alert_range: Option<f64>,
    pub armor_type: Option<String>,
}

/// Armament stats (`Attacker`) of a warship.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AttackerFields {
    pub attack_range: Option<f64>,
    pub line_of_sight_range: Option<f64>,
    pub reload_time: Option<f64>,
    pub projectile_asset: Option<String>,
    pub projectile_count: Option<i64>,
    pub base_damage: Option<f64>,
    pub accuracy_base: Option<f64>,
    pub accuracy_increase_over_distance: Option<f64>,
    pub accuracy_speed_decay: Option<f64>,
    pub target_angle_variation: Option<f64>,
    pub full_volley_time_min: Option<f64>,
    pub full_volley_time_max: Option<f64>,
}

/// Cargo socket/slot stats (`ItemContainer`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemContainerFields {
    pub socket_count: Option<i64>,
    pub slot_count: Option<i64>,
    /// `SocketAllocation` split on `;` (`Ship`, `SteamShip`, `Tradeship`, ...).
    pub socket_allocation: Vec<String>,
    pub stack_limit: Option<i64>,
    pub fixed_slot_content: Option<String>,
}

/// Ship projection (`TradeShip`, `WarShip`, `WorldMapShip`, `EventTradeShip`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ShipFields {
    /// `Object/Variations/Item/Filename` values.
    pub model_filenames: Vec<String>,
    /// `Object/Type` (e.g. `NotSerialized` on world-map ships).
    pub object_type: Option<String>,
    pub mesh_placement: Option<String>,
    pub walking: WalkingFields,
    pub attackable: AttackableFields,
    /// Present when the asset has an `<Attacker>` section (warships).
    pub attacker: Option<AttackerFields>,
    pub item_container: ItemContainerFields,
    /// `ShipMaintenance/Maintenance` upkeep value.
    pub ship_maintenance: Option<i64>,
    pub costs: Vec<CostEntry>,
    pub influence_cost_type: Option<String>,
    pub influence_cost_points: Option<i64>,
    pub expedition: ExpeditionFields,
    /// Presence of the marker sections (the template flag lives in the element).
    pub trade_route_vehicle: bool,
    pub event_trader: bool,
}

/// Generic tree view of one element below `<Asset>`.
///
/// `path` is the canonical indexed path; `value` is `Some(trimmed text)` for
/// scalar/empty leaves and `None` when the element has element children.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SectionView {
    pub name: String,
    pub path: AssetPath,
    pub value: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attributes: Vec<FieldValue>,
    pub children: Vec<SectionView>,
}

/// The mapped fields of a family. `Other` carries no typed fields; its content
/// is available through [`AssetProjection::sections`].
///
/// Projections are built on demand for the selected asset and consumed by
/// reference, so the size difference between the large `ShipFields` variant
/// and the smaller variants is not worth an extra allocation/boxing indirection
/// for every consumer.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum FamilyFields {
    Product(ProductFields),
    Farm(BuildingFields),
    Factory(BuildingFields),
    Item(ItemFields),
    Ship(ShipFields),
    PublicBuilding(BuildingFields),
    Other,
}

/// Complete typed projection of one `<Asset>` node, plus generic access to
/// everything the typed structs do not map.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssetProjection {
    pub standard: StandardFields,
    /// Template declared directly on the asset; empty for inherited assets.
    pub declared_template: String,
    /// `BaseAssetGUID` declared on the asset, when present.
    pub base_asset_guid: Option<String>,
    /// Template after resolving inheritance (catalog first, DOM fallback).
    pub effective_template: String,
    pub family: AssetFamily,
    /// True when the template was resolved through `BaseAssetGUID`.
    pub inherited: bool,
    pub fields: FamilyFields,
    /// Every direct child of `<Values>` as a generic tree, in document order.
    pub sections: Vec<SectionView>,
    /// Direct children of `<Asset>` other than `Template`, `BaseAssetGUID` and
    /// `Values`.
    pub asset_children: Vec<SectionView>,
}

impl AssetProjection {
    pub fn guid(&self) -> &str {
        &self.standard.guid
    }

    pub fn name(&self) -> &str {
        &self.standard.name
    }

    /// Top-level `Values` section by name.
    pub fn section(&self, name: &str) -> Option<&SectionView> {
        self.sections.iter().find(|section| section.name == name)
    }

    /// Whether a top-level `Values` section is consumed by the typed fields of
    /// this asset's family. Everything else (including every section of an
    /// `Other` asset) is "remaining".
    pub fn is_mapped_section(&self, name: &str) -> bool {
        is_mapped_section(self.family, name)
    }

    /// Top-level `Values` sections not mapped by the typed fields for this
    /// family, in document order.
    pub fn remaining_sections(&self) -> Vec<&SectionView> {
        self.sections
            .iter()
            .filter(|section| !self.is_mapped_section(&section.name))
            .collect()
    }
}

fn is_mapped_section(family: AssetFamily, name: &str) -> bool {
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
