//! A product as the editor shows it (`LOADPRODUCTXML_INTERNAL` 50430) and how
//! `SAVEPRODUCT` (55985) writes it back.

use std::path::Path;

use modtool_core::asset_xml::{Document, NodeId, XmlError};
use modtool_core::autoit::{autoit_int, typed_number};

use super::warehouse_grid::{WarehouseRow, collect_warehouse_rows};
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
    /// The asset has a description of its own.
    pub(super) described: bool,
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

/// What the window shows of the sections `Product` and `ExpeditionAttribute`.
struct ProductValues {
    price: String,
    category_guid: String,
    civ_level: String,
    storage_level: String,
    regions: [bool; 4],
    production_regions: [bool; 4],
    rail: bool,
    street: bool,
    strategic: bool,
    abstract_good: bool,
    morale: String,
    /// Without labels.
    expedition: [ExpeditionSlot; 6],
}

impl ProductValues {
    fn read(document: &Document, node: NodeId) -> Self {
        let text_at = |path: &[&str]| -> String {
            document
                .path_text(node, path)
                .map(|text| text.trim().to_owned())
                .unwrap_or_default()
        };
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
        // original selects Arctic (50539-50547); a missing element leaves the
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
                expedition[slot] = ExpeditionSlot {
                    attribute,
                    label: String::new(),
                    amount,
                };
            }
        }

        Self {
            price,
            category_guid,
            civ_level,
            storage_level,
            regions,
            production_regions,
            rail,
            street,
            strategic,
            abstract_good,
            morale,
            expedition,
        }
    }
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
        let mut name = texts.text_for_id(&guid);
        let own_name = text_at(&["Values", "Standard", "Name"]);
        if (name.is_empty() || name == guid) && !own_name.is_empty() {
            name = own_name;
        }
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
        let described = !description_guid.is_empty();
        if !described {
            // 50463: an object without description gets its own text.
            description_guid = free_guid(loaded);
        }

        let ProductValues {
            price,
            category_guid,
            civ_level,
            storage_level,
            regions,
            production_regions,
            rail,
            street,
            strategic,
            abstract_good,
            morale,
            mut expedition,
        } = ProductValues::read(document, node);
        for slot in &mut expedition {
            slot.label = expedition_label(&slot.attribute, texts);
        }

        // A category or level the lists do not have gets a row of its own.
        let mut category_options = category_options(texts);
        if !category_options
            .iter()
            .any(|option| option.guid == category_guid)
        {
            category_options.push(CategoryOption {
                label: texts.text_for_id(&category_guid),
                guid: category_guid.clone(),
            });
        }
        let mut civ_options: Vec<String> =
            CIV_LEVELS.iter().map(|level| (*level).to_owned()).collect();
        if !civ_options.contains(&civ_level) {
            civ_options.push(civ_level.clone());
        }
        let warehouse_rows = collect_warehouse_rows(loaded, &guid, editor_files, texts);
        let trigger = load_trigger_state(editor_files, &guid, texts);

        Ok(Self {
            record_index,
            node,
            guid,
            name,
            described,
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
            civ_options,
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

    /// The text GUID to save; empty while an object without a description shows only the text
    /// that the window has for it.
    pub(super) fn saved_description_guid(&self) -> &str {
        if self.described || self.description != self.baseline_description {
            &self.description_guid
        } else {
            ""
        }
    }

    /// `SAVEPRODUCT` (56054-56128): write the fields into the `Asset` of
    /// `document`. `icon` is the packaged one. What is as it was in the asset
    /// stays untouched; the original loses what its window does not show.
    pub fn write_export(
        &self,
        document: &mut Document,
        icon: Option<&str>,
    ) -> Result<(), XmlError> {
        let Some(root) = document.root_element() else {
            return Ok(());
        };
        let before = ProductValues::read(document, root);
        let template = self.template.trim();
        let template = if template.is_empty() {
            "Product"
        } else {
            template
        };
        document.replace_node("Asset", "Template", template)?;
        let standard = "Asset/Values/Standard";
        document.replace_node(standard, "GUID", &self.guid)?;
        document.replace_node(standard, "Name", &self.name)?;
        if let Some(icon) = icon {
            document.replace_node(standard, "IconFilename", icon)?;
        }
        let description = self.saved_description_guid();
        if !description.is_empty() {
            document.replace_node(standard, "InfoDescription", description)?;
        }
        // 56064: "-" stands for no ID.
        match self.object_id.trim() {
            "" | "-" => document.delete_node("Asset/Values/Standard/ID")?,
            id => document.replace_node(standard, "ID", id)?,
        }

        let product = "Asset/Values/Product";
        for (name, text, before) in [
            (
                "ProductCategory",
                &self.category_guid,
                &before.category_guid,
            ),
            ("CivLevel", &self.civ_level, &before.civ_level),
        ] {
            if text != before {
                document.replace_node(product, name, text)?;
            }
        }
        if self.price != before.price {
            document.delete_node(&format!("{product}/BasePrice"))?;
            if let Some(price) = typed_number(&self.price) {
                document.create_child_node(product, "BasePrice", &price)?;
            }
        }
        if self.regions != before.regions {
            document.replace_node(product, "AssociatedRegion", &self.region_string())?;
        }
        self.write_expedition(document, &before)?;

        let flag = |on: bool| if on { "1" } else { "" };
        for (name, text, changed) in [
            (
                "IsAbstract",
                flag(self.abstract_good),
                self.abstract_good != before.abstract_good,
            ),
            (
                "IsStrategicResource",
                flag(self.strategic),
                self.strategic != before.strategic,
            ),
            (
                "PathLayer",
                self.path_layer().unwrap_or_default(),
                (self.rail, self.street) != (before.rail, before.street),
            ),
            (
                "StorageLevel",
                self.storage_level.trim(),
                self.storage_level.trim() != before.storage_level,
            ),
        ] {
            if !changed {
                continue;
            }
            document.delete_node(&format!("{product}/{name}"))?;
            if !text.is_empty() {
                document.create_child_node(product, name, text)?;
            }
        }

        // A region that stays keeps the DLC it needs.
        let list = "Asset/Values/Product/ProductionRegions";
        let changes = self
            .production_regions
            .iter()
            .zip(before.production_regions);
        for (region, (&on, before)) in REGION_NAMES.iter().zip(changes) {
            if on && !before {
                if document.select(list).is_empty() {
                    document.create_child_node(product, "ProductionRegions", "")?;
                }
                document.create_child_node(list, "Item", "")?;
                document.create_child_node(
                    &format!("{list}/Item[last()]"),
                    "RegionType",
                    region,
                )?;
            } else if before && !on {
                document.delete_node(&format!("{list}/Item[RegionType='{region}']"))?;
            }
        }
        if before.production_regions.contains(&true) && !self.production_regions.contains(&true) {
            document.delete_node(list)?;
        }
        Ok(())
    }

    /// 56069-56088
    fn write_expedition(
        &self,
        document: &mut Document,
        before: &ProductValues,
    ) -> Result<(), XmlError> {
        const EXPEDITION: &str = "Asset/Values/ExpeditionAttribute";
        const LIST: &str = "Asset/Values/ExpeditionAttribute/ExpeditionAttributes";
        let effects = |slots: &[ExpeditionSlot]| -> Vec<(String, String)> {
            let texts = |slot: &ExpeditionSlot| {
                let texts = [&slot.attribute, &slot.amount].map(|text| text.trim().to_owned());
                texts.into()
            };
            slots.iter().map(texts).collect()
        };
        let changed = effects(&self.expedition) != effects(&before.expedition);
        if !changed && self.morale == before.morale {
            return Ok(());
        }
        if document.select(EXPEDITION).is_empty() {
            document.create_child_node("Asset/Values", "ExpeditionAttribute", "")?;
        }
        if self.morale != before.morale {
            document.delete_node(&format!("{EXPEDITION}/BaseMorale"))?;
            if let Some(morale) = typed_number(&self.morale) {
                document.create_child_node(EXPEDITION, "BaseMorale", &morale)?;
            }
        }
        if !changed {
            return Ok(());
        }
        document.replace_node(EXPEDITION, "ExpeditionAttributes", "")?;
        for (attribute, amount) in effects(&self.expedition) {
            // 56077: only effects with an amount.
            if attribute.is_empty() || autoit_int(&amount) == 0 {
                continue;
            }
            document.create_child_node(LIST, "Item", "")?;
            let item = format!("{LIST}/Item[last()]");
            document.create_child_node(&item, "Attribute", &attribute)?;
            document.create_child_node(&item, "Amount", &amount)?;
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

/// `$ODICTEXP` (44372): the expedition skills and their text ids.
const EXPEDITION_SKILLS: [(&str, &str); 24] = [
    ("PerkJackOfAllTraits", "12260"),
    ("PerkAirship", "12263"),
    ("PerkEntertainer", "12261"),
    ("PerkArcheologist", "12262"),
    ("PerkPolyglot", "12266"),
    ("Diplomacy", "3920"),
    ("Melee", "3921"),
    ("Might", "3922"),
    ("Navigation", "3923"),
    ("Medicine", "3924"),
    ("Faith", "3925"),
    ("Crafting", "3926"),
    ("Hunting", "3927"),
    ("PerkAnthropologist", "3928"),
    ("PerkHypnotist", "3929"),
    ("PerkFormerPirate", "3930"),
    ("PerkDiver", "3931"),
    ("PerkMilitaryShip", "3932"),
    ("PerkTradeShip", "3933"),
    ("PerkZoologist", "9998"),
    ("PerkFemale", "15798"),
    ("PerkMale", "15797"),
    ("PerkSailingShip", "15796"),
    ("PerkSteamShip", "15795"),
];

/// The text of a skill. An unknown one shows `<<name>>` (XMLREADEXPEDITION).
pub fn expedition_label(skill: &str, texts: &GameTexts) -> String {
    if skill.is_empty() {
        return String::new();
    }
    match EXPEDITION_SKILLS.iter().find(|(name, _)| *name == skill) {
        Some((_, guid)) => texts.text_for_id(guid),
        None => format!("<<{skill}>>"),
    }
}

/// The skill of a text id, used when an expedition bonus is picked.
pub fn expedition_attribute_for_guid(guid: &str) -> Option<String> {
    let skill = EXPEDITION_SKILLS.iter().find(|(_, id)| *id == guid)?;
    Some(skill.0.to_owned())
}
