//! Attributes of expeditions.

use super::*;

/// One `ExpeditionAttributes/Item` entry (61446–61470).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ExpeditionAttribute {
    /// `Attribute` text (e.g. `Might`, `PerkMale`); `None` for an incomplete
    /// trailing `<Item/>`.
    pub attribute: Option<String>,
    /// `Amount` text; `None` when the source item had no `<Amount>` (e.g.
    /// TradeShip 100438 `Might`).  Kept missing instead of being shifted.
    pub amount: Option<String>,
}

/// `ExpeditionAttribute` section shared by Item and Vehicle editors.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ExpeditionFields {
    /// `BaseMorale`.
    pub base_morale: Option<String>,
    /// `ExpeditionAttributes/Item` list in document order.
    pub attributes: Vec<ExpeditionAttribute>,
    /// `ItemDifficulties` (e.g. `Easy;Average`).  Legacy save always wrote
    /// `Hard`; the port preserves and only writes when changed.
    pub item_difficulties: Option<String>,
    /// `FluffText` GUID.  Legacy save always wrote the description GUID.
    pub fluff_text: Option<String>,
}

impl ExpeditionFields {
    /// Read the standard `Values/ExpeditionAttribute` section.
    pub fn from_values(doc: &Document, values: NodeId) -> Self {
        let mut out = Self::default();
        let Some(section) = doc.child(values, "ExpeditionAttribute") else {
            return out;
        };
        out.base_morale = leaf_value(doc, section, "BaseMorale");
        out.item_difficulties = leaf_value(doc, section, "ItemDifficulties");
        out.fluff_text = leaf_value(doc, section, "FluffText");
        if let Some(list) = doc.child(section, "ExpeditionAttributes") {
            for item in doc.children_named(list, "Item") {
                let attribute = leaf_value(doc, item, "Attribute");
                let amount = leaf_value(doc, item, "Amount");
                if attribute.is_none() && amount.is_none() {
                    // Empty trailing `<Item/>` placeholders are not data.
                    continue;
                }
                out.attributes
                    .push(ExpeditionAttribute { attribute, amount });
            }
        }
        out
    }

    /// Display text for each attribute (`XMLREADEXPEDITION` 61463–61467):
    /// known attributes map to their display name, unknown ones render as
    /// `<<GUID>>`.
    pub fn display_attributes<F: Fn(&str) -> Option<String>>(
        &self,
        name_of: F,
    ) -> Vec<(String, String)> {
        self.attributes
            .iter()
            .filter_map(|entry| {
                let attribute = entry.attribute.as_deref()?;
                let display = match name_of(attribute) {
                    Some(name) if !name.is_empty() => name,
                    _ => format!("<<{attribute}>>"),
                };
                Some((display, entry.amount.clone().unwrap_or_default()))
            })
            .collect()
    }

    /// Return the first six attribute slots in the GUI's fixed six-row form
    /// (values beyond six are preserved in the model but are not editable).
    pub fn six_slots(&self) -> Vec<Option<ExpeditionAttribute>> {
        (0..6)
            .map(|idx| self.attributes.get(idx).cloned())
            .collect()
    }

    fn is_empty(&self) -> bool {
        self.base_morale.is_none()
            && self.attributes.is_empty()
            && self.item_difficulties.is_none()
            && self.fluff_text.is_none()
    }

    pub(super) fn patch(
        &self,
        baseline: &Self,
        doc: &mut Document,
        values: NodeId,
        is_new: bool,
    ) -> EditorResult<bool> {
        let mut changed = false;
        if self == baseline {
            return Ok(false);
        }
        // BaseMorale
        changed |= patch_text(
            doc,
            values,
            &["ExpeditionAttribute"],
            "BaseMorale",
            &self.base_morale,
            &baseline.base_morale,
        )?;
        // Attribute list
        if self.attributes != baseline.attributes {
            // Slots without an amount are not written (56645, 59535).
            let list: Vec<(Option<&str>, Option<&str>)> = self
                .attributes
                .iter()
                .filter(|a| a.amount.as_deref().map_or(0, autoit_int) != 0)
                .map(|a| (a.attribute.as_deref(), a.amount.as_deref()))
                .collect();
            rebuild_item_list(
                doc,
                values,
                &["ExpeditionAttribute", "ExpeditionAttributes"],
                list.is_empty(),
                |doc, parent| {
                    for (attribute, amount) in &list {
                        let item = append_child(doc, parent, "Item")?;
                        if let Some(attribute) = attribute {
                            append_leaf(doc, item, "Attribute", attribute)?;
                        }
                        if let Some(amount) = amount {
                            append_leaf(doc, item, "Amount", amount)?;
                        }
                    }
                    Ok(())
                },
            )?;
            changed = true;
        }
        // ItemDifficulties / FluffText: preserve existing values.  On new
        // assets the legacy defaults (Hard, description GUID) are written by
        // the caller setting them in the model or by `new()`; absent values
        // are not injected into existing assets.
        changed |= patch_text(
            doc,
            values,
            &["ExpeditionAttribute"],
            "ItemDifficulties",
            &self.item_difficulties,
            &baseline.item_difficulties,
        )?;
        changed |= patch_text(
            doc,
            values,
            &["ExpeditionAttribute"],
            "FluffText",
            &self.fluff_text,
            &baseline.fluff_text,
        )?;
        if is_new && self.is_empty() && baseline.is_empty() {
            return Ok(changed);
        }
        Ok(changed)
    }
}

/// One entry of `Cost/Costs` or `Upgradable/UpgradeCost` (51196–51256).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CostItem {
    /// `Ingredient` GUID; may be absent in real data (e.g. AirShip 114166
    /// uses `VectorElement` inheritance instead).
    pub ingredient: Option<String>,
    /// `Amount`; may be absent for placeholder cost entries.
    pub amount: Option<String>,
}

impl CostItem {
    /// Whether the item carries no data at all.
    pub fn is_empty(&self) -> bool {
        self.ingredient.is_none() && self.amount.is_none()
    }
}

/// One entry of `Maintenance/Maintenances` (51245–51255, 59877–59900).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct MaintenanceItem {
    /// `Product` GUID.
    pub product: Option<String>,
    /// `Amount`.
    pub amount: Option<String>,
    /// `InactiveAmount` (only for product `1010017` in the legacy saver).
    pub inactive_amount: Option<String>,
}

impl MaintenanceItem {
    /// Whether the item carries no data at all.
    pub fn is_empty(&self) -> bool {
        self.product.is_none() && self.amount.is_none()
    }
}
