//! Saving, adding and deleting a trader.

use super::*;

/// Result of [`DocklandsController::save_trade_trader`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TradeTraderSave {
    /// Saved trader GUID.
    pub trader: Guid,
    /// `TraderTransferTime` milliseconds written.
    pub transfer_time_ms: u64,
    /// Canonical `M:SS` waiting-time text.
    pub transfer_time_text: String,
    /// Number of unique unlock-trigger groups written.
    pub groups: usize,
    /// Number of goods written.
    pub goods: usize,
    /// Non-fatal warnings (for example a missing trigger file).
    pub warnings: Vec<String>,
}

/// Result of [`DocklandsController::add_trader`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraderAddition {
    /// New trader/name GUID.
    pub guid: Guid,
    /// New description GUID.
    pub desc_guid: Guid,
    /// Stored trader name.
    pub name: String,
    /// Stored description.
    pub description: String,
    /// `data/modgraphics/icons/icon_trader_<clean>.png`.
    pub icon_relative: String,
    /// `data/modgraphics/icons/bgr_trader_<clean>.png`.
    pub mood_relative: String,
    /// Row index selected after the refresh.
    pub selected_index: usize,
}

/// Result of [`DocklandsController::delete_trader`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraderDeletion {
    /// Deleted trader GUID.
    pub guid: Guid,
    /// Number of `<Item>` records removed (duplicates are all removed).
    pub removed_traders: usize,
    /// GUIDs of language-file entries actually removed (sorted; empty when the
    /// trader/description texts were not present).
    pub removed_text_guids: Vec<String>,
}

impl DocklandsController {
    /// `SAVETRADETRADER` (69391): the waiting time and the goods of the selected
    /// trader, grouped by trigger in the order of their first good.
    pub fn save_trade_trader(&mut self) -> Result<TradeTraderSave, DocklandsError> {
        let target = self
            .state
            .current_trader
            .as_ref()
            .map(|record| record.guid)
            .ok_or(DocklandsError::NoTraderSelected)?;
        self.state.goods.validate()?;
        let transfer_ms = min_to_sec(&self.state.transfer_time_text).saturating_mul(1000);

        // Build groups (unique triggers in first-appearance order) and trigger
        // metadata before touching the document.
        let mut order: Vec<Guid> = Vec::new();
        for entry in self.state.goods.slots.iter().flatten() {
            if !order.contains(&entry.unlock) {
                order.push(entry.unlock);
            }
        }
        let mut warnings = Vec::new();
        let mut groups: Vec<(Guid, TradeTriggerInfo, Vec<GoodsEntry>)> = Vec::new();
        for trigger in &order {
            let (info, warning) = self.trigger_info_or_default(*trigger)?;
            if let Some(warning) = warning {
                warnings.push(warning);
            }
            let trades: Vec<GoodsEntry> = self
                .state
                .goods
                .slots
                .iter()
                .flatten()
                .filter(|entry| entry.unlock == *trigger)
                .cloned()
                .collect();
            groups.push((*trigger, info, trades));
        }

        let path = self.config.trade_contract_path();
        let mut document = read_xml_file(&path)?;
        let feature = required_descendant(&document, &path, "TradeContractFeature")?;
        let traders =
            document
                .child(feature, "Traders")
                .ok_or_else(|| DocklandsError::MissingNode {
                    element: "Traders".to_owned(),
                    context: path.display().to_string(),
                })?;
        let matching: Vec<NodeId> = document
            .children_named(traders, "Item")
            .filter(|item| {
                child_text_trimmed(&document, *item, "TraderName")
                    .as_deref()
                    .and_then(parse_positive_guid_text)
                    == Some(target)
            })
            .collect();
        let trader_item = match matching.as_slice() {
            [] => {
                return Err(DocklandsError::TraderNotFound {
                    guid: target.to_string(),
                });
            }
            [single] => *single,
            _ => {
                return Err(DocklandsError::DuplicateTrader {
                    guid: target.to_string(),
                });
            }
        };

        // Waiting time: one TraderTransferTime on TradeContractFeature.
        set_unique_child_text(
            &mut document,
            feature,
            "TraderTransferTime",
            &transfer_ms.to_string(),
        )
        .map_err(edit_error)?;

        // Rebuild TradeLevels in place.
        let trade_levels = match document.child(trader_item, "TradeLevels") {
            Some(node) => {
                let extras: Vec<NodeId> = document
                    .children_named(trader_item, "TradeLevels")
                    .skip(1)
                    .collect();
                for extra in extras {
                    document.remove(extra).map_err(edit_error)?;
                }
                clear_children(&mut document, node).map_err(edit_error)?;
                node
            }
            None => {
                let node = document.new_element("TradeLevels").map_err(edit_error)?;
                append_pretty_child(&mut document, trader_item, node).map_err(edit_error)?;
                node
            }
        };
        for (trigger, info, trades) in &groups {
            let level_item = document.new_element("Item").map_err(edit_error)?;
            append_pretty_child(&mut document, trade_levels, level_item).map_err(edit_error)?;
            if !info.context.is_empty() {
                append_comment_child(
                    &mut document,
                    level_item,
                    &format!("Context: {}", self.names.text_for_id(&info.context)),
                )
                .map_err(edit_error)?;
            }
            if !info.amount.is_empty() {
                append_comment_child(
                    &mut document,
                    level_item,
                    &format!("Amount: {}", info.amount),
                )
                .map_err(edit_error)?;
            }
            if !info.type_name.is_empty() {
                append_comment_child(&mut document, level_item, &info.type_name)
                    .map_err(edit_error)?;
            }
            append_pretty_element(&mut document, level_item, "Unlock", &trigger.to_string())
                .map_err(edit_error)?;
            let trades_node = document.new_element("Trades").map_err(edit_error)?;
            append_pretty_child(&mut document, level_item, trades_node).map_err(edit_error)?;
            for entry in trades {
                let trade_item = document.new_element("Item").map_err(edit_error)?;
                append_pretty_child(&mut document, trades_node, trade_item).map_err(edit_error)?;
                append_pretty_element(&mut document, trade_item, "Good", &entry.good.to_string())
                    .map_err(edit_error)?;
                append_comment_child(
                    &mut document,
                    trade_item,
                    &self.names.text_for_id(&entry.good.to_string()),
                )
                .map_err(edit_error)?;
                if entry.level.needs_element() {
                    append_pretty_element(&mut document, trade_item, "Level", entry.level.as_str())
                        .map_err(edit_error)?;
                }
            }
        }

        write_xml_atomic(&path, &document)?;
        let transfer_time_text = ms_to_min_text(transfer_ms);
        self.state.transfer_time_text = transfer_time_text.clone();
        if let Some(record) = self.state.current_trader.as_mut() {
            record.levels = groups
                .iter()
                .map(|(trigger, _, trades)| TradeLevelRecord {
                    unlock: *trigger,
                    trades: trades
                        .iter()
                        .map(|entry| TradeGoodRecord {
                            good: entry.good,
                            level: entry.level.clone(),
                        })
                        .collect(),
                })
                .collect();
        }
        Ok(TradeTraderSave {
            trader: target,
            transfer_time_ms: transfer_ms,
            transfer_time_text,
            groups: groups.len(),
            goods: self.state.goods.len(),
            warnings,
        })
    }

    /// `ADDTRADER` (69263): create a trader with two new GUIDs, two text
    /// entries, copied default icons and a `TradeContractFeature/Traders/Item`
    /// record, then refresh and select it.
    ///
    /// The GUI's `GETUSERVALUES` "Name|Description" prompt is replaced by
    /// explicit arguments; a missing default-icon template, a missing
    /// `TradeContractFeature`, or an empty name is a structured error (the
    /// original copied nothing silently and still returned success).
    pub fn add_trader(
        &mut self,
        name: &str,
        description: &str,
    ) -> Result<TraderAddition, DocklandsError> {
        let name = name.trim();
        let description = description.trim();
        if name.is_empty() {
            return Err(DocklandsError::InvalidName {
                value: String::new(),
                reason: "trader name is empty".to_owned(),
            });
        }
        let clean = clean_string(name, CleanStringMode::Lower);
        if clean.is_empty() || clean == "." || clean == ".." || clean.trim_matches('_').is_empty() {
            return Err(DocklandsError::InvalidName {
                value: name.to_owned(),
                reason: "name is empty or only underscores after CLEANSTRING".to_owned(),
            });
        }
        let workspace = self.config.workspace_dir.clone();
        let icon_template = workspace.join(TRADER_ICON_TEMPLATE);
        let mood_template = workspace.join(TRADER_MOOD_TEMPLATE);
        for template in [&icon_template, &mood_template] {
            if !template.is_file() {
                return Err(DocklandsError::MissingFile(template.clone()));
            }
        }

        // Validate both XML documents before allocating or writing anything.
        let trade_path = self.config.trade_contract_path();
        let mut trade_document = read_xml_file(&trade_path)?;
        let feature = required_descendant(&trade_document, &trade_path, "TradeContractFeature")?;
        let text_path = self.config.workspace_texts_path();
        let mut text_document = if text_path.is_file() {
            read_xml_file(&text_path)?
        } else {
            new_modops_document()?
        };
        let text_root = modops_root(&text_document, &text_path)?;

        let icon_relative = format!("data/modgraphics/icons/icon_trader_{clean}.png");
        let mood_relative = format!("data/modgraphics/icons/bgr_trader_{clean}.png");
        let guid_name = self
            .registry
            .allocate_for(format!("Docklands trader name ({clean})"))?;
        let guid_desc = self
            .registry
            .allocate_for(format!("Docklands trader description ({clean})"))?;

        let existing_text_modop = text_document.descendants_named(text_root, "ModOp").next();
        let text_modop = match existing_text_modop {
            Some(node) => node,
            None => {
                let node = text_document.new_element("ModOp").map_err(edit_error)?;
                text_document
                    .set_attr(node, "Type", modtool_core::modop_type::ADD)
                    .map_err(edit_error)?;
                text_document
                    .set_attr(node, "Path", "/TextExport/Texts")
                    .map_err(edit_error)?;
                append_pretty_child(&mut text_document, text_root, node).map_err(edit_error)?;
                node
            }
        };
        let stale_texts: Vec<NodeId> = text_document
            .descendants_named(text_root, "Text")
            .filter(|node| {
                text_document
                    .child_text(*node, "GUID")
                    .and_then(|text| parse_guid_text(&text))
                    .is_some_and(|guid| guid == guid_name || guid == guid_desc)
            })
            .collect();
        for stale in stale_texts {
            text_document.remove(stale).map_err(edit_error)?;
        }
        for (guid, text) in [(guid_name, name), (guid_desc, description)] {
            let entry = text_document.new_element("Text").map_err(edit_error)?;
            append_pretty_child(&mut text_document, text_modop, entry).map_err(edit_error)?;
            append_pretty_element(&mut text_document, entry, "GUID", &guid.to_string())
                .map_err(edit_error)?;
            append_pretty_element(&mut text_document, entry, "Text", text).map_err(edit_error)?;
        }

        let traders = match trade_document.child(feature, "Traders") {
            Some(node) => node,
            None => {
                let node = trade_document.new_element("Traders").map_err(edit_error)?;
                append_pretty_child(&mut trade_document, feature, node).map_err(edit_error)?;
                node
            }
        };
        let existing: Vec<NodeId> = trade_document
            .children_named(traders, "Item")
            .filter(|item| {
                child_text_trimmed(&trade_document, *item, "TraderName")
                    .as_deref()
                    .and_then(parse_positive_guid_text)
                    == Some(guid_name)
            })
            .collect();
        for stale in existing {
            trade_document.remove(stale).map_err(edit_error)?;
        }
        let item = trade_document.new_element("Item").map_err(edit_error)?;
        append_pretty_child(&mut trade_document, traders, item).map_err(edit_error)?;
        append_pretty_element(
            &mut trade_document,
            item,
            "TraderName",
            &guid_name.to_string(),
        )
        .map_err(edit_error)?;
        append_pretty_element(
            &mut trade_document,
            item,
            "TraderDesc",
            &guid_desc.to_string(),
        )
        .map_err(edit_error)?;
        append_pretty_element(&mut trade_document, item, "TraderIcon", &icon_relative)
            .map_err(edit_error)?;
        append_pretty_element(&mut trade_document, item, "TraderMoodImage", &mood_relative)
            .map_err(edit_error)?;
        let levels = trade_document
            .new_element("TradeLevels")
            .map_err(edit_error)?;
        append_pretty_child(&mut trade_document, item, levels).map_err(edit_error)?;

        let destinations = [
            workspace.join(&icon_relative),
            workspace.join(&mood_relative),
            self.config.graphics_dir.join(&icon_relative),
            self.config.graphics_dir.join(&mood_relative),
        ];
        let sources = [
            &icon_template,
            &mood_template,
            &icon_template,
            &mood_template,
        ];
        for (source, destination) in sources.into_iter().zip(destinations.iter()) {
            if let Some(parent) = destination.parent() {
                fs::create_dir_all(parent).map_err(|error| io_error(parent, error))?;
            }
            fs::copy(source, destination).map_err(|error| io_error(source, error))?;
        }

        write_xml_atomic(&text_path, &text_document)?;
        write_xml_atomic(&trade_path, &trade_document)?;
        self.names.add_text(&guid_name.to_string(), name);
        self.names.add_text(&guid_desc.to_string(), description);
        self.refresh()?;
        let selection = self.select_trader(guid_name)?;
        Ok(TraderAddition {
            guid: guid_name,
            desc_guid: guid_desc,
            name: name.to_owned(),
            description: description.to_owned(),
            icon_relative,
            mood_relative,
            selected_index: selection.index,
        })
    }

    /// `DELETETRADER($DEL_GUID, $DEL_GUID1)` (69254): remove every
    /// trader item with this GUID, remove the text entries for the trader GUID
    /// and every `TraderDesc` GUID found in those items, then refresh.
    ///
    /// The description GUID(s) come from XML, not from the list's `Desc`
    /// column (the original trusted the column and built an unquoted XPath).
    /// Icon files are kept (shared/may be referenced elsewhere), as in the
    /// original.
    pub fn delete_trader(&mut self, guid: Guid) -> Result<TraderDeletion, DocklandsError> {
        let trade_path = self.config.trade_contract_path();
        let mut trade_document = read_xml_file(&trade_path)?;
        let feature = required_descendant(&trade_document, &trade_path, "TradeContractFeature")?;
        let traders = trade_document.child(feature, "Traders").ok_or_else(|| {
            DocklandsError::MissingNode {
                element: "Traders".to_owned(),
                context: trade_path.display().to_string(),
            }
        })?;
        let matching: Vec<NodeId> = trade_document
            .children_named(traders, "Item")
            .filter(|item| {
                child_text_trimmed(&trade_document, *item, "TraderName")
                    .as_deref()
                    .and_then(parse_positive_guid_text)
                    == Some(guid)
            })
            .collect();
        if matching.is_empty() {
            return Err(DocklandsError::TraderNotFound {
                guid: guid.to_string(),
            });
        }
        let mut text_guids: BTreeSet<String> = BTreeSet::new();
        text_guids.insert(guid.to_string());
        for item in &matching {
            if let Some(desc) = child_text_trimmed(&trade_document, *item, "TraderDesc")
                && !desc.is_empty()
            {
                // Legacy deleted the raw GUID text; accept it even if it is
                // not a canonical number.
                text_guids.insert(desc);
            }
        }
        let removed_traders = matching.len();
        for item in matching {
            trade_document.remove(item).map_err(edit_error)?;
        }
        // Parse and edit the language file before writing either file so a
        // malformed text XML cannot leave the trader deleted with its texts
        // still present.
        let text_path = self.config.workspace_texts_path();
        let mut text_update: Option<(Document, Vec<String>)> = None;
        if text_path.is_file() {
            let mut text_document = read_xml_file(&text_path)?;
            let text_root = modops_root(&text_document, &text_path)?;
            let stale: Vec<NodeId> = text_document
                .descendants_named(text_root, "Text")
                .filter(|node| {
                    text_document
                        .child_text(*node, "GUID")
                        .map(|text| text_guids.contains(text.trim()))
                        .unwrap_or(false)
                })
                .collect();
            let mut removed = Vec::new();
            if !stale.is_empty() {
                for node in stale {
                    if let Some(guid_text) = text_document.child_text(node, "GUID") {
                        removed.push(guid_text.trim().to_owned());
                    }
                    text_document.remove(node).map_err(edit_error)?;
                }
                removed.sort();
                removed.dedup();
            }
            text_update = Some((text_document, removed));
        }
        let removed_text_guids = text_update
            .as_ref()
            .map(|(_, removed)| removed.clone())
            .unwrap_or_default();
        write_xml_atomic(&trade_path, &trade_document)?;
        if let Some((text_document, _)) = text_update
            && !removed_text_guids.is_empty()
        {
            write_xml_atomic(&text_path, &text_document)?;
        }
        self.refresh()?;
        Ok(TraderDeletion {
            guid,
            removed_traders,
            removed_text_guids,
        })
    }
}
