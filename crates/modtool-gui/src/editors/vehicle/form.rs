//! The controls of the ship: filling them (`__LOADVEHICLEXML`, 58960) and
//! reading them (`SAVEVEHICLE`, 59389).

use modtool_core::autoit::autoit_int;
use modtool_features::costs::CostSlot;
use modtool_features::ship::Ship;

use super::*;
use crate::editors::object_icon::IconContext;
use crate::editors::product::{expedition_label, parse_list_file_name};
use crate::ui::list_order::compare_names;

/// Values of `$CMESHPLACEMENT` (73582); the first one is shown as "---".
const MESH_PLACEMENTS: [&str; 4] = ["", "OnWaterSlope", "OnWater", "OnTerrain"];
/// Values of `$CPATHPLANNERLAYER` (59829)
const PATH_PLANNERS: [&str; 2] = ["Air", "Water"];
pub(super) const CAN_BE_ATTACKED: &str = "$ATTACKABLEPROPERTIES[5]";

/// `(GUID, shown name)`
pub(super) type Projectile = (String, String);

/// The files of `EditorFiles\Projectile`, sorted by name (73567).
pub(super) fn projectiles(editor_files: Option<&Path>, lang: Lang) -> Vec<Projectile> {
    let Some(files) = editor_files else {
        return Vec::new();
    };
    let mut found: Vec<Projectile> = listed_files(&files.join("Projectile"))
        .iter()
        .filter_map(|file| parse_list_file_name(file))
        .collect();
    let key = |(guid, name): &Projectile| format!("{name}|{guid}");
    found.sort_by(|first, second| compare_names(&key(first), &key(second)));
    for (_, name) in &mut found {
        *name = translate(lang, name);
    }
    found
}

/// Entries of the combo boxes (73566-73585).
pub(super) fn fill_choices(form: &NativeForm, lang: Lang, projectiles: &[Projectile]) {
    let shown = |name: &&str| match *name {
        "" => "---".to_owned(),
        name => translate(lang, name),
    };
    let planners: Vec<String> = PATH_PLANNERS.iter().map(shown).collect();
    form.combo_set_items("$CPATHPLANNERLAYER", &planners, None);
    let meshes: Vec<String> = MESH_PLACEMENTS.iter().map(shown).collect();
    form.combo_set_items("$CMESHPLACEMENT", &meshes, Some(0));
    let mut names = vec!["---".to_owned()];
    names.extend(projectiles.iter().map(|(_, name)| name.clone()));
    form.comboex_set_items("$CPROJECTILE", &names, Some(0));
}

/// `TEXTFORID`
pub(super) fn text_for(texts: &GameTexts, guid: &str) -> String {
    match guid.trim() {
        "" => String::new(),
        guid => texts.text_for_id(guid),
    }
}

/// Input fields and the values of the ship they show.
fn fields(ship: &mut Ship) -> Vec<(String, &mut String)> {
    let mut fields = vec![
        ("$IEXPBASEMORALE".to_owned(), &mut ship.base_morale),
        ("$IINFLUENCE".to_owned(), &mut ship.influence),
        ("$IMAINTENANCE".to_owned(), &mut ship.maintenance),
        ("$INUMITEMSLOTS".to_owned(), &mut ship.socket_count),
        ("$INUMCARGOSLOTS".to_owned(), &mut ship.slot_count),
        ("$ICARGOSTACK".to_owned(), &mut ship.stack_limit),
        ("$ICRAFTINGTIME".to_owned(), &mut ship.crafting_time),
        ("$IFIXEDCARGOGUID".to_owned(), &mut ship.fixed_cargo),
        ("$BTTEMPLATE".to_owned(), &mut ship.template),
    ];
    let lists = [
        ("$VEHICLEPROPERTIES", ship.walking.as_mut_slice()),
        ("$ATTACKERPROPERTIES", ship.attacker.as_mut_slice()),
        ("$ATTACKABLEPROPERTIES", ship.attackable.as_mut_slice()),
    ];
    for (var, values) in lists {
        let values = values.iter_mut().enumerate();
        fields.extend(values.map(|(index, value)| (format!("{var}[{index}]"), value)));
    }
    for (index, cost) in ship.costs.iter_mut().enumerate() {
        let slot = index + 1;
        fields.push((format!("$IINGREDIENTGUID{slot}"), &mut cost.ingredient));
        fields.push((format!("$IAMOUNT{slot}"), &mut cost.amount));
    }
    for (index, (attribute, amount)) in ship.expedition.iter_mut().enumerate() {
        let slot = index + 1;
        fields.push((format!("$IEXPGUID{slot}"), attribute));
        fields.push((format!("$IEXP{slot}"), amount));
    }
    fields
}

pub(super) fn show(
    form: &NativeForm,
    ship: &Ship,
    projectiles: &[Projectile],
    icons: &IconContext,
) {
    for (var, value) in fields(&mut ship.clone()) {
        form.set_text(&var, value);
    }
    let editor_files = icons.resources.editor_files.as_deref();
    for (index, (attribute, _)) in ship.expedition.iter().enumerate() {
        let label = expedition_label(editor_files, attribute, icons.texts);
        form.set_text(&format!("$BTEXP{}", index + 1), &label);
    }
    show_fixed_cargo(form, icons, &ship.fixed_cargo);
    show_costs(form, icons);
    show_can_be_attacked(form);
    let projectile = autoit_int(&ship.projectile);
    let position = projectiles
        .iter()
        .position(|(guid, _)| projectile > 0 && autoit_int(guid) == projectile);
    form.comboex_select("$CPROJECTILE", position.map_or(0, |index| index + 1));
    form.listview_clear("$LSKINS");
    for skin in &ship.skins {
        form.listview_add_row("$LSKINS", &[text_for(icons.texts, skin), skin.clone()]);
    }
    form.set_checked("$CSHIPSELECTABLE", ship.selectable);
    form.set_checked("$CSHIPMULTISELECTABLE", ship.multi_selectable);
    form.set_checked("$CSPECIALMOVEMENTTYPE", ship.airship);
    let mesh = MESH_PLACEMENTS
        .iter()
        .position(|value| *value == ship.mesh_placement);
    form.combo_select("$CMESHPLACEMENT", mesh.unwrap_or(0));
    match PATH_PLANNERS
        .iter()
        .position(|value| *value == ship.path_planner_layer)
    {
        Some(index) => form.combo_select("$CPATHPLANNERLAYER", index),
        None => form.combo_clear_selection("$CPATHPLANNERLAYER"),
    }
}

/// The ship as the controls show it. `loaded` has the values without a
/// control, and those that the choices do not know.
pub(super) fn read(form: &NativeForm, loaded: &Ship, projectiles: &[Projectile]) -> Ship {
    let mut ship = loaded.clone();
    for (var, value) in fields(&mut ship) {
        *value = form.text(&var).trim().to_owned();
    }
    ship.guid = form.text("$IGUID").trim().to_owned();
    ship.name = form.text("$INAME");
    ship.description_guid = form.text("$IGUID_D").trim().to_owned();
    ship.selectable = form.is_checked("$CSHIPSELECTABLE");
    ship.multi_selectable = form.is_checked("$CSHIPMULTISELECTABLE");
    ship.airship = form.is_checked("$CSPECIALMOVEMENTTYPE");
    let unknown = autoit_int(&loaded.projectile) > 0
        && !projectiles
            .iter()
            .any(|(guid, _)| autoit_int(guid) == autoit_int(&loaded.projectile));
    match form.comboex_selected("$CPROJECTILE") {
        Some(index) if index > 0 => ship.projectile.clone_from(&projectiles[index - 1].0),
        _ if unknown => {}
        _ => ship.projectile.clear(),
    }
    let mesh = form.combo_selected("$CMESHPLACEMENT").unwrap_or(0);
    ship.mesh_placement = MESH_PLACEMENTS[mesh].to_owned();
    if let Some(planner) = form.combo_selected("$CPATHPLANNERLAYER") {
        ship.path_planner_layer = PATH_PLANNERS[planner].to_owned();
    }
    ship.skins = (0..form.listview_count("$LSKINS"))
        .map(|row| form.listview_cell("$LSKINS", row, 1))
        .collect();
    ship
}

pub(super) fn show_fixed_cargo(form: &NativeForm, icons: &IconContext, guid: &str) {
    form.set_text("$IFIXEDCARGOGUID", guid);
    let label = match guid {
        "" => translate(icons.lang, "All"),
        guid => text_for(icons.texts, guid),
    };
    form.set_text("$BTFIXEDCARGO", &label);
}

/// Pictures of the ingredients that have an amount (51210).
pub(super) fn show_costs(form: &NativeForm, icons: &IconContext) {
    for slot in 1..=4 {
        let cost = CostSlot {
            ingredient: form.text(&format!("$IINGREDIENTGUID{slot}")),
            amount: form.text(&format!("$IAMOUNT{slot}")),
        };
        let picture = if cost.amount.is_empty() {
            ""
        } else {
            &cost.ingredient
        };
        let button = format!("$BTINGREDIENT{slot}");
        icons.set_png(form, &button, picture, DEFAULT_BACKDROP);
    }
}

/// 59098: red for 0, green for 1.
pub(super) fn show_can_be_attacked(form: &NativeForm) {
    let color = match form.text(CAN_BE_ATTACKED).as_str() {
        "" => COL_BACKCOLOR,
        value if autoit_int(value) == 0 => COL_RED,
        _ => COL_GREEN,
    };
    form.set_bk_color_var(CAN_BE_ATTACKED, Some(color));
}

/// `$BTMODEL` with the object whose model the ship has.
pub(super) fn show_model(form: &NativeForm, texts: &GameTexts, guid: &str) {
    form.set_text("$IMODELGUID", guid);
    form.set_text("$BTMODEL", &text_for(texts, guid));
    form.update_tip("$BTMODEL", guid);
}
