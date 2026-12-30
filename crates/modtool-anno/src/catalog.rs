use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;
use std::str::FromStr;

use modtool_core::asset_xml::{Document, NodeId, XmlError};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Version 2 adds effective (inherited) templates, inheritance counters and
/// family classification helpers.
pub const CATALOG_SCHEMA_VERSION: u32 = 2;

#[derive(Debug, Error)]
pub enum CatalogError {
    #[error(transparent)]
    Xml(#[from] XmlError),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetRecord {
    pub guid: String,
    /// Template declared directly on this asset (empty when inherited).
    pub template: String,
    /// Template after following BaseAssetGUID chains; equals `template` when
    /// directly declared.
    pub effective_template: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_asset_guid: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetCatalog {
    pub schema_version: u32,
    pub asset_count: usize,
    /// Counts of templates directly declared on asset definitions.
    pub template_counts: BTreeMap<String, usize>,
    /// Counts after resolving BaseAssetGUID inheritance chains.
    pub effective_template_counts: BTreeMap<String, usize>,
    pub inherited_template_count: usize,
    pub unresolved_template_count: usize,
    /// GUIDs occurring more than once in the source document.
    pub duplicate_guids: Vec<String>,
    pub assets: Vec<AssetRecord>,
}

impl AssetCatalog {
    pub fn find_guids(&self, guid: &str) -> impl Iterator<Item = &AssetRecord> {
        self.assets.iter().filter(move |asset| asset.guid == guid)
    }

    pub fn by_template(&self, template: &str) -> impl Iterator<Item = &AssetRecord> {
        self.assets
            .iter()
            .filter(move |asset| asset.template == template)
    }

    pub fn by_effective_template(&self, template: &str) -> impl Iterator<Item = &AssetRecord> {
        self.assets
            .iter()
            .filter(move |asset| asset.effective_template == template)
    }

    /// Filter the catalog without loading or re-scanning the XML again.
    /// `limit` of `None` or `Some(0)` returns every match.
    pub fn query(&self, query: &AssetQuery) -> Vec<&AssetRecord> {
        let mut matched = Vec::new();
        for asset in &self.assets {
            if !query.matches(asset) {
                continue;
            }
            matched.push(asset);
            if let Some(limit) = query.limit
                && limit > 0
                && matched.len() >= limit
            {
                break;
            }
        }
        matched
    }
}

/// Structured catalog filter shared by CLI and GUI code.
///
/// `guid` is exact; every text field other than the template names is a
/// case-insensitive substring. Template matches are exact and use the
/// effective (inheritance-resolved) template.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AssetQuery {
    pub guid: Option<String>,
    pub name_contains: Option<String>,
    pub template: Option<String>,
    pub effective_template: Option<String>,
    pub family: Option<AssetFamily>,
    /// Matches GUID, name, declared template or effective template.
    pub search: Option<String>,
    pub limit: Option<usize>,
}

impl AssetQuery {
    fn matches(&self, asset: &AssetRecord) -> bool {
        if let Some(guid) = &self.guid
            && &asset.guid != guid
        {
            return false;
        }
        if let Some(name) = &self.name_contains
            && !asset.name.to_lowercase().contains(&name.to_lowercase())
        {
            return false;
        }
        if let Some(template) = &self.template
            && &asset.template != template
        {
            return false;
        }
        if let Some(template) = &self.effective_template
            && &asset.effective_template != template
        {
            return false;
        }
        if let Some(family) = self.family
            && asset.family() != family
        {
            return false;
        }
        if let Some(search) = &self.search {
            let needle = search.to_lowercase();
            let found = asset.guid.to_lowercase().contains(&needle)
                || asset.name.to_lowercase().contains(&needle)
                || asset.template.to_lowercase().contains(&needle)
                || asset.effective_template.to_lowercase().contains(&needle);
            if !found {
                return false;
            }
        }
        true
    }
}

impl Default for AssetCatalog {
    fn default() -> Self {
        Self {
            schema_version: CATALOG_SCHEMA_VERSION,
            asset_count: 0,
            template_counts: BTreeMap::new(),
            effective_template_counts: BTreeMap::new(),
            inherited_template_count: 0,
            unresolved_template_count: 0,
            duplicate_guids: Vec::new(),
            assets: Vec::new(),
        }
    }
}

/// Parse an `assets.xml` document and index every asset definition.
pub fn build_catalog(bytes: &[u8]) -> Result<AssetCatalog, CatalogError> {
    let document = Document::parse_bytes(bytes)?;
    Ok(build_catalog_from_document(&document))
}

pub fn build_catalog_from_document(document: &Document) -> AssetCatalog {
    // Only asset definitions under an <Assets> container. The same element
    // name is also used for scalar GUID references like <Asset>1010517</Asset>.
    let asset_nodes = asset_definition_nodes(document);
    let mut assets = Vec::with_capacity(asset_nodes.len());
    let mut template_counts = BTreeMap::new();
    let mut guid_counts: BTreeMap<String, usize> = BTreeMap::new();
    for node in asset_nodes {
        let template = document
            .child_text(node, "Template")
            .map(|text| text.trim().to_owned())
            .unwrap_or_default();
        let guid = document
            .path_text(node, &["Values", "Standard", "GUID"])
            .map(|text| text.trim().to_owned())
            .unwrap_or_default();
        let name = document
            .path_text(node, &["Values", "Standard", "Name"])
            .map(|text| text.into_owned())
            .unwrap_or_default();
        let base_asset_guid = document
            .child_text(node, "BaseAssetGUID")
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty());
        *template_counts.entry(template.clone()).or_insert(0) += 1;
        if !guid.is_empty() {
            *guid_counts.entry(guid.clone()).or_insert(0) += 1;
        }
        assets.push(AssetRecord {
            guid,
            template,
            effective_template: String::new(),
            name,
            base_asset_guid,
        });
    }

    // Resolve inherited templates through BaseAssetGUID chains. The direct
    // template remains available so callers can distinguish declared and
    // inherited kinds. First occurrence wins for duplicate GUIDs; duplicates
    // are already reported in `duplicate_guids`.
    let mut by_guid: HashMap<String, usize> = HashMap::new();
    for (index, asset) in assets.iter().enumerate() {
        if !asset.guid.is_empty() {
            by_guid.entry(asset.guid.clone()).or_insert(index);
        }
    }
    let mut effective_templates = Vec::with_capacity(assets.len());
    for asset in &assets {
        if !asset.template.is_empty() {
            effective_templates.push(asset.template.clone());
            continue;
        }
        let mut resolved = String::new();
        let mut current = asset.base_asset_guid.clone();
        let mut visited = HashSet::new();
        while let Some(guid) = current {
            if !visited.insert(guid.clone()) {
                break; // inheritance cycle
            }
            let Some(&index) = by_guid.get(&guid) else {
                break; // unresolved base
            };
            let parent = &assets[index];
            if !parent.template.is_empty() {
                resolved = parent.template.clone();
                break;
            }
            current = parent.base_asset_guid.clone();
        }
        effective_templates.push(resolved);
    }
    let mut effective_template_counts = BTreeMap::new();
    let mut inherited_template_count = 0usize;
    let mut unresolved_template_count = 0usize;
    for (asset, effective) in assets.iter_mut().zip(effective_templates) {
        if asset.template.is_empty() && !effective.is_empty() {
            inherited_template_count += 1;
        }
        if effective.is_empty() {
            unresolved_template_count += 1;
        }
        *effective_template_counts
            .entry(effective.clone())
            .or_insert(0) += 1;
        asset.effective_template = effective;
    }

    let duplicate_guids: Vec<String> = guid_counts
        .into_iter()
        .filter_map(|(guid, count)| (count > 1).then_some(guid))
        .collect();
    AssetCatalog {
        schema_version: CATALOG_SCHEMA_VERSION,
        asset_count: assets.len(),
        template_counts,
        effective_template_counts,
        inherited_template_count,
        unresolved_template_count,
        duplicate_guids,
        assets,
    }
}

/// Every `<Asset>` definition that is a direct child of an `<Assets>`
/// container, in document order. Scalar GUID references such as
/// `<Asset>1010517</Asset>` elsewhere are excluded.
pub fn asset_definition_nodes(document: &Document) -> Vec<NodeId> {
    let Some(root) = document.root_element() else {
        return Vec::new();
    };
    document
        .descendants_named(root, "Asset")
        .filter(|&node| {
            document
                .parent(node)
                .and_then(|parent| document.name(parent))
                == Some("Assets")
        })
        .collect()
}

/// Locate the first asset definition with an exact GUID.
pub fn find_asset_node_by_guid(document: &Document, guid: &str) -> Option<NodeId> {
    asset_definition_nodes(document).into_iter().find(|&node| {
        document
            .path_text(node, &["Values", "Standard", "GUID"])
            .is_some_and(|text| text.trim() == guid)
    })
}

/// Template names in the catalog, sorted for stable CLI/report output.
pub fn template_names(catalog: &AssetCatalog) -> BTreeSet<&str> {
    catalog
        .effective_template_counts
        .keys()
        .map(String::as_str)
        .collect()
}

/// Coarse editor-family classification based on the effective template.
/// This is a navigation aid for the upcoming typed editors, not the full
/// per-template schema.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetFamily {
    Product,
    Farm,
    Factory,
    Item,
    Ship,
    PublicBuilding,
    Other,
}

impl AssetFamily {
    pub const ALL: [AssetFamily; 7] = [
        AssetFamily::Product,
        AssetFamily::Farm,
        AssetFamily::Factory,
        AssetFamily::Item,
        AssetFamily::Ship,
        AssetFamily::PublicBuilding,
        AssetFamily::Other,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            AssetFamily::Product => "product",
            AssetFamily::Farm => "farm",
            AssetFamily::Factory => "factory",
            AssetFamily::Item => "item",
            AssetFamily::Ship => "ship",
            AssetFamily::PublicBuilding => "public_building",
            AssetFamily::Other => "other",
        }
    }
}

impl fmt::Display for AssetFamily {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl FromStr for AssetFamily {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "product" => Ok(AssetFamily::Product),
            "farm" | "farmbuilding" => Ok(AssetFamily::Farm),
            "factory" | "factorybuilding" => Ok(AssetFamily::Factory),
            "item" => Ok(AssetFamily::Item),
            "ship" | "vehicle" => Ok(AssetFamily::Ship),
            "public" | "public_building" | "publicbuilding" => Ok(AssetFamily::PublicBuilding),
            "other" => Ok(AssetFamily::Other),
            other => Err(format!(
                "unknown asset family {other:?}; expected one of: product, farm, factory, item, ship, public_building, other"
            )),
        }
    }
}

impl AssetRecord {
    /// Coarse editor family derived from the effective template.
    pub fn family(&self) -> AssetFamily {
        family_for_template(&self.effective_template)
    }
}

pub fn family_for_template(template: &str) -> AssetFamily {
    match template {
        "Product" => AssetFamily::Product,
        // Lists below follow the recovered `res/templateGroups.xml` exactly;
        // a few additional 5.5-era aliases are kept for current DLC data.
        "FarmBuilding"
        | "FreeAreaBuilding"
        | "HeavyFreeAreaBuilding"
        | "FreeAreaRecipeBuilding"
        | "FarmBuilding_Arctic"
        | "HeavyFreeAreaBuilding_Arctic"
        | "FreeAreaBuilding_Arctic"
        | "Farmfield" => AssetFamily::Farm,
        "FactoryBuilding7"
        | "FactoryBuilding7_Arctic"
        | "HeavyFactoryBuilding"
        | "SlotFactoryBuilding7"
        | "SlotFactoryBuilding7_Arctic"
        | "FactoryBuilding7_BuildPermit" => AssetFamily::Factory,
        "PowerplantBuilding"
        | "PublicServiceBuilding"
        | "PublicServiceBuildingWithBus"
        | "CityInstitutionBuilding"
        | "CityInstitutionBuilding_Africa"
        | "CultureBuilding"
        | "CultureBuildingColony"
        | "HarborDepot"
        | "HarborWarehouseStrategic"
        | "HarborLandingStage7"
        | "HarborLandingStage7_BuildPermit"
        | "DocklandStorageModule"
        | "WorkforceConnector"
        | "HarborWarehouse7"
        | "Warehouse"
        | "HarborOffice"
        | "Guildhouse"
        | "Heater_Arctic"
        | "Market"
        | "Shipyard"
        | "Monument"
        | "Monument_with_Shipyard" => AssetFamily::PublicBuilding,
        "AirShip" | "DivingBellShip" | "TradeShip" | "TradeShipPermit" | "WarShip"
        | "EventTradeShip" | "WorldMapShip" => AssetFamily::Ship,
        "GuildhouseItem" | "TownhallItem" | "CultureItem" | "HarborOfficeItem" | "QuestItem"
        | "VehicleItem" | "ShipSpecialist" | "FluffItem" | "ActiveItem" | "ItemSpecialAction" => {
            AssetFamily::Item
        }
        _ => AssetFamily::Other,
    }
}
