//! AutoIt cost-editor backend port (full-port wave 7).
//!
//! Source file: `_research/autoit/AssetEditor.decoded.au3` (SHA-256
//! `0D2723C6…EF22F716`); line ranges refer to that file.
//!
//! Two closely related cost UIs share this backend:
//!
//! * **Farm/Factory/Vehicle/Public cost panel** — `XMLGETCOSTSFARMSFACTORIES`
//!   (51196-51256) loads six ingredient cost slots and two maintenance slots
//!   from the asset XML; `XMLSETCOSTS` (59836-59914) writes them into the
//!   ModOps output (`Cost/Costs/Item`, `Maintenance/Maintenances/Item`,
//!   influence fields).
//! * **Standalone cost dialog** (Docklands and Research editors) —
//!   `XML_GET_COSTS` (68856-68880), `XML_SAVECOSTS` (68888-68910) and the
//!   restore/save actions of `CHECKCOSTS` (68826-68855).
//!
//! `CREATECOSTGUI` (68798-68825) is pure widget creation and belongs to the
//! native Win32 GUI; its label/bitmap/tooltip strings and geometry are
//! documented in [`COST_PANEL_LAYOUT`] for that port.
//!
//! # Fixed original defects
//!
//! * A cost amount of `0` is cleared in the UI (original) — the new model keeps
//!   the ingredient and records the cleared amount.
//! * `XMLSETCOSTS` always emitted four (or six) `<Item>` elements with empty
//!   `<Ingredient/>`/`<Amount/>` children, emitted `Maintenance` even when no
//!   maintenance slot was set, and could write an empty `<Amount/>`. Empty
//!   slots and empty containers are now omitted, so the saved ModOps is clean.
//! * `XML_GET_COSTS` left UI slots from a previously loaded object untouched
//!   when the new file was shorter. All slots are reset before loading.
//! * `XML_SAVECOSTS` used the non-specific XPath `//Cost/Costs` and created
//!   items with `Item[last()]`; the new writer locates the first `Cost`
//!   element explicitly, replaces `Costs` there and preserves every other
//!   element, attribute, comment and unknown property.
//! * Restore/save used the shared `$COST_XML_FILE` global and could silently
//!   show an error dialog; the new [`CostEditor`] owns its target file and
//!   reports errors as values.

use modtool_core::autoit::autoit_int;
use modtool_core::files::atomic_write;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::{Document, NodeId, XmlError};
use modtool_tools::beautify::write_modops;

/// Number of ingredient cost slots (source 51197-51199: six controls).
pub const COST_SLOTS: usize = 6;
/// Number of maintenance slots (source 51200-51202).
pub const MAINTENANCE_SLOTS: usize = 2;
/// Slots written by `XMLSETCOSTS` when `$ALL = 0` (source 59842-59845).
pub const STANDARD_ITEM_SLOTS: usize = 4;
/// GUID of the `InactiveAmount` special case (source 59885 / 59896).
pub const SPECIAL_INACTIVE_PRODUCT: &str = "1010017";
/// `$MATERIALAFRICA` (source 51203).
pub const MATERIAL_AFRICA: [&str; 6] = [
    "1010017", "114356", "114402", "1010207", "1010218", "1010196",
];
/// `$MATERIALMODERATE` / `$MATERIALARCTIC` / `$MATERIALCOLONY01` — the source
/// lists are identical (51204-51206).
pub const MATERIAL_DEFAULT: [&str; 6] = [
    "1010017", "1010196", "1010205", "1010218", "1010207", "1010202",
];

/// One ingredient cost slot.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CostSlot {
    /// `Ingredient` GUID text (empty when unused).
    pub ingredient: String,
    /// `Amount` text (empty when unused, or when the original cleared a zero).
    pub amount: String,
}

impl CostSlot {
    pub fn is_empty(&self) -> bool {
        self.ingredient.trim().is_empty() && self.amount.trim().is_empty()
    }
}

/// What a cost slot shows for the item at `index` (51218-51245): nothing
/// without an amount, a default material without an ingredient, no amount for 0.
pub fn shown_cost(ingredient: &str, amount: &str, africa: bool, index: usize) -> Option<CostSlot> {
    if amount.is_empty() {
        return None;
    }
    let default = if africa {
        MATERIAL_AFRICA[index]
    } else {
        MATERIAL_DEFAULT[index]
    };
    let ingredient = if ingredient.is_empty() {
        default
    } else {
        ingredient
    };
    let amount = if autoit_int(amount) == 0 { "" } else { amount };
    Some(CostSlot {
        ingredient: ingredient.to_owned(),
        amount: amount.to_owned(),
    })
}

/// Copies of the rows of `costs` that no slot shows: 64 objects of the game have more than six.
/// The original loses them when it saves.
pub(crate) fn rows_without_slot(
    document: &mut Document,
    costs: NodeId,
) -> Result<Vec<NodeId>, XmlError> {
    let rows: Vec<NodeId> = (document.children_named(costs, "Item"))
        .skip(COST_SLOTS)
        .collect();
    (rows.into_iter())
        .map(|row| document.clone_subtree(row))
        .collect()
}

/// One maintenance slot.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MaintenanceSlot {
    /// `Product` GUID text.
    pub product: String,
    /// `Amount` text.
    pub amount: String,
}

/// The farm/factory/vehicle/public cost panel model
/// (`XMLGETCOSTSFARMSFACTORIES`, 51196-51256).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FarmFactoryCosts {
    pub ingredients: [CostSlot; COST_SLOTS],
    pub maintenance: [MaintenanceSlot; MAINTENANCE_SLOTS],
    /// `//Values/Building/AssociatedRegions` text.
    pub regions: String,
    /// `$ISAFRICA`: `AssociatedRegions` equals `"Africa"` exactly.
    pub africa: bool,
}

impl Default for FarmFactoryCosts {
    fn default() -> Self {
        Self {
            ingredients: std::array::from_fn(|_| CostSlot::default()),
            maintenance: std::array::from_fn(|_| MaintenanceSlot::default()),
            regions: String::new(),
            africa: false,
        }
    }
}

impl FarmFactoryCosts {
    /// Parse an asset XML fragment/document and load the cost panel with the
    /// default limits (`$LIMIT1 = 6`, `$LIMIT2 = 2`).
    pub fn from_asset_xml(xml: &str) -> Result<Self, CostError> {
        let doc = Document::parse(xml)?;
        Ok(Self::from_document(&doc, COST_SLOTS, MAINTENANCE_SLOTS))
    }

    /// `XMLGETCOSTSFARMSFACTORIES($LIMIT1 = 6, $LIMIT2 = 2)` data part.
    ///
    /// Reads `//Asset/Values/Cost/Costs/Item[n]/Ingredient|Amount` and
    /// `//Asset/Values/Maintenance/Maintenances/Item[n]/Product|Amount` from
    /// the first asset that has a `Values` element. `limit_ingredients` caps
    /// the read slots (the original always reads at least slot 1); a
    /// `limit_maintenance` of `0` disables maintenance loading.
    pub fn from_document(
        doc: &Document,
        limit_ingredients: usize,
        limit_maintenance: usize,
    ) -> Self {
        let mut costs = Self::default();
        let root = doc.root();
        let read_limit = limit_ingredients.clamp(1, COST_SLOTS);
        let mut assets: Vec<NodeId> = Vec::new();
        if let Some(root_element) = doc.root_element()
            && doc.name(root_element) == Some("Asset")
        {
            assets.push(root_element);
        }
        assets.extend(doc.descendants_named(root, "Asset"));

        for asset in assets {
            let Some(values) = doc.child(asset, "Values") else {
                continue;
            };
            if let Some(building) = doc.child(values, "Building") {
                if let Some(regions) = doc.child(building, "AssociatedRegions") {
                    costs.regions = text_of(doc, regions);
                }
                costs.africa = costs.regions == "Africa";
            }
            if let Some(cost) = doc.child(values, "Cost")
                && let Some(costs_node) = doc.child(cost, "Costs")
            {
                let items: Vec<NodeId> = doc
                    .child_elements(costs_node)
                    .filter(|&child| doc.name(child) == Some("Item"))
                    .collect();
                for (index, item) in items.iter().take(read_limit).enumerate() {
                    let ingredient = doc
                        .child_text(*item, "Ingredient")
                        .map(|text| text.trim().to_owned())
                        .unwrap_or_default();
                    let amount = doc
                        .child_text(*item, "Amount")
                        .map(|text| text.trim().to_owned())
                        .unwrap_or_default();
                    if let Some(slot) = shown_cost(&ingredient, &amount, costs.africa, index) {
                        costs.ingredients[index] = slot;
                    }
                }
            }
            if limit_maintenance > 0
                && let Some(maintenance) = doc.child(values, "Maintenance")
                && let Some(maintenances) = doc.child(maintenance, "Maintenances")
            {
                let items: Vec<NodeId> = doc
                    .child_elements(maintenances)
                    .filter(|&child| doc.name(child) == Some("Item"))
                    .take(MAINTENANCE_SLOTS)
                    .collect();
                for (index, item) in items.iter().enumerate() {
                    let product = doc
                        .child_text(*item, "Product")
                        .map(|text| text.trim().to_owned())
                        .unwrap_or_default();
                    if product.is_empty() {
                        continue;
                    }
                    let amount = doc
                        .child_text(*item, "Amount")
                        .map(|text| text.trim().to_owned())
                        .unwrap_or_default();
                    costs.maintenance[index] = MaintenanceSlot { product, amount };
                }
            }
            break;
        }
        costs
    }
}

/// Application mode switch used by `XMLSETCOSTS` (the original compares
/// `$APPMODE` against `$APPMODE_PRODUCT`, `$APPMODE_ITEM` and
/// `$APPMODE_VEHICLE`; farm/factory/public behave like `Other`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CostAppMode {
    Product,
    Item,
    Vehicle,
    #[default]
    Other,
}

impl CostAppMode {
    pub const fn is_vehicle(self) -> bool {
        matches!(self, CostAppMode::Vehicle)
    }

    pub const fn is_product_or_item(self) -> bool {
        matches!(self, CostAppMode::Product | CostAppMode::Item)
    }
}

/// Inputs that `XMLSETCOSTS` reads from controls outside the cost panel.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CostWriteOptions {
    /// `$ALL`: also write slots 5-6 and the maintenance block.
    pub all_six: bool,
    pub app_mode: CostAppMode,
    /// `$IINFLUENCE` (vehicle-mode `InfluenceCostPoints`).
    pub influence_points: String,
    /// `$BTCHOOSEINFLUENCECOSTTYPE`.
    pub influence_cost_type: String,
    /// `$IINFLUENCECOSTPOINTS` (non-product/item mode).
    pub influence_cost_points: String,
}

/// What [`write_modop_costs`] wrote.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CostWriteReport {
    pub items_written: usize,
    pub maintenance_written: usize,
    pub influence_cost_type_written: bool,
    pub influence_cost_points_written: bool,
    /// Human-readable notes about skipped slots or ignored values.
    pub warnings: Vec<String>,
}

/// `XMLSETCOSTS($OUTFILE, $ALL = 0)` (59836-59914) on an in-memory ModOps
/// document: replace `ModOps/ModOp[1]/Asset/Values/Cost` and (when
/// `all_six`) maintain `Maintenance/Maintenances`.
pub fn write_modop_costs(
    doc: &mut Document,
    costs: &FarmFactoryCosts,
    options: &CostWriteOptions,
) -> Result<CostWriteReport, CostError> {
    let root = doc
        .root_element()
        .ok_or(CostError::MissingElement("ModOps"))?;
    if doc.name(root) != Some("ModOps") {
        return Err(CostError::MissingElement("ModOps"));
    }
    let modop = doc
        .child(root, "ModOp")
        .ok_or(CostError::MissingElement("ModOp"))?;
    let asset = doc
        .child(modop, "Asset")
        .ok_or(CostError::MissingElement("Asset"))?;
    let values = doc
        .child(asset, "Values")
        .ok_or(CostError::MissingElement("Values"))?;

    let mut report = CostWriteReport::default();
    let item_limit = if options.all_six {
        COST_SLOTS
    } else {
        STANDARD_ITEM_SLOTS
    };

    // Build the new Cost element.
    let cost = doc.new_element("Cost")?;
    let costs_node = doc.new_element("Costs")?;
    for (index, slot) in costs.ingredients.iter().take(item_limit).enumerate() {
        let ingredient = slot.ingredient.trim();
        let amount = slot.amount.trim();
        if ingredient.is_empty() {
            if !amount.is_empty() {
                report.warnings.push(format!(
                    "cost slot {} has an amount without an ingredient; skipped",
                    index + 1
                ));
            }
            continue;
        }
        let item = doc.new_element("Item")?;
        append_child_text(doc, item, "Ingredient", ingredient)?;
        if !amount.is_empty() {
            append_child_text(doc, item, "Amount", amount)?;
        }
        doc.append_child(costs_node, item)?;
        report.items_written += 1;
    }
    doc.append_child(cost, costs_node)?;

    // Influence fields (source 59846-59849 and 59901-59912).
    let mut influence_points: Option<String> = None;
    if options.app_mode.is_vehicle() && !options.influence_points.trim().is_empty() {
        influence_points = Some(options.influence_points.trim().to_owned());
    }
    let mut influence_cost_type: Option<String> = None;
    if options.all_six && !options.app_mode.is_product_or_item() {
        if !options.influence_cost_type.trim().is_empty() {
            influence_cost_type = Some(options.influence_cost_type.trim().to_owned());
        }
        influence_points = if options.influence_cost_points.trim().is_empty() {
            None
        } else {
            Some(options.influence_cost_points.trim().to_owned())
        };
    }
    if let Some(value) = &influence_cost_type {
        append_child_text(doc, cost, "InfluenceCostType", value)?;
        report.influence_cost_type_written = true;
    }
    if let Some(value) = &influence_points {
        append_child_text(doc, cost, "InfluenceCostPoints", value)?;
        report.influence_cost_points_written = true;
    }

    // Replace Values/Cost (all existing Cost children, like the XPath delete).
    remove_children_named(doc, values, "Cost");
    doc.append_child(values, cost)?;

    // Maintenance (59877-59900) and influence block only run with $ALL > 0.
    if options.all_six {
        let existing_maintenance = doc.child(values, "Maintenance");
        if let Some(maintenance) = existing_maintenance {
            remove_children_named(doc, maintenance, "Maintenances");
        }
        let mut maint_items: Vec<NodeId> = Vec::new();
        for (index, slot) in costs.maintenance.iter().enumerate() {
            let product = slot.product.trim();
            let amount = slot.amount.trim();
            if autoit_int(product) <= 0 {
                if !amount.is_empty() {
                    report.warnings.push(format!(
                        "maintenance slot {} has an amount without a product; skipped",
                        index + 1
                    ));
                }
                continue;
            }
            let item = doc.new_element("Item")?;
            append_child_text(doc, item, "Product", product)?;
            if !amount.is_empty() {
                append_child_text(doc, item, "Amount", amount)?;
                if product == SPECIAL_INACTIVE_PRODUCT {
                    append_child_text(doc, item, "InactiveAmount", &inactive_amount(amount))?;
                }
            }
            maint_items.push(item);
            report.maintenance_written += 1;
        }
        if !maint_items.is_empty() {
            let maintenance = match existing_maintenance {
                Some(node) => node,
                None => {
                    let node = doc.new_element("Maintenance")?;
                    doc.append_child(values, node)?;
                    node
                }
            };
            let maintenances = doc.new_element("Maintenances")?;
            for item in maint_items {
                doc.append_child(maintenances, item)?;
            }
            doc.append_child(maintenance, maintenances)?;
        }
    }

    Ok(report)
}

/// The upkeep of a paused building: half of `amount`, in whole numbers as the game has it. The
/// original writes `1.5` for 3 in some editors (59886) and cuts it off in others (53628).
pub fn inactive_amount(amount: &str) -> String {
    (autoit_int(amount) / 2).to_string()
}

/// The `InactiveAmount` for `amount` of `product` in the `Maintenances` at `list`.
///
/// An entry of the asset keeps its share (or has none), a new one gets half if it costs coins.
/// The original gives half to workforce too (53629), so that a paused building does not let its
/// workers go.
pub fn idle_upkeep(document: &Document, list: &str, product: &str, amount: &str) -> Option<String> {
    let item = format!("{list}/Item[Product='{product}']");
    let old = |field: &str| document.value(&format!("{item}/{field}"));
    if document.select(&item).is_empty() {
        return (product == SPECIAL_INACTIVE_PRODUCT).then(|| inactive_amount(amount));
    }
    let idle = old("InactiveAmount")?;
    let before = autoit_int(&old("Amount").unwrap_or_default());
    let now = autoit_int(amount);
    if now == before {
        return Some(idle);
    }
    Some(match before {
        0 => inactive_amount(amount),
        _ => (now * autoit_int(&idle) / before).to_string(),
    })
}

/// Standalone cost dialog model (`XML_GET_COSTS` 68856-68880).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StandaloneCosts {
    pub ingredients: [CostSlot; COST_SLOTS],
}

/// Result of [`StandaloneCosts::write_document`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StandaloneWriteReport {
    pub items_written: usize,
    /// Slot indices (0-based) whose values were not written.
    pub skipped_slots: Vec<usize>,
    /// Notes about values that were ignored (for example a non-positive amount).
    pub warnings: Vec<String>,
}

impl StandaloneCosts {
    /// Load from a document: `//Costs/Item[n]/Ingredient` and
    /// `//Costs/Item[n]/Amount` for slots 1..=6 of the first `Costs` element.
    /// Slots missing from the file are empty (the original left stale UI
    /// values).
    pub fn from_document(doc: &Document) -> Self {
        Self::from_node(doc, doc.root())
    }

    /// The costs of one asset of a document.
    pub fn from_node(doc: &Document, asset: NodeId) -> Self {
        let mut costs = Self::default();
        let Some(costs_node) = doc.descendants_named(asset, "Costs").next() else {
            return costs;
        };
        let items: Vec<NodeId> = doc
            .child_elements(costs_node)
            .filter(|&child| doc.name(child) == Some("Item"))
            .take(COST_SLOTS)
            .collect();
        for (index, item) in items.iter().enumerate() {
            costs.ingredients[index] = CostSlot {
                ingredient: doc
                    .child_text(*item, "Ingredient")
                    .map(|text| text.trim().to_owned())
                    .unwrap_or_default(),
                amount: doc
                    .child_text(*item, "Amount")
                    .map(|text| text.trim().to_owned())
                    .unwrap_or_default(),
            };
        }
        costs
    }

    /// Read a cost template file (e.g. a Docklands/Research ModOps file).
    pub fn from_file(path: &Path) -> Result<Self, CostError> {
        let bytes = fs::read(path).map_err(|source| CostError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let doc = Document::parse_bytes(&bytes).map_err(|source| CostError::Xml {
            path: path.to_path_buf(),
            source,
        })?;
        Ok(Self::from_document(&doc))
    }

    /// `XML_SAVECOSTS` data part: replace `Cost/Costs` under the first `Cost`
    /// element. Only slots with a numeric ingredient > 0 are written; the
    /// amount is written when numeric > 0 (original `Int($VAL1) > 0`
    /// conditions, 68899-68906).
    pub fn write_document(&self, doc: &mut Document) -> Result<StandaloneWriteReport, CostError> {
        let root = doc.root();
        let cost = doc
            .descendants_named(root, "Cost")
            .next()
            .ok_or(CostError::MissingElement("Cost"))?;
        let mut report = StandaloneWriteReport::default();
        let more = match doc.child(cost, "Costs") {
            Some(costs) => rows_without_slot(doc, costs)?,
            None => Vec::new(),
        };
        // XPath //Cost/Costs removes Costs under every Cost element.
        let all_costs: Vec<NodeId> = doc.descendants_named(root, "Cost").collect();
        for node in all_costs {
            remove_children_named(doc, node, "Costs");
        }
        let costs_node = doc.new_element("Costs")?;
        for (index, slot) in self.ingredients.iter().enumerate() {
            let ingredient = slot.ingredient.trim();
            let amount = slot.amount.trim();
            if autoit_int(ingredient) <= 0 {
                if !ingredient.is_empty() || !amount.is_empty() {
                    report.skipped_slots.push(index);
                }
                continue;
            }
            let item = doc.new_element("Item")?;
            append_child_text(doc, item, "Ingredient", ingredient)?;
            if autoit_int(amount) > 0 {
                append_child_text(doc, item, "Amount", amount)?;
            } else if !amount.is_empty() {
                report.warnings.push(format!(
                    "slot {}: non-positive amount {amount:?} omitted",
                    index + 1
                ));
            }
            doc.append_child(costs_node, item)?;
            report.items_written += 1;
        }
        for row in more {
            doc.append_child(costs_node, row)?;
        }
        doc.append_child(cost, costs_node)?;
        Ok(report)
    }

    /// `XML_SAVECOSTS($XMLFILE, $VERBOSE = 1)` (68888-68910): write the cost
    /// items to `path` atomically and optionally run the `BEAUTIFYXML` pass
    /// the original performs (68908).
    pub fn save_to_file(
        &self,
        path: &Path,
        beautify: bool,
    ) -> Result<StandaloneWriteReport, CostError> {
        let bytes = fs::read(path).map_err(|source| CostError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let mut doc = Document::parse_bytes(&bytes).map_err(|source| CostError::Xml {
            path: path.to_path_buf(),
            source,
        })?;
        let report = self.write_document(&mut doc)?;
        if beautify {
            write_modops(path, &doc.to_string())
                .map_err(|error| CostError::Beautify(error.to_string()))?;
        } else {
            atomic_write(path, &doc.to_bytes()).map_err(|source| CostError::Io {
                path: path.to_path_buf(),
                source,
            })?;
        }
        Ok(report)
    }
}

/// Active standalone cost dialog (`CHECKCOSTS`, 68826-68855 data part).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CostEditor {
    pub costs: StandaloneCosts,
    /// `$COST_XML_FILE`: the file Save writes and Restore rewrites.
    pub file: Option<PathBuf>,
}

impl CostEditor {
    /// `XML_GET_COSTS($XMLFILE, $PARENT)`: load the slots and remember the
    /// file as the current save target.
    pub fn load(&mut self, path: &Path) -> Result<(), CostError> {
        self.costs = StandaloneCosts::from_file(path)?;
        self.file = Some(path.to_path_buf());
        Ok(())
    }

    /// `COST_BT_SAVE` action: `XML_SAVECOSTS($COST_XML_FILE)`.
    pub fn save(&self, beautify: bool) -> Result<StandaloneWriteReport, CostError> {
        let Some(path) = &self.file else {
            return Err(CostError::NoTargetFile);
        };
        self.costs.save_to_file(path, beautify)
    }

    /// `COST_BT_RESTORE` action (68842-68851): load the default object's cost
    /// template and write those costs back to the current target file.
    ///
    /// `default_object` is either a path to an existing file or a GUID prefix
    /// looked up in `templates_dir` (`$G_APPDIR & "\_tAll\" & $DEFOBJECT & "*"`).
    /// The target file (`self.file`) is kept, like `$BACKUP = $COST_XML_FILE`.
    pub fn restore_defaults(
        &mut self,
        default_object: &str,
        templates_dir: &Path,
    ) -> Result<StandaloneWriteReport, CostError> {
        let source = resolve_default_template(default_object, templates_dir)?;
        let defaults = StandaloneCosts::from_file(&source)?;
        self.costs = defaults;
        let Some(path) = self.file.clone() else {
            return Err(CostError::NoTargetFile);
        };
        self.costs.save_to_file(&path, true)
    }

    /// `COSTINGREDIENT` click data part: set `ingredient` at `slot` (keeping
    /// the current amount). Returns `false` for an out-of-range slot.
    pub fn set_ingredient(&mut self, slot: usize, ingredient: &str) -> bool {
        let Some(target) = self.costs.ingredients.get_mut(slot) else {
            return false;
        };
        target.ingredient = ingredient.trim().to_owned();
        true
    }

    /// `SETCOST` data part (68881-68887): set ingredient and amount together.
    pub fn set_cost(&mut self, slot: usize, ingredient: &str, amount: &str) -> bool {
        let Some(target) = self.costs.ingredients.get_mut(slot) else {
            return false;
        };
        target.ingredient = ingredient.trim().to_owned();
        target.amount = amount.trim().to_owned();
        true
    }
}

/// Find the restore template for `default_object`: the path itself when it is
/// an existing file, otherwise the first file in `templates_dir` whose name
/// starts with the GUID prefix (AutoIt `_tAll\<GUID>*`).
pub fn resolve_default_template(
    default_object: &str,
    templates_dir: &Path,
) -> Result<PathBuf, CostError> {
    let direct = Path::new(default_object);
    if direct.is_file() {
        return Ok(direct.to_path_buf());
    }
    let wanted = default_object.trim();
    if wanted.is_empty() {
        return Err(CostError::TemplateNotFound(default_object.to_owned()));
    }
    let entries = fs::read_dir(templates_dir).map_err(|source| CostError::Io {
        path: templates_dir.to_path_buf(),
        source,
    })?;
    let mut candidates: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter(modtool_core::files::is_file)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().starts_with(wanted))
                .unwrap_or(false)
        })
        .collect();
    candidates.sort_by_cached_key(|path| {
        modtool_core::files::windows_order_key(
            &path.file_name().unwrap_or_default().to_string_lossy(),
        )
    });
    candidates
        .into_iter()
        .next()
        .ok_or_else(|| CostError::TemplateNotFound(default_object.to_owned()))
}

/// Errors from the cost backend.
#[derive(Debug, thiserror::Error)]
pub enum CostError {
    #[error("I/O error for {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("XML error in {path}: {source}")]
    Xml {
        path: PathBuf,
        #[source]
        source: modtool_core::asset_xml::XmlError,
    },
    #[error("XML error: {0}")]
    Parse(#[from] modtool_core::asset_xml::XmlError),
    #[error("missing element {0} in cost document")]
    MissingElement(&'static str),
    #[error("no cost target file is set")]
    NoTargetFile,
    #[error("restore template {0:?} was not found")]
    TemplateNotFound(String),
    #[error("beautify failed: {0}")]
    Beautify(String),
}

fn text_of(doc: &Document, node: NodeId) -> String {
    doc.text_content(node)
        .map(|text| text.trim().to_owned())
        .unwrap_or_default()
}

fn append_child_text(
    doc: &mut Document,
    parent: NodeId,
    name: &str,
    text: &str,
) -> Result<NodeId, CostError> {
    let child = doc.new_element(name)?;
    if !text.is_empty() {
        let text_node = doc.new_text(text);
        doc.append_child(child, text_node)?;
    }
    doc.append_child(parent, child)?;
    Ok(child)
}

fn remove_children_named(doc: &mut Document, parent: NodeId, name: &str) {
    let doomed: Vec<NodeId> = doc
        .child_elements(parent)
        .filter(|&child| doc.name(child) == Some(name))
        .collect();
    for child in doomed {
        let _ = doc.remove(child);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_paused_building_keeps_its_share() {
        let xml = "<M><Item><Product>1010017</Product><Amount>50</Amount>\
            <InactiveAmount>30</InactiveAmount></Item><Item><Product>1010052</Product>\
            <Amount>25</Amount></Item></M>";
        let document = Document::parse(xml).unwrap();
        let idle = |product, amount| idle_upkeep(&document, "M", product, amount);
        assert_eq!(idle("1010017", "50").as_deref(), Some("30"));
        assert_eq!(idle("1010017", "101").as_deref(), Some("60"));
        assert_eq!(idle("1010052", "26"), None, "workforce goes home");
        let empty = Document::parse("<M/>").unwrap();
        assert_eq!(
            idle_upkeep(&empty, "M", "1010017", "41").as_deref(),
            Some("20")
        );
        assert_eq!(idle_upkeep(&empty, "M", "1010052", "41"), None);
    }

    #[test]
    fn a_seventh_cost_stays() {
        let rows: String = (1..=7)
            .map(|row| format!("<Item><Ingredient>{row}</Ingredient><Amount>{row}</Amount></Item>"))
            .collect();
        let mut document =
            Document::parse(&format!("<A><Cost><Costs>{rows}</Costs></Cost></A>")).unwrap();
        let mut costs = StandaloneCosts::from_document(&document);
        costs.ingredients[1].amount = "20".to_owned();
        costs.write_document(&mut document).unwrap();
        let amounts: Vec<_> = (document.select("A/Cost/Costs/Item/Amount").into_iter())
            .filter_map(|node| document.text_content(node))
            .collect();
        assert_eq!(amounts, ["1", "20", "3", "4", "5", "6", "7"]);
    }

    #[test]
    fn autoit_int_and_inactive_amount() {
        assert_eq!(autoit_int("25000"), 25000);
        assert_eq!(autoit_int(" 10abc"), 10);
        assert_eq!(autoit_int("0.9"), 0);
        assert_eq!(autoit_int(""), 0);
        assert_eq!(autoit_int("abc"), 0);
        assert_eq!(inactive_amount("10"), "5");
        assert_eq!(inactive_amount("3"), "1");
        assert_eq!(inactive_amount("0"), "0");
        assert_eq!(inactive_amount("-3"), "-1");
    }

    #[test]
    fn default_template_first_match_uses_windows_order() {
        let dir = tempfile::tempdir().unwrap();
        let wanted = "DefaultT";
        for name in ["a", "B1", "b10", "b9", "k", "_u"] {
            fs::write(dir.path().join(format!("{wanted}{name}.xml")), b"<A/>").unwrap();
        }
        assert_eq!(
            resolve_default_template(wanted, dir.path()).unwrap(),
            dir.path().join(format!("{wanted}a.xml"))
        );
    }
}
