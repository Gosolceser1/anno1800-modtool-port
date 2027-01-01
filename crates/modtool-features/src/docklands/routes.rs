//! Trade routes: LOADTRADEROUTE and SAVETRADEROUTE.

use modtool_core::modop_type::{ADD, REMOVE, REPLACE};

use super::*;

/// Default path of the saved global trade-route settings:
/// `<mods_root>/<sorter>0Global/data/config/export/main/asset/assets.xml`
/// (`$GGTARGET & "\" & SORTER() & "0Global" & $G_ASSETXML`, 59241).
pub fn trade_route_path(mods_root: &Path, modtool_first: bool) -> PathBuf {
    mods_root
        .join(format!("{}0Global", sort_prefix(modtool_first)))
        .join(ASSETS_XML_RELATIVE_PATH)
}

pub(super) fn new_modops_document() -> Result<Document, DocklandsError> {
    Document::parse("<ModOps></ModOps>").map_err(|source| DocklandsError::Xml {
        path: PathBuf::from("<generated ModOps>"),
        source,
    })
}

#[allow(clippy::too_many_arguments)]
fn add_traderoute_modop(
    document: &mut Document,
    root: NodeId,
    op_type: &str,
    guid: Option<Guid>,
    path: &str,
    children: &[(&str, &str)],
) -> Result<NodeId, DocklandsError> {
    let modop = document.new_element("ModOp").map_err(edit_error)?;
    document
        .set_attr(modop, "Type", op_type)
        .map_err(edit_error)?;
    if let Some(guid) = guid {
        document
            .set_attr(modop, "GUID", &guid.to_string())
            .map_err(edit_error)?;
    }
    document.set_attr(modop, "Path", path).map_err(edit_error)?;
    append_pretty_child(document, root, modop).map_err(edit_error)?;
    for (name, value) in children {
        append_pretty_element(document, modop, name, value).map_err(edit_error)?;
    }
    Ok(modop)
}

const TRADE_ROUTE_PATH_PREFIX: &str = "/Values/TradeRouteFeature/TransportationTypes/";
const SHIP_CONTAINER_XPATH: &str = "//Asset[./Template[contains(., 'Ship')]]/Values/ItemContainer";
const SHIP_CONTAINER_XPATH_FIXED: &str = "//Asset[./Template[contains(., 'Ship')] and (../Values/ItemContainer[FixedSlotContent>'0'])]/Values/ItemContainer";
const TRADER_PROFILE_XPATH: &str = "//Asset[./Template='Profile_3rdParty']/Values/Trader";

/// Build the `<ModOps>` document written by `SAVETRADEROUTE` (59273).
///
/// The operation order, target GUIDs and paths are the legacy ones:
///
/// 1. `140011` (`TradeRouteFeature`): Normal/Mail/Oil/Charter transfer and
///    trade-action limits, with the nine-field `ModTool/data` tool state on
///    the first operation;
/// 2. `100660`: `/Values/ItemContainer/StackLimit` ← charter limit;
/// 3. `2001241`: `/Values/BuildingBaseTiles/HarbourConstructionAreaRadius`;
/// 4. an `add` operation on `Profile_3rdParty/Values/Trader` with
///    `TraderItemRerollCosts` and `TraderItemRerollCostIncrease` (the
///    original wrote the latter name twice);
/// 5. when [`TradeRouteSettings::auto_adjust_ship_cargo`] is set, the six
///    stack-limit operations for all ships and for ships with fixed cargo.
pub fn build_traderoute_document(
    settings: &TradeRouteSettings,
) -> Result<Document, DocklandsError> {
    let mut document = new_modops_document()?;
    let root = document
        .root_element()
        .ok_or_else(|| DocklandsError::MissingNode {
            element: "ModOps".to_owned(),
            context: "generated trade-route document".to_owned(),
        })?;
    let normal_max = settings.max_good_transfer_amount_normal.to_string();
    let normal_actions = settings.max_trade_actions_per_station_normal.to_string();
    let oil_max = settings.max_good_transfer_amount_oil.to_string();
    let oil_actions = settings.max_trade_actions_per_station_oil.to_string();
    let charter_max = settings.max_good_transfer_amount_charter.to_string();
    let harbour = settings.harbour_construction_area_radius.to_string();
    let reroll_cost = settings.trader_item_reroll_cost.to_string();
    let reroll_increase = settings.trader_item_reroll_cost_increase.to_string();
    let stack_normal = normal_max.clone();
    let stack_oil = oil_max.clone();

    let replace_ops: [(&str, &str, &str); 10] = [
        (
            "Normal/MaxGoodTransferAmount",
            "MaxGoodTransferAmount",
            &normal_max,
        ),
        (
            "Normal/MaxTradeActionsPerStation",
            "MaxTradeActionsPerStation",
            &normal_actions,
        ),
        (
            "Normal/DefaultGoodTransferAmount",
            "DefaultGoodTransferAmount",
            &normal_max,
        ),
        (
            "Mail/MaxGoodTransferAmount",
            "MaxGoodTransferAmount",
            &normal_max,
        ),
        (
            "Mail/DefaultGoodTransferAmount",
            "DefaultGoodTransferAmount",
            &normal_max,
        ),
        (
            "Mail/MaxTradeActionsPerStation",
            "MaxTradeActionsPerStation",
            &normal_actions,
        ),
        (
            "Oil/MaxGoodTransferAmount",
            "MaxGoodTransferAmount",
            &oil_max,
        ),
        (
            "Oil/DefaultGoodTransferAmount",
            "DefaultGoodTransferAmount",
            &oil_max,
        ),
        (
            "Oil/MaxTradeActionsPerStation",
            "MaxTradeActionsPerStation",
            &oil_actions,
        ),
        (
            "Charter/MaxGoodTransferAmount",
            "MaxGoodTransferAmount",
            &charter_max,
        ),
    ];
    for (index, (relative_path, element, value)) in replace_ops.iter().enumerate() {
        let path = format!("{TRADE_ROUTE_PATH_PREFIX}{relative_path}");
        let modop = add_traderoute_modop(
            &mut document,
            root,
            REPLACE,
            Some(TRADE_ROUTE_FEATURE_GUID),
            &path,
            &[(element, value)],
        )?;
        if index == 0 {
            // `SAVETRADEROUTE` stores its own nine-field data string under
            // `<ModTool><data>` inside the first ModOp.
            let modtool = document.new_element("ModTool").map_err(edit_error)?;
            append_pretty_child(&mut document, modop, modtool).map_err(edit_error)?;
            append_pretty_element(&mut document, modtool, "data", &settings.to_data_string())
                .map_err(edit_error)?;
        }
    }

    add_traderoute_modop(
        &mut document,
        root,
        REPLACE,
        Some(SHIP_TO_RENT_GUID),
        "/Values/ItemContainer/StackLimit",
        &[("StackLimit", &charter_max)],
    )?;
    add_traderoute_modop(
        &mut document,
        root,
        REPLACE,
        Some(BUILDING_BASE_TILES_GUID),
        "/Values/BuildingBaseTiles/HarbourConstructionAreaRadius",
        &[("HarbourConstructionAreaRadius", &harbour)],
    )?;
    add_traderoute_modop(
        &mut document,
        root,
        ADD,
        None,
        TRADER_PROFILE_XPATH,
        &[
            ("TraderItemRerollCosts", &reroll_cost),
            ("TraderItemRerollCostIncrease", &reroll_increase),
        ],
    )?;
    if settings.auto_adjust_ship_cargo {
        for (container_path, stack_limit) in [
            (SHIP_CONTAINER_XPATH, &stack_normal),
            (SHIP_CONTAINER_XPATH_FIXED, &stack_oil),
        ] {
            add_traderoute_modop(
                &mut document,
                root,
                ADD,
                None,
                container_path,
                &[("StackLimit", "999")],
            )?;
            let remove_path = format!("{container_path}/StackLimit");
            add_traderoute_modop(&mut document, root, REMOVE, None, &remove_path, &[])?;
            add_traderoute_modop(
                &mut document,
                root,
                ADD,
                None,
                container_path,
                &[("StackLimit", stack_limit)],
            )?;
        }
    }
    Ok(document)
}

/// `LOADTRADEROUTE` (59239): read the trade-route settings from
/// `path`.
///
/// * Missing file, or a file without a `ModTool/data` value → `Ok(None)`,
///   which the GUI reports as "No saved settings found" only when `$VERBOSE`.
/// * A `ModTool/data` value that is not nine valid fields → structured error
///   (the original silently treated it as "no saved settings").
///
/// The global working XML document is not touched (the original returned
/// early without restoring `$_XMLWORKINGFILE` on two paths).
pub fn load_traderoute(path: &Path) -> Result<Option<TradeRouteSettings>, DocklandsError> {
    if !path.is_file() {
        return Ok(None);
    }
    let document = read_xml_file(path)?;
    let root = modops_root(&document, path)?;
    let mut data = None;
    for modtool in document.descendants_named(root, "ModTool") {
        if let Some(node) = document.child(modtool, "data") {
            let text = document
                .text_content(node)
                .map(|text| text.trim().to_owned())
                .unwrap_or_default();
            if text.is_empty() {
                return Ok(None);
            }
            data = Some(text);
            break;
        }
    }
    let Some(data) = data else {
        return Ok(None);
    };
    Ok(Some(TradeRouteSettings::from_data_string(&data)?))
}

/// `SAVETRADEROUTE` (59273): write the nine settings as ModOps XML.
pub fn save_traderoute(path: &Path, settings: &TradeRouteSettings) -> Result<(), DocklandsError> {
    let document = build_traderoute_document(settings)?;
    write_xml_atomic(path, &document)
}

/// Outcome of writing the `0Global` trade-route mod.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TradeRouteSaveOutcome {
    /// Written `.../assets.xml`.
    pub assets_path: PathBuf,
    /// Written `modtool.tag`.
    pub tag_path: PathBuf,
    /// Mod folder (`<mods_root>/<sorter>0Global`).
    pub package_dir: PathBuf,
}

/// `$BTSAVETRADE` (73801): write the `0Global` mod folder with
/// `modtool.tag` (`[ModTool]` / `Global Settings`) and `assets.xml`.
///
/// The original read `$INAME` and then unconditionally replaced it with
/// `"0Global"`; this port always uses [`TRADE_ROUTE_MOD_NAME`].
pub fn save_traderoute_mod(
    mods_root: &Path,
    modtool_first: bool,
    settings: &TradeRouteSettings,
    overwrite: bool,
) -> Result<TradeRouteSaveOutcome, DocklandsError> {
    let package_dir = mods_root.join(format!(
        "{}{TRADE_ROUTE_MOD_NAME}",
        sort_prefix(modtool_first)
    ));
    if package_dir.exists() && !overwrite {
        return Err(DocklandsError::ModExists(package_dir));
    }
    fs::create_dir_all(&package_dir).map_err(|error| io_error(&package_dir, error))?;
    let tag_path = package_dir.join("modtool.tag");
    let tag = format!("[ModTool]\r\n{GLOBAL_SETTINGS_MOD_TYPE}\r\n");
    write_bytes_atomic(&tag_path, tag.as_bytes())?;
    let assets_path = package_dir.join(ASSETS_XML_RELATIVE_PATH);
    save_traderoute(&assets_path, settings)?;
    Ok(TradeRouteSaveOutcome {
        assets_path,
        tag_path,
        package_dir,
    })
}
