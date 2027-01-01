//! The Public editor's object: `__LOADPUBLICXML` (60305) reads an asset into
//! the texts of the form, `SAVEPUBLIC` (60688) writes all of them back.

use modtool_core::asset_xml::{Document, NodeId, XmlError};
use modtool_core::autoit::autoit_int;

use crate::costs::{idle_upkeep, rows_without_slot, shown_cost};
use crate::editors::{RegionSet, TerrainType, mod_icon_filename, path_node, path_text};
use crate::modops::ModOpRequest;

/// `$SERVICETAGS` (60320)
const SERVICE_TAGS: [&str; 5] = ["Illness", "Fire", "Riot", "Explosion", "ArcticIllness"];
/// Workforce of the regions (60997)
const WORKFORCE_ARCTIC: [&str; 2] = ["112653", "112654"];
const WORKFORCE_AFRICA: [&str; 2] = ["114340", "114341"];

/// Oil: buildings that use it are supplied by railway (60765).
const OIL: &str = "1010566";

/// What a public building can do. The editor shows, reads and writes the
/// fields of its kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PublicFamily {
    /// The only one without effect lists.
    Research,
    Shipyard,
    Pier,
    Warehouse,
    Culture,
    Institution,
    Service,
    Powerplant,
    Guildhouse,
    Heater,
    Other,
}

/// The token the game uses for an influence cost type picked through the old list (66803 has
/// `Guildhouse`, the game writes `GuildHouse`).
pub fn influence_cost_type_value(value: &str) -> &str {
    if value == "Guildhouse" {
        "GuildHouse"
    } else {
        value
    }
}

impl PublicFamily {
    /// The conditions of `UPDATEPUBLICGUI` (60067-60207).
    pub fn of(template: &str) -> Self {
        let has = |part: &str| template.contains(part);
        if template.ends_with("Item") || template.ends_with("Buff") {
            // Items and effects like `GuildhouseItem` are only named after the building.
            Self::Other
        } else if template == "ResearchCenter" {
            Self::Research
        } else if has("Shipyard") {
            Self::Shipyard
        } else if has("HarborLandingStage7") || has("DocklandPierModule") {
            Self::Pier
        } else if has("Warehouse") || has("DocklandStorageModule") || has("HarborDepot") {
            Self::Warehouse
        } else if has("CultureBuilding") {
            Self::Culture
        } else if has("CityInstitutionBuilding") {
            Self::Institution
        } else if has("PublicServiceBuilding") || template == "Market" {
            Self::Service
        } else if has("PowerplantBuilding") {
            Self::Powerplant
        } else if has("Guildhouse") || has("HarborOffice") || has("DocklandMain") {
            Self::Guildhouse
        } else if has("Heater_Arctic") {
            Self::Heater
        } else {
            Self::Other
        }
    }
}

/// Who a city institution sends out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolver {
    Hospital,
    Fire,
    Police,
    Arctic,
}

/// Unit and special unit of hospital, fire station, police and ranger station: those of the Old
/// World, of Enbesa and of the electric buildings. The original knows the first row and the fire
/// station of Enbesa.
const RESOLVER_UNITS: [[(&str, &str); 4]; 3] = [
    [
        ("100583", "100584"),
        ("100579", "100580"),
        ("100581", "100582"),
        ("114895", "114896"),
    ],
    [
        ("127946", "127947"),
        ("124856", "124857"),
        ("127944", "127945"),
        ("114895", "114896"),
    ],
    [
        ("19758", "7268"),
        ("19756", "7266"),
        ("19757", "7267"),
        ("114895", "114896"),
    ],
];

impl Resolver {
    const ALL: [Self; 4] = [Self::Hospital, Self::Fire, Self::Police, Self::Arctic];

    fn from_unit(unit: &str) -> Option<Self> {
        let column =
            |units: &[(&str, &str); 4]| units.iter().position(|(normal, _)| *normal == unit);
        RESOLVER_UNITS
            .iter()
            .find_map(column)
            .map(|column| Self::ALL[column])
    }

    /// The units of the same kind of building as the one that sends `unit` out now.
    fn units(self, unit: &str) -> (&'static str, &'static str) {
        let knows = |units: &&[(&str, &str); 4]| units.iter().any(|(normal, _)| *normal == unit);
        RESOLVER_UNITS
            .iter()
            .find(knows)
            .unwrap_or(&RESOLVER_UNITS[0])[self as usize]
    }

    /// Texts of `IncidentResolver` (60923-60965). The original gives the ranger station the number
    /// of its headline as an icon.
    fn texts(self) -> [(&'static str, &'static str); 4] {
        let [construction, headline, icon] = match self {
            Self::Hospital => ["15224", "3781", "501922"],
            Self::Fire => ["17463", "3779", "500323"],
            Self::Police => ["17464", "3780", "500322"],
            Self::Arctic => ["116231", "116232", "501922"],
        };
        [
            ("DuringConstructionText", construction),
            ("DuringIncidentHeadline", headline),
            ("ActionButtonText", "3690"),
            ("DuringIncidentHeadlineIcon", icon),
        ]
    }
}

/// A product with its amount, as costs and maintenance show it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Amount {
    pub guid: String,
    pub amount: String,
}

/// How an institution influences one kind of incident.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Influence {
    pub value: String,
    pub distance: String,
}

/// The texts of the form.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PublicModel {
    pub guid: String,
    pub template: String,
    pub name: String,
    pub description_guid: String,
    /// `IconFilename`
    pub icon: String,
    /// `Filename` of the first variation
    pub model_file: String,
    pub regions: RegionSet,
    pub terrain: TerrainType,
    /// `$CADDDECAL`
    pub decals: bool,
    pub influence_type: String,
    pub influence_points: String,
    pub costs: [Amount; 6],
    pub maintenance: [Amount; 2],
    /// `$IWAREHOUSE1`-`3`: storage or loading speed, queue or piers, tier.
    pub warehouse: [String; 3],
    pub picking_asset: String,
    pub upgrade: String,
    /// `$IFULLSATISFACTIONDISTANCE`: also the module radius, the heat range
    /// and the range of items.
    pub full_distance: String,
    /// `$INOSATISFACTIONDISTANCE`: also the connector limit and the sockets.
    pub no_distance: String,
    /// `$CWAREHOUSE3`: item ranges may overlap.
    pub overlap: bool,
    /// `$IOUTPUTGUID`: the service, or the input of power plants and heaters.
    pub output: String,
    pub input_amount: String,
    pub storage_amount: String,
    /// `$IOUTPUTPOWERGUID`
    pub output_power: String,
    /// `None` when no radio button is checked.
    pub resolver: Option<Resolver>,
    pub resolver_count: String,
    /// In the order of [`SERVICE_TAGS`].
    pub services: [Influence; 5],
    pub ships: Vec<String>,
    pub needs_power: bool,
    /// Module of a culture building; decides its picture.
    pub module: String,
}

impl PublicModel {
    pub fn family(&self) -> PublicFamily {
        PublicFamily::of(&self.template)
    }

    /// `__LOADPUBLICXML` (60305-60571) with the empty values of `ZEROPUBLIC`
    /// (59959).
    pub fn load(doc: &Document, asset: NodeId) -> Self {
        let value = |path: &[&str]| {
            let path: Vec<&str> = std::iter::once("Values")
                .chain(path.iter().copied())
                .collect();
            path_text(doc, asset, &path).unwrap_or_default()
        };
        // References and tiers count only when they are not 0.
        let number = |path: &[&str]| {
            let text = value(path);
            if autoit_int(&text) == 0 {
                String::new()
            } else {
                text
            }
        };
        let or = |text: String, default: &str| {
            if text.is_empty() {
                default.to_owned()
            } else {
                text
            }
        };
        let template = path_text(doc, asset, &["Template"]).unwrap_or_default();
        let family = PublicFamily::of(&template);
        let terrain = TerrainType::from_xml(
            path_text(doc, asset, &["Values", "Building", "TerrainType"]).as_deref(),
        );
        // GETOBJECTREGION (63106)
        let region = value(&["Building", "AssociatedRegions"]);
        let regions = if region.is_empty() && template.contains("Arctic") {
            RegionSet::from_region_string("Arctic")
        } else {
            RegionSet::from_region_string(&region)
        };
        // What a building without a value of its own takes from its template.
        let influence_type = match family {
            PublicFamily::Guildhouse if template == "Guildhouse" => "GuildHouse",
            PublicFamily::Guildhouse if template == "HarborOffice" => "HarborOffice",
            _ => "None",
        };
        let decal = value(&["Blocking", "GroundDecalAsset"]);
        let mut model = Self {
            guid: value(&["Standard", "GUID"]),
            name: value(&["Standard", "Name"]),
            description_guid: value(&["Standard", "InfoDescription"]),
            icon: value(&["Standard", "IconFilename"]),
            model_file: value(&["Object", "Variations", "Item", "Filename"]),
            regions,
            terrain,
            // The original ticks the box for every building on water, whether it has one or not.
            decals: terrain != TerrainType::Terrain && autoit_int(&decal) > 0,
            // "None" is what the button shows without a type (48523).
            influence_type: or(value(&["Cost", "InfluenceCostType"]), influence_type),
            influence_points: value(&["Cost", "InfluenceCostPoints"]),
            costs: load_costs(doc, asset, region == "Africa"),
            maintenance: load_maintenance(doc, asset),
            full_distance: "50".to_owned(),
            no_distance: "100".to_owned(),
            template,
            ..Self::default()
        };
        match family {
            PublicFamily::Pier | PublicFamily::Warehouse => {
                let (first, second): (&[&str], &[&str]) = if family == PublicFamily::Pier {
                    (
                        &["LoadingPier", "LoadingSpeed"],
                        &["LoadingPier", "NumOfPiers"],
                    )
                } else {
                    (&["Warehouse", "WarehouseStorage", "StorageMax"], &QUEUE)
                };
                model.warehouse = [
                    value(first),
                    value(second),
                    number(&["Upgradable", "CurrentTier"]),
                ];
                if model.template == "HarborWarehouse7" {
                    model.warehouse[0] = or(std::mem::take(&mut model.warehouse[0]), "100");
                }
                model.picking_asset = number(&["Building", "PickingAsset"]);
                model.upgrade = number(&["Upgradable", "NextGUID"]);
            }
            PublicFamily::Culture => {
                model.full_distance = or(value(&["ModuleOwner", "ModuleBuildRadius"]), "0");
                model.no_distance = or(value(&CONNECTORS), "0");
                model.module = value(&["ModuleOwner", "ConstructionOptions", "Item", "ModuleGUID"]);
            }
            PublicFamily::Powerplant | PublicFamily::Heater => {
                let input = ["FactoryBase", "FactoryInputs", "Item"];
                let input = |name| value(&[input[0], input[1], input[2], name]);
                model.output = input("Product");
                if !model.output.is_empty() {
                    model.input_amount = input("Amount");
                    model.storage_amount = input("StorageAmount");
                }
                model.output_power = value(&SERVICE_PRODUCT);
                let heat = value(&["HeatProvider", "HeatRange"]);
                model.full_distance = or(
                    heat,
                    if family == PublicFamily::Heater {
                        "18"
                    } else {
                        "50"
                    },
                );
                // The oil power plant has its range only here. The original
                // shows its standard values and would save them.
                let range = value(&["Powerplant", "IndustrializationDistance"]);
                if !range.is_empty() {
                    model.full_distance.clone_from(&range);
                    model.no_distance = range;
                }
            }
            PublicFamily::Institution => {
                let count = value(&["IncidentResolver", "ResolverUnitCount"]);
                model.resolver_count = if autoit_int(&count) == 0 {
                    "1".to_owned()
                } else {
                    count
                };
                model.resolver = Resolver::from_unit(&value(&["IncidentResolver", "ResolverUnit"]));
                for (service, tag) in model.services.iter_mut().zip(SERVICE_TAGS) {
                    let influence = |name| value(&["IncidentInfluencer", "Influence", tag, name]);
                    service.value = influence("Influence");
                    if !service.value.is_empty() {
                        service.distance = influence("Distance");
                    }
                }
            }
            PublicFamily::Service => model.output = value(&SERVICE_PRODUCT),
            PublicFamily::Guildhouse => {
                model.full_distance = or(value(&["ItemContainer", "SocketScopeRadius"]), "20");
                model.no_distance = or(value(&["ItemContainer", "SocketCount"]), "3");
                model.overlap = value(&OVERLAP) == "none";
            }
            PublicFamily::Shipyard => {
                model.needs_power = value(&POWER) == "1";
                model.ships = path_node(doc, asset, &["Values", "Shipyard", "AssemblyOptions"])
                    .into_iter()
                    .flat_map(|options| doc.children_named(options, "Item"))
                    .filter_map(|item| doc.child_text(item, "Vehicle"))
                    .map(|text| text.trim().to_owned())
                    .filter(|text| !text.is_empty())
                    .collect();
            }
            PublicFamily::Research | PublicFamily::Other => {}
        }
        // The service distances win over everything else (60548).
        for (field, name) in [
            (&mut model.full_distance, "FullSatisfactionDistance"),
            (&mut model.no_distance, "NoSatisfactionDistance"),
        ] {
            let distance = value(&["PublicService", name]);
            if !distance.is_empty() {
                *field = distance;
            }
        }
        model
    }

    /// Saves the building in the `Asset` of `doc`. `model_file` is the file of the chosen 3D
    /// model, if there is one. Only what was changed is written; the original writes everything
    /// its window shows and loses the rest.
    pub fn save(&self, doc: &mut Document, model_file: Option<&str>) -> Result<(), XmlError> {
        let Some(asset) = doc.root_element() else {
            return self.save_all(doc, model_file);
        };
        let before = Self::load(doc, asset);
        doc.write_changes(
            |old| before.save_all(old, None),
            |new| self.save_all(new, model_file),
        )
    }

    /// `SAVEPUBLIC` (60752-60988)
    fn save_all(&self, doc: &mut Document, model_file: Option<&str>) -> Result<(), XmlError> {
        let oil = self.rail_input(doc) == OIL;
        doc.replace_node("Asset", "Template", &self.template)?;
        for (name, text) in [
            ("GUID", self.guid.as_str()),
            ("Name", &self.name),
            ("IconFilename", &mod_icon_filename(&self.name)),
            ("InfoDescription", &self.description_guid),
        ] {
            if name == "InfoDescription" && text.is_empty() {
                doc.delete_node("Asset/Values/Standard/InfoDescription")?;
            } else {
                put(doc, "Asset/Values/Standard", name, text)?;
            }
        }
        let variations = "Asset/Values/Object/Variations";
        if let Some(file) = model_file
            && has(doc, variations)
        {
            let item = format!("{variations}/Item");
            ensure(doc, &item)?;
            doc.replace_node(&(item + "[1]"), "Filename", file)?;
        }

        let family = self.family();
        if self.template == "Shipyard" {
            self.save_shipyard(doc)?;
        } else if !matches!(family, PublicFamily::Pier | PublicFamily::Warehouse) {
            let (layers, count) = if oil {
                ("Street;Railway", "0")
            } else {
                ("Street", "1")
            };
            // What the object has stays (6006 and the two research buildings
            // have two transporters); the original always writes these two
            // values anew (60770-60783).
            let node = "Asset/Values/LogisticNode";
            for (name, text) in [("PathLayers", layers), ("TransporterCountMax", count)] {
                if doc.value(&format!("{node}/{name}")).is_none() {
                    doc.replace_node(node, name, text)?;
                }
            }
        }
        match family {
            PublicFamily::Pier | PublicFamily::Warehouse => self.save_warehouse(doc)?,
            PublicFamily::Culture => {
                let owner = "Asset/Values/ModuleOwner";
                put_number(doc, owner, "ModuleBuildRadius", &self.full_distance)?;
                let connector = format!("{owner}/ModuleLimits/Connector");
                put_number(doc, &connector, "Limit", &self.no_distance)?;
            }
            PublicFamily::Service | PublicFamily::Powerplant => self.save_service(doc)?,
            PublicFamily::Heater => {
                let heat = "Asset/Values/HeatProvider";
                put(doc, heat, "HeatRange", &self.full_distance)?;
                self.save_input(doc)?;
            }
            PublicFamily::Institution => self.save_institution(doc)?,
            PublicFamily::Guildhouse => {
                let container = "Asset/Values/ItemContainer";
                let overlap = format!("{container}/{}", OVERLAP[1]);
                if self.overlap {
                    put(doc, container, OVERLAP[1], "none")?;
                } else if doc.value(&overlap).as_deref() == Some("none") {
                    // The original forgets this, so the box could not be
                    // cleared.
                    doc.delete_node(&overlap)?;
                }
                put(doc, container, "SocketScopeRadius", &self.full_distance)?;
                let sockets = autoit_int(&self.no_distance).clamp(1, 4).to_string();
                put(doc, container, "SocketCount", &sockets)?;
            }
            PublicFamily::Research | PublicFamily::Shipyard | PublicFamily::Other => {}
        }
        self.save_terrain(doc)?;
        self.save_costs(doc)?;
        let regions = self.regions.to_region_string();
        doc.replace_node("Asset/Values/Building", "AssociatedRegions", &regions)
    }

    /// The product the building is supplied with. The original looks at the
    /// one before the change.
    fn rail_input(&self, doc: &Document) -> String {
        let family = self.family();
        if matches!(family, PublicFamily::Powerplant | PublicFamily::Heater)
            && !self.output.is_empty()
        {
            return self.output.clone();
        }
        doc.value("Asset/Values/FactoryBase/FactoryInputs/Item/Product")
            .unwrap_or_default()
    }

    fn save_shipyard(&self, doc: &mut Document) -> Result<(), XmlError> {
        let power = if self.needs_power { "1" } else { "0" };
        doc.replace_node("Asset/Values/Industrializable", POWER[1], power)?;
        let yard = "Asset/Values/Shipyard";
        doc.replace_node(yard, "AssemblyOptions", "")?;
        for ship in &self.ships {
            add_item(
                doc,
                &format!("{yard}/AssemblyOptions"),
                &[("Vehicle", ship)],
            )?;
        }
        Ok(())
    }

    fn save_warehouse(&self, doc: &mut Document) -> Result<(), XmlError> {
        let upgradable = "Asset/Values/Upgradable";
        let had_upgrade = doc
            .value(&format!("{upgradable}/NextGUID"))
            .is_some_and(|guid| !guid.is_empty());
        let building = "Asset/Values/Building";
        put_number(doc, building, "PickingAsset", &self.picking_asset)?;
        put_number(doc, upgradable, "NextGUID", &self.upgrade)?;
        if autoit_int(&self.upgrade) > 0 && !had_upgrade {
            // A new upgrade costs twice as much as the building.
            doc.replace_node(upgradable, "UpgradeCost", "")?;
            let list = format!("{upgradable}/UpgradeCost");
            for cost in &self.costs {
                let amount = autoit_int(&cost.amount);
                if amount > 0 {
                    let amount = (amount * 2).to_string();
                    let fields = [("Amount", amount.as_str()), ("Ingredient", &cost.guid)];
                    add_item(doc, &list, &fields)?;
                }
            }
        }
        let [first, second, tier] = &self.warehouse;
        put_number(doc, upgradable, "CurrentTier", tier)?;
        if self.family() == PublicFamily::Pier {
            let pier = "Asset/Values/LoadingPier";
            put_text(doc, pier, "LoadingSpeed", first)?;
            put_text(doc, pier, "NumOfPiers", second)
        } else {
            let storage = "Asset/Values/Warehouse/WarehouseStorage";
            put_text(doc, storage, "StorageMax", first)?;
            let queue = "Asset/Values/LogisticNode/QueueConfiguration";
            put_text(doc, queue, QUEUE[2], second)
        }
    }

    fn save_service(&self, doc: &mut Document) -> Result<(), XmlError> {
        let service = "Asset/Values/PublicService";
        ensure(doc, service)?;
        for (name, distance) in [
            ("FullSatisfactionDistance", &self.full_distance),
            ("NoSatisfactionDistance", &self.no_distance),
        ] {
            if !distance.is_empty() {
                doc.replace_node(service, name, distance)?;
            }
        }
        let mut product = &self.output;
        if self.family() == PublicFamily::Powerplant {
            // Not the input: the original writes that when no output is
            // chosen, and the plant would supply oil instead of electricity.
            product = &self.output_power;
            let plant = "Asset/Values/Powerplant";
            put(doc, plant, "IndustrializationDistance", &self.no_distance)?;
            put(doc, plant, "ElectricityDistance", &self.no_distance)?;
            self.save_input(doc)?;
        }
        let outputs = format!("{service}/{}", SERVICE_PRODUCT[1]);
        if product.is_empty() {
            return doc.delete_node(&outputs);
        }
        doc.replace_node(service, SERVICE_PRODUCT[1], "")?;
        add_item(doc, &outputs, &[("Product", product)])
    }

    /// The input of power plants and heaters.
    fn save_input(&self, doc: &mut Document) -> Result<(), XmlError> {
        if self.output.is_empty() {
            return Ok(());
        }
        let or = |text: &str, default: &str| {
            if autoit_int(text) == 0 { default } else { text }.to_owned()
        };
        let factory = "Asset/Values/FactoryBase";
        put(doc, factory, "FactoryInputs", "")?;
        add_item(
            doc,
            &format!("{factory}/FactoryInputs"),
            &[
                ("Product", &self.output),
                ("Amount", &or(&self.input_amount, "1")),
                ("StorageAmount", &or(&self.storage_amount, "5")),
            ],
        )
    }

    fn save_institution(&self, doc: &mut Document) -> Result<(), XmlError> {
        let influencer = "Asset/Values/IncidentInfluencer";
        doc.replace_node("Asset/Values", "IncidentInfluencer", "")?;
        doc.create_child_node(influencer, "Influence", "")?;
        let mut incidents = Vec::new();
        for (tag, service) in SERVICE_TAGS.into_iter().zip(&self.services) {
            if service.value.is_empty() || service.distance.is_empty() {
                continue;
            }
            let influence = format!("{influencer}/Influence");
            doc.create_child_node(&influence, tag, "")?;
            let node = format!("{influence}/{tag}");
            doc.create_child_node(&node, "Influence", &service.value)?;
            doc.create_child_node(&node, "Distance", &service.distance)?;
            if tag != "Explosion" {
                incidents.push(tag);
            }
        }
        let resolver = "Asset/Values/IncidentResolver";
        let unit = doc
            .root_element()
            .and_then(|asset| doc.path_text(asset, &["Values", "IncidentResolver", "ResolverUnit"]))
            .map(|unit| unit.trim().to_owned())
            .unwrap_or_default();
        doc.replace_node("Asset/Values", "IncidentResolver", "")?;
        let count = if autoit_int(&self.resolver_count) == 0 {
            "2"
        } else {
            &self.resolver_count
        };
        doc.create_child_node(resolver, "ResolverUnitCount", count)?;
        // The original takes the arctic one for a unit it does not know.
        if let Some(kind) = self.resolver {
            let (normal, special) = kind.units(&unit);
            doc.create_child_node(resolver, "ResolverUnit", normal)?;
            doc.create_child_node(resolver, "SpecialUnit", special)?;
            doc.create_child_node(resolver, "ResolvableIncidents", &incidents.join(";"))?;
            for (name, text) in kind.texts() {
                doc.create_child_node(resolver, name, text)?;
            }
        }
        Ok(())
    }

    /// `XMLOUTPUTTERRAINTYPE` (59358)
    fn save_terrain(&self, doc: &mut Document) -> Result<(), XmlError> {
        let building = "Asset/Values/Building";
        doc.replace_node(building, "TerrainType", self.terrain.as_xml())?;
        let decals = self.decals && self.terrain != TerrainType::Terrain;
        let fields: &[(&str, &str)] = if !decals {
            &[
                ("GroundDecalAsset", "0"),
                ("GroundDecalAssetExtra", "0"),
                ("GroundDecalInvisible", "0"),
                ("HasBuildingBaseTiles", "0"),
            ]
        } else if self.regions.arctic {
            &[
                ("GroundDecalAsset", "114826"),
                ("GroundDecalInvisible", "113478"),
                ("HasBuildingBaseTiles", "1"),
            ]
        } else {
            &[
                ("GroundDecalAsset", "100446"),
                ("GroundDecalInvisible", "102459"),
                ("HasBuildingBaseTiles", "1"),
            ]
        };
        for (name, text) in fields {
            doc.replace_node("Asset/Values/Blocking", name, text)?;
        }
        Ok(())
    }

    /// `XMLSETCOSTS($OUTFILE, 1)` (59836): always all six items, because the
    /// game completes them by position, and the rows behind them.
    fn save_costs(&self, doc: &mut Document) -> Result<(), XmlError> {
        let cost = "Asset/Values/Cost";
        let list = format!("{cost}/Costs");
        let more = match doc.select(&list).first() {
            Some(&costs) => rows_without_slot(doc, costs)?,
            None => Vec::new(),
        };
        doc.replace_node("Asset/Values", "Cost", "")?;
        doc.create_child_node(cost, "Costs", "")?;
        for (index, row) in self.costs.iter().enumerate() {
            let mut fields = [("Ingredient", row.guid.as_str()), ("Amount", &row.amount)];
            // 59869: the last two have the amount first.
            if index > 3 {
                fields.reverse();
            }
            add_item(doc, &list, &fields)?;
        }
        if let Some(&costs) = doc.select(&list).first() {
            for row in more {
                doc.append_child(costs, row)?;
            }
        }
        for (name, text) in [
            ("InfluenceCostType", &self.influence_type),
            ("InfluenceCostPoints", &self.influence_points),
        ] {
            if !text.is_empty() {
                doc.create_child_node(cost, name, text)?;
            }
        }
        const LIST: &str = "Asset/Values/Maintenance/Maintenances";
        let rows: Vec<_> = (self.maintenance.iter())
            .filter(|row| autoit_int(&row.guid) > 0)
            .map(|row| (row, idle_upkeep(doc, LIST, &row.guid, &row.amount)))
            .collect();
        doc.replace_node("Asset/Values/Maintenance", "Maintenances", "")?;
        for (row, idle) in &rows {
            let mut fields = vec![("Product", row.guid.as_str()), ("Amount", &row.amount)];
            fields.extend(idle.as_deref().map(|idle| ("InactiveAmount", idle)));
            add_item(doc, LIST, &fields)?;
        }
        Ok(())
    }

    /// The changes that a public building needs in other assets (60989-61048).
    pub fn companion_modops(&self) -> Vec<ModOpRequest> {
        if self.template.contains("WorkforceConnector") {
            // The game has the lists of the Old and the New World itself.
            let regions = [
                (self.regions.arctic, "Arctic", WORKFORCE_ARCTIC),
                (self.regions.africa, "Africa", WORKFORCE_AFRICA),
            ];
            if !regions.iter().any(|(on, ..)| *on) {
                return Vec::new();
            }
            let mut payload = String::new();
            for (_, region, workforce) in regions.into_iter().filter(|(on, ..)| *on) {
                let items: String = workforce
                    .iter()
                    .map(|guid| format!("<Item><Workforce>{guid}</Workforce></Item>"))
                    .collect();
                payload += &format!("<{region}><WorkforceList>{items}</WorkforceList></{region}>");
            }
            let path = "/Values/ObjectmenuCommuterHarbourScene/WorkforceToRegion";
            return vec![ModOpRequest::new(
                modtool_core::modop_type::ADD,
                "501065",
                path,
                payload,
            )];
        }
        // The items that work around these buildings know their range.
        let items = match self.guid.as_str() {
            "112678" | "1010516" | "101284" | "117858" | "193990" => {
                "249965,269198,269203,269204,269205,269492,269493,269494,269495,269496,269497,269498,269499,269500,269501,269701,269702,269703,269704,269705,269706,269707,269708,269709,269710,269711,269712,269713,269714,269715,279502,280094,25647,25648,25649"
            }
            "100415" | "101285" | "117859" => "269127,269128,273695",
            "100586" | "101286" | "117860" => "269217,269218,269219,269220",
            "601470" => "279226,279227,279228,279229",
            _ => return Vec::new(),
        };
        let range = format!(
            "<ForwardEffectRange>{}</ForwardEffectRange>",
            autoit_int(&self.full_distance)
        );
        vec![
            ModOpRequest::new(
                modtool_core::modop_type::REMOVE,
                items,
                "/Values/EffectForward/ForwardEffectRange",
                "",
            ),
            ModOpRequest::new(
                modtool_core::modop_type::ADD,
                items,
                "/Values/EffectForward",
                range,
            ),
        ]
    }
}

const QUEUE: [&str; 3] = [
    "LogisticNode",
    "QueueConfiguration",
    "ProcessingQueueParallelCount",
];
const CONNECTORS: [&str; 4] = ["ModuleOwner", "ModuleLimits", "Connector", "Limit"];
const SERVICE_PRODUCT: [&str; 4] = ["PublicService", "PublicServiceOutputs", "Item", "Product"];
const OVERLAP: [&str; 2] = ["ItemContainer", "SocketScopeRadiusOverlapCategory"];
const POWER: [&str; 2] = ["Industrializable", "MandatoryIndustrialization"];

/// `XMLGETCOSTSFARMSFACTORIES` (51196)
fn load_costs(doc: &Document, asset: NodeId, africa: bool) -> [Amount; 6] {
    let mut costs: [Amount; 6] = Default::default();
    let rows = items(doc, asset, &["Values", "Cost", "Costs"]);
    for (index, (cost, item)) in costs.iter_mut().zip(rows).enumerate() {
        let text = |name| doc.child_text(item, name).unwrap_or_default();
        if let Some(slot) = shown_cost(
            text("Ingredient").trim(),
            text("Amount").trim(),
            africa,
            index,
        ) {
            *cost = Amount {
                guid: slot.ingredient,
                amount: slot.amount,
            };
        }
    }
    costs
}

fn load_maintenance(doc: &Document, asset: NodeId) -> [Amount; 2] {
    let mut maintenance: [Amount; 2] = Default::default();
    let rows = items(doc, asset, &["Values", "Maintenance", "Maintenances"]);
    for (row, item) in maintenance.iter_mut().zip(rows) {
        let text = |name| {
            doc.child_text(item, name)
                .unwrap_or_default()
                .trim()
                .to_owned()
        };
        if !text("Product").is_empty() {
            *row = Amount {
                guid: text("Product"),
                amount: text("Amount"),
            };
        }
    }
    maintenance
}

fn items(doc: &Document, asset: NodeId, path: &[&str]) -> Vec<NodeId> {
    path_node(doc, asset, path)
        .map(|list| doc.children_named(list, "Item").collect())
        .unwrap_or_default()
}

/// `Int(amount) / 2`
fn has(doc: &Document, path: &str) -> bool {
    !doc.select(path).is_empty()
}

/// Add the elements of `path` below `Asset` that are missing.
fn ensure(doc: &mut Document, path: &str) -> Result<(), XmlError> {
    if let Some((parent, name)) = path.rsplit_once('/')
        && !has(doc, path)
    {
        ensure(doc, parent)?;
        doc.create_child_node(parent, name, "")?;
    }
    Ok(())
}

/// `_XMLREPLACE` for a section that the asset may not have yet.
fn put(doc: &mut Document, path: &str, name: &str, text: &str) -> Result<(), XmlError> {
    ensure(doc, path)?;
    doc.replace_node(path, name, text)
}

/// Write the text, or leave the element out when there is none: an empty
/// number is no number.
fn put_text(doc: &mut Document, path: &str, name: &str, text: &str) -> Result<(), XmlError> {
    if text.is_empty() {
        doc.delete_node(&format!("{path}/{name}"))
    } else {
        put(doc, path, name, text)
    }
}

/// Like [`put_text`], but only numbers above 0 are written.
fn put_number(doc: &mut Document, path: &str, name: &str, text: &str) -> Result<(), XmlError> {
    let text = if autoit_int(text) > 0 { text } else { "" };
    put_text(doc, path, name, text)
}

fn add_item(doc: &mut Document, list: &str, fields: &[(&str, &str)]) -> Result<(), XmlError> {
    doc.create_child_node(list, "Item", "")?;
    for (name, text) in fields {
        doc.create_child_node(&format!("{list}/Item[last()]"), name, text)?;
    }
    Ok(())
}
