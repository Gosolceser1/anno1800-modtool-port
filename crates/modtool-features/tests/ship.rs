//! Reading a ship and the steps of `SAVEVEHICLE`.

use modtool_core::asset_xml::Document;
use modtool_features::ship::{Ship, Shipyard, VEHICLE_TEMPLATES, list_shipyard_mods};

const SHIP: &str = "<ModOps><ModOp GUID=\"100438\" Type=\"Replace\" Path=\"/\"><Asset>\
    <Template>TradeShip</Template><Values>\
    <Standard><GUID>100438</GUID><Name>Schooner</Name><IconFilename>data/ship.png</IconFilename><InfoDescription>1083</InfoDescription><Kept>1</Kept></Standard>\
    <Object><Skins><SkinList><Item><SkinAssetGuid>133393</SkinAssetGuid></Item></SkinList><DefaultSkinName>7</DefaultSkinName></Skins>\
    <Variations><Item><Filename>a.cfg</Filename></Item></Variations></Object>\
    <Mesh><ObjectPosition>Dynamic</ObjectPosition><MeshPlacement>OnWaterSlope</MeshPlacement></Mesh>\
    <Selection><MultiSelectable>1</MultiSelectable><GUIType>Vehicle</GUIType></Selection>\
    <Walking><ForwardSpeed>4.4</ForwardSpeed><CargoFullFactor>0.8</CargoFullFactor><PathPlannerLayer>Water</PathPlannerLayer></Walking>\
    <Attackable><MaximumHitPoints>1000</MaximumHitPoints><SelfHealPausedTimeIfAttacked>60500</SelfHealPausedTimeIfAttacked></Attackable>\
    <Attacker><ProjectileAsset>11478</ProjectileAsset></Attacker>\
    <ItemContainer><FixedSlotContent>0</FixedSlotContent><SlotCount>2</SlotCount></ItemContainer>\
    <Craftable><CraftingTime>180000</CraftingTime></Craftable>\
    <Cost><Costs><Item><Amount>25</Amount></Item><Item><Ingredient>5</Ingredient></Item></Costs><InfluenceCostType>TradeShip</InfluenceCostType><InfluenceCostPoints>2</InfluenceCostPoints></Cost>\
    <BuildPermit />\
    <ExpeditionAttribute><BaseMorale>10</BaseMorale><ExpeditionAttributes><Item><Attribute>Might</Attribute></Item><Item><Attribute>Navigation</Attribute><Amount>20</Amount></Item></ExpeditionAttributes></ExpeditionAttribute>\
    </Values></Asset></ModOp><ModOp Type=\"add\" GUID=\"1\"><Asset><Values><Standard><GUID>1</GUID></Standard></Values></Asset></ModOp></ModOps>";

fn written(ship: &Ship) -> String {
    let mut document = Document::parse(SHIP).unwrap();
    ship.write(&mut document).unwrap();
    both_tags(&document.to_string())
}

/// `<A />` as `<A></A>`
fn both_tags(xml: &str) -> String {
    let mut parts = xml.split(" />").peekable();
    let mut text = String::new();
    while let Some(part) = parts.next() {
        text.push_str(part);
        if parts.peek().is_some() {
            let tag = &part[part.rfind('<').unwrap() + 1..];
            text.push_str(&format!("></{}>", tag.split(' ').next().unwrap()));
        }
    }
    text
}

#[test]
fn a_ship_is_read_as_the_editor_shows_it() {
    let ship = Ship::read(&Document::parse(SHIP).unwrap()).unwrap();
    assert_eq!(
        (ship.guid.as_str(), ship.template.as_str()),
        ("100438", "TradeShip")
    );
    assert_eq!(
        (ship.socket_count.as_str(), ship.stack_limit.as_str()),
        ("2", "50")
    );
    assert_eq!(ship.crafting_time, "180");
    assert_eq!(ship.attackable[4], "60.5");
    assert!(ship.multi_selectable && !ship.selectable && !ship.airship);
    // An amount without an ingredient means the usual material.
    assert_eq!(ship.costs[0].ingredient, "1010017");
    assert!(ship.costs[1].is_empty());
    assert_eq!(ship.expedition[0], ("Might".to_owned(), String::new()));
    assert!(Ship::read(&Document::parse("<Asset><Values /></Asset>").unwrap()).is_none());
}

#[test]
fn saving_follows_the_steps_of_the_original() {
    let mut ship = Ship::read(&Document::parse(SHIP).unwrap()).unwrap();
    ship.selectable = true;
    ship.attacker[3] = "7".to_owned();
    let xml = written(&ship);
    for part in [
        // Replaced entries stand last.
        "</Values><Template>TradeShip</Template></Asset>",
        "<Standard><Kept>1</Kept><GUID>100438</GUID><Name>Schooner</Name><IconFilename>data/ship.png</IconFilename><InfoDescription>1083</InfoDescription></Standard>",
        "<Skins><SkinList><Item><SkinAssetGuid>133393</SkinAssetGuid></Item></SkinList></Skins></Object>",
        "<Mesh><MeshPlacement>OnWaterSlope</MeshPlacement></Mesh>",
        "<Selection><Selectable>1</Selectable><MultiSelectable>1</MultiSelectable></Selection>",
        "<Walking><CargoFullFactor>0.8</CargoFullFactor><ForwardSpeed>4.4</ForwardSpeed><Acceleration />",
        "<Attacker><ShootingTracking>Front</ShootingTracking><AttackRange /><LineOfSightRange /><ReloadTime /><BaseDamage>7</BaseDamage>",
        "<ProjectileCount /><ProjectileAsset>11478</ProjectileAsset></Attacker>",
        "<SelfHealPausedTimeIfAttacked>60500</SelfHealPausedTimeIfAttacked><CanBeAttackedByPlayer /></Attackable>",
        "<ItemContainer><SlotCount>2</SlotCount><SocketCount>2</SocketCount><StackLimit>50</StackLimit></ItemContainer>",
        "<Cost><Costs><Item><Ingredient>1010017</Ingredient><Amount>25</Amount></Item><Item><Ingredient /><Amount /></Item><Item><Ingredient /><Amount /></Item><Item><Ingredient /><Amount /></Item></Costs><InfluenceCostPoints>2</InfluenceCostPoints></Cost>",
        "<ExpeditionAttributes><Item><Attribute>Navigation</Attribute><Amount>20</Amount></Item></ExpeditionAttributes><ItemDifficulties>Hard</ItemDifficulties><FluffText>1083</FluffText></ExpeditionAttribute></Values>",
        // Other assets stay as they are.
        "<ModOp Type=\"add\" GUID=\"1\"><Asset><Values><Standard><GUID>1</GUID></Standard></Values></Asset></ModOp>",
    ] {
        assert!(
            xml.contains(&both_tags(part)),
            "{part}\nis missing in\n{xml}"
        );
    }
    for part in [
        "BuildPermit",
        "GUIType",
        "FixedSlotContent",
        "ObjectPosition",
        "InfluenceCostType",
    ] {
        assert!(!xml.contains(part), "{part}");
    }
}

#[test]
fn airships_permits_and_empty_choices() {
    let mut ship = Ship::read(&Document::parse(SHIP).unwrap()).unwrap();
    ship.template = "TradeShipPermit".to_owned();
    ship.airship = true;
    ship.mesh_placement.clear();
    ship.path_planner_layer = "Air".to_owned();
    ship.projectile.clear();
    ship.skins.clear();
    ship.fixed_cargo = "1010566".to_owned();
    let xml = written(&ship);
    for part in [
        "<Mesh><ObjectPosition>Dynamic</ObjectPosition><MeshPlacement /></Mesh>",
        "<SpecialMovementType>AirConstantHeight</SpecialMovementType>",
        "<PathPlannerLayer>Air</PathPlannerLayer></Walking>",
        "<FixedSlotContent>1010566</FixedSlotContent></ItemContainer>",
        "<BuildPermit />",
        "<GUIType>Vehicle</GUIType>",
        "<Selectable>0</Selectable>",
    ] {
        assert!(
            xml.contains(&both_tags(part)),
            "{part}\nis missing in\n{xml}"
        );
    }
    for part in ["ProjectileAsset", "Skins", "ShootingTracking"] {
        assert!(!xml.contains(part), "{part}");
    }
}

#[test]
fn a_ship_takes_its_place_in_the_shipyard() {
    let list = Document::parse(
        "<ModOps><ModOp GUID=\"1010520\"><AssemblyOptions><Item><Vehicle>100438</Vehicle></Item><Item><Vehicle>100437</Vehicle></Item></AssemblyOptions></ModOp></ModOps>",
    )
    .unwrap();
    let mut yard = Shipyard::read(&list, "").unwrap();
    assert_eq!(yard.guid, "1010520");
    let (modops, text) = yard.placement("100438").unwrap();
    let xml: Vec<String> = modops.iter().map(|modop| modop.to_xml()).collect();
    assert_eq!(
        xml,
        [
            "<ModOp Type=\"add\" GUID=\"1010520\" Path=\"/Values/Shipyard/AssemblyOptions\"><Item><Vehicle>100438</Vehicle></Item></ModOp>",
            "<ModOp Type=\"remove\" GUID=\"1010520\" Path=\"/Values/Shipyard/AssemblyOptions/Item[Vehicle='100438']\" />",
            "<ModOp Type=\"addprevsibling\" GUID=\"1010520\" Path=\"/Values/Shipyard/AssemblyOptions/Item[Vehicle='100437']\"><Item><Vehicle>100438</Vehicle></Item></ModOp>",
        ]
    );
    assert_eq!(text, "1010520;1004380;100437;");
    let (modops, text) = yard.placement("100437").unwrap();
    assert_eq!(modops[2].op_type, "addnextsibling");
    assert_eq!(text, "1010520;1004370;100438;");
    assert!(yard.placement("5").is_none());
    let saved = format!("<ModOps>{}</ModOps>", yard.replacement().to_xml());
    assert_eq!(
        Shipyard::read(&Document::parse(&saved).unwrap(), ""),
        Some(yard.clone())
    );
    // Alone in the list, a ship has no neighbour.
    yard.ships.truncate(1);
    assert!(yard.placement("100438").is_none());

    let mods = [("7", "Warehouse"), ("42", "Shipyard")].map(|(a, b)| (a.to_owned(), b.to_owned()));
    let yards = list_shipyard_mods(&mods);
    assert_eq!((yards.len(), yards[5].as_str()), (6, "42"));
}

/// Saving a second time changes nothing, for every ship of the game.
#[test]
fn every_ship_of_the_game_can_be_saved() {
    let Some(path) = std::env::var_os("MODTOOL_ASSETS_XML") else {
        eprintln!("SKIP: MODTOOL_ASSETS_XML is not set");
        return;
    };
    let game = Document::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut ships = 0;
    for asset in game.descendants_named(game.root(), "Asset") {
        let template = game.child_text(asset, "Template").unwrap_or_default();
        if !VEHICLE_TEMPLATES.contains(&template.trim()) {
            continue;
        }
        ships += 1;
        let xml = modtool_anno::splitter::serialize_asset_xml(&game, asset).unwrap();
        let mut document =
            Document::parse(&format!("<ModOps><ModOp>{xml}</ModOp></ModOps>")).unwrap();
        let ship = Ship::read(&document).expect("a ship");
        ship.write(&mut document).unwrap();
        let mut save_again = || {
            let again = Ship::read(&document).expect("a saved ship");
            again.write(&mut document).unwrap();
            (again, document.to_string())
        };
        // New sections change places once.
        let (again, first) = save_again();
        assert_eq!((&again.guid, &again.walking), (&ship.guid, &ship.walking));
        assert!(first == save_again().1, "{}", ship.guid);
    }
    assert!(ships >= 100, "{ships}");
}
