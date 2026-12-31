//! Reading an item (`LOADITEMXML_INTERNAL`, 49437). Empty elements count as
//! missing.

use modtool_core::asset_xml::NodeId;
use modtool_core::autoit::number_text;

use super::*;

/// The `<Values>` of an item.
struct Values<'a>(&'a Document);

impl Values<'_> {
    fn text(&self, path: &str) -> Option<String> {
        filled(self.0.value(&format!("Asset/Values/{path}")))
    }

    /// The `Value` of an upgrade.
    fn upgrade(&self, path: &str) -> Option<String> {
        self.text(&format!("{path}/Value"))
    }

    fn flag(&self, path: &str) -> bool {
        self.text(path).is_some_and(|value| autoit_int(&value) != 0)
    }

    /// 49989: points are shown as percent (times 10).
    fn percent(&self, path: &str) -> Option<String> {
        let value = self.upgrade(path)?;
        let factor = match self.text(&format!("{path}/Percental")).as_deref() {
            Some("1") => 1.0,
            _ => 10.0,
        };
        Some(number_text(value.parse::<f64>().ok()? * factor))
    }

    /// The entries of a list; `read` gets a function that reads one value of
    /// an entry. Entries without any value are left out.
    fn list<T: Default + PartialEq>(
        &self,
        path: &str,
        read: impl Fn(&dyn Fn(&str) -> Option<String>) -> T,
    ) -> Vec<T> {
        let entry = |item: NodeId| {
            read(&|name| {
                let node = self.0.child(item, name)?;
                filled(self.0.text_content(node).map(Into::into))
            })
        };
        let items = self.0.select(&format!("Asset/Values/{path}/Item"));
        let entries = items.into_iter().map(entry);
        entries.filter(|entry| *entry != T::default()).collect()
    }
}

fn filled(text: Option<String>) -> Option<String> {
    let text = text?.trim().to_owned();
    (!text.is_empty()).then_some(text)
}

/// `SECTOMIN($MS / 1000)` (69385): `m:ss`, nothing for 0.
fn minutes(milliseconds: &str) -> Option<String> {
    let seconds = autoit_int(milliseconds) / 1000;
    (seconds > 0).then(|| format!("{}:{:02}", seconds / 60, seconds % 60))
}

impl ItemModel {
    /// The item in `document`, an `<Asset>` of its own. `None` when it has no
    /// GUID or template. The origins and the goods of the harbour activity are
    /// in other assets.
    pub fn read(document: &Document) -> Option<Self> {
        let values = Values(document);
        let text = |path: &str| values.text(path);
        let upgrade = |path: &str| values.upgrade(path);
        let percent = |path: &str| values.percent(path);
        let flag = |path: &str| values.flag(path);
        let template = filled(document.value("Asset/Template"))?;
        let weight = |path: &str| text(&format!("DivingBellUpgrade/{path}/AdditionalWeight"));
        let influencer =
            |index: usize| format!("IncidentInfluencerUpgrade/{}", INFLUENCER_NAMES[index]);
        let increaser = |index: usize| {
            percent(&format!(
                "IncidentInfectableUpgrade/{}",
                INCREASER_NAMES[index]
            ))
        };
        Some(Self {
            guid: text("Standard/GUID")?,
            standard: StandardFields {
                name: text("Standard/Name"),
                icon_filename: text("Standard/IconFilename"),
                info_description: text("Standard/InfoDescription"),
            },
            item: ItemFields {
                // The original shows and saves 50, 100000 and "Specialist" for items without
                // these values.
                max_stack_size: text("Item/MaxStackSize").or_else(|| Some("1".to_owned())),
                rarity: text("Item/Rarity").or_else(|| {
                    // The original shows "Common" for all of them.
                    let of_template = match template.trim() {
                        "QuestItem" | "QuestItemMagistrate" | "ItemWithUI" => "Quest",
                        "FluffItem" => "Narrative",
                        _ => "Common",
                    };
                    Some(of_template.to_owned())
                }),
                item_type: text("Item/ItemType").or_else(|| {
                    let of_template = match template.trim() {
                        "ShipSpecialist" => "Specialist",
                        "CultureItem" => "Animal",
                        "FluffItem" | "ItemWithUI" | "QuestItem" | "QuestItemMagistrate" => "None",
                        _ => "Normal",
                    };
                    Some(of_template.to_owned())
                }),
                allocation: text("Item/Allocation")
                    .or_else(|| default_allocation_for_template(&template).map(str::to_owned)),
                trade_price: text("Item/TradePrice").or_else(|| Some("100".to_owned())),
            },
            item_action: ItemActionFields {
                active_buff: text("ItemAction/ActiveBuff"),
                item_action: text("ItemAction/ItemAction"),
                action_target: text("ItemAction/ActionTarget"),
                action_scope: text("ItemAction/ActionScope"),
                is_destroyed_after_cooldown: flag("ItemAction/IsDestroyedAfterCooldown"),
                can_end_item_action: flag("ItemAction/CanEndItemAction"),
                stop_movement_on_interaction: flag("ItemAction/StopMovementOnInteraction"),
                charges: text("ItemAction/Charges"),
                action_duration: text("ItemAction/ActionDuration")
                    .and_then(|value| minutes(&value)),
                action_cooldown: text("ItemAction/ActionCooldown")
                    .and_then(|value| minutes(&value)),
                action_distance: text("ItemAction/ActionDistance"),
            },
            diving_bell: DivingBellUpgrade {
                rarity_uncommon: weight("RarityWeightUpgrade/Uncommon"),
                rarity_rare: weight("RarityWeightUpgrade/Rare"),
                rarity_epic: weight("RarityWeightUpgrade/Epic"),
                rarity_legendary: weight("RarityWeightUpgrade/Legendary"),
                allocation_guild_house: weight("AllocationWeightUpgrade/GuildHouse"),
                allocation_town_hall: weight("AllocationWeightUpgrade/TownHall"),
                allocation_harbor_office: weight("AllocationWeightUpgrade/HarborOffice"),
                allocation_ship: weight("AllocationWeightUpgrade/Ship"),
                allocation_sail_ship: weight("AllocationWeightUpgrade/SailShip"),
                allocation_steam_ship: weight("AllocationWeightUpgrade/SteamShip"),
                allocation_warship: weight("AllocationWeightUpgrade/Warship"),
                allocation_tradeship: weight("AllocationWeightUpgrade/Tradeship"),
                allocation_museum: weight("AllocationWeightUpgrade/Museum"),
                allocation_zoo: weight("AllocationWeightUpgrade/Zoo"),
                scrap_amount_level: upgrade("DivingBellUpgrade/ScrapAmountLevelUpgrade"),
            },
            factory: FactoryUpgrade {
                productivity: upgrade("FactoryUpgrade/ProductivityUpgrade"),
                replace_inputs: values.list("FactoryUpgrade/ReplaceInputs", |get| ReplaceInput {
                    old_input: get("OldInput"),
                    new_input: get("NewInput"),
                }),
                input_amounts: values.list("FactoryUpgrade/InputAmountUpgrade", |get| {
                    InputAmount {
                        product: get("Product"),
                        amount: get("Amount"),
                    }
                }),
                additional_outputs: values.list("FactoryUpgrade/AdditionalOutput", |get| {
                    AdditionalOutput {
                        product: get("Product"),
                        force_same_as_factory_output: get("ForceProductSameAsFactoryOutput")
                            .is_some_and(|force| force != "0"),
                        additional_output_cycle: get("AdditionalOutputCycle"),
                        amount: get("Amount"),
                    }
                }),
                needed_area_percent: upgrade("FactoryUpgrade/NeededAreaPercentUpgrade"),
                added_fertility: text("FactoryUpgrade/AddedFertility"),
            },
            item_effect: ItemEffectFields {
                targets: values.list("ItemEffect/EffectTargets", |get| {
                    get("GUID").unwrap_or_default()
                }),
            },
            expedition: ExpeditionFields {
                base_morale: text("ExpeditionAttribute/BaseMorale"),
                attributes: values.list("ExpeditionAttribute/ExpeditionAttributes", |get| {
                    ExpeditionAttribute {
                        attribute: get("Attribute"),
                        amount: get("Amount"),
                    }
                }),
            },
            residence: ResidenceUpgrade {
                additional_happiness: text("ResidenceUpgrade/AdditionalHappiness"),
                workforce_modifier_in_percent: text("ResidenceUpgrade/WorkforceModifierInPercent"),
                tax_modifier_in_percent: text("ResidenceUpgrade/TaxModifierInPercent"),
                need_provides: values.list("ResidenceUpgrade/NeedProvideNeedUpgrade", |get| {
                    NeedProvideNeed {
                        provided_need: get("ProvidedNeed"),
                        substitute_need: get("SubstituteNeed"),
                    }
                }),
                good_consumptions: values.list("ResidenceUpgrade/GoodConsumptionUpgrade", |get| {
                    GoodConsumption {
                        provided_need: get("ProvidedNeed"),
                        amount_in_percent: get("AmountInPercent"),
                    }
                }),
            },
            population: PopulationUpgrade {
                residents_upgrade: upgrade("PopulationUpgrade/ResidentsUpgrade"),
                stress_upgrade: upgrade("PopulationUpgrade/StressUpgrade"),
                input_benefits: values.list("PopulationUpgrade/InputBenefitModifier", |get| {
                    InputBenefit {
                        product: get("Product"),
                        additional_supply: get("AdditionalSupply"),
                        additional_happiness: get("AdditionalHappiness"),
                        additional_money: get("AdditionalMoney"),
                        additional_research: get("AdditionalResearch"),
                    }
                }),
            },
            crafting_costs: values.list("CraftableItem/CraftingCosts", |get| CraftableCost {
                product: get("Product"),
                amount: get("Amount"),
            }),
            trade_ship: TradeShipUpgrade {
                active_trade_price_in_percent: text("TradeShipUpgrade/ActiveTradePriceInPercent")
                    .and_then(|value| value.parse::<f64>().ok())
                    .map(|value| number_text(value - 100.0)),
                loading_speed: upgrade("TradeShipUpgrade/LoadingSpeedUpgrade"),
            },
            vehicle: VehicleUpgradeFields {
                maintainance: upgrade("VehicleUpgrade/MaintainanceUpgrade"),
                ignore_damage_factor: upgrade("VehicleUpgrade/IgnoreDamageFactorUpgrade"),
                ignore_weight_factor: upgrade("VehicleUpgrade/IgnoreWeightFactorUpgrade"),
                forward_speed: upgrade("VehicleUpgrade/ForwardSpeedUpgrade"),
            },
            attacker: AttackerUpgradeFields {
                flamethrower: text("AttackerUpgrade/UseProjectile").as_deref()
                    == Some(FLAMETHROWER),
                damage_building: text("AttackerUpgrade/DamageFactor/Building/Factor"),
                damage_sail_ship: text("AttackerUpgrade/DamageFactor/SailShip/Factor"),
                damage_steam_ship: text("AttackerUpgrade/DamageFactor/SteamShip/Factor"),
                accuracy: upgrade("AttackerUpgrade/AccuracyUpgrade"),
                attack_range: upgrade("AttackerUpgrade/AttackRangeUpgrade"),
                line_of_sight_range: upgrade("AttackerUpgrade/LineOfSightRangeUpgrade"),
                base_damage: upgrade("AttackerUpgrade/BaseDamageUpgrade"),
            },
            attackable: AttackableUpgradeFields {
                active_healing: upgrade("AttackableUpgrade/SelfHealPausedTimeIfAttackedUpgrade")
                    .is_some(),
                max_hitpoints: upgrade("AttackableUpgrade/MaxHitpointsUpgrade"),
                self_heal: upgrade("AttackableUpgrade/SelfHealUpgrade"),
                resist_ships: text("AttackableUpgrade/DamageReceiveFactor/Normal/Factor"),
                resist_torpedo: text("AttackableUpgrade/DamageReceiveFactor/Torpedo/Factor"),
                resist_cannon: text("AttackableUpgrade/DamageReceiveFactor/Cannon/Factor"),
                resist_big_bertha: text("AttackableUpgrade/DamageReceiveFactor/BigBertha/Factor"),
            },
            building: BuildingUpgradeFields {
                maintenance: upgrade("BuildingUpgrade/MaintenanceUpgrade"),
                resolver_unit_count: upgrade("BuildingUpgrade/ResolverUnitCountUpgrade"),
                resolver_unit_decrease: upgrade("BuildingUpgrade/ResolverUnitDecreaseUpgrade"),
                replacing_workforce: text("BuildingUpgrade/ReplacingWorkforce"),
                workforce_amount: upgrade("BuildingUpgrade/WorkforceAmountUpgrade"),
                public_service_full_satisfaction_distance: upgrade(
                    "BuildingUpgrade/PublicServiceFullSatisfactionDistance",
                ),
                public_service_no_satisfaction_distance: upgrade(
                    "BuildingUpgrade/PublicServiceNoSatisfactionDistance",
                ),
            },
            module_limit_percent: text("ModuleOwnerUpgrade/ModuleLimitPercent"),
            influence_amount: upgrade("InfluenceSourceUpgrade/InfluenceAmounUpgrade"),
            powerplant_industrialization_range: upgrade(
                "PowerplantUpgrade/IndustrializationRangeUpgrade",
            ),
            attractiveness: upgrade("CultureUpgrade/AttractivenessUpgrade"),
            visitor_harbor_spawn_probability: upgrade(
                "VisitorHarborUpgrade/SpawnProbabilityFactor",
            ),
            kontor: KontorUpgrade {
                happiness_ignores_morale: flag("KontorUpgrade/HappinessIgnoresMorale"),
                block_buy_share: flag("KontorUpgrade/BlockBuyShare"),
                block_hostile_takeover: flag("KontorUpgrade/BlockHostileTakeover"),
            },
            repair_crane: RepairCraneUpgrade {
                heal_radius: upgrade("RepairCraneUpgrade/HealRadiusUpgrade"),
                heal_per_minute: upgrade("RepairCraneUpgrade/HealPerMinuteUpgrade"),
                heal_buildings_per_minute: upgrade(
                    "RepairCraneUpgrade/HealBuildingsPerMinuteUpgrade",
                ),
            },
            provide_industrialization: flag("IndustrializableUpgrade/ProvideIndustrialization"),
            socket_count_upgrade: upgrade("ItemContainerUpgrade/SocketCountUpgrade").as_deref()
                == Some("1"),
            heater_range: upgrade("HeaterUpgrade/HeatRangeUpgrade"),
            irrigation_pipe_capacity: upgrade("IrrigationUpgrade/PipeCapacityUpgrade"),
            pier_speed: upgrade("PierUpgrade/PierSpeedUpgrade"),
            shipyard_assembly_options: values.list("ShipyardUpgrade/AddAssemblyOptions", |get| {
                get("NewOption").unwrap_or_default()
            }),
            passive_trade: PassiveTradeGen {
                probability: text("PassiveTradeGoodGenUpgrade/GenProbability"),
                gen_pool: text("PassiveTradeGoodGenUpgrade/GenPool"),
                pool_items: Vec::new(),
            },
            // The last one is no percentage (57096).
            incident_influencer: IncidentInfluencerUpgrade {
                riot: percent(&influencer(0)),
                fire: percent(&influencer(1)),
                illness: percent(&influencer(2)),
                special_unit_happiness_threshold: upgrade(&influencer(3)),
            },
            incident_infectable: IncidentInfectableUpgrade {
                riot: increaser(0),
                fire: increaser(1),
                illness: increaser(2),
                arctic_illness: increaser(3),
                explosion: increaser(4),
            },
            origins: Vec::new(),
            nate_trelawney: false,
            nate_arctic: false,
            template,
        })
    }
}

/// The goods in the pool of a harbour activity (49732).
pub fn read_reward_pool_items(pool: &Document) -> Vec<RewardPoolItem> {
    Values(pool).list("RewardPool/ItemsPool", |get| RewardPoolItem {
        item_link: get("ItemLink"),
        min_amount: get("MinAmount"),
        max_amount: get("MaxAmount"),
        weight: get("Weight"),
    })
}
