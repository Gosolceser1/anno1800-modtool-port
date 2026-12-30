//! Reading the start options from the mod.

use super::*;

/// Result of [`load_global_start`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobalStartLoad {
    /// State after defaults + `UPDATEGLOBAL`.
    pub state: GlobalSwitchState,
    /// Whether the `0GlobalStart` assets file existed and parsed.
    pub loaded: bool,
    /// Non-fatal problems (malformed XML/amounts/cargo).
    pub warnings: Vec<String>,
    /// `MAXSLOT` used for cargo splitting.
    pub max_slot: u32,
    /// Path that was read.
    pub path: PathBuf,
}

/// `RESETGLOBAL` followed by `UPDATEGLOBAL` (as `CREATEGLOBALGUI` does at
/// 65173–65174) against the saved `0GlobalStart` mod.
///
/// A missing file, absent `Ships`/ship value, or malformed amount leaves the
/// corresponding defaults in place, matching `UPDATEGLOBAL`'s
/// "only assign when the XPath returned a value" behaviour. A present fleet
/// ModOp with an empty `<Ships/>` clears that list (fix; the original could
/// not persist a cleared fleet).
pub fn load_global_start(game_dir: &Path, modtool_first: bool) -> GlobalStartLoad {
    let path = global_mod_assets_path(game_dir, modtool_first, GLOBAL_START_MOD_NAME);
    let max_slot = max_good_transfer_amount(game_dir, modtool_first);
    let mut state = reset_global();
    let mut warnings = Vec::new();
    match fs::read(&path) {
        Ok(bytes) => match Document::parse_bytes(&bytes) {
            Ok(document) => {
                if !document.is_well_formed() {
                    warnings.push(format!(
                        "global start mod {} is not well-formed XML; showing defaults",
                        path.display()
                    ));
                    GlobalStartLoad {
                        state,
                        loaded: false,
                        warnings,
                        max_slot,
                        path,
                    }
                } else {
                    warnings.extend(update_global(&mut state, &document, max_slot));
                    GlobalStartLoad {
                        state,
                        loaded: true,
                        warnings,
                        max_slot,
                        path,
                    }
                }
            }
            Err(error) => {
                warnings.push(format!(
                    "global start mod {} could not be parsed ({error}); showing defaults",
                    path.display()
                ));
                GlobalStartLoad {
                    state,
                    loaded: false,
                    warnings,
                    max_slot,
                    path,
                }
            }
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => GlobalStartLoad {
            state,
            loaded: false,
            warnings,
            max_slot,
            path,
        },
        Err(error) => {
            warnings.push(format!(
                "global start mod {} could not be read ({error}); showing defaults",
                path.display()
            ));
            GlobalStartLoad {
                state,
                loaded: false,
                warnings,
                max_slot,
                path,
            }
        }
    }
}

pub(super) fn modop_nodes(document: &Document) -> Vec<NodeId> {
    document
        .descendants_named(document.root(), "ModOp")
        .collect()
}

pub(super) fn attr_contains(
    document: &Document,
    node: NodeId,
    attribute: &str,
    needle: &str,
) -> bool {
    document
        .attr(node, attribute)
        .is_some_and(|value| value.contains(needle))
}

/// First text of `path` under the first matching ModOp (`$VAL[1]`).
pub(super) fn first_text_under_matching<F>(
    document: &Document,
    modops: &[NodeId],
    predicate: F,
    path: &[&str],
) -> Option<String>
where
    F: Fn(NodeId) -> bool,
{
    for &modop in modops {
        if !predicate(modop) {
            continue;
        }
        if let Some(node) = document.find_path(modop, path)
            && let Some(text) = document.text_content(node)
        {
            return Some(text.trim().to_owned());
        }
    }
    None
}

/// `UPDATEGLOBAL` (64957–65027): apply a `0GlobalStart` document onto
/// `state`, which the caller normally initialised with [`reset_global`].
///
/// The implementation mirrors the original XPath reads:
///
/// * `//ModOp[contains(@Path,'/Plenty/')]/Item/amount` (and `/Medium/`,
///   `/Spare/`) → starting funds; only an unsigned integer is accepted.
/// * `//ModOp[contains(@GUID,'141652')]/@Type` etc. → region checkboxes.
/// * `//ModOp[contains(@Path,'/StartShips/<Fleet>/')]/Ships/Item/Ship` plus
///   `ShipLoad/Item/Product` and `/Amount` → fleet rows. Amounts larger than
///   `max_slot` are split into multiple cargo pairs (65013–65017); an amount
///   requiring more than [`GLOBAL_MAX_CARGO_CHUNKS`] entries is rejected with
///   a warning instead of allocating without bound.
///
/// Malformed values leave the existing/default value in place and are
/// reported in the returned warnings.
pub fn update_global(
    state: &mut GlobalSwitchState,
    document: &Document,
    max_slot: u32,
) -> Vec<String> {
    let mut warnings = Vec::new();
    let modops = modop_nodes(document);
    let max_slot = if max_slot == 0 {
        GLOBAL_DEFAULT_MAX_SLOT
    } else {
        max_slot
    };

    for (needle, kind) in [
        ("/Plenty/", FundKind::Easy),
        ("/Medium/", FundKind::Medium),
        ("/Spare/", FundKind::Hard),
    ] {
        let value = first_text_under_matching(
            document,
            &modops,
            |modop| attr_contains(document, modop, "Path", needle),
            &["Item", "amount"],
        );
        if let Some(text) = value {
            match text.parse::<u32>() {
                Ok(amount) => match kind {
                    FundKind::Easy => state.funds.easy = amount,
                    FundKind::Medium => state.funds.medium = amount,
                    FundKind::Hard => state.funds.hard = amount,
                },
                Err(_) => warnings.push(format!(
                    "global start mod: invalid starting-funds amount {text:?} for {needle}; keeping the current value"
                )),
            }
        }
    }

    let toggle = |needle: &str, path_locked: bool| -> bool {
        modops.iter().any(|&modop| {
            // `//ModOp[contains(@GUID,'…')]/@Type` needs a @Type attribute on
            // the ModOp; the existence of the GUID alone is not enough.
            document.attr(modop, "Type").is_some()
                && attr_contains(document, modop, "GUID", needle)
                && (!path_locked || attr_contains(document, modop, "Path", "Locked"))
        })
    };
    if toggle("141652", false) {
        state.remove_northern = true;
    }
    if toggle("142078", false) {
        state.remove_southern = true;
    }
    if toggle("180025", true) {
        state.enable_new_world = true;
    }
    if toggle("110934", true) {
        state.enable_trelawney = true;
    }
    if toggle("180045", true) {
        state.enable_arctic = true;
    }
    if toggle("112132", true) {
        state.enable_africa = true;
    }

    for kind in FleetKind::ALL {
        let needle = format!("/StartShips/{}/", kind.asset_name());
        let matching: Vec<NodeId> = modops
            .iter()
            .copied()
            .filter(|&modop| attr_contains(document, modop, "Path", &needle))
            .collect();
        if matching.is_empty() {
            // No ModOp for this fleet: keep the defaults from RESETGLOBAL
            // (the original's XPath returned -1 and left the list untouched).
            continue;
        }
        let mut rows: Vec<FleetRow> = Vec::new();
        let mut saw_ships = false;
        for modop in matching {
            let Some(ships) = document.child(modop, "Ships") else {
                continue;
            };
            saw_ships = true;
            for item in document.children_named(ships, "Item") {
                let Some(ship_guid) = document
                    .child(item, "Ship")
                    .and_then(|node| document.text_content(node))
                    .map(|text| text.trim().to_owned())
                    .filter(|text| !text.is_empty())
                else {
                    warnings.push(
                        "global start mod: Ships/Item without a Ship GUID was skipped".to_owned(),
                    );
                    continue;
                };
                let mut cargo = Vec::new();
                if let Some(ship_load) = document.child(item, "ShipLoad") {
                    for load_item in document.children_named(ship_load, "Item") {
                        let product = document
                            .child(load_item, "Product")
                            .and_then(|node| document.text_content(node))
                            .map(|text| text.trim().to_owned());
                        let amount_text = document
                            .child(load_item, "Amount")
                            .and_then(|node| document.text_content(node))
                            .map(|text| text.trim().to_owned());
                        let (Some(product), Some(amount_text)) = (product, amount_text) else {
                            warnings.push(format!(
                                "global start mod: incomplete cargo entry for ship {ship_guid} was skipped"
                            ));
                            continue;
                        };
                        let Ok(amount) = amount_text.parse::<u32>() else {
                            warnings.push(format!(
                                "global start mod: invalid cargo amount {amount_text:?} for product {product:?} on ship {ship_guid} was skipped"
                            ));
                            continue;
                        };
                        if !CargoEntry::new(&product, amount).is_valid() {
                            warnings.push(format!(
                                "global start mod: invalid cargo product {product:?} on ship {ship_guid} was skipped"
                            ));
                            continue;
                        }
                        if u64::from(amount)
                            > u64::from(max_slot) * u64::from(GLOBAL_MAX_CARGO_CHUNKS)
                        {
                            warnings.push(format!(
                                "global start mod: cargo amount {amount} for product {product:?} on ship {ship_guid} exceeds {GLOBAL_MAX_CARGO_CHUNKS} MAXSLOT chunks and was skipped"
                            ));
                            continue;
                        }
                        // 65013–65017: split loads above MAXSLOT into
                        // multiple MAXSLOT entries plus the remainder.
                        let mut remaining = amount;
                        while remaining > max_slot {
                            cargo.push(CargoEntry::new(&product, max_slot));
                            remaining -= max_slot;
                        }
                        if remaining > 0 {
                            cargo.push(CargoEntry::new(&product, remaining));
                        }
                    }
                }
                rows.push(FleetRow::with_cargo(ship_guid, cargo));
            }
        }
        if saw_ships {
            state.fleet_mut(kind).rows = rows;
        } else {
            warnings.push(format!(
                "global start mod: fleet ModOp for {} has no <Ships> element; keeping the default rows",
                kind.asset_name()
            ));
        }
    }

    warnings
}
