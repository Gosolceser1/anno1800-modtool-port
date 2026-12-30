//! Trade contracts: reading and writing them.

use super::*;

pub(super) fn trade_feature_node(
    document: &Document,
    path: &Path,
) -> Result<NodeId, DocklandsError> {
    let root = modops_root(document, path)?;
    document
        .descendants_named(root, "TradeContractFeature")
        .next()
        .ok_or_else(|| DocklandsError::MissingNode {
            element: "TradeContractFeature".to_owned(),
            context: path.display().to_string(),
        })
}

pub(super) struct RawTraderRow {
    pub(super) guid: Guid,
    pub(super) desc: String,
}

pub(super) struct TraderListScan {
    pub(super) rows: Vec<RawTraderRow>,
    pub(super) warnings: Vec<String>,
    duplicates: BTreeSet<Guid>,
}

/// Lenient trader list scan (`UPDATEDOCKLANDS` 69752).
///
/// A malformed row is skipped with a warning; the list is never truncated at
/// the first malformed trader (the original `ExitLoop` on a missing
/// `TraderDesc` hid every later trader). Duplicate trader GUIDs are reported
/// and later make editing/saving that GUID fail explicitly.
pub(super) fn scan_trader_list(
    document: &Document,
    path: &Path,
) -> Result<TraderListScan, DocklandsError> {
    let feature = trade_feature_node(document, path)?;
    let mut scan = TraderListScan {
        rows: Vec::new(),
        warnings: Vec::new(),
        duplicates: BTreeSet::new(),
    };
    let Some(traders) = document.child(feature, "Traders") else {
        scan.warnings
            .push("TradeContractFeature has no <Traders> element".to_owned());
        return Ok(scan);
    };
    let mut seen: BTreeMap<Guid, usize> = BTreeMap::new();
    for (index, item) in document.children_named(traders, "Item").enumerate() {
        let position = index + 1;
        let name_text = child_text_trimmed(document, item, "TraderName");
        let Some(guid) = name_text.as_deref().and_then(parse_positive_guid_text) else {
            scan.warnings.push(format!(
                "Traders/Item[{position}] has no valid <TraderName>; skipped (value {:?})",
                name_text.unwrap_or_default()
            ));
            continue;
        };
        let desc = child_text_trimmed(document, item, "TraderDesc").unwrap_or_default();
        if desc.is_empty() {
            scan.warnings.push(format!(
                "trader {guid} (Traders/Item[{position}]) has no <TraderDesc>; column 2 is empty"
            ));
        }
        if let Some(first) = seen.get(&guid) {
            scan.duplicates.insert(guid);
            scan.warnings.push(format!(
                "trader GUID {guid} occurs at Traders/Item[{first}] and Traders/Item[{position}]"
            ));
        } else {
            seen.insert(guid, position);
        }
        scan.rows.push(RawTraderRow { guid, desc });
    }
    Ok(scan)
}

/// Strict single-trader read (`SELECTTRADER` 69643).
///
/// Returns the typed record plus non-fatal warnings. Missing/invalid unlock
/// or good GUIDs, duplicate goods and more than 20 goods are hard errors: the
/// legacy reader would reuse a stale `$UNLOCK`, display duplicate slots or
/// silently drop goods beyond slot 19 when saving.
pub(super) fn read_trader_record(
    document: &Document,
    path: &Path,
    guid: Guid,
) -> Result<(TraderRecord, Vec<String>), DocklandsError> {
    let feature = trade_feature_node(document, path)?;
    let traders =
        document
            .child(feature, "Traders")
            .ok_or_else(|| DocklandsError::MissingNode {
                element: "Traders".to_owned(),
                context: format!("TradeContractFeature ({})", path.display()),
            })?;
    let matching: Vec<NodeId> = document
        .children_named(traders, "Item")
        .filter(|item| {
            child_text_trimmed(document, *item, "TraderName")
                .as_deref()
                .and_then(parse_positive_guid_text)
                == Some(guid)
        })
        .collect();
    let item = match matching.as_slice() {
        [] => {
            return Err(DocklandsError::TraderNotFound {
                guid: guid.to_string(),
            });
        }
        [single] => *single,
        _ => {
            return Err(DocklandsError::DuplicateTrader {
                guid: guid.to_string(),
            });
        }
    };
    let mut warnings = Vec::new();
    let desc = child_text_trimmed(document, item, "TraderDesc").unwrap_or_default();
    let icon = child_text_trimmed(document, item, "TraderIcon").filter(|text| !text.is_empty());
    let mood_image =
        child_text_trimmed(document, item, "TraderMoodImage").filter(|text| !text.is_empty());
    let mut levels = Vec::new();
    let mut good_count = 0usize;
    if let Some(trade_levels) = document.child(item, "TradeLevels") {
        for (level_index, level_item) in document.children_named(trade_levels, "Item").enumerate() {
            let position = level_index + 1;
            let unlock_text = child_text_trimmed(document, level_item, "Unlock");
            let Some(unlock) = unlock_text.as_deref().and_then(parse_positive_guid_text) else {
                return Err(DocklandsError::InvalidData {
                    context: format!("trader {guid} TradeLevels/Item[{position}]/Unlock"),
                    message: format!(
                        "expected a positive GUID, found {:?}",
                        unlock_text.unwrap_or_default()
                    ),
                });
            };
            let mut trades = Vec::new();
            if let Some(trades_node) = document.child(level_item, "Trades") {
                for (trade_index, trade_item) in
                    document.children_named(trades_node, "Item").enumerate()
                {
                    let trade_position = trade_index + 1;
                    let good_text = child_text_trimmed(document, trade_item, "Good");
                    let Some(good) = good_text.as_deref().and_then(parse_positive_guid_text) else {
                        return Err(DocklandsError::InvalidData {
                            context: format!(
                                "trader {guid} TradeLevels/Item[{position}]/Trades/Item[{trade_position}]/Good"
                            ),
                            message: format!(
                                "expected a positive GUID, found {:?}",
                                good_text.unwrap_or_default()
                            ),
                        });
                    };
                    good_count += 1;
                    if good_count > MAX_GOODS_PER_TRADER {
                        return Err(DocklandsError::GoodsOverflow {
                            trader: guid.to_string(),
                            count: good_count,
                            max: MAX_GOODS_PER_TRADER,
                        });
                    }
                    let level = child_text_trimmed(document, trade_item, "Level")
                        .map(|text| TradeLevel::parse(&text))
                        .unwrap_or(TradeLevel::Common);
                    trades.push(TradeGoodRecord { good, level });
                }
            } else {
                warnings.push(format!(
                    "trader {guid} TradeLevels/Item[{position}] has no <Trades> element"
                ));
            }
            levels.push(TradeLevelRecord { unlock, trades });
        }
    } else {
        warnings.push(format!("trader {guid} has no <TradeLevels> element"));
    }
    Ok((
        TraderRecord {
            guid,
            desc,
            icon,
            mood_image,
            levels,
        },
        warnings,
    ))
}

pub(super) fn read_transfer_time(document: &Document, feature: NodeId) -> (String, Vec<String>) {
    let mut warnings = Vec::new();
    match child_text_trimmed(document, feature, "TraderTransferTime") {
        Some(raw) => match parse_u64_text(&raw) {
            Some(milliseconds) => (ms_to_min_text(milliseconds), warnings),
            None => {
                warnings.push(format!(
                    "TraderTransferTime {raw:?} is not an unsigned integer; waiting time left empty"
                ));
                (String::new(), warnings)
            }
        },
        None => {
            warnings.push(
                "TradeContractFeature has no <TraderTransferTime>; waiting time left empty"
                    .to_owned(),
            );
            (String::new(), warnings)
        }
    }
}

pub(super) fn read_trade_upgrades(
    document: &Document,
    feature: NodeId,
) -> (TradeUpgrades, Vec<String>) {
    let mut upgrades = TradeUpgrades::default();
    let mut warnings = Vec::new();
    let Some(node) = document.child(feature, "TradeUpgrades") else {
        warnings.push("TradeContractFeature has no <TradeUpgrades> element".to_owned());
        return (upgrades, warnings);
    };
    for rarity in TradeRarity::UI_ORDER {
        let row = upgrades.get_mut(rarity);
        let Some(rarity_node) = document.child(node, rarity.as_str()) else {
            continue;
        };
        let read = |field: &str| -> Option<String> {
            child_text_trimmed(document, rarity_node, field).filter(|text| !text.is_empty())
        };
        row.factor = read("Factor");
        row.needed_amount = read("NeededAmount");
        row.maximum_allowed_goods = read("MaximumAllowedGoods");
    }
    (upgrades, warnings)
}

fn normalize_factor_text(field: &str, raw: &str) -> Result<Option<String>, DocklandsError> {
    let text = raw.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let reject = |reason: &str| DocklandsError::InvalidTradeUpgrade {
        field: field.to_owned(),
        value: raw.to_owned(),
        reason: reason.to_owned(),
    };
    let normalized = text.replace(',', ".");
    if normalized.contains('.') {
        let mut parts = normalized.split('.');
        let whole = parts.next().unwrap_or("");
        let fraction = parts.next().unwrap_or("");
        if parts.next().is_some() {
            return Err(reject("more than one decimal separator"));
        }
        if whole.is_empty() && fraction.is_empty() {
            return Err(reject("no digits"));
        }
        if !whole.bytes().all(|byte| byte.is_ascii_digit())
            || !fraction.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Err(reject("expected a non-negative decimal number"));
        }
        if fraction.is_empty() {
            return Err(reject("missing digits after the decimal separator"));
        }
        if whole.is_empty() {
            Ok(Some(format!("0.{fraction}")))
        } else {
            Ok(Some(normalized))
        }
    } else {
        if !normalized.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(reject("expected a non-negative decimal number"));
        }
        Ok(Some(normalized))
    }
}

fn normalize_integer_text(
    field: &str,
    raw: &str,
    allow_negative: bool,
) -> Result<Option<String>, DocklandsError> {
    let text = raw.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let reject = |reason: &str| DocklandsError::InvalidTradeUpgrade {
        field: field.to_owned(),
        value: raw.to_owned(),
        reason: reason.to_owned(),
    };
    let value: i64 = text.parse().map_err(|_| reject("expected an integer"))?;
    if value < 0 && !allow_negative {
        return Err(reject("expected a non-negative integer"));
    }
    Ok(Some(value.to_string()))
}

/// Apply `SAVEDOCKLANDS`' trade-upgrade updates to the
/// trade-contract document.
///
/// * `Factor` and `NeededAmount` come from the two editable UI columns;
///   `MaximumAllowedGoods` is read at load time and written back unchanged
///   (the original read it into an invisible third control and never wrote
///   it, so the XML value survived; the port makes that explicit).
/// * Empty values remove the element, like `StringLen($CVAL)` false did.
/// * Factors accept a decimal comma and are written with `.`; integers are
///   validated instead of being copied verbatim.
pub(super) fn apply_trade_upgrades(
    document: &mut Document,
    path: &Path,
    upgrades: &TradeUpgrades,
) -> Result<usize, DocklandsError> {
    // Validate every value before editing anything (all-or-nothing write).
    let mut normalized: Vec<(TradeRarity, [Option<String>; 3])> = Vec::new();
    for row in &upgrades.rows {
        let factor = match &row.factor {
            Some(raw) => normalize_factor_text("Factor", raw)?,
            None => None,
        };
        let needed = match &row.needed_amount {
            Some(raw) => normalize_integer_text("NeededAmount", raw, false)?,
            None => None,
        };
        let maximum = match &row.maximum_allowed_goods {
            Some(raw) => normalize_integer_text("MaximumAllowedGoods", raw, true)?,
            None => None,
        };
        normalized.push((row.rarity, [factor, needed, maximum]));
    }
    let feature = trade_feature_node(document, path)?;
    let any_value = normalized
        .iter()
        .any(|(_, values)| values.iter().any(Option::is_some));
    let upgrades_node = match document.child(feature, "TradeUpgrades") {
        Some(node) => node,
        None => {
            if !any_value {
                return Ok(0);
            }
            let node = document.new_element("TradeUpgrades").map_err(edit_error)?;
            append_pretty_child(document, feature, node).map_err(edit_error)?;
            node
        }
    };
    let mut written = 0usize;
    for (rarity, values) in normalized {
        let rarity_node = match document.child(upgrades_node, rarity.as_str()) {
            Some(node) => node,
            None => {
                if values.iter().all(Option::is_none) {
                    continue;
                }
                let node = document.new_element(rarity.as_str()).map_err(edit_error)?;
                append_pretty_child(document, upgrades_node, node).map_err(edit_error)?;
                node
            }
        };
        for (field, value) in ["Factor", "NeededAmount", "MaximumAllowedGoods"]
            .into_iter()
            .zip(values)
        {
            match value {
                Some(value) => {
                    let (changed, removed) =
                        set_unique_child_text(document, rarity_node, field, &value)
                            .map_err(edit_error)?;
                    if changed {
                        written += 1;
                    }
                    written += removed;
                }
                None => {
                    written +=
                        remove_children_named(document, rarity_node, field).map_err(edit_error)?;
                }
            }
        }
    }
    Ok(written)
}
