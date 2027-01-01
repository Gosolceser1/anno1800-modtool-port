//! What makes a building whole besides itself: the spot of the island that it stands on, the second
//! piece that comes with it, its modules, the ground it works on, and the fertility it needs.
//!
//! The spot: an asset that has to stand on one says `Slot/SnapsToSlot` and which kind (`SlotType`:
//! Oil, GoldOre, River, Mountain, ...). An asset that is a spot says the kind only. That it is so:
//! the function that tells a building's kind, `GetNeededSlotType`, asks `SnapsToSlot` first
//! (0x1440ae370 in Anno 117; 0x14282d9f0 reads the part there, 0x1420d13f0 in Anno 1800, both
//! into the places +0x10 and +0x12). The second piece (`Slot/WorkArea`) is what stands apart from
//! the building, the gallery of a mine or the wheel in a river; on the slope of a volcano Anno 117
//! takes another one (`WorkAreaVulcan`).
//!
//! Spots of the kind `Random` are not counted: their kind is not in the asset.
use std::collections::HashMap;

use crate::catalogue::sources;
use crate::game::Game;
use crate::inherited::{Assets, defaults};
use crate::modules::{Module, Owner, Owners, Part, name};
use crate::work_area::{Area, Areas};

const TAGS: &[u8] = b"<Slot>\n<NeededFertility>";
/// Kinds that are no kind of ground: said where nothing is said, and one that is not decided yet.
const NONE: [&str; 2] = ["none", "random"];

/// Something of the game's data, by its number and the name that assets.xml has for it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Piece {
    pub guid: i64,
    pub name: String,
    /// Its looks that are shipped.
    pub files: Vec<String>,
    /// `AssociatedRegions` of a spot; "": not said. No rule for who may stand on it: that of the
    /// gold mines in the New World says Moderate, and the sets of spots of the New World name it.
    pub regions: String,
}

/// What a building has to stand on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stand {
    /// `SlotType`, as it stands there.
    pub kind: String,
    /// All spots of that kind.
    pub spots: Vec<Piece>,
    /// What stands apart from the building.
    pub second: Option<Piece>,
    /// Anno 117: the same on a volcano.
    pub on_volcano: Option<Piece>,
}

/// Each of them is None or empty where the data has nothing.
#[derive(Debug, Default, PartialEq)]
pub struct Whole<'a> {
    pub stands_on: Option<&'a Stand>,
    /// What the island has to have.
    pub fertility: Option<&'a Piece>,
    pub owner: Option<&'a Owner>,
    /// The modules of `owner`, each with the spot that it needs itself, as the wells of a refinery.
    pub modules: Vec<(&'a Module, Option<&'a Stand>)>,
    pub area: Option<&'a Area>,
}

/// Who stands on what, and who needs which fertility, by numbers.
#[derive(Clone, Debug, Default)]
pub struct Spots {
    pub stands: HashMap<i64, Stand>,
    pub fertility: HashMap<i64, Piece>,
}

fn piece(assets: &mut Assets, guid: i64, game: &Game) -> Piece {
    let line = assets.line(guid);
    let files = assets.looks(&line).into_iter().flatten().filter(|own| game.has(own)).collect();
    Piece { guid, name: name(assets, guid), files, regions: String::new() }
}

impl Spots {
    /// Err: what of the game was not readable.
    pub fn read(game: &Game) -> Result<Self, String> {
        let from = sources(game.which);
        let text = game.bytes(from.assets)?;
        let fails = |path: &str| format!("{path}: not readable");
        let mut assets = Assets::read(&text, TAGS).ok_or_else(|| fails(from.assets))?;
        let all = defaults(game).ok_or_else(|| fails(from.properties))?;
        let part = |path| Part::new(path, game, &all);
        let (slot, building, factory) = (part("slot")?, part("building")?, part("factory7")?);
        assets.with_templates(&slot.usual, |_| true);
        let (mut spots, mut needs) = (Vec::new(), Vec::new());
        let mut found = Self::default();
        for line in assets.with_tag() {
            if assets.whole(&line, &["factory7"], &factory.usual).is_some() {
                let own = factory.of(&mut assets, &line);
                let own = own.and_then(|own| own.value("neededfertility").trim().parse().ok());
                if let Some(guid) = own.filter(|own| *own != 0) {
                    found.fertility.insert(line[0], piece(&mut assets, guid, game));
                }
            }
            if assets.whole(&line, &["slot"], &slot.usual).is_none() {
                continue;
            }
            let Some(own) = slot.of(&mut assets, &line) else { continue };
            let kind = own.value("slottype").trim().to_owned();
            if kind.is_empty() || NONE.contains(&kind.to_lowercase().as_str()) {
                continue;
            }
            if own.value("snapstoslot").trim() != "1" {
                let says = assets.whole(&line, &["building"], &building.usual).is_some();
                let own = building.of(&mut assets, &line).filter(|_| says);
                let regions = own.map(|own| own.value("associatedregions").trim().to_owned());
                let spot = piece(&mut assets, line[0], game);
                spots.push((kind, Piece { regions: regions.unwrap_or_default(), ..spot }));
                continue;
            }
            let mut second = |tag: &str| {
                let guid = own.value(tag).trim().parse().ok().filter(|own| *own != 0);
                guid.map(|own| piece(&mut assets, own, game))
            };
            let (second, on_volcano) = (second("workarea"), second("workareavulcan"));
            needs.push((line[0], Stand { kind, second, on_volcano, spots: Vec::new() }));
        }
        for (guid, mut stand) in needs {
            let fits = spots.iter().filter(|own| own.0 == stand.kind);
            stand.spots = fits.map(|own| own.1.clone()).collect();
            found.stands.insert(guid, stand);
        }
        Ok(found)
    }

    /// What makes the building with that number whole.
    pub fn whole<'a>(&'a self, guid: i64, owners: &'a Owners, areas: &'a Areas) -> Whole<'a> {
        let owner = owners.numbered(guid);
        let modules = owner.into_iter().flat_map(|own| &own.modules);
        Whole {
            stands_on: self.stands.get(&guid),
            fertility: self.fertility.get(&guid),
            owner,
            modules: modules.map(|own| (own, self.stands.get(&own.guid))).collect(),
            area: areas.all.iter().find(|own| own.guid == guid),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Which;

    #[test]
    #[ignore = "needs the games: ANNO_GAMES"]
    fn both_games_say_what_makes_a_building_whole() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(std::path::Path::new(folder)).unwrap();
            let (owners, areas) = (Owners::read(&game).unwrap(), Areas::read(&game).unwrap());
            let clock = std::time::Instant::now();
            let spots = Spots::read(&game).unwrap();
            println!("== {:?} read in {:.2} s", game.which, clock.elapsed().as_secs_f64());
            println!(
                "{} stand on a spot, {} need a fertility",
                spots.stands.len(),
                spots.fertility.len()
            );
            let mut all: Vec<_> = spots.stands.iter().collect();
            all.sort_by_key(|own| *own.0);
            for (guid, own) in all {
                let ids: Vec<_> =
                    own.spots.iter().map(|own| (own.guid, own.files.len(), &own.regions)).collect();
                let second = [&own.second, &own.on_volcano];
                let second = second.map(|own| own.as_ref().map(|own| (own.guid, own.files.len())));
                println!("  {guid} {}: {ids:?} {second:?}", own.kind);
            }
            let whole = |guid| spots.whole(guid, &owners, &areas);
            if game.which == Which::Anno1800 {
                let refinery = whole(101331);
                let [(well, Some(spring))] = refinery.modules[..] else { panic!("{refinery:?}") };
                let limits = &refinery.owner.unwrap().limits;
                println!("refinery {limits:?}: {} on {:?}", well.name, spring.spots);
                assert_eq!((well.guid, spring.kind.as_str()), (101332, "Oil"));
                let mine = whole(1010311);
                println!("gold mine: {:?}", mine.stands_on);
                assert_eq!(mine.stands_on.unwrap().spots[0].guid, 1010507);
                assert!(whole(1010266).area.is_some());
                assert_eq!(whole(101311).stands_on, whole(1010311).stands_on);
            } else {
                let mine = whole(50280);
                println!("gold mine: {:?}, fertility {:?}", mine.stands_on, mine.fertility);
                assert_eq!(mine.stands_on.unwrap().kind, "Mountain");
                assert!(whole(2878).area.is_some());
            }
        }
    }
}
