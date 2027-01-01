//! Whether the game puts an object on the water: `MeshPlacement` in the `Mesh` of its asset, else of its template.
//!
//! PROVEN in each game on its own. Both have seven names, `OnWater` is the fourth after the first and `OnWaterSlope`
//! the fifth, and only what says one of these two gets the height 0, that of the water: Anno1800.exe 0x140cb89d8 (the
//! names 0x1452d0830, read at 0x1422b2729), Anno117.exe 0x1431845de and 0x143760850 (0x145657f68, read at 0x1429afb53).
use std::collections::HashMap;

use crate::cfg::Node;

const NAMES: [&str; 2] = ["onwater", "onwaterslope"];

/// What the `Mesh` in *values* says. None: nothing.
pub fn of(values: Option<&Node>) -> Option<bool> {
    let own = values?.child("mesh")?.child("meshplacement")?.text.trim().to_lowercase();
    (!own.is_empty()).then(|| NAMES.contains(&own.as_str()))
}

/// What the templates say, by their names.
pub fn of_templates(node: &Node, found: &mut HashMap<String, bool>) {
    for one in &node.children {
        if one.name != "template" {
            of_templates(one, found);
        } else if let Some(own) = of(one.child("properties")) {
            found.insert(one.value("name").into(), own);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_two_names_for_water_say_so() {
        let said = |name: &str| {
            let text = format!(
                "<A><Values><Mesh><MeshPlacement>{name}</MeshPlacement></Mesh></Values></A>"
            );
            of(Node::read(&text).find("values"))
        };
        assert_eq!(["OnWater", "OnWaterSlope"].map(said), [Some(true); 2]);
        assert_eq!(["Default", "OnTerrain", "IgnoreTerrain"].map(said), [Some(false); 3]);
        assert_eq!((said(""), of(None)), (None, None));
        let templates = "<Templates><Group><Template><Name>WarShip</Name><Properties><Mesh>\
            <MeshPlacement>OnWater</MeshPlacement></Mesh></Properties></Template>\
            <Template><Name>House</Name><Properties><Mesh/></Properties></Template></Group></Templates>";
        let mut found = HashMap::new();
        of_templates(&Node::read(templates), &mut found);
        assert_eq!(found, HashMap::from([("WarShip".to_owned(), true)]));
    }

    /// Reads the installed games.
    #[test]
    #[ignore]
    fn ships_are_on_the_water_and_houses_are_not() {
        let steam = std::path::Path::new("C:/Program Files (x86)/Steam/steamapps/common");
        for (folder, ship, house) in [
            (
                "Anno 1800",
                "data/graphics/vehicle/frigate/frigate.cfg",
                "data/graphics/buildings/residence/residence_tier02_01/residence_tier02_01.cfg",
            ),
            (
                "Anno 117 - Pax Romana",
                "data/base/graphics/roman/units/ships/ship_01/ship_01.cfg",
                "data/base/graphics/roman/buildings/residences/residence_tier02_01/residence_tier02_01.cfg",
            ),
        ] {
            let game = crate::game::Game::open(&steam.join(folder)).unwrap();
            let all = crate::catalogue::Catalogue::read(&game).unwrap();
            let many = all.named().filter(|cfg| all.is_on_water(cfg)).count();
            println!("{folder}: {many} files are on the water");
            assert!(all.is_on_water(ship) && !all.is_on_water(house) && many > 20, "{folder}");
        }
    }
}
