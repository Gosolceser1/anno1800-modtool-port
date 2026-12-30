//! Loading an item.

use super::*;

/// Editor wrapper holding the current model and its frozen load baseline.
#[derive(Debug, Clone)]
pub struct ItemEditor {
    /// Mutable editor state (exposed for the GUI).
    pub model: ItemModel,
    /// State captured at load time (or empty for a new object).
    pub baseline: ItemModel,
    /// Whether this editor was created for a new object rather than loaded.
    pub is_new: bool,
}

impl ItemEditor {
    /// Start a new item editor (`ZEROITEM($ALL=1)`); `guid` is the freshly
    /// allocated GUID and `template` the chosen template.
    pub fn new(template: &str, guid: &str) -> Self {
        let model = ItemModel::new_item(template, guid, true);
        Self {
            baseline: ItemModel::default(),
            model,
            is_new: true,
        }
    }

    /// Load an item asset by GUID (no `RewardPool` lookup; `pool_items` stays
    /// empty).
    pub fn load(doc: &Document, guid: &str) -> EditorResult<Self> {
        let asset = find_asset_node(doc, guid)
            .ok_or_else(|| EditorObjectError::AssetNotFound(guid.to_string()))?;
        Self::load_node(doc, asset)
    }

    /// Load an item from an already-located `<Asset>` node.  This avoids the
    /// document-wide GUID search and is the entry point for bulk sweeps.
    pub fn load_node(doc: &Document, asset: NodeId) -> EditorResult<Self> {
        Self::load_impl_node(doc, asset)
    }

    /// Attach the contents of the referenced `RewardPool` after
    /// [`ItemEditor::load`] (the catalog/cache layer resolves
    /// `GenPool -> RewardPool` asset; use [`read_reward_pool_items`] on that
    /// asset).  The items become part of the baseline, so an unchanged save
    /// does not rewrite the pool; editing them produces a companion
    /// `RewardPool` ModOp in [`ItemEditor::save`].
    pub fn attach_passive_pool_items(&mut self, items: Vec<RewardPoolItem>) {
        if let Some(passive) = &mut self.model.passive_trade {
            passive.pool_items = items.clone();
            if let Some(base_passive) = &mut self.baseline.passive_trade {
                base_passive.pool_items = items;
            }
        }
    }

    fn load_impl_node(doc: &Document, asset: NodeId) -> EditorResult<Self> {
        let guid = asset_guid(doc, asset).ok_or_else(|| {
            EditorObjectError::InvalidValue("asset has no Values/Standard/GUID".to_string())
        })?;
        let template = asset_template(doc, asset)
            .ok_or_else(|| EditorObjectError::MissingTemplate(guid.clone()))?;
        let values = values_of(doc, asset).ok_or_else(|| {
            EditorObjectError::InvalidValue(format!("asset {guid} has no <Values>"))
        })?;
        let mut model = ItemModel {
            guid: guid.to_string(),
            template: template.clone(),
            standard: StandardFields::from_values(doc, values),
            item: ItemFields {
                max_stack_size: path_value(doc, values, &["Item", "MaxStackSize"]),
                rarity: path_value(doc, values, &["Item", "Rarity"])
                    .or_else(|| Some("Common".to_string())),
                item_type: path_value(doc, values, &["Item", "ItemType"]),
                allocation: path_value(doc, values, &["Item", "Allocation"])
                    .or_else(|| default_allocation_for_template(&template).map(str::to_string)),
                trade_price: path_value(doc, values, &["Item", "TradePrice"]),
            },
            item_action: ItemActionFields::from_values(doc, values),
            diving_bell: DivingBellUpgrade::from_values(doc, values),
            factory: FactoryUpgrade::from_values(doc, values),
            item_effect: ItemEffectFields {
                targets: read_item_list(
                    doc,
                    values,
                    &["ItemEffect", "EffectTargets"],
                    |doc, item| leaf_value(doc, item, "GUID"),
                ),
            },
            expedition: ExpeditionFields::from_values(doc, values),
            residence: ResidenceUpgrade::from_values(doc, values),
            population: PopulationUpgrade::from_values(doc, values),
            crafting_costs: read_item_list(
                doc,
                values,
                &["CraftableItem", "CraftingCosts"],
                |doc, item| {
                    let product = leaf_value(doc, item, "Product");
                    let amount = leaf_value(doc, item, "Amount");
                    if product.is_none() && amount.is_none() {
                        None
                    } else {
                        Some(CraftableCost { product, amount })
                    }
                },
            ),
            trade_ship: TradeShipUpgrade::from_values(doc, values),
            vehicle: VehicleUpgradeFields::from_values(doc, values),
            attacker: AttackerUpgradeFields::from_values(doc, values),
            attackable: AttackableUpgradeFields::from_values(doc, values),
            building: BuildingUpgradeFields::from_values(doc, values),
            module_limit_percent: path_value(
                doc,
                values,
                &["ModuleOwnerUpgrade", "ModuleLimitPercent"],
            ),
            influence_amount: read_value_with_percental(
                doc,
                values,
                &["InfluenceSourceUpgrade", "InfluenceAmounUpgrade"],
                "Value",
                false,
            ),
            powerplant_industrialization_range: read_value_with_percental(
                doc,
                values,
                &["PowerplantUpgrade", "IndustrializationRangeUpgrade"],
                "Value",
                false,
            ),
            attractiveness: path_value(
                doc,
                values,
                &["CultureUpgrade", "AttractivenessUpgrade", "Value"],
            ),
            visitor_harbor_spawn_probability: read_value_with_percental(
                doc,
                values,
                &["VisitorHarborUpgrade", "SpawnProbabilityFactor"],
                "Value",
                false,
            ),
            kontor: KontorUpgrade::from_values(doc, values),
            repair_crane: RepairCraneUpgrade::from_values(doc, values),
            provide_industrialization: path_value(
                doc,
                values,
                &["IndustrializableUpgrade", "ProvideIndustrialization"],
            )
            .map(|v| autoit_int(&v) != 0)
            .unwrap_or(false),
            socket_count_upgrade: path_value(
                doc,
                values,
                &["ItemContainerUpgrade", "SocketCountUpgrade", "Value"],
            )
            .map(|v| autoit_int(&v) == 1)
            .unwrap_or(false),
            heater_range: read_value_with_percental(
                doc,
                values,
                &["HeaterUpgrade", "HeatRangeUpgrade"],
                "Value",
                false,
            ),
            irrigation_pipe_capacity: path_value(
                doc,
                values,
                &["IrrigationUpgrade", "PipeCapacityUpgrade", "Value"],
            ),
            pier_speed: read_value_with_percental(
                doc,
                values,
                &["PierUpgrade", "PierSpeedUpgrade"],
                "Value",
                false,
            ),
            shipyard_assembly_options: read_item_list(
                doc,
                values,
                &["ShipyardUpgrade", "AddAssemblyOptions"],
                |doc, item| leaf_value(doc, item, "NewOption"),
            ),
            passive_trade: PassiveTradeGen::from_values(doc, values),
            incident_influencer: IncidentInfluencerUpgrade::from_values(doc, values),
            incident_infectable: IncidentInfectableUpgrade::from_values(doc, values),
            origins: Vec::new(),
            nate_trelawney: false,
            nate_arctic: false,
            craftable_flag: None,
        };
        // `XGETMODELSTRING`/`IconFilename` normalisation is not applied: the
        // model keeps the real XML icon/name so an unchanged save is a no-op.
        model.craftable_flag = None;
        Ok(Self {
            baseline: model.clone(),
            model,
            is_new: false,
        })
    }

    /// Save to the asset identified by `model.guid` in `doc` and refresh the
    /// baseline.  A no-op when nothing changed.
    pub fn save(
        &mut self,
        doc: &mut Document,
        options: &ItemSaveOptions,
    ) -> EditorResult<ItemSaveReport> {
        if self.is_new {
            return Err(EditorObjectError::InvalidValue(
                "new item has no asset in the target document; use render_new_asset() and insert it"
                    .to_string(),
            ));
        }
        let asset = find_asset_node(doc, &self.model.guid)
            .ok_or_else(|| EditorObjectError::AssetNotFound(self.model.guid.clone()))?;
        self.save_node(doc, asset, options)
    }

    /// Save to a specific `<Asset>` node (bulk sweeps / already-located node).
    pub fn save_node(
        &mut self,
        doc: &mut Document,
        asset: NodeId,
        options: &ItemSaveOptions,
    ) -> EditorResult<ItemSaveReport> {
        if self.is_new {
            return Err(EditorObjectError::InvalidValue(
                "new item has no asset in the target document; use render_new_asset() and insert it"
                    .to_string(),
            ));
        }
        let values = values_of(doc, asset).ok_or_else(|| {
            EditorObjectError::InvalidValue(format!("asset {} has no <Values>", self.model.guid))
        })?;
        let dirty = self.model != self.baseline;
        let snapshot = self.model.clone();
        let mut working = self.model.clone();
        let mut report = apply_item(
            doc,
            asset,
            values,
            &snapshot,
            &self.baseline,
            options,
            &mut working,
        )?;
        self.model = working;
        self.baseline = self.model.clone();
        report.changed = dirty;
        Ok(report)
    }
}

impl PassiveTradeGen {
    pub(super) fn from_values(doc: &Document, values: NodeId) -> Option<Self> {
        let section = doc.child(values, "PassiveTradeGoodGenUpgrade")?;
        Some(Self {
            probability: leaf_value(doc, section, "GenProbability"),
            gen_pool: leaf_value(doc, section, "GenPool"),
            pool_items: Vec::new(),
        })
    }
}

impl ResidenceUpgrade {
    pub(super) fn from_values(doc: &Document, values: NodeId) -> Self {
        let mut out = Self::default();
        let Some(section) = doc.child(values, "ResidenceUpgrade") else {
            return out;
        };
        out.additional_happiness = leaf_value(doc, section, "AdditionalHappiness");
        out.workforce_modifier_in_percent = leaf_value(doc, section, "WorkforceModifierInPercent");
        out.tax_modifier_in_percent = leaf_value(doc, section, "TaxModifierInPercent");
        out.need_provides = read_item_list(
            doc,
            values,
            &["ResidenceUpgrade", "NeedProvideNeedUpgrade"],
            |doc, item| {
                let provided = leaf_value(doc, item, "ProvidedNeed");
                let substitute = leaf_value(doc, item, "SubstituteNeed");
                if provided.is_none() && substitute.is_none() {
                    None
                } else {
                    Some(NeedProvideNeed {
                        provided_need: provided,
                        substitute_need: substitute,
                    })
                }
            },
        );
        out.good_consumptions = read_item_list(
            doc,
            values,
            &["ResidenceUpgrade", "GoodConsumptionUpgrade"],
            |doc, item| {
                let need = leaf_value(doc, item, "ProvidedNeed");
                let percent = leaf_value(doc, item, "AmountInPercent");
                if need.is_none() && percent.is_none() {
                    None
                } else {
                    Some(GoodConsumption {
                        provided_need: need,
                        amount_in_percent: percent,
                    })
                }
            },
        );
        out
    }
}

impl PopulationUpgrade {
    pub(super) fn from_values(doc: &Document, values: NodeId) -> Self {
        let mut out = Self::default();
        let Some(section) = doc.child(values, "PopulationUpgrade") else {
            return out;
        };
        out.residents_upgrade = leaf_value(
            doc,
            doc.child(section, "ResidentsUpgrade").unwrap_or(section),
            "Value",
        );
        out.stress_upgrade = leaf_value(
            doc,
            doc.child(section, "StressUpgrade").unwrap_or(section),
            "Value",
        );
        out.input_benefits = read_item_list(
            doc,
            values,
            &["PopulationUpgrade", "InputBenefitModifier"],
            |doc, item| {
                let entry = InputBenefit {
                    product: leaf_value(doc, item, "Product"),
                    additional_supply: leaf_value(doc, item, "AdditionalSupply"),
                    additional_happiness: leaf_value(doc, item, "AdditionalHappiness"),
                    additional_money: leaf_value(doc, item, "AdditionalMoney"),
                    additional_research: leaf_value(doc, item, "AdditionalResearch"),
                };
                if entry.product.is_none()
                    && entry.additional_supply.is_none()
                    && entry.additional_happiness.is_none()
                    && entry.additional_money.is_none()
                    && entry.additional_research.is_none()
                {
                    None
                } else {
                    Some(entry)
                }
            },
        );
        out
    }
}

impl FactoryUpgrade {
    pub(super) fn from_values(doc: &Document, values: NodeId) -> Self {
        let mut out = Self::default();
        let Some(section) = doc.child(values, "FactoryUpgrade") else {
            return out;
        };
        out.productivity = read_value_with_percental(
            doc,
            values,
            &["FactoryUpgrade", "ProductivityUpgrade"],
            "Value",
            false,
        );
        out.needed_area_percent = path_value(
            doc,
            values,
            &["FactoryUpgrade", "NeededAreaPercentUpgrade", "Value"],
        );
        out.added_fertility = leaf_value(doc, section, "AddedFertility");
        out.replace_inputs = read_item_list(
            doc,
            values,
            &["FactoryUpgrade", "ReplaceInputs"],
            |doc, item| {
                let old_input = leaf_value(doc, item, "OldInput");
                let new_input = leaf_value(doc, item, "NewInput");
                if old_input.is_none() && new_input.is_none() {
                    None
                } else {
                    Some(ReplaceInput {
                        old_input,
                        new_input,
                    })
                }
            },
        );
        out.input_amounts = read_item_list(
            doc,
            values,
            &["FactoryUpgrade", "InputAmountUpgrade"],
            |doc, item| {
                let product = leaf_value(doc, item, "Product");
                let amount = leaf_value(doc, item, "Amount");
                if product.is_none() && amount.is_none() {
                    None
                } else {
                    Some(InputAmount { product, amount })
                }
            },
        );
        out.additional_outputs = read_item_list(
            doc,
            values,
            &["FactoryUpgrade", "AdditionalOutput"],
            |doc, item| {
                let product = leaf_value(doc, item, "Product");
                let cycle = leaf_value(doc, item, "AdditionalOutputCycle");
                let amount = leaf_value(doc, item, "Amount");
                let force = leaf_value(doc, item, "ForceProductSameAsFactoryOutput").is_some();
                if product.is_none() && cycle.is_none() && amount.is_none() && !force {
                    None
                } else {
                    Some(AdditionalOutput {
                        product,
                        force_same_as_factory_output: force,
                        additional_output_cycle: cycle,
                        amount,
                    })
                }
            },
        );
        out
    }
}

impl TradeShipUpgrade {
    pub(super) fn from_values(doc: &Document, values: NodeId) -> Self {
        let mut out = Self::default();
        let Some(section) = doc.child(values, "TradeShipUpgrade") else {
            return out;
        };
        out.active_trade_price_in_percent = leaf_value(doc, section, "ActiveTradePriceInPercent")
            .and_then(|raw| autoit_number(&raw).map(|number| format_autoit_number(number - 100.0)));
        out.loading_speed = read_value_with_percental(
            doc,
            values,
            &["TradeShipUpgrade", "LoadingSpeedUpgrade"],
            "Value",
            false,
        );
        out
    }
}

impl VehicleUpgradeFields {
    pub(super) fn from_values(doc: &Document, values: NodeId) -> Self {
        Self {
            maintainance: read_value_with_percental(
                doc,
                values,
                &["VehicleUpgrade", "MaintainanceUpgrade"],
                "Value",
                false,
            ),
            ignore_damage_factor: read_value_with_percental(
                doc,
                values,
                &["VehicleUpgrade", "IgnoreDamageFactorUpgrade"],
                "Value",
                false,
            ),
            ignore_weight_factor: read_value_with_percental(
                doc,
                values,
                &["VehicleUpgrade", "IgnoreWeightFactorUpgrade"],
                "Value",
                false,
            ),
            forward_speed: read_value_with_percental(
                doc,
                values,
                &["VehicleUpgrade", "ForwardSpeedUpgrade"],
                "Value",
                false,
            ),
        }
    }
}

impl AttackerUpgradeFields {
    pub(super) fn from_values(doc: &Document, values: NodeId) -> Self {
        let mut out = Self::default();
        let Some(section) = doc.child(values, "AttackerUpgrade") else {
            return out;
        };
        out.flamethrower = leaf_value(doc, section, "UseProjectile")
            .map(|value| value == "111134")
            .unwrap_or(false);
        out.damage_building = path_value(
            doc,
            values,
            &["AttackerUpgrade", "DamageFactor", "Building", "Factor"],
        );
        out.damage_sail_ship = path_value(
            doc,
            values,
            &["AttackerUpgrade", "DamageFactor", "SailShip", "Factor"],
        );
        out.damage_steam_ship = path_value(
            doc,
            values,
            &["AttackerUpgrade", "DamageFactor", "SteamShip", "Factor"],
        );
        out.accuracy = read_value_with_percental(
            doc,
            values,
            &["AttackerUpgrade", "AccuracyUpgrade"],
            "Value",
            false,
        );
        out.attack_range = read_value_with_percental(
            doc,
            values,
            &["AttackerUpgrade", "AttackRangeUpgrade"],
            "Value",
            false,
        );
        out.line_of_sight_range = read_value_with_percental(
            doc,
            values,
            &["AttackerUpgrade", "LineOfSightRangeUpgrade"],
            "Value",
            false,
        );
        out.base_damage = read_value_with_percental(
            doc,
            values,
            &["AttackerUpgrade", "BaseDamageUpgrade"],
            "Value",
            false,
        );
        out
    }
}

impl AttackableUpgradeFields {
    pub(super) fn from_values(doc: &Document, values: NodeId) -> Self {
        let mut out = Self::default();
        let Some(section) = doc.child(values, "AttackableUpgrade") else {
            return out;
        };
        out.active_healing = walk_path(
            doc,
            section,
            &["SelfHealPausedTimeIfAttackedUpgrade", "Value"],
        )
        .and_then(|node| doc.text_content(node))
        .map(|value| !value.trim().is_empty())
        .unwrap_or(false);
        out.max_hitpoints = path_value(
            doc,
            values,
            &["AttackableUpgrade", "MaxHitpointsUpgrade", "Value"],
        );
        out.self_heal = read_value_with_percental(
            doc,
            values,
            &["AttackableUpgrade", "SelfHealUpgrade"],
            "Value",
            false,
        );
        out.resist_ships = path_value(
            doc,
            values,
            &[
                "AttackableUpgrade",
                "DamageReceiveFactor",
                "Normal",
                "Factor",
            ],
        );
        out.resist_torpedo = path_value(
            doc,
            values,
            &[
                "AttackableUpgrade",
                "DamageReceiveFactor",
                "Torpedo",
                "Factor",
            ],
        );
        out.resist_cannon = path_value(
            doc,
            values,
            &[
                "AttackableUpgrade",
                "DamageReceiveFactor",
                "Cannon",
                "Factor",
            ],
        );
        out.resist_big_bertha = path_value(
            doc,
            values,
            &[
                "AttackableUpgrade",
                "DamageReceiveFactor",
                "BigBertha",
                "Factor",
            ],
        );
        out
    }
}

impl BuildingUpgradeFields {
    pub(super) fn from_values(doc: &Document, values: NodeId) -> Self {
        Self {
            maintenance: read_value_with_percental(
                doc,
                values,
                &["BuildingUpgrade", "MaintenanceUpgrade"],
                "Value",
                false,
            ),
            resolver_unit_count: path_value(
                doc,
                values,
                &["BuildingUpgrade", "ResolverUnitCountUpgrade", "Value"],
            ),
            resolver_unit_decrease: read_value_with_percental(
                doc,
                values,
                &["BuildingUpgrade", "ResolverUnitDecreaseUpgrade"],
                "Value",
                false,
            ),
            replacing_workforce: path_value(
                doc,
                values,
                &["BuildingUpgrade", "ReplacingWorkforce"],
            ),
            workforce_amount: read_value_with_percental(
                doc,
                values,
                &["BuildingUpgrade", "WorkforceAmountUpgrade"],
                "Value",
                false,
            ),
            public_service_full_satisfaction_distance: read_value_with_percental(
                doc,
                values,
                &["BuildingUpgrade", "PublicServiceFullSatisfactionDistance"],
                "Value",
                false,
            ),
            public_service_no_satisfaction_distance: read_value_with_percental(
                doc,
                values,
                &["BuildingUpgrade", "PublicServiceNoSatisfactionDistance"],
                "Value",
                false,
            ),
        }
    }
}

impl RepairCraneUpgrade {
    pub(super) fn from_values(doc: &Document, values: NodeId) -> Self {
        Self {
            heal_radius: read_value_with_percental(
                doc,
                values,
                &["RepairCraneUpgrade", "HealRadiusUpgrade"],
                "Value",
                false,
            ),
            heal_per_minute: read_value_with_percental(
                doc,
                values,
                &["RepairCraneUpgrade", "HealPerMinuteUpgrade"],
                "Value",
                false,
            ),
            heal_buildings_per_minute: read_value_with_percental(
                doc,
                values,
                &["RepairCraneUpgrade", "HealBuildingsPerMinuteUpgrade"],
                "Value",
                false,
            ),
        }
    }
}

impl KontorUpgrade {
    pub(super) fn from_values(doc: &Document, values: NodeId) -> Self {
        let Some(section) = doc.child(values, "KontorUpgrade") else {
            return Self::default();
        };
        let checked = |name: &str| {
            leaf_value(doc, section, name)
                .map(|value| value == "1")
                .unwrap_or(false)
        };
        Self {
            happiness_ignores_morale: checked("HappinessIgnoresMorale"),
            block_buy_share: checked("BlockBuyShare"),
            block_hostile_takeover: checked("BlockHostileTakeover"),
        }
    }
}

fn read_incident_field(
    doc: &Document,
    values: NodeId,
    section: &str,
    field: &str,
    scaled: bool,
) -> Option<String> {
    let node = walk_path(doc, values, &[section, field])?;
    let raw = leaf_value(doc, node, "Value")?;
    if scaled {
        let percental = leaf_value(doc, node, "Percental");
        scale_if_not_percental(&raw, percental.as_deref())
    } else {
        Some(raw)
    }
}

impl IncidentInfluencerUpgrade {
    pub(super) fn from_values(doc: &Document, values: NodeId) -> Self {
        Self {
            riot: read_incident_field(
                doc,
                values,
                "IncidentInfluencerUpgrade",
                INFLUENCER_NAMES[0],
                INFLUENCER_SCALED[0],
            ),
            fire: read_incident_field(
                doc,
                values,
                "IncidentInfluencerUpgrade",
                INFLUENCER_NAMES[1],
                INFLUENCER_SCALED[1],
            ),
            illness: read_incident_field(
                doc,
                values,
                "IncidentInfluencerUpgrade",
                INFLUENCER_NAMES[2],
                INFLUENCER_SCALED[2],
            ),
            special_unit_happiness_threshold: read_incident_field(
                doc,
                values,
                "IncidentInfluencerUpgrade",
                INFLUENCER_NAMES[3],
                INFLUENCER_SCALED[3],
            ),
        }
    }
}

impl IncidentInfectableUpgrade {
    pub(super) fn from_values(doc: &Document, values: NodeId) -> Self {
        Self {
            riot: read_incident_field(
                doc,
                values,
                "IncidentInfectableUpgrade",
                INCREASER_NAMES[0],
                INCREASER_SCALED[0],
            ),
            fire: read_incident_field(
                doc,
                values,
                "IncidentInfectableUpgrade",
                INCREASER_NAMES[1],
                INCREASER_SCALED[1],
            ),
            illness: read_incident_field(
                doc,
                values,
                "IncidentInfectableUpgrade",
                INCREASER_NAMES[2],
                INCREASER_SCALED[2],
            ),
            arctic_illness: read_incident_field(
                doc,
                values,
                "IncidentInfectableUpgrade",
                INCREASER_NAMES[3],
                INCREASER_SCALED[3],
            ),
            explosion: read_incident_field(
                doc,
                values,
                "IncidentInfectableUpgrade",
                INCREASER_NAMES[4],
                INCREASER_SCALED[4],
            ),
        }
    }
}
