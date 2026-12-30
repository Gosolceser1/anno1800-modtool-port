//! The ship editor.

use super::*;

/// `Walking` properties edited by the ship editor (`$VEHICLEPROPERTIESTAGS`,
/// 38825).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct WalkingProperties {
    /// `ForwardSpeed`.
    pub forward_speed: Option<String>,
    /// `Acceleration`.
    pub acceleration: Option<String>,
    /// `Deceleration`.
    pub deceleration: Option<String>,
    /// `TurnRadius`.
    pub turn_radius: Option<String>,
    /// `TurnSpeed`.
    pub turn_speed: Option<String>,
    /// `TurnSpeedInPlace`.
    pub turn_speed_in_place: Option<String>,
    /// `LeaningMaxAngle`.
    pub leaning_max_angle: Option<String>,
    /// `WindMinSlowdownFactor`.
    pub wind_min_slowdown_factor: Option<String>,
    /// `WindMaxSpeedupFactor`.
    pub wind_max_speedup_factor: Option<String>,
}

impl WalkingProperties {
    pub(super) fn from_values(doc: &Document, values: NodeId) -> Self {
        let read = |tag: &str| path_value(doc, values, &["Walking", tag]);
        Self {
            forward_speed: read("ForwardSpeed"),
            acceleration: read("Acceleration"),
            deceleration: read("Deceleration"),
            turn_radius: read("TurnRadius"),
            turn_speed: read("TurnSpeed"),
            turn_speed_in_place: read("TurnSpeedInPlace"),
            leaning_max_angle: read("LeaningMaxAngle"),
            wind_min_slowdown_factor: read("WindMinSlowdownFactor"),
            wind_max_speedup_factor: read("WindMaxSpeedupFactor"),
        }
    }
}

/// `Attacker` properties edited by the ship editor (`$ATTACKERPROPERTIESTAGS`,
/// 38833).  `ProjectileAsset` is stored separately.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ShipAttackerFields {
    /// `AttackRange`.
    pub attack_range: Option<String>,
    /// `LineOfSightRange`.
    pub line_of_sight_range: Option<String>,
    /// `ReloadTime`.
    pub reload_time: Option<String>,
    /// `BaseDamage`.
    pub base_damage: Option<String>,
    /// `AccuracyBase`.
    pub accuracy_base: Option<String>,
    /// `AccuracyIncreaseOverDistance`.
    pub accuracy_increase_over_distance: Option<String>,
    /// `AccuracySpeedDecay`.
    pub accuracy_speed_decay: Option<String>,
    /// `ProjectileCount`.
    pub projectile_count: Option<String>,
}

impl ShipAttackerFields {
    pub(super) fn from_values(doc: &Document, values: NodeId) -> Self {
        let read = |tag: &str| path_value(doc, values, &["Attacker", tag]);
        Self {
            attack_range: read("AttackRange"),
            line_of_sight_range: read("LineOfSightRange"),
            reload_time: read("ReloadTime"),
            base_damage: read("BaseDamage"),
            accuracy_base: read("AccuracyBase"),
            accuracy_increase_over_distance: read("AccuracyIncreaseOverDistance"),
            accuracy_speed_decay: read("AccuracySpeedDecay"),
            projectile_count: read("ProjectileCount"),
        }
    }
}

/// `Attackable` properties edited by the ship editor
/// (`$ATTACKABLEPROPERTIESTAGS`, 38829).
///
/// `SelfHealPausedTimeIfAttacked` is kept in the GUI's seconds (XML
/// milliseconds ÷ 1000; the legacy loader divided at 59092 and the saver
/// multiplied at 59820).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ShipAttackableFields {
    /// `MaximumHitPoints`.
    pub maximum_hit_points: Option<String>,
    /// `SelfHealPerHealTick`.
    pub self_heal_per_heal_tick: Option<String>,
    /// `AccuracyWidth`.
    pub accuracy_width: Option<String>,
    /// `AlertRange`.
    pub alert_range: Option<String>,
    /// `SelfHealPausedTimeIfAttacked` in seconds.
    pub self_heal_paused_time_if_attacked: Option<String>,
    /// `CanBeAttackedByPlayer`.
    pub can_be_attacked_by_player: Option<String>,
}

impl ShipAttackableFields {
    pub(super) fn from_values(doc: &Document, values: NodeId) -> Self {
        let read = |tag: &str| path_value(doc, values, &["Attackable", tag]);
        Self {
            maximum_hit_points: read("MaximumHitPoints"),
            self_heal_per_heal_tick: read("SelfHealPerHealTick"),
            accuracy_width: read("AccuracyWidth"),
            alert_range: read("AlertRange"),
            self_heal_paused_time_if_attacked: read("SelfHealPausedTimeIfAttacked")
                .and_then(|raw| divide_by_1000(&raw)),
            can_be_attacked_by_player: read("CanBeAttackedByPlayer"),
        }
    }
}

/// `GlobalTradeSettings` — the trade-route/global values reset by
/// `RESETGLOBALSETTINGS` (73540–73551) and used by `UPDATEAUTOCARGO`
/// (58913–58926).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GlobalTradeSettings {
    /// `TRADEROUTEPROPERTIES[0]` — `MaxGoodTransferAmount` normal (default 50).
    pub max_good_transfer_amount_normal: String,
    /// `TRADEROUTEPROPERTIES[1]` — `MaxTradeActionsPerStation` normal (8).
    pub max_trade_actions_per_station_normal: String,
    /// `TRADEROUTEPROPERTIES[2]` — `MaxGoodTransferAmount` oil (400).
    pub max_good_transfer_amount_oil: String,
    /// `TRADEROUTEPROPERTIES[3]` — `MaxTradeActionsPerStation` oil (1).
    pub max_trade_actions_per_station_oil: String,
    /// `TRADEROUTEPROPERTIES[4]` — `MaxGoodTransferAmount` charter (40).
    pub max_good_transfer_amount_charter: String,
    /// `$IHARBOURRANGE` (28; the original assigned it twice at 73546/73548).
    pub harbour_range: String,
    /// `$TRADERREROLLINTERVALL` (300000).
    pub trader_reroll_interval: String,
    /// `$TRADERREROLLCOSTBASE` (5000).
    pub trader_reroll_cost_base: String,
    /// `$TRADERREROLLCOSTINCREASE` (5000).
    pub trader_reroll_cost_increase: String,
}

impl Default for GlobalTradeSettings {
    fn default() -> Self {
        Self::defaults()
    }
}

impl GlobalTradeSettings {
    /// `RESETGLOBALSETTINGS` defaults (73540–73551).
    pub fn defaults() -> Self {
        Self {
            max_good_transfer_amount_normal: "50".to_string(),
            max_trade_actions_per_station_normal: "8".to_string(),
            max_good_transfer_amount_oil: "400".to_string(),
            max_trade_actions_per_station_oil: "1".to_string(),
            max_good_transfer_amount_charter: "40".to_string(),
            harbour_range: "28".to_string(),
            trader_reroll_interval: "300000".to_string(),
            trader_reroll_cost_base: "5000".to_string(),
            trader_reroll_cost_increase: "5000".to_string(),
        }
    }

    /// The cargo stack value selected by `UPDATEAUTOCARGO`: oil transfer
    /// amount when a fixed cargo GUID is set, normal transfer amount otherwise.
    pub fn auto_cargo_stack_limit(&self, fixed_cargo_guid: Option<&str>) -> &str {
        if fixed_cargo_guid
            .map(|value| autoit_int(value) > 0)
            .unwrap_or(false)
        {
            &self.max_good_transfer_amount_oil
        } else {
            &self.max_good_transfer_amount_normal
        }
    }
}

/// Result of [`VehicleEditor::update_auto_cargo`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct AutoCargoUpdate {
    /// Whether the cargo value was adjusted (`$G_AUTOSHIPCARGO = 1`).
    pub adjusted: bool,
    /// New `ItemContainer/StackLimit` value when adjusted.
    pub stack_limit: Option<String>,
}

/// Full typed vehicle/ship editor model.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct VehicleModel {
    /// Assembly GUID.
    pub guid: String,
    /// Template name.
    pub template: String,
    /// `Standard`.
    pub standard: StandardFields,
    /// `Attacker/ProjectileAsset`.
    pub projectile_asset: Option<String>,
    /// `Object/Skins/SkinList/Item/SkinAssetGuid` in order.
    pub skins: Vec<String>,
    /// Model asset GUID ($IMODELGUID; caller-resolved; `None` until resolved).
    pub model_guid: Option<String>,
    /// `Object/Variations/Item[1]/Filename` (preserved; patched only when
    /// changed or resolved from a changed `model_guid`).
    pub model_filename: Option<String>,
    /// `Selection/Selectable`; `None` means absent/inherited (most real
    /// TradeShip/WarShip assets omit it).
    pub selectable: Option<bool>,
    /// `Selection/MultiSelectable`; `None` means absent.
    pub multi_selectable: Option<bool>,
    /// `$CSPECIALMOVEMENTTYPE`: `Walking/SpecialMovementType ==
    /// AirConstantHeight`.
    pub air_constant_height: bool,
    /// `Mesh/ObjectPosition` raw value (e.g. `Dynamic` on WorldMapShip).
    pub object_position: Option<String>,
    /// `Mesh/MeshPlacement`; `"---"`/`None` means absent.
    pub mesh_placement: Option<String>,
    /// `ItemContainer/SocketCount` (effective default `2`).
    pub socket_count: Option<String>,
    /// `ItemContainer/SlotCount`.
    pub slot_count: Option<String>,
    /// `ItemContainer/StackLimit` (effective default `50`).
    pub stack_limit: Option<String>,
    /// `ItemContainer/FixedSlotContent`.
    pub fixed_slot_content: Option<String>,
    /// `ShipMaintenance/Maintenance`.
    pub ship_maintenance: Option<String>,
    /// `Cost/InfluenceCostPoints`.
    pub influence_cost_points: Option<String>,
    /// `Cost/InfluenceCostType` (the legacy vehicle saver deleted this; the
    /// port loads and preserves it).
    pub influence_cost_type: Option<String>,
    /// `Craftable/CraftingTime` in seconds (XML ms ÷ 1000).
    pub crafting_time_seconds: Option<String>,
    /// `Walking` properties.
    pub walking: WalkingProperties,
    /// `Walking/PathPlannerLayer`.
    pub path_planner_layer: Option<String>,
    /// `Attacker` properties.
    pub attacker: ShipAttackerFields,
    /// `Attacker/ShootingTracking` (legacy added `Front` when `BaseDamage > 0`
    /// and the element was missing; the port loads it and only adds `Front`
    /// when `BaseDamage` is edited on an asset without it).
    pub shooting_tracking: Option<String>,
    /// `Attackable` properties.
    pub attackable: ShipAttackableFields,
    /// `ExpeditionAttribute`.
    pub expedition: ExpeditionFields,
    /// `Cost/Costs/Item` raw entries (extras such as `VectorElement` are
    /// preserved in place).
    pub costs: Vec<CostItem>,
    /// `Maintenance/Maintenances/Item` (loaded by
    /// `XMLGETCOSTSFARMSFACTORIES`; the legacy `SAVEVEHICLE` never wrote
    /// them, the port patches them only when changed).
    pub maintenances: Vec<MaintenanceItem>,
}

impl VehicleModel {
    /// Fresh ship model: `ZEROVEHICLE` (58863–58912) plus the loading
    /// defaults for a new ship (`SocketCount=2`, `StackLimit=50`).
    pub fn new_vehicle(template: &str, guid: &str) -> Self {
        Self {
            guid: guid.to_string(),
            template: template.to_string(),
            socket_count: Some("2".to_string()),
            stack_limit: Some("50".to_string()),
            ..Self::default()
        }
    }

    /// Effective `Selectable` for a GUI checkbox: absent is shown unchecked
    /// by the legacy form but remains `None` so an untouched save does not
    /// materialise a `0` (fix for TradeShip/WarShip selection loss).
    pub fn selectable_checkbox(&self) -> bool {
        self.selectable.unwrap_or(false)
    }

    /// Effective `MultiSelectable` for a GUI checkbox.
    pub fn multi_selectable_checkbox(&self) -> bool {
        self.multi_selectable.unwrap_or(false)
    }
}

/// `PASSIVETRADESTRINGTOLISTVIEW`-compatible list rows are also used for the
/// vehicle's ingredient controls (not part of the ship model).
///
/// Options for [`VehicleEditor::save`]/[`VehicleEditor::render_new_asset`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VehicleSaveOptions {
    /// Resolved `Object/Variations/Item[1]/Filename` for a changed
    /// `model_guid` (`XGETMODELSTRING`/`OUTPUTMODEL`, 59551–59554).  When
    /// `None`, `model.model_filename` is used as-is.
    pub model_filename_for_guid: Option<String>,
}

/// Result of saving a vehicle.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct VehicleSaveReport {
    /// Whether the model differed from the baseline / an asset was rendered.
    pub changed: bool,
    /// Companion `<ModOp>` requests (shipyard re-position; skin helpers are
    /// separate).
    pub companion_modops: Vec<ModOpRequest>,
    /// Non-fatal notes (e.g. shipyard selection not containing this vehicle,
    /// or a missing model filename resolver).
    pub warnings: Vec<String>,
}

/// Vehicle editor wrapper with the frozen baseline and the currently selected
/// shipyard (editor state, not part of the vehicle asset).
#[derive(Debug, Clone)]
pub struct VehicleEditor {
    /// Mutable editor state.
    pub model: VehicleModel,
    /// Loaded baseline.
    pub baseline: VehicleModel,
    /// Currently selected shipyard (`$YARDARRAY`/`$IYARD`), when the user/UI
    /// loaded one for this save.
    pub shipyard: Option<ShipyardState>,
    /// Whether this is a new object.
    pub is_new: bool,
}

impl VehicleEditor {
    /// Start a new vehicle editor (`ZEROVEHICLE`, 58863–58912).
    pub fn new(template: &str, guid: &str) -> Self {
        Self {
            model: VehicleModel::new_vehicle(template, guid),
            baseline: VehicleModel::default(),
            shipyard: None,
            is_new: true,
        }
    }

    /// Load a vehicle asset by GUID.
    pub fn load(doc: &Document, guid: &str) -> EditorResult<Self> {
        let asset = find_asset_node(doc, guid)
            .ok_or_else(|| EditorObjectError::AssetNotFound(guid.to_string()))?;
        Self::load_node(doc, asset)
    }

    /// Load a vehicle from an already-located `<Asset>` node.
    pub fn load_node(doc: &Document, asset: NodeId) -> EditorResult<Self> {
        let guid = asset_guid(doc, asset).ok_or_else(|| {
            EditorObjectError::InvalidValue("asset has no Values/Standard/GUID".to_string())
        })?;
        let template = asset_template(doc, asset)
            .ok_or_else(|| EditorObjectError::MissingTemplate(guid.clone()))?;
        let values = values_of(doc, asset).ok_or_else(|| {
            EditorObjectError::InvalidValue(format!("asset {guid} has no <Values>"))
        })?;

        let selection = walk_path(doc, values, &["Selection"]);
        let flag = |name: &str| -> Option<bool> {
            let section = selection?;
            let raw = leaf_value(doc, section, name)?;
            match raw.trim() {
                "1" => Some(true),
                "0" => Some(false),
                _ => None,
            }
        };
        let air_constant_height = path_value(doc, values, &["Walking", "SpecialMovementType"])
            .map(|value| value == "AirConstantHeight")
            .unwrap_or(false);
        let mut model = VehicleModel {
            guid: guid.to_string(),
            template: template.clone(),
            standard: StandardFields::from_values(doc, values),
            projectile_asset: path_value(doc, values, &["Attacker", "ProjectileAsset"]),
            skins: read_item_list(
                doc,
                values,
                &["Object", "Skins", "SkinList"],
                |doc, item| leaf_value(doc, item, "SkinAssetGuid"),
            ),
            model_guid: None,
            model_filename: path_value(doc, values, &["Object", "Variations", "Item", "Filename"]),
            selectable: flag("Selectable"),
            multi_selectable: flag("MultiSelectable"),
            air_constant_height,
            object_position: path_value(doc, values, &["Mesh", "ObjectPosition"]),
            mesh_placement: path_value(doc, values, &["Mesh", "MeshPlacement"]),
            socket_count: path_value(doc, values, &["ItemContainer", "SocketCount"])
                .or_else(|| Some("2".to_string())),
            slot_count: path_value(doc, values, &["ItemContainer", "SlotCount"]),
            stack_limit: path_value(doc, values, &["ItemContainer", "StackLimit"])
                .or_else(|| Some("50".to_string())),
            fixed_slot_content: path_value(doc, values, &["ItemContainer", "FixedSlotContent"]),
            ship_maintenance: path_value(doc, values, &["ShipMaintenance", "Maintenance"]),
            influence_cost_points: path_value(doc, values, &["Cost", "InfluenceCostPoints"]),
            influence_cost_type: path_value(doc, values, &["Cost", "InfluenceCostType"]),
            crafting_time_seconds: path_value(doc, values, &["Craftable", "CraftingTime"])
                .and_then(|raw| divide_by_1000(&raw)),
            walking: WalkingProperties::from_values(doc, values),
            path_planner_layer: path_value(doc, values, &["Walking", "PathPlannerLayer"]),
            attacker: ShipAttackerFields::from_values(doc, values),
            shooting_tracking: path_value(doc, values, &["Attacker", "ShootingTracking"]),
            attackable: ShipAttackableFields::from_values(doc, values),
            expedition: ExpeditionFields::from_values(doc, values),
            costs: read_item_list(doc, values, &["Cost", "Costs"], |doc, item| {
                let ingredient = leaf_value(doc, item, "Ingredient");
                let amount = leaf_value(doc, item, "Amount");
                // Keep placeholder items that only carry inherited structures
                // such as `VectorElement`/`InheritanceMapV2` (AirShip 114166)
                // so positional patching preserves them.
                let has_extra = doc
                    .children(item)
                    .any(|child| doc.node_kind(child) == Some(NodeKind::Element));
                if ingredient.is_none() && amount.is_none() && !has_extra {
                    None
                } else {
                    Some(CostItem { ingredient, amount })
                }
            }),
            maintenances: read_item_list(
                doc,
                values,
                &["Maintenance", "Maintenances"],
                |doc, item| {
                    let product = leaf_value(doc, item, "Product");
                    let amount = leaf_value(doc, item, "Amount");
                    let inactive_amount = leaf_value(doc, item, "InactiveAmount");
                    if product.is_none() && amount.is_none() && inactive_amount.is_none() {
                        None
                    } else {
                        Some(MaintenanceItem {
                            product,
                            amount,
                            inactive_amount,
                        })
                    }
                },
            ),
        };
        // The ship editor's model-GUID fallback is the asset GUID when no
        // model variation exists (60554–60558 in the public editor is the
        // analogous behaviour; here the caller resolves GETMODELID).
        if model.model_filename.is_none() {
            model.model_guid = None;
        }
        Ok(Self {
            baseline: model.clone(),
            model,
            shipyard: None,
            is_new: false,
        })
    }

    /// `UPDATEAUTOCARGO` (58913–58926): when auto cargo is on, set
    /// `ItemContainer/StackLimit` to the oil transfer amount for a fixed-cargo
    /// ship, otherwise the normal transfer amount.  The change is written by
    /// the next `save` because `stack_limit` differs from the baseline.
    pub fn update_auto_cargo(
        &mut self,
        auto_enabled: bool,
        settings: &GlobalTradeSettings,
    ) -> AutoCargoUpdate {
        if !auto_enabled {
            return AutoCargoUpdate::default();
        }
        let value = settings
            .auto_cargo_stack_limit(self.model.fixed_slot_content.as_deref())
            .to_string();
        self.model.stack_limit = Some(value.clone());
        AutoCargoUpdate {
            adjusted: true,
            stack_limit: Some(value),
        }
    }

    /// Save to the asset identified by `model.guid`.
    pub fn save(
        &mut self,
        doc: &mut Document,
        options: &VehicleSaveOptions,
    ) -> EditorResult<VehicleSaveReport> {
        if self.is_new {
            return Err(EditorObjectError::InvalidValue(
                "new vehicle has no asset in the target document; use render_new_asset() and insert it"
                    .to_string(),
            ));
        }
        let asset = find_asset_node(doc, &self.model.guid)
            .ok_or_else(|| EditorObjectError::AssetNotFound(self.model.guid.clone()))?;
        self.save_node(doc, asset, options)
    }

    /// Save to a specific `<Asset>` node.
    pub fn save_node(
        &mut self,
        doc: &mut Document,
        asset: NodeId,
        options: &VehicleSaveOptions,
    ) -> EditorResult<VehicleSaveReport> {
        if self.is_new {
            return Err(EditorObjectError::InvalidValue(
                "new vehicle has no asset in the target document; use render_new_asset() and insert it"
                    .to_string(),
            ));
        }
        let values = values_of(doc, asset).ok_or_else(|| {
            EditorObjectError::InvalidValue(format!("asset {} has no <Values>", self.model.guid))
        })?;
        let dirty = self.model != self.baseline;
        let snapshot = self.model.clone();
        let mut working = self.model.clone();
        let mut report = apply_vehicle(
            doc,
            asset,
            values,
            &snapshot,
            &self.baseline,
            options,
            &mut working,
        )?;
        // `SAVEVEHICLE` always calls `XMLSAVESHIPYARDS` for the selected yard
        // (59561); the helper emits nothing when the vehicle is not a member.
        if let Some(yard) = &self.shipyard {
            match yard.reposition_modops(&self.model.guid, "") {
                Ok(move_plan) => report.companion_modops.extend(move_plan.requests),
                Err(ShipyardError::NotInYard(_)) => {
                    // The original returned silently (59186–59187).
                }
                Err(ShipyardError::NoYardGuid) => {
                    report.warnings.push(
                        "shipyard selection has no yard GUID; no shipyard ModOp emitted"
                            .to_string(),
                    );
                }
            }
        }
        self.model = working;
        self.baseline = self.model.clone();
        report.changed = dirty;
        Ok(report)
    }
}
