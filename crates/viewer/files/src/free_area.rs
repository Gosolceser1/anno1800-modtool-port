//! What Anno 117 sets into the free ground that a building works on, and who goes there from it:
//! hives and beekeepers, cages and nets, ponies and hippos. Anno 1800 has no such list, neither in
//! its files nor in its exe. Who walks when and where is made of it by the program (`free_area`
//! there).
//!
//! The region's `FeedbackDescription` lists the buildings (`FreeAreaConfig/Buildings`), each with
//! a class of workers and one of things; a class lists its units as for the carts (`carts`). One
//! row names a unit where a class belongs (152279, the hives of Egypt): nobody goes there.
//!
//! The rules, read in the exe on 2026-12-31 (job 235 in `animation-and-feedback.md`):
//! - Things come first, then workers, one at a time (0x143d4ce20), until there are as many as the
//!   row says, times the share of the needed ground that is free, rounded to the nearest and from
//!   the middle to the even one (0x143d4d610).
//! - A thing's place (0x143d4dd10): points by chance in the box around the area. One counts if it
//!   lies on free ground of the area, farther from the building than `AWAY` says, and not nearer
//!   to another thing than `APART` (0x143d4db72). Of so many draws the first few that count are
//!   kept, one of these is taken by chance, and it is turned by chance.
//! - `UseDeterministicCollectablePositions`: chance begins with the whole parts of the building's
//!   z and x and with how many things are there (0x143d4e162), so they come back to their places.
//!   NOT FOUND: how numbers come of that (0x1482f0e10 is protected), so not the very same places.
//! - A worker takes a thing for which nobody is on the way: from a chance one on, the first that is
//!   free. From the moment he sets off it plays its work (0x143e36506). When he is there, or
//!   nearer than `CollectionDistance` (0x143e36351), he works for a time (0x143e3684f), then goes
//!   home and is gone; the thing rests again, or it is taken away
//!   (`ShouldCollectableDespawnAfterCollection`, 0x143e36292), and another one comes.
//! - What may move (`AllowCollectableToMove`) stands for a time by chance (0x143e35d16), then goes
//!   to a point by chance in the box (0x143e35d50), but not while a worker comes for it.
use std::collections::HashMap;

use crate::assets::{Reading, Wanted};
use crate::carts::{Look, looks, regions, usual_unit};
use crate::facts::entry::Reader;
use crate::game::{Game, Which};
use crate::operands::{loads, written};
use crate::program::Program;
use crate::{assets, catalogue, inherited, opens_117};

const LIST: &str = "feedbacksessiondescription/freeareaconfig/buildings";

/// Takes the event of a worker's way to a thing.
const GOES: (u64, &str) = (
    0x1_43E3_6493,
    "41b9????????c64424500148c74424480000000048c744244000000000c644243800c5fa1005????????\
     c5fa11442430c644242802c6442420014c8d442460488d942420010000",
);
/// The same of his way home.
const GOES_HOME: (u64, &str) = (
    0x1_43E3_6BFA,
    "41b9????????c6442450014c897424484c89742440c644243800c5fa1005????????c5fa11442430c644242802\
     c6442420014c8d442460488d95d0010000",
);
/// The same of his work there.
const WORKS: (u64, &str) = (0x1_43E3_66D8, "ba????????488d85800000004889442438488d45f04889442430");
/// Adds to the clock how long he works.
const WORKS_FOR: (u64, &str) = (0x1_43E3_684F, "4805????????48894658c6465001");
/// Takes the event of a thing: at rest, one more while somebody comes; and of what may move.
const THING: (u64, &str) =
    (0x1_43E3_5CCF, "0f95c26681c2????40387b587405ba????????488b4b1040887c2434");
/// Draws how long what may move stands: the most, the least, and how many of them a second has.
const STANDS: (u64, &str) = (
    0x1_43E3_5D16,
    "c5fa1015????????c5fa100d????????488b4f58e8????????c5fa5905????????c4e1fa2cc048894350c6434800",
);
/// Takes that away from it each time that the game looks: a number below 0 in one byte.
const TICKS: (u64, &str) = (0x1_43E3_5C4D, "0fb6435884c0740548834350??807b5900");
/// Takes the event of its way.
const MOVES: (u64, &str) = (
    0x1_43E3_6052,
    "41b9????????c64424500133c04889442448488944244088442438c5fa1005????????c5fa11442430c644242801",
);
/// How many points are tried for it.
const WAY_TRIES: (u64, &str) = (0x1_43E3_5F03, "83ff??0f8d????????c5e857d2");
/// The square of how far a thing is from the building at least, and how many places are kept.
const AWAY: (u64, &str) = (0x1_43D4_E199, "c57a100d????????4883fb??0f8d????????c5e857d2");
/// How many points are tried.
const TRIES: (u64, &str) = (0x1_43D4_E286, "ffc683fe??0f8c????????4585f6");
/// The square of how far two things are from each other at least.
const APART: (u64, &str) = (0x1_43D4_DB35, "c5fa1035????????0f1f008b5310");
/// How long somebody takes to be gone, and to appear.
const FADES: (u64, &str) = (0x1_43D6_44FD, "41b9????????eb0641b9????????c5f857c0");

/// How they go about; times in thousandths of a second, distances in tiles.
#[derive(Clone, Debug, PartialEq)]
pub struct Rules {
    /// So often the game looks who is where.
    pub tick: f64,
    /// So far from the building a thing is at least, and from the next one.
    pub away: f64,
    pub apart: f64,
    /// So many points are drawn for a place, and of those that count so many kept.
    pub tries: usize,
    pub kept: usize,
    /// So many for the way of what may move.
    pub way_tries: usize,
    /// The least and the most that what may move stands.
    pub stands: [f64; 2],
    /// So long a worker is at a thing.
    pub works_for: f64,
    /// How long it takes to appear and to be gone.
    pub fades: [f64; 2],
    /// The numbers of the sequences, the best first: a worker's way to a thing, his work there and
    /// his way home;
    pub goes: Vec<i64>,
    pub works: Vec<i64>,
    pub goes_home: Vec<i64>,
    /// a thing that rests, and one that somebody comes for;
    pub rests: Vec<i64>,
    pub is_worked: Vec<i64>,
    /// what may move, standing and going.
    pub idles: Vec<i64>,
    pub walks: Vec<i64>,
}

fn rules(game: &Game, raw: &[u8]) -> Result<Rules, String> {
    let program = Program::open(&game.exe())?;
    let whole = |own: [u8; 4]| i32::from_le_bytes(own);
    let numbers = || {
        let event =
            |(at, code): (u64, &str), byte| Some(whole(written(&program, at, code, [byte])?[0]));
        let [thing, moves] = written(&program, THING.0, THING.1, [6, 15])?;
        let rests = i32::from(u16::from_le_bytes([thing[0], thing[1]]));
        let events = [
            event(GOES, 2)?,
            event(WORKS, 1)?,
            event(GOES_HOME, 2)?,
            rests,
            rests + 1,
            whole(moves),
            event(MOVES, 2)?,
        ];
        let [least, most, second] = loads(&program, STANDS.0, STANDS.1, [16, 8, 33])?;
        let [away] = loads(&program, AWAY.0, AWAY.1, [8])?;
        let [apart] = loads(&program, APART.0, APART.1, [8])?;
        let byte = |(at, code): (u64, &str), place: usize| {
            program.located(at, code).and_then(|own| own.1.get(place).copied())
        };
        let [goes, comes] = written(&program, FADES.0, FADES.1, [2, 10])?.map(whole);
        let own = Rules {
            tick: -f64::from(i8::from_le_bytes([byte(TICKS, 12)?])),
            away: away.sqrt(),
            apart: apart.sqrt(),
            tries: byte(TRIES, 4)?.into(),
            kept: byte(AWAY, 11)?.into(),
            way_tries: byte(WAY_TRIES, 2)?.into(),
            stands: [least * second, most * second],
            works_for: event(WORKS_FOR, 2)?.into(),
            fades: [comes, goes].map(f64::from),
            goes: Vec::new(),
            works: Vec::new(),
            goes_home: Vec::new(),
            rests: Vec::new(),
            is_worked: Vec::new(),
            idles: Vec::new(),
            walks: Vec::new(),
        };
        (own.tick > 0.0).then_some((own, events.map(i64::from)))
    };
    let (own, events) = numbers().ok_or("NOT FOUND: how things are set into a free area")?;
    let properties = game.bytes(catalogue::sources(game.which).properties)?;
    let shown = opens_117::shown(game, raw, &String::from_utf8_lossy(&properties), events)?;
    let [goes, works, goes_home, rests, is_worked, idles, walks] = shown;
    Ok(Rules { goes, works, goes_home, rests, is_worked, idles, walks, ..own })
}

/// What stands in the area of one building, and who goes there.
#[derive(Clone, Debug, PartialEq)]
pub struct Own {
    pub workers: Vec<Look>,
    pub things: Vec<Look>,
    /// So many of each if all the ground that it needs is free.
    pub most_workers: f64,
    pub most_things: f64,
    /// Whether the things go about.
    pub moves: bool,
    /// Whether they come back to the same places.
    pub is_fixed: bool,
    /// Whether a thing is gone when a worker was there.
    pub is_taken: bool,
    /// So near a worker begins his work.
    pub near: f64,
}

/// So many of *most* there are when so much of the *needed* ground is *free* (0x143d4d610).
pub fn many(most: f64, free: f64, needed: f64) -> usize {
    let share = if needed > 0.0 { (free / needed).min(1.0) } else { 1.0 };
    (most * share).round_ties_even().max(0.0) as usize
}

/// What stands in the areas of the buildings.
#[derive(Debug, Default)]
pub struct FreeAreas {
    all: HashMap<i64, Own>,
    pub rules: Option<Rules>,
    /// What of the game was not found.
    pub lost: Vec<String>,
}

impl FreeAreas {
    /// Err: what of the game was not readable.
    pub fn read(game: &Game) -> Result<Self, String> {
        if game.which != Which::Anno117 {
            return Ok(Self::default());
        }
        let from = catalogue::sources(game.which).assets;
        let raw = game.bytes(from)?;
        let wanted = Wanted::new(b"", b"<FreeAreaConfig>").ok_or("no tags")?;
        let all = assets::entries(&raw, &wanted, Reading::Bytes);
        let all = all.ok_or_else(|| format!("{from}: not readable"))?;
        let reader = Reader::new(game, &raw, &all)?;
        let usual = usual_unit(game);
        let defaults = inherited::defaults(game);
        // Where a row does not say how near.
        let near = defaults.as_ref().and_then(|own| {
            let group = ("defaultcontainervalues", "feedbacksessiondescription");
            let own = inherited::default(own, group.0, group.1)?;
            let own = own.find("freeareaconfig")?.find("collectiondistance")?;
            own.text.trim().parse::<f64>().ok()
        });
        let of = |class: Option<i64>| {
            let class = class.and_then(|own| reader.entry(own));
            class.map(|own| looks(&own, usual, &reader, game)).unwrap_or_default()
        };
        let (mut found, mut lost) = (HashMap::new(), Vec::new());
        for region in regions(&raw, &all, &reader) {
            let Some(described) = region.linked("region/feedbackdescription") else { continue };
            for own in described.items(LIST) {
                let number = |name: &str| own.get(name)?.trim().parse::<f64>().ok();
                let is = |name: &str| number(name).is_some_and(|own| own != 0.0);
                let Some(building) = number("building").map(|own| own as i64) else { continue };
                let Some(near) = number("collectiondistance").or(near) else {
                    lost.push(format!("NOT FOUND: how near a worker of {building} goes"));
                    continue;
                };
                // A building of several regions has those of the first.
                found.entry(building).or_insert_with(|| Own {
                    workers: of(number("collector").map(|own| own as i64)),
                    things: of(number("collectable").map(|own| own as i64)),
                    most_workers: number("maxamountcollectors").unwrap_or(0.0),
                    most_things: number("maxamountcollectables").unwrap_or(0.0),
                    moves: is("allowcollectabletomove"),
                    is_fixed: is("usedeterministiccollectablepositions"),
                    is_taken: is("shouldcollectabledespawnaftercollection"),
                    near,
                });
            }
        }
        let rules = rules(game, &raw);
        lost.extend(rules.as_ref().err().cloned());
        Ok(Self { all: found, rules: rules.ok(), lost })
    }

    /// None: the game sets nothing into the area of that *building*.
    pub fn of(&self, building: i64) -> Option<&Own> {
        self.all.get(&building)
    }

    /// The buildings that have something there.
    pub fn buildings(&self) -> impl Iterator<Item = i64> {
        self.all.keys().copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_many_as_the_free_ground_feeds() {
        assert_eq!(many(8.0, 200.0, 80.0), 8);
        assert_eq!((many(8.0, 40.0, 80.0), many(2.0, 40.0, 80.0)), (4, 1));
        // In the middle to the even one.
        assert_eq!((many(5.0, 1.0, 2.0), many(3.0, 1.0, 2.0)), (2, 2));
        assert_eq!((many(8.0, 0.0, 80.0), many(8.0, 0.0, 0.0)), (0, 8));
    }

    /// The rows counted by hand in the shipped assets.xml on 2026-12-31.
    #[test]
    #[ignore = "needs the installed games: ANNO_GAMES"]
    fn ten_buildings_have_something_in_their_area() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let own = FreeAreas::read(&game).unwrap();
            println!("FREE {:?} {:?} {:?}", game.which, own.rules, own.lost);
            if game.which == Which::Anno1800 {
                assert!(own.all.is_empty() && own.rules.is_none());
                continue;
            }
            assert!(own.lost.is_empty());
            let rules = own.rules.as_ref().unwrap();
            assert_eq!((rules.tick, rules.tries, rules.kept, rules.way_tries), (100.0, 10, 3, 3));
            assert!((rules.away - 3.0_f64.sqrt()).abs() < 1e-6 && rules.apart == 1.0);
            assert_eq!((rules.stands, rules.works_for), ([15e3, 30e3], 5000.0));
            assert_eq!(rules.fades, [700.0, 1300.0]);
            let rows = [
                (2795, 2.0, 8.0, "beehive.cfg", [false, true, false]),
                (8427, 2.0, 8.0, "beehive.cfg", [false, true, false]),
                (5975, 2.0, 8.0, "pony_01.cfg", [true, false, true]),
                (5299, 2.0, 8.0, "eel_box_01.cfg", [false, true, false]),
                (5851, 2.0, 8.0, "birdcatcher_net.cfg", [false, true, false]),
                (31759, 2.0, 8.0, "beaver_cage.cfg", [false, true, false]),
                (151999, 2.0, 8.0, "goose_cage.cfg", [false, true, false]),
                (152279, 2.0, 6.0, "beehive.cfg", [false; 3]),
                (152064, 2.0, 6.0, "beads_heap_01.cfg", [false; 3]),
                (152000, 0.0, 5.0, "hippo_01.cfg", [true, false, false]),
            ];
            assert_eq!(own.all.len(), rows.len());
            for (building, workers, things, file, is) in rows {
                let own = own.of(building).unwrap();
                println!("  {building}: {own:?}");
                assert_eq!((own.most_workers, own.most_things), (workers, things));
                assert!(own.things[0].file.ends_with(file), "{building}");
                assert_eq!([own.moves, own.is_fixed, own.is_taken], is, "{building}");
                assert_eq!(own.near, 0.25);
                // One row names a unit in place of a class, one names nobody.
                assert_eq!(own.workers.is_empty(), [152279, 152000].contains(&building));
            }
        }
    }
}
