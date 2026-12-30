//! The Public editor's object: `__LOADPUBLICXML` (60305) reads an asset into
//! the texts of the form, `SAVEPUBLIC` (60688) writes all of them back.

use modtool_core::asset_xml::{Document, NodeId};

use crate::editors::{
    EditorError, RegionSet, TerrainType, autoit_int, ensure_path, mod_icon_filename, path_node,
    path_text, remove_children_named, set_child_text,
};
use crate::editors_objects::{
    MATERIAL_AFRICA, MATERIAL_MODERATE, ModOpRequest, SERVICE_TAGS, WORKFORCE_AFRICA,
    WORKFORCE_ARCTIC, WORKFORCE_COLONY01,
};

/// Oil: buildings that use it are supplied by railway (60765).
const OIL: &str = "1010566";
const COINS: &str = "1010017";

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

impl PublicFamily {
    /// The conditions of `UPDATEPUBLICGUI` (60067-60207).
    pub fn of(template: &str) -> Self {
        let has = |part: &str| template.contains(part);
        if template == "ResearchCenter" {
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

impl Resolver {
    fn from_unit(unit: &str) -> Option<Self> {
        Some(match unit {
            "100583" => Self::Hospital,
            "100579" | "124856" => Self::Fire,
            "100581" => Self::Police,
            "114895" => Self::Arctic,
            _ => return None,
        })
    }

    /// Units and texts of `IncidentResolver` (60923-60957).
    fn fields(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Hospital => &[
                ("ResolverUnit", "100583"),
                ("SpecialUnit", "100584"),
                ("DuringConstructionText", "15224"),
                ("DuringIncidentHeadline", "3781"),
                ("ActionButtonText", "3690"),
                ("DuringIncidentHeadlineIcon", "501922"),
            ],
            Self::Fire => &[
                ("ResolverUnit", "100579"),
                ("SpecialUnit", "100580"),
                ("DuringConstructionText", "17463"),
                ("DuringIncidentHeadline", "3779"),
                ("ActionButtonText", "3690"),
                ("DuringIncidentHeadlineIcon", "500323"),
            ],
            Self::Police => &[
                ("ResolverUnit", "100581"),
                ("SpecialUnit", "100582"),
                ("DuringConstructionText", "17464"),
                ("DuringIncidentHeadline", "3780"),
                ("ActionButtonText", "3690"),
                ("DuringIncidentHeadlineIcon", "500322"),
            ],
            Self::Arctic => &[
                ("ResolverUnit", "114895"),
                ("SpecialUnit", "114896"),
                ("DuringConstructionText", "116231"),
                ("DuringIncidentHeadlineIcon", "116232"),
            ],
        }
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
        let mut model = Self {
            guid: value(&["Standard", "GUID"]),
            name: value(&["Standard", "Name"]),
            description_guid: value(&["Standard", "InfoDescription"]),
            icon: value(&["Standard", "IconFilename"]),
            model_file: value(&["Object", "Variations", "Item", "Filename"]),
            regions,
            terrain,
            decals: terrain != TerrainType::Terrain,
            influence_type: value(&["Cost", "InfluenceCostType"]),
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
                model.full_distance = or(heat, "50");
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

    /// `SAVEPUBLIC` (60752-60988): write every field into `asset`.
    /// `model_file` is the file of the chosen 3D model, if there is one.
    pub fn save(
        &self,
        doc: &mut Document,
        asset: NodeId,
        model_file: Option<&str>,
    ) -> Result<(), EditorError> {
        let values = ensure_path(doc, asset, &["Values"])?;
        let section = |doc: &Document, name: &str| doc.child(values, name);
        let fits_rail = self.rail_input(doc, asset) == OIL;

        set_child_text(doc, asset, "Template", &self.template)?;
        let standard = ensure_path(doc, values, &["Standard"])?;
        for (name, text) in [
            ("GUID", self.guid.as_str()),
            ("Name", &self.name),
            ("IconFilename", &mod_icon_filename(&self.name)),
            ("InfoDescription", &self.description_guid),
        ] {
            set_child_text(doc, standard, name, text)?;
        }
        if let Some(file) = model_file
            && let Some(variations) = path_node(doc, values, &["Object", "Variations"])
        {
            let item = ensure_path(doc, variations, &["Item"])?;
            set_child_text(doc, item, "Filename", file)?;
        }

        let family = self.family();
        if self.template == "Shipyard" {
            self.save_shipyard(doc, values)?;
        } else if !matches!(family, PublicFamily::Pier | PublicFamily::Warehouse)
            && let Some(node) = section(doc, "LogisticNode")
        {
            let (layers, count) = if fits_rail {
                ("Street;Railway", "0")
            } else {
                ("Street", "1")
            };
            set_child_text(doc, node, "PathLayers", layers)?;
            set_child_text(doc, node, "TransporterCountMax", count)?;
        }
        match family {
            PublicFamily::Pier | PublicFamily::Warehouse => self.save_warehouse(doc, values)?,
            PublicFamily::Culture => {
                let owner = ensure_path(doc, values, &["ModuleOwner"])?;
                set_number(doc, owner, &["ModuleBuildRadius"], &self.full_distance)?;
                set_number(doc, values, &CONNECTORS, &self.no_distance)?;
            }
            PublicFamily::Service | PublicFamily::Powerplant => self.save_service(doc, values)?,
            PublicFamily::Heater => {
                let heat = ensure_path(doc, values, &["HeatProvider"])?;
                set_child_text(doc, heat, "HeatRange", &self.full_distance)?;
                self.save_input(doc, values)?;
            }
            PublicFamily::Institution => self.save_institution(doc, values)?,
            PublicFamily::Guildhouse => {
                let container = ensure_path(doc, values, &["ItemContainer"])?;
                let old = path_text(doc, values, &OVERLAP).unwrap_or_default();
                if self.overlap {
                    set_child_text(doc, container, OVERLAP[1], "none")?;
                } else if old == "none" {
                    // The original forgets this, so the box could not be
                    // cleared.
                    remove_children_named(doc, container, OVERLAP[1])?;
                }
                set_child_text(doc, container, "SocketScopeRadius", &self.full_distance)?;
                let sockets = autoit_int(&self.no_distance).clamp(1, 4).to_string();
                set_child_text(doc, container, "SocketCount", &sockets)?;
            }
            PublicFamily::Research | PublicFamily::Shipyard | PublicFamily::Other => {}
        }
        self.save_terrain(doc, values)?;
        self.save_costs(doc, values)?;
        if let Some(building) = section(doc, "Building") {
            let regions = self.regions.to_region_string();
            set_child_text(doc, building, "AssociatedRegions", &regions)?;
        }
        Ok(())
    }

    /// The product the building is supplied with. The original looks at the
    /// one before the change.
    fn rail_input(&self, doc: &Document, asset: NodeId) -> String {
        let family = self.family();
        if matches!(family, PublicFamily::Powerplant | PublicFamily::Heater)
            && !self.output.is_empty()
        {
            return self.output.clone();
        }
        let path = ["Values", "FactoryBase", "FactoryInputs", "Item", "Product"];
        path_text(doc, asset, &path).unwrap_or_default()
    }

    fn save_shipyard(&self, doc: &mut Document, values: NodeId) -> Result<(), EditorError> {
        if let Some(node) = path_node(doc, values, &POWER[..1]) {
            let power = if self.needs_power { "1" } else { "0" };
            set_child_text(doc, node, POWER[1], power)?;
        }
        if let Some(yard) = path_node(doc, values, &["Shipyard"]) {
            let options = renew(doc, yard, "AssemblyOptions")?;
            for ship in &self.ships {
                add_item(doc, options, &[("Vehicle", ship)])?;
            }
        }
        Ok(())
    }

    fn save_warehouse(&self, doc: &mut Document, values: NodeId) -> Result<(), EditorError> {
        let had_upgrade = path_text(doc, values, &["Upgradable", "NextGUID"])
            .is_some_and(|guid| !guid.is_empty());
        set_number(
            doc,
            values,
            &["Building", "PickingAsset"],
            &self.picking_asset,
        )?;
        set_number(doc, values, &["Upgradable", "NextGUID"], &self.upgrade)?;
        if autoit_int(&self.upgrade) > 0 && !had_upgrade {
            // A new upgrade costs twice as much as the building.
            let upgradable = ensure_path(doc, values, &["Upgradable"])?;
            let costs = renew(doc, upgradable, "UpgradeCost")?;
            for cost in &self.costs {
                let amount = autoit_int(&cost.amount);
                if amount > 0 {
                    let amount = (amount * 2).to_string();
                    add_item(
                        doc,
                        costs,
                        &[("Amount", &amount), ("Ingredient", &cost.guid)],
                    )?;
                }
            }
        }
        let [first, second, tier] = &self.warehouse;
        set_number(doc, values, &["Upgradable", "CurrentTier"], tier)?;
        if self.family() == PublicFamily::Pier {
            set_text(doc, values, &["LoadingPier", "LoadingSpeed"], first)?;
            set_text(doc, values, &["LoadingPier", "NumOfPiers"], second)
        } else {
            set_text(
                doc,
                values,
                &["Warehouse", "WarehouseStorage", "StorageMax"],
                first,
            )?;
            set_text(doc, values, &QUEUE, second)
        }
    }

    fn save_service(&self, doc: &mut Document, values: NodeId) -> Result<(), EditorError> {
        let service = ensure_path(doc, values, &["PublicService"])?;
        for (name, distance) in [
            ("FullSatisfactionDistance", &self.full_distance),
            ("NoSatisfactionDistance", &self.no_distance),
        ] {
            if !distance.is_empty() {
                set_child_text(doc, service, name, distance)?;
            }
        }
        let mut product = &self.output;
        if self.family() == PublicFamily::Powerplant {
            // Not the input: the original writes that when no output is
            // chosen, and the plant would supply oil instead of electricity.
            product = &self.output_power;
            let plant = ensure_path(doc, values, &["Powerplant"])?;
            set_child_text(doc, plant, "IndustrializationDistance", &self.no_distance)?;
            set_child_text(doc, plant, "ElectricityDistance", &self.no_distance)?;
            self.save_input(doc, values)?;
        }
        if product.is_empty() {
            remove_children_named(doc, service, SERVICE_PRODUCT[1])?;
            return Ok(());
        }
        let outputs = renew(doc, service, SERVICE_PRODUCT[1])?;
        add_item(doc, outputs, &[("Product", product)])
    }

    /// The input of power plants and heaters.
    fn save_input(&self, doc: &mut Document, values: NodeId) -> Result<(), EditorError> {
        if self.output.is_empty() {
            return Ok(());
        }
        let or = |text: &str, default: &str| {
            if autoit_int(text) == 0 { default } else { text }.to_owned()
        };
        let factory = ensure_path(doc, values, &["FactoryBase"])?;
        let inputs = renew(doc, factory, "FactoryInputs")?;
        add_item(
            doc,
            inputs,
            &[
                ("Product", &self.output),
                ("Amount", &or(&self.input_amount, "1")),
                ("StorageAmount", &or(&self.storage_amount, "5")),
            ],
        )
    }

    fn save_institution(&self, doc: &mut Document, values: NodeId) -> Result<(), EditorError> {
        let influencer = renew(doc, values, "IncidentInfluencer")?;
        let influence = renew(doc, influencer, "Influence")?;
        let mut incidents = Vec::new();
        for (tag, service) in SERVICE_TAGS.into_iter().zip(&self.services) {
            if service.value.is_empty() || service.distance.is_empty() {
                continue;
            }
            let node = renew(doc, influence, tag)?;
            set_child_text(doc, node, "Influence", &service.value)?;
            set_child_text(doc, node, "Distance", &service.distance)?;
            if tag != "Explosion" {
                incidents.push(tag);
            }
        }
        let resolver = renew(doc, values, "IncidentResolver")?;
        let count = if autoit_int(&self.resolver_count) == 0 {
            "2"
        } else {
            &self.resolver_count
        };
        set_child_text(doc, resolver, "ResolverUnitCount", count)?;
        for (name, text) in self.resolver.unwrap_or(Resolver::Arctic).fields() {
            set_child_text(doc, resolver, name, text)?;
            if *name == "SpecialUnit" {
                set_child_text(doc, resolver, "ResolvableIncidents", &incidents.join(";"))?;
            }
        }
        Ok(())
    }

    /// `XMLOUTPUTTERRAINTYPE` (59358)
    fn save_terrain(&self, doc: &mut Document, values: NodeId) -> Result<(), EditorError> {
        if let Some(building) = doc.child(values, "Building") {
            set_child_text(doc, building, "TerrainType", self.terrain.as_xml())?;
        }
        let Some(blocking) = doc.child(values, "Blocking") else {
            return Ok(());
        };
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
            set_child_text(doc, blocking, name, text)?;
        }
        Ok(())
    }

    /// `XMLSETCOSTS($OUTFILE, 1)` (59836): always all six items, because the
    /// game completes them by position.
    fn save_costs(&self, doc: &mut Document, values: NodeId) -> Result<(), EditorError> {
        let cost = renew(doc, values, "Cost")?;
        let costs = renew(doc, cost, "Costs")?;
        for row in &self.costs {
            add_item(
                doc,
                costs,
                &[("Ingredient", &row.guid), ("Amount", &row.amount)],
            )?;
        }
        for (name, text) in [
            ("InfluenceCostType", &self.influence_type),
            ("InfluenceCostPoints", &self.influence_points),
        ] {
            if !text.is_empty() {
                set_child_text(doc, cost, name, text)?;
            }
        }
        let Some(maintenance) = doc.child(values, "Maintenance") else {
            return Ok(());
        };
        let list = renew(doc, maintenance, "Maintenances")?;
        for row in &self.maintenance {
            if autoit_int(&row.guid) <= 0 {
                continue;
            }
            let half = half(autoit_int(&row.amount));
            let mut fields = vec![("Product", row.guid.as_str()), ("Amount", &row.amount)];
            if row.guid == COINS {
                fields.push(("InactiveAmount", &half));
            }
            add_item(doc, list, &fields)?;
        }
        Ok(())
    }

    /// The changes that a public building needs in other assets (60989-61048).
    pub fn companion_modops(&self) -> Vec<ModOpRequest> {
        if self.template.contains("WorkforceConnector") {
            let regions = [
                (self.regions.colony01, "Colony01", WORKFORCE_COLONY01),
                (self.regions.arctic, "Arctic", WORKFORCE_ARCTIC),
                (self.regions.africa, "Africa", WORKFORCE_AFRICA),
            ];
            let mut payload = String::new();
            for (_, region, workforce) in regions.into_iter().filter(|(on, ..)| *on) {
                let items: String = workforce
                    .iter()
                    .map(|guid| format!("<Item><Workforce>{guid}</Workforce></Item>"))
                    .collect();
                payload += &format!("<{region}><WorkforceList>{items}</WorkforceList></{region}>");
            }
            let path = "/Values/ObjectmenuCommuterHarbourScene/WorkforceToRegion";
            return vec![ModOpRequest::new("add", "501065", path, payload)];
        }
        // The items that work around these buildings know their range.
        let items = match self.guid.as_str() {
            "112678" | "1010516" | "101284" | "117858" | "193990" => {
                "249965,269198,269203,269204,269205,269492,269493,269494,269495,269496,269497,269498,269499,269500,269501,269701,269702,269703,269704,269705,269706,269707,269708,269709,269710,269711,269712,269713,269714,269715,279502"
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
                "remove",
                items,
                "/Values/EffectForward/ForwardEffectRange",
                "",
            ),
            ModOpRequest::new("add", items, "/Values/EffectForward", range),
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

/// `XMLGETCOSTSFARMSFACTORIES` (51196): the region's materials stand in for
/// ingredients that the asset leaves to its template.
fn load_costs(doc: &Document, asset: NodeId, africa: bool) -> [Amount; 6] {
    let defaults = if africa {
        MATERIAL_AFRICA
    } else {
        MATERIAL_MODERATE
    };
    let mut costs: [Amount; 6] = Default::default();
    let rows = items(doc, asset, &["Values", "Cost", "Costs"]);
    for ((cost, item), default) in costs.iter_mut().zip(rows).zip(defaults) {
        let text = |name| {
            doc.child_text(item, name)
                .unwrap_or_default()
                .trim()
                .to_owned()
        };
        *cost = Amount {
            guid: text("Ingredient"),
            amount: text("Amount"),
        };
        if cost.guid.is_empty() && !cost.amount.is_empty() {
            cost.guid = default.to_owned();
        }
        if autoit_int(&cost.amount) == 0 {
            cost.amount.clear();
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
fn half(amount: i64) -> String {
    let point = if amount % 2 == 0 { "" } else { ".5" };
    format!("{}{point}", amount / 2)
}

/// An empty element `name` in place of the old one.
fn renew(doc: &mut Document, parent: NodeId, name: &str) -> Result<NodeId, EditorError> {
    remove_children_named(doc, parent, name)?;
    ensure_path(doc, parent, &[name])
}

fn add_item(doc: &mut Document, list: NodeId, fields: &[(&str, &str)]) -> Result<(), EditorError> {
    let item = doc.new_element("Item")?;
    doc.append_child(list, item)?;
    for (name, text) in fields {
        set_child_text(doc, item, name, text)?;
    }
    Ok(())
}

/// Write the text, or leave the element out when there is none: an empty
/// number is no number.
fn set_text(
    doc: &mut Document,
    from: NodeId,
    path: &[&str],
    text: &str,
) -> Result<(), EditorError> {
    let (name, parents) = path.split_last().expect("path");
    if !text.is_empty() {
        let parent = ensure_path(doc, from, parents)?;
        set_child_text(doc, parent, name, text)?;
    } else if let Some(parent) = path_node(doc, from, parents) {
        remove_children_named(doc, parent, name)?;
    }
    Ok(())
}

/// Like [`set_text`], but only numbers above 0 are written.
fn set_number(
    doc: &mut Document,
    from: NodeId,
    path: &[&str],
    text: &str,
) -> Result<(), EditorError> {
    let text = if autoit_int(text) > 0 { text } else { "" };
    set_text(doc, from, path, text)
}
