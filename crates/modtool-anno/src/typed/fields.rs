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

use serde::{Deserialize, Serialize};

use crate::catalog::AssetFamily;

use super::model::is_mapped_section;
use super::path::AssetPath;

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
