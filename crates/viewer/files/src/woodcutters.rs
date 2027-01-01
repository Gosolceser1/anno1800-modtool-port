//! Who goes out from a building to the trees around it, and what they do there: the woodcutters of
//! Anno 1800, and who gathers for its planters. What trees, tiles and times there are:
//! `work_area`, `felling_1800`.
//!
//! The way through the assets, in both games: the region's `FeedbackDescription` lists the
//! buildings (`WoodcutterConfig/WoodcutterBuildings`), each with a class
//! (`WoodcutterFeedbackClass`); the class lists the units as for the carts (`carts`), and each unit
//! has its .cfg. Who gathers fruit from trees that stay is another class in Anno 1800
//! (`FruitCollectorFeedbackClass`, 0x140c03780); in Anno 117 it is the same one (0x14372b8f0), which
//! `CutTree` 0 makes gather.
//!
//! What one does in Anno 1800, read in its exe on 2026-12-29:
//! - Nobody is sent to a tree that still grows when they would arrive (0x140d61500).
//! - They set off so that they are there a while before the tree is cut (0x1418876c0: 5000 ms,
//!   `WAITS`; before that they wait), work until it is cut, and go home at once (0x1418873f6).
//! - What they play is said by a kind (0x140d61484): 1 is for a tree that is cut (`CutTree` of the
//!   asset, or a tree of another kind), 0 for a tile without a tree, 2 for a building that cuts
//!   none but shows how it gathers. At the tree each kind has a place of its own in the table of
//!   sequences (0x14f7bdc90); on the way 0 and 1 have the usual walk (0x14186d112), 2 has the next
//!   one (0x14186d3b0), in which the basket is seen.
//! - They stop 0.15 of a tile before the tree and turn to it (0x141887461).
//! - Their speed is that of the walk in their .cfg, times `UnitScaleFactor` (0x140c06510;
//!   `street_units`): 0.3 tiles a second, by which the game reckons how long the way takes, too.
//!
//! What one does in Anno 117, read in its exe on 2026-12-29 (job 150, a rule of its own):
//! - They stand at the building until it is time to go, are at the tree 15000 ms before it is cut
//!   (0x143d40979 for who sets off in time), work until it is cut (0x143d403fd) and go home at once.
//! - They go to the point itself that the tree has, not to one before it (0x143d408d2).
//! - What they play are events: 24 on the way (0x143d40902, again 0x143d40544) and 49 at a tree
//!   that is cut (0x143d40b70). Of the choices of an event each model takes one that its .cfg has,
//!   else the default. Where no tree is cut (`CutTree` 0) they are 39 and 48 (0x143d40907,
//!   0x143d40b69). Read again 2026-12-30.
//! - Who taps resin (`WoodworkerType` ResinWorker) has 184 and 183 (0x143d40b62). The game's data
//!   name no sequence for these two, and no .cfg has their default: NOT DRAWN.
use std::collections::HashMap;

use crate::assets::{Reading, Wanted};
use crate::carts::{Look, looks, regions, usual_unit};
use crate::facts::entry::Reader;
use crate::game::{Game, Which};
use crate::operands::{loads, written};
use crate::program::Program;
use crate::{assets, catalogue, opens_117, states_1800, street_units};

const LIST: &str = "feedbacksessiondescription/woodcutterconfig/woodcutterbuildings";

/// Takes the place of the walk, between the jumps of its neighbours.
pub(crate) const WALKS: (u64, &str) =
    (0x1_4186_D10A, "8d47ffe9????????b8????????e9????????bf09000000");
/// The same of who gathers, between its neighbours.
pub(crate) const WALKS_GATHERING: (u64, &str) =
    (0x1_4186_D3A6, "b8????????e9????????b8????????e9????????b8????????e9????????bf05000000");
/// Takes the place of what is played at the tree: for kind 2, 1 and 0.
const FELLS: (u64, &str) = (
    0x1_4F7B_DCA6,
    "85d2743883ea01741c83fa01753bba????????4531c0e8????????c64370044883c4205bc3ba????????4531c0\
     e8????????c64370044883c4205bc3ba????????4531c0",
);
/// Adds to the time of the way how long they are there before the tree is cut.
const WAITS: (u64, &str) = (0x1_4188_786E, "488d8a????????4c3bc17d");
/// The square of how far from the tree they stop.
const STOPS: (u64, &str) = (0x1_4188_7452, "f30f58c8f30f1005????????0f2fc10f86");

/// Anno 117. Takes the event of the way, and in its place that of who only gathers.
const WALKS_117: (u64, &str) = (0x1_43D4_0902, "b8????????b9????????837f7802");
/// Takes the event at the tree: of kind 1, then of 2, 1 and 0 of the others.
const FELLS_117: (u64, &str) =
    (0x1_43D4_0B62, "ba????????eb??ba????????eb??ba????????eb??ba????????");
/// Adds to the time of the way how long they are there before the tree is cut.
const WAITS_117: (u64, &str) = (0x1_43D4_0979, "488d81????????483bd07d??4881fa");

/// What somebody plays: the numbers of the sequences on the way, and at a tree. Of several a model
/// plays the first that it has.
#[derive(Clone, Debug, PartialEq)]
pub struct Task {
    pub walks: Vec<i64>,
    pub works: Vec<i64>,
}

/// What they do at a tree: fell it, or gather what it has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Does {
    Fells,
    Gathers,
}

/// How they move.
#[derive(Clone, Debug, PartialEq)]
pub struct Plays {
    pub fells: Task,
    pub gathers: Task,
    /// So many thousandths of a second they are at the tree before it falls,
    pub waits: f64,
    /// and so far from it they stop, in tiles.
    pub stops: f64,
}

impl Plays {
    pub fn of(&self, does: Does) -> &Task {
        match does {
            Does::Fells => &self.fells,
            Does::Gathers => &self.gathers,
        }
    }
}

/// Who goes out from a building.
#[derive(Debug, Default)]
struct Who {
    fells: Vec<Look>,
    gathers: Vec<Look>,
    /// Anno 117: they tap resin.
    taps: bool,
}

/// Who goes out, by building.
#[derive(Debug, Default)]
pub struct Woodcutters {
    all: HashMap<i64, Who>,
    pub plays: Option<Plays>,
    /// How large the game draws them, against their models; None: NOT FOUND.
    pub size: Option<f64>,
    /// What of the game was not found.
    pub lost: Vec<String>,
}

fn plays(game: &Game, raw: &[u8]) -> Result<Plays, String> {
    match game.which {
        Which::Anno1800 => plays_1800(game, raw),
        Which::Anno117 => plays_117(game, raw),
    }
}

fn plays_117(game: &Game, raw: &[u8]) -> Result<Plays, String> {
    let program = Program::open(&game.exe())?;
    let found = || {
        let walks = written(&program, WALKS_117.0, WALKS_117.1, [1, 6])?;
        let works = written(&program, FELLS_117.0, FELLS_117.1, [15, 8])?;
        let [waits] = written(&program, WAITS_117.0, WAITS_117.1, [3])?;
        let ([a, b], [c, d]) = (walks, works);
        Some(([a, b, c, d].map(i32::from_le_bytes), i32::from_le_bytes(waits)))
    };
    let (events, waits) = found().ok_or("NOT FOUND: what a woodcutter plays")?;
    let properties = game.bytes(catalogue::sources(game.which).properties)?;
    let events = events.map(i64::from);
    let shown = opens_117::shown(game, raw, &String::from_utf8_lossy(&properties), events)?;
    let [walks, goes, fells, gathers] = shown;
    let (fells, gathers) = (Task { walks, works: fells }, Task { walks: goes, works: gathers });
    Ok(Plays { fells, gathers, waits: f64::from(waits), stops: 0.0 })
}

fn plays_1800(game: &Game, raw: &[u8]) -> Result<Plays, String> {
    let program = Program::open(&game.exe())?;
    let found = || {
        let [walks] = written(&program, WALKS.0, WALKS.1, [9])?;
        let [goes] = written(&program, WALKS_GATHERING.0, WALKS_GATHERING.1, [11])?;
        let [gathers, fells] = written(&program, FELLS.0, FELLS.1, [15, 38])?;
        let [waits] = written(&program, WAITS.0, WAITS.1, [3])?;
        let [stops] = loads(&program, STOPS.0, STOPS.1, [12])?;
        Some((
            [walks, goes, fells, gathers].map(u32::from_le_bytes),
            f64::from(i32::from_le_bytes(waits)),
            stops.sqrt(),
        ))
    };
    let (places, waits, stops) = found().ok_or("NOT FOUND: what a woodcutter plays")?;
    let found = states_1800::numbers(places, game, &catalogue::sequence_ids(raw))?;
    let [walks, goes, fells, gathers] = found.map(|own| vec![own]);
    let (fells, gathers) = (Task { walks, works: fells }, Task { walks: goes, works: gathers });
    Ok(Plays { fells, gathers, waits, stops })
}

impl Woodcutters {
    /// Err: what of the game was not readable.
    pub fn read(game: &Game) -> Result<Self, String> {
        let from = catalogue::sources(game.which).assets;
        let raw = game.bytes(from)?;
        let wanted = Wanted::new(b"", b"<WoodcutterConfig>").ok_or("no tags")?;
        let all = assets::entries(&raw, &wanted, Reading::Bytes);
        let all = all.ok_or_else(|| format!("{from}: not readable"))?;
        let reader = Reader::new(game, &raw, &all)?;
        let usual = usual_unit(game);
        let mut found: HashMap<i64, Who> = HashMap::new();
        let of = |class: Option<i64>| {
            let class = class.filter(|own| *own != 0).and_then(|own| reader.entry(own));
            class.map(|own| looks(&own, usual, &reader, game)).unwrap_or_default()
        };
        for region in regions(&raw, &all, &reader) {
            let Some(described) = region.linked("region/feedbackdescription") else { continue };
            for own in described.items(LIST) {
                let number = |name: &str| own.get(name)?.trim().parse::<i64>().ok();
                let Some(building) = number("building") else { continue };
                let kind = own.get("woodworkertype").map_or("", String::as_str);
                let gathers = match game.which {
                    Which::Anno1800 => "fruitcollectorfeedbackclass",
                    Which::Anno117 => "woodcutterfeedbackclass",
                };
                // A building of several regions has those of the first.
                found.entry(building).or_insert_with(|| Who {
                    fells: of(number("woodcutterfeedbackclass")),
                    gathers: of(number(gathers)),
                    taps: kind.trim().eq_ignore_ascii_case("resinworker"),
                });
            }
        }
        let (plays, size) = (plays(game, &raw), street_units::size(game.which, &raw));
        let small = size.is_none().then(|| "NOT FOUND: how large the game draws them".to_owned());
        let lost = plays.as_ref().err().cloned().into_iter().chain(small).collect();
        Ok(Self { all: found, plays: plays.ok(), size, lost })
    }

    /// Who goes out from that *building* for it; empty: nobody. Err: somebody whom the game's data do
    /// not show.
    pub fn of(&self, building: i64, does: Does) -> Result<&[Look], String> {
        let Some(own) = self.all.get(&building) else { return Ok(&[]) };
        match does {
            _ if own.taps => Err("who taps resin: the game names nothing that they play".into()),
            Does::Fells => Ok(&own.fells),
            Does::Gathers => Ok(&own.gathers),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cfg::Node;
    use crate::sequence::Sequences;

    #[test]
    #[ignore = "needs the installed games: ANNO_GAMES"]
    fn the_huts_have_their_woodcutters() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let own = Woodcutters::read(&game).unwrap();
            println!("CUTS {:?} {:?} {:?} {:?}", game.which, own.plays, own.size, own.lost);
            let mut all: Vec<_> = own.all.iter().collect();
            all.sort_by_key(|own| own.0);
            for (building, who) in &all {
                println!("  {building}: {who:?}");
                assert!(!who.fells.is_empty());
            }
            let gather = all.iter().filter(|own| !own.1.gathers.is_empty()).count();
            let taps = all.iter().filter(|own| own.1.taps).count();
            let hut = if game.which == Which::Anno1800 { 1010266 } else { 2878 };
            assert!(!own.of(hut, Does::Fells).unwrap().is_empty());
            assert_eq!(own.of(1, Does::Fells), Ok(&[][..]));
            let plays = own.plays.as_ref().unwrap();
            if game.which == Which::Anno1800 {
                let is = |walks, works| Task { walks: vec![walks], works: vec![works] };
                assert_eq!((&plays.fells, &plays.gathers), (&is(2000, 3000), &is(2001, 3002)));
                // Four tree planters and the palm oil of South America, counted in assets.xml.
                assert_eq!((gather, taps), (5, 0));
                assert!(plays.waits == 5000.0 && (plays.stops - 0.15).abs() < 1e-6);
            } else {
                assert!((plays.waits, plays.stops) == (15000.0, 0.0));
                let has = |own: &Task, walks, works| {
                    own.walks.contains(&walks) && own.works.contains(&works)
                };
                assert!(has(&plays.fells, 100_694_785, 251_735_041));
                assert!(has(&plays.gathers, 100_694_785, 251_690_497));
                assert_eq!((gather, taps), (9, 2));
            }
            let tasks = all.iter().flat_map(|own| {
                let fells = own.1.fells.iter().map(|own| (own, &plays.fells));
                fells.chain(own.1.gathers.iter().map(|own| (own, &plays.gathers)))
            });
            for (look, task) in tasks {
                let text = game.bytes(&game.loaded_cfg(&look.file)).unwrap();
                let has = Sequences::read(&Node::read(&String::from_utf8_lossy(&text))).all;
                let which = |wanted: &[i64]| {
                    let found = wanted.iter().filter(|id| has.iter().any(|own| own.id == **id));
                    found.copied().collect::<Vec<_>>()
                };
                let (walks, works) = (which(&task.walks), which(&task.works));
                assert!(!walks.is_empty() && !works.is_empty(), "{}", look.file);
                let speed = has.iter().find(|own| Some(&own.id) == walks.first());
                let speed = speed.map(|own| own.speed);
                println!("  {}: walks {walks:?} at {speed:?}, works {works:?}", look.file);
            }
        }
    }
}
