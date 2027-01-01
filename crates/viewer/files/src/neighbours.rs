//! The buildings of the game that come nearest to one that a modder made: whom it should stand
//! beside, and with whom it is compared. This is the viewer's own, and no rule of a game.
//!
//! What a building is made of says most: files that few buildings name speak louder than those that
//! all name (a file counts ln(all / those that name it)). Two are as near as the share of what they
//! have in common is of all that both name, times the smaller of their grounds through the larger.
//!
//! What the author calls it counts, too: the words in the names of its file and its folder are
//! weighed like files, and what they have in common is added. One that stands on land is compared
//! only with such, and one at the water (a quay or a part of the water in its .ifo) with those.
//!
//! Only the same kind and region are compared. An object that the game's list knows (`Catalogue`)
//! has both; for a loose one the nearest `VOTES` vote, each as strongly as the square of how near it is:
//! the one that is the same building says more than eight that are only cooks as well.
use std::collections::{HashMap, HashSet};
use std::hash::Hash;

use crate::catalogue::{Catalogue, Rank, Thing};
use crate::cores::shared;
use crate::extract::{Said, said};
use crate::footprints::Ground;
use crate::game::Game;
use crate::markers::Markers;
use crate::modules::Owners;

/// So many of the nearest say what a loose object is.
const VOTES: usize = 12;
/// So much nearer is a building that lays a module or a field that this one lays, too.
const SAME_FIELDS: f64 = 2.0;
/// The outlines of an .ifo that only a building at the water has.
const AT_WATER: [&str; 3] = ["QuayArea", "InvisibleQuayArea", "WaterBlocker"];

#[derive(Clone, Debug, PartialEq)]
pub struct Near {
    pub cfg: String,
    pub name: String,
    pub guid: i64,
    /// Its regions, its kind, its ground, and what it has in common; also when the kind is only
    /// guessed, because the object is in no list of the game.
    pub why: String,
    /// No list of the game has the object: its kind and region are those of what is most like it.
    pub is_guess: bool,
}

/// How many tiles it is wide and deep, and how many it takes.
fn ground(cfg: &str, game: &Game) -> Option<([usize; 2], usize)> {
    let own = Ground::read(cfg, game)?;
    let long = |at: usize| {
        let all = || own.tiles.iter().map(|own| own[at]);
        let ends = all().fold(f64::MIN, f64::max) - all().fold(f64::MAX, f64::min);
        ends.round() as usize + 1
    };
    (!own.tiles.is_empty()).then(|| ([long(0), long(1)], own.tiles.len()))
}

/// Whether it stands at the water.
fn is_at_water(cfg: &str, game: &Game) -> bool {
    Markers::read(cfg, game).outlines.iter().any(|own| AT_WATER.contains(&own.0))
}

/// The words in the names of the file and of its folder, without numbers and single letters.
fn words(cfg: &str) -> HashSet<String> {
    let own = cfg.strip_suffix(".cfg").unwrap_or(cfg).to_lowercase();
    let last = own.rsplit('/').take(2).flat_map(|own| own.split(|own: char| !own.is_alphabetic()));
    last.filter(|own| own.chars().count() > 1).map(String::from).collect()
}

fn folder(cfg: &str) -> &str {
    cfg.rsplit_once('/').map_or("", |own| own.0)
}

/// How often each is there.
fn counted<T: Hash + Eq>(all: impl Iterator<Item = T>) -> HashMap<T, u32> {
    let mut found = HashMap::new();
    all.for_each(|own| *found.entry(own).or_default() += 1);
    found
}

struct One<'a> {
    thing: &'a Thing,
    cfg: String,
    regions: Vec<String>,
    sides: [usize; 2],
    tiles: usize,
    files: HashSet<u32>,
    words: HashSet<String>,
    is_at_water: bool,
}

/// How much two have in common of all that both name, and how many files that are.
fn common<T: Ord + Hash>(
    own: &HashSet<T>,
    other: &HashSet<T>,
    loud: &dyn Fn(&T) -> f64,
) -> (f64, usize) {
    // In an order of their own, so that the sum is the same each time.
    let sum = |all: &mut dyn Iterator<Item = &T>| {
        let mut all: Vec<&T> = all.collect();
        all.sort_unstable();
        (all.iter().map(|own| loud(own)).sum::<f64>(), all.len())
    };
    let (shared, count) = sum(&mut own.intersection(other));
    let (all, _) = sum(&mut own.union(other));
    (if all > 0.0 { shared / all } else { 0.0 }, count)
}

/// What most of *votes* say, each with its weight; of equal ones the first by name.
fn most<'a>(votes: impl Iterator<Item = (&'a str, f64)>) -> Option<&'a str> {
    let mut all: HashMap<&str, f64> = HashMap::new();
    votes.for_each(|(own, weight)| *all.entry(own).or_default() += weight);
    let mut all: Vec<_> = all.into_iter().collect();
    all.sort_by(|one, other| other.1.total_cmp(&one.1).then(one.0.cmp(other.0)));
    all.first().map(|own| own.0)
}

/// The *many* buildings of the *game* nearest to the object *cfg*, the nearest first; never one of
/// an open mod, and one of each folder, as looks of one building stand side by side there.
/// *regions*: those of an asset; *owners*: what each building lays around it. Err: why there is nothing to compare it with.
pub fn neighbours(
    game: &Game,
    catalogue: &Catalogue,
    regions: &dyn Fn(i64) -> Vec<String>,
    owners: Option<&Owners>,
    (cfg, many): (&str, usize),
) -> Result<Vec<Near>, String> {
    let mut town = Town::new((game, catalogue), None, regions);
    town.owners = owners;
    let mut all = town.among(cfg, usize::MAX, true)?;
    let mut folders = HashSet::new();
    all.retain(|own| folders.insert(folder(&own.cfg).to_owned()));
    all.truncate(many);
    Ok(all)
}

fn regions_of(thing: &Thing, regions: &dyn Fn(i64) -> Vec<String>) -> Vec<String> {
    let mut all: Vec<String> = thing.guids.iter().flat_map(|own| regions(*own)).collect();
    all.sort();
    all.dedup();
    all
}

/// All buildings of the game, read once for many questions.
pub struct Town<'a> {
    game: &'a Game,
    catalogue: &'a Catalogue,
    regions: &'a dyn Fn(i64) -> Vec<String>,
    owners: Option<&'a Owners>,
    /// The buildings are those of the game without the mods, also where a mod replaces one.
    is_bare: bool,
    web: Said,
    all: Vec<One<'a>>,
}

impl<'a> Town<'a> {
    /// *bare*: the same game without the mods that lie over *game*. With it the buildings that the mods
    /// replace are there as the game ships them; else they are left out.
    pub fn new(
        (game, catalogue): (&'a Game, &'a Catalogue),
        bare: Option<(&'a Game, &'a Catalogue)>,
        regions: &'a dyn Fn(i64) -> Vec<String>,
    ) -> Self {
        let of_mods: HashSet<&str> =
            game.mods().iter().flat_map(|own| &own.files).map(|own| own.name.as_str()).collect();
        let web: Said = said(game);
        let (theirs, listed) = bare.unwrap_or((game, catalogue));
        let things = listed.things.iter().filter(|own| own.rank != Rank::Other);
        let things: Vec<(&Thing, &String)> = things
            .filter_map(|own| Some((own, own.files.iter().find(|own| own.ends_with(".cfg"))?)))
            .filter(|own| bare.is_some() || !of_mods.contains(own.1.as_str()))
            .collect();
        let found = shared(things.len(), |at| {
            let cfg = things[at].1;
            Some((ground(cfg, theirs)?, web.reached(cfg), is_at_water(cfg, theirs)))
        });
        let all = things.iter().zip(found).filter_map(|((thing, cfg), found)| {
            let ((sides, tiles), files, is_at_water) = found?;
            let regions = regions_of(thing, regions);
            let words = words(cfg);
            let cfg = (*cfg).clone();
            Some(One { thing, cfg, regions, sides, tiles, files, words, is_at_water })
        });
        let all = all.collect();
        Self { game, catalogue, regions, owners: None, is_bare: bare.is_some(), web, all }
    }

    /// The *many* nearest to *cfg*; of every kind where not *is_same_kind*.
    pub fn among(&self, cfg: &str, many: usize, is_same_kind: bool) -> Result<Vec<Near>, String> {
        let (game, catalogue) = (self.game, self.catalogue);
        let replaced = self.is_bare && game.is_modded(cfg);
        let own_files = self.web.reached(cfg);
        let of = |thing: &Thing| regions_of(thing, self.regions);
        let all: Vec<&One> = self.all.iter().filter(|own| own.cfg != cfg || replaced).collect();
        if all.is_empty() {
            return Err("the game has no buildings to compare it with".into());
        }
        let users = counted(all.iter().flat_map(|own| own.files.iter().copied()));
        let callers = counted(all.iter().flat_map(|own| &own.words));
        let count = all.len() as f64;
        let rare = |many: Option<&u32>| (count / f64::from(many.copied().unwrap_or(1))).ln();
        let loud = |own: &u32| rare(users.get(own));
        let said = |own: &String| rare(callers.get(own));
        let (its, its_words, water) = (ground(cfg, game), words(cfg), is_at_water(cfg, game));
        let lays = |cfg: &str| {
            let own = self.owners.and_then(|own| own.of(cfg));
            own.map(|own| own.modules.iter().map(|own| own.guid).collect::<HashSet<i64>>())
        };
        let its_fields = lays(cfg).unwrap_or_default();
        let mut near: Vec<(f64, usize, &One)> = all
            .iter()
            // What has no ground, as a ship, is asked neither.
            .filter(|own| its.is_none() || own.is_at_water == water || own.cfg == cfg)
            .map(|own| {
                let own: &One = own;
                if own.cfg == cfg {
                    return (f64::INFINITY, own_files.len(), own);
                }
                let (shared, count) = common(&own_files, &own.files, &loud);
                let size = its
                    .map_or(1.0, |its| its.1.min(own.tiles) as f64 / its.1.max(own.tiles) as f64);
                let (called, _) = common(&its_words, &own.words, &said);
                let is_same = !its_fields.is_empty()
                    && lays(&own.cfg).is_some_and(|own| !own.is_disjoint(&its_fields));
                let fields = if is_same { SAME_FIELDS } else { 1.0 };
                ((shared * size + called) * fields, count, own)
            })
            .collect();
        near.sort_by(|one, other| other.0.total_cmp(&one.0).then(one.2.cfg.cmp(&other.2.cfg)));
        let known = catalogue.things.iter().find(|own| own.files.iter().any(|own| own == cfg));
        let known = known.filter(|own| own.rank != Rank::Other);
        let first = || near.iter().take(VOTES).filter(|own| own.0 > 0.0);
        let kind = known.map(|own| own.group.as_str());
        let kind =
            kind.or_else(|| most(first().map(|own| (own.2.thing.group.as_str(), own.0 * own.0))));
        let kind = kind.ok_or(
            "it is in no list of the game, and names nothing that a building of the game names",
        )?;
        let its_regions = known.map(of).filter(|own| !own.is_empty()).unwrap_or_else(|| {
            let same = first().filter(|own| own.2.thing.group == kind);
            let votes = same
                .flat_map(|own| own.2.regions.iter().map(|name| (name.as_str(), own.0 * own.0)));
            most(votes).map(String::from).into_iter().collect()
        });
        let is_there = |own: &One| {
            own.regions.is_empty() && its_regions.is_empty()
                || own.regions.iter().any(|own| its_regions.contains(own))
        };
        let fits = near
            .iter()
            .filter(|own| (!is_same_kind || own.2.thing.group == kind) && is_there(own.2));
        let guess = if known.is_some() { "" } else { "; the kind is guessed from such files" };
        let found: Vec<Near> = fits
            .take(many)
            .map(|(_, count, own)| Near {
                is_guess: known.is_none(),
                cfg: own.cfg.clone(),
                name: own.thing.name.clone(),
                guid: own.thing.guids.first().copied().unwrap_or_default(),
                why: format!(
                    "{}{}, {} x {} tiles, {}{guess}",
                    own.regions.iter().map(|own| format!("{own}, ")).collect::<String>(),
                    own.thing.group,
                    own.sides[0],
                    own.sides[1],
                    if own.cfg == cfg {
                        "the one that it replaces".into()
                    } else {
                        format!("{count} files in common")
                    },
                ),
            })
            .collect();
        if found.is_empty() {
            let place = its_regions.join(" and ");
            return Err(format!("the game has no other building of the kind {kind} in {place}"));
        }
        Ok(found)
    }
}

/// A file that several buildings share.
#[derive(Clone, Debug, PartialEq)]
pub struct Used {
    pub file: String,
    /// So many buildings of the region name it, themselves or through others.
    pub buildings: usize,
}

/// What the buildings of a game are made of, and who uses each file; read once, some seconds.
/// Nothing of an open mod is in it.
pub struct Kit {
    /// The name of each building, its .cfg and its regions.
    buildings: Vec<(String, String, Vec<String>)>,
    /// By file: the buildings by their places in `buildings`.
    users: HashMap<String, Vec<u32>>,
}

impl Kit {
    pub fn read(game: &Game, catalogue: &Catalogue, regions: &dyn Fn(i64) -> Vec<String>) -> Self {
        let of_mods: HashSet<&str> =
            game.mods().iter().flat_map(|own| &own.files).map(|own| own.name.as_str()).collect();
        let web = said(game);
        let mut buildings = Vec::new();
        for thing in catalogue.things.iter().filter(|own| own.rank != Rank::Other) {
            let cfg = thing.files.iter().find(|own| own.ends_with(".cfg"));
            // A ship has no ground, and is no building.
            let cfg = cfg.filter(|own| !of_mods.contains(own.as_str()));
            let Some(cfg) = cfg.filter(|own| ground(own, game).is_some()) else { continue };
            buildings.push((thing.name.clone(), cfg.clone(), regions_of(thing, regions)));
        }
        let files = web.files();
        let mut users: HashMap<String, Vec<u32>> = HashMap::new();
        for (at, (_, cfg, _)) in buildings.iter().enumerate() {
            for own in web.reached(cfg) {
                let file = files[own as usize];
                if !of_mods.contains(file) {
                    users.entry(file.to_owned()).or_default().push(at as u32);
                }
            }
        }
        Self { buildings, users }
    }

    /// The files that at least two buildings of that *region* share, the most used first. A building
    /// that says no region belongs to none.
    pub fn of(&self, region: &str) -> Vec<Used> {
        let is_there =
            |own: &&u32| self.buildings[**own as usize].2.iter().any(|own| own == region);
        let all = self.users.iter().map(|(file, users)| Used {
            file: file.clone(),
            buildings: users.iter().filter(is_there).count(),
        });
        let mut all: Vec<Used> = all.filter(|own| own.buildings > 1).collect();
        all.sort_by(|one, other| {
            other.buildings.cmp(&one.buildings).then_with(|| one.file.cmp(&other.file))
        });
        all
    }

    /// The buildings that name *file*, by name: that and their .cfg.
    pub fn users(&self, file: &str) -> Vec<(&str, &str)> {
        let file = file.to_lowercase();
        let all = self.users.get(&file).into_iter().flatten();
        let mut all: Vec<(&str, &str)> = all
            .map(|own| &self.buildings[*own as usize])
            .map(|own| (own.0.as_str(), own.1.as_str()))
            .collect();
        all.sort_unstable();
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::regions::Regions;

    #[test]
    fn its_name_says_words() {
        let own = words("data/large_winery/food_wine_01b.cfg");
        assert_eq!(own, ["large", "winery", "food", "wine"].map(String::from).into());
    }

    #[test]
    fn rare_files_speak_louder() {
        let loud = |own: &u32| if *own == 1 { 0.0 } else { 2.0 };
        let [one, other, third]: [HashSet<u32>; 3] =
            [[1, 2, 3].into(), [1, 2].into(), [1, 4].into()];
        assert_eq!(common(&one, &other, &loud), (0.5, 2));
        assert_eq!(common(&one, &third, &loud), (0.0, 1));
        assert_eq!(most([("b", 1.0), ("a", 0.5), ("a", 0.6)].into_iter()), Some("a"));
        assert_eq!(most([("b", 1.0), ("a", 1.0)].into_iter()), Some("a"));
        assert_eq!(most([].into_iter()), None);
    }

    #[test]
    fn a_kit_is_what_a_region_shares() {
        let one = |name: &str, region: &str| {
            (name.to_string(), format!("{name}.cfg"), vec![region.to_string()])
        };
        let buildings = vec![one("b", "Roman"), one("a", "Roman"), one("c", "Celtic")];
        let users = [("x.rdm", vec![0, 1, 2]), ("y.rdm", vec![0, 2]), ("w.dds", vec![0, 1])];
        let users = users.map(|own| (own.0.to_string(), own.1)).into();
        let kit = Kit { buildings, users };
        let own = kit.of("Roman");
        let own: Vec<_> = own.iter().map(|own| (own.file.as_str(), own.buildings)).collect();
        assert_eq!(own, [("w.dds", 2), ("x.rdm", 2)]);
        assert!(kit.of("Celtic").is_empty());
        assert_eq!(kit.users("Y.rdm"), [("b", "b.cfg"), ("c", "c.cfg")]);
        assert!(kit.users("z").is_empty());
    }

    #[test]
    #[ignore = "needs the games"]
    fn each_game_has_its_kits() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(std::path::Path::new(folder)).unwrap();
            let catalogue = Catalogue::read(&game).unwrap();
            let (regions, _) = Regions::open(&game).unwrap();
            let regions =
                |own: i64| regions.of(own).into_iter().map(String::from).collect::<Vec<_>>();
            let start = std::time::Instant::now();
            let kit = Kit::read(&game, &catalogue, &regions);
            println!("{} buildings, {} ms", kit.buildings.len(), start.elapsed().as_millis());
            let names: HashSet<&String> = kit.buildings.iter().flat_map(|own| &own.2).collect();
            let mut names: Vec<&String> = names.into_iter().collect();
            names.sort();
            for region in names {
                let own = kit.of(region);
                println!("  {region}: {} files", own.len());
                for own in own.iter().filter(|own| own.file.ends_with(".cfg")).take(3) {
                    let users = kit.users(&own.file);
                    assert!(users.len() >= own.buildings);
                    println!("    {} in {}, as {:?}", own.file, own.buildings, users[0].0);
                }
                assert!(!own.is_empty());
            }
        }
    }

    #[test]
    #[ignore = "needs the games, and a loose object in ANNO_LOOSE"]
    fn a_building_stands_among_its_kind() {
        let loose = std::env::var("ANNO_LOOSE").unwrap();
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let is_117 = folder.contains("117");
            let mut game = Game::open(std::path::Path::new(folder)).unwrap();
            let mut asked: Vec<String> = Vec::new();
            if is_117 {
                let (with, name) = crate::mods::opened(std::path::Path::new(&loose)).unwrap();
                game = Game::open_with(std::path::Path::new(folder), &[with]).unwrap();
                asked.push(name);
            }
            let catalogue = Catalogue::read(&game).unwrap();
            let (regions, _) = Regions::open(&game).unwrap();
            let regions =
                |own: i64| regions.of(own).into_iter().map(String::from).collect::<Vec<_>>();
            let built = catalogue.things.iter().filter(|own| own.rank == Rank::Built);
            let built: Vec<&Thing> = built.filter(|own| !own.files.is_empty()).collect();
            asked.extend([3, 5, 8].map(|part| built[built.len() * part / 10].files[0].clone()));
            for cfg in asked {
                let start = std::time::Instant::now();
                let owners = Owners::read(&game).unwrap();
                let found = neighbours(&game, &catalogue, &regions, Some(&owners), (&cfg, 6));
                println!("{cfg}, {} ms", start.elapsed().as_millis());
                match found {
                    Ok(all) => {
                        assert!(all.iter().all(|own| own.cfg != cfg && game.has(&own.cfg)));
                        all.iter().for_each(|own| println!("  {}: {}", own.name, own.why));
                    }
                    Err(why) => println!("  {why}"),
                }
            }
        }
    }
}
