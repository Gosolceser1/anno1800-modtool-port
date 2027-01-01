//! Which turrets an object of Anno 1800 has. They are .cfg files of their own, which the asset of a ship or a
//! harbour defence lists (`Attacker/Turrets`); an asset that says nothing of them has
//! those of its base or of its template, and one with an empty list has none.
//!
//! A skin (`Object/Skins/SkinList` of a ship) is only another hull: it has no turrets in assets.xml, but its .ifo
//! has the places for them. The game builds the turrets of the asset that is placed (0x1418e69f0: from its
//! `Attacker`, the files as they stand there; confirmed 2026-12-27), so a skin has those of its ship. No code
//! changes them for a skin: what builds one gets only the name of its file (0x1418e6ce2, 0x140ca5e10; confirmed
//! 2026-12-27 by `checks`); several have turret files of their own in their folder that no asset names.
use std::collections::HashMap;

use crate::cfg::{Node, resolved};
use crate::game::Game;
use crate::inherited::{self, Assets};
use crate::parts::gather;
use crate::ships::down;

/// The turrets of one asset.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct List {
    /// One without a file, "", keeps its place.
    pub all: Vec<String>,
    /// For a skin: the ship that it is a skin of.
    pub ship: Option<String>,
}

/// The turrets of an *attacker*.
fn turrets(attacker: &Node) -> Vec<String> {
    let list = attacker.child("turrets");
    let items = list.into_iter().flat_map(|own| &own.children).filter(|own| own.name == "item");
    let file = |own: &Node| {
        Some(own.value("turretcfg")).filter(|own| !own.is_empty()).map(|own| resolved("", own))
    };
    items.map(|own| file(own).unwrap_or_default()).collect()
}

/// For each .cfg the turrets of the assets that show it, in the order of assets.xml, the *text*.
pub fn read(text: &[u8], game: &Game) -> Option<HashMap<String, Vec<List>>> {
    let usual = inherited::usual(game, &["attacker"])?;
    let mut assets = Assets::read(text, b"<Turrets")?;
    assets.with_templates(&usual, |own| !turrets(own).is_empty());
    let files = |own: &Node| inherited::files(own, game);
    let skins = |own: &Node| {
        let mut found = Vec::new();
        gather(own, "skinassetguid", &mut found);
        found.iter().filter_map(|own| own.text.parse::<i64>().ok()).collect()
    };
    let name = |own: &Node| {
        let own = down(own, &["values", "standard"]).map(|own| own.value("name").to_owned());
        own.into_iter().filter(|own| !own.is_empty()).collect()
    };
    let mut found: HashMap<String, Vec<List>> = HashMap::new();
    for line in assets.with_tag() {
        let turrets =
            assets.whole(&line, &["attacker"], &usual).map(|own| turrets(&own)).unwrap_or_default();
        if turrets.iter().all(String::is_empty) {
            continue;
        }
        let mut shown: Vec<_> =
            assets.first(&line, files).into_iter().map(|own| (own, None)).collect();
        let ship = format!("{} ({})", assets.first(&line, name).concat(), line[0]);
        for skin in assets.first(&line, skins) {
            let files = assets.node(skin).map(files).unwrap_or_default();
            shown.extend(files.into_iter().map(|own| (own, Some(ship.clone()))));
        }
        for (file, ship) in shown {
            let lists: &mut Vec<List> = found.entry(file).or_default();
            if !lists.iter().any(|own| own.all == turrets) {
                lists.push(List { all: turrets.clone(), ship });
            }
        }
    }
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalogue;
    use crate::game::Which;
    use crate::mounts::{Mounts, dummies};

    /// Each .cfg that has places for turrets and is shown by an asset with turrets, or by a skin of one.
    #[test]
    #[ignore = "needs the installed game"]
    fn skins_have_the_guns_of_their_ship() {
        let games = std::env::var("ANNO_GAMES").unwrap();
        let mut games = games.split(';').map(|own| Game::open(own.as_ref()).unwrap());
        let game = games.find(|own| own.which == Which::Anno1800).unwrap();
        let lists =
            read(&game.bytes(catalogue::sources(game.which).assets).unwrap(), &game).unwrap();
        let mounts = Mounts::read(&game).unwrap();
        let (mut bare, mut all) = (Vec::new(), 0);
        let mut files: Vec<_> = lists.iter().collect();
        files.sort_unstable_by_key(|own| own.0);
        for (file, lists) in files {
            let places = dummies(file, &game);
            let places =
                places.iter().filter(|own| own.0.to_lowercase().starts_with("turret")).count();
            let found = mounts.on(file, None, &game);
            let guns = found.all.iter().filter(|own| own.label.starts_with("turret"));
            let guns: Vec<_> = guns.filter_map(|own| own.cfg.rsplit('/').next()).collect();
            println!(
                "GUNS {file}: {places} places, {guns:?}, {} lists, {:?}, {:?}",
                lists.len(),
                found.told,
                found.notes
            );
            found.all.iter().for_each(|own| assert!(game.has(&own.cfg), "{}", own.cfg));
            all += 1;
            if guns.is_empty() {
                bare.push(file);
            }
        }
        println!("{all} files with turrets, {} show none: {bare:?}", bare.len());
        let cruiser =
            "data/cdlc05/graphics/vehicles/battle_cruiser_2070/battle_cruiser_2070_01.cfg";
        let found = mounts.on(cruiser, None, &game);
        assert!(found.told[0].contains("(100442)"), "{:?}", found.told);
        let found = found.all;
        let gun = "data/graphics/vehicle/battle_cruiser/battle_cruiser_turret_01.cfg";
        assert_eq!(found.iter().map(|own| own.cfg.as_str()).collect::<Vec<_>>(), [gun; 3]);
        let tower = "data/graphics/buildings/special/harbor_06_colony01/harbor_06_colony01.cfg";
        let guns = mounts.on(tower, None, &game).all;
        assert_eq!(guns.iter().filter(|own| own.label.starts_with("turret")).count(), 1);
    }
}
