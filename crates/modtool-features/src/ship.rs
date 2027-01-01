//! Data of the ship editor: what it reads from a ship (`__LOADVEHICLEXML`,
//! 58960), what `SAVEVEHICLE` (59389) writes, the shipyard lists and the trade
//! settings of the game.

use modtool_core::asset_xml::{Document, XmlError};
use modtool_core::autoit::{autoit_int, autoit_number, number_text, typed_number};
use modtool_mods::guid_list;

use crate::costs::{CostSlot, shown_cost};
use crate::expedition::ExpeditionText;
use crate::modops::ModOpRequest;

/// New ships are added after this one (59415).
pub const VEHICLE_ANCHOR_GUID: &str = "114341";

/// `$__TEMPLATES_VEHICLES` (38233), plus `WarAirShip` of the game.
pub const VEHICLE_TEMPLATES: [&str; 7] = [
    "AirShip",
    "WarAirShip",
    "DivingBellShip",
    "TradeShip",
    "TradeShipPermit",
    "WarShip",
    "EventTradeShip",
];
/// `$VEHICLEPROPERTIESTAGS` (38825)
const WALKING: [&str; 9] = [
    "ForwardSpeed",
    "Acceleration",
    "Deceleration",
    "TurnRadius",
    "TurnSpeed",
    "TurnSpeedInPlace",
    "LeaningMaxAngle",
    "WindMinSlowdownFactor",
    "WindMaxSpeedupFactor",
];
/// `$ATTACKERPROPERTIESTAGS` (38833)
const ATTACKER: [&str; 8] = [
    "AttackRange",
    "LineOfSightRange",
    "ReloadTime",
    "BaseDamage",
    "AccuracyBase",
    "AccuracyIncreaseOverDistance",
    "AccuracySpeedDecay",
    "ProjectileCount",
];
const BASE_DAMAGE: usize = 3;
/// `$ATTACKABLEPROPERTIESTAGS` (38829)
const ATTACKABLE: [&str; 6] = [
    "MaximumHitPoints",
    "SelfHealPerHealTick",
    "AccuracyWidth",
    "AlertRange",
    "SelfHealPausedTimeIfAttacked",
    "CanBeAttackedByPlayer",
];
/// Shown in seconds, saved in milliseconds.
const PAUSED_TIME: usize = 4;

/// The ship as the editor shows it. Empty text: the ship has no such value.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ship {
    pub guid: String,
    pub template: String,
    pub name: String,
    pub icon: String,
    /// Text GUID of the description.
    pub description_guid: String,
    pub projectile: String,
    pub skins: Vec<String>,
    pub model_file: String,
    pub selectable: bool,
    pub multi_selectable: bool,
    pub airship: bool,
    pub mesh_placement: String,
    pub path_planner_layer: String,
    pub socket_count: String,
    pub slot_count: String,
    pub stack_limit: String,
    pub fixed_cargo: String,
    pub maintenance: String,
    pub influence: String,
    /// Seconds
    pub crafting_time: String,
    pub walking: [String; 9],
    pub attacker: [String; 8],
    pub attackable: [String; 6],
    pub costs: [CostSlot; 4],
    pub base_morale: String,
    /// Name of the attribute and amount.
    pub expedition: [(String, String); 6],
}

impl Ship {
    /// `__LOADVEHICLEXML` (58960) for the first asset of `document`. `None`
    /// when it has no GUID or template.
    pub fn read(document: &Document) -> Option<Self> {
        let text = |path: &str| {
            let value = document.value(&format!("//Asset/{path}"));
            value.unwrap_or_default().trim().to_owned()
        };
        let value = |path: &str| text(&format!("Values/{path}"));
        let or = |path: &str, default: &str| match value(path) {
            empty if empty.is_empty() => default.to_owned(),
            value => value,
        };
        let seconds = |value: String| match value.as_str() {
            "" => value,
            _ => scaled(&value, 0.001),
        };
        let mut ship = Self {
            guid: value("Standard/GUID"),
            template: text("Template"),
            name: value("Standard/Name"),
            icon: value("Standard/IconFilename"),
            description_guid: value("Standard/InfoDescription"),
            projectile: value("Attacker/ProjectileAsset"),
            skins: document
                .select("//Asset/Values/Object/Skins/SkinList/Item/SkinAssetGuid")
                .into_iter()
                .filter_map(|node| document.text_content(node))
                .map(|guid| guid.trim().to_owned())
                .collect(),
            model_file: value("Object/Variations/Item/Filename"),
            // Selecting is the default of the game: only 0 switches it off.
            selectable: value("Selection/Selectable") != "0",
            multi_selectable: value("Selection/MultiSelectable") != "0",
            airship: value("Walking/SpecialMovementType") == "AirConstantHeight",
            mesh_placement: value("Mesh/MeshPlacement"),
            path_planner_layer: value("Walking/PathPlannerLayer"),
            socket_count: or("ItemContainer/SocketCount", "2"),
            slot_count: value("ItemContainer/SlotCount"),
            stack_limit: or("ItemContainer/StackLimit", "50"),
            fixed_cargo: value("ItemContainer/FixedSlotContent"),
            maintenance: value("ShipMaintenance/Maintenance"),
            influence: value("Cost/InfluenceCostPoints"),
            crafting_time: seconds(value("Craftable/CraftingTime")),
            walking: WALKING.map(|tag| value(&format!("Walking/{tag}"))),
            attacker: ATTACKER.map(|tag| value(&format!("Attacker/{tag}"))),
            attackable: ATTACKABLE.map(|tag| value(&format!("Attackable/{tag}"))),
            costs: std::array::from_fn(|index| {
                let item = format!("Cost/Costs/Item[{}]", index + 1);
                let ingredient = value(&format!("{item}/Ingredient"));
                let amount = value(&format!("{item}/Amount"));
                shown_cost(&ingredient, &amount, false, index).unwrap_or_default()
            }),
            base_morale: value("ExpeditionAttribute/BaseMorale"),
            expedition: std::array::from_fn(|index| {
                let item = format!(
                    "ExpeditionAttribute/ExpeditionAttributes/Item[{}]",
                    index + 1
                );
                let attribute = value(&format!("{item}/Attribute"));
                (attribute, value(&format!("{item}/Amount")))
            }),
        };
        let paused = std::mem::take(&mut ship.attackable[PAUSED_TIME]);
        ship.attackable[PAUSED_TIME] = seconds(paused);
        (!ship.guid.is_empty() && !ship.template.is_empty()).then_some(ship)
    }

    /// Saves the ship in the first `<ModOp>` of `document`. Only what was changed is written; the
    /// original writes everything its window shows and loses the rest.
    pub fn write(&self, document: &mut Document) -> Result<(), XmlError> {
        let Some(before) = Self::read(document) else {
            return self.write_all(document);
        };
        const VALUES: &str = "ModOps/ModOp[1]/Asset/Values";
        let text = ExpeditionText::of(document, VALUES);
        document.write_changes(|old| before.write_all(old), |new| self.write_all(new))?;
        if self.guid != before.guid {
            // A clone gets the window of a ship and needs no permit (59513, 59560).
            if self.selectable {
                document.delete_node(&format!("{VALUES}/Selection/GUIType"))?;
            }
            if !self.template.to_lowercase().contains("permit") {
                document.delete_node(&format!("{VALUES}/BuildPermit"))?;
            }
        }
        let abilities = |ship: &Self| (ship.base_morale.clone(), ship.expedition.clone());
        text.finish(document, abilities(self) != abilities(&before))
    }

    /// The steps of `SAVEVEHICLE` (59433-59557) in their order.
    fn write_all(&self, document: &mut Document) -> Result<(), XmlError> {
        const ASSET: &str = "ModOps/ModOp[1]/Asset";
        let section = |name: &str| format!("{ASSET}/Values/{name}");

        document.replace_node(ASSET, "Template", &self.template)?;
        let standard = section("Standard");
        document.replace_node(&standard, "GUID", &self.guid)?;
        document.replace_node(&standard, "Name", &self.name)?;
        if !self.icon.is_empty() {
            document.replace_node(&standard, "IconFilename", &self.icon)?;
        }
        if self.description_guid.is_empty() {
            document.delete_node(&format!("{standard}/InfoDescription"))?;
        } else {
            document.replace_node(&standard, "InfoDescription", &self.description_guid)?;
        }

        let container = section("ItemContainer");
        for (parent, tag, value) in [
            (&container, "SlotCount", &self.slot_count),
            (&container, "SocketCount", &self.socket_count),
            (&container, "StackLimit", &self.stack_limit),
            (
                &section("ShipMaintenance"),
                "Maintenance",
                &self.maintenance,
            ),
        ] {
            if autoit_int(value) >= 0 {
                document.replace_node(parent, tag, value)?;
            } else {
                document.delete_node(&format!("{parent}/{tag}"))?;
            }
        }
        // The original writes the first box into both (59491).
        let flag = |on: bool| if on { "1" } else { "0" };
        let selection = section("Selection");
        document.replace_node(&selection, "Selectable", flag(self.selectable))?;
        document.replace_node(&selection, "MultiSelectable", flag(self.multi_selectable))?;
        let (mesh, walking) = (section("Mesh"), section("Walking"));
        if self.airship {
            document.replace_node(&mesh, "ObjectPosition", "Dynamic")?;
            document.replace_node(&walking, "SpecialMovementType", "AirConstantHeight")?;
        } else {
            document.delete_node(&format!("{mesh}/ObjectPosition"))?;
            document.delete_node(&format!("{walking}/SpecialMovementType"))?;
        }
        document.replace_node(&mesh, "MeshPlacement", &self.mesh_placement)?;
        let crafting = scaled(&self.crafting_time, 1000.0);
        document.replace_node(&section("Craftable"), "CraftingTime", &crafting)?;
        if !self.template.to_lowercase().contains("permit") {
            document.delete_node(&section("BuildPermit"))?;
        }

        let object = section("Object");
        document.delete_node(&format!("{object}/Skins"))?;
        if !self.skins.is_empty() {
            document.create_child_node(&object, "Skins", "")?;
            document.create_child_node(&format!("{object}/Skins"), "SkinList", "")?;
            let list = format!("{object}/Skins/SkinList");
            for skin in &self.skins {
                document.create_child_node(&list, "Item", "")?;
                document.create_child_node(
                    &format!("{list}/Item[last()]"),
                    "SkinAssetGuid",
                    skin,
                )?;
            }
        }
        self.write_costs(document, &section("Cost"))?;
        self.write_movement_and_fight(document)?;
        self.write_expedition(document)?;

        if !self.model_file.is_empty() {
            let variation = format!("{object}/Variations/Item[1]");
            document.replace_node(&variation, "Filename", &self.model_file)?;
        }
        document.delete_node(&format!("{container}/FixedSlotContent"))?;
        if autoit_int(&self.fixed_cargo) > 0 {
            document.replace_node(&container, "FixedSlotContent", &self.fixed_cargo)?;
        }
        if self.selectable {
            document.delete_node(&format!("{selection}/GUIType"))?;
        }
        Ok(())
    }

    /// `XMLSETCOSTS` (59836)
    fn write_costs(&self, document: &mut Document, cost: &str) -> Result<(), XmlError> {
        document.delete_node(cost)?;
        let values = cost.trim_end_matches("/Cost");
        document.create_child_node(values, "Cost", "")?;
        document.create_child_node(cost, "Costs", "")?;
        for _ in &self.costs {
            document.create_child_node(&format!("{cost}/Costs"), "Item", "")?;
        }
        document.create_child_node(cost, "InfluenceCostPoints", &self.influence)?;
        for (index, slot) in self.costs.iter().enumerate() {
            let item = format!("{cost}/Costs/Item[{}]", index + 1);
            document.create_child_node(&item, "Ingredient", &slot.ingredient)?;
            document.create_child_node(&item, "Amount", &slot.amount)?;
        }
        Ok(())
    }

    /// `SETVEHICLEWALKING` (59793)
    fn write_movement_and_fight(&self, document: &mut Document) -> Result<(), XmlError> {
        const VALUES: &str = "ModOps/ModOp[1]/Asset/Values";
        let walking = format!("{VALUES}/Walking");
        let attacker = format!("{VALUES}/Attacker");
        let attackable = format!("{VALUES}/Attackable");
        for (section, name) in [(&walking, "Walking"), (&attacker, "Attacker")] {
            if document.select(section).is_empty() {
                document.create_child_node(VALUES, name, "")?;
            }
        }
        for (tag, value) in WALKING.into_iter().zip(&self.walking) {
            document.replace_node(&walking, tag, value)?;
        }
        if autoit_int(&self.attacker[BASE_DAMAGE]) > 0
            && document
                .select(&format!("{attacker}/ShootingTracking"))
                .is_empty()
        {
            document.create_child_node(&attacker, "ShootingTracking", "Front")?;
        }
        for (tag, value) in ATTACKER.into_iter().zip(&self.attacker) {
            document.replace_node(&attacker, tag, value)?;
        }
        for (index, tag) in ATTACKABLE.into_iter().enumerate() {
            let value = &self.attackable[index];
            if index == PAUSED_TIME {
                document.replace_node(&attackable, tag, &scaled(value, 1000.0))?;
            } else {
                document.replace_node(&attackable, tag, value)?;
            }
        }
        // The original keeps the old projectile when "---" is chosen (59822).
        document.delete_node(&format!("{attacker}/ProjectileAsset"))?;
        if autoit_int(&self.projectile) > 0 {
            document.create_child_node(&attacker, "ProjectileAsset", &self.projectile)?;
        }
        if !self.path_planner_layer.is_empty() {
            document.replace_node(&walking, "PathPlannerLayer", &self.path_planner_layer)?;
        }
        Ok(())
    }

    /// 59524-59550
    fn write_expedition(&self, document: &mut Document) -> Result<(), XmlError> {
        const VALUES: &str = "ModOps/ModOp[1]/Asset/Values";
        let section = format!("{VALUES}/ExpeditionAttribute");
        document.delete_node(&section)?;
        document.create_child_node(VALUES, "ExpeditionAttribute", "")?;
        if let Some(morale) = typed_number(&self.base_morale) {
            document.create_child_node(&section, "BaseMorale", &morale)?;
        }
        document.create_child_node(&section, "ExpeditionAttributes", "")?;
        let list = format!("{section}/ExpeditionAttributes");
        for (attribute, amount) in &self.expedition {
            if autoit_int(amount) != 0 {
                document.create_child_node(&list, "Item", "")?;
                let item = format!("{list}/Item[last()]");
                document.create_child_node(&item, "Attribute", attribute)?;
                document.create_child_node(&item, "Amount", amount)?;
            }
        }
        document.create_child_node(&section, "ItemDifficulties", "Hard")?;
        document.create_child_node(&section, "FluffText", &self.description_guid)
    }
}

/// `$VAL * factor`: text that is no number counts as 0.
fn scaled(value: &str, factor: f64) -> String {
    let number = autoit_number(value).unwrap_or(0.0);
    // Seconds are a division in the original, which is exact.
    number_text(if factor < 1.0 {
        number / (1.0 / factor).round()
    } else {
        number * factor
    })
}

/// The ships a shipyard builds (`$IYARD`, `$YARDARRAY`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shipyard {
    pub guid: String,
    pub ships: Vec<String>,
}

const ASSEMBLY: &str = "/Values/Shipyard/AssemblyOptions";

impl Shipyard {
    /// `LOADSHIPYARDS` (59157) from a file with one shipyard; `guid` when the
    /// document has no `<ModOp>`.
    pub fn read(document: &Document, guid: &str) -> Option<Self> {
        let ships: Vec<String> = document
            .select("//AssemblyOptions/Item/Vehicle")
            .into_iter()
            .filter_map(|node| document.text_content(node))
            .map(|ship| ship.trim().to_owned())
            .collect();
        let guid = document
            .select("//ModOp[@GUID]")
            .first()
            .and_then(|&node| document.attr(node, "GUID"))
            .map_or_else(
                || guid.to_owned(),
                |raw| {
                    guid_list(&raw)
                        .first()
                        .map_or_else(String::new, |token| (*token).to_owned())
                },
            );
        (!ships.is_empty() && !guid.is_empty()).then_some(Self { guid, ships })
    }

    /// `XMLSAVESHIPYARDS` (59173): put `ship` beside its neighbour of the list,
    /// and the text for `ModToolMenu`. Nothing when it is not in the list or
    /// has no neighbour.
    pub fn placement(&self, ship: &str) -> Option<(Vec<ModOpRequest>, String)> {
        let position = self.ships.iter().position(|entry| entry == ship)?;
        let (operation, neighbour) = match position {
            0 => (
                modtool_core::modop_type::ADD_PREV_SIBLING,
                self.ships.get(1)?,
            ),
            _ => (
                modtool_core::modop_type::ADD_NEXT_SIBLING,
                &self.ships[position - 1],
            ),
        };
        let entry = |guid: &str| format!("{ASSEMBLY}/Item[Vehicle='{guid}']");
        let item = format!("<Item><Vehicle>{ship}</Vehicle></Item>");
        let modops = vec![
            ModOpRequest::new(
                modtool_core::modop_type::ADD,
                &self.guid,
                ASSEMBLY,
                item.clone(),
            ),
            ModOpRequest::new(
                modtool_core::modop_type::REMOVE,
                &self.guid,
                &entry(ship),
                "",
            ),
            ModOpRequest::new(operation, &self.guid, &entry(neighbour), item),
        ];
        // 59184: no ";" between the ship and the 0.
        Some((modops, format!("{};{ship}0;{neighbour};", self.guid)))
    }

    /// `SAVESHIPYARDS` (59215): the whole list.
    pub fn replacement(&self) -> ModOpRequest {
        let items: String = self
            .ships
            .iter()
            .map(|ship| format!("<Item><Vehicle>{ship}</Vehicle></Item>"))
            .collect();
        let list = format!("<AssemblyOptions>{items}</AssemblyOptions>");
        ModOpRequest::new(
            modtool_core::modop_type::REPLACE,
            &self.guid,
            ASSEMBLY,
            list,
        )
    }
}

/// `LISTSHIPYARDMODS` (73503): the game's shipyards and those of the mods,
/// given as `(GUID, template)`. 636 is the airship hangar of the Old World
/// since the game gave 635 to the New World.
pub fn list_shipyard_mods(mods: &[(String, String)]) -> Vec<String> {
    let game = ["1010520", "1010521", "101277", "635", "636", "112689"].map(str::to_owned);
    let own = mods
        .iter()
        .filter(|(guid, template)| template == "Shipyard" && !game.contains(guid))
        .map(|(guid, _)| guid.clone());
    game.iter().cloned().chain(own).collect()
}
