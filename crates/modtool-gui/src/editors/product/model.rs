//! A product as the editor shows it (`LOADPRODUCTXML_INTERNAL` 50430) and how
//! `SAVEPRODUCT` (55985) writes it back.

use std::path::Path;

use modtool_core::asset_xml::{Document, NodeId, XmlError};
use modtool_core::autoit::autoit_int;

use super::warehouse_grid::{WarehouseRow, collect_warehouse_rows, parse_list_file_name};
use crate::data::guid_allocator::{MOD_GUID_BASE, free_guid};
use crate::data::loader::LoadedCatalog;
use crate::data::texts::GameTexts;
use crate::editors::trigger_state::{TriggerState, load_trigger_state};
use crate::ui::form::Lang;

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

/// Everything the Product editor displays for one bound asset.
#[derive(Debug, Clone)]
pub struct ProductModel {
    /// Catalog record index (aligned with `AssetCatalog::assets`).
    pub record_index: usize,
    /// `<Asset>` definition node in the loaded DOM.
    pub node: NodeId,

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

    /// `SAVEPRODUCT` (56054-56128): write the fields into the `Asset` of
    /// `document`. `icon` is the packaged one.
    pub fn write_export(
        &self,
        document: &mut Document,
        icon: Option<&str>,
    ) -> Result<(), XmlError> {
        document.replace_node("Asset", "Template", "Product")?;
        let standard = "Asset/Values/Standard";
        document.replace_node(standard, "GUID", &self.guid)?;
        document.replace_node(standard, "Name", &self.name)?;
        if let Some(icon) = icon {
            document.replace_node(standard, "IconFilename", icon)?;
        }
        document.replace_node(standard, "InfoDescription", &self.description_guid)?;
        // 56064: "-" stands for no ID.
        match self.object_id.trim() {
            "" | "-" => document.delete_node("Asset/Values/Standard/ID")?,
            id => document.replace_node(standard, "ID", id)?,
        }

        let product = "Asset/Values/Product";
        for (name, text) in [
            ("BasePrice", &self.price),
            ("ProductCategory", &self.category_guid),
            ("CivLevel", &self.civ_level),
            ("AssociatedRegion", &self.region_string()),
        ] {
            document.replace_node(product, name, text)?;
        }

        document.replace_node("Asset/Values", "ExpeditionAttribute", "")?;
        let expedition = "Asset/Values/ExpeditionAttribute";
        document.create_child_node(expedition, "BaseMorale", &self.morale)?;
        document.create_child_node(expedition, "ExpeditionAttributes", "")?;
        for slot in &self.expedition {
            // 56077: only effects with an amount.
            if slot.attribute.trim().is_empty() || autoit_int(&slot.amount) == 0 {
                continue;
            }
            let list = format!("{expedition}/ExpeditionAttributes");
            document.create_child_node(&list, "Item", "")?;
            let item = list + "/Item[last()]";
            document.create_child_node(&item, "Attribute", slot.attribute.trim())?;
            document.create_child_node(&item, "Amount", slot.amount.trim())?;
        }

        let flag = |on: bool| if on { "1" } else { "" };
        for (name, text) in [
            ("IsAbstract", flag(self.abstract_good)),
            ("IsStrategicResource", flag(self.strategic)),
            ("PathLayer", self.path_layer().unwrap_or_default()),
            ("StorageLevel", self.storage_level.trim()),
        ] {
            document.delete_node(&format!("{product}/{name}"))?;
            if !text.is_empty() {
                document.create_child_node(product, name, text)?;
            }
        }

        document.delete_node("Asset/Values/Product/ProductionRegions")?;
        if self.production_regions.contains(&true) {
            document.create_child_node(product, "ProductionRegions", "")?;
        }
        let list = "Asset/Values/Product/ProductionRegions";
        for (region, on) in REGION_NAMES.iter().zip(self.production_regions) {
            if on {
                document.create_child_node(list, "Item", "")?;
                document.create_child_node(
                    &format!("{list}/Item[last()]"),
                    "RegionType",
                    region,
                )?;
            }
        }
        Ok(())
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
