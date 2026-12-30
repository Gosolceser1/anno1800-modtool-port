//! Mouse actions shared by the main editors: what a right-click clears
//! (`GUIHANDLERCLICK` 52394) and what Alt+click opens
//! (`LOADOBJECTFROMBUTTON` 72090).

use crate::data::loader::LoadedCatalog;
use crate::editors::object_icon::value;

/// `$APPMODE_*`
pub const PRODUCT: i32 = 1;
pub const FARM: i32 = 2;
pub const FACTORY: i32 = 3;
pub const ITEM: i32 = 4;
pub const VEHICLE: i32 = 5;
pub const PUBLIC: i32 = 6;

/// Controls and their new text after a right-click on `var`; empty when the
/// control has no right-click action. A cleared GUID field also means: show
/// `back_factory.bmp` on its button and remove the button's tip.
///
/// The original's -10/-5/-1/-0.1 steps in the Item editor are left out: it
/// never fills the lists of those buttons (38895), so they do nothing there.
pub fn cleared_by_right_click(
    appmode: i32,
    var: &str,
    shift: bool,
) -> Vec<(&'static str, &'static str)> {
    let clear = |vars: &[&'static str]| vars.iter().map(|var| (*var, "")).collect::<Vec<_>>();
    let common = match var {
        "$BTTRIGGERUNHIDEOBJECT" => clear(&[
            "$BTTRIGGERUNHIDEOBJECT",
            "$ITRIGGERUNHIDEOBJECTGUID",
            "$ITRIGGERUNHIDEOBJECT",
        ]),
        // The original clears `$ITRIGGERUNLOCKOBJECT` only and forgets the GUID.
        "$BTTRIGGERUNLOCKOBJECT" => clear(&[
            "$BTTRIGGERUNLOCKOBJECT",
            "$ITRIGGERUNLOCKOBJECTGUID",
            "$ITRIGGERUNLOCKOBJECT",
        ]),
        "$BTTRIGGERUNHIDEPOPULATION" => clear(&[
            "$BTTRIGGERUNHIDEPOPULATION",
            "$ITRIGGERUNHIDEPOPULATIONGUID",
            "$ITRIGGERUNHIDEPOPULATION",
        ]),
        "$BTTRIGGERUNLOCKPOPULATION" => clear(&[
            "$BTTRIGGERUNLOCKPOPULATION",
            "$ITRIGGERUNLOCKPOPULATIONGUID",
            "$ITRIGGERUNLOCKPOPULATION",
        ]),
        _ => Vec::new(),
    };
    if !common.is_empty() {
        return common;
    }
    let own = match (appmode, var) {
        (PRODUCT, "$BTOBJID") => clear(&["$BTOBJID"]),
        (PRODUCT, "$ISTORAGELEVEL") => clear(&["$ISTORAGELEVEL"]),
        (PUBLIC, "$IWAREHOUSEUPGRADE") => {
            vec![
                ("$IWAREHOUSEUPGRADE", "---"),
                ("$IWAREHOUSEUPGRADEGUID", ""),
            ]
        }
        (PUBLIC, "$IPICKINGASSET") => {
            vec![("$IPICKINGASSET", "---"), ("$IPICKINGASSETGUID", "")]
        }
        (ITEM, "$BTADDITIONAL") => clear(&["$IADDITIONALGUID"]),
        (ITEM, "$BTPROVIDEPRODUCT" | "$BTPROVIDEBUILDING") => clear(&[
            "$BTPROVIDEPRODUCT",
            "$IPROVIDEPRODUCTGUID",
            "$BTPROVIDEBUILDING",
            "$IPROVIDEBUILDINGGUID",
        ]),
        (ITEM, "$BTADDFERTILITY") => clear(&["$BTADDFERTILITY", "$IADDFERTILITYGUID"]),
        (ITEM, "$BTREPLACEWORKFORCE") => clear(&["$BTREPLACEWORKFORCE", "$IREPLACEWORKFORCEGUID"]),
        (ITEM, "$BTALLOW1") => clear(&["$BTALLOW1", "$IALLOWGUID1"]),
        (ITEM, "$BTALLOW2") => clear(&["$BTALLOW2", "$IALLOWGUID2"]),
        (ITEM, "$BTALLOW3") => clear(&["$BTALLOW3", "$IALLOWGUID3"]),
        (ITEM, "$BTALLOW4") => clear(&["$BTALLOW4", "$IALLOWGUID4"]),
        (ITEM | VEHICLE | PRODUCT, "$BTEXP1") => clear(&["$BTEXP1", "$IEXP1"]),
        (ITEM | VEHICLE | PRODUCT, "$BTEXP2") => clear(&["$BTEXP2", "$IEXP2"]),
        (ITEM | VEHICLE | PRODUCT, "$BTEXP3") => clear(&["$BTEXP3", "$IEXP3"]),
        (ITEM | VEHICLE | PRODUCT, "$BTEXP4") => clear(&["$BTEXP4", "$IEXP4"]),
        (ITEM | VEHICLE | PRODUCT, "$BTEXP5") => clear(&["$BTEXP5", "$IEXP5"]),
        (ITEM | VEHICLE | PRODUCT, "$BTEXP6") => clear(&["$BTEXP6", "$IEXP6"]),
        // Shift+right-click keeps the good (52643).
        (FACTORY, "$BTTIER1_1") if !shift => {
            clear(&["$IINPUTGUID1", "$IINPUTAMOUNT1", "$IINPUTMAX1"])
        }
        (FACTORY, "$BTTIER1_2") if !shift => {
            clear(&["$IINPUTGUID2", "$IINPUTAMOUNT2", "$IINPUTMAX2"])
        }
        (FACTORY, "$BTTIER0") => clear(&["$IOUTPUTGUID", "$IOUTPUTAMOUNT", "$IOUTPUTMAX"]),
        (FARM, "$BTBOOSTER") => {
            vec![
                ("$IBOOSTERTYPE", ""),
                ("$BTBOOSTER", "---"),
                ("$IBOOSTERGUID", ""),
            ]
        }
        (FARM, "$BTOBJFERTI") => vec![("$BTOBJFERTI", "---"), ("$IOBJFERTIGUID", "")],
        _ => Vec::new(),
    };
    if !own.is_empty() {
        return own;
    }
    if !matches!(appmode, FARM | FACTORY | VEHICLE | PUBLIC) {
        return Vec::new();
    }
    match var {
        "$BTINGREDIENT1" => clear(&["$IINGREDIENTGUID1", "$IAMOUNT1"]),
        "$BTINGREDIENT2" => clear(&["$IINGREDIENTGUID2", "$IAMOUNT2"]),
        "$BTINGREDIENT3" => clear(&["$IINGREDIENTGUID3", "$IAMOUNT3"]),
        "$BTINGREDIENT4" => clear(&["$IINGREDIENTGUID4", "$IAMOUNT4"]),
        // Ships have four ingredients.
        _ if appmode == VEHICLE => Vec::new(),
        "$BTINGREDIENT5" => clear(&["$IINGREDIENTGUID5", "$IAMOUNT5"]),
        "$BTINGREDIENT6" => clear(&["$IINGREDIENTGUID6", "$IAMOUNT6"]),
        "$BTMAINTENANCE1" => clear(&[
            "$BTMAINTENANCE1",
            "$IMAINTENANCEGUID1",
            "$IMAINTENANCEAMOUNT1",
        ]),
        "$BTMAINTENANCE2" => clear(&[
            "$BTMAINTENANCE2",
            "$IMAINTENANCEGUID2",
            "$IMAINTENANCEAMOUNT2",
        ]),
        "$BTOUTPUT" => clear(&["$IOUTPUTGUID"]),
        _ => Vec::new(),
    }
}

/// The object Alt+click on a button with this text opens: menus and
/// production chains open their first building.
pub fn object_behind_button(loaded: Option<&LoadedCatalog>, text: &str) -> Option<String> {
    let guid = text.trim();
    if guid.is_empty() || !guid.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let loaded = loaded?;
    let asset = loaded
        .catalog
        .assets
        .iter()
        .find(|asset| asset.guid == guid)?;
    match asset.template.as_str() {
        "ProductionChain" => value(loaded, guid, &["Values", "ProductionChain", "Building"]),
        "ConstructionCategory" => value(
            loaded,
            guid,
            &[
                "Values",
                "ConstructionCategory",
                "BuildingList",
                "Item",
                "Building",
            ],
        ),
        _ => Some(guid.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn right_click_clears_what_the_original_clears() {
        assert_eq!(
            cleared_by_right_click(FARM, "$BTINGREDIENT5", false),
            [("$IINGREDIENTGUID5", ""), ("$IAMOUNT5", "")]
        );
        assert!(cleared_by_right_click(VEHICLE, "$BTINGREDIENT5", false).is_empty());
        assert!(cleared_by_right_click(PRODUCT, "$BTINGREDIENT1", false).is_empty());
        assert!(cleared_by_right_click(FACTORY, "$BTTIER1_1", true).is_empty());
        assert_eq!(
            cleared_by_right_click(FACTORY, "$BTTIER1_1", false).len(),
            3
        );
        assert_eq!(
            cleared_by_right_click(FARM, "$BTBOOSTER", false)[1],
            ("$BTBOOSTER", "---")
        );
        assert!(cleared_by_right_click(ITEM, "$BTICON", false).is_empty());
    }
}
