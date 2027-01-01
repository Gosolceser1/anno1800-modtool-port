//! Anno 1800's hunters: which building sends one out, after which animal, and by which rules. Who
//! walks when and where is made of it by the program (`hunt` there). Anno 117 has no such list.
//!
//! The region's `FeedbackDescription` lists the buildings (`HunterConfig/HunterFeedbackData`), each
//! with a class of hunters and one of animals; a class lists its units as for the carts (`carts`).
//! `HunterPerBuilding` pairs of an animal and a hunter are there at a time (0x140bf53f0).
//!
//! The rules, read in the exe on 2026-12-30 (leads: job 209 in `animation-and-feedback.md`):
//! - Both go about in the square around the building whose half side is the whole part of
//!   `InfluenceRadius`, at most what the exe says (0x140ef9f40). An animal appears there farther
//!   from the building than `NEVER_NEAR` says (0x140bf4924), then its hunter.
//! - The animal stands for a time by chance (0x14f7b8bd0), goes to a point by chance, stands again.
//! - The hunter goes from point to point (0x141875170), with a rest at each (0x141874ade); after a
//!   time without success he goes to where the animal is (0x141875409).
//! - Is he near enough (0x141874990), the animal stays where it is and he goes to it, with another
//!   walk; nearer still (0x141874b64) he turns to it and shoots. So long before the end of that
//!   sequence as 0x141874e55 says the animal falls. Then he goes to it, it vanishes
//!   (0x140c052a2), and he goes home, with a walk of its own in which his .cfg has what he carries.
//! - He sees at `CLOSE` only if nothing stands between, else he goes on to 1 tile (0x141874c77).
//!   LEFT OUT: nothing that stands there is known.
//! - Of up to three places for a new animal the game takes the one with the least of a number that
//!   its ground has (0x140bf4a20). LEFT OUT: what the number means is not known.
use std::collections::HashMap;

use crate::assets::{Reading, Wanted};
use crate::carts::{Look, looks, regions, usual_unit};
use crate::facts::entry::Reader;
use crate::game::{Game, Which};
use crate::operands::{loads, pointed, written};
use crate::program::Program;
use crate::woodcutters::{WALKS, WALKS_GATHERING};
use crate::{assets, catalogue, states_1800, street_units};

const CONFIG: &str = "feedbacksessiondescription/hunterconfig";

/// Draws how long the animal stands: the most, the least, and how many of them a second has.
const STANDS: (u64, &str) =
    (0x1_4F7B_8C13, "f30f1015????????f30f100d????????488b4948e8????????f30f5905????????c6434800");
/// The same for the rest of the hunter.
const RESTS: (u64, &str) = (
    0x1_4187_4ADE,
    "f30f1015????????f30f100d????????488b4f48e8????????f30f5905????????f30f2cc04863c848894b50c6434802",
);
/// Counts how long he looks for it, then compares the square of the distance.
const COUNTS: (u64, &str) = (0x1_4187_4969, "48834360??f30f104638");
const SEES: (u64, &str) = (0x1_4187_4990, "f30f1005????????0f2fc10f82????????488b4e2041b001");
const CLOSE: (u64, &str) = (0x1_4187_4B64, "f30f1005????????0f2fc60f86????????488d4df7");
/// So long he looks for it himself.
const LOOKS: (u64, &str) = (0x1_4187_5409, "48817f60????????7c??488b5f10");
/// Compares the place of the sequence that he plays, 256 times, with that of the shot.
const SHOOTS: (u64, &str) = (0x1_4187_4DF9, "ba????????663bc2741b0fbe5159c64159");
/// The same with that of the animal's death.
const DIES: (u64, &str) = (0x1_4187_4ECD, "ba????????663bc274170fbe5159c64159");
/// How long before the end of the shot the animal falls.
const FALLS: (u64, &str) = (0x1_4187_4E51, "48894b5048c74358????????c6434805");
/// Takes the place of the walk home.
const GOES_HOME: (u64, &str) = (0x1_4186_D46B, "eb15b8????????410fb7f06689442420");
/// Lists the places of the sequences of who stands, two in each number.
const IDLES: (u64, &str) = (
    0x1_4186_D0C1,
    "bf07000000c7442420????????c7442424????????c7442428????????b8????????668944242c",
);
/// The largest half side of the square.
const WIDEST: (u64, &str) = (0x1_40EF_9F45, "8b0d????????83f81e0f4cc885c9");
/// The square of how far from the building an animal appears at least.
const NEVER_NEAR: (u64, &str) = (0x1_40BF_4924, "0f2f05????????7615f3420f11");
/// How long somebody takes to be gone.
const FADES: (u64, &str) = (0x1_40C0_52A2, "f30f5905????????ba????????41b880150000");

/// The rules of a hunt; times in thousandths of a second, distances in tiles.
#[derive(Clone, Debug, PartialEq)]
pub struct Rules {
    /// So often the game looks who is where.
    pub tick: f64,
    /// The least and the most that the animal stands, and that the hunter rests.
    pub stands: [f64; 2],
    pub rests: [f64; 2],
    pub sees: f64,
    pub close: f64,
    /// How long he looks for it before he goes straight to it.
    pub looks: f64,
    /// So long before the end of the shot the animal falls.
    pub falls: f64,
    pub fades: f64,
    /// The largest half side of the square that they go about in.
    pub widest: f64,
    /// So far from the building an animal appears at least.
    pub never_near: f64,
    /// The numbers of the sequences: the animal's walk is also that of who goes up to it.
    pub walks: i64,
    pub searches: i64,
    pub goes_home: i64,
    pub shoots: i64,
    pub dies: i64,
    /// Of these who stands plays one that he has.
    pub idles: Vec<i64>,
}

fn rules(game: &Game, raw: &[u8]) -> Result<Rules, String> {
    let program = Program::open(&game.exe())?;
    let whole = |own: [u8; 4]| i32::from_le_bytes(own);
    let numbers = || {
        let [least, most, second] = loads(&program, STANDS.0, STANDS.1, [16, 8, 33])?;
        let stands = [least * second, most * second];
        let [least, most, second] = loads(&program, RESTS.0, RESTS.1, [16, 8, 33])?;
        let rests = [least * second, most * second];
        let [counts] = written(&program, COUNTS.0, COUNTS.1, [4])?;
        let [sees] = loads(&program, SEES.0, SEES.1, [8])?;
        let [close] = loads(&program, CLOSE.0, CLOSE.1, [8])?;
        let [never_near] = loads(&program, NEVER_NEAR.0, NEVER_NEAR.1, [7])?;
        let [fades] = loads(&program, FADES.0, FADES.1, [8])?;
        let [looks] = written(&program, LOOKS.0, LOOKS.1, [4])?;
        let [falls] = written(&program, FALLS.0, FALLS.1, [8])?;
        let (at, code) = program.located(WIDEST.0, WIDEST.1)?;
        let widest = i32::from_le_bytes(pointed(&program, at, &code, 6, 6)?);
        Some(Rules {
            tick: counts[0].into(),
            stands,
            rests,
            sees: sees.sqrt(),
            close: close.sqrt(),
            looks: whole(looks).into(),
            falls: whole(falls).into(),
            fades,
            widest: widest.into(),
            never_near: never_near.sqrt(),
            walks: 0,
            searches: 0,
            goes_home: 0,
            shoots: 0,
            dies: 0,
            idles: Vec::new(),
        })
    };
    let places = || {
        let [walks] = written(&program, WALKS.0, WALKS.1, [9])?.map(u32::from_le_bytes);
        let [searches, nears] = written(&program, WALKS_GATHERING.0, WALKS_GATHERING.1, [11, 21])?
            .map(u32::from_le_bytes);
        let [home] = written(&program, GOES_HOME.0, GOES_HOME.1, [3])?.map(u32::from_le_bytes);
        let [shoots] = written(&program, SHOOTS.0, SHOOTS.1, [1])?.map(u32::from_le_bytes);
        let [dies] = written(&program, DIES.0, DIES.1, [1])?.map(u32::from_le_bytes);
        let [one, two, three, last] =
            written(&program, IDLES.0, IDLES.1, [9, 17, 25, 30])?.map(u32::from_le_bytes);
        let two_each = [one, two, three].into_iter().flat_map(|own| [own & 0xffff, own >> 16]);
        let idles: Vec<u32> = two_each.chain([last]).collect();
        // Both walk to and fro as one does; else this is not read as the exe has it now.
        (walks == nears).then_some(([walks, searches, home, shoots >> 8, dies >> 8], idles))
    };
    let mut found = numbers().ok_or("NOT FOUND: by which rules a hunter goes out")?;
    let (places, idles) = places().ok_or("NOT FOUND: what a hunter plays")?;
    let listed = catalogue::sequence_ids(raw);
    [found.walks, found.searches, found.goes_home, found.shoots, found.dies] =
        states_1800::numbers(places, game, &listed)?;
    let idles = idles.into_iter().map(|own| states_1800::numbers([own], game, &listed));
    found.idles = idles.collect::<Result<Vec<_>, _>>()?.into_iter().flatten().collect();
    Ok(found)
}

/// Who goes out from a building, and after what.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hunts {
    pub hunters: Vec<Look>,
    pub animals: Vec<Look>,
    /// So many of each are there at a time.
    pub pairs: usize,
}

/// Who hunts, by building.
#[derive(Debug, Default)]
pub struct Hunters {
    all: HashMap<i64, Hunts>,
    pub rules: Option<Rules>,
    /// How large the game draws them, against their models; None: NOT FOUND.
    pub size: Option<f64>,
    /// What of the game was not found.
    pub lost: Vec<String>,
}

impl Hunters {
    /// Err: what of the game was not readable.
    pub fn read(game: &Game) -> Result<Self, String> {
        if game.which != Which::Anno1800 {
            return Ok(Self::default());
        }
        let from = catalogue::sources(game.which).assets;
        let raw = game.bytes(from)?;
        let wanted = Wanted::new(b"", b"<HunterConfig>").ok_or("no tags")?;
        let all = assets::entries(&raw, &wanted, Reading::Bytes);
        let all = all.ok_or_else(|| format!("{from}: not readable"))?;
        let reader = Reader::new(game, &raw, &all)?;
        let usual = usual_unit(game);
        let of = |class: Option<i64>| {
            let class = class.and_then(|own| reader.entry(own));
            class.map(|own| looks(&own, usual, &reader, game)).unwrap_or_default()
        };
        let mut found: HashMap<i64, Hunts> = HashMap::new();
        for region in regions(&raw, &all, &reader) {
            let Some(described) = region.linked("region/feedbackdescription") else { continue };
            let pairs = described.value(&format!("{CONFIG}/hunterperbuilding"));
            let Ok(pairs) = pairs.trim().parse() else { continue };
            for own in described.items(&format!("{CONFIG}/hunterfeedbackdata")) {
                let number = |name: &str| own.get(name)?.trim().parse::<i64>().ok();
                let Some(building) = number("hunterbuilding") else { continue };
                found.entry(building).or_insert_with(|| Hunts {
                    hunters: of(number("hunterfeedbackclass")),
                    animals: of(number("animalfeedbackclass")),
                    pairs,
                });
            }
        }
        let (rules, size) = (rules(game, &raw), street_units::size(game.which, &raw));
        let small = size.is_none().then(|| "NOT FOUND: how large the game draws them".to_owned());
        let lost = rules.as_ref().err().cloned().into_iter().chain(small).collect();
        Ok(Self { all: found, rules: rules.ok(), size, lost })
    }

    /// None: nobody hunts from that *building*.
    pub fn of(&self, building: i64) -> Option<&Hunts> {
        self.all.get(&building)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cfg::Node;
    use crate::sequence::Sequences;

    #[test]
    #[ignore = "needs the installed games: ANNO_GAMES"]
    fn the_cabins_have_their_hunters_and_animals() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let own = Hunters::read(&game).unwrap();
            println!("HUNTS {:?} {:?} {:?} {:?}", game.which, own.rules, own.size, own.lost);
            if game.which == Which::Anno117 {
                assert!(own.all.is_empty() && own.rules.is_none());
                continue;
            }
            let rules = own.rules.as_ref().unwrap();
            assert_eq!((rules.stands, rules.rests), ([15e3, 30e3], [1500.0, 3e3]));
            assert_eq!((rules.sees, rules.close, rules.looks), (6.0, 3.0, 90e3));
            assert_eq!((rules.falls, rules.fades, rules.tick), (1600.0, 1300.0, 100.0));
            assert_eq!((rules.widest, rules.never_near), (30.0, 6.0));
            assert_eq!((rules.walks, rules.searches, rules.goes_home), (2000, 2001, 2002));
            assert_eq!((rules.shoots, rules.dies), (3000, 1005));
            assert_eq!(own.all.len(), 4);
            for (building, hunts) in &own.all {
                println!("  {building}: {hunts:?}");
                assert!(hunts.pairs == 2);
                let has = |look: &Look, wanted: &[i64]| {
                    let text = game.bytes(&game.loaded_cfg(&look.file)).unwrap();
                    let all = Sequences::read(&Node::read(&String::from_utf8_lossy(&text))).all;
                    wanted.iter().all(|id| all.iter().any(|own| own.id == *id))
                };
                let animal = [rules.walks, rules.dies, rules.idles[0]];
                let hunter = [rules.walks, rules.searches, rules.goes_home, rules.shoots];
                assert!(!hunts.animals.is_empty() && !hunts.hunters.is_empty());
                assert!(hunts.animals.iter().all(|own| has(own, &animal)));
                assert!(hunts.hunters.iter().all(|own| has(own, &hunter)));
            }
        }
    }
}
