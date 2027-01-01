//! The people, animals and carts that the .fc beside a .cfg puts on an object, and all that they do.
//!
//! The twin of app/feedback_spawn_1800.py and _117.py and of app/feedback_sources_1800.py and _117.py, which name the
//! code of the games: the spawner is 0x140ed4ab0 of Anno 1800 and 0x143c2d470 of Anno 117. Each game was traced on its
//! own; the order of events, the loops and the barriers came out alike.
mod assets;
mod cast;
mod dice;
mod document;
mod floor;
mod movement;
mod night;
mod numbers;
mod reach;
mod script;
mod steps;
mod timeline;
mod together;
mod track;
mod unit_ways;
mod unmet;
mod working_1800;

use std::cell::RefCell;
use std::collections::HashMap;

use assets::Assets;
pub use assets::{Event, SequenceNames, events};
pub(crate) use assets::{events_by_name, events_called, sequence_117};
use cast::{Cast, Table};
use dice::{Dice, Twister};
use document::{Config, Document, Dummy, Places};
use floor::Floor;
use movement::Planner;
pub use movement::{Kind, Piece};
pub use night::Night;
use numbers::Numbers;
pub use numbers::idle_event;
pub use reach::Reach;
use script::{Compiler, Player};
pub use steps::Step;
pub use timeline::{Clip, Timeline};
use track::Track;
pub use unit_ways::{Unit, UnitWays, stretched};
pub use unmet::unmet;

use crate::cfg::Place;
use crate::game::{Game, Which};

// HeightAdaptationMode (0x140cad270 of Anno 1800, 0x14339b8e0 of Anno 117). 0 keeps the height of the object.
const ON_GROUND: i64 = 1;
const ON_FLOOR: i64 = 2;
/// The ground or the dummy, whichever is higher.
const ABOVE_GROUND: i64 = 3;
/// On even ground the same as `ON_GROUND`.
const ON_GROUND_TOO: i64 = 4;
/// The bit of RenderFlags that turns the height modes off.
const PLAIN_HEIGHT: i64 = 1;

/// Somebody at an object.
#[derive(Clone, Debug)]
pub struct Actor {
    /// Which entry of the .fc puts it there, and the how-manieth of it.
    pub config: usize,
    pub index: usize,
    pub guid: i64,
    /// Its look; None: the asset has none.
    pub cfg: Option<String>,
    /// The dummy where it starts.
    pub dummy: String,
    /// It never stays at home (`People::night`).
    pub is_always_visible: bool,
    /// It starts at the height of the ground.
    pub is_on_ground: bool,
    /// Where it is put at first. `Timeline::place` has where it is later.
    pub place: Place,
    pub timeline: Timeline,
}

#[derive(Clone, Debug, Default)]
pub struct Found {
    pub actors: Vec<Actor>,
    /// Which entries put nobody there, and why.
    pub skipped: Vec<(usize, &'static str)>,
    /// What the object shows, a number for `People::state_name`, and what else its .fc has.
    pub state: i64,
    pub states: Vec<i64>,
    /// How many wait for ever at a barrier, and how many records jump when they begin again.
    pub waiting: usize,
    pub jumps: usize,
}

/// What a viewer wants of an object.
#[derive(Clone, Copy, Debug, Default)]
pub struct Asked {
    /// None: what the game would show.
    pub state: Option<i64>,
    /// The height of the ground, seen from the object.
    pub ground: f64,
}

/// The .fc beside *cfg*, or beside the file that it is a copy of.
fn beside(cfg: &str, game: &Game) -> Option<Vec<u8>> {
    let own = |cfg: &str| game.bytes(&format!("{}.fc", cfg.strip_suffix(".cfg")?)).ok();
    let source = || own(&format!("data/{}", cfg.strip_prefix("shared/")?));
    own(cfg).or_else(source)
}

/// The ways out of the doors of the object with this *cfg*, x and z: its marks `feedback_door`. Who
/// comes out of it does so at any of them (Anno 117 0x143d52250; Anno 1800 asks a building for the
/// same name at 0x141875d40); like all that walks it goes along its own +x.
pub fn doors(cfg: &str, game: &Game) -> Vec<[f64; 2]> {
    let raw = beside(&cfg.to_lowercase(), game).unwrap_or_default();
    let doors = document::marks(&raw, "feedback_door");
    doors.iter().map(|own| [own.yaw.cos(), own.yaw.sin()]).collect()
}

pub struct People {
    which: Which,
    numbers: Numbers,
    assets: Assets,
    twister: RefCell<Twister>,
    /// The generator as it was when an object drew first: it keeps its people from then on.
    starts: RefCell<HashMap<String, Twister>>,
    tables: RefCell<HashMap<String, Table>>,
}

impl People {
    /// *seed*: the games take the clock, seconds since 1970.
    pub fn read(game: &Game, seed: u32) -> Result<Self, String> {
        let numbers = Numbers::read(game)?;
        let assets = Assets::read(game, &numbers)?;
        if game.which == Which::Anno117 && assets.events.is_empty() {
            return Err("the sequence events: NOT FOUND".into());
        }
        let twister = Twister::new(seed, &numbers).ok_or("the exe has another random generator")?;
        let tables = RefCell::default();
        let (which, twister) = (game.which, RefCell::new(twister));
        Ok(Self { which, numbers, assets, twister, starts: RefCell::default(), tables })
    }

    /// As when the game is started again: every object gets other people.
    pub fn begin_again(&self, seed: u32) {
        if let Some(twister) = Twister::new(seed, &self.numbers) {
            *self.twister.borrow_mut() = twister;
            self.starts.borrow_mut().clear();
        }
    }

    fn document(&self, cfg: &str, game: &Game) -> Option<Document> {
        Document::read(&beside(cfg, game)?, game.which, &self.numbers.usual)
    }

    /// The sequence that the .fc of *cfg* orders the object itself to play in *state* (None: what the game would show),
    /// if it orders one. *has*: whether the .cfg has a sequence; an object leaves an order alone that it has not.
    ///
    /// The twin of `scripted_sequence` in app/sequence_models.py, which names the code of the games. The first loop runs
    /// once and the second for ever, so the last order of the two stays.
    pub fn orders(
        &self,
        cfg: &str,
        state: Option<i64>,
        game: &Game,
        has: impl Fn(i64) -> bool,
    ) -> Option<i64> {
        let cfg = cfg.to_lowercase();
        let document = self.document(&cfg, game)?;
        let state = state.unwrap_or_else(|| {
            self.assets.state(self.assets.of(&cfg), &document.states, &self.numbers)
        });
        let own = document.configs.iter().filter(|config| config.is_main_object);
        let loops = own.filter_map(|config| {
            config.definitions.get(usize::try_from(*config.loops.get(&state)?).ok()?)
        });
        let lasting = loops.flat_map(|loops| loops[..2].iter().flatten());
        lasting.flat_map(document::Loop::ordered).filter(|&sequence| has(sequence)).last()
    }

    /// The people of the object *cfg*; None: it has no .fc, or one that is damaged.
    pub fn on(&self, cfg: &str, asked: &Asked, game: &Game) -> Option<Found> {
        self.on_at(cfg, [0.0; 3], asked, game)
    }

    /// The same for the one of several that stands there. As in the games each of them draws its own people; those of
    /// one place stay the same.
    pub fn on_at(&self, cfg: &str, place: [f64; 3], asked: &Asked, game: &Game) -> Option<Found> {
        let cfg = cfg.to_lowercase();
        let document = self.document(&cfg, game)?;
        let guids = self.assets.of(&cfg);
        let state = asked
            .state
            .unwrap_or_else(|| self.assets.state(guids, &document.states, &self.numbers));
        let key = Self::key(&cfg, place);
        let mut source = self.source(&key);
        let mut found = self.plan(&cfg, &document, state, asked.ground, &mut source, game);
        if let Some(twister) = self.first_draws(key, source) {
            *self.twister.borrow_mut() = twister;
        }
        (found.state, found.states) = (state, self.states_of(&document));
        Some(found)
    }

    /// `Found::state` and `Found::states` of the object *cfg* without its people; nobody draws a number for it.
    pub fn states(&self, cfg: &str, state: Option<i64>, game: &Game) -> Option<(i64, Vec<i64>)> {
        let cfg = cfg.to_lowercase();
        let document = self.document(&cfg, game)?;
        let shown = || self.assets.state(self.assets.of(&cfg), &document.states, &self.numbers);
        Some((state.unwrap_or_else(shown), self.states_of(&document)))
    }

    /// The states that the loops of a .fc are for.
    fn states_of(&self, document: &Document) -> Vec<i64> {
        let mut states: Vec<i64> =
            document.configs.iter().flat_map(|own| own.loops.keys().copied()).collect();
        states.retain(|state| (0..self.assets.states.len() as i64).contains(state));
        states.sort_unstable();
        states.dedup();
        states
    }

    /// Anno 1800: whether the object *cfg* plays another sequence at work than at rest.
    pub fn changes_at_work(&self, cfg: &str) -> bool {
        self.which == Which::Anno1800
            && self.assets.changes_at_work(self.assets.of(&cfg.to_lowercase()))
    }

    /// Anno 117: the sequences that the object *cfg* plays at work and at rest, the usual one last;
    /// None: it does not change between the two. The .cfg may not have them all.
    pub fn at_work_117(&self, cfg: &str) -> Option<[Vec<i64>; 2]> {
        self.assets.at_work_117(self.assets.of(&cfg.to_lowercase()), &self.numbers)
    }

    /// What the game calls it.
    pub fn state_name(&self, state: i64) -> String {
        let own = usize::try_from(state).ok().and_then(|own| self.assets.states.get(own));
        own.cloned().unwrap_or_else(|| state.to_string())
    }

    /// When *actor* of the object *owner*, which is a part of the object *whole*, is out; None: always. *lot*: any
    /// number, always the same for the same person.
    pub fn night(&self, owner: &str, whole: &str, actor: &Actor, lot: u32) -> Option<Night> {
        let numbers = self.numbers.night.filter(|_| !actor.is_always_visible)?;
        // What stands inside of a building is no object of its own to the game.
        let guids = [owner, whole].map(|cfg| self.assets.of(&cfg.to_lowercase()).first().copied());
        self.assets.night(guids[0].or(guids[1]), actor.guid, lot, &numbers)
    }

    /// From how far *actor* is seen; None: from everywhere. *lot*: as for `night`.
    pub fn reach(&self, actor: &Actor, lot: u32) -> Option<Reach> {
        let own = (actor.guid, actor.is_always_visible);
        self.assets.reach(self.which, own, lot, self.numbers.reach.as_ref()?)
    }

    /// The same for an object under both of its names, in one place.
    fn key(cfg: &str, place: [f64; 3]) -> String {
        let own = cfg.strip_prefix("shared/").or_else(|| cfg.strip_prefix("data/")).unwrap_or(cfg);
        let [x, y, z] = place.map(|own| (own * 100.0).round() as i64);
        if [x, y, z] == [0; 3] { own.into() } else { format!("{own} {x} {y} {z}") }
    }

    fn source(&self, key: &str) -> Twister {
        self.starts.borrow().get(key).cloned().unwrap_or_else(|| self.twister.borrow().clone())
    }

    /// After an object has drawn for the first time, the others go on from there: the generator *after* it.
    fn first_draws(&self, key: String, after: Twister) -> Option<Twister> {
        let mut starts = self.starts.borrow_mut();
        if starts.contains_key(&key) {
            return None;
        }
        starts.insert(key, self.twister.borrow().clone());
        Some(after)
    }

    fn plan(
        &self,
        cfg: &str,
        document: &Document,
        state: i64,
        ground: f64,
        source: &mut Twister,
        game: &Game,
    ) -> Found {
        let mut found = Found::default();
        let numbers = &self.numbers;
        let cast = Cast { assets: &self.assets, numbers, game, owner: cfg, tables: &self.tables };
        let (dice, planner) = (Dice::new(source, numbers), Planner { numbers });
        let forced =
            if game.which == Which::Anno1800 { self.assets.forced(self.assets.of(cfg)) } else { 0 };
        let no_floor = numbers.own_117.as_ref().map(|own| own.no_floor);
        let text =
            document.places.has_mode(&[ON_FLOOR]).then(|| assets::beside(cfg, game)).flatten();
        let floor = text.and_then(|text| Floor::read(&text, no_floor));
        let grounded = document.places.changed(|dummy| standing(dummy, floor.as_ref(), ground));
        let mut tracks = Vec::new();
        for (number, config) in document.configs.iter().enumerate() {
            let is_actor = !config.is_main_object;
            if is_actor && dice.below(numbers.percent as usize) as i64 > config.create_chance {
                found.skipped.push((number, "not here this time (CreateChance)"));
                continue;
            }
            for index in 0..count(document, config, &dice) {
                if is_actor && !config.is_always_visible {
                    dice.share(); // both games draw here and refuse nobody
                }
                let chosen = choose(config, forced, &cast, &dice);
                let (guid, variation) = chosen.unwrap_or_default();
                let is_plain = config.render_flags & PLAIN_HEIGHT != 0;
                let places: &Places = if is_plain { &document.places } else { &grounded };
                let player =
                    Player { cast: &cast, guid, variation, scales_speed: config.scales_speed };
                let compiler = Compiler::new(places, player, &planner, &dice);
                let mut track =
                    Track::new(places, config, [number, index], state, compiler, numbers);
                if chosen.is_none() {
                    // Its barriers count all the same.
                    track.problem = Some("no actor to choose");
                }
                tracks.push((places, track));
            }
        }
        let (places, mut tracks): (Vec<&Places>, Vec<Track>) = tracks.into_iter().unzip();
        together::perform(&mut tracks, &dice);
        for (places, track) in places.into_iter().zip(tracks) {
            self.collect(track, places, &mut found);
        }
        found
    }

    fn collect(&self, track: Track, places: &Places, found: &mut Found) {
        let (config, index, track_config) = (track.number, track.index, track.config);
        let Some(guid) = track.compiler.player.guid.filter(|_| track.problem.is_none()) else {
            let is_own = track.config.is_main_object;
            let why = if is_own {
                "MainObject: the building animates itself"
            } else {
                track.problem.unwrap_or("")
            };
            return found.skipped.push((config, why));
        };
        let (variation, dummy) = (track.compiler.player.variation, track.dummy.clone());
        let (is_stuck, jumps) = (track.is_stuck, track.jumps);
        let timeline = track.timeline();
        if !timeline.is_ever_seen() {
            return found.skipped.push((config, "never shown in this state"));
        }
        found.waiting += usize::from(is_stuck);
        found.jumps += usize::from(jumps);
        found.actors.push(Actor {
            config,
            index,
            guid,
            cfg: self.assets.looks(guid).get(variation).cloned(),
            is_always_visible: track_config.is_always_visible,
            is_on_ground: places.dummies.get(&dummy).is_some_and(|dummy| dummy.on_ground),
            dummy,
            place: timeline.start(),
            timeline,
        });
    }
}

/// *dummy* at the height that its mode gives it on even ground.
fn standing(dummy: &Dummy, floor: Option<&Floor>, ground: f64) -> Dummy {
    let [x, y, z] = dummy.position;
    let (height, on_ground) = match dummy.height_mode {
        ABOVE_GROUND => (ground.max(y), ground > y),
        ON_GROUND | ON_GROUND_TOO => (ground + y, true),
        ON_FLOOR => {
            match floor.and_then(|floor| floor.height(x, z)).filter(|&inside| ground <= inside) {
                Some(inside) => (inside + y, false),
                None => (ground + y, true),
            }
        }
        _ => return dummy.clone(),
    };
    Dummy { position: [x, height, z], on_ground, ..dummy.clone() }
}

fn count(document: &Document, config: &Config, dice: &Dice) -> usize {
    if !config.multiply_by.is_empty() {
        return document.places.count(&config.multiply_by);
    }
    let least = config.actor_count.max(0);
    least as usize + dice.below((config.most_actors.max(least) - least + 1) as usize)
}

/// Asset and variation of an actor; no asset: the object itself. None: there is nobody to choose.
fn choose(config: &Config, forced: i64, cast: &Cast, dice: &Dice) -> Option<(Option<i64>, usize)> {
    if config.is_main_object {
        return Some((None, 0));
    }
    let (guid, variation) = if config.actors.is_empty() {
        return None;
    } else if forced != 0 && !config.ignores_forced {
        *config.actors.iter().find(|actor| actor.0 == forced)?
    } else {
        config.actors[dice.below(config.actors.len())]
    };
    let count = cast.assets.looks(guid).len();
    let own = usize::try_from(variation).ok().filter(|&own| own < count);
    Some((Some(guid), own.unwrap_or_else(|| if count > 1 { dice.below(count) } else { 0 })))
}

#[cfg(test)]
mod counted {
    use std::collections::BTreeMap;

    use super::*;
    use crate::catalogue;
    use crate::cfg::Node;
    use crate::inherited;
    use crate::ships::down;

    /// Anno 117: which files belong to what produces, and what they play at work and at rest.
    #[test]
    #[ignore = "reads the installed games of ANNO_GAMES"]
    fn what_changes_at_work() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let people = People::read(&game, 1).unwrap();
            let (mut many, mut both, mut when) = (0, 0, None);
            for cfg in game.names().filter(|own| own.ends_with(".cfg")) {
                let Some(own) = people.at_work_117(cfg) else { continue };
                many += 1;
                let Ok(text) = game.bytes(cfg) else { continue };
                let root = Node::read(&String::from_utf8_lossy(&text));
                let all = crate::sequence::Sequences::read(&root).all;
                let has = |ids: &[i64]| all.iter().any(|one| ids.contains(&one.id));
                both += usize::from(has(&own[0]) && has(&own[1]));
                when = Some(own);
            }
            println!("CHANGE {:?}: {many} files, {both} have both, {when:?}", game.which);
            assert_eq!(both > 50, game.which == Which::Anno117);
            let [works, rests] = when.unwrap_or_default();
            assert!(works.iter().all(|own| !rests.contains(own)));
        }
    }

    /// How many objects that should have people show nobody, and why: those with a .fc, and those whose asset says
    /// something about people (`FeedbackController`).
    #[test]
    #[ignore = "reads the installed games of ANNO_GAMES"]
    fn who_shows_nobody() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let people = People::read(&game, 1).unwrap();
            let text = game.bytes(catalogue::sources(game.which).assets).unwrap();
            let mut assets = inherited::Assets::read(&text, b"<FeedbackController").unwrap();
            let (mut said, mut without) = (0, 0);
            let mut files: Vec<String> = Vec::new();
            for line in assets.with_tag() {
                let says = |own: &Node| {
                    let own = down(own, &["values", "feedbackcontroller"]);
                    own.into_iter().filter(|own| !own.children.is_empty()).map(|_| ()).collect()
                };
                if assets.first(&line, says).is_empty() {
                    continue;
                }
                let shown = |own: &Node| {
                    let mut found = Vec::new();
                    catalogue::files(own, &game, &mut found);
                    found
                };
                files.extend(assets.first(&line, shown).into_iter().next());
            }
            files.sort_unstable();
            files.dedup();
            for file in &files {
                said += 1;
                without += usize::from(beside(file, &game).is_none());
            }
            println!(
                "{:?}: {said} objects whose asset says something, {without} of them have no .fc",
                game.which
            );
            let own = game.names().filter(|own| own.starts_with("data/") && own.ends_with(".fc"));
            let own =
                own.map(|own| format!("{}cfg", &own[..own.len() - 2])).filter(|own| game.has(own));
            // The dice go on from one to the next.
            let mut own: Vec<String> = own.collect();
            own.sort_unstable();
            let (mut all, mut shown, mut later, mut damaged) = (0, 0, 0, 0);
            let mut why: BTreeMap<String, (usize, String)> = BTreeMap::new();
            for cfg in own {
                let Some(found) = people.on(&cfg, &Asked::default(), &game) else {
                    damaged += 1;
                    continue;
                };
                all += 1;
                if found.actors.iter().any(|own| own.cfg.is_some()) {
                    shown += 1;
                    continue;
                }
                let asked = |&state: &i64| {
                    people.on(&cfg, &Asked { state: Some(state), ground: 0.0 }, &game)
                };
                let elsewhere =
                    found.states.iter().filter_map(asked).any(|own| !own.actors.is_empty());
                later += usize::from(elsewhere);
                let configs = people
                    .document(&cfg, &game)
                    .map_or(0, |own| own.configs.iter().filter(|own| !own.is_main_object).count());
                let mut reasons: Vec<&str> = found.skipped.iter().map(|own| own.1).collect();
                reasons.sort_unstable();
                reasons.dedup();
                let reason = match (configs, elsewhere) {
                    (0, _) => "its .fc puts nobody there".to_owned(),
                    (_, true) => "somebody in another state".to_owned(),
                    _ => format!("NOBODY: {}", reasons.join("; ")),
                };
                let own = why.entry(reason).or_insert((0, cfg.clone()));
                own.0 += 1;
            }
            println!(
                "{:?}: {all} with a .fc, {shown} show somebody, {later} only in another state",
                game.which
            );
            println!("{:?}: {damaged} .fc cannot be read", game.which);
            why.iter().for_each(|(why, (many, cfg))| println!("NOBODY {many}: {why}, e.g. {cfg}"));
            assert!(shown > 0);
        }
    }
}
