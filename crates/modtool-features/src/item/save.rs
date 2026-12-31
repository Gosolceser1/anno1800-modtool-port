//! `SAVEITEM` (56331): the item as a mod, step by step in the order of the
//! original. Entries are deleted and written again, so they stand last.

use std::fmt::Display;

use modtool_core::asset_xml::NodeId;

use super::*;

const ASSET: &str = "ModOps/ModOp[1]/Asset";
/// `MODGETTEMPLATE` of the lists whose entries have a probability.
const WEIGHTED_POOL: &str = "RewardItemPool";

type Result<T = ()> = std::result::Result<T, XmlError>;

/// The value of a field that is only written when it is not 0.
fn number(value: &Option<String>) -> Option<&str> {
    let value = value.as_deref()?.trim();
    (value.parse::<f64>().is_ok_and(|number| number != 0.0) || autoit_int(value) != 0)
        .then_some(value)
}

fn positive(value: &Option<String>) -> Option<&str> {
    number(value).filter(|value| autoit_int(value) > 0)
}

fn filled(value: &Option<String>) -> Option<&str> {
    let value = value.as_deref()?.trim();
    (!value.is_empty()).then_some(value)
}

/// `MINTOSEC` (69376) * 1000: `m:ss` or seconds alone.
fn milliseconds(value: &Option<String>) -> Option<String> {
    let mut parts = value
        .as_deref()?
        .split([':', '.', ' ', '-', ',', ';'])
        .filter(|part| !part.is_empty())
        .map(autoit_int);
    let (first, second) = (parts.next()?, parts.next());
    let seconds = second.map_or(first, |second| first * 60 + second);
    (seconds > 0).then(|| (seconds * 1000).to_string())
}

/// The first ModOp of the file. Paths start below `<Values>`.
struct Writer<'a>(&'a mut Document);

impl Writer<'_> {
    fn path(path: &str) -> String {
        format!("{ASSET}/Values/{path}")
    }

    fn delete(&mut self, path: &str) -> Result {
        self.0.delete_node(&Self::path(path))
    }

    fn create(&mut self, path: &str, tag: &str, value: impl Display) -> Result {
        let path = Self::path(path);
        self.0
            .create_child_node(path.trim_end_matches('/'), tag, &value.to_string())
    }

    fn replace(&mut self, path: &str, tag: &str, value: impl Display) -> Result {
        self.0
            .replace_node(&Self::path(path), tag, &value.to_string())
    }

    /// The group is created when it is missing.
    fn keep(&mut self, group: &str) -> Result {
        if self.0.select(&Self::path(group)).is_empty() {
            self.create("", group, "")?;
        }
        Ok(())
    }

    /// The group is written again. The original loses what it does not know,
    /// like the module of a zoo animal; that stays here.
    fn renew(&mut self, group: &str, known: &[&str]) -> Result {
        let old = self.0.select(&Self::path(group)).into_iter().next();
        let children: Vec<NodeId> = old
            .into_iter()
            .flat_map(|group| self.0.child_elements(group))
            .filter(|&child| !known.contains(&self.0.name(child).unwrap_or_default()))
            .filter(|&child| self.has_content(child))
            .collect();
        self.delete(group)?;
        self.create("", group, "")?;
        let new = self.0.select(&Self::path(group));
        for child in children {
            self.0.append_child(new[0], child)?;
        }
        Ok(())
    }

    /// Like [`Writer::renew`] for a group that is left out when nothing is
    /// in it.
    fn renew_filled(&mut self, group: &str, known: &[&str], write: bool) -> Result {
        self.renew(group, known)?;
        let new = self.0.select(&Self::path(group))[0];
        if !write && self.0.child_elements(new).next().is_none() {
            self.delete(group)?;
        }
        Ok(())
    }

    /// Whether an element has a value other than the defaults "" and 0.
    fn has_content(&self, node: NodeId) -> bool {
        let mut children = self.0.child_elements(node).peekable();
        match children.peek() {
            Some(_) => children.any(|child| self.has_content(child)),
            None => {
                let text = self.0.text_content(node).unwrap_or_default();
                !matches!(text.trim(), "" | "0")
            }
        }
    }

    /// `<Tag><Value>…</Value><Percental>1</Percental></Tag>`
    fn upgrade(&mut self, group: &str, tag: &str, value: Option<&str>, percent: bool) -> Result {
        self.leaf(group, tag, "Value", value)?;
        if percent && value.is_some() {
            self.create(&format!("{group}/{tag}"), "Percental", 1)?;
        }
        Ok(())
    }

    /// `<Tag><Name>value</Name></Tag>`
    fn leaf(&mut self, group: &str, tag: &str, name: &str, value: Option<&str>) -> Result {
        self.delete(&format!("{group}/{tag}"))?;
        if let Some(value) = value {
            self.create(group, tag, "")?;
            self.create(&format!("{group}/{tag}"), name, value)?;
        }
        Ok(())
    }

    /// Entries without a value for a tag do not get that tag.
    fn list<'v>(
        &mut self,
        group: &str,
        tag: &str,
        rows: impl IntoIterator<Item = Vec<(&'v str, Option<&'v str>)>>,
    ) -> Result {
        self.delete(&format!("{group}/{tag}"))?;
        self.create(group, tag, "")?;
        let list = format!("{group}/{tag}");
        for row in rows {
            self.create(&list, "Item", "")?;
            for (tag, value) in row {
                if let Some(value) = value {
                    self.create(&format!("{list}/Item[last()]"), tag, value)?;
                }
            }
        }
        Ok(())
    }
}

/// The template of an object (`MODGETTEMPLATE`).
pub type TemplateOf<'a> = &'a dyn Fn(&str) -> String;

impl ItemModel {
    /// The original has one field for some values that are two in the game: a
    /// new attack range is also the line of sight (56852), the distance of a
    /// service counts for both ends (56988), cranes repair ships and buildings
    /// (57017). Values that differ in the game keep their own until the field
    /// is changed.
    pub fn follow_changes(&mut self, loaded: &Self) {
        let attack = &mut self.attacker;
        if attack.attack_range != loaded.attacker.attack_range {
            attack.line_of_sight_range = attack.attack_range.clone();
        }
        let building = &mut self.building;
        let distance = &building.public_service_full_satisfaction_distance;
        if *distance != loaded.building.public_service_full_satisfaction_distance {
            building.public_service_no_satisfaction_distance = distance.clone();
        }
        let crane = &mut self.repair_crane;
        if crane.heal_per_minute != loaded.repair_crane.heal_per_minute {
            crane.heal_buildings_per_minute = crane.heal_per_minute.clone();
        }
    }

    /// Whether the harbour activity needs a pool of its own. Without goods
    /// the original points to a pool that does not exist (57132).
    pub fn has_trade_pool(&self) -> bool {
        positive(&self.passive_trade.probability).is_some()
            && !self.passive_trade.pool_items.is_empty()
    }

    /// Saves the item in the first ModOp of `document`. `pool` is the new GUID for the goods of
    /// the harbour activity. Only what was changed is written; the original writes everything its
    /// window shows and loses the rest.
    pub fn write(&self, document: &mut Document, pool: &str) -> Result {
        let asset = document.select("//Asset").into_iter().next();
        let asset = asset.map(|node| document.subtree_to_string(node));
        let asset = Document::parse(asset.as_deref().unwrap_or_default())?;
        let Some(mut before) = Self::read(&asset) else {
            return self.write_all(document, pool);
        };
        let old_pool = asset.value("Asset/Values/PassiveTradeGoodGenUpgrade/GenPool");
        let old_pool = old_pool.unwrap_or_default();
        if positive(&old_pool.trim().to_owned().into()).is_some() {
            // The goods are in another asset; here it only counts that there are some.
            before.passive_trade.pool_items = vec![RewardPoolItem::default()];
        }
        document.write_changes(
            |old| before.write_all(old, &old_pool),
            |new| self.write_all(new, pool),
        )?;
        let expedition = format!("{ASSET}/Values/ExpeditionAttribute");
        if self.expedition != before.expedition
            && document
                .value(&format!("{expedition}/ItemDifficulties"))
                .is_none_or(|text| text.is_empty())
        {
            // 56656: without a difficulty no expedition offers it.
            document.replace_node(&expedition, "ItemDifficulties", "Hard")?;
        }
        Ok(())
    }

    /// 56392-57128
    fn write_all(&self, document: &mut Document, pool: &str) -> Result {
        document.replace_node(ASSET, "Template", &self.template)?;
        let mut writer = Writer(document);
        self.write_standard(&mut writer)?;
        self.write_factory_and_action(&mut writer)?;
        self.write_diving_bell(&mut writer)?;
        self.write_inputs_and_targets(&mut writer)?;
        self.write_residents(&mut writer)?;
        self.write_ship(&mut writer)?;
        self.write_building(&mut writer)?;
        self.write_trade_and_incidents(&mut writer, pool)
    }

    fn write_standard(&self, writer: &mut Writer) -> Result {
        let standard = &self.standard;
        let name = standard.name.as_deref().unwrap_or(&self.guid);
        writer.replace("Standard", "GUID", &self.guid)?;
        let name = clean_string(name, CleanStringMode::Lower);
        writer.replace("Standard", "Name", name)?;
        for (tag, value) in [
            ("IconFilename", &standard.icon_filename),
            ("InfoDescription", &standard.info_description),
        ] {
            if let Some(value) = value {
                writer.replace("Standard", tag, value)?;
            }
        }
        let item = &self.item;
        for (tag, value) in [
            ("MaxStackSize", &item.max_stack_size),
            ("ItemType", &item.item_type),
            ("TradePrice", &item.trade_price),
            ("Rarity", &item.rarity),
            ("Allocation", &item.allocation),
        ] {
            if let Some(value) = value {
                writer.replace("Item", tag, value)?;
            }
        }
        writer.keep("InfluenceSourceUpgrade")?;
        writer.upgrade(
            "InfluenceSourceUpgrade",
            "InfluenceAmounUpgrade",
            number(&self.influence_amount),
            false,
        )
    }

    fn write_factory_and_action(&self, writer: &mut Writer) -> Result {
        const FACTORY: &str = "FactoryUpgrade";
        let factory = &self.factory;
        writer.keep(FACTORY)?;
        writer.upgrade(
            FACTORY,
            "ProductivityUpgrade",
            number(&factory.productivity),
            true,
        )?;
        let boost = factory.boost_output().filter(|boost| {
            positive(&boost.amount).is_some() && positive(&boost.additional_output_cycle).is_some()
        });
        let outputs: Vec<_> = boost
            .into_iter()
            .chain(factory.regular_outputs())
            .map(|output| {
                vec![
                    (
                        "ForceProductSameAsFactoryOutput",
                        output.is_boost().then_some("1"),
                    ),
                    ("Product", filled(&output.product)),
                    (
                        "AdditionalOutputCycle",
                        filled(&output.additional_output_cycle),
                    ),
                    ("Amount", filled(&output.amount)),
                ]
            })
            .collect();
        match outputs.is_empty() {
            true => writer.delete("FactoryUpgrade/AdditionalOutput")?,
            false => writer.list(FACTORY, "AdditionalOutput", outputs)?,
        }

        if self.template != "ItemSpecialAction" {
            return Ok(());
        }
        const ACTION: &str = "ItemAction";
        let action = &self.item_action;
        writer.keep(ACTION)?;
        // The original writes target and scope as "ItemTarget" and
        // "ItemScope", which the game does not know, and takes the duration
        // from the charges.
        let duration = milliseconds(&action.action_duration);
        let cooldown = milliseconds(&action.action_cooldown);
        for (tag, value) in [
            ("ItemAction", filled(&action.item_action)),
            ("ActionTarget", filled(&action.action_target)),
            ("ActionScope", filled(&action.action_scope)),
            ("ActiveBuff", positive(&action.active_buff)),
            ("Charges", positive(&action.charges)),
            ("ActionDuration", duration.as_deref()),
            ("ActionCooldown", cooldown.as_deref()),
            ("ActionDistance", positive(&action.action_distance)),
        ] {
            let path = format!("{ACTION}/{tag}");
            let old = writer.0.select(&Writer::path(&path));
            match value {
                Some(value) => writer.replace(ACTION, tag, value)?,
                // The original does not empty a field.
                None if old.iter().any(|&old| writer.has_content(old)) => writer.delete(&path)?,
                None => {}
            }
        }
        for (tag, on) in [
            (
                "IsDestroyedAfterCooldown",
                action.is_destroyed_after_cooldown,
            ),
            ("CanEndItemAction", action.can_end_item_action),
            (
                "StopMovementOnInteraction",
                action.stop_movement_on_interaction,
            ),
        ] {
            writer.replace(ACTION, tag, u8::from(on))?;
        }
        Ok(())
    }

    fn write_diving_bell(&self, writer: &mut Writer) -> Result {
        const BELL: &str = "DivingBellUpgrade";
        let bell = &self.diving_bell;
        writer.renew(
            BELL,
            &[
                "RarityWeightUpgrade",
                "AllocationWeightUpgrade",
                "ScrapAmountLevelUpgrade",
            ],
        )?;
        let rarities = [
            ("Uncommon", &bell.rarity_uncommon),
            ("Rare", &bell.rarity_rare),
            ("Epic", &bell.rarity_epic),
            ("Legendary", &bell.rarity_legendary),
        ];
        let allocations = [
            ("GuildHouse", &bell.allocation_guild_house),
            ("TownHall", &bell.allocation_town_hall),
            ("HarborOffice", &bell.allocation_harbor_office),
            ("Ship", &bell.allocation_ship),
            ("SailShip", &bell.allocation_sail_ship),
            ("SteamShip", &bell.allocation_steam_ship),
            ("Warship", &bell.allocation_warship),
            ("Tradeship", &bell.allocation_tradeship),
            ("Museum", &bell.allocation_museum),
            ("Zoo", &bell.allocation_zoo),
        ];
        for (group, weights) in [
            ("RarityWeightUpgrade", &rarities[..]),
            ("AllocationWeightUpgrade", &allocations),
        ] {
            writer.create(BELL, group, "")?;
            let group = format!("{BELL}/{group}");
            for (tag, weight) in weights {
                writer.leaf(&group, tag, "AdditionalWeight", positive(weight))?;
            }
        }
        let scrap = positive(&bell.scrap_amount_level);
        writer.upgrade(BELL, "ScrapAmountLevelUpgrade", scrap, false)
    }

    fn write_inputs_and_targets(&self, writer: &mut Writer) -> Result {
        const FACTORY: &str = "FactoryUpgrade";
        let factory = &self.factory;
        let inputs = factory.input_amounts.iter();
        let inputs = inputs.filter(|input| positive(&input.product).is_some());
        writer.list(
            FACTORY,
            "InputAmountUpgrade",
            inputs.map(|input| {
                vec![
                    ("Product", filled(&input.product)),
                    ("Amount", input.amount.as_deref()),
                ]
            }),
        )?;
        let replaced = factory.replace_inputs.iter().filter(|input| {
            positive(&input.old_input).is_some() && positive(&input.new_input).is_some()
        });
        writer.list(
            FACTORY,
            "ReplaceInputs",
            replaced.map(|input| {
                vec![
                    ("OldInput", filled(&input.old_input)),
                    ("NewInput", filled(&input.new_input)),
                ]
            }),
        )?;
        writer.delete("FactoryUpgrade/AddedFertility")?;
        if let Some(fertility) = positive(&factory.added_fertility) {
            writer.create(FACTORY, "AddedFertility", fertility)?;
        }
        writer.upgrade(
            FACTORY,
            "NeededAreaPercentUpgrade",
            number(&factory.needed_area_percent),
            false,
        )?;

        writer.keep("ItemEffect")?;
        let targets = &self.item_effect.targets;
        match targets.is_empty() {
            true => writer.delete("ItemEffect/EffectTargets")?,
            false => {
                let rows = targets.iter().map(|guid| vec![("GUID", Some(guid.trim()))]);
                writer.list("ItemEffect", "EffectTargets", rows)?;
            }
        }

        const EXPEDITION: &str = "ExpeditionAttribute";
        writer.renew(
            EXPEDITION,
            &[
                "BaseMorale",
                "ExpeditionAttributes",
                "ItemDifficulties",
                "FluffText",
            ],
        )?;
        let expedition = &self.expedition;
        let morale = expedition.base_morale.as_deref().unwrap_or_default();
        writer.create(EXPEDITION, "BaseMorale", morale)?;
        let used = expedition.attributes.iter();
        // Traits like "PerkPolyglot" have no amount; the original loses them.
        let used = used.filter(|entry| {
            let trait_ = entry.attribute.as_deref().unwrap_or_default();
            number(&entry.amount).is_some()
                || (trait_.starts_with("Perk") && filled(&entry.amount).is_none())
        });
        writer.list(
            EXPEDITION,
            "ExpeditionAttributes",
            used.map(|entry| {
                vec![
                    ("Attribute", entry.attribute.as_deref()),
                    ("Amount", filled(&entry.amount)),
                ]
            }),
        )?;
        writer.create(EXPEDITION, "ItemDifficulties", "Hard")?;
        let description = self.standard.info_description.as_deref();
        writer.create(EXPEDITION, "FluffText", description.unwrap_or_default())
    }

    fn write_residents(&self, writer: &mut Writer) -> Result {
        const RESIDENCE: &str = "ResidenceUpgrade";
        let residence = &self.residence;
        writer.keep(RESIDENCE)?;
        for (tag, value) in [
            ("AdditionalHappiness", &residence.additional_happiness),
            (
                "WorkforceModifierInPercent",
                &residence.workforce_modifier_in_percent,
            ),
            ("TaxModifierInPercent", &residence.tax_modifier_in_percent),
        ] {
            writer.delete(&format!("{RESIDENCE}/{tag}"))?;
            if let Some(value) = number(value) {
                writer.create(RESIDENCE, tag, value)?;
            }
        }
        // The window has one pair, items of the game have up to three.
        let needs: Vec<_> = residence
            .need_provides
            .iter()
            .filter_map(|need| {
                let provided = filled(&need.provided_need)?;
                let substitute = filled(&need.substitute_need)?;
                Some(vec![
                    ("ProvidedNeed", Some(provided)),
                    ("SubstituteNeed", Some(substitute)),
                ])
            })
            .collect();
        let consumptions: Vec<_> = residence
            .good_consumptions
            .iter()
            .filter_map(|good| {
                let need = filled(&good.provided_need)?;
                let amount = filled(&good.amount_in_percent).unwrap_or("0");
                Some(vec![
                    ("ProvidedNeed", Some(need)),
                    ("AmountInPercent", Some(amount)),
                ])
            })
            .collect();
        for (tag, rows) in [
            ("NeedProvideNeedUpgrade", needs),
            ("GoodConsumptionUpgrade", consumptions),
        ] {
            match rows.is_empty() {
                true => writer.delete(&format!("{RESIDENCE}/{tag}"))?,
                false => writer.list(RESIDENCE, tag, rows)?,
            }
        }

        const POPULATION: &str = "PopulationUpgrade";
        let population = &self.population;
        writer.keep(POPULATION)?;
        // The original writes this tag twice, one in the other (56726); the
        // game does not read that.
        let residents = number(&population.residents_upgrade);
        writer.upgrade(POPULATION, "ResidentsUpgrade", residents, true)?;
        match population.input_benefits.is_empty() {
            true => writer.delete("PopulationUpgrade/InputBenefitModifier")?,
            false => writer.list(
                POPULATION,
                "InputBenefitModifier",
                population.input_benefits.iter().map(|good| {
                    vec![
                        ("Product", filled(&good.product)),
                        ("AdditionalMoney", filled(&good.additional_money)),
                        ("AdditionalSupply", filled(&good.additional_supply)),
                        ("AdditionalHappiness", filled(&good.additional_happiness)),
                        ("AdditionalResearch", filled(&good.additional_research)),
                    ]
                }),
            )?,
        }
        match filled(&population.stress_upgrade) {
            Some(stress) => {
                if writer
                    .0
                    .select(&Writer::path("PopulationUpgrade/StressUpgrade"))
                    .is_empty()
                {
                    writer.create(POPULATION, "StressUpgrade", "")?;
                }
                writer.replace("PopulationUpgrade/StressUpgrade", "Value", stress)?;
                writer.replace("PopulationUpgrade/StressUpgrade", "Percental", 1)?;
            }
            None => writer.delete("PopulationUpgrade/StressUpgrade")?,
        }

        writer.keep("IndustrializableUpgrade")?;
        writer.replace(
            "IndustrializableUpgrade",
            "ProvideIndustrialization",
            u8::from(self.provide_industrialization),
        )?;
        writer.keep("ItemContainerUpgrade")?;
        let socket = self.socket_count_upgrade.then_some("1");
        writer.upgrade("ItemContainerUpgrade", "SocketCountUpgrade", socket, false)?;
        writer.renew("HeaterUpgrade", &["HeatRangeUpgrade"])?;
        let range = number(&self.heater_range);
        writer.upgrade("HeaterUpgrade", "HeatRangeUpgrade", range, true)?;
        writer.renew("PowerplantUpgrade", &["IndustrializationRangeUpgrade"])?;
        writer.renew("IrrigationUpgrade", &["PipeCapacityUpgrade"])?;
        let capacity = number(&self.irrigation_pipe_capacity);
        writer.upgrade("IrrigationUpgrade", "PipeCapacityUpgrade", capacity, false)
    }

    fn write_ship(&self, writer: &mut Writer) -> Result {
        let vehicle = &self.vehicle;
        writer.keep("VehicleUpgrade")?;
        for (tag, value) in [
            ("MaintainanceUpgrade", &vehicle.maintainance),
            ("IgnoreDamageFactorUpgrade", &vehicle.ignore_damage_factor),
            ("ForwardSpeedUpgrade", &vehicle.forward_speed),
            ("IgnoreWeightFactorUpgrade", &vehicle.ignore_weight_factor),
        ] {
            writer.upgrade("VehicleUpgrade", tag, number(value), true)?;
        }

        const TRADE: &str = "TradeShipUpgrade";
        let trade = &self.trade_ship;
        writer.keep(TRADE)?;
        writer.delete("TradeShipUpgrade/ActiveTradePriceInPercent")?;
        // The original writes this tag twice, one in the other (56833).
        if let Some(price) = number(&trade.active_trade_price_in_percent) {
            let price = autoit_int(price) + 100;
            writer.create(TRADE, "ActiveTradePriceInPercent", price)?;
        }
        let speed = number(&trade.loading_speed);
        writer.upgrade(TRADE, "LoadingSpeedUpgrade", speed, true)?;

        const ATTACKER: &str = "AttackerUpgrade";
        let attacker = &self.attacker;
        writer.keep(ATTACKER)?;
        for (tag, value) in [
            ("AttackRangeUpgrade", &attacker.attack_range),
            ("LineOfSightRangeUpgrade", &attacker.line_of_sight_range),
            ("BaseDamageUpgrade", &attacker.base_damage),
            ("AccuracyUpgrade", &attacker.accuracy),
        ] {
            writer.upgrade(ATTACKER, tag, number(value), true)?;
        }
        // The original calls the last one "DamageSteamShip" (56893), which the
        // game does not know.
        for (tag, value) in [
            ("Building", &attacker.damage_building),
            ("SailShip", &attacker.damage_sail_ship),
            ("SteamShip", &attacker.damage_steam_ship),
        ] {
            const FACTOR: &str = "AttackerUpgrade/DamageFactor";
            let value = number(value);
            if value.is_some() && writer.0.select(&Writer::path(FACTOR)).is_empty() {
                writer.create(ATTACKER, "DamageFactor", "")?;
            }
            writer.leaf(FACTOR, tag, "Factor", value)?;
        }
        if attacker.flamethrower {
            writer.replace(ATTACKER, "UseProjectile", FLAMETHROWER)?;
        } else {
            writer.delete(&format!(
                "AttackerUpgrade[UseProjectile={FLAMETHROWER}]/UseProjectile"
            ))?;
        }

        const ATTACKABLE: &str = "AttackableUpgrade";
        let attackable = &self.attackable;
        writer.keep(ATTACKABLE)?;
        let healing = attackable.active_healing.then_some("-100");
        writer.upgrade(
            ATTACKABLE,
            "SelfHealPausedTimeIfAttackedUpgrade",
            healing,
            true,
        )?;
        let points = number(&attackable.max_hitpoints);
        writer.upgrade(ATTACKABLE, "MaxHitpointsUpgrade", points, false)?;
        let heal = number(&attackable.self_heal);
        writer.upgrade(ATTACKABLE, "SelfHealUpgrade", heal, true)?;
        writer.replace(ATTACKABLE, "DamageReceiveFactor", "")?;
        for (tag, value) in [
            ("Normal", &attackable.resist_ships),
            ("Torpedo", &attackable.resist_torpedo),
            ("Cannon", &attackable.resist_cannon),
            ("BigBertha", &attackable.resist_big_bertha),
        ] {
            let group = "AttackableUpgrade/DamageReceiveFactor";
            writer.leaf(group, tag, "Factor", filled(value))?;
        }
        Ok(())
    }

    fn write_building(&self, writer: &mut Writer) -> Result {
        const OWNER: &str = "ModuleOwnerUpgrade";
        let modules = number(&self.module_limit_percent);
        writer.renew_filled(OWNER, &["ModuleLimitPercent"], modules.is_some())?;
        if let Some(modules) = modules {
            writer.create(OWNER, "ModuleLimitPercent", modules)?;
        }

        const BUILDING: &str = "BuildingUpgrade";
        let building = &self.building;
        let full = number(&building.public_service_full_satisfaction_distance);
        let none = number(&building.public_service_no_satisfaction_distance);
        writer.renew(
            BUILDING,
            &[
                "ResolverUnitCountUpgrade",
                "ResolverUnitDecreaseUpgrade",
                "MaintenanceUpgrade",
                "WorkforceAmountUpgrade",
                "ReplacingWorkforce",
                "PublicServiceFullSatisfactionDistance",
                "PublicServiceNoSatisfactionDistance",
            ],
        )?;
        let count = number(&building.resolver_unit_count);
        writer.upgrade(BUILDING, "ResolverUnitCountUpgrade", count, false)?;
        for (tag, value) in [
            (
                "ResolverUnitDecreaseUpgrade",
                &building.resolver_unit_decrease,
            ),
            ("MaintenanceUpgrade", &building.maintenance),
            ("WorkforceAmountUpgrade", &building.workforce_amount),
        ] {
            writer.upgrade(BUILDING, tag, number(value), true)?;
        }
        if let Some(workforce) = number(&building.replacing_workforce) {
            writer.create(BUILDING, "ReplacingWorkforce", workforce)?;
        }
        writer.upgrade(
            BUILDING,
            "PublicServiceFullSatisfactionDistance",
            full,
            true,
        )?;
        writer.upgrade(BUILDING, "PublicServiceNoSatisfactionDistance", none, true)?;
        // The original writes the range of a power plant only together with a
        // distance of a service (56995).
        writer.upgrade(
            "PowerplantUpgrade",
            "IndustrializationRangeUpgrade",
            number(&self.powerplant_industrialization_range),
            true,
        )?;

        let crane = &self.repair_crane;
        let repairs = [
            ("HealRadiusUpgrade", number(&crane.heal_radius)),
            ("HealPerMinuteUpgrade", number(&crane.heal_per_minute)),
            (
                "HealBuildingsPerMinuteUpgrade",
                number(&crane.heal_buildings_per_minute),
            ),
        ];
        let write = repairs.iter().any(|(_, value)| value.is_some());
        writer.renew_filled("RepairCraneUpgrade", &repairs.map(|(tag, _)| tag), write)?;
        for (tag, value) in repairs {
            writer.upgrade("RepairCraneUpgrade", tag, value, true)?;
        }

        writer.renew("CultureUpgrade", &["AttractivenessUpgrade"])?;
        let attractiveness = number(&self.attractiveness);
        writer.upgrade(
            "CultureUpgrade",
            "AttractivenessUpgrade",
            attractiveness,
            false,
        )?;
        const VISITORS: &str = "VisitorHarborUpgrade";
        let visitors = number(&self.visitor_harbor_spawn_probability);
        writer.renew_filled(VISITORS, &["SpawnProbabilityFactor"], visitors.is_some())?;
        writer.upgrade(VISITORS, "SpawnProbabilityFactor", visitors, true)?;

        let kontor = [
            (
                "HappinessIgnoresMorale",
                self.kontor.happiness_ignores_morale,
            ),
            ("BlockBuyShare", self.kontor.block_buy_share),
            ("BlockHostileTakeover", self.kontor.block_hostile_takeover),
        ];
        writer.renew("KontorUpgrade", &kontor.map(|(tag, _)| tag))?;
        for (tag, _) in kontor.into_iter().filter(|(_, on)| *on) {
            writer.create("KontorUpgrade", tag, 1)?;
        }
        Ok(())
    }

    fn write_trade_and_incidents(&self, writer: &mut Writer, pool: &str) -> Result {
        // "CreatesItem" is 1 when it is missing.
        writer.renew("CraftableItem", &["CraftingCosts", "CreatesItem"])?;
        if !self.crafting_costs.is_empty() {
            let rows = self.crafting_costs.iter().map(|cost| {
                vec![
                    ("Product", cost.product.as_deref()),
                    ("Amount", cost.amount.as_deref()),
                ]
            });
            writer.list("CraftableItem", "CraftingCosts", rows)?;
        }

        const PASSIVE: &str = "PassiveTradeGoodGenUpgrade";
        writer.renew_filled(
            PASSIVE,
            &["GenProbability", "GenPool"],
            self.has_trade_pool(),
        )?;
        if self.has_trade_pool() {
            let probability = self.passive_trade.probability.as_deref();
            writer.create(PASSIVE, "GenProbability", probability.unwrap_or_default())?;
            writer.create(PASSIVE, "GenPool", pool)?;
        }
        let speed = number(&self.pier_speed);
        writer.renew_filled("PierUpgrade", &["PierSpeedUpgrade"], speed.is_some())?;
        writer.upgrade("PierUpgrade", "PierSpeedUpgrade", speed, true)?;

        let influencer = &self.incident_influencer;
        let influences = [
            &influencer.riot,
            &influencer.fire,
            &influencer.illness,
            &influencer.special_unit_happiness_threshold,
        ];
        let infectable = &self.incident_infectable;
        let increases = [
            &infectable.riot,
            &infectable.fire,
            &infectable.illness,
            &infectable.arctic_illness,
            &infectable.explosion,
        ];
        for (group, tags, values) in [
            (
                "IncidentInfluencerUpgrade",
                &INFLUENCER_NAMES[..],
                &influences[..],
            ),
            ("IncidentInfectableUpgrade", &INCREASER_NAMES, &increases),
        ] {
            writer.renew(group, tags)?;
            for (tag, value) in tags.iter().zip(values) {
                writer.upgrade(group, tag, number(value), true)?;
            }
        }

        writer.renew("ShipyardUpgrade", &["AddAssemblyOptions"])?;
        let ships = self.shipyard_assembly_options.iter();
        let ships = ships.filter(|guid| autoit_int(guid) != 0);
        writer.list(
            "ShipyardUpgrade",
            "AddAssemblyOptions",
            ships.map(|guid| vec![("NewOption", Some(guid.trim()))]),
        )
    }

    /// The ModOps for other objects behind the item and its triggers
    /// (57130-57207): the pool of the harbour activity, the lists that offer
    /// the item and the crafters. Without `pool` the harbour activity keeps the one it has.
    pub fn write_lists(
        &self,
        document: &mut Document,
        pool: &str,
        template_of: TemplateOf,
    ) -> Result {
        const LAST: &str = "//ModOps/ModOp[last()]";
        if self.has_trade_pool() && !pool.is_empty() {
            let attributes = [("Type", "addnextSibling"), ("GUID", "193483"), ("Path", "")];
            document.create_child_with_attributes("//ModOps", "ModOp", &attributes, "")?;
            write_pool(document, pool, &self.passive_trade.pool_items)?;
        }
        let mut add = |list: &str, path: &str, rows: &[(&str, &str)]| -> Result {
            let attributes = [("Type", "add"), ("GUID", list), ("Path", path)];
            document.create_child_with_attributes("//ModOps", "ModOp", &attributes, "")?;
            document.create_child_node(LAST, "Item", "")?;
            for (tag, value) in rows {
                document.create_child_node(&format!("{LAST}/Item[last()]"), tag, value)?;
            }
            Ok(())
        };
        let guid = self.guid.as_str();
        let mut research = Vec::new();
        for origin in &self.origins {
            let list = origin.list_type.trim();
            match autoit_int(list) {
                123_536..=123_704 | 120_303..=120_305 => research.push(list),
                // The crafters have their own checkboxes.
                0 | 77 => {}
                _ => {
                    let mut entry = vec![("ItemLink", guid)];
                    if template_of(list) == WEIGHTED_POOL {
                        entry.push(("Weight", filled(&origin.weight).unwrap_or("50")));
                    }
                    add(list, "/Values/RewardPool/ItemsPool", &entry)?;
                }
            }
        }
        if !research.is_empty() {
            let lists = research.join(",");
            add(&lists, "/Values/AssetPool/AssetList", &[("Asset", guid)])?;
        }
        for (checked, crafter, region) in [
            (self.nate_trelawney, "77", "Moderate"),
            (self.nate_arctic, "117422", "Arctic"),
        ] {
            if checked && !self.crafting_costs.is_empty() {
                let path =
                    format!("/Values/ItemCrafter/CraftableItemsInRegion/{region}/CraftableItems");
                add(crafter, &path, &[("Item", guid)])?;
            }
        }
        Ok(())
    }
}

/// The pool of a harbour activity (57138) in the last ModOp. Goods of a pool
/// of the game keep their amounts and chances.
fn write_pool(document: &mut Document, guid: &str, goods: &[RewardPoolItem]) -> Result {
    const ASSET: &str = "//ModOps/ModOp[last()]/Asset";
    let values = format!("{ASSET}/Values");
    let pool = format!("{values}/RewardPool");
    let list = format!("{pool}/ItemsPool");
    let chance = (100 / goods.len().max(1)).to_string();
    for (path, tag, value) in [
        ("//ModOps/ModOp[last()]", "Asset", ""),
        (ASSET, "Template", "RewardPool"),
        (ASSET, "Values", ""),
        (&values, "Standard", ""),
        (&format!("{values}/Standard"), "GUID", guid),
        (&format!("{values}/Standard"), "Name", "reward pool"),
        (&values, "RewardPool", ""),
        (&pool, "ItemsPool", ""),
    ] {
        document.create_child_node(path, tag, value)?;
    }
    for good in goods {
        document.create_child_node(&list, "Item", "")?;
        for (tag, value, default) in [
            ("ItemLink", &good.item_link, ""),
            ("MinAmount", &good.min_amount, "5"),
            ("MaxAmount", &good.max_amount, "5"),
            ("Weight", &good.weight, chance.as_str()),
        ] {
            let value = filled(value).unwrap_or(default);
            document.create_child_node(&format!("{list}/Item[last()]"), tag, value)?;
        }
    }
    document.create_child_node(&pool, "GenerateUniqueRewards", "0")
}
