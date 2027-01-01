//! The Public editor's asset: what `LOADPUBLICXML` shows and `SAVEPUBLIC`
//! writes.

use modtool_core::asset_xml::{Document, NodeId};
use modtool_features::editors::TerrainType;
use modtool_features::public::{PublicFamily, PublicModel, Resolver};

fn document(template: &str, values: &str) -> Document {
    Document::parse(&format!(
        "<Asset><Template>{template}</Template><Values><Standard><GUID>1010000</GUID><Name>Test</Name></Standard>{values}</Values></Asset>"
    ))
    .unwrap()
}

fn root(doc: &Document) -> NodeId {
    doc.root_element().unwrap()
}

fn load(doc: &Document) -> PublicModel {
    PublicModel::load(doc, root(doc))
}

/// Save `model` and return the text below `path`.
fn saved(doc: &mut Document, model: &PublicModel, path: &[&str]) -> String {
    model.save(doc, None).unwrap();
    below(doc, path)
}

fn below(doc: &Document, path: &[&str]) -> String {
    let asset = root(doc);
    match doc.find_path(asset, path) {
        Some(node) => compact(&modtool_anno::splitter::serialize_asset_xml(doc, node).unwrap()),
        None => String::new(),
    }
}

fn compact(xml: &str) -> String {
    xml.lines().map(str::trim).collect()
}

#[test]
fn templates_belong_to_one_kind() {
    for (template, family) in [
        ("ResearchCenter", PublicFamily::Research),
        ("Shipyard", PublicFamily::Shipyard),
        ("Monument_with_Shipyard", PublicFamily::Shipyard),
        ("HarborLandingStage7_BuildPermit", PublicFamily::Pier),
        ("DocklandPierModule", PublicFamily::Pier),
        ("Warehouse", PublicFamily::Warehouse),
        ("HarborWarehouseStrategic", PublicFamily::Warehouse),
        ("HarborDepot", PublicFamily::Warehouse),
        ("DocklandStorageModule", PublicFamily::Warehouse),
        ("CultureBuildingColony", PublicFamily::Culture),
        ("CityInstitutionBuilding_Africa", PublicFamily::Institution),
        ("PublicServiceBuildingWithBus", PublicFamily::Service),
        ("Market", PublicFamily::Service),
        ("PowerplantBuilding", PublicFamily::Powerplant),
        ("HarborOffice", PublicFamily::Guildhouse),
        ("DocklandMain", PublicFamily::Guildhouse),
        ("Heater_Arctic", PublicFamily::Heater),
        ("WorkforceConnector", PublicFamily::Other),
    ] {
        assert_eq!(PublicFamily::of(template), family, "{template}");
    }
}

#[test]
fn costs_use_the_materials_of_the_region() {
    let costs = "<Cost><Costs><Item><Amount>500</Amount></Item><Item><Amount>7</Amount></Item><Item><Ingredient>120008</Ingredient><Amount>0</Amount></Item><Item /></Costs><InfluenceCostPoints>3</InfluenceCostPoints></Cost><Maintenance><Maintenances><Item><Product>1010017</Product><Amount>25</Amount></Item></Maintenances></Maintenance>";
    let africa = document(
        "Market",
        &format!("<Building><AssociatedRegions>Africa</AssociatedRegions></Building>{costs}"),
    );
    let guids = |model: &PublicModel| model.costs.each_ref().map(|cost| cost.guid.clone());
    assert_eq!(guids(&load(&africa))[..2], ["1010017", "114356"]);
    let mut doc = document("Market", &format!("<Building />{costs}"));
    let mut model = load(&doc);
    assert_eq!(guids(&model), ["1010017", "1010196", "120008", "", "", ""]);
    // An amount of 0 is shown as an empty field.
    assert_eq!(model.costs[2].amount, "");
    assert_eq!(model.influence_type, "None");
    model.influence_type = "Townhall".to_owned();
    model.maintenance[1].guid = "1010115".to_owned();
    model.maintenance[1].amount = "10".to_owned();
    // Costs that were not changed keep what they take from the template.
    assert_eq!(
        saved(&mut doc, &model, &["Values", "Cost"]),
        "<Cost><Costs><Item><Amount>500</Amount></Item><Item><Amount>7</Amount></Item><Item><Ingredient>120008</Ingredient><Amount>0</Amount></Item><Item></Item></Costs><InfluenceCostPoints>3</InfluenceCostPoints><InfluenceCostType>Townhall</InfluenceCostType></Cost>"
    );
    // Otherwise all six items are written, because the game counts them.
    let mut changed = model.clone();
    changed.costs[1].amount = "8".to_owned();
    let mut copy = Document::parse(&doc.to_string()).unwrap();
    assert_eq!(
        saved(&mut copy, &changed, &["Values", "Cost", "Costs"]),
        "<Costs><Item><Ingredient>1010017</Ingredient><Amount>500</Amount></Item><Item><Ingredient>1010196</Ingredient><Amount>8</Amount></Item><Item><Ingredient>120008</Ingredient><Amount></Amount></Item><Item><Ingredient></Ingredient><Amount></Amount></Item><Item><Amount></Amount><Ingredient></Ingredient></Item><Item><Amount></Amount><Ingredient></Ingredient></Item></Costs>"
    );
    assert_eq!(
        below(&doc, &["Values", "Maintenance"]),
        "<Maintenance><Maintenances><Item><Product>1010017</Product><Amount>25</Amount></Item><Item><Product>1010115</Product><Amount>10</Amount></Item></Maintenances></Maintenance>"
    );
}

#[test]
fn terrain_decals_and_regions() {
    let mut doc = document(
        "WorkforceConnector",
        "<Building><TerrainType>Coast</TerrainType><AssociatedRegions>Moderate;Arctic</AssociatedRegions></Building><Blocking><GroundDecalAssetExtra>9</GroundDecalAssetExtra></Blocking><LogisticNode />",
    );
    let mut model = load(&doc);
    assert_eq!(model.terrain, TerrainType::Coast);
    // It stands in the water without a ground.
    assert!(!model.decals && model.regions.arctic && model.regions.moderate);
    model.terrain = TerrainType::WaterIncludingCoast;
    model.decals = true;
    let blocking = ["Values", "Blocking"];
    assert_eq!(
        saved(&mut doc, &model, &blocking),
        "<Blocking><GroundDecalAssetExtra>9</GroundDecalAssetExtra><GroundDecalAsset>114826</GroundDecalAsset><GroundDecalInvisible>113478</GroundDecalInvisible><HasBuildingBaseTiles>1</HasBuildingBaseTiles></Blocking>"
    );
    model.regions.arctic = false;
    model.decals = false;
    assert_eq!(
        saved(&mut doc, &model, &blocking),
        "<Blocking><GroundDecalAssetExtra>0</GroundDecalAssetExtra><GroundDecalAsset>0</GroundDecalAsset><GroundDecalInvisible>0</GroundDecalInvisible><HasBuildingBaseTiles>0</HasBuildingBaseTiles></Blocking>"
    );
    assert_eq!(
        below(&doc, &["Values", "Building"]),
        "<Building><TerrainType>Water_Including_Coast</TerrainType><AssociatedRegions>Moderate</AssociatedRegions></Building>"
    );
    assert_eq!(
        below(&doc, &["Values", "LogisticNode"]),
        "<LogisticNode></LogisticNode>"
    );
    // The commuter pier tells the window about its workforce.
    // That of the New World is in the game.
    model.regions.colony01 = true;
    assert!(model.companion_modops().is_empty());
    model.regions.arctic = true;
    assert_eq!(
        model.companion_modops()[0].to_xml(),
        r#"<ModOp Type="add" GUID="501065" Path="/Values/ObjectmenuCommuterHarbourScene/WorkforceToRegion"><Arctic><WorkforceList><Item><Workforce>112653</Workforce></Item><Item><Workforce>112654</Workforce></Item></WorkforceList></Arctic></ModOp>"#
    );
    // An arctic template without a region is arctic (63106).
    assert!(load(&document("Heater_Arctic", "")).regions.arctic);
}

#[test]
fn a_warehouse_gets_its_next_tier() {
    let mut doc = document(
        "Warehouse",
        "<Building /><Cost><Costs><Item><Ingredient>1010017</Ingredient><Amount>500</Amount></Item><Item><Ingredient>1010196</Ingredient><Amount>10</Amount></Item></Costs></Cost><Warehouse><WarehouseStorage><StorageMax>50</StorageMax></WarehouseStorage></Warehouse><LogisticNode><TransporterCountMax>0</TransporterCountMax></LogisticNode><Upgradable><CurrentTier>0</CurrentTier></Upgradable>",
    );
    let mut model = load(&doc);
    assert_eq!(model.warehouse, ["50", "", ""]);
    model.warehouse = ["75", "2", "1"].map(str::to_owned);
    model.upgrade = "1010372".to_owned();
    model.picking_asset = "1010000".to_owned();
    assert_eq!(
        saved(&mut doc, &model, &["Values", "Upgradable"]),
        "<Upgradable><CurrentTier>1</CurrentTier><NextGUID>1010372</NextGUID><UpgradeCost><Item><Amount>1000</Amount><Ingredient>1010017</Ingredient></Item><Item><Amount>20</Amount><Ingredient>1010196</Ingredient></Item></UpgradeCost></Upgradable>"
    );
    assert_eq!(
        below(&doc, &["Values", "LogisticNode"]),
        "<LogisticNode><TransporterCountMax>0</TransporterCountMax><QueueConfiguration><ProcessingQueueParallelCount>2</ProcessingQueueParallelCount></QueueConfiguration></LogisticNode>"
    );
    assert_eq!(
        below(&doc, &["Values", "Building", "PickingAsset"]),
        "<PickingAsset>1010000</PickingAsset>"
    );
    // The cost of an upgrade that is already there stays.
    model.costs[0].amount = "9".to_owned();
    model.warehouse[0].clear();
    let upgrade = saved(&mut doc, &model, &["Values", "Upgradable"]);
    assert!(upgrade.contains("<Amount>1000</Amount>"), "{upgrade}");
    assert_eq!(
        below(&doc, &["Values", "Warehouse"]),
        "<Warehouse><WarehouseStorage></WarehouseStorage></Warehouse>"
    );

    let mut doc = document(
        "HarborLandingStage7",
        "<LoadingPier><LoadingSpeed>2</LoadingSpeed><NumOfPiers>1</NumOfPiers></LoadingPier>",
    );
    let mut model = load(&doc);
    assert_eq!(model.warehouse, ["2", "1", ""]);
    model.warehouse[1] = "3".to_owned();
    assert_eq!(
        saved(&mut doc, &model, &["Values", "LoadingPier"]),
        "<LoadingPier><LoadingSpeed>2</LoadingSpeed><NumOfPiers>3</NumOfPiers></LoadingPier>"
    );
}

#[test]
fn power_plants_and_heaters_use_a_product() {
    let mut doc = document(
        "PowerplantBuilding",
        "<LogisticNode /><FactoryBase><FactoryInputs><Item><Product>1010226</Product><Amount>1</Amount><StorageAmount>10</StorageAmount></Item></FactoryInputs></FactoryBase><Powerplant><IndustrializationDistance>35</IndustrializationDistance></Powerplant>",
    );
    let mut model = load(&doc);
    assert_eq!(
        [&model.full_distance, &model.no_distance],
        ["35", "35"],
        "the range of the power plant"
    );
    assert_eq!([&model.output, &model.storage_amount], ["1010226", "10"]);
    model.output = "1010566".to_owned();
    model.input_amount = "0".to_owned();
    model.output_power = "1010354".to_owned();
    model.no_distance = "60".to_owned();
    assert_eq!(
        saved(&mut doc, &model, &["Values", "FactoryBase"]),
        "<FactoryBase><FactoryInputs><Item><Product>1010566</Product><Amount>1</Amount><StorageAmount>10</StorageAmount></Item></FactoryInputs></FactoryBase>"
    );
    assert_eq!(
        below(&doc, &["Values", "Powerplant"]),
        "<Powerplant><IndustrializationDistance>60</IndustrializationDistance><ElectricityDistance>60</ElectricityDistance></Powerplant>"
    );
    assert_eq!(
        below(&doc, &["Values", "PublicService"]),
        "<PublicService><NoSatisfactionDistance>60</NoSatisfactionDistance><PublicServiceOutputs><Item><Product>1010354</Product></Item></PublicServiceOutputs></PublicService>"
    );
    // Oil comes by railway.
    assert_eq!(
        below(&doc, &["Values", "LogisticNode"]),
        "<LogisticNode><PathLayers>Street;Railway</PathLayers><TransporterCountMax>0</TransporterCountMax></LogisticNode>"
    );
    // Without a chosen output the plant supplies what its template says.
    model.output_power.clear();
    let service = saved(&mut doc, &model, &["Values", "PublicService"]);
    assert!(!service.contains("PublicServiceOutputs"), "{service}");

    let mut doc = document(
        "Heater_Arctic",
        "<HeatProvider><HeatRange>30</HeatRange></HeatProvider>",
    );
    let mut model = load(&doc);
    assert_eq!(model.full_distance, "30");
    model.full_distance = "44".to_owned();
    assert_eq!(
        saved(&mut doc, &model, &["Values", "HeatProvider"]),
        "<HeatProvider><HeatRange>44</HeatRange></HeatProvider>"
    );
    assert_eq!(below(&doc, &["Values", "PublicService"]), "");
}

#[test]
fn a_service_without_a_product_has_no_outputs() {
    let mut doc = document(
        "PublicServiceBuilding",
        "<PublicService><FullSatisfactionDistance>30</FullSatisfactionDistance><PublicServiceOutputs><Item><Product>1010349</Product></Item></PublicServiceOutputs></PublicService>",
    );
    let mut model = load(&doc);
    assert_eq!(
        [&model.output, &model.full_distance, &model.no_distance],
        ["1010349", "30", "100"]
    );
    model.output.clear();
    assert_eq!(
        saved(&mut doc, &model, &["Values", "PublicService"]),
        "<PublicService><FullSatisfactionDistance>30</FullSatisfactionDistance></PublicService>"
    );
}

/// The original writes `TransporterCountMax` 1 into every building
/// (60783); the hacienda 6006 and the research buildings have 2.
#[test]
fn the_transporters_of_a_building_stay() {
    // A power plant that is changed to oil: the save writes the rails, and
    // would write no transporter at all (60770-60783).
    let mut doc = document(
        "PowerplantBuilding",
        "<Building /><LogisticNode><TransporterCountMax>2</TransporterCountMax></LogisticNode><FactoryBase><FactoryInputs><Item><Product>1010226</Product></Item></FactoryInputs></FactoryBase><Powerplant />",
    );
    let mut model = load(&doc);
    model.output = "1010566".to_owned();
    assert_eq!(
        saved(&mut doc, &model, &["Values", "LogisticNode"]),
        "<LogisticNode><TransporterCountMax>2</TransporterCountMax><PathLayers>Street;Railway</PathLayers></LogisticNode>"
    );
}

#[test]
fn an_institution_is_written_anew() {
    let mut doc = document(
        "CityInstitutionBuilding",
        "<IncidentResolver><ResolverUnit>100581</ResolverUnit></IncidentResolver><IncidentInfluencer><Influence><Riot><Influence>-7</Influence><Distance>15</Distance></Riot></Influence></IncidentInfluencer>",
    );
    let mut model = load(&doc);
    assert_eq!(model.resolver, Some(Resolver::Police));
    assert_eq!(model.resolver_count, "1");
    assert_eq!(model.services[2].value, "-7");
    model.resolver = Some(Resolver::Fire);
    model.resolver_count = "3".to_owned();
    model.services[1].value = "-5".to_owned();
    model.services[1].distance = "20".to_owned();
    model.services[3] = model.services[1].clone();
    // Without a distance the influence is left out.
    model.services[0].value = "1".to_owned();
    assert_eq!(
        saved(&mut doc, &model, &["Values", "IncidentResolver"]),
        "<IncidentResolver><ResolverUnit>100579</ResolverUnit><ResolverUnitCount>3</ResolverUnitCount><SpecialUnit>100580</SpecialUnit><ResolvableIncidents>Fire;Riot</ResolvableIncidents><DuringConstructionText>17463</DuringConstructionText><DuringIncidentHeadline>3779</DuringIncidentHeadline><DuringIncidentHeadlineIcon>500323</DuringIncidentHeadlineIcon></IncidentResolver>"
    );
    assert_eq!(
        below(&doc, &["Values", "IncidentInfluencer"]),
        "<IncidentInfluencer><Influence><Riot><Influence>-7</Influence><Distance>15</Distance></Riot><Fire><Influence>-5</Influence><Distance>20</Distance></Fire><Explosion><Influence>-5</Influence><Distance>20</Distance></Explosion></Influence></IncidentInfluencer>"
    );
    model.resolver = Some(Resolver::Arctic);
    model.resolver_count.clear();
    let arctic = saved(&mut doc, &model, &["Values", "IncidentResolver"]);
    assert!(
        arctic.contains("<ResolverUnitCount>2<")
            && arctic.contains("<DuringIncidentHeadline>116232<")
            && arctic.contains("<DuringIncidentHeadlineIcon>501922<"),
        "{arctic}"
    );
}

/// Every pair of units of the game (assets.xml, `IncidentResolver`), row by row.
#[test]
fn a_fire_station_made_a_hospital_gets_the_hospital_units_of_its_kind() {
    for (fire, hospital) in [
        ("100579", ["100583", "100584"]),
        ("124856", ["127946", "127947"]),
        ("19756", ["19758", "7268"]),
    ] {
        let mut doc = document(
            "CityInstitutionBuilding",
            &format!("<IncidentResolver><ResolverUnit>{fire}</ResolverUnit></IncidentResolver>"),
        );
        let mut model = load(&doc);
        assert_eq!(model.resolver, Some(Resolver::Fire), "{fire}");
        model.resolver = Some(Resolver::Hospital);
        let changed = saved(&mut doc, &model, &["Values", "IncidentResolver"]);
        let [normal, special] = hospital;
        assert!(
            changed.contains(&format!("<ResolverUnit>{normal}<"))
                && changed.contains(&format!("<SpecialUnit>{special}<")),
            "{fire}: {changed}"
        );
    }
}

#[test]
fn institutions_of_enbesa_and_with_electricity_keep_their_units() {
    for (unit, kind, fire) in [
        ("127944", Resolver::Police, ["124856", "124857"]),
        ("127946", Resolver::Hospital, ["124856", "124857"]),
        ("19757", Resolver::Police, ["19756", "7266"]),
        ("19758", Resolver::Hospital, ["19756", "7266"]),
        ("100581", Resolver::Police, ["100579", "100580"]),
    ] {
        let mut doc = document(
            "CityInstitutionBuilding",
            &format!("<IncidentResolver><ResolverUnit>{unit}</ResolverUnit></IncidentResolver>"),
        );
        let mut model = load(&doc);
        assert_eq!(model.resolver, Some(kind), "{unit}");
        model.resolver_count = "4".to_owned();
        assert_eq!(
            saved(&mut doc, &model, &["Values", "IncidentResolver"]),
            format!(
                "<IncidentResolver><ResolverUnit>{unit}</ResolverUnit><ResolverUnitCount>4</ResolverUnitCount></IncidentResolver>"
            )
        );
        model.resolver = Some(Resolver::Fire);
        let changed = saved(&mut doc, &model, &["Values", "IncidentResolver"]);
        let [normal, special] = fire;
        assert!(
            changed.contains(&format!("<ResolverUnit>{normal}<"))
                && changed.contains(&format!("<SpecialUnit>{special}<")),
            "{changed}"
        );
    }
}

#[test]
fn guildhouse_culture_and_shipyard() {
    let mut doc = document(
        "Guildhouse",
        "<ItemContainer><SocketScopeRadius>15</SocketScopeRadius><UnsocketSound>247106</UnsocketSound></ItemContainer>",
    );
    let mut model = load(&doc);
    assert_eq!([&model.full_distance, &model.no_distance], ["15", "3"]);
    model.no_distance = "9".to_owned();
    model.overlap = true;
    assert_eq!(
        saved(&mut doc, &model, &["Values", "ItemContainer"]),
        "<ItemContainer><SocketScopeRadius>15</SocketScopeRadius><UnsocketSound>247106</UnsocketSound><SocketScopeRadiusOverlapCategory>none</SocketScopeRadiusOverlapCategory><SocketCount>4</SocketCount></ItemContainer>"
    );
    assert!(load(&doc).overlap);
    model.overlap = false;
    let container = saved(&mut doc, &model, &["Values", "ItemContainer"]);
    assert!(!container.contains("Overlap"), "{container}");
    // Items around the trade union know its range.
    model.guid = "1010516".to_owned();
    let modops = model.companion_modops();
    assert!(
        modops[0]
            .to_xml()
            .starts_with(r#"<ModOp Type="remove" GUID="249965,269198,"#)
    );
    assert!(modops[1].to_xml().ends_with(
        r#"Path="/Values/EffectForward"><ForwardEffectRange>15</ForwardEffectRange></ModOp>"#
    ));

    let mut doc = document(
        "CultureBuilding",
        "<ModuleOwner><ModuleLimits><Connector><Limit>500</Limit></Connector></ModuleLimits></ModuleOwner>",
    );
    let mut model = load(&doc);
    assert_eq!([&model.full_distance, &model.no_distance], ["0", "500"]);
    model.full_distance = "40".to_owned();
    model.no_distance = "0".to_owned();
    assert_eq!(
        saved(&mut doc, &model, &["Values", "ModuleOwner"]),
        "<ModuleOwner><ModuleLimits><Connector></Connector></ModuleLimits><ModuleBuildRadius>40</ModuleBuildRadius></ModuleOwner>"
    );

    let mut doc = document(
        "Shipyard",
        "<Industrializable /><LogisticNode /><Shipyard><AssemblyOptions><Item><Vehicle>100438</Vehicle></Item></AssemblyOptions></Shipyard>",
    );
    let mut model = load(&doc);
    assert_eq!(model.ships, ["100438"]);
    model.ships.insert(0, "100441".to_owned());
    model.needs_power = true;
    assert_eq!(
        saved(&mut doc, &model, &["Values", "Shipyard"]),
        "<Shipyard><AssemblyOptions><Item><Vehicle>100441</Vehicle></Item><Item><Vehicle>100438</Vehicle></Item></AssemblyOptions></Shipyard>"
    );
    assert_eq!(
        below(&doc, &["Values", "Industrializable"]),
        "<Industrializable><MandatoryIndustrialization>1</MandatoryIndustrialization></Industrializable>"
    );
    assert!(!below(&doc, &["Values", "LogisticNode"]).contains("PathLayers"));
}

/// The hidden Public panel never sets the scope or a category other than
/// "none"; saving another value must leave them as the game wrote them.
#[test]
fn public_building_keeps_its_scope_and_plain_category() {
    let mut wharf = document(
        "DocklandMain",
        "<ItemContainer><SocketCount>3</SocketCount><SocketAllocation>RadiusBuilding;HarborOffice;Dockland</SocketAllocation><SocketScope>Radius</SocketScope><SocketScopeRadius>30</SocketScopeRadius><SocketScopeRadiusOverlapCategory>HarborOffice</SocketScopeRadiusOverlapCategory><UnsocketSound>247106</UnsocketSound></ItemContainer>",
    );
    let mut model = load(&wharf);
    assert_eq!(model.full_distance, "30");
    model.full_distance = "35".to_owned();
    let container = saved(&mut wharf, &model, &["Values", "ItemContainer"]);
    assert!(
        container.contains("<SocketScope>Radius</SocketScope>"),
        "{container}"
    );
    assert!(
        container.contains(
            "<SocketScopeRadiusOverlapCategory>HarborOffice</SocketScopeRadiusOverlapCategory>"
        ),
        "{container}"
    );
    assert!(
        container.contains("<SocketScopeRadius>35</SocketScopeRadius>"),
        "{container}"
    );
    assert!(
        container
            .contains("<SocketAllocation>RadiusBuilding;HarborOffice;Dockland</SocketAllocation>"),
        "{container}"
    );

    let mut town_hall = document(
        "Guildhouse",
        "<ItemContainer><SocketCount>3</SocketCount><SocketAllocation>RadiusBuilding;TownHall</SocketAllocation><SocketScopeRadiusOverlapCategory>Townhall</SocketScopeRadiusOverlapCategory><UnsocketSound>247106</UnsocketSound></ItemContainer>",
    );
    let mut model = load(&town_hall);
    model.full_distance = "25".to_owned();
    let container = saved(&mut town_hall, &model, &["Values", "ItemContainer"]);
    assert!(
        container.contains(
            "<SocketScopeRadiusOverlapCategory>Townhall</SocketScopeRadiusOverlapCategory>"
        ),
        "{container}"
    );
    assert!(
        container.contains("<SocketScopeRadius>25</SocketScopeRadius>"),
        "{container}"
    );
    assert!(
        container.contains("<SocketAllocation>RadiusBuilding;TownHall</SocketAllocation>"),
        "{container}"
    );
}

#[test]
fn name_icon_and_model() {
    let mut doc = document("Market", "<Object><Variations /></Object>");
    let mut model = load(&doc);
    model.guid = "1400000000".to_owned();
    model.name = "Großer Markt".to_owned();
    model.description_guid = "1400000001".to_owned();
    model.save(&mut doc, Some("data/a.cfg")).unwrap();
    assert_eq!(
        below(&doc, &["Values", "Standard"]),
        "<Standard><GUID>1400000000</GUID><Name>Großer Markt</Name><IconFilename>data/modgraphics/icons/icon_grosser_markt.png</IconFilename><InfoDescription>1400000001</InfoDescription></Standard>"
    );
    assert_eq!(
        below(&doc, &["Values", "Object"]),
        "<Object><Variations><Item><Filename>data/a.cfg</Filename></Item></Variations></Object>"
    );
}

fn sections(doc: &Document) -> Vec<String> {
    let values = doc.find_path(root(doc), &["Values"]).unwrap();
    doc.child_elements(values)
        .filter(|&section| doc.name(section) != Some("Standard"))
        .map(|section| doc.subtree_to_string(section))
        .collect()
}

/// Saving a public building of the game without a change leaves everything but its head alone.
#[test]
fn every_public_building_survives_saving() {
    let Some(path) = std::env::var_os("MODTOOL_ASSETS_XML") else {
        eprintln!("SKIP: MODTOOL_ASSETS_XML is not set");
        return;
    };
    let text = std::fs::read_to_string(path).unwrap();
    let mut count = 0;
    for part in text.split("<Asset>").skip(1) {
        let Some(template) = part
            .split_once("<Template>")
            .and_then(|(_, rest)| rest.split_once('<'))
            .map(|(template, _)| template)
        else {
            continue;
        };
        if PublicFamily::of(template) == PublicFamily::Other {
            continue;
        }
        let Some((body, _)) = part.split_once("</Asset>") else {
            continue;
        };
        let Ok(mut doc) = Document::parse(&format!("<Asset>{body}</Asset>")) else {
            continue;
        };
        let model = load(&doc);
        let before = sections(&doc);
        model.save(&mut doc, None).unwrap();
        assert_eq!(sections(&doc), before, "{template} {}", model.guid);
        count += 1;
    }
    assert!(count > 80, "{count} public buildings");
}
