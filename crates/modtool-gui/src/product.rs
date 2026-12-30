//! Product editor data binding to the new Rust engine.
//!
//! Field mapping follows the recovered AutoIt code:
//! * `LOADPRODUCTXML_INTERNAL` (AssetEditor.decoded.au3 50429-50552)
//! * `XMLREADEXPEDITION` (61446-61480)
//! * `GETREGIONSTRING` (48226-48253) / `SETREGIONSTRING`
//! * `UPDATEGUIDLABEL` (50552-50558) / `GETFREEGUID` (57401-57410)
//! * `SAVEPRODUCT` (55985-56238)
//! * `FINDTRIGGERS` trigger-cache reader (63313-63482)
//! * `UPDATEPRODUCTUSAGELIST` / `GETUSAGELISTS` (50560-50578, 47483-47530)
//! * `FARMCREATEWAREHOUSE` (66351-66388), `CHECKWAREHOUSE` (57552-57564),
//!   `UPDATEWAREHOUSE` (57565-57603), `GUICTRLSETPNG` product slot metadata
//!   (49200-49255) — the 20-slot warehouse icon grid
//!
//! Text is resolved from the game text cache (`TEXTFORID`, 44854-44866); the
//! `Name` shown in the editor is the localized object text, not the raw
//! `<Name>` (which is only a fallback id). Editing keeps the new value in the
//! model; [`ProductModel::write_field`] writes it into the tolerant DOM (used
//! by export and tests). Untouched XML nodes are never modified.
//!
//! # Warehouse icon grid (`$MENUARR[0..19]`)
//!
//! `FARMCREATEWAREHOUSE` (66351-66388; called as
//! `FARMCREATEWAREHOUSE($DX, $DY, 4, 5)` at 57625) creates the 4×5 = 20
//! `$MENUARR[0..19]` icon buttons plus `$LPRODUCTLISTS` (`List|ID|Pos`,
//! 66364: column 0 = `TEXTFORID(list GUID)`, column 1 = list GUID used by
//! `FILENAMEWILD`/`UPDATEWAREHOUSE`, column 2 = `Pos` = successor product GUID
//! written by `CHECKWAREHOUSE` and consumed by `SAVEPRODUCT`
//! `addprevsibling`, 56137-56160). The buttons start with
//! `bt_res_empty_good.bmp` (66383) and no data/tip.
//!
//! * [`update_warehouse_grid`] mirrors `UPDATEWAREHOUSE($OFFSET)`
//!   (57565-57603): `offset == -1` or an empty `$PRODUCT_WAREHOUSEARR` cache
//!   reloads the selected list's `//Product` XML ([`WarehouseListPayload`]),
//!   appends the current product GUID (`_ARRAYADD`, 57582), renders the
//!   visible slice shifted by `OFFSET`, inserts the current-product icon
//!   before the row's `Pos` product (57588-57591, shifting later slots),
//!   clears leftover slots to `bt_empty_default.bmp` with data/tip `""`
//!   (57595-57601), and returns `$PRODUCT_WAREHOUSEARR[0]`.
//! * [`check_warehouse_click`] mirrors `CHECKWAREHOUSE($NMSG, $OFFSET)`
//!   (57552-57564): reads the clicked slot's `GUICtrlRead` data, writes it
//!   into the selected row's column 2 (`Pos`), runs `UPDATEWAREHOUSE`, and
//!   returns `$RET`.
//! * `GUICTRLSETPNG($CONTROL, $ID, Default, 1, 0, 1)` (49200-49255) fills the
//!   slot metadata: `GUICtrlSetData($CONTROL, $ID)` (49229) → `GUICtrlRead`
//!   yields the product GUID (or `""` after the clear branch at 57598);
//!   `$TTIP` = `TEXTFORID($ID)` [+ `\r\n` + translated region] + `\r\nGUID: `
//!   + `$ID` (49207-49227); backdrop `back_factory.bmp` by default or
//!   `back_<Region>.bmp` (`Moderate` > `Colony01` > `Arctic` > `Africa`
//!   `StringInStr` priority, 49211-49221), falling back to
//!   `back_factory.bmp` when missing (49234-49236); front image `ICONFORID`
//!   → `$CURRENTICON` (`$DEFCURRENT = 1`, 49230-49243) → backdrop.
//!
//! Source quirks preserved on purpose (see [`update_warehouse_grid`]):
//! `$DEL_ME = _ARRAYSEARCH($PRODUCT_WAREHOUSEARR, $MYGUID)` (57581) is dead
//! code and `_ARRAYADD` appends unconditionally, so the current product is
//! always appended (duplicating it when the XML list already contains it);
//! the clear loop (57596-57600) starts at the final `$T` without adding `$Z`,
//! so a position insertion in a short list (< 20 visible entries) clears the
//! last rendered tail slot; and `If $MENUARR[$T] = 0 Then ExitLoop` (57593)
//! checks control index `T`, so the loop stops after `T = 20` (index 19 is
//! the last written slot; further writes are no-ops).
//!
//! # app.rs wiring notes (Product editor)
//!
//! `app.rs` is owned by the editor owner; this module exposes the complete
//! testable core. Wiring steps:
//!
//! 1. Keep `warehouse_grid: WarehouseGrid`, `warehouse_offset: i32` and
//!    `warehouse_drawn: usize` on `App`. After filling/selecting
//!    `$LPRODUCTLISTS` in `sync_form_from_model`, after product loads/editor
//!    switches and after warehouse list add/import/delete/clear, reset
//!    `warehouse_offset = 0` and call `refresh_warehouse_grid(-1)`.
//! 2. `refresh_warehouse_grid(offset)` resolves the selected row from
//!    `form.listview_selected("$LPRODUCTLISTS")`; column 1 is the list GUID,
//!    column 2 is `Pos`. Build [`WarehouseListPayload`] from
//!    `self.loaded` via [`warehouse_list_products_from_catalog`] (fallback
//!    [`load_warehouse_grid_payload`] for a resolved XML file; missing
//!    asset/file → `WarehouseListPayload::MissingFile(format!("{list_guid}.xml"))`).
//!    Call [`update_warehouse_grid`] with the current `model.guid`, the
//!    selected row's `Pos`, `offset`, `|id| self.texts.text_for_id(id)` and an
//!    `icon_lookup` returning [`WarehouseProductLookup`]:
//!    `region_raw` from [`catalog_region_raw`] (or
//!    `IconLibrary::region(id)`), `region_label` from
//!    [`warehouse_region_label`] + `translate(self.lang, token)`, `icon_path`
//!    from `IconLibrary::icon_path(id)` when the file exists, `current_icon`
//!    from `$CURRENTICON`, `backdrop_exists` from
//!    `resources.res_file(warehouse_region_backdrop(&region_raw)).is_some()`
//!    and `empty_tip` from `translate(self.lang, "empty")`. Store
//!    `warehouse_offset = update.offset as i32`, `warehouse_drawn =
//!    update.return_count`, and surface `update.notice`
//!    (`SHOWINFOMSG("error: missing list file")`).
//! 3. Paint `$MENUARR[0..19]` from `warehouse_grid.slots[i]`:
//!    `Some(slot)` → `form.set_text(var, &slot.button_data)`,
//!    `form.update_tip(var, &slot.tooltip)`, and blend
//!    `slot.icon_path`/`slot.fallback_icon_path` (or the backdrop as front)
//!    over `resources.res_file(&slot.backdrop_file)` with
//!    `modtool_features::icons::blend_icon_over_base_files(base, front,
//!    WAREHOUSE_GRID_ICON_SIZE, WAREHOUSE_GRID_ICON_SIZE)` →
//!    `RgbaImage::from_raw` → `form.set_image_rgba(var, &image)` (fallback
//!    `form.set_image` with the backdrop or `WAREHOUSE_EMPTY_IMAGE`). `None`
//!    → `form.set_text(var, "")`, `form.update_tip(var, "")`,
//!    `form.set_image(var, &resources, WAREHOUSE_EMPTY_IMAGE)`.
//! 4. `handle_notify` for `$LPRODUCTLISTS` (`IDDBLCLK = 912`, 71639-71642):
//!    set `warehouse_offset = 0` and call `refresh_warehouse_grid(-1)`.
//! 5. `handle_command` for `$MENUARR[i]` (replaces the app.rs ~2895 notice):
//!    parse `i`, call [`check_warehouse_click`] with the selected row index
//!    and `&mut model.warehouse_rows`; on `Some(outcome)` call
//!    `form.listview_set_cell("$LPRODUCTLISTS", row, 2, &outcome.value)` when
//!    `outcome.row_updated`, repaint step 3 with `outcome.update`, and show
//!    `outcome.update.notice`.
//! 6. Mouse wheel over the grid (71519-71540): up → `warehouse_offset =
//!    (warehouse_offset - 5).max(0)` then refresh; down when
//!    `warehouse_offset + 5 < warehouse_drawn as i32` → `warehouse_offset =
//!    (warehouse_offset + 5).min(warehouse_drawn as i32 - 1)` then refresh.

use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::{Document, NodeId};

use crate::form::Lang;
use crate::loader::LoadedCatalog;
use crate::texts::GameTexts;

/// Product categories from `$LPRODCATEGORIES` (39243).
pub const PRODUCT_CATEGORIES: [&str; 6] = ["11702", "11703", "11704", "11705", "11707", "135875"];
/// Civilisation levels from `$LCIVLEVELS` (39244).
pub const CIV_LEVELS: [&str; 5] = ["1", "2", "3", "4", "5"];
/// Region names in `GETREGIONSTRING` / `SETREGIONSTRING` order.
pub const REGION_NAMES: [&str; 4] = ["Moderate", "Colony01", "Arctic", "Africa"];
/// `$G_BASEGUIDLOWEST = 1400000000` (38958) and `$G_BASEGUID = 1400000000` (38957).
pub const MOD_GUID_BASE: u64 = 1_400_000_000;
/// `$G_TRIGGER_TYPE_*` (38873-38876).
pub const TRIGGER_TYPE_ALWAYS: &str = "0";
pub const TRIGGER_TYPE_POPULATION: &str = "1";
pub const TRIGGER_TYPE_OBJECTS: &str = "2";
pub const TRIGGER_TYPE_UNLOCK: &str = "3";

/// Destination asset for the warehouse-list cache scan (`EditorFiles/_lProductlists`).
const PRODUCT_LIST_CACHE_DIR: &str = "_lProductlists";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryOption {
    pub guid: String,
    pub label: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExpeditionSlot {
    /// `<Attribute>` value (also shown on the bonus button and hidden GUID input).
    pub attribute: String,
    /// Localized label shown on the bonus button (`TEXTFORID` of the attribute
    /// GUID from `$ODICTEXPREVERSE`; `<<ATTR>>` when unknown).
    pub label: String,
    /// `<Amount>` value (editable input).
    pub amount: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WarehouseRow {
    /// Column 0: localized list name (`TEXTFORID(list GUID)`).
    pub list: String,
    /// Column 1: list GUID (`_LVGETSELTEXT($LPRODUCTLISTS, 1)`).
    pub id: String,
    /// Column 2: `Pos` — product GUID before which the current product is
    /// inserted (`CHECKWAREHOUSE` 57559, `SAVEPRODUCT` `addprevsibling`
    /// 56157); empty = append (56149-56154).
    pub pos: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TriggerTarget {
    pub label: String,
    pub amount: String,
    pub guid: String,
}

/// Radio mode of CREATETRIGGERGUI / HANDLETRIGGERRADIO (57322-57390).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TriggerMode {
    #[default]
    Always,
    Population,
    Objects,
    Unlock,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TriggerState {
    pub mode: TriggerMode,
    pub unhide_population: TriggerTarget,
    pub unlock_population: TriggerTarget,
    pub unhide_object: TriggerTarget,
    pub unlock_object: TriggerTarget,
    pub bind: bool,
}

/// Fields whose edits are written into the DOM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProductField {
    Guid,
    Name,
    Description,
    Price,
    Category,
    CivLevel,
    StorageLevel,
    Regions,
    ProductionRegions,
    Rail,
    Street,
    Strategic,
    Abstract,
    Morale,
    Expedition,
}

/// Everything the Product editor displays for one bound asset.
#[derive(Debug, Clone)]
pub struct ProductModel {
    /// Catalog record index (aligned with `AssetCatalog::assets`).
    pub record_index: usize,
    /// `<Asset>` definition node in the loaded DOM.
    pub node: NodeId,
    /// `<Text>` element of the description text asset referenced by
    /// `Values/Standard/InfoDescription`, when resolvable.
    pub description_node: Option<NodeId>,

    pub guid: String,
    pub name: String,
    pub description: String,
    pub description_guid: String,
    /// Description text as loaded; an export compares against it to decide
    /// whether a new text GUID is needed (`$DESC <> TEXTFORID($GUID_D)`).
    pub baseline_description: String,
    pub template: String,
    pub object_id: String,
    pub icon_filename: String,
    pub price: String,
    pub category_guid: String,
    pub category_options: Vec<CategoryOption>,
    pub civ_level: String,
    pub civ_options: Vec<String>,
    pub storage_level: String,
    /// `[Moderate, Colony01, Arctic, Africa]` from `Product/AssociatedRegion`.
    pub regions: [bool; 4],
    /// `[Moderate, Colony01, Arctic, Africa]` from `Product/ProductionRegions`.
    pub production_regions: [bool; 4],
    pub rail: bool,
    pub street: bool,
    pub strategic: bool,
    pub abstract_good: bool,
    pub morale: String,
    pub expedition: [ExpeditionSlot; 6],
    pub warehouse_rows: Vec<WarehouseRow>,
    pub trigger: TriggerState,
    /// True after `$BTGETFRESHGUID` allocated a fresh GUID.
    pub cloned: bool,
}

impl ProductModel {
    /// Read the editor fields for catalog record `record_index`.
    pub fn load(
        loaded: &LoadedCatalog,
        record_index: usize,
        editor_files: Option<&Path>,
        texts: &GameTexts,
        _lang: Lang,
    ) -> Result<Self, String> {
        let record = loaded
            .catalog
            .assets
            .get(record_index)
            .ok_or_else(|| format!("asset #{record_index} is outside the catalog"))?;
        let node = loaded
            .index
            .node_for_record(record_index, record)
            .ok_or_else(|| format!("no <Asset> node found for record #{record_index}"))?;
        let catalog_node = node;
        let merged = crate::loader::merged_asset(editor_files, &record.guid);
        let (document, node) = match &merged {
            Some((document, node)) => (document, *node),
            None => (&loaded.document, node),
        };

        let text_at = |path: &[&str]| -> String {
            document
                .path_text(node, path)
                .map(|text| text.trim().to_owned())
                .unwrap_or_default()
        };

        let guid = {
            let value = text_at(&["Values", "Standard", "GUID"]);
            if value.is_empty() {
                record.guid.clone()
            } else {
                value
            }
        };
        // GUICtrlSetData($INAME, TEXTFORID($PRDGUID)) — localized object text.
        let name = texts.text_for_id(&guid);
        let template = document
            .child_text(node, "Template")
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty())
            .unwrap_or_else(|| {
                if record.template.is_empty() {
                    record.effective_template.clone()
                } else {
                    record.template.clone()
                }
            });
        let object_id = text_at(&["Values", "Standard", "ID"]);
        let icon_filename = text_at(&["Values", "Standard", "IconFilename"]);
        let mut description_guid = text_at(&["Values", "Standard", "InfoDescription"]);
        let description_node = find_text_element(loaded, &description_guid);
        // TEXTFORID($VAL); when the node is missing the game text cache is
        // still authoritative. Fall back to the inline Text asset.
        let mut description = if description_guid.is_empty() {
            String::new()
        } else {
            texts.text_for_id(&description_guid)
        };
        if description == description_guid {
            description = description_node
                .and_then(|text_node| loaded.document.text_content(text_node))
                .map(|text| text.into_owned())
                .unwrap_or_default();
        }
        if description_guid.is_empty() {
            // 50463: an object without description gets its own text.
            description_guid = free_guid(loaded);
        }

        let price = {
            let value = text_at(&["Values", "Product", "BasePrice"]);
            if value.is_empty() {
                "50".to_owned()
            } else {
                value
            }
        };
        let category_guid = {
            let value = text_at(&["Values", "Product", "ProductCategory"]);
            if value.is_empty() {
                PRODUCT_CATEGORIES[0].to_owned()
            } else {
                value
            }
        };
        let civ_level = {
            let value = text_at(&["Values", "Product", "CivLevel"]);
            if value.is_empty() {
                CIV_LEVELS[0].to_owned()
            } else {
                value
            }
        };
        let storage_level = text_at(&["Values", "Product", "StorageLevel"]);

        // SETREGIONSTRING($VAL): if the element exists but is empty the
        // original selects Arctic (50499-50508); a missing element leaves the
        // checkboxes unchanged.
        let mut regions = [false; 4];
        if document
            .find_path(node, &["Values", "Product", "AssociatedRegion"])
            .is_some()
        {
            let region_string = text_at(&["Values", "Product", "AssociatedRegion"]);
            if region_string.is_empty() {
                regions[2] = true;
            } else {
                for (index, region) in REGION_NAMES.iter().enumerate() {
                    regions[index] = region_string.contains(region);
                }
            }
        }

        let mut production_regions = [false; 4];
        if let Some(production) =
            document.find_path(node, &["Values", "Product", "ProductionRegions"])
        {
            for item in document.children_named(production, "Item") {
                if let Some(kind) = document.child_text(item, "RegionType") {
                    for (index, region) in REGION_NAMES.iter().enumerate() {
                        if kind.trim() == *region {
                            production_regions[index] = true;
                        }
                    }
                }
            }
        }

        let path_layer = text_at(&["Values", "Product", "PathLayer"]);
        let rail = path_layer.contains("Rail");
        let street = path_layer.contains("Street");
        let strategic = text_at(&["Values", "Product", "IsStrategicResource"]) == "1";
        let abstract_good = text_at(&["Values", "Product", "IsAbstract"]) == "1";

        let morale = text_at(&["Values", "ExpeditionAttribute", "BaseMorale"]);
        let mut expedition: [ExpeditionSlot; 6] =
            std::array::from_fn(|_| ExpeditionSlot::default());
        if let Some(attributes) = document.find_path(
            node,
            &["Values", "ExpeditionAttribute", "ExpeditionAttributes"],
        ) {
            for (slot, item) in document
                .children_named(attributes, "Item")
                .take(expedition.len())
                .enumerate()
            {
                let attribute = document
                    .child_text(item, "Attribute")
                    .map(|text| text.trim().to_owned())
                    .unwrap_or_default();
                let amount = document
                    .child_text(item, "Amount")
                    .map(|text| text.trim().to_owned())
                    .unwrap_or_default();
                let label = expedition_label(editor_files, &attribute, texts);
                expedition[slot] = ExpeditionSlot {
                    attribute,
                    label,
                    amount,
                };
            }
        }

        let category_options = category_options(texts);
        let warehouse_rows = collect_warehouse_rows(loaded, &guid, editor_files, texts);
        let trigger = load_trigger_state(editor_files, &guid, texts);

        Ok(Self {
            record_index,
            node: catalog_node,
            description_node,
            guid,
            name,
            baseline_description: description.clone(),
            description,
            description_guid,
            template,
            object_id,
            icon_filename,
            price,
            category_guid,
            category_options,
            civ_level,
            civ_options: CIV_LEVELS.iter().map(|level| (*level).to_owned()).collect(),
            storage_level,
            regions,
            production_regions,
            rail,
            street,
            strategic,
            abstract_good,
            morale,
            expedition,
            warehouse_rows,
            trigger,
            cloned: false,
        })
    }

    /// The product's own copy of its asset, for saving. The loaded catalog
    /// stays unchanged.
    pub fn export_copy(
        &self,
        loaded: &LoadedCatalog,
        editor_files: Option<&Path>,
    ) -> Result<(Document, NodeId), String> {
        if let Some(record) = loaded.catalog.assets.get(self.record_index)
            && let Some(copy) = crate::loader::merged_asset(editor_files, &record.guid)
        {
            return Ok(copy);
        }
        let xml = modtool_anno::splitter::serialize_asset_xml(&loaded.document, self.node)
            .map_err(|error| error.to_string())?;
        let document = Document::parse(&xml).map_err(|error| error.to_string())?;
        let node = document
            .root_element()
            .ok_or_else(|| "empty asset".to_owned())?;
        Ok((document, node))
    }

    /// `ModToolProductList` (48953): the saved lists with their positions.
    pub fn apply_product_lists(&mut self, lists: &[(String, String)], texts: &GameTexts) {
        if lists.is_empty() {
            return;
        }
        self.warehouse_rows.clear();
        for (id, pos) in lists {
            if !id.is_empty() && !self.warehouse_rows.iter().any(|row| row.id == *id) {
                self.warehouse_rows.push(WarehouseRow {
                    list: texts.text_for_id(id),
                    id: id.clone(),
                    pos: pos.clone(),
                });
            }
        }
    }

    /// Whether the current GUID is in the clone/mod range and therefore painted
    /// yellow by `UPDATEGUIDLABEL` (50552-50558).
    pub fn is_mod_guid(&self) -> bool {
        self.guid
            .parse::<u64>()
            .is_ok_and(|value| value >= MOD_GUID_BASE)
    }

    /// Human name used in status messages.
    pub fn display_name(&self) -> &str {
        if self.name.trim().is_empty() {
            &self.guid
        } else {
            &self.name
        }
    }

    /// Zone string for `<AssociatedRegion>` (GETREGIONSTRING order).
    pub fn region_string(&self) -> String {
        let mut parts: Vec<&str> = Vec::new();
        for (index, name) in REGION_NAMES.iter().enumerate() {
            if self.regions[index] {
                parts.push(name);
            }
        }
        parts.join(";")
    }

    /// Value for `<PathLayer>` (SAVEPRODUCT 56097-56104).
    pub fn path_layer(&self) -> Option<&'static str> {
        match (self.rail, self.street) {
            (true, true) => Some("Railway;Street"),
            (true, false) => Some("Railway"),
            (false, true) => Some("Street"),
            (false, false) => None,
        }
    }

    /// Write the current value of `field` into the bound DOM, touching only the
    /// nodes belonging to that field.
    pub fn write_field(&self, document: &mut Document, field: ProductField) -> Result<(), String> {
        match field {
            ProductField::Guid => set_path_text(
                document,
                self.node,
                &["Values", "Standard", "GUID"],
                &self.guid,
            ),
            ProductField::Name => set_path_text(
                document,
                self.node,
                &["Values", "Standard", "Name"],
                &self.name,
            ),
            ProductField::Description => {
                if let Some(text_node) = self.description_node {
                    document
                        .set_text_content(text_node, &self.description)
                        .map_err(|error| error.to_string())
                } else {
                    // Saving writes the text to the language files.
                    Err("description text asset is not present".to_owned())
                }
            }
            ProductField::Price => set_path_text(
                document,
                self.node,
                &["Values", "Product", "BasePrice"],
                &self.price,
            ),
            ProductField::Category => set_path_text(
                document,
                self.node,
                &["Values", "Product", "ProductCategory"],
                &self.category_guid,
            ),
            ProductField::CivLevel => set_path_text(
                document,
                self.node,
                &["Values", "Product", "CivLevel"],
                &self.civ_level,
            ),
            ProductField::StorageLevel => {
                if self.storage_level.trim().is_empty() {
                    remove_path(document, self.node, &["Values", "Product", "StorageLevel"])
                } else {
                    set_path_text(
                        document,
                        self.node,
                        &["Values", "Product", "StorageLevel"],
                        &self.storage_level,
                    )
                }
            }
            ProductField::Regions => set_path_text(
                document,
                self.node,
                &["Values", "Product", "AssociatedRegion"],
                &self.region_string(),
            ),
            ProductField::ProductionRegions => {
                let product = ensure_path(document, self.node, &["Values", "Product"])?;
                remove_path(document, product, &["ProductionRegions"])?;
                if self.production_regions.iter().any(|checked| *checked) {
                    let regions = new_element(document, "ProductionRegions")?;
                    document
                        .append_child(product, regions)
                        .map_err(|error| error.to_string())?;
                    for (index, region) in REGION_NAMES.iter().enumerate() {
                        if !self.production_regions[index] {
                            continue;
                        }
                        let item = new_element(document, "Item")?;
                        document
                            .append_child(regions, item)
                            .map_err(|error| error.to_string())?;
                        let region_type = new_element(document, "RegionType")?;
                        document
                            .append_child(item, region_type)
                            .map_err(|error| error.to_string())?;
                        document
                            .set_text_content(region_type, region)
                            .map_err(|error| error.to_string())?;
                    }
                }
                Ok(())
            }
            ProductField::Rail | ProductField::Street => {
                let product = ensure_path(document, self.node, &["Values", "Product"])?;
                remove_path(document, product, &["PathLayer"])?;
                if let Some(layer) = self.path_layer() {
                    let element = new_element(document, "PathLayer")?;
                    document
                        .append_child(product, element)
                        .map_err(|error| error.to_string())?;
                    document
                        .set_text_content(element, layer)
                        .map_err(|error| error.to_string())?;
                }
                Ok(())
            }
            ProductField::Strategic => {
                set_flag(document, self.node, "IsStrategicResource", self.strategic)
            }
            ProductField::Abstract => {
                set_flag(document, self.node, "IsAbstract", self.abstract_good)
            }
            ProductField::Morale => {
                let attribute =
                    ensure_path(document, self.node, &["Values", "ExpeditionAttribute"])?;
                let morale = ensure_child(document, attribute, "BaseMorale")?;
                document
                    .set_text_content(morale, &self.morale)
                    .map_err(|error| error.to_string())
            }
            ProductField::Expedition => {
                let attribute =
                    ensure_path(document, self.node, &["Values", "ExpeditionAttribute"])?;
                ensure_child(document, attribute, "BaseMorale")?;
                remove_path(document, attribute, &["ExpeditionAttributes"])?;
                let attributes = new_element(document, "ExpeditionAttributes")?;
                document
                    .append_child(attribute, attributes)
                    .map_err(|error| error.to_string())?;
                for slot in &self.expedition {
                    let amount_is_zero = slot
                        .amount
                        .trim()
                        .parse::<i64>()
                        .map(|value| value == 0)
                        .unwrap_or(false);
                    if slot.attribute.trim().is_empty() || amount_is_zero {
                        continue;
                    }
                    let item = new_element(document, "Item")?;
                    document
                        .append_child(attributes, item)
                        .map_err(|error| error.to_string())?;
                    let attribute_node = new_element(document, "Attribute")?;
                    document
                        .append_child(item, attribute_node)
                        .map_err(|error| error.to_string())?;
                    document
                        .set_text_content(attribute_node, slot.attribute.trim())
                        .map_err(|error| error.to_string())?;
                    let amount_node = new_element(document, "Amount")?;
                    document
                        .append_child(item, amount_node)
                        .map_err(|error| error.to_string())?;
                    document
                        .set_text_content(amount_node, slot.amount.trim())
                        .map_err(|error| error.to_string())?;
                }
                Ok(())
            }
        }
    }

    /// Apply every editor field to the DOM (the XML side of `SAVEPRODUCT`).
    /// Trigger generation, the demand fragment, the `<ModTool>` block and the
    /// F14 packaging/language files are handled by the editor export flow
    /// (`app.rs::prepare_product_export` → `createmod_ui`/`packaging`).
    pub fn apply_all(&self, document: &mut Document) -> Result<(), String> {
        for field in [
            ProductField::Guid,
            ProductField::Name,
            ProductField::Price,
            ProductField::Category,
            ProductField::CivLevel,
            ProductField::StorageLevel,
            ProductField::Regions,
            ProductField::ProductionRegions,
            ProductField::Rail,
            ProductField::Street,
            ProductField::Strategic,
            ProductField::Abstract,
            ProductField::Morale,
            ProductField::Expedition,
        ] {
            self.write_field(document, field)?;
        }
        // Description: best effort when the Text asset exists.
        if self.description_node.is_some() {
            self.write_field(document, ProductField::Description)?;
        }
        Ok(())
    }

    /// Export-only references of `SAVEPRODUCT` (56062–56063): the exported icon
    /// path (when an icon is packaged) and the description text GUID.
    pub fn write_export_references(
        &self,
        document: &mut Document,
        icon_filename: Option<&str>,
    ) -> Result<(), String> {
        if let Some(icon) = icon_filename {
            set_path_text(
                document,
                self.node,
                &["Values", "Standard", "IconFilename"],
                icon,
            )?;
        }
        // 56064: "-" stands for no ID.
        match self.object_id.trim() {
            "" | "-" => remove_path(document, self.node, &["Values", "Standard", "ID"])?,
            id => set_path_text(document, self.node, &["Values", "Standard", "ID"], id)?,
        }
        if !self.description_guid.trim().is_empty() {
            set_path_text(
                document,
                self.node,
                &["Values", "Standard", "InfoDescription"],
                &self.description_guid,
            )?;
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// DOM helpers
// ---------------------------------------------------------------------------

fn new_element(document: &mut Document, name: &str) -> Result<NodeId, String> {
    document
        .new_element(name)
        .map_err(|error| error.to_string())
}

fn ensure_child(document: &mut Document, parent: NodeId, name: &str) -> Result<NodeId, String> {
    if let Some(existing) = document.child(parent, name) {
        return Ok(existing);
    }
    let child = new_element(document, name)?;
    document
        .append_child(parent, child)
        .map_err(|error| error.to_string())?;
    Ok(child)
}

fn ensure_path(document: &mut Document, parent: NodeId, path: &[&str]) -> Result<NodeId, String> {
    let mut current = parent;
    for name in path {
        current = ensure_child(document, current, name)?;
    }
    Ok(current)
}

fn set_path_text(
    document: &mut Document,
    parent: NodeId,
    path: &[&str],
    value: &str,
) -> Result<(), String> {
    let target = ensure_path(document, parent, path)?;
    document
        .set_text_content(target, value)
        .map_err(|error| error.to_string())
}

fn remove_path(document: &mut Document, parent: NodeId, path: &[&str]) -> Result<(), String> {
    if let Some(target) = document.find_path(parent, path) {
        document.remove(target).map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn set_flag(
    document: &mut Document,
    asset: NodeId,
    name: &str,
    enabled: bool,
) -> Result<(), String> {
    let product = ensure_path(document, asset, &["Values", "Product"])?;
    if enabled {
        let element = ensure_child(document, product, name)?;
        document
            .set_text_content(element, "1")
            .map_err(|error| error.to_string())
    } else {
        remove_path(document, product, &[name])
    }
}

// ---------------------------------------------------------------------------
// Text asset resolution (TEXTFORID equivalent fallback)
// ---------------------------------------------------------------------------

/// Find the localized `<Text>` element of the Text asset with `guid`.
pub fn find_text_element(loaded: &LoadedCatalog, guid: &str) -> Option<NodeId> {
    if guid.is_empty() {
        return None;
    }
    let record_index = loaded
        .catalog
        .assets
        .iter()
        .position(|asset| asset.guid == guid)?;
    let record = &loaded.catalog.assets[record_index];
    let node = loaded.index.node_for_record(record_index, record)?;
    if !document_is_text_asset(&loaded.document, node) {
        return None;
    }
    let loca = loaded
        .document
        .find_path(node, &["Values", "Text", "LocaText"])?;
    for language in ["English", "German"] {
        if let Some(text_node) = loaded.document.find_path(loca, &[language, "Text"]) {
            return Some(text_node);
        }
    }
    for language in loaded.document.child_elements(loca) {
        if let Some(text_node) = loaded.document.find_path(language, &["Text"]) {
            return Some(text_node);
        }
    }
    None
}

fn document_is_text_asset(document: &Document, node: NodeId) -> bool {
    document
        .child_text(node, "Template")
        .is_some_and(|template| template.trim() == "Text")
}

fn category_options(texts: &GameTexts) -> Vec<CategoryOption> {
    PRODUCT_CATEGORIES
        .iter()
        .map(|guid| CategoryOption {
            guid: (*guid).to_owned(),
            label: texts.text_for_id(guid),
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Expedition attribute labels ($ODICTEXPREVERSE, 44372-44420)
// ---------------------------------------------------------------------------

/// Build the attribute GUID -> attribute-name mapping from the original
/// `EditorFiles/_lExpeditionAll/xml.list` cache (fallback: built-in table).
fn expedition_attribute_guids(editor_files: Option<&Path>) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    if let Some(editor_files) = editor_files {
        if let Ok(contents) =
            fs::read_to_string(editor_files.join("_lExpeditionAll").join("xml.list"))
        {
            for line in contents.lines() {
                let line = line.trim();
                if let Some((guid, name)) = parse_list_file_name(line) {
                    entries.push((guid, name));
                }
            }
        }
    }
    if entries.is_empty() {
        for (guid, name) in [
            ("12260", "PerkJackOfAllTraits"),
            ("12261", "PerkEntertainer"),
            ("12262", "PerkArcheologist"),
            ("12266", "PerkPolyglot"),
            ("3920", "Diplomacy"),
            ("3921", "Melee"),
            ("3922", "Might"),
            ("3923", "Navigation"),
            ("3924", "Medicine"),
            ("3925", "Faith"),
            ("3926", "Crafting"),
            ("3927", "Hunting"),
        ] {
            entries.push((guid.to_owned(), name.to_owned()));
        }
    }
    entries
}

/// `$ODICTEXPREVERSE`: attribute name -> text GUID (e.g. `Medicine` -> `3924`),
/// then `TEXTFORID`; unknown attributes show `<<ATTR>>` like XMLREADEXPEDITION.
pub fn expedition_label(editor_files: Option<&Path>, attribute: &str, texts: &GameTexts) -> String {
    if attribute.is_empty() {
        return String::new();
    }
    for (guid, name) in expedition_attribute_guids(editor_files) {
        if name == attribute {
            return texts.text_for_id(&guid);
        }
    }
    format!("<<{attribute}>>")
}

/// The attribute name for a text GUID (`$ODICTEXP`), used when QuickLoad picks
/// an expedition bonus (wired in `app.rs`, `item_app.rs` and `vehicle_app.rs`).
pub fn expedition_attribute_for_guid(editor_files: Option<&Path>, guid: &str) -> Option<String> {
    expedition_attribute_guids(editor_files)
        .into_iter()
        .find(|(entry_guid, _)| entry_guid == guid)
        .map(|(_, name)| name)
}

// ---------------------------------------------------------------------------
// Warehouse usage lists
// ---------------------------------------------------------------------------

/// Best-effort equivalent of `UPDATEPRODUCTUSAGELIST` / `GETUSAGELISTS`
/// (50560-50578 / 47483-47530): scan `ProductList` assets whose list contains
/// this product, falling back to the original `EditorFiles/_lProductlists`
/// cache. List names use `TEXTFORID(list GUID)`; `Pos` starts empty and is set
/// by clicking a cell in the Product editor (CHECKWAREHOUSE).
fn collect_warehouse_rows(
    loaded: &LoadedCatalog,
    product_guid: &str,
    editor_files: Option<&Path>,
    texts: &GameTexts,
) -> Vec<WarehouseRow> {
    let mut rows = Vec::new();
    if product_guid.is_empty() {
        return rows;
    }
    let document = &loaded.document;
    // GETUSAGELISTS (47483) only looks at the lists named in `xml.list`.
    let listed: Vec<String> = editor_files
        .and_then(|dir| {
            fs::read_to_string(dir.join(PRODUCT_LIST_CACHE_DIR).join("xml.list")).ok()
        })
        .map(|text| {
            text.lines()
                .filter_map(|line| parse_list_file_name(line.trim()))
                .map(|(guid, _)| guid)
                .collect()
        })
        .unwrap_or_default();
    for (record_index, asset) in loaded.catalog.assets.iter().enumerate() {
        if asset.template != "ProductList"
            || !listed.is_empty() && !listed.contains(&asset.guid)
        {
            continue;
        }
        let Some(node) = loaded.index.node_for_record(record_index, asset) else {
            continue;
        };
        let Some(list) = document.find_path(node, &["Values", "ProductList", "List"]) else {
            continue;
        };
        let contains = document.children_named(list, "Item").any(|item| {
            document
                .child_text(item, "Product")
                .is_some_and(|product| product.trim() == product_guid)
        });
        if contains {
            let label = if texts.contains(&asset.guid) {
                texts.text_for_id(&asset.guid)
            } else if !asset.name.trim().is_empty() {
                asset.name.clone()
            } else {
                asset.guid.clone()
            };
            rows.push(WarehouseRow {
                list: label,
                id: asset.guid.clone(),
                pos: String::new(),
            });
        }
    }
    rows.sort_by_key(|row| listed.iter().position(|guid| *guid == row.id));
    if rows.is_empty()
        && let Some(editor_files) = editor_files
    {
        rows = legacy_warehouse_rows(editor_files, product_guid, texts);
    }
    rows
}

fn legacy_warehouse_rows(
    editor_files: &Path,
    product_guid: &str,
    texts: &GameTexts,
) -> Vec<WarehouseRow> {
    let cache_dir = editor_files.join(PRODUCT_LIST_CACHE_DIR);
    let Ok(xml_list) = fs::read_to_string(cache_dir.join("xml.list")) else {
        return Vec::new();
    };
    let needle = format!("<Product>{product_guid}</Product>");
    let mut rows = Vec::new();
    for line in xml_list.lines() {
        let file_name = line.trim();
        if file_name.is_empty() {
            continue;
        }
        let Some(contents) = find_list_cache_file(editor_files, file_name) else {
            continue;
        };
        if !contents.contains(&needle) {
            continue;
        }
        let Some((list_guid, fallback_name)) = parse_list_file_name(file_name) else {
            continue;
        };
        let label = if texts.contains(&list_guid) {
            texts.text_for_id(&list_guid)
        } else {
            fallback_name
        };
        rows.push(WarehouseRow {
            list: label,
            id: list_guid,
            pos: String::new(),
        });
    }
    rows
}

fn find_list_cache_file(editor_files: &Path, file_name: &str) -> Option<String> {
    let mut directories = vec![editor_files.join(PRODUCT_LIST_CACHE_DIR)];
    if let Ok(entries) = fs::read_dir(editor_files) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir()
                && let Some(name) = path.file_name().and_then(|name| name.to_str())
                && name.starts_with("_lList")
                && !directories.contains(&path)
            {
                directories.push(path);
            }
        }
    }
    for directory in directories {
        let path = directory.join(file_name);
        if let Ok(contents) = fs::read_to_string(&path) {
            return Some(contents);
        }
    }
    None
}

/// Split `501994 [HeatGoods].xml` into `("501994", "HeatGoods")`.
pub fn parse_list_file_name(file_name: &str) -> Option<(String, String)> {
    let stem = file_name
        .trim()
        .strip_suffix(".xml")
        .unwrap_or(file_name.trim());
    if stem.is_empty() {
        return None;
    }
    if let Some(open) = stem.find(" [") {
        let guid = stem[..open].trim().to_owned();
        let name = stem[open + 2..]
            .strip_suffix(']')
            .unwrap_or(&stem[open + 2..])
            .trim()
            .to_owned();
        Some((guid, name))
    } else {
        Some((stem.trim().to_owned(), stem.trim().to_owned()))
    }
}

// ---------------------------------------------------------------------------
// Warehouse icon grid (FARMCREATEWAREHOUSE 66351, CHECKWAREHOUSE 57552,
// UPDATEWAREHOUSE 57565, GUICTRLSETPNG 49200)
// ---------------------------------------------------------------------------

/// `$MENUARR[0..19]` icon slots created by
/// `FARMCREATEWAREHOUSE($DX, $DY, 4, 5)` (57625, 66380-66387).
pub const WAREHOUSE_GRID_SLOTS: usize = 20;
/// Rows passed to `FARMCREATEWAREHOUSE` (57625).
pub const WAREHOUSE_GRID_ROWS: usize = 4;
/// Columns passed to `FARMCREATEWAREHOUSE` (57625).
pub const WAREHOUSE_GRID_COLUMNS: usize = 5;
/// Button dimensions of `$MENUARR[$Z]` (66382) / `GUICTRLSETPNG`
/// `ControlGetPos` size (49247).
pub const WAREHOUSE_GRID_ICON_SIZE: u32 = 48;
/// Empty-slot image set by `UPDATEWAREHOUSE` (57597):
/// `$APPRES & "bt_empty_default.bmp"`.
pub const WAREHOUSE_EMPTY_IMAGE: &str = "bt_empty_default.bmp";
/// `$G_STD_BTN_BACK` (38901) and default `$BACKFILE` of `GUICTRLSETPNG`
/// (49200).
pub const WAREHOUSE_DEFAULT_BACKDROP: &str = "back_factory.bmp";
/// `SHOWINFOMSG` prefix for a failed `_XMLFILEOPEN` (57574).
pub const WAREHOUSE_MISSING_LIST_NOTICE: &str = "error: missing list file";

/// `GUICTRLSETPNG($CONTROL, $ID, Default, 1, 0, 1)` (49200-49255) data for
/// one product GUID, supplied by the caller's `icon_lookup` closure.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WarehouseProductLookup {
    /// Raw `$ODICTREGIONS` entry for the product
    /// (`GETREGION_INTERNAL($ID, 0)`, 47290-47305), e.g. `"Moderate"` or
    /// `"Colony01;Africa"`; empty when absent or not applicable.
    pub region_raw: String,
    /// Translated region string (`GETREGION_INTERNAL($ID, 1)`, tokens
    /// translated and joined with `", "` — see [`warehouse_region_label`]);
    /// when empty, `region_raw` is used verbatim.
    pub region_label: String,
    /// Existing front image resolved from `ICONFORID($ID)` (49230-49233);
    /// `None` falls through to `$CURRENTICON`/the backdrop.
    pub icon_path: Option<PathBuf>,
    /// `$CURRENTICON` fallback used because the source passes
    /// `$DEFCURRENT = 1` (49237-49239, 57589/57592).
    pub current_icon: Option<PathBuf>,
    /// `FileExists($APPRES & <region/dflt backdrop>)` (49234-49236); `None`
    /// treats the shipped backdrop files as present.
    pub backdrop_exists: Option<bool>,
    /// `GUI_TRANSLATE("empty")` tooltip used when `Int($ID) <= 0` (49226-49227);
    /// `None` uses `"empty"`.
    pub empty_tip: Option<String>,
}

/// One occupied `$MENUARR[z]` slot after `GUICTRLSETPNG` (49200-49255).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WarehouseGridSlot {
    /// `$ID` passed to `GUICTRLSETPNG`: product GUID (also used by the
    /// current-product insertion at 57589, and the appended current GUID at
    /// 57592).
    pub product_guid: String,
    /// `TEXTFORID($ID)` (`$TTIP` first line, 49207).
    pub display_name: String,
    /// `GUICtrlSetTip` text (49207-49227): `display_name`, then `\r\n` +
    /// translated region when the raw region is non-empty, then `\r\nGUID: `
    /// + `product_guid`; or the translated `"empty"` text when
    /// `Int($ID) <= 0`.
    pub tooltip: String,
    /// `GUICtrlSetData($CONTROL, $ID)` (49229). `GUICtrlRead($MENUARR[$Z])`
    /// in `CHECKWAREHOUSE` (57558) returns this value; cleared slots are
    /// `""` (57598). Equal to `product_guid` for occupied slots.
    pub button_data: String,
    /// Existing `ICONFORID($ID)` front image path (`None` when absent).
    pub icon_path: Option<PathBuf>,
    /// `$CURRENTICON` fallback path (`$DEFCURRENT = 1`, 49238-49239).
    pub fallback_icon_path: Option<PathBuf>,
    /// Backdrop BMP file name relative to `res/` (`back_factory.bmp` by
    /// default, `back_moderate.bmp` / `back_colony01.bmp` /
    /// `back_arctic.bmp` / `back_africa.bmp` by region, 49211-49221; falls
    /// back to `back_factory.bmp` when `backdrop_exists == Some(false)`).
    pub backdrop_file: String,
    /// True for the `GUICtrlRead($IGUID)` icon inserted before `$PRODID`
    /// (57588-57590); false for rendered `$PRODUCT_WAREHOUSEARR` entries
    /// including the appended current GUID (57592).
    pub current_product: bool,
}

/// Cached state of `UPDATEWAREHOUSE` (57565-57603): the persistent
/// `$PRODUCT_WAREHOUSEARR` array and the 20 `$MENUARR` slot models.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WarehouseGrid {
    /// `_LVGETSELTEXT($LPRODUCTLISTS, 1)` of the list whose `//Product`
    /// payload is cached in `products`; empty before the first successful
    /// load.
    pub list_guid: String,
    /// Cached `$PRODUCT_WAREHOUSEARR` values (AutoIt 1-based indices
    /// `1..=count`, count header omitted). Includes the unconditionally
    /// appended current product GUID (57581-57582).
    pub products: Vec<String>,
    /// `$MENUARR[0..19]`: `None` = cleared slot
    /// (`bt_empty_default.bmp`, data `""`, tip `""`, 57597-57599).
    pub slots: [Option<WarehouseGridSlot>; WAREHOUSE_GRID_SLOTS],
}

impl Default for WarehouseGrid {
    fn default() -> Self {
        Self {
            list_guid: String::new(),
            products: Vec::new(),
            slots: std::array::from_fn(|_| None),
        }
    }
}

impl WarehouseGrid {
    /// Empty grid (`$PRODUCT_WAREHOUSEARR = 0`, `$MENUARR` untouched).
    pub fn new() -> Self {
        Self::default()
    }

    /// Convenience method wrapping [`update_warehouse_grid`].
    #[allow(clippy::too_many_arguments)]
    pub fn update_warehouse(
        &mut self,
        selected_list_guid: &str,
        list_products: WarehouseListPayload,
        current_product_guid: &str,
        selected_row_product_id: &str,
        offset: i32,
        text_for_id: &dyn Fn(&str) -> String,
        icon_lookup: &dyn Fn(&str) -> WarehouseProductLookup,
    ) -> WarehouseGridUpdate {
        update_warehouse_grid(
            self,
            selected_list_guid,
            list_products,
            current_product_guid,
            selected_row_product_id,
            offset,
            text_for_id,
            icon_lookup,
        )
    }

    /// Occupied slot at `index` (`0..20`), if any.
    pub fn slot(&self, index: usize) -> Option<&WarehouseGridSlot> {
        self.slots.get(index).and_then(Option::as_ref)
    }

    /// `GUICtrlRead($MENUARR[$index])` (57558): the slot's `button_data`
    /// (product GUID), `Some("")` for a cleared slot, `None` for an invalid
    /// index.
    pub fn slot_button_data(&self, index: usize) -> Option<&str> {
        self.slots
            .get(index)
            .map(|slot| slot.as_ref().map_or("", |slot| slot.button_data.as_str()))
    }
}

/// Result of reading the selected ProductList XML for `UPDATEWAREHOUSE`
/// (`FILENAMEWILD` / `_XMLFILEOPEN` / `_XMLGETVALUE("//Product")`,
/// 57572-57579).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WarehouseListPayload {
    /// `_XMLGETVALUE("//Product")` values in document order.
    Products(Vec<String>),
    /// The file opened but `//Product` matched no node (`_XMLGETVALUE`
    /// returns `-1`, 57577-57579): cache cleared, early `Return`.
    NoProducts,
    /// `_XMLFILEOPEN($SFILE)` failed (57573-57575): notice
    /// `"error: missing list file\r\n<path>"`, cache cleared, early `Return`.
    MissingFile(String),
}

impl From<Vec<String>> for WarehouseListPayload {
    fn from(products: Vec<String>) -> Self {
        Self::Products(products)
    }
}

impl From<Option<Vec<String>>> for WarehouseListPayload {
    fn from(products: Option<Vec<String>>) -> Self {
        match products {
            Some(products) => Self::Products(products),
            None => Self::NoProducts,
        }
    }
}

/// Outcome of one `UPDATEWAREHOUSE($OFFSET)` call.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WarehouseGridUpdate {
    /// `Return $PRODUCT_WAREHOUSEARR[0]` (57602): cached product count
    /// including the appended current product; `0` on the early `Return`
    /// paths (no selected list, missing list file, no `<Product>` node).
    pub return_count: usize,
    /// Effective `$OFFSET` used for this render (`0` after a `-1` reload, and
    /// clamped to `0` for other negative values).
    pub offset: usize,
    /// True when the list payload was (re)loaded because `offset == -1` or
    /// the cached product array was empty (`$PRODUCT_WAREHOUSEARR = 0`,
    /// 57568).
    pub reloaded: bool,
    /// `SHOWINFOMSG("", "error: missing list file" & @CRLF & $SFILE)` text
    /// (57574).
    pub notice: Option<String>,
}

/// Outcome of `CHECKWAREHOUSE($NMSG, $OFFSET)` (57552-57564).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckWarehouseOutcome {
    /// `$RET = GUICtrlRead($MENUARR[$Z])` (57558) returned by the function
    /// (57561): product GUID, or `""` when an empty slot was clicked.
    pub value: String,
    /// Clicked slot index `z` (`0..20`).
    pub slot_index: usize,
    /// True when the selected row existed and its column 2 (`Pos`) was
    /// rewritten to `value` (57559).
    pub row_updated: bool,
    /// Result of the `UPDATEWAREHOUSE($OFFSET)` call at 57560.
    pub update: WarehouseGridUpdate,
}

/// Extract `_XMLGETVALUE("//Product")` from a ProductList XML document
/// (57576): every `<Product>` element's text in document order, trimmed.
///
/// `Ok(None)` = no `<Product>` node matched (`_XMLGETVALUE` returns `-1`,
/// 57577-57579); `Err` = document parse failure (`_XMLFILEOPEN` returns `-1`).
pub fn warehouse_grid_payload(xml: &str) -> Result<Option<Vec<String>>, String> {
    let document = Document::parse_bytes(xml.as_bytes()).map_err(|error| error.to_string())?;
    let products: Vec<String> = document
        .descendants_named(document.root(), "Product")
        .filter_map(|node| document.text_content(node))
        .map(|text| text.trim().to_owned())
        .collect();
    if products.is_empty() {
        Ok(None)
    } else {
        Ok(Some(products))
    }
}

/// Read a ProductList XML file exactly like `UPDATEWAREHOUSE`'s
/// `_XMLFILEOPEN($SFILE)` + `_XMLGETVALUE("//Product")` step
/// (57572-57579). Missing/unreadable/unparseable files yield
/// [`WarehouseListPayload::MissingFile`] with the attempted path (the source
/// shows `error: missing list file` for each of these).
pub fn load_warehouse_grid_payload(path: &Path) -> WarehouseListPayload {
    let path_text = path.display().to_string();
    let Ok(bytes) = fs::read(path) else {
        return WarehouseListPayload::MissingFile(path_text);
    };
    let Ok(document) = Document::parse_bytes(&bytes) else {
        return WarehouseListPayload::MissingFile(path_text);
    };
    let products: Vec<String> = document
        .descendants_named(document.root(), "Product")
        .filter_map(|node| document.text_content(node))
        .map(|text| text.trim().to_owned())
        .collect();
    if products.is_empty() {
        WarehouseListPayload::NoProducts
    } else {
        WarehouseListPayload::Products(products)
    }
}

/// Read the `//Product` payload of a `ProductList` asset from a loaded
/// catalog (same values and order as reading its wrapper XML file).
/// Missing asset / missing `Values/ProductList/List` yields
/// [`WarehouseListPayload::MissingFile`] with `"<list_guid>.xml"`.
pub fn warehouse_list_products_from_catalog(
    loaded: &LoadedCatalog,
    list_guid: &str,
) -> WarehouseListPayload {
    let list_guid = list_guid.trim();
    let Some(record_index) = loaded
        .catalog
        .assets
        .iter()
        .position(|asset| asset.template == "ProductList" && asset.guid == list_guid)
    else {
        return WarehouseListPayload::MissingFile(format!("{list_guid}.xml"));
    };
    let asset = &loaded.catalog.assets[record_index];
    let Some(node) = loaded.index.node_for_record(record_index, asset) else {
        return WarehouseListPayload::MissingFile(format!("{list_guid}.xml"));
    };
    let Some(list) = loaded
        .document
        .find_path(node, &["Values", "ProductList", "List"])
    else {
        return WarehouseListPayload::MissingFile(format!("{list_guid}.xml"));
    };
    let products: Vec<String> = loaded
        .document
        .children_named(list, "Item")
        .filter_map(|item| loaded.document.child_text(item, "Product"))
        .map(|product| product.trim().to_owned())
        .collect();
    if products.is_empty() {
        WarehouseListPayload::NoProducts
    } else {
        WarehouseListPayload::Products(products)
    }
}

/// Raw associated-region string for `guid` from the loaded catalog: mirrors
/// `MODGETREGION($ID, 0)` (43978-44007) / `GETREGION_INTERNAL($ID, 0)`
/// (47290-47305) — `Values/Product/AssociatedRegion` for products,
/// `Values/Building/AssociatedRegions` for buildings; empty when absent.
pub fn catalog_region_raw(loaded: &LoadedCatalog, guid: &str) -> String {
    let guid = guid.trim();
    let Some(record_index) = loaded
        .catalog
        .assets
        .iter()
        .position(|asset| asset.guid == guid)
    else {
        return String::new();
    };
    let asset = &loaded.catalog.assets[record_index];
    let Some(node) = loaded.index.node_for_record(record_index, asset) else {
        return String::new();
    };
    loaded
        .document
        .find_path(node, &["Values", "Product", "AssociatedRegion"])
        .or_else(|| {
            loaded
                .document
                .find_path(node, &["Values", "Building", "AssociatedRegions"])
        })
        .and_then(|region| loaded.document.text_content(region))
        .map(|text| text.trim().to_owned())
        .unwrap_or_default()
}

/// `GETREGION_INTERNAL($ID, 1)` (47295-47301): split the raw `;`-separated
/// region tokens, translate each with `translate` and join them with `", "`.
pub fn warehouse_region_label(region_raw: &str, translate: &dyn Fn(&str) -> String) -> String {
    if region_raw.is_empty() {
        return String::new();
    }
    region_raw
        .split(';')
        .map(|token| translate(token.trim()))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Backdrop BMP selected by `GUICTRLSETPNG`'s region branch (49211-49221):
/// `StringInStr` priority `Moderate` > `Colony01` > `Arctic` > `Africa`,
/// default [`WAREHOUSE_DEFAULT_BACKDROP`]. File names match the shipped
/// lower-case `res/` files (`back_moderate.bmp` etc.; Windows is
/// case-insensitive like the source's `back_Moderate.bmp`).
pub fn warehouse_region_backdrop(region_raw: &str) -> &'static str {
    if region_raw.contains("Moderate") {
        "back_moderate.bmp"
    } else if region_raw.contains("Colony01") {
        "back_colony01.bmp"
    } else if region_raw.contains("Arctic") {
        "back_arctic.bmp"
    } else if region_raw.contains("Africa") {
        "back_africa.bmp"
    } else {
        WAREHOUSE_DEFAULT_BACKDROP
    }
}

fn autoit_int_positive(text: &str) -> bool {
    let trimmed = text.trim_start();
    let mut chars = trimmed.chars().peekable();
    let negative = match chars.peek() {
        Some('+') => {
            chars.next();
            false
        }
        Some('-') => {
            chars.next();
            true
        }
        _ => false,
    };
    let digits: String = chars
        .take_while(|character| character.is_ascii_digit())
        .collect();
    if digits.is_empty() {
        return false;
    }
    if negative {
        return false;
    }
    digits.parse::<u64>().is_ok_and(|value| value > 0)
}

/// Build one slot's `GUICTRLSETPNG` metadata (49200-49255) for `product_guid`
/// with `$BACKFILE = Default` (`back_factory.bmp`), `$AUTOCOLOR = 1`,
/// `$ISMOD = 0`, `$DEFCURRENT = 1`.
fn make_warehouse_slot(
    product_guid: &str,
    current_product: bool,
    text_for_id: &dyn Fn(&str) -> String,
    icon_lookup: &dyn Fn(&str) -> WarehouseProductLookup,
) -> WarehouseGridSlot {
    let lookup = icon_lookup(product_guid);
    let display_name = text_for_id(product_guid);
    let region_raw = lookup.region_raw;
    let region_label = if lookup.region_label.is_empty() {
        region_raw.clone()
    } else {
        lookup.region_label
    };
    let chosen_backdrop = warehouse_region_backdrop(&region_raw);
    let backdrop_file = if lookup.backdrop_exists.unwrap_or(true) {
        chosen_backdrop
    } else {
        WAREHOUSE_DEFAULT_BACKDROP
    }
    .to_owned();
    let tooltip = if autoit_int_positive(product_guid) {
        let mut tip = display_name.clone();
        if !region_raw.is_empty() {
            tip.push_str("\r\n");
            tip.push_str(&region_label);
        }
        tip.push_str("\r\nGUID: ");
        tip.push_str(product_guid);
        tip
    } else {
        lookup.empty_tip.unwrap_or_else(|| "empty".to_owned())
    };
    WarehouseGridSlot {
        product_guid: product_guid.to_owned(),
        display_name,
        tooltip,
        button_data: product_guid.to_owned(),
        icon_path: lookup.icon_path,
        fallback_icon_path: lookup.current_icon,
        backdrop_file,
        current_product,
    }
}

/// `UPDATEWAREHOUSE($OFFSET = 0)` (57565-57603), source-exact.
///
/// * `selected_list_guid`: `_LVGETSELTEXT($LPRODUCTLISTS, 1)` (list GUID).
///   Empty/`"0"` aborts the reload (`If $LIST = 0 Then Return`, 57571) while
///   keeping the cached product array and slots.
/// * `list_products`: result of reading the selected list file
///   (`FILENAMEWILD` + `_XMLFILEOPEN` + `_XMLGETVALUE("//Product")`,
///   57572-57579); ignored unless a reload happens.
/// * `current_product_guid`: `GUICtrlRead($IGUID)` (`$MYGUID`), appended with
///   `_ARRAYADD` and inserted before `selected_row_product_id`.
/// * `selected_row_product_id`: `_LVGETSELTEXT($LPRODUCTLISTS, 2)` (`$PRODID`,
///   the row's `Pos` column — product GUID before which the current product
///   icon is inserted). Empty = no insertion.
/// * `offset`: `$OFFSET`. `-1` forces a reload and resets the internal offset
///   to `0` (57568-57569); `0` renders from the first cached product; positive
///   values shift the visible slice (`arr[T + OFFSET]`, 57587-57592). Other
///   negative values are clamped to `0` without reloading (AutoIt only
///   special-cases `-1` and would index out of bounds).
/// * `text_for_id`: `TEXTFORID($ID)`.
/// * `icon_lookup`: `GUICTRLSETPNG` product metadata (region, icon, backdrop).
///
/// Exact source behaviours (including defects, see module docs): reload when
/// `offset == -1 || grid.products.is_empty()`; missing list file notice
/// `"error: missing list file\r\n<path>"` and cache cleared/early return;
/// `NoProducts` clears cache/early return; `$DEL_ME = _ARRAYSEARCH` is dead
/// and `_ARRAYADD` appends `current_product_guid` unconditionally; the loop
/// stops after `T = 20` (`$MENUARR[20] = 0`, 57593), writes beyond slot 19
/// are ignored like `GUICtrlSetPNG` on the null control; leftover cleanup
/// (57595-57601) clears from index `final_T - 1` to 19 *without* adding
/// `$Z`, reproducing the source's wiped tail when an insertion occurred while
/// the loop ended before `T = 20`.
#[allow(clippy::too_many_arguments)]
pub fn update_warehouse_grid(
    grid: &mut WarehouseGrid,
    selected_list_guid: &str,
    list_products: WarehouseListPayload,
    current_product_guid: &str,
    selected_row_product_id: &str,
    offset: i32,
    text_for_id: &dyn Fn(&str) -> String,
    icon_lookup: &dyn Fn(&str) -> WarehouseProductLookup,
) -> WarehouseGridUpdate {
    let mut result = WarehouseGridUpdate::default();
    let mut effective_offset = offset;
    if offset == -1 || grid.products.is_empty() {
        effective_offset = 0;
        let list_guid = selected_list_guid.trim();
        if list_guid.is_empty() || list_guid == "0" {
            // 57570-57571: If $LIST = 0 Then Return (cache and slots keep
            // their previous state).
            return result;
        }
        match list_products {
            WarehouseListPayload::MissingFile(path) => {
                // 57572-57575: _XMLFILEOPEN fails -> SHOWINFOMSG and then
                // _XMLGETVALUE returns -1 -> cache cleared, Return.
                grid.products.clear();
                result.notice = Some(format!("{WAREHOUSE_MISSING_LIST_NOTICE}\r\n{path}"));
                return result;
            }
            WarehouseListPayload::NoProducts => {
                // 57576-57580: _XMLGETVALUE returns -1 -> cache = 0, Return.
                grid.products.clear();
                return result;
            }
            WarehouseListPayload::Products(mut products) => {
                if products.is_empty() {
                    grid.products.clear();
                    return result;
                }
                // 57581-57582: $DEL_ME = _ARRAYSEARCH(...) is never used;
                // _ARRAYADD appends unconditionally (duplicates possible).
                products.push(current_product_guid.to_owned());
                grid.list_guid = list_guid.to_owned();
                grid.products = products;
                result.reloaded = true;
            }
        }
    } else if effective_offset < 0 {
        // AutoIt only special-cases -1; avoid a negative index panic.
        effective_offset = 0;
    }

    let count = grid.products.len();
    let offset_usize = effective_offset.max(0) as i64;
    let upper = count as i64 - offset_usize;
    let mut z: usize = 0;
    let t_final: i64;
    let mut t: i64 = 1;
    if upper >= 1 {
        loop {
            if t > upper {
                t_final = t;
                break;
            }
            // $PRODUCT_WAREHOUSEARR[$T + $OFFSET] (1-based AutoIt index).
            let product_index = (t + offset_usize - 1) as usize;
            let product = grid.products[product_index].clone();
            if selected_row_product_id == product {
                // 57588-57591: insert current product icon, shift by $Z.
                let slot_index = (t - 1 + z as i64) as usize;
                if slot_index < WAREHOUSE_GRID_SLOTS {
                    grid.slots[slot_index] = Some(make_warehouse_slot(
                        current_product_guid,
                        true,
                        text_for_id,
                        icon_lookup,
                    ));
                }
                z += 1;
            }
            // 57592: render the list product at T - 1 + Z.
            let slot_index = (t - 1 + z as i64) as usize;
            if slot_index < WAREHOUSE_GRID_SLOTS {
                grid.slots[slot_index] = Some(make_warehouse_slot(
                    &product,
                    false,
                    text_for_id,
                    icon_lookup,
                ));
            }
            // 57593: If $MENUARR[$T] = 0 Then ExitLoop. Controls exist for
            // indices 0..=19; $MENUARR[20] is the null entry (0), so the loop
            // always exits after the T = 20 body.
            if t >= WAREHOUSE_GRID_SLOTS as i64 {
                t_final = t;
                break;
            }
            t += 1;
        }
    } else {
        // For loop body not entered; AutoIt leaves $T at its start value 1.
        t_final = 1;
    }
    // 57595-57601: If $T < 20 Then For $T = $T To 20 clear slots T-1
    // (without adding $Z, matching the source).
    if t_final < WAREHOUSE_GRID_SLOTS as i64 {
        let clear_from = (t_final - 1).max(0) as usize;
        for slot in &mut grid.slots[clear_from..WAREHOUSE_GRID_SLOTS] {
            *slot = None;
        }
    }
    result.offset = effective_offset.max(0) as usize;
    result.return_count = count;
    result
}

/// `CHECKWAREHOUSE($NMSG, $OFFSET)` (57552-57564): the caller matched the
/// clicked `$MENUARR[slot_index]` control; read its `GUICtrlRead` data
/// (`$RET`, the slot's `button_data` — product GUID or `""` for a cleared
/// slot), write it into column 2 (`Pos`) of the selected `$LPRODUCTLISTS` row
/// (`selected_row_index`), run `UPDATEWAREHOUSE($OFFSET)`, and return
/// `$RET` through [`CheckWarehouseOutcome::value`].
///
/// `slot_index >= 20` means no `$MENUARR[$Z]` matched (`None`). When
/// `selected_row_index` is `None`/out of range the legacy
/// `_GUICTRLLISTVIEW_SETITEMTEXT` would see AutoIt's `""`→`0` index
/// coercion; the port leaves the rows untouched (`row_updated = false`) and
/// still runs `UPDATEWAREHOUSE` with the empty `Pos`.
#[allow(clippy::too_many_arguments)]
pub fn check_warehouse_click(
    grid: &mut WarehouseGrid,
    slot_index: usize,
    selected_row_index: Option<usize>,
    rows: &mut [WarehouseRow],
    selected_list_guid: &str,
    list_products: WarehouseListPayload,
    current_product_guid: &str,
    offset: i32,
    text_for_id: &dyn Fn(&str) -> String,
    icon_lookup: &dyn Fn(&str) -> WarehouseProductLookup,
) -> Option<CheckWarehouseOutcome> {
    if slot_index >= WAREHOUSE_GRID_SLOTS {
        return None;
    }
    let value = grid
        .slot_button_data(slot_index)
        .unwrap_or_default()
        .to_owned();
    let mut row_updated = false;
    if let Some(row) = selected_row_index.and_then(|index| rows.get_mut(index)) {
        row.pos = value.clone();
        row_updated = true;
    }
    let selected_row_product_id = selected_row_index
        .and_then(|index| rows.get(index))
        .map(|row| row.pos.clone())
        .unwrap_or_default();
    let update = update_warehouse_grid(
        grid,
        selected_list_guid,
        list_products,
        current_product_guid,
        &selected_row_product_id,
        offset,
        text_for_id,
        icon_lookup,
    );
    Some(CheckWarehouseOutcome {
        value,
        slot_index,
        row_updated,
        update,
    })
}

// ---------------------------------------------------------------------------
// Trigger cache (FINDTRIGGERS 63313-63482, EditorFiles/_tTriggers/<GUID>.xml)
// ---------------------------------------------------------------------------

/// `HANDLETRIGGERRADIO` (57322-57390): show and enable the target fields of
/// the selected trigger mode.
pub fn show_trigger_mode(form: &crate::native::NativeForm, mode: TriggerMode) {
    let labels = ["$LBLTRIG1", "$LBLTRIG2"];
    let population = [
        "$BTTRIGGERUNHIDEPOPULATION",
        "$BTTRIGGERUNLOCKPOPULATION",
        "$ITRIGGERUNHIDEPOPULATION",
        "$ITRIGGERUNLOCKPOPULATION",
    ];
    let buttons = ["$BTTRIGGERUNHIDEOBJECT", "$BTTRIGGERUNLOCKOBJECT"];
    let amounts = ["$ITRIGGERUNHIDEOBJECT", "$ITRIGGERUNLOCKOBJECT"];
    for (var, radio) in [
        ("$CTRIGGERTRUE", TriggerMode::Always),
        ("$CTRIGGERPOPULATION", TriggerMode::Population),
        ("$CTRIGGEROBJECT", TriggerMode::Objects),
        ("$CTRIGGERUNLOCK", TriggerMode::Unlock),
    ] {
        form.set_checked(var, radio == mode);
    }
    let enable = |vars: &[&str], enabled: bool| {
        for var in vars {
            form.set_enabled_var(var, enabled);
        }
    };
    let show = |vars: &[&str], visible: bool| {
        for var in vars {
            form.set_visible_var(var, visible);
        }
    };
    if mode == TriggerMode::Always {
        for vars in [&labels[..], &population, &buttons, &amounts] {
            enable(vars, false);
        }
        return;
    }
    enable(&labels, true);
    let objects = mode != TriggerMode::Population;
    if objects {
        enable(&buttons, true);
        enable(&amounts, true);
    } else {
        enable(&population, true);
    }
    show(&buttons, objects);
    show(&amounts, mode == TriggerMode::Objects);
    show(&population, !objects);
}

/// Read the original trigger cache for `guid` (written by SAVETRIGGERS). The
/// file is 12 lines: unhide-population (mode, ?, amount, population GUID),
/// unlock-population (mode, ?, amount, GUID), unhide-object (amount, GUID),
/// unlock-object (amount, GUID). Missing cache => "Always active".
pub fn load_trigger_state(
    editor_files: Option<&Path>,
    guid: &str,
    texts: &GameTexts,
) -> TriggerState {
    let Some(editor_files) = editor_files else {
        return TriggerState::default();
    };
    let path = editor_files.join("_tTriggers").join(format!("{guid}.xml"));
    let Ok(contents) = fs::read_to_string(&path) else {
        return TriggerState::default();
    };
    let lines: Vec<&str> = contents.lines().collect();
    let line = |index: usize| -> String {
        lines
            .get(index)
            .map(|value| value.trim().to_owned())
            .unwrap_or_default()
    };
    let pop_target = |mode: String, amount: String, pop_guid: String| -> TriggerTarget {
        let valid = !pop_guid.is_empty() && !amount.is_empty() && mode == TRIGGER_TYPE_POPULATION;
        TriggerTarget {
            label: if valid {
                texts.text_for_id(&pop_guid)
            } else {
                String::new()
            },
            amount: if valid { amount } else { String::new() },
            guid: if valid { pop_guid } else { String::new() },
        }
    };
    let object_target = |mode: String, amount: String, object_guid: String| -> TriggerTarget {
        let valid = !object_guid.is_empty()
            && !amount.is_empty()
            && (mode == TRIGGER_TYPE_OBJECTS || mode == TRIGGER_TYPE_UNLOCK);
        TriggerTarget {
            label: if valid {
                texts.text_for_id(&object_guid)
            } else {
                String::new()
            },
            amount: if valid { amount } else { String::new() },
            guid: if valid { object_guid } else { String::new() },
        }
    };
    let unhide_population = pop_target(line(0), line(2), line(3));
    let unlock_population = pop_target(line(4), line(6), line(7));
    let unhide_object = object_target(line(4), line(8), line(9));
    let unlock_object = object_target(line(4), line(10), line(11));

    let unlock_mode = line(4);
    let mut mode = TriggerMode::Always;
    let mut resolved_unlock_population = unlock_population.clone();
    let mut resolved_unhide_population = unhide_population.clone();
    let mut resolved_unlock_object = unlock_object.clone();
    let mut resolved_unhide_object = unhide_object.clone();

    if !unlock_population.guid.is_empty() && !unlock_population.amount.is_empty() {
        mode = TriggerMode::Population;
    } else if !unlock_object.guid.is_empty() && !unlock_object.amount.is_empty() {
        mode = if unlock_mode == TRIGGER_TYPE_OBJECTS {
            TriggerMode::Objects
        } else {
            TriggerMode::Unlock
        };
    }
    // FINDTRIGGERS fallbacks (63378-63410): propagate the unlock target to
    // unhide when no separate unhide trigger exists.
    if resolved_unhide_population.guid.is_empty() && !unlock_population.guid.is_empty() {
        resolved_unhide_population = unlock_population.clone();
    }
    if resolved_unhide_object.guid.is_empty() && !unlock_object.guid.is_empty() {
        resolved_unhide_object = unlock_object.clone();
    }
    let _ = &mut resolved_unlock_population;
    let _ = &mut resolved_unlock_object;
    if mode == TriggerMode::Always {
        resolved_unhide_population = TriggerTarget::default();
        resolved_unlock_population = TriggerTarget::default();
        resolved_unhide_object = TriggerTarget::default();
        resolved_unlock_object = TriggerTarget::default();
    }
    TriggerState {
        mode,
        unhide_population: resolved_unhide_population,
        unlock_population: resolved_unlock_population,
        unhide_object: resolved_unhide_object,
        unlock_object: resolved_unlock_object,
        bind: false,
    }
}

/// `GETFREEGUID($G_BASEGUID)` (57401): the first number from the user's base
/// GUID that no asset and no mod uses. It counts as used from now on.
pub fn free_guid(loaded: &LoadedCatalog) -> String {
    free_guid_without(loaded, &[])
}

fn free_guid_without(loaded: &LoadedCatalog, extra_used: &[u32]) -> String {
    let session = crate::dialogs::guid_session_base();
    let used: std::collections::HashSet<u64> = crate::dialogs::used_guids()
        .into_iter()
        .filter(|_| session.is_some())
        .chain(extra_used.iter().map(|&guid| u64::from(guid)))
        .chain(
            loaded
                .catalog
                .assets
                .iter()
                .filter_map(|asset| asset.guid.parse().ok()),
        )
        .collect();
    let guid = (session.unwrap_or(MOD_GUID_BASE)..)
        .find(|guid| !used.contains(guid))
        .unwrap_or(MOD_GUID_BASE);
    if session.is_some() {
        crate::dialogs::add_used_guid(guid);
    }
    guid.to_string()
}

/// Registered creator GUID range for new mod-range GUIDs (updated Anno Mod
/// Loader / `anno-mods/GuidRanges` registry, e.g. `Vadim`:
/// `2000100000–2000100999`). Without an allocator the legacy ModTool 5.5
/// base `1400000000` (`$G_BASEGUID`) is used for parity.
#[derive(Debug, Clone)]
pub struct GuidAllocator {
    owner: String,
    registry: modtool_mods::GuidRangeRegistry,
}

impl GuidAllocator {
    /// Load an Anno 1800 GUID range registry markdown (`1800/guids.md`) and
    /// verify that `owner` has at least one registered range.
    pub fn load(registry_path: &Path, owner: &str) -> Result<Self, String> {
        let owner = owner.trim();
        if owner.is_empty() {
            return Err("creator name must not be empty".to_owned());
        }
        let registry =
            modtool_mods::GuidRangeRegistry::load_markdown(registry_path, modtool_mods::ANNO_1800)
                .map_err(|error| error.to_string())?;
        if registry.ranges_for_owner(owner).is_empty() {
            return Err(format!(
                "no GUID range registered for creator {owner:?} in {}",
                registry_path.display()
            ));
        }
        Ok(Self {
            owner: owner.to_owned(),
            registry,
        })
    }

    /// Owner name this allocator allocates for.
    pub fn owner(&self) -> &str {
        &self.owner
    }

    /// First free GUID in the owner's registered ranges, skipping catalog
    /// GUIDs and `extra_used` (e.g. a freshly allocated companion text GUID).
    pub fn allocate(&self, loaded: &LoadedCatalog, extra_used: &[u32]) -> Option<String> {
        let mut used: Vec<u32> = loaded
            .catalog
            .assets
            .iter()
            .filter_map(|asset| asset.guid.trim().parse::<u32>().ok())
            .collect();
        used.extend_from_slice(extra_used);
        self.registry
            .allocate(&self.owner, &used)
            .map(|guid| guid.to_string())
    }
}

/// Allocate the next free mod-range GUID: inside the configured registered
/// creator range when an allocator is present, otherwise the legacy ModTool
/// 5.5 base `1400000000` (`free_guid`). Falls back to legacy allocation if the
/// creator range is exhausted.
pub fn free_guid_with(loaded: &LoadedCatalog, allocator: Option<&GuidAllocator>) -> String {
    free_guid_with_extra(loaded, allocator, &[])
}

/// [`free_guid_with`] with additional already-reserved GUIDs (for a second
/// GUID allocated in the same operation, e.g. object GUID + text GUID).
pub fn free_guid_with_extra(
    loaded: &LoadedCatalog,
    allocator: Option<&GuidAllocator>,
    extra_used: &[u32],
) -> String {
    if let Some(allocator) = allocator {
        let mut used = extra_used.to_vec();
        if crate::dialogs::guid_session_base().is_some() {
            let known = crate::dialogs::used_guids();
            used.extend(known.into_iter().filter_map(|guid| u32::try_from(guid).ok()));
        }
        if let Some(guid) = allocator.allocate(loaded, &used) {
            if let Ok(value) = guid.parse() {
                crate::dialogs::add_used_guid(value);
            }
            return guid;
        }
    }
    free_guid_without(loaded, extra_used)
}

/// Trigger mode for the four radio buttons (`HANDLETRIGGERRADIO`, 57322-57390).
impl TriggerMode {
    pub const ALL: [TriggerMode; 4] = [
        TriggerMode::Always,
        TriggerMode::Population,
        TriggerMode::Objects,
        TriggerMode::Unlock,
    ];
}
