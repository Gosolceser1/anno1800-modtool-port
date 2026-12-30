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
//! * `XMLGETCOSTSFARMSFACTORIES` ignored cost entries that had an
//!   `Ingredient` but no `Amount` (real templates such as
//!   `601470 [Speicherstadt].xml` contain them). Because `XMLSETCOSTS` then
//!   rewrites the whole `Costs` block, saving silently dropped those entries.
//!   They are now loaded with an empty amount and preserved.
//! * A cost amount of `0` is cleared in the UI (original) — the new model keeps
//!   the ingredient and records the cleared amount.
//! * `XMLSETCOSTS` always emitted four (or six) `<Item>` elements with empty
//!   `<Ingredient/>`/`<Amount/>` children, emitted `Maintenance` even when no
//!   maintenance slot was set, and could write an empty `<Amount/>`. Empty
//!   slots and empty containers are now omitted, so the saved ModOps is clean
//!   and there is no data loss for ingredient-only items.
//! * `XML_GET_COSTS` left UI slots from a previously loaded object untouched
//!   when the new file was shorter. All slots are reset before loading.
//! * `XML_SAVECOSTS` used the non-specific XPath `//Cost/Costs` and created
//!   items with `Item[last()]`; the new writer locates the first `Cost`
//!   element explicitly, replaces `Costs` there and preserves every other
//!   element, attribute, comment and unknown property.
//! * Restore/save used the shared `$COST_XML_FILE` global and could silently
//!   show an error dialog; the new [`CostEditor`] owns its target file and
//!   reports errors as values.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::{Document, NodeId};
use modtool_tools::beautify::BeautifyXml;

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

/// Layout metadata of `CREATECOSTGUI` (68798-68825) for the native GUI port.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CostPanelLayout {
    /// Group box title (translated with `GUI_TRANSLATE("Costs")`).
    pub title: &'static str,
    pub group_offset_x: i32,
    pub group_offset_y: i32,
    pub group_width: i32,
    pub group_height: i32,
    pub icon_size: i32,
    pub amount_width: i32,
    pub amount_height: i32,
    pub restore_bitmap: &'static str,
    pub restore_tooltip: &'static str,
    pub save_bitmap: &'static str,
    pub save_tooltip: &'static str,
}

/// `CREATECOSTGUI` constants (68798-68825).
pub const COST_PANEL_LAYOUT: CostPanelLayout = CostPanelLayout {
    title: "Costs",
    group_offset_x: 0,
    group_offset_y: 0,
    group_width: 212,
    group_height: 164,
    icon_size: 28,
    amount_width: 64,
    amount_height: 27,
    restore_bitmap: "bt_reload.bmp",
    restore_tooltip: "Restore settings",
    save_bitmap: "bt_save.bmp",
    save_tooltip: "Save settings",
};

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
        let clear_limit = limit_ingredients.min(COST_SLOTS);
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
                    if ingredient.is_empty() && amount.is_empty() {
                        continue;
                    }
                    if ingredient.is_empty() {
                        // Original fallback: the slot's default material for
                        // the asset's region (51226-51236).
                        let fallback = if costs.africa {
                            MATERIAL_AFRICA[index]
                        } else {
                            MATERIAL_DEFAULT[index]
                        };
                        costs.ingredients[index].ingredient = fallback.to_owned();
                        costs.ingredients[index].amount = amount;
                    } else {
                        // Fixed: ingredient-only entries are kept (original
                        // ignored them and XMLSETCOSTS then dropped them).
                        costs.ingredients[index].ingredient = ingredient;
                        costs.ingredients[index].amount = amount;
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

        // Zero amounts are cleared in the UI (51239-51244), keeping the
        // ingredient that is still shown in its slot.
        for slot in costs.ingredients.iter_mut().take(clear_limit) {
            if autoit_int(&slot.amount) == 0 {
                slot.amount.clear();
            }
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

/// `String(Int($VAL) / 2)` (source 59886 / 59897): half the maintenance amount
/// for product `1010017`. AutoIt's `/` produces `"1.5"` for odd values; the
/// same spelling is kept for compatibility.
pub fn inactive_amount(amount: &str) -> String {
    let value = autoit_int(amount);
    if value % 2 == 0 {
        (value / 2).to_string()
    } else {
        format!("{}.5", value / 2)
    }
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
        atomic_write(path, &doc.to_bytes()).map_err(|source| CostError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        if beautify {
            BeautifyXml::unlocalized()
                .run(path, false)
                .map_err(|error| CostError::Beautify(error.to_string()))?;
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
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .filter(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().starts_with(wanted))
                .unwrap_or(false)
        })
        .collect();
    candidates.sort();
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

/// AutoIt `Int()` on a string: leading decimal integer, `0` when there is no
/// numeric prefix. Used for the `> 0` and `= 0` tests in the cost functions.
fn autoit_int(raw: &str) -> i64 {
    let trimmed = raw.trim();
    let bytes = trimmed.as_bytes();
    let mut end = 0usize;
    if end < bytes.len() && (bytes[end] == b'+' || bytes[end] == b'-') {
        end += 1;
    }
    let digits_start = end;
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
    }
    if end == digits_start {
        return 0;
    }
    trimmed[..end].parse::<i64>().unwrap_or(0)
}

fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "costs".to_owned());
    let unique = format!(
        ".{file_name}.{}.{}.tmp",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or(0)
    );
    let temp = parent.join(unique);
    let result = (|| -> io::Result<()> {
        fs::write(&temp, bytes)?;
        fs::rename(&temp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autoit_int_and_inactive_amount() {
        assert_eq!(autoit_int("25000"), 25000);
        assert_eq!(autoit_int(" 10abc"), 10);
        assert_eq!(autoit_int("0.9"), 0);
        assert_eq!(autoit_int(""), 0);
        assert_eq!(autoit_int("abc"), 0);
        assert_eq!(inactive_amount("10"), "5");
        assert_eq!(inactive_amount("3"), "1.5");
        assert_eq!(inactive_amount("0"), "0");
        assert_eq!(inactive_amount("-3"), "-1.5");
    }
}
