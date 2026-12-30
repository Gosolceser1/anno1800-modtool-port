//! The fields of an item.

use super::*;

/// `Values/Item` fields.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ItemFields {
    /// `MaxStackSize`.
    pub max_stack_size: Option<String>,
    /// `Rarity` (`Common`/`Uncommon`/`Rare`/`Epic`/`Legendary`).
    pub rarity: Option<String>,
    /// `ItemType` (e.g. `Specialist`, `Normal`).
    pub item_type: Option<String>,
    /// `Allocation` (e.g. `GuildHouse`, `Ship`, `TownHall`).
    pub allocation: Option<String>,
    /// `TradePrice`.
    pub trade_price: Option<String>,
}

/// Effective default allocation chosen by `LOADITEMXML_INTERNAL` (49477–49490)
/// before `Item/Allocation` overrides it.
pub fn default_allocation_for_template(template: &str) -> Option<&'static str> {
    match template {
        "ItemSpecialAction" | "ShipSpecialist" | "VehicleItem" => Some("Ship"),
        "GuildhouseItem" => Some("Guildhouse"),
        "HarborOfficeItem" => Some("HarborOffice"),
        "TownhallItem" => Some("Townhall"),
        _ => None,
    }
}

/// `Values/ItemAction` fields (only saved for `ItemSpecialAction`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ItemActionFields {
    /// `ActiveBuff` GUID.
    pub active_buff: Option<String>,
    /// `ItemAction` (e.g. `SHIELD`).
    pub item_action: Option<String>,
    /// `ActionTarget` GUID (legacy saver wrongly wrote `ItemTarget`).
    pub action_target: Option<String>,
    /// `ActionScope` (legacy saver wrongly wrote `ItemScope`).
    pub action_scope: Option<String>,
    /// `IsDestroyedAfterCooldown` (`1`/`0`).
    pub is_destroyed_after_cooldown: bool,
    /// `CanEndItemAction` (`1`/`0`).
    pub can_end_item_action: bool,
    /// `StopMovementOnInteraction` (`1`/`0`).
    pub stop_movement_on_interaction: bool,
    /// `Charges`.
    pub charges: Option<String>,
    /// `ActionDuration` in the GUI's `m:ss` form (`SECTOMIN(ms/1000)`).
    pub action_duration: Option<String>,
    /// `ActionCooldown` in the GUI's `m:ss` form.
    pub action_cooldown: Option<String>,
    /// `ActionDistance`.
    pub action_distance: Option<String>,
}

impl ItemActionFields {
    pub(super) fn from_values(doc: &Document, values: NodeId) -> Self {
        let Some(section) = doc.child(values, "ItemAction") else {
            return Self::default();
        };
        let bool_of = |name: &str| {
            leaf_value(doc, section, name)
                .map(|value| autoit_int(&value) != 0)
                .unwrap_or(false)
        };
        Self {
            active_buff: leaf_value(doc, section, "ActiveBuff"),
            item_action: leaf_value(doc, section, "ItemAction"),
            action_target: leaf_value(doc, section, "ActionTarget"),
            action_scope: leaf_value(doc, section, "ActionScope"),
            is_destroyed_after_cooldown: bool_of("IsDestroyedAfterCooldown"),
            can_end_item_action: bool_of("CanEndItemAction"),
            stop_movement_on_interaction: bool_of("StopMovementOnInteraction"),
            charges: leaf_value(doc, section, "Charges"),
            action_duration: leaf_value(doc, section, "ActionDuration")
                .and_then(|ms| ms_to_minutes_seconds(&ms)),
            action_cooldown: leaf_value(doc, section, "ActionCooldown")
                .and_then(|ms| ms_to_minutes_seconds(&ms)),
            action_distance: leaf_value(doc, section, "ActionDistance"),
        }
    }
}

/// `Values/FactoryUpgrade/AdditionalOutput/Item`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct AdditionalOutput {
    /// `Product` (empty for the boost entry that uses
    /// `ForceProductSameAsFactoryOutput`).
    pub product: Option<String>,
    /// `ForceProductSameAsFactoryOutput` presence (`"1"`).
    pub force_same_as_factory_output: bool,
    /// `AdditionalOutputCycle`.
    pub additional_output_cycle: Option<String>,
    /// `Amount`.
    pub amount: Option<String>,
}

impl AdditionalOutput {
    /// Whether this is the "boost output" entry bound to the GUI's
    /// amount/ratio fields (56435–56440).
    pub fn is_boost(&self) -> bool {
        self.force_same_as_factory_output
    }
}

/// `Values/FactoryUpgrade/ReplaceInputs/Item`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ReplaceInput {
    /// `OldInput`.
    pub old_input: Option<String>,
    /// `NewInput`.
    pub new_input: Option<String>,
}

/// `Values/FactoryUpgrade/InputAmountUpgrade/Item`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct InputAmount {
    /// `Product`.
    pub product: Option<String>,
    /// `Amount` (negative means removal, 56588–56594 / 49696–49705).
    pub amount: Option<String>,
}

/// `Values/FactoryUpgrade` section.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FactoryUpgrade {
    /// `ProductivityUpgrade/Value` (percent).
    pub productivity: Option<String>,
    /// `ReplaceInputs/Item`.
    pub replace_inputs: Vec<ReplaceInput>,
    /// `InputAmountUpgrade/Item`.
    pub input_amounts: Vec<InputAmount>,
    /// `AdditionalOutput/Item`, in document order (boost + regular).
    pub additional_outputs: Vec<AdditionalOutput>,
    /// `NeededAreaPercentUpgrade/Value` (no `Percental` sibling).
    pub needed_area_percent: Option<String>,
    /// `AddedFertility` GUID.
    pub added_fertility: Option<String>,
}

impl FactoryUpgrade {
    /// First boost output entry (`ForceProductSameAsFactoryOutput`).
    pub fn boost_output(&self) -> Option<&AdditionalOutput> {
        self.additional_outputs
            .iter()
            .find(|entry| entry.is_boost())
    }

    /// Set or replace the boost output entry, keeping regular outputs.  This
    /// mirrors the GUI's amount/ratio pair (56431–56440).
    pub fn set_boost_output(&mut self, amount: Option<String>, cycle: Option<String>) {
        self.additional_outputs.retain(|entry| !entry.is_boost());
        if let (Some(amount), Some(cycle)) = (amount, cycle) {
            self.additional_outputs.insert(
                0,
                AdditionalOutput {
                    product: None,
                    force_same_as_factory_output: true,
                    additional_output_cycle: Some(cycle),
                    amount: Some(amount),
                },
            );
        }
    }
}

/// `Values/DivingBellUpgrade`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct DivingBellUpgrade {
    /// `RarityWeightUpgrade/{Uncommon,Rare,Epic,Legendary}/AdditionalWeight`.
    pub rarity_uncommon: Option<String>,
    /// Rare rarity weight.
    pub rarity_rare: Option<String>,
    /// Epic rarity weight.
    pub rarity_epic: Option<String>,
    /// Legendary rarity weight.
    pub rarity_legendary: Option<String>,
    /// `AllocationWeightUpgrade/GuildHouse/AdditionalWeight`.
    pub allocation_guild_house: Option<String>,
    /// TownHall allocation weight.
    pub allocation_town_hall: Option<String>,
    /// HarborOffice allocation weight.
    pub allocation_harbor_office: Option<String>,
    /// Ship allocation weight.
    pub allocation_ship: Option<String>,
    /// SailShip allocation weight.
    pub allocation_sail_ship: Option<String>,
    /// SteamShip allocation weight.
    pub allocation_steam_ship: Option<String>,
    /// Warship allocation weight.
    pub allocation_warship: Option<String>,
    /// Tradeship allocation weight.
    pub allocation_tradeship: Option<String>,
    /// Museum allocation weight.
    pub allocation_museum: Option<String>,
    /// Zoo allocation weight.
    pub allocation_zoo: Option<String>,
    /// `ScrapAmountLevelUpgrade/Value`.
    pub scrap_amount_level: Option<String>,
}

impl DivingBellUpgrade {
    pub(super) fn from_values(doc: &Document, values: NodeId) -> Self {
        let mut out = Self::default();
        let Some(section) = doc.child(values, "DivingBellUpgrade") else {
            return out;
        };
        let read = |path: &[&str], field: &str| -> Option<String> {
            let node = walk_path(doc, section, path)?;
            leaf_value(doc, node, field)
        };
        out.rarity_uncommon = read(&["RarityWeightUpgrade", "Uncommon"], "AdditionalWeight");
        out.rarity_rare = read(&["RarityWeightUpgrade", "Rare"], "AdditionalWeight");
        out.rarity_epic = read(&["RarityWeightUpgrade", "Epic"], "AdditionalWeight");
        out.rarity_legendary = read(&["RarityWeightUpgrade", "Legendary"], "AdditionalWeight");
        out.allocation_guild_house = read(
            &["AllocationWeightUpgrade", "GuildHouse"],
            "AdditionalWeight",
        );
        out.allocation_town_hall =
            read(&["AllocationWeightUpgrade", "TownHall"], "AdditionalWeight");
        out.allocation_harbor_office = read(
            &["AllocationWeightUpgrade", "HarborOffice"],
            "AdditionalWeight",
        );
        out.allocation_ship = read(&["AllocationWeightUpgrade", "Ship"], "AdditionalWeight");
        out.allocation_sail_ship =
            read(&["AllocationWeightUpgrade", "SailShip"], "AdditionalWeight");
        out.allocation_steam_ship = read(
            &["AllocationWeightUpgrade", "SteamShip"],
            "AdditionalWeight",
        );
        out.allocation_warship = read(&["AllocationWeightUpgrade", "Warship"], "AdditionalWeight");
        out.allocation_tradeship = read(
            &["AllocationWeightUpgrade", "Tradeship"],
            "AdditionalWeight",
        );
        out.allocation_museum = read(&["AllocationWeightUpgrade", "Museum"], "AdditionalWeight");
        out.allocation_zoo = read(&["AllocationWeightUpgrade", "Zoo"], "AdditionalWeight");
        out.scrap_amount_level = read(&["ScrapAmountLevelUpgrade"], "Value");
        out
    }
}

/// `Values/ResidenceUpgrade/NeedProvideNeedUpgrade/Item`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct NeedProvideNeed {
    /// `ProvidedNeed` GUID.
    pub provided_need: Option<String>,
    /// `SubstituteNeed` GUID.
    pub substitute_need: Option<String>,
}

/// `Values/ResidenceUpgrade/GoodConsumptionUpgrade/Item`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct GoodConsumption {
    /// `ProvidedNeed` GUID.
    pub provided_need: Option<String>,
    /// `AmountInPercent`.
    pub amount_in_percent: Option<String>,
}

/// `Values/ResidenceUpgrade`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ResidenceUpgrade {
    /// `AdditionalHappiness`.
    pub additional_happiness: Option<String>,
    /// `WorkforceModifierInPercent`.
    pub workforce_modifier_in_percent: Option<String>,
    /// `TaxModifierInPercent`.
    pub tax_modifier_in_percent: Option<String>,
    /// `NeedProvideNeedUpgrade/Item` list (all pairs are preserved; the old
    /// loader kept only the last pair in two scalar controls).
    pub need_provides: Vec<NeedProvideNeed>,
    /// `GoodConsumptionUpgrade/Item`.
    pub good_consumptions: Vec<GoodConsumption>,
}

/// `Values/PopulationUpgrade/InputBenefitModifier/Item`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct InputBenefit {
    /// `Product`.
    pub product: Option<String>,
    /// `AdditionalSupply`.
    pub additional_supply: Option<String>,
    /// `AdditionalHappiness`.
    pub additional_happiness: Option<String>,
    /// `AdditionalMoney`.
    pub additional_money: Option<String>,
    /// `AdditionalResearch`.
    pub additional_research: Option<String>,
}

/// `Values/PopulationUpgrade`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PopulationUpgrade {
    /// `ResidentsUpgrade/Value` (real shape is one level, `Percental=1`).
    pub residents_upgrade: Option<String>,
    /// `StressUpgrade/Value` (`Percental=1` on save).
    pub stress_upgrade: Option<String>,
    /// `InputBenefitModifier/Item`.
    pub input_benefits: Vec<InputBenefit>,
}

/// `Values/CraftableItem/CraftingCosts/Item`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CraftableCost {
    /// `Product`.
    pub product: Option<String>,
    /// `Amount`.
    pub amount: Option<String>,
}

/// `Values/TradeShipUpgrade`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TradeShipUpgrade {
    /// `ActiveTradePriceInPercent` as displayed by the GUI: XML value minus
    /// 100 (`-15` for an XML value of `85`).  The legacy saver wrote this
    /// nested; the port writes the scalar leaf.
    pub active_trade_price_in_percent: Option<String>,
    /// `LoadingSpeedUpgrade/Value` (percent).
    pub loading_speed: Option<String>,
}

/// `Values/VehicleUpgrade` item-side fields.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct VehicleUpgradeFields {
    /// `MaintainanceUpgrade/Value` (source spelling `Maintainance`).
    pub maintainance: Option<String>,
    /// `IgnoreDamageFactorUpgrade/Value`.
    pub ignore_damage_factor: Option<String>,
    /// `IgnoreWeightFactorUpgrade/Value`.
    pub ignore_weight_factor: Option<String>,
    /// `ForwardSpeedUpgrade/Value`.
    pub forward_speed: Option<String>,
}

/// `Values/AttackerUpgrade` item-side fields.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct AttackerUpgradeFields {
    /// `UseProjectile == "111134"` (the flame-thrower checkbox).  Other
    /// projectile values are preserved untouched.
    pub flamethrower: bool,
    /// `DamageFactor/Building/Factor`.
    pub damage_building: Option<String>,
    /// `DamageFactor/SailShip/Factor`.
    pub damage_sail_ship: Option<String>,
    /// `DamageFactor/SteamShip/Factor` (legacy saver wrote `DamageSteamShip`).
    pub damage_steam_ship: Option<String>,
    /// `AccuracyUpgrade/Value`.
    pub accuracy: Option<String>,
    /// `AttackRangeUpgrade/Value`.
    pub attack_range: Option<String>,
    /// `LineOfSightRangeUpgrade/Value`.
    pub line_of_sight_range: Option<String>,
    /// `BaseDamageUpgrade/Value`.
    pub base_damage: Option<String>,
}

/// `Values/AttackableUpgrade` item-side fields.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct AttackableUpgradeFields {
    /// `SelfHealPausedTimeIfAttackedUpgrade` present (the "Active Healing"
    /// checkbox; save writes `Value=-100`, `Percental=1`).
    pub active_healing: bool,
    /// `MaxHitpointsUpgrade/Value`.
    pub max_hitpoints: Option<String>,
    /// `SelfHealUpgrade/Value`.
    pub self_heal: Option<String>,
    /// `DamageReceiveFactor/Normal/Factor`.
    pub resist_ships: Option<String>,
    /// `DamageReceiveFactor/Torpedo/Factor`.
    pub resist_torpedo: Option<String>,
    /// `DamageReceiveFactor/Cannon/Factor`.
    pub resist_cannon: Option<String>,
    /// `DamageReceiveFactor/BigBertha/Factor`.
    pub resist_big_bertha: Option<String>,
}

/// `Values/BuildingUpgrade` item-side fields.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct BuildingUpgradeFields {
    /// `MaintenanceUpgrade/Value`.
    pub maintenance: Option<String>,
    /// `ResolverUnitCountUpgrade/Value` (no `Percental`).
    pub resolver_unit_count: Option<String>,
    /// `ResolverUnitDecreaseUpgrade/Value`.
    pub resolver_unit_decrease: Option<String>,
    /// `ReplacingWorkforce` GUID.
    pub replacing_workforce: Option<String>,
    /// `WorkforceAmountUpgrade/Value`.
    pub workforce_amount: Option<String>,
    /// `PublicServiceFullSatisfactionDistance/Value`.
    pub public_service_full_satisfaction_distance: Option<String>,
    /// `PublicServiceNoSatisfactionDistance/Value` (loaded separately; the
    /// legacy saver wrote the full-satisfaction value here).
    pub public_service_no_satisfaction_distance: Option<String>,
}

/// `Values/RepairCraneUpgrade`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RepairCraneUpgrade {
    /// `HealRadiusUpgrade/Value`.
    pub heal_radius: Option<String>,
    /// `HealPerMinuteUpgrade/Value`.
    pub heal_per_minute: Option<String>,
    /// `HealBuildingsPerMinuteUpgrade/Value` (legacy save mirrored
    /// `heal_per_minute`; the port loads it separately and mirrors only a
    /// changed `heal_per_minute`).
    pub heal_buildings_per_minute: Option<String>,
}

/// `Values/IncidentInfluencerUpgrade` (item editor's `$INFLUENCER` array).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct IncidentInfluencerUpgrade {
    /// `RiotInfluenceUpgrade/Value` (display value; legacy load scales ×10
    /// when `Percental != 1`).
    pub riot: Option<String>,
    /// `FireInfluenceUpgrade/Value`.
    pub fire: Option<String>,
    /// `IllnessInfluenceUpgrade/Value`.
    pub illness: Option<String>,
    /// `SpecialUnitHappinessThresholdUpgrade/Value` (not scaled).
    pub special_unit_happiness_threshold: Option<String>,
}

/// `Values/IncidentInfectableUpgrade` (item editor's `$INCREASER` array).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct IncidentInfectableUpgrade {
    /// `IncidentRiotIncreaseUpgrade/Value` (display value; scaled ×10 on load
    /// when `Percental != 1`).
    pub riot: Option<String>,
    /// `IncidentFireIncreaseUpgrade/Value`.
    pub fire: Option<String>,
    /// `IncidentIllnessIncreaseUpgrade/Value`.
    pub illness: Option<String>,
    /// `IncidentArcticIllnessIncreaseUpgrade/Value`.
    pub arctic_illness: Option<String>,
    /// `IncidentExplosionIncreaseUpgrade/Value`.
    pub explosion: Option<String>,
}

/// `Values/KontorUpgrade` booleans.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct KontorUpgrade {
    /// `HappinessIgnoresMorale`.
    pub happiness_ignores_morale: bool,
    /// `BlockBuyShare`.
    pub block_buy_share: bool,
    /// `BlockHostileTakeover`.
    pub block_hostile_takeover: bool,
}

/// One entry of `RewardPool/ItemsPool` (the passive-trade pool asset).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RewardPoolItem {
    /// `ItemLink` GUID.
    pub item_link: Option<String>,
    /// `MinAmount`.
    pub min_amount: Option<String>,
    /// `MaxAmount`.
    pub max_amount: Option<String>,
    /// `Weight`.
    pub weight: Option<String>,
}

/// `Values/PassiveTradeGoodGenUpgrade` plus the referenced `RewardPool`
/// contents when loaded with [`ItemEditor::load_with_pools`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PassiveTradeGen {
    /// `GenProbability`.
    pub probability: Option<String>,
    /// `GenPool` GUID.
    pub gen_pool: Option<String>,
    /// `RewardPool/ItemsPool/Item` entries (empty unless loaded with a pool
    /// lookup or filled by the GUI).
    pub pool_items: Vec<RewardPoolItem>,
}

/// `Item`/`Vehicle` editor `ItemEffect` section.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ItemEffectFields {
    /// `EffectTargets/Item/GUID` values in document order.
    pub targets: Vec<String>,
}

/// Full typed item editor model.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ItemModel {
    /// Assembly GUID (`Values/Standard/GUID`).
    pub guid: String,
    /// Template name (`Asset/Template`).
    pub template: String,
    /// `Standard`.
    pub standard: StandardFields,
    /// `Values/Item`.
    pub item: ItemFields,
    /// `Values/ItemAction` (saved only for `ItemSpecialAction`).
    pub item_action: ItemActionFields,
    /// `Values/DivingBellUpgrade`.
    pub diving_bell: DivingBellUpgrade,
    /// `Values/FactoryUpgrade`.
    pub factory: FactoryUpgrade,
    /// `Values/ItemEffect`.
    pub item_effect: ItemEffectFields,
    /// `Values/ExpeditionAttribute`.
    pub expedition: ExpeditionFields,
    /// `Values/ResidenceUpgrade`.
    pub residence: ResidenceUpgrade,
    /// `Values/PopulationUpgrade`.
    pub population: PopulationUpgrade,
    /// `Values/CraftableItem/CraftingCosts/Item`.
    pub crafting_costs: Vec<CraftableCost>,
    /// `Values/TradeShipUpgrade`.
    pub trade_ship: TradeShipUpgrade,
    /// `Values/VehicleUpgrade`.
    pub vehicle: VehicleUpgradeFields,
    /// `Values/AttackerUpgrade`.
    pub attacker: AttackerUpgradeFields,
    /// `Values/AttackableUpgrade`.
    pub attackable: AttackableUpgradeFields,
    /// `Values/BuildingUpgrade`.
    pub building: BuildingUpgradeFields,
    /// `Values/ModuleOwnerUpgrade/ModuleLimitPercent`.
    pub module_limit_percent: Option<String>,
    /// `Values/InfluenceSourceUpgrade/InfluenceAmounUpgrade/Value` (real
    /// schema spells it `InfluenceAmounUpgrade`).
    pub influence_amount: Option<String>,
    /// `Values/PowerplantUpgrade/IndustrializationRangeUpgrade/Value`.
    pub powerplant_industrialization_range: Option<String>,
    /// `Values/CultureUpgrade/AttractivenessUpgrade/Value` (no `Percental`).
    pub attractiveness: Option<String>,
    /// `Values/VisitorHarborUpgrade/SpawnProbabilityFactor/Value`.
    pub visitor_harbor_spawn_probability: Option<String>,
    /// `Values/KontorUpgrade`.
    pub kontor: KontorUpgrade,
    /// `Values/RepairCraneUpgrade`.
    pub repair_crane: RepairCraneUpgrade,
    /// `Values/IndustrializableUpgrade/ProvideIndustrialization` (`1`/`0`).
    pub provide_industrialization: bool,
    /// `Values/ItemContainerUpgrade/SocketCountUpgrade/Value == 1`.
    pub socket_count_upgrade: bool,
    /// `Values/HeaterUpgrade/HeatRangeUpgrade/Value`.
    pub heater_range: Option<String>,
    /// `Values/IrrigationUpgrade/PipeCapacityUpgrade/Value` (no `Percental`).
    pub irrigation_pipe_capacity: Option<String>,
    /// `Values/PierUpgrade/PierSpeedUpgrade/Value`.
    pub pier_speed: Option<String>,
    /// `Values/ShipyardUpgrade/AddAssemblyOptions/Item/NewOption` values in
    /// order (the GUI exposes the first four, 49785–49804/57115–57127).
    pub shipyard_assembly_options: Vec<String>,
    /// `Values/PassiveTradeGoodGenUpgrade`.
    pub passive_trade: Option<PassiveTradeGen>,
    /// `Values/IncidentInfluencerUpgrade`.
    pub incident_influencer: IncidentInfluencerUpgrade,
    /// `Values/IncidentInfectableUpgrade`.
    pub incident_infectable: IncidentInfectableUpgrade,
    /// Origin list rows (save-side companion ModOps; populated from the
    /// `_lAllSources` cache by the caller, not stored in the asset).
    pub origins: Vec<OriginRow>,
    /// `$CNATETRELAWNEY` — add this craftable item to the Trelawney crafter
    /// (list 77) on save.
    pub nate_trelawney: bool,
    /// `$CNATEARCTIC` — add this craftable item to the Arctic crafter
    /// (list 117422) on save.
    pub nate_arctic: bool,
    /// `$FLAGCRAFTABLE` override; when `None` it is derived from
    /// `crafting_costs.is_empty()` as the original does (57054–57055).
    pub craftable_flag: Option<bool>,
}

impl ItemModel {
    /// Empty model with AutoIt `ZEROITEM($ALL)` defaults for a brand new item
    /// (`all = true`): `Allocation=Guildhouse`, `ItemType=Specialist`,
    /// `MaxStackSize=1`, `Rarity=Common` (52718–52880).
    pub fn new_item(template: &str, guid: &str, all: bool) -> Self {
        let mut model = Self {
            guid: guid.to_string(),
            template: template.to_string(),
            ..Self::default()
        };
        if all {
            model.item.allocation = Some("Guildhouse".to_string());
            model.item.item_type = Some("Specialist".to_string());
            model.item.max_stack_size = Some("1".to_string());
            model.item.rarity = Some("Common".to_string());
        }
        model
    }

    /// Whether the model's crafting list makes the item craftable
    /// (`$FLAGCRAFTABLE`, 57053–57055).
    pub fn is_craftable(&self) -> bool {
        self.craftable_flag
            .unwrap_or(!self.crafting_costs.is_empty())
    }
}
