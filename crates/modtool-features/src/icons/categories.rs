//! The groups of the templates (`$__TEMPLATES_*`, 38229-38234).

/// `$__TEMPLATES_PRODUCTS` (38229), trailing empty slot omitted, and the
/// airship goods of the game.
const TEMPLATES_PRODUCTS: &[&str] = &["Product", "Product_Ammunition"];

/// `$__TEMPLATES_FARMS` (38230), trailing empty slots omitted; the last is a
/// farm of the farm editor that the original left out.
const TEMPLATES_FARMS: &[&str] = &[
    "FarmBuilding",
    "FreeAreaBuilding",
    "HeavyFreeAreaBuilding",
    "FreeAreaRecipeBuilding",
    "FarmBuilding_Arctic",
    "FarmBuilding_Electrifiable",
    "FreeAreaBuilding_BuildPermit",
    "FarmBuilding_BuildPermit",
    "HeavyFreeAreaBuilding_Arctic",
    "FreeAreaBuilding_Arctic",
];

/// `$__TEMPLATES_FACTORIES` (38231), trailing empty slots omitted.
const TEMPLATES_FACTORIES: &[&str] = &[
    "FactoryBuilding7",
    "FactoryBuilding7_Arctic",
    "HeavyFactoryBuilding",
    "SlotFactoryBuilding7",
    "SlotFactoryBuilding7_Arctic",
    "FactoryBuilding7_BuildPermit",
    "PostBoxBuildingWithDepot",
];

/// `$__TEMPLATES_ITEMS` (38232), trailing empty slots omitted.
const TEMPLATES_ITEMS: &[&str] = &[
    "GuildhouseItem",
    "HarborOfficeItem",
    "ShipSpecialist",
    "TownhallItem",
    "VehicleItem",
    "CultureItem",
    "QuestItem",
    "ItemSpecialAction",
    "CultureBuff",
    "GuildhouseBuff",
    "VehicleBuff",
    "TownhallBuff",
    "HarbourOfficeBuff",
];

/// `$__TEMPLATES_VEHICLES` (38233), trailing empty slots omitted.
const TEMPLATES_VEHICLES: &[&str] = &[
    "AirShip",
    "WarAirShip",
    "DivingBellShip",
    "TradeShip",
    "TradeShipPermit",
    "WarShip",
    "EventTradeShip",
];

/// `$__TEMPLATES_PUBLIC` (38234), trailing empty slots omitted.
const TEMPLATES_PUBLIC: &[&str] = &[
    "PowerplantBuilding",
    "PublicServiceBuilding",
    "PublicServiceBuildingWithBus",
    "CityInstitutionBuilding",
    "CityInstitutionBuilding_Africa",
    "CultureBuilding",
    "HarborDepot",
    "HarborWarehouseStrategic",
    "HarborLandingStage7",
    "HarborLandingStage7_BuildPermit",
    "DocklandStorageModule",
    "HarborWarehouse7",
    "Warehouse",
    "HarborOffice",
    "Guildhouse",
    "Heater_Arctic",
    "Market",
    "Shipyard",
    "Monument_with_Shipyard",
    "ResearchCenter",
    "Docklands",
    "WorkforceConnector",
    "IrrigationPropagationSource",
    // Buildings of the public editor that the original left out.
    "CityInstitutionBuildingAdvanced",
    "CityInstitutionBuildingHeated",
    "CultureBuildingColony",
    "DocklandMain",
    "DocklandPierModule",
    "PublicServiceBuildingWithMusicInfluencer",
];

/// Folder categories used by `GENICONLIB` (43161–43173), in branch order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IconCategory {
    /// `$__TEMPLATES_PRODUCTS` → `GT("Products")`.
    Products,
    /// `$__TEMPLATES_FARMS` → `GT("Farms")`.
    Farms,
    /// `$__TEMPLATES_FACTORIES` → `GT("Factories")`.
    Factories,
    /// `$__TEMPLATES_ITEMS` → `GT("Items")`.
    Items,
    /// `$__TEMPLATES_VEHICLES` → `GT("Vehicles")`.
    Vehicles,
    /// `$__TEMPLATES_PUBLIC` → `GT("Public")`.
    Public,
}

impl IconCategory {
    /// All categories in `GENICONLIB` branch order.
    pub const ALL: [IconCategory; 6] = [
        IconCategory::Products,
        IconCategory::Farms,
        IconCategory::Factories,
        IconCategory::Items,
        IconCategory::Vehicles,
        IconCategory::Public,
    ];

    /// English translation key passed to `GT` (43162–43172).
    pub const fn translation_key(self) -> &'static str {
        match self {
            IconCategory::Products => "Products",
            IconCategory::Farms => "Farms",
            IconCategory::Factories => "Factories",
            IconCategory::Items => "Items",
            IconCategory::Vehicles => "Vehicles",
            IconCategory::Public => "Public",
        }
    }

    /// Templates belonging to this category (`$__TEMPLATES_*` array).
    pub const fn templates(self) -> &'static [&'static str] {
        match self {
            IconCategory::Products => TEMPLATES_PRODUCTS,
            IconCategory::Farms => TEMPLATES_FARMS,
            IconCategory::Factories => TEMPLATES_FACTORIES,
            IconCategory::Items => TEMPLATES_ITEMS,
            IconCategory::Vehicles => TEMPLATES_VEHICLES,
            IconCategory::Public => TEMPLATES_PUBLIC,
        }
    }
}

/// Case-insensitive `_ARRAYSEARCH($__TEMPLATES_*, $TEMPLATE)` in `GENICONLIB`
/// branch order (43161–43173).
///
/// The AutoIt default of `_ArraySearch` is case-insensitive; an empty
/// template is not classified (deviation 2).
pub fn icon_category(template: &str) -> Option<IconCategory> {
    if template.is_empty() {
        return None;
    }
    IconCategory::ALL.into_iter().find(|category| {
        category
            .templates()
            .iter()
            .any(|candidate| candidate.eq_ignore_ascii_case(template))
    })
}
