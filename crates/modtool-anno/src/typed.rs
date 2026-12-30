//! Typed projections, editing and validation for Anno 1800 `assets.xml`.
//!
//! The original ModTool editors loaded a split asset XML and rewrote a small,
//! well-known set of fields (see `SAVEPRODUCT`, `SAVEITEM`, `SAVEVEHICLE`,
//! `SAVEFARM`, `SAVEFACTORY7` and `SAVEPUBLIC` in the recovered AutoIt). This
//! module exposes those fields as typed projections over the tolerant DOM in
//! [`modtool_core::asset_xml`], plus path-based edits and structured validation
//! diagnostics. It never owns or rewrites the whole asset: every edit touches
//! only the addressed DOM node, so untouched XML keeps its original bytes.
//!
//! # Families and templates
//!
//! The effective template of an asset is resolved through
//! [`crate::catalog::AssetCatalog`] when one is supplied (falling back to a
//! DOM-local `BaseAssetGUID` walk for synthetic or catalog-less use), then
//! classified with [`crate::catalog::family_for_template`]:
//!
//! | Family | Templates |
//! |---|---|
//! | Product | `Product` |
//! | Farm | `FarmBuilding`, `Farmfield` |
//! | Factory | `FactoryBuilding7`, `SlotFactoryBuilding7`, `HeavyFactoryBuilding` |
//! | Item | `GuildhouseItem`, `TownhallItem`, `CultureItem`, `HarborOfficeItem`, `QuestItem`, `VehicleItem`, `FluffItem` (plus other item templates classified by the catalog) |
//! | Ship | `TradeShip`, `WarShip`, `WorldMapShip`, `EventTradeShip` |
//! | Public building | `PublicServiceBuilding` |
//! | Other | everything else (exposed generically, no typed editor) |
//!
//! Inherited assets (a `BaseAssetGUID` without a direct `Template`) are
//! classified by their resolved effective template. Their `Values` only hold
//! overrides, so missing fields are reported as `None`/empty lists and list
//! placeholders such as `VectorElement` are preserved through
//! [`ListEntry`] / [`SectionView`].
//!
//! # Paths
//!
//! [`AssetPath`] addresses elements relative to the `<Asset>` node, using
//! slash-separated element names and 0-based indexes for list items:
//!
//! * `Values/Product/BasePrice`
//! * `Values/Cost/Costs/Item[1]/Amount`
//! * `Values/Maintenance/Maintenances/Item[0]/Product`
//!
//! Reading is tolerant (`None` for absent elements). Editing:
//!
//! * [`AssetEditor::set_text`] updates an existing scalar leaf (or creates the
//!   leaf when its parent already exists) and is a byte-preserving no-op when
//!   the value is already identical.
//! * [`AssetEditor::set_text_creating`] additionally creates missing
//!   intermediate elements, but only below `Values`; it never invents
//!   `<Template>` or other asset-level children.
//! * [`AssetEditor::append_child_element`] / [`AssetEditor::append_list_item`]
//!   add list entries; [`AssetEditor::remove`] removes a subtree addressed by
//!   path. All of them report structured [`TypedError`]s instead of panicking.
//!
//! # Validation
//!
//! [`AssetView::validate`] returns a [`ValidationReport`] with structured
//! [`TypedDiagnostic`]s: missing/empty/invalid/duplicate identity fields,
//! unresolved inheritance, unknown templates, non-numeric values in known
//! numeric fields, and a deliberately conservative region/workforce mismatch
//! check for farms and factories.
//!
//! ```
//! use modtool_anno::typed::{AssetEditor, AssetPath};
//! use modtool_core::asset_xml::Document;
//!
//! let mut document = Document::parse(
//!     "<Assets><Asset><Template>Product</Template><Values>\
//!      <Standard><GUID>1010196</GUID><Name>timber</Name></Standard>\
//!      <Product><BasePrice>5</BasePrice></Product></Values></Asset></Assets>",
//! )
//! .unwrap();
//! let mut editor = AssetEditor::for_guid(&mut document, None, "1010196").unwrap();
//! assert_eq!(editor.family().to_string(), "product");
//! editor
//!     .set_text(&AssetPath::parse("Values/Product/BasePrice").unwrap(), "7")
//!     .unwrap();
//! assert_eq!(
//!     editor
//!         .read_i64(&AssetPath::parse("Values/Product/BasePrice").unwrap())
//!         .unwrap(),
//!     Some(7)
//! );
//! assert!(editor.validate().is_valid());
//! ```

mod editor;
mod fields;
mod model;
mod path;
mod util;
mod validate;

use modtool_core::asset_xml::{NodeId, XmlError};
use thiserror::Error;

pub use editor::{AssetEditor, AssetView, EditOutcome, ListEntry};
pub use fields::{
    AssetProjection, AttackableFields, AttackerFields, BuildingFields, CostEntry,
    ExpeditionAttributeEntry, ExpeditionFields, FactoryItem, FamilyFields, FieldValue,
    ItemActionFields, ItemContainerFields, ItemFields, MaintenanceEntry, ProductFields,
    PublicServiceFields, SectionView, ShipFields, StandardFields, WalkingFields,
};
pub use path::{AssetPath, PathSegment};
pub use util::{join_semicolon_list, split_semicolon_list};
pub use validate::{
    DiagnosticCode, Severity, TypedDiagnostic, ValidationReport, workforce_region_for_product,
};

/// Well-known asset-relative paths for properties exposed by the typed
/// projections. Paths are plain strings so they can be parsed with
/// [`AssetPath::parse`] or used directly in UI field descriptors.
pub mod paths {
    pub const TEMPLATE: &str = "Template";
    pub const BASE_ASSET_GUID: &str = "BaseAssetGUID";
    pub const VALUES: &str = "Values";

    pub const STANDARD_GUID: &str = "Values/Standard/GUID";
    pub const STANDARD_NAME: &str = "Values/Standard/Name";
    pub const STANDARD_ICON_FILENAME: &str = "Values/Standard/IconFilename";
    pub const STANDARD_INFO_DESCRIPTION: &str = "Values/Standard/InfoDescription";
    pub const STANDARD_ID: &str = "Values/Standard/ID";

    pub const PRODUCT: &str = "Values/Product";
    pub const PRODUCT_BASE_PRICE: &str = "Values/Product/BasePrice";
    pub const PRODUCT_PRODUCT_CATEGORY: &str = "Values/Product/ProductCategory";
    pub const PRODUCT_CIV_LEVEL: &str = "Values/Product/CivLevel";
    pub const PRODUCT_ASSOCIATED_REGION: &str = "Values/Product/AssociatedRegion";
    pub const PRODUCT_STORAGE_LEVEL: &str = "Values/Product/StorageLevel";
    pub const PRODUCT_PATH_LAYER: &str = "Values/Product/PathLayer";
    pub const PRODUCT_IS_ABSTRACT: &str = "Values/Product/IsAbstract";
    pub const PRODUCT_IS_STRATEGIC_RESOURCE: &str = "Values/Product/IsStrategicResource";
    pub const PRODUCT_IS_WORKFORCE: &str = "Values/Product/IsWorkforce";
    pub const PRODUCT_CAN_BE_NEGATIVE: &str = "Values/Product/CanBeNegative";
    pub const PRODUCT_DELTA_ONLY: &str = "Values/Product/DeltaOnly";
    pub const PRODUCT_COLOR: &str = "Values/Product/ProductColor";
    pub const PRODUCT_PRODUCTION_REGIONS: &str = "Values/Product/ProductionRegions";

    pub const EXPEDITION_ATTRIBUTE: &str = "Values/ExpeditionAttribute";
    pub const EXPEDITION_BASE_MORALE: &str = "Values/ExpeditionAttribute/BaseMorale";
    pub const EXPEDITION_ATTRIBUTES: &str = "Values/ExpeditionAttribute/ExpeditionAttributes";
    pub const EXPEDITION_ITEM_DIFFICULTIES: &str = "Values/ExpeditionAttribute/ItemDifficulties";
    pub const EXPEDITION_ITEM_REGIONS: &str = "Values/ExpeditionAttribute/ItemRegions";
    pub const EXPEDITION_FLUFF_TEXT: &str = "Values/ExpeditionAttribute/FluffText";

    pub const BUILDING: &str = "Values/Building";
    pub const BUILDING_ASSOCIATED_REGIONS: &str = "Values/Building/AssociatedRegions";
    pub const BUILDING_BUILD_MODE_RANDOM_ROTATION: &str = "Values/Building/BuildModeRandomRotation";
    pub const BUILDING_TERRAIN_TYPE: &str = "Values/Building/TerrainType";
    pub const BUILDING_TYPE: &str = "Values/Building/BuildingType";
    pub const BUILDING_CATEGORY_NAME: &str = "Values/Building/BuildingCategoryName";

    pub const COST: &str = "Values/Cost";
    pub const COST_COSTS: &str = "Values/Cost/Costs";
    pub const COST_INFLUENCE_COST_TYPE: &str = "Values/Cost/InfluenceCostType";
    pub const COST_INFLUENCE_COST_POINTS: &str = "Values/Cost/InfluenceCostPoints";

    pub const MAINTENANCE: &str = "Values/Maintenance";
    pub const MAINTENANCE_MAINTENANCES: &str = "Values/Maintenance/Maintenances";

    pub const FACTORY_BASE: &str = "Values/FactoryBase";
    pub const FACTORY_INPUTS: &str = "Values/FactoryBase/FactoryInputs";
    pub const FACTORY_OUTPUTS: &str = "Values/FactoryBase/FactoryOutputs";
    pub const FACTORY_CYCLE_TIME: &str = "Values/FactoryBase/CycleTime";
    pub const FACTORY_IS_MAIN_FACTORY: &str = "Values/FactoryBase/IsMainFactory";
    pub const FACTORY7: &str = "Values/Factory7";
    pub const FACTORY_NEEDED_FERTILITY: &str = "Values/Factory7/NeededFertility";

    pub const SLOT: &str = "Values/Slot";
    pub const SLOT_TYPE: &str = "Values/Slot/SlotType";
    pub const SLOT_WORK_AREA: &str = "Values/Slot/WorkArea";

    pub const OBJECT: &str = "Values/Object";
    pub const OBJECT_VARIATIONS: &str = "Values/Object/Variations";
    pub const MESH: &str = "Values/Mesh";
    pub const MESH_PLACEMENT: &str = "Values/Mesh/MeshPlacement";

    pub const ITEM: &str = "Values/Item";
    pub const ITEM_MAX_STACK_SIZE: &str = "Values/Item/MaxStackSize";
    pub const ITEM_RARITY: &str = "Values/Item/Rarity";
    pub const ITEM_TYPE: &str = "Values/Item/ItemType";
    pub const ITEM_TRADE_PRICE: &str = "Values/Item/TradePrice";
    pub const ITEM_ALLOCATION: &str = "Values/Item/Allocation";
    pub const ITEM_SET: &str = "Values/Item/ItemSet";
    pub const ITEM_EXCLUSIVE_GROUP: &str = "Values/Item/ExclusiveGroup";
    pub const ITEM_FLOTSAM: &str = "Values/Item/Flotsam";
    pub const ITEM_HAS_ACTION: &str = "Values/Item/HasAction";
    pub const ITEM_EFFECT: &str = "Values/ItemEffect";
    pub const ITEM_EFFECT_TARGETS: &str = "Values/ItemEffect/EffectTargets";
    pub const ITEM_ACTION: &str = "Values/ItemAction";

    pub const WALKING: &str = "Values/Walking";
    pub const ATTACKABLE: &str = "Values/Attackable";
    pub const ATTACKER: &str = "Values/Attacker";
    pub const ITEM_CONTAINER: &str = "Values/ItemContainer";
    pub const SHIP_MAINTENANCE: &str = "Values/ShipMaintenance";
    pub const SHIP_MAINTENANCE_VALUE: &str = "Values/ShipMaintenance/Maintenance";
    pub const TRADE_ROUTE_VEHICLE: &str = "Values/TradeRouteVehicle";
    pub const EVENT_TRADER: &str = "Values/EventTrader";

    pub const PUBLIC_SERVICE: &str = "Values/PublicService";
    pub const PUBLIC_SERVICE_FULL_SATISFACTION_DISTANCE: &str =
        "Values/PublicService/FullSatisfactionDistance";
    pub const PUBLIC_SERVICE_NO_SATISFACTION_DISTANCE: &str =
        "Values/PublicService/NoSatisfactionDistance";
    pub const PUBLIC_SERVICE_OUTPUTS: &str = "Values/PublicService/PublicServiceOutputs";
}

/// Structured error returned by typed reads and edits.
///
/// XML-level failures are wrapped from [`XmlError`]; everything else is a
/// typed path/edit error. No operation in this module panics on bad input.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum TypedError {
    #[error(transparent)]
    Xml(#[from] XmlError),

    #[error("asset with GUID {guid:?} was not found in the document")]
    AssetNotFound { guid: String },

    #[error("node {node:?} is not an <Asset> element")]
    NotAnAsset { node: NodeId },

    #[error("invalid asset path {input:?}: {reason}")]
    InvalidPath { input: String, reason: String },

    #[error("path {path} cannot be resolved: {reason}")]
    PathNotFound { path: String, reason: String },

    #[error("path {path} is not scalar: {reason}")]
    NotScalar { path: String, reason: String },

    #[error("cannot create {path}: {reason}")]
    CannotCreate { path: String, reason: String },

    #[error("invalid value {value:?} at {path}: expected {expected}")]
    InvalidValue {
        path: String,
        value: String,
        expected: &'static str,
    },

    #[error("cannot remove {path}: {reason}")]
    CannotRemove { path: String, reason: String },
}
