//! The controls of the Item editor and the item they show. As in the original
//! the controls hold the item: loading writes them ([`show`]), saving reads
//! them ([`read`]). What no control shows is taken from the loaded item.

use std::sync::OnceLock;

use modtool_core::autoit::autoit_int;
use modtool_features::item::{
    ALLOCATIONS, ExpeditionAttribute, InputAmount, InputBenefit, ItemModel, NeedProvideNeed,
};

use super::lists;
use crate::data::texts::GameTexts;
use crate::editors::product::expedition_label;
use crate::program::resources::Resources;
use crate::tables::item::ITEM_CONTROLS;
use crate::ui::form::{ControlSpec, Lang, translate};
use crate::ui::native::NativeForm;

/// `$ARRRARITIES` (39319).
pub(crate) const RARITIES: [&str; 5] = ["Common", "Uncommon", "Rare", "Epic", "Legendary"];
/// `$G_ITEM_TYPES` (72736), with the type of the item 105522.
const ITEM_TYPES: [&str; 4] = ["Normal", "Specialist", "Animal", "None"];
/// `$ODICTITEMTARGETS` (44296–44314).
const ITEM_TARGET_LABELS: [(&str, &str); 6] = [
    ("2001744", "Special Action"),
    ("501575", "Torpedo"),
    ("2001747", "Military Water"),
    ("501232", "Heal"),
    ("2001748", "Repair"),
    ("500659", "Area Item"),
];
/// `$ITEMACTIONS` (62478), with the action of the item 112551.
const ACTION_COMBO: [&str; 11] = [
    " - ",
    "BUFF_OTHER",
    "PLACE_MINE",
    "NOACTION",
    "KAMIKAZE",
    "ITEM",
    "SHIELD",
    "HEAL_INCIDENT",
    "REPAIR",
    "CHANNEL",
    "SONARPING",
];
/// `$ITEMSCOPES` (62484).
const SCOPE_COMBO: [&str; 5] = [" - ", "SelfRadius", "Self", "TargetRadius", "Target"];
/// `$ITEMTARGETS` (62490).
const TARGET_COMBO: [&str; 7] = [
    " - ", "2001744", "501575", "2001747", "501232", "2001748", "500659",
];
/// Controls disabled by `DELETEACTIONITEMTAB` (74804–74817) / enabled by
/// `CREATEACTIONITEMTAB` (74818–74831).
const ACTION_TAB_CONTROLS: [&str; 12] = [
    "$BTACTIONBUFF",
    "$BTACTIONBUFFPEEK",
    "$IACTIONISDESTROYEDAFTERCOOLDOWN",
    "$IACTIONCANENDITEMACTION",
    "$IACTIONSTOPMOVEMENTONINTERACTION",
    "$IACTIONITEMACTION",
    "$IACTIONTARGET",
    "$IACTIONSCOPE",
    "$IACTIONACTIONDURATION",
    "$IACTIONACTIONCOOLDOWN",
    "$IACTIONCHARGES",
    "$IACTIONACTIONDISTANCE",
];
/// The hidden boxes of the kinds of residents (72763).
pub(crate) const RESIDENT_CHECKBOXES: [&str; 13] = [
    "$CFARMER",
    "$CWORKER",
    "$CARTISAN",
    "$CENGINEER",
    "$CINVESTOR",
    "$CSCHOLAR",
    "$CJOURNALERO",
    "$COBRERO",
    "$CEXPLORER",
    "$CTECHNICIAN",
    "$CSHEPHERD",
    "$CELDER",
    "$CARTISTA",
];

/// The controls of the original, with the artistas in a seventh row of
/// residents. The rows are one pixel closer together for it.
pub(crate) fn controls() -> &'static [ControlSpec] {
    static CONTROLS: OnceLock<Vec<ControlSpec>> = OnceLock::new();
    CONTROLS.get_or_init(|| {
        let mut controls = Vec::with_capacity(ITEM_CONTROLS.len() + 2);
        for spec in ITEM_CONTROLS {
            let mut spec = *spec;
            let row = (spec.rect.y - 166) / 20;
            if super::RESIDENT_LABELS.contains(&spec.var) {
                spec.rect.y -= row;
            }
            controls.push(spec);
            let var = match spec.var {
                "$LBLELDER" => "$LBLARTISTA",
                "$CELDER" => "$CARTISTA",
                _ => continue,
            };
            let mut artista = ControlSpec {
                var,
                text_key: "Artista",
                text_en: "Artista",
                text_de: "Artistas",
                ..spec
            };
            artista.rect.y += 19;
            if var == "$LBLARTISTA" {
                artista.rect.x = 636;
            }
            controls.push(artista);
        }
        controls
    })
}
/// Simple text inputs mapped 1:1 to an `Option<String>` model field.
const OPTION_INPUT_VARS: &[&str] = &[
    "$IPRODUCTIVITY",
    "$IWORKFORCE",
    "$IMAINTENANCEUPGRADE",
    "$IMODULES",
    "$INEEDEDAREA",
    "$IADDFERTILITYGUID",
    "$IEXPBASEMORALE",
    "$ISERVICEDISTANCE",
    "$IPOWERDISTANCE",
    "$IIRRIGATION",
    "$IHEATER",
    "$IREPLACEWORKFORCEGUID",
    "$IMOREVISITOR",
    "$IPIERUPGRADE",
    "$IREPAIRRADIUS",
    "$IREPAIRSPEED",
    "$IWORKFORCEMODIFIERINPERCENT",
    "$IADDITIONALHAPPINESS",
    "$IATTRACTIVITY",
    "$IADDITIONALINCOME",
    "$IWORKINGCONDITIONS",
    "$IRESIDENTSMAX",
    "$IINFLUENCE",
    "$IFIREINC",
    "$IFIREINF",
    "$IILLNESSINC",
    "$IILLNESSINF",
    "$IRIOTINC",
    "$IRIOTINF",
    "$IEXPLOSIONINC",
    "$IARCTICILLNESSINC",
    "$IHAPPINESSINF",
    "$IRESOLVERUNITCOUNTUPGRADE",
    "$IRESOLVERUNITDECREASEUPGRADE",
    "$IATTACKRANGE",
    "$IBASEDAMAGE",
    "$IHEALING",
    "$IACCURACY",
    "$IHITPOINTS",
    "$IRESISTCANNON",
    "$IRESISTBERTA",
    "$IRESISTTORPEDO",
    "$IRESISTSHIPS",
    "$IDAMAGEBUILDING",
    "$IDAMAGESAILSHIP",
    "$IDAMAGESTEAMSHIP",
    "$ISHIPMAINTENANCE",
    "$ITRADEPRICES",
    "$ILOADINGSPEED",
    "$IIGNOREDAMAGE",
    "$IFORWARDSPEED",
    "$IIGNOREWEIGHT",
    "$IPRICE",
    "$IMAXSTACK",
    "$IACTIONACTIONDURATION",
    "$IACTIONACTIONCOOLDOWN",
    "$IACTIONCHARGES",
    "$IACTIONACTIONDISTANCE",
    "$IRARITYWEIGHTUPGRADE_UNCOMMON",
    "$IRARITYWEIGHTUPGRADE_RARE",
    "$IRARITYWEIGHTUPGRADE_EPIC",
    "$IRARITYWEIGHTUPGRADE_LEGENDARY",
    "$IALLOCATIONWEIGHTUPGRADE_GUILDHOUSE",
    "$IALLOCATIONWEIGHTUPGRADE_TOWNHALL",
    "$IALLOCATIONWEIGHTUPGRADE_HARBOROFFICE",
    "$IALLOCATIONWEIGHTUPGRADE_SHIP",
    "$IALLOCATIONWEIGHTUPGRADE_SAILSHIP",
    "$IALLOCATIONWEIGHTUPGRADE_STEAMSHIP",
    "$IALLOCATIONWEIGHTUPGRADE_WARSHIP",
    "$IALLOCATIONWEIGHTUPGRADE_TRADESHIP",
    "$IALLOCATIONWEIGHTUPGRADE_MUSEUM",
    "$IALLOCATIONWEIGHTUPGRADE_ZOO",
    "$ISCRAPAMOUNTLEVELUPGRADE",
];

/// The value behind a simple input.
fn field<'a>(model: &'a mut ItemModel, var: &str) -> Option<&'a mut Option<String>> {
    Some(match var {
        "$IPRODUCTIVITY" => &mut model.factory.productivity,
        "$IWORKFORCE" => &mut model.building.workforce_amount,
        "$IMAINTENANCEUPGRADE" => &mut model.building.maintenance,
        "$IMODULES" => &mut model.module_limit_percent,
        "$INEEDEDAREA" => &mut model.factory.needed_area_percent,
        "$IADDFERTILITYGUID" => &mut model.factory.added_fertility,
        "$IEXPBASEMORALE" => &mut model.expedition.base_morale,
        "$ISERVICEDISTANCE" => &mut model.building.public_service_full_satisfaction_distance,
        "$IPOWERDISTANCE" => &mut model.powerplant_industrialization_range,
        "$IIRRIGATION" => &mut model.irrigation_pipe_capacity,
        "$IHEATER" => &mut model.heater_range,
        "$IREPLACEWORKFORCEGUID" => &mut model.building.replacing_workforce,
        "$IMOREVISITOR" => &mut model.visitor_harbor_spawn_probability,
        "$IPIERUPGRADE" => &mut model.pier_speed,
        "$IREPAIRRADIUS" => &mut model.repair_crane.heal_radius,
        "$IREPAIRSPEED" => &mut model.repair_crane.heal_per_minute,
        "$IWORKFORCEMODIFIERINPERCENT" => &mut model.residence.workforce_modifier_in_percent,
        "$IADDITIONALHAPPINESS" => &mut model.residence.additional_happiness,
        "$IATTRACTIVITY" => &mut model.attractiveness,
        "$IADDITIONALINCOME" => &mut model.residence.tax_modifier_in_percent,
        "$IWORKINGCONDITIONS" => &mut model.population.stress_upgrade,
        "$IRESIDENTSMAX" => &mut model.population.residents_upgrade,
        "$IINFLUENCE" => &mut model.influence_amount,
        "$IHAPPINESSINF" => &mut model.incident_influencer.special_unit_happiness_threshold,
        "$IFIREINC" => &mut model.incident_infectable.fire,
        "$IFIREINF" => &mut model.incident_influencer.fire,
        "$IILLNESSINC" => &mut model.incident_infectable.illness,
        "$IILLNESSINF" => &mut model.incident_influencer.illness,
        "$IRIOTINC" => &mut model.incident_infectable.riot,
        "$IRIOTINF" => &mut model.incident_influencer.riot,
        "$IEXPLOSIONINC" => &mut model.incident_infectable.explosion,
        "$IARCTICILLNESSINC" => &mut model.incident_infectable.arctic_illness,
        "$IRESOLVERUNITCOUNTUPGRADE" => &mut model.building.resolver_unit_count,
        "$IRESOLVERUNITDECREASEUPGRADE" => &mut model.building.resolver_unit_decrease,
        "$IATTACKRANGE" => &mut model.attacker.attack_range,
        "$IBASEDAMAGE" => &mut model.attacker.base_damage,
        "$IHEALING" => &mut model.attackable.self_heal,
        "$IACCURACY" => &mut model.attacker.accuracy,
        "$IHITPOINTS" => &mut model.attackable.max_hitpoints,
        "$IRESISTCANNON" => &mut model.attackable.resist_cannon,
        "$IRESISTBERTA" => &mut model.attackable.resist_big_bertha,
        "$IRESISTTORPEDO" => &mut model.attackable.resist_torpedo,
        "$IRESISTSHIPS" => &mut model.attackable.resist_ships,
        "$IDAMAGEBUILDING" => &mut model.attacker.damage_building,
        "$IDAMAGESAILSHIP" => &mut model.attacker.damage_sail_ship,
        "$IDAMAGESTEAMSHIP" => &mut model.attacker.damage_steam_ship,
        "$ISHIPMAINTENANCE" => &mut model.vehicle.maintainance,
        "$ITRADEPRICES" => &mut model.trade_ship.active_trade_price_in_percent,
        "$ILOADINGSPEED" => &mut model.trade_ship.loading_speed,
        "$IIGNOREDAMAGE" => &mut model.vehicle.ignore_damage_factor,
        "$IFORWARDSPEED" => &mut model.vehicle.forward_speed,
        "$IIGNOREWEIGHT" => &mut model.vehicle.ignore_weight_factor,
        "$IPRICE" => &mut model.item.trade_price,
        "$IMAXSTACK" => &mut model.item.max_stack_size,
        "$IACTIONACTIONDURATION" => &mut model.item_action.action_duration,
        "$IACTIONACTIONCOOLDOWN" => &mut model.item_action.action_cooldown,
        "$IACTIONCHARGES" => &mut model.item_action.charges,
        "$IACTIONACTIONDISTANCE" => &mut model.item_action.action_distance,
        "$IRARITYWEIGHTUPGRADE_UNCOMMON" => &mut model.diving_bell.rarity_uncommon,
        "$IRARITYWEIGHTUPGRADE_RARE" => &mut model.diving_bell.rarity_rare,
        "$IRARITYWEIGHTUPGRADE_EPIC" => &mut model.diving_bell.rarity_epic,
        "$IRARITYWEIGHTUPGRADE_LEGENDARY" => &mut model.diving_bell.rarity_legendary,
        "$IALLOCATIONWEIGHTUPGRADE_GUILDHOUSE" => &mut model.diving_bell.allocation_guild_house,
        "$IALLOCATIONWEIGHTUPGRADE_TOWNHALL" => &mut model.diving_bell.allocation_town_hall,
        "$IALLOCATIONWEIGHTUPGRADE_HARBOROFFICE" => &mut model.diving_bell.allocation_harbor_office,
        "$IALLOCATIONWEIGHTUPGRADE_SHIP" => &mut model.diving_bell.allocation_ship,
        "$IALLOCATIONWEIGHTUPGRADE_SAILSHIP" => &mut model.diving_bell.allocation_sail_ship,
        "$IALLOCATIONWEIGHTUPGRADE_STEAMSHIP" => &mut model.diving_bell.allocation_steam_ship,
        "$IALLOCATIONWEIGHTUPGRADE_WARSHIP" => &mut model.diving_bell.allocation_warship,
        "$IALLOCATIONWEIGHTUPGRADE_TRADESHIP" => &mut model.diving_bell.allocation_tradeship,
        "$IALLOCATIONWEIGHTUPGRADE_MUSEUM" => &mut model.diving_bell.allocation_museum,
        "$IALLOCATIONWEIGHTUPGRADE_ZOO" => &mut model.diving_bell.allocation_zoo,
        "$ISCRAPAMOUNTLEVELUPGRADE" => &mut model.diving_bell.scrap_amount_level,
        _ => return None,
    })
}

/// Checkbox and value behind it.
fn flags(model: &mut ItemModel) -> [(&'static str, &mut bool); 12] {
    let action = &mut model.item_action;
    let kontor = &mut model.kontor;
    [
        (
            "$CINDUSTRIALIZABLEUPGRADE",
            &mut model.provide_industrialization,
        ),
        ("$CSOCKETCOUNTUPGRADE", &mut model.socket_count_upgrade),
        ("$CNATETRELAWNEY", &mut model.nate_trelawney),
        ("$CNATEARCTIC", &mut model.nate_arctic),
        ("$CBLOCKBUYSHARE", &mut kontor.block_buy_share),
        ("$CIGNOREMORALE", &mut kontor.happiness_ignores_morale),
        ("$CBLOCKHOSTILETAKEOVER", &mut kontor.block_hostile_takeover),
        ("$CFLAMETHROWER", &mut model.attacker.flamethrower),
        ("$CACTIVEHEALING", &mut model.attackable.active_healing),
        (
            "$IACTIONISDESTROYEDAFTERCOOLDOWN",
            &mut action.is_destroyed_after_cooldown,
        ),
        ("$IACTIONCANENDITEMACTION", &mut action.can_end_item_action),
        (
            "$IACTIONSTOPMOVEMENTONINTERACTION",
            &mut action.stop_movement_on_interaction,
        ),
    ]
}

/// Combo box, its values and the value behind it.
type Choice<'a> = (
    &'static str,
    &'static [&'static str],
    &'a mut Option<String>,
);

fn choices(model: &mut ItemModel) -> [Choice<'_>; 6] {
    let item = &mut model.item;
    let action = &mut model.item_action;
    [
        ("$CBALLOCATION", &ALLOCATIONS, &mut item.allocation),
        ("$CBRARITY", &RARITIES, &mut item.rarity),
        ("$CBITEMTYPE", &ITEM_TYPES, &mut item.item_type),
        ("$IACTIONITEMACTION", &ACTION_COMBO, &mut action.item_action),
        ("$IACTIONTARGET", &TARGET_COMBO, &mut action.action_target),
        ("$IACTIONSCOPE", &SCOPE_COMBO, &mut action.action_scope),
    ]
}

/// The row a combo box shows for a value, and the value itself if the list does not have it;
/// items without a type are specialists, like in an empty window (72750).
fn choice_row<'a>(var: &str, values: &[&str], value: Option<&'a str>) -> (usize, Option<&'a str>) {
    let value = value.unwrap_or("").trim();
    let known = values
        .iter()
        .position(|entry| entry.eq_ignore_ascii_case(value));
    match known {
        Some(row) => (row, None),
        None if value.is_empty() || value == "-" => (usize::from(var == "$CBITEMTYPE"), None),
        None => (values.len(), Some(value)),
    }
}

/// The value behind the chosen row of a combo box. While the row of the loaded
/// value is chosen, nothing is written that was not there; a known value gets
/// the spelling of the list, as the original writes the entry of its list
/// (56407-56409), so `Airship` of a mod of the original becomes `AirShip`.
fn chosen_value(
    var: &str,
    values: &[&str],
    loaded: Option<&str>,
    selected: usize,
) -> Option<String> {
    let Some(entry) = values.get(selected) else {
        // The row behind the known ones is the loaded value itself.
        return loaded.map(str::to_owned);
    };
    if selected == choice_row(var, values, loaded).0 {
        return match loaded {
            Some(text) if entry.eq_ignore_ascii_case(text.trim()) => Some((*entry).to_owned()),
            _ => loaded.map(str::to_owned),
        };
    }
    // " - " is no action, target or scope.
    (entry.trim() != "-").then(|| (*entry).to_owned())
}

/// What an input shows for a missing value.
fn default_text(var: &str) -> &'static str {
    match var {
        "$IPRICE" => "100000",
        "$IMAXSTACK" => "50",
        // Calculated anew when the supply is filled in (72908, 66778).
        "$IRESIDENTSMAX" => "0",
        _ => "",
    }
}

fn opt(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

fn shown<'a>(value: Option<&'a str>, default: &'a str) -> &'a str {
    value.map_or(default, str::trim)
}

/// `TEXTFORID`, but nothing for no object.
pub(crate) fn text_for(texts: &GameTexts, guid: &str) -> String {
    match guid.trim() {
        "" => String::new(),
        "0" if !texts.contains("0") => String::new(),
        guid => texts.text_for_id(guid),
    }
}

/// `_GUICTRLSETDICTDATA($LBACTIONTARGET, …, $ODICTITEMTARGETS)`
pub(crate) fn show_action_target(form: &NativeForm) {
    let target = form.text("$IACTIONTARGET");
    form.set_text("$LBACTIONTARGET", target_label(&target));
}

/// `$ODICTITEMTARGETS`: the name of a known target, else the text itself.
fn target_label(target: &str) -> &str {
    ITEM_TARGET_LABELS
        .iter()
        .find(|(guid, _)| *guid == target.trim())
        .map_or(target.trim(), |(_, label)| label)
}

/// The picture of `$BTREMOVEMODE` goes with the sign of the amount.
pub(crate) fn show_remove_mode(form: &NativeForm, resources: &Resources) {
    let add = autoit_int(&form.text("$IREMOVEAMOUNT")) > 0;
    let picture = if add { "bt_add.bmp" } else { "bt_remove.bmp" };
    form.set_image("$BTREMOVEMODE", resources, picture);
}

/// `HANDLENATECONTROL` (72697)
pub(crate) fn show_nate_controls(form: &NativeForm) {
    let craftable = form.is_checked("$CNATETRELAWNEY") || form.is_checked("$CNATEARCTIC");
    for var in [
        "$ICRAFTAMOUNT",
        "$LCRAFTITEMS",
        "$BTCRAFTING",
        "$BTCRAFTCLEAR",
        "$BTCRAFTREMOVE",
    ] {
        form.set_enabled_var(var, craftable);
    }
}

/// The entries of all combo boxes (72728-72745).
pub(crate) fn fill_choices(form: &NativeForm, lang: Lang) {
    for (var, values, _) in choices(&mut ItemModel::default()) {
        let translated = matches!(var, "$CBALLOCATION" | "$CBRARITY");
        let entries: Vec<String> = values
            .iter()
            .map(|value| match translated {
                true => translate(lang, value),
                false => (*value).to_owned(),
            })
            .collect();
        let selected = match var {
            "$CBRARITY" => 4,
            _ => choice_row(var, values, None).0,
        };
        form.combo_set_items(var, &entries, Some(selected));
    }
}

/// Buttons that show an object and the hidden field with its number.
pub(crate) const OBJECT_BUTTONS: [(&str, &str); 9] = [
    ("$BTREPLACEWORKFORCE", "$IREPLACEWORKFORCEGUID"),
    ("$BTADDFERTILITY", "$IADDFERTILITYGUID"),
    ("$BTPROVIDEPRODUCT", "$IPROVIDEPRODUCTGUID"),
    ("$BTPROVIDEBUILDING", "$IPROVIDEBUILDINGGUID"),
    ("$BTALLOW1", "$IALLOWGUID1"),
    ("$BTALLOW2", "$IALLOWGUID2"),
    ("$BTALLOW3", "$IALLOWGUID3"),
    ("$BTALLOW4", "$IALLOWGUID4"),
    ("$LREMOVE", "$LREMOVEGUID"),
];

/// The fields that show one entry of a list of the item: the last one, or the
/// own product of the item.
fn single_entries(model: &ItemModel) -> Vec<(&'static str, Option<&str>)> {
    let input = model.factory.input_amounts.last();
    let boost = model.factory.boost_output();
    let need = model.residence.need_provides.last();
    let benefit = model.population.input_benefits.last();
    let mut fields = vec![
        ("$LREMOVEGUID", input.and_then(|e| e.product.as_deref())),
        ("$IREMOVEAMOUNT", input.and_then(|e| e.amount.as_deref())),
        (
            "$IBOOSTOUTPUTAMOUNT",
            boost.and_then(|e| e.amount.as_deref()),
        ),
        (
            "$IBOOSTOUTPUTRATIO",
            boost.and_then(|e| e.additional_output_cycle.as_deref()),
        ),
        (
            "$IPROVIDEBUILDINGGUID",
            need.and_then(|e| e.provided_need.as_deref()),
        ),
        (
            "$IPROVIDEPRODUCTGUID",
            need.and_then(|e| e.substitute_need.as_deref()),
        ),
        (
            "$ISUPPLYAMOUNT",
            benefit.and_then(|e| e.additional_supply.as_deref()),
        ),
        (
            "$IHAPPINESS",
            benefit.and_then(|e| e.additional_happiness.as_deref()),
        ),
        ("$ITAX", benefit.and_then(|e| e.additional_money.as_deref())),
        (
            "$IRESEARCH",
            benefit.and_then(|e| e.additional_research.as_deref()),
        ),
        ("$IPASSIVETRADE", model.passive_trade.probability.as_deref()),
    ];
    let ships = &model.shipyard_assembly_options;
    for (slot, var) in ALLOW_GUIDS.into_iter().enumerate() {
        fields.push((var, ships.get(slot).map(String::as_str)));
    }
    for (slot, (guid, amount)) in EXPEDITION.into_iter().enumerate() {
        let entry = model.expedition.attributes.get(slot);
        fields.push((guid, entry.and_then(|e| e.attribute.as_deref())));
        fields.push((amount, entry.and_then(|e| e.amount.as_deref())));
    }
    fields
}

const ALLOW_GUIDS: [&str; 4] = [
    "$IALLOWGUID1",
    "$IALLOWGUID2",
    "$IALLOWGUID3",
    "$IALLOWGUID4",
];
const EXPEDITION: [(&str, &str); 6] = [
    ("$IEXPGUID1", "$IEXP1"),
    ("$IEXPGUID2", "$IEXP2"),
    ("$IEXPGUID3", "$IEXP3"),
    ("$IEXPGUID4", "$IEXP4"),
    ("$IEXPGUID5", "$IEXP5"),
    ("$IEXPGUID6", "$IEXP6"),
];

/// Write the item into the controls, apart from its number, name, description
/// and icon.
pub(crate) fn show(form: &NativeForm, model: &ItemModel, texts: &GameTexts, resources: &Resources) {
    let mut model = model.clone();
    form.set_text("$BTTEMPLATE", &model.template);
    form.update_tip("$BTTEMPLATE", &format!("Template: {}", model.template));
    for (var, values, value) in choices(&mut model) {
        let (row, own) = choice_row(var, values, value.as_deref());
        form.combo_show_value(var, values.len(), row, own);
    }
    for var in OPTION_INPUT_VARS {
        if let Some(value) = field(&mut model, var) {
            form.set_text(var, shown(value.as_deref(), default_text(var)));
        }
    }
    for (var, checked) in flags(&mut model) {
        form.set_checked(var, *checked);
    }
    for (var, value) in single_entries(&model) {
        form.set_text(var, shown(value, ""));
    }
    for (button, hidden) in OBJECT_BUTTONS {
        form.set_text(button, &text_for(texts, &form.text(hidden)));
    }
    for (slot, (guid, _)) in EXPEDITION.into_iter().enumerate() {
        let label = expedition_label(&form.text(guid), texts);
        form.set_text(&format!("$BTEXP{}", slot + 1), &label);
    }
    let buff = model.item_action.active_buff.as_deref().unwrap_or("");
    form.set_text("$IACTIONBUFF", buff);
    form.set_text("$BTACTIONBUFF", &text_for(texts, buff));
    form.update_tip("$BTACTIONBUFF", buff);
    let target = model.item_action.action_target.as_deref();
    form.set_text("$LBACTIONTARGET", target.map_or("-", target_label));
    let action = model.template == "ItemSpecialAction";
    for var in ACTION_TAB_CONTROLS {
        form.set_enabled_var(var, action);
    }
    lists::show(form, &model, &|guid| text_for(texts, guid));
    // Only for editing.
    for var in [
        "$IBASE",
        "$ICRAFTAMOUNT",
        "$IADDPRODUCT",
        "$ICYCLE",
        "$INEEDAMOUNT",
    ] {
        form.set_text(var, "");
    }
    form.set_checked("$CRANDOMRATIO", false);
    form.set_enabled_var("$IPOWERDISTANCE", true);
    show_remove_mode(form, resources);
    show_nate_controls(form);
}

/// Read the controls. Values that still are as [`show`] writes them stay as
/// loaded, so an unchanged item is saved unchanged.
pub(crate) fn read(form: &NativeForm, loaded: &ItemModel) -> ItemModel {
    let mut model = loaded.clone();
    for (var, values, value) in choices(&mut model) {
        let selected = form.combo_selected(var).unwrap_or(0);
        let chosen = chosen_value(var, values, value.as_deref(), selected);
        *value = chosen;
    }
    for var in OPTION_INPUT_VARS.iter().copied().chain(["$IACTIONBUFF"]) {
        let value = match var {
            "$IACTIONBUFF" => Some(&mut model.item_action.active_buff),
            _ => field(&mut model, var),
        };
        let text = form.text(var);
        if let Some(value) = value
            && text.trim() != shown(value.as_deref(), default_text(var))
        {
            *value = opt(&text);
        }
    }
    for (var, checked) in flags(&mut model) {
        *checked = form.is_checked(var);
    }

    let old = single_entries(loaded);
    let changed = |vars: &[&str]| {
        old.iter()
            .any(|(var, value)| vars.contains(var) && form.text(var).trim() != shown(*value, ""))
    };
    let value = |var: &str| opt(&form.text(var));
    if changed(&["$LREMOVEGUID", "$IREMOVEAMOUNT"]) {
        let inputs = &mut model.factory.input_amounts;
        match value("$LREMOVEGUID") {
            None => inputs.clear(),
            product => {
                inputs.pop();
                inputs.push(InputAmount {
                    product,
                    amount: value("$IREMOVEAMOUNT"),
                });
            }
        }
    }
    if changed(&["$IBOOSTOUTPUTAMOUNT", "$IBOOSTOUTPUTRATIO"]) {
        let (amount, cycle) = (value("$IBOOSTOUTPUTAMOUNT"), value("$IBOOSTOUTPUTRATIO"));
        model.factory.set_boost_output(amount, cycle);
    }
    if changed(&["$IPROVIDEBUILDINGGUID", "$IPROVIDEPRODUCTGUID"]) {
        let needs = &mut model.residence.need_provides;
        needs.pop();
        let need = NeedProvideNeed {
            provided_need: value("$IPROVIDEBUILDINGGUID"),
            substitute_need: value("$IPROVIDEPRODUCTGUID"),
        };
        if need != NeedProvideNeed::default() {
            needs.push(need);
        }
    }
    if changed(&ALLOW_GUIDS) {
        let ships = &mut model.shipyard_assembly_options;
        // The window has four fields, an item may have more ships.
        ships.drain(..ships.len().min(ALLOW_GUIDS.len()));
        ships.splice(0..0, ALLOW_GUIDS.into_iter().filter_map(value));
    }
    if changed(&EXPEDITION.map(|(guid, _)| guid)) || changed(&EXPEDITION.map(|(_, amount)| amount))
    {
        let entries = &mut model.expedition.attributes;
        entries.drain(..entries.len().min(EXPEDITION.len()));
        let slots = EXPEDITION.map(|(guid, amount)| ExpeditionAttribute {
            attribute: value(guid),
            amount: value(amount),
        });
        let used = |slot: &ExpeditionAttribute| *slot != ExpeditionAttribute::default();
        entries.splice(0..0, slots.into_iter().filter(used));
    }

    let benefit = InputBenefit {
        product: None,
        additional_supply: value("$ISUPPLYAMOUNT"),
        additional_happiness: value("$IHAPPINESS"),
        additional_money: value("$ITAX"),
        additional_research: value("$IRESEARCH"),
    };
    lists::read(form, &mut model, &benefit);
    // One value for all goods (56960); goods that differ in the game keep
    // their own until it is changed.
    for good in &mut model.population.input_benefits {
        for (var, old, new) in [
            (
                "$ISUPPLYAMOUNT",
                &mut good.additional_supply,
                &benefit.additional_supply,
            ),
            (
                "$IHAPPINESS",
                &mut good.additional_happiness,
                &benefit.additional_happiness,
            ),
            (
                "$ITAX",
                &mut good.additional_money,
                &benefit.additional_money,
            ),
            (
                "$IRESEARCH",
                &mut good.additional_research,
                &benefit.additional_research,
            ),
        ] {
            if changed(&[var]) {
                old.clone_from(new);
            }
        }
    }
    if changed(&["$IPASSIVETRADE"]) {
        model.passive_trade.probability = value("$IPASSIVETRADE");
    }
    model
}

/// `ZEROITEM()` (52718): empties everything the item does. Name, description,
/// price, stack, rarity, type, allocation, origins and triggers stay.
pub(crate) fn clear(form: &NativeForm, resources: &Resources) {
    let empty = ItemModel::default();
    for var in OPTION_INPUT_VARS {
        if !matches!(*var, "$IPRICE" | "$IMAXSTACK") {
            form.set_text(var, "");
        }
    }
    for (var, _) in single_entries(&empty) {
        form.set_text(var, "");
    }
    for (button, _) in OBJECT_BUTTONS {
        form.set_text(button, "");
    }
    for (var, _) in flags(&mut ItemModel::default()) {
        form.set_checked(var, false);
    }
    for var in [
        "$IACTIONBUFF",
        "$BTACTIONBUFF",
        "$BTEXP1",
        "$BTEXP2",
        "$BTEXP3",
        "$BTEXP4",
        "$BTEXP5",
        "$BTEXP6",
        "$ICYCLE",
        "$IADDPRODUCT",
        "$INEEDAMOUNT",
        "$ICRAFTAMOUNT",
    ] {
        form.set_text(var, "");
    }
    for var in ["$IACTIONITEMACTION", "$IACTIONTARGET", "$IACTIONSCOPE"] {
        form.combo_select(var, 0);
    }
    form.set_text("$LBACTIONTARGET", "-");
    for list in [
        "$LREPLACE",
        "$LGUILDHOUSEACTIONS",
        "$LTARGETLIST",
        "$LNEEDBONUS",
        "$LCRAFTITEMS",
        "$LPASSIVELIST",
        "$LRESIDENTBONUS",
    ] {
        form.listview_clear(list);
    }
    show_remove_mode(form, resources);
    show_nate_controls(form);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_without_a_row_are_shown_as_they_are() {
        let row = |var, value| choice_row(var, &RARITIES, value);
        assert_eq!(row("$CBRARITY", Some("epic")), (3, None));
        assert_eq!(row("$CBRARITY", Some("Quest")), (5, Some("Quest")));
        assert_eq!(row("$CBRARITY", None), (0, None));
        assert_eq!(row("$CBITEMTYPE", Some("")), (1, None));
    }

    #[test]
    fn a_chosen_row_is_saved_in_the_spelling_of_the_game() {
        let chosen =
            |loaded, selected| chosen_value("$CBALLOCATION", &ALLOCATIONS, loaded, selected);
        // A mod of the original has `Airship` (39103); the game has `AirShip`.
        assert_eq!(chosen(Some("Airship"), 7).as_deref(), Some("AirShip"));
        assert_eq!(chosen(Some(" AirShip "), 7).as_deref(), Some("AirShip"));
        // The music pavilion can be chosen; the list of the original ends before it.
        assert_eq!(chosen(Some("Museum"), 13).as_deref(), Some("Pavilion"));
        assert_eq!(
            ALLOCATIONS
                .iter()
                .filter(|name| **name == "Airship")
                .count(),
            0
        );
    }

    #[test]
    fn an_untouched_choice_writes_nothing_new() {
        let chosen =
            |var, values: &[&str], loaded, selected| chosen_value(var, values, loaded, selected);
        // Nothing loaded and the first row still chosen: nothing is written.
        assert_eq!(chosen("$CBALLOCATION", &ALLOCATIONS, None, 0), None);
        assert_eq!(chosen("$CBITEMTYPE", &ITEM_TYPES, None, 1), None);
        assert_eq!(
            chosen("$IACTIONSCOPE", &SCOPE_COMBO, Some("-"), 0).as_deref(),
            Some("-")
        );
        // A value the list does not know stays while its own row is chosen.
        assert_eq!(
            chosen("$CBRARITY", &RARITIES, Some("Quest"), 5).as_deref(),
            Some("Quest")
        );
        assert_eq!(
            chosen("$CBRARITY", &RARITIES, Some("Quest"), 2).as_deref(),
            Some("Rare")
        );
        // " - " takes the action, target or scope away.
        assert_eq!(chosen("$IACTIONSCOPE", &SCOPE_COMBO, Some("Self"), 0), None);
        assert_eq!(
            chosen("$IACTIONSCOPE", &SCOPE_COMBO, Some("Self"), 2).as_deref(),
            Some("Self")
        );
    }
}
