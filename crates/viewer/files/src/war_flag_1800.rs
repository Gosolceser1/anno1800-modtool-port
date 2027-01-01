//! The flag of war on a building of Anno 1800: `Attackable/IslandWarFlag` of its asset is the
//! number of the object that is put up (field +0x4c, read at 0x142069260; 0x140cf1cb2). It stands
//! on the dummy "warflag" of the building as that is turned (0x140cf1cbf), without one at the
//! place of the building (0x140cf1d26); read again by `checks`, 2026-12-27. It stands
//! only in war (0x140cebae1, read again by `checks`, 2026-12-28). INFERRED: that an object alone
//! does not turn it (0x140cf1dbd turns those of an area).
use std::collections::HashMap;

use crate::cfg::{Node, Place};
use crate::destroyed_1800::TURRET as DUMMY;
use crate::game::Game;
use crate::inherited::{self, Assets};
use crate::mounts::{Mount, Mounted, Until, dummies};

/// For each .cfg the file of the flag of the first asset of assets.xml, the *text*, that shows it.
pub fn read(text: &[u8], game: &Game) -> Option<HashMap<String, String>> {
    let usual = inherited::usual(game, &["attackable"])?;
    let mut assets = Assets::read(text, b"<IslandWarFlag>")?;
    assets.with_templates(&usual, |own| flag(own).is_some());
    let mut found = HashMap::new();
    for line in assets.with_tag() {
        let own = assets.whole(&line, &["attackable"], &usual).as_ref().and_then(flag);
        let files = |own: &Node| inherited::files(own, game);
        let Some(flag) = own.and_then(|own| assets.node(own).map(files)?.into_iter().next()) else {
            continue;
        };
        // All its looks are the building; of an asset that lists none it is the first file, others are its ruins and its smoke.
        let mut shown = assets.looks(&line).concat();
        shown.retain(|own| game.has(own));
        if shown.is_empty() {
            shown.extend(assets.first(&line, files).into_iter().next());
        }
        for file in shown {
            found.entry(file).or_insert_with(|| flag.clone());
        }
    }
    Some(found)
}

/// 0, the usual one, is none.
fn flag(own: &Node) -> Option<i64> {
    own.value("islandwarflag").trim().parse().ok().filter(|own| *own != 0)
}

/// Puts the *flag* on the building *cfg*; shown in peace too, and told.
pub fn hoist(cfg: &str, flag: &str, game: &Game, found: &mut Mounted) {
    let own = dummies(cfg, game).into_iter().find(|own| own.0.eq_ignore_ascii_case(DUMMY));
    let at = own.as_ref().map_or("the place of the building", |own| &own.0);
    let label = format!("flag of war on {at}");
    let place = own.as_ref().map_or(Place::default(), |own| own.1);
    found.all.push(Mount { cfg: flag.into(), place, joint: None, label });
    found.hides(found.all.len() - 1, Until::War);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalogue;
    use crate::game::Which;

    #[test]
    fn nothing_is_no_flag() {
        let of = |own: &str| flag(&Node::read(&format!("<IslandWarFlag>{own}</IslandWarFlag>")));
        assert_eq!((of("102303"), of("0"), of("")), (Some(102303), None, None));
    }

    /// Every building with a flag, and whether it has a place for it.
    #[test]
    #[ignore = "reads the installed games of ANNO_GAMES"]
    fn the_flags_of_the_game() {
        let games = std::env::var("ANNO_GAMES").unwrap();
        let mut games = games.split(';').map(|own| Game::open(own.as_ref()).unwrap());
        let game = games.find(|own| own.which == Which::Anno1800).unwrap();
        let all = read(&game.bytes(catalogue::sources(game.which).assets).unwrap(), &game).unwrap();
        let (mut files, mut on) = (all.iter().collect::<Vec<_>>(), 0);
        files.sort_unstable();
        for (file, flag) in files {
            let mut found = Mounted::default();
            hoist(file, flag, &game, &mut found);
            assert!(game.has(flag), "{flag}");
            println!("FLAG {file}: {} {:?}", found.all[0].label, found.all[0].place.position);
            on += usize::from(found.all[0].label.ends_with(DUMMY));
        }
        println!("FLAGS {}, {on} on their dummy", all.len());
        assert!(on > 0);
    }
}
