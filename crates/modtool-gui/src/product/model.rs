//! A product as the editor shows it (`LOADPRODUCTXML_INTERNAL` 50430) and how
//! `SAVEPRODUCT` (55985) writes it back.

use std::path::Path;

use modtool_core::asset_xml::{Document, NodeId};
use modtool_core::autoit::autoit_int;

use super::warehouse_grid::{WarehouseRow, collect_warehouse_rows, parse_list_file_name};
use crate::form::Lang;
use crate::guid_allocator::{MOD_GUID_BASE, free_guid};
use crate::loader::LoadedCatalog;
use crate::texts::GameTexts;
use crate::trigger_state::{TriggerState, load_trigger_state};

/// Product categories from `$LPRODCATEGORIES` (39243).
pub const PRODUCT_CATEGORIES: [&str; 6] = ["11702", "11703", "11704", "11705", "11707", "135875"];

/// Civilisation levels from `$LCIVLEVELS` (39244).
pub const CIV_LEVELS: [&str; 5] = ["1", "2", "3", "4", "5"];

/// Region names in `GETREGIONSTRING` / `SETREGIONSTRING` order.
pub const REGION_NAMES: [&str; 4] = ["Moderate", "Colony01", "Arctic", "Africa"];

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
                    regions[index] = region_string
                        .to_lowercase()
                        .contains(&region.to_lowercase());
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
        })
    }

    /// The product's own copy of its asset, for saving. The loaded catalog
    /// stays unchanged. `working_copy` is used when it is the same object.
    pub fn export_copy(
        &self,
        loaded: &LoadedCatalog,
        working_copy: Option<Document>,
    ) -> Result<(Document, NodeId), String> {
        let xml = modtool_anno::splitter::serialize_asset_xml(&loaded.document, self.node)
            .map_err(|error| error.to_string())?;
        let original = Document::parse(&xml).map_err(|error| error.to_string())?;
        let guid = |document: &Document| {
            let guid =
                document.path_text(document.root_element()?, &["Values", "Standard", "GUID"])?;
            Some(guid.trim().to_owned())
        };
        let document = working_copy
            .filter(|copy| guid(copy) == guid(&original))
            .unwrap_or(original);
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
                let values = ensure_path(document, self.node, &["Values"])?;
                remove_path(document, values, &["ExpeditionAttribute"])?;
                let attribute = ensure_child(document, values, "ExpeditionAttribute")?;
                replace_text(document, attribute, "BaseMorale", &self.morale)?;
                let attributes = new_element(document, "ExpeditionAttributes")?;
                document
                    .append_child(attribute, attributes)
                    .map_err(|error| error.to_string())?;
                for slot in &self.expedition {
                    // 56077: only effects with an amount.
                    if slot.attribute.trim().is_empty() || autoit_int(&slot.amount) == 0 {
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

    /// `SAVEPRODUCT` (56058-56134): all fields in the order of the original,
    /// which decides where they stand in the file. `icon` is the packaged one.
    pub fn write_export(&self, document: &mut Document, icon: Option<&str>) -> Result<(), String> {
        replace_text(document, self.node, "Template", "Product")?;
        self.write_field(document, ProductField::Guid)?;
        self.write_field(document, ProductField::Name)?;
        let standard = ensure_path(document, self.node, &["Values", "Standard"])?;
        if let Some(icon) = icon {
            replace_text(document, standard, "IconFilename", icon)?;
        }
        replace_text(
            document,
            standard,
            "InfoDescription",
            &self.description_guid,
        )?;
        // 56064: "-" stands for no ID.
        match self.object_id.trim() {
            "" | "-" => remove_path(document, standard, &["ID"])?,
            id => replace_text(document, standard, "ID", id)?,
        }
        for field in [
            ProductField::Price,
            ProductField::Category,
            ProductField::CivLevel,
            ProductField::Regions,
            ProductField::Expedition,
            ProductField::Abstract,
            ProductField::Strategic,
            ProductField::Street,
            ProductField::StorageLevel,
            ProductField::ProductionRegions,
        ] {
            self.write_field(document, field)?;
        }
        Ok(())
    }
}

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
    let (name, parents) = path.split_last().expect("path");
    let parent = ensure_path(document, parent, parents)?;
    replace_text(document, parent, name, value)
}

/// `_XMLREPLACE` (54366): the new element stands last in its parent.
fn replace_text(
    document: &mut Document,
    parent: NodeId,
    name: &str,
    value: &str,
) -> Result<(), String> {
    remove_path(document, parent, &[name])?;
    let element = ensure_child(document, parent, name)?;
    document
        .set_text_content(element, value)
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
        replace_text(document, product, name, "1")
    } else {
        remove_path(document, product, &[name])
    }
}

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

/// Build the attribute GUID -> attribute-name mapping from the original
/// `EditorFiles/_lExpeditionAll/xml.list` cache (fallback: built-in table).
fn expedition_attribute_guids(editor_files: Option<&Path>) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    if let Some(editor_files) = editor_files {
        if let Ok(contents) =
            modtool_core::autoit::read_text(editor_files.join("_lExpeditionAll").join("xml.list"))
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
/// an expedition bonus (wired in `app.rs`, `item/` and `vehicle_app.rs`).
pub fn expedition_attribute_for_guid(editor_files: Option<&Path>, guid: &str) -> Option<String> {
    expedition_attribute_guids(editor_files)
        .into_iter()
        .find(|(entry_guid, _)| entry_guid == guid)
        .map(|(_, name)| name)
}
