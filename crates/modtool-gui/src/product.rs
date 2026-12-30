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
//!
//! Text is resolved from the game text cache (`TEXTFORID`, 44854-44866); the
//! `Name` shown in the editor is the localized object text, not the raw
//! `<Name>` (which is only a fallback id). Editing keeps the new value in the
//! model; [`ProductModel::write_field`] writes it into the tolerant DOM (used
//! by export and tests). Untouched XML nodes are never modified.

use std::fs;
use std::path::Path;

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
    pub list: String,
    pub id: String,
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
        let document = &loaded.document;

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
        let description_guid = text_at(&["Values", "Standard", "InfoDescription"]);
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
                .and_then(|text_node| document.text_content(text_node))
                .map(|text| text.into_owned())
                .unwrap_or_default();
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
            node,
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
                    // The original creates a new Text asset + language entries
                    // (SAVEPRODUCT 56035-56055 + SAVELANGUAGES). That part of
                    // the export pipeline is not ported yet; keep the edit in
                    // the model only instead of corrupting the XML.
                    Err(
                        "description text asset is not present; new-description export is not ported"
                            .to_owned(),
                    )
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
    for (record_index, asset) in loaded.catalog.assets.iter().enumerate() {
        if asset.template != "ProductList" {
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
// Trigger cache (FINDTRIGGERS 63313-63482, EditorFiles/_tTriggers/<GUID>.xml)
// ---------------------------------------------------------------------------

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

/// Compute the first free mod GUID (`GETFREEGUID($G_BASEGUID)`, 57401-57410)
/// skipping GUIDs present in the catalog.
pub fn free_guid(loaded: &LoadedCatalog) -> String {
    let mut candidate = MOD_GUID_BASE;
    loop {
        let text = candidate.to_string();
        if !loaded.catalog.assets.iter().any(|asset| asset.guid == text) {
            return text;
        }
        candidate += 1;
    }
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
    if let Some(allocator) = allocator
        && let Some(guid) = allocator.allocate(loaded, extra_used)
    {
        return guid;
    }
    free_guid(loaded)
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
