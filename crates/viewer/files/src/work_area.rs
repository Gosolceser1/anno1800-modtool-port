//! The ground that a building works on: a woodcutter its trees, a beekeeper the meadow. Which
//! tiles lie in it, how much of it has to be free, and which trees the game puts there. Both games,
//! each by its own assets.xml and its own exe.
//!
//! The asset says it in `FreeAreaProductivity`: `InfluenceRadius`, `FreeAreaType`, and how much
//! is needed: a share in Anno 1800 (`NeededAreaPercent`), tiles in Anno 117 (`NeededArea`).
//! The trees stand with the region (`Region/Trees/<FreeAreaType>`: `GUID`, `PlantPercent`, `Prio`),
//! and a building names its regions (`Building/AssociatedRegions`). In Anno 1800 the list of trees
//! that a player may paint himself names the same assets (`ConstructionCategory` 502338, 502339,
//! 134880, 134879).
//!
//! Which tiles (read in both exes 2026-12-28), r being the whole part of the radius, never above
//! the largest nor below the least that the exe has: a tile whose middle is (x, z) from the middle
//! of the building lies in it
//! - in Anno 1800 (0x140d5ca40, the middle of the tile at 0x140d5d150) if x*x + z*z <= r*r;
//! - in Anno 117 (0x142d00f40) if x*x + z*z < r*r. A tile outside has a quarter in it, the triangle
//!   at one of its sides, if the tile past that side is inside and so is one past a side beside
//!   that one: it takes the steps off the rim.
//!
//! The middle of a building lies on a corner of four tiles, on the middle of a side or on that of a
//! tile, by how many tiles it covers; so x and z are whole or whole and a half.
//!
//! Left to the game, because the ground says it: a tile counts only if it is on the same island
//! and of the right kind of ground. How trees are planted: `planted`; how they grow and are felled:
//! `felling_1800`, `felling_117`. What the free tiles are worth: `Areas::counted`.
use std::collections::{HashMap, HashSet};

use crate::catalogue::sources;
use crate::cfg::{Node, resolved};
use crate::felling_117::Felling;
use crate::game::{Game, Which};
use crate::inherited::{Assets, defaults};
use crate::markers::{BUILDS, Markers};
use crate::modules::{Part, name};
use crate::operands::{loads, written};
use crate::program::Program;
use crate::ships::down;

const AREA: &str = "freeareaproductivity";
const REGION: &str = "region";
const TAGS: &[u8] = b"<FreeAreaProductivity>\n<FreeAreaProductivity />\n<Trees>\n\
    <CountsAsMeadowForBeehives>";
/// The sides of a tile in the order of its quarters (0x142d01170 in Anno 117): x and z.
const SIDES: [[i32; 2]; 4] = [[1, 0], [0, 1], [-1, 0], [0, -1]];

/// How much of the area has to be free for all that the building can make.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Needed {
    /// Anno 1800.
    Percent(f64),
    /// Anno 117.
    Tiles(f64),
}

/// What a region has for such an area.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Trees {
    /// As `AssociatedRegions` names it.
    pub region: String,
    /// None: the region names no trees for it, as for the meadows of Anno 117.
    pub guid: Option<i64>,
    pub name: String,
    /// `PlantPercent`: None if the region does not say it.
    pub percent: Option<f64>,
    /// `Prio`: of two areas of different kinds that share a tile, the higher one takes it.
    pub prio: f64,
    /// The objects of that asset, in its order; some stand there more than once.
    pub objects: Vec<String>,
    /// Anno 117: `Tree/GrowTime` of that asset, in thousandths of a second, and `Tree/StartScale`.
    pub grows: Option<[f64; 2]>,
    /// Anno 117: the looks of what is left when one of them is felled.
    pub stumps: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    pub guid: i64,
    pub name: String,
    pub files: Vec<String>,
    /// As the asset says it, in tiles.
    pub radius: f64,
    /// `FreeAreaType`, as it stands there.
    pub kind: String,
    /// None: not said.
    pub needed: Option<Needed>,
    /// `MinProductivityFactor`: what is left without any free tile. No asset of the games names it;
    /// both exes then have 0 (0x142247187, 0x14292f189).
    pub least: f64,
    pub cuts: bool,
    /// Whether somebody goes to its trees to gather what they have, and leaves them: it cuts none,
    /// and in Anno 1800 the asset says that it is shown (`ShowCollectFeedback`, 0x140d613f0).
    pub gathers: bool,
    /// Anno 1800: whether it plants anew. None: the game has no such word.
    pub plants: Option<bool>,
    /// Anno 1800: who works there. None: nobody does, or the asset does not say it.
    pub works: Option<Works>,
    /// Anno 117: how long one production takes (`FactoryBase/CycleTime`), in thousandths of a second.
    pub cycle: Option<f64>,
    /// One for each region the building is for, as far as that has something for this kind.
    pub trees: Vec<Trees>,
}

/// Who fells the trees of an area and plants new ones, as the asset says it. Times in thousandths of a second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Works {
    /// `GrowingTime`.
    pub growing: f64,
    /// `WorkerPause`.
    pub pause: f64,
    /// `MaxWorkerAmount`: so many are at work at 100 % (0x140d5f3c0).
    pub workers: usize,
}

/// A tile, or a part of it, in the area.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tile {
    /// From the middle of the building: x and z.
    pub middle: [f64; 2],
    /// Its quarters at +x, +z, -x and -z.
    pub quarters: [bool; 4],
}

/// Another building that works on the ground beside it.
#[derive(Clone, Debug, PartialEq)]
pub struct Near {
    /// Its middle from that of the building that is asked for: x and z.
    pub middle: [f64; 2],
    /// Its number in `Areas::all`.
    pub area: usize,
}

/// How much of an area is free, and what the building makes of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Counted {
    /// In tiles; one that others use too counts in part.
    pub free: f64,
    /// All tiles of the area, also those that the building itself stands on.
    pub all: f64,
    /// So many tiles make it work at 1.
    pub needed: f64,
    /// 1: 100 %.
    pub productivity: f64,
}

/// The numbers of the exe.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Rule {
    which: Which,
    most: i32,
    least: i32,
    half: f64,
    /// Anno 117: more free tiles than so many hundredths of the radius times itself do not count.
    cap: Option<i32>,
}

impl Rule {
    /// None: not found in the exe.
    fn read(game: &Game) -> Option<Self> {
        let program = Program::open(&game.exe()).ok()?;
        // Takes the radius, and the largest one if that is smaller; the least one likewise; where
        // the middle of a tile lies.
        let (most, least, half) = match game.which {
            Which::Anno1800 => (
                (0x1_40D5_CA20, "f30f2c4810b8????????3bc80f4cc14883c428c3", 6),
                (0x1_40D5_D00F, "bb????????443be3410f4fdc895dac33f6", 1),
                (0x1_40D5_D11A, "f3440f100d????????4c8b6424380f1f8400", 9),
            ),
            Which::Anno117 => (
                (0x1_4372_8257, "c5fa2cc8b8????????3bc80f4cc1488b5c2430", 5),
                (0x1_4372_9257, "bb????????3bfb0f4fdf8bc30fafc3", 1),
                (0x1_42D0_1080, "c4413057c9c57a1015????????8b742460", 13),
            ),
        };
        let whole = |(address, code, at)| {
            let [own] = written(&program, address, code, [at])?;
            Some(i32::from_le_bytes(own)).filter(|own| *own > 0)
        };
        let [half] = loads(&program, half.0, half.1, [half.2])?;
        let cap = match game.which {
            Which::Anno1800 => None,
            Which::Anno117 => {
                Some(whole((0x1_4372_995F, "694dfc????????b81f85eb51f7e9448bfa41c1ff05", 3))?)
            }
        };
        Some(Self { which: game.which, most: whole(most)?, least: whole(least)?, half, cap })
    }

    /// The radius in tiles, as the game cuts it: towards 0.
    fn radius(&self, own: f64) -> i32 {
        (own as i32).min(self.most).max(self.least)
    }

    /// Anno 1800 (0x140d5de48 to 0x140d5df31): with S the free tiles, each worth 1 / (1 + others of
    /// its kind that use it), N all tiles of the circle and needed% the `NeededAreaPercent`:
    /// area% = S * 100 / N; 1 if area% >= needed%, else least + (1 - least) * area% / needed%.
    ///
    /// Anno 117 (0x14372995f to 0x143729b6e): with W the same sum over the quarters,
    /// usable = the smaller of int(W) / 4 and radius * radius * cap / 100, both cut to whole tiles;
    /// 1 if usable >= needed, else least + (1 - least) * usable / needed.
    ///
    /// *worth*: of each quarter that is free, in Anno 1800 of each tile.
    fn counted(&self, area: &Area, tiles: &[Tile], worth: f64) -> Option<Counted> {
        let (free, all, needed) = match area.needed? {
            Needed::Percent(percent) => {
                let all = tiles.len() as f64;
                (worth, all, percent * all / 100.0)
            }
            Needed::Tiles(needed) => {
                let quarters = tiles.iter().flat_map(|own| own.quarters).filter(|own| *own);
                let radius = self.radius(area.radius);
                let most = f64::from(radius * radius * self.cap? / 100);
                ((worth / 4.0).trunc().min(most), quarters.count() as f64 / 4.0, needed)
            }
        };
        let part = if free >= needed { 1.0 } else { free / needed };
        let productivity = area.least + (1.0 - area.least) * part;
        Some(Counted { free, all, needed, productivity })
    }

    fn tiles(&self, radius: f64, is_whole: [bool; 2]) -> Vec<Tile> {
        let radius = self.radius(radius);
        let past = is_whole.map(|own| if own { self.half } else { 0.0 });
        let middle = |x: i32, z: i32| [f64::from(x) + past[0], f64::from(z) + past[1]];
        let square = f64::from(radius * radius);
        let is_in = |x: i32, z: i32| {
            let [x, z] = middle(x, z);
            let own = x * x + z * z;
            if self.which == Which::Anno1800 { own <= square } else { own < square }
        };
        let quarters = |x: i32, z: i32| {
            if is_in(x, z) {
                return [true; 4];
            }
            if self.which == Which::Anno1800 {
                return [false; 4];
            }
            let past = SIDES.map(|[along, up]| is_in(x + along, z + up));
            std::array::from_fn(|own| past[own] && (past[(own + 1) % 4] || past[(own + 3) % 4]))
        };
        let all = (-radius..=radius).flat_map(|x| (-radius..=radius).map(move |z| (x, z)));
        let tiles = all.map(|(x, z)| Tile { middle: middle(x, z), quarters: quarters(x, z) });
        tiles.filter(|own| own.quarters.contains(&true)).collect()
    }
}

/// Whether the middle of a building lies on a line between tiles, along x and along z: its ground
/// (`BuildBlocker`) covers whole tiles, so the line is where its corners are a whole number away.
/// None: it has no ground, or one whose corners are neither whole nor half a tile away.
pub fn is_whole(markers: &Markers) -> Option<[bool; 2]> {
    let corners: Vec<[f64; 2]> = markers.of_kind(BUILDS).flatten().copied().collect();
    let along = |axis: usize| {
        let mut twice = corners.iter().map(|own| own[axis] * 2.0);
        let first = twice.next().filter(|own| own.fract() == 0.0)?;
        twice.all(|own| (own - first) % 2.0 == 0.0).then_some(first % 2.0 == 0.0)
    };
    Some([along(0)?, along(1)?])
}

/// Anno 1800: where its grid of tiles begins for the ground of a piece, x and z, and how many tiles
/// it asks for along each. The corners stay as they are; only the beginning goes down to the next
/// half of a tile: floor(least * 2) / 2, and the number is ceil(most - beginning) (0x141fbde5d to
/// 0x141fbdeb1, called for the `BuildBlocker` of each .ifo at 0x140caabdd; read 2026-12-29). Found
/// again by the text "BuildBlocker" in its caller. None: no ground.
pub(crate) fn grid_1800(markers: &Markers) -> Option<[(f64, i64); 2]> {
    let mut ends = [[f64::INFINITY, f64::NEG_INFINITY]; 2];
    for own in markers.of_kind(BUILDS) {
        let its = [0, 1].map(|axis| {
            let all = own.iter().map(|own| own[axis]);
            [all.clone().fold(f64::INFINITY, f64::min), all.fold(f64::NEG_INFINITY, f64::max)]
        });
        // One without any extent is left out.
        if its.iter().all(|[least, most]| least < most) {
            for (all, own) in ends.iter_mut().zip(its) {
                *all = [all[0].min(own[0]), all[1].max(own[1])];
            }
        }
    }
    let begun = ends.map(|[least, most]| {
        let from = (least * 2.0).floor() / 2.0;
        (from, (most - from).ceil() as i64)
    });
    ends.iter().all(|[least, most]| least < most).then_some(begun)
}

/// `is_whole` as each game has it: Anno 1800 takes ground on no grid, too (`grid_1800`). How Anno
/// 117 does is not read: there it is None.
pub fn on_lines(markers: &Markers, which: Which) -> Option<[bool; 2]> {
    match which {
        Which::Anno1800 => Some(grid_1800(markers)?.map(|own| own.0.fract() == 0.0)),
        Which::Anno117 => is_whole(markers),
    }
}

/// All buildings of a game that have such an area.
#[derive(Clone, Debug)]
pub struct Areas {
    pub all: Vec<Area>,
    rule: Rule,
    by_file: HashMap<String, usize>,
    /// Anno 117: the fields that count as a meadow for the bees.
    meadows: HashSet<i64>,
}

/// The regions by their names, each with what it has for every kind of area.
type Regions = HashMap<String, HashMap<String, Trees>>;

/// *of_117*: how its trees grow, and the asset of a stump.
fn regions(
    assets: &mut Assets,
    lines: &[Vec<i64>],
    part: &Part,
    of_117: Option<(Part, i64)>,
) -> Regions {
    let objects = |own: &Node| {
        let list = down(own, &["values", "object", "variations"]);
        let files = list.into_iter().flat_map(|own| &own.children);
        let files = files.map(|own| own.value("filename").trim());
        files.filter(|own| !own.is_empty()).map(|own| resolved("", own)).collect()
    };
    let stumps = of_117.as_ref().map(|own| assets.line(own.1)).unwrap_or_default();
    let stumps: Vec<String> = assets.first(&stumps, objects);
    let mut found = Regions::new();
    for line in lines {
        if assets.node(line[0]).is_none_or(|own| own.value("template") != "Region") {
            continue;
        }
        let Some(own) = part.of(assets, line) else { continue };
        let region = own.value("regionid").trim().to_owned();
        let mut kinds = HashMap::new();
        for kind in own.child("trees").into_iter().flat_map(|own| &own.children) {
            let guid = kind.value("guid").trim().parse::<i64>().ok().filter(|own| *own != 0);
            if guid.is_none() && kind.child("plantpercent").is_none() {
                continue;
            }
            let trees = guid.map(|own| assets.line(own)).unwrap_or_default();
            let own = of_117.as_ref().and_then(|own| own.0.of(assets, &trees));
            let grows = own.and_then(|own| Some([own.number("growtime")?, own.number("startscale")?]));
            let trees = Trees {
                region: region.clone(),
                guid,
                name: guid.map(|own| name(assets, own)).unwrap_or_default(),
                percent: kind.number("plantpercent"),
                prio: kind.number("prio").unwrap_or(0.0),
                objects: assets.first(&trees, objects),
                grows,
                stumps: stumps.clone(),
            };
            kinds.insert(kind.name.clone(), trees);
        }
        found.insert(region.to_lowercase(), kinds);
    }
    found
}

impl Areas {
    /// None at all, for tests of others.
    #[cfg(test)]
    pub(crate) fn empty(which: Which) -> Self {
        let rule = Rule { which, most: 1, least: 1, half: 0.5, cap: None };
        Self { all: Vec::new(), rule, by_file: HashMap::new(), meadows: HashSet::new() }
    }

    /// Err: what of the game was not readable.
    pub fn read(game: &Game) -> Result<Self, String> {
        let rule = Rule::read(game).ok_or("how the game lays a work area: not found in the exe")?;
        let from = sources(game.which);
        let text = game.bytes(from.assets)?;
        let fails = |path: &str| format!("{path}: not readable");
        let mut assets = Assets::read(&text, TAGS).ok_or_else(|| fails(from.assets))?;
        let all = defaults(game).ok_or_else(|| fails(from.properties))?;
        let part = |path| Part::new(path, game, &all);
        let (area, building, region) = (part(AREA)?, part("building")?, part(REGION)?);
        assets.with_templates(&area.usual, |_| true);
        let lines = assets.with_tag();
        let of_117 = Felling::read(game).map(|own| own.stump);
        let of_117 = of_117.map(|own| Ok::<_, String>((part("tree")?, own))).transpose()?;
        let makes = of_117.is_some().then(|| part("factorybase")).transpose()?;
        let regions = regions(&mut assets, &lines, &region, of_117);
        let mut meadows = HashSet::new();
        if game.which == Which::Anno117 {
            let polygon = part("polygon")?;
            let mut is_meadow = |own: &&Vec<i64>| {
                let own = polygon.of(&mut assets, own);
                own.is_some_and(|own| own.value("countsasmeadowforbeehives").trim() == "1")
            };
            meadows.extend(lines.iter().filter(&mut is_meadow).map(|own| own[0]));
        }
        let mut found = Self { all: Vec::new(), rule, by_file: HashMap::new(), meadows };
        for line in lines {
            if assets.whole(&line, &[AREA], &area.usual).is_none() {
                continue;
            }
            let looks = assets.looks(&line).into_iter().flatten().filter(|own| game.has(own));
            let files: Vec<String> = looks.collect();
            let Some(own) = area.of(&mut assets, &line).filter(|_| !files.is_empty()) else {
                continue; // settings of the game that only have such a part
            };
            let Some(radius) = own.number("influenceradius").filter(|own| *own > 0.0) else {
                continue;
            };
            let kind = own.value("freeareatype").trim().to_owned();
            let is = |name: &str| own.child(name).map(|own| own.text.trim() == "1");
            let needed = match game.which {
                Which::Anno1800 => own.number("neededareapercent").map(Needed::Percent),
                Which::Anno117 => own.number("neededarea").map(Needed::Tiles),
            };
            let works = || {
                let [growing, pause, workers] = ["growingtime", "workerpause", "maxworkeramount"].map(|name| own.number(name));
                Some(Works { growing: growing?, pause: pause?, workers: workers? as usize })
            };
            let works = works().filter(|_| game.which == Which::Anno1800);
            let cycle = makes.as_ref().and_then(|own| own.of(&mut assets, &line));
            let cycle = cycle.and_then(|own| own.number("cycletime")).filter(|own| *own > 0.0);
            let of = building.of(&mut assets, &line);
            let of = of.map(|own| own.value("associatedregions").to_lowercase());
            let (of, key) = (of.unwrap_or_default(), kind.to_lowercase());
            let trees = of.split(';').filter_map(|own| regions.get(own.trim())?.get(&key));
            for file in &files {
                found.by_file.entry(file.clone()).or_insert(found.all.len());
            }
            found.all.push(Area {
                guid: line[0],
                name: name(&mut assets, line[0]),
                files,
                radius,
                needed,
                least: own.number("minproductivityfactor").unwrap_or(0.0),
                cuts: is("cuttree").unwrap_or(false),
                gathers: is("cuttree") == Some(false)
                    && (game.which == Which::Anno117 || is("showcollectfeedback") == Some(true)),
                plants: is("planttree"),
                works: works.filter(|own| own.workers > 0 && own.growing > 0.0),
                cycle: cycle.map(|own| own * 1000.0),
                trees: trees.cloned().collect(),
                kind,
            });
        }
        Ok(found)
    }

    /// The first that shows the file *cfg*, or the file under data/ that this one is a copy of.
    pub fn of(&self, cfg: &str) -> Option<&Area> {
        let cfg = cfg.to_lowercase();
        let from = || self.by_file.get(&format!("data/{}", cfg.strip_prefix("shared/")?));
        self.by_file.get(&cfg).or_else(from).map(|&own| &self.all[own])
    }

    /// The tiles of an *area* around a building whose middle lies as `is_whole` says.
    pub fn tiles(&self, area: &Area, is_whole: [bool; 2]) -> Vec<Tile> {
        self.rule.tiles(area.radius, is_whole)
    }

    /// Whether the asset *guid*, laid in that *area*, leaves its tiles free for it. Anno 117: a
    /// field with `CountsAsMeadowForBeehives` 1 does for a `Beehive`, all else takes its tiles
    /// (0x143728695 to 0x143728710, the tag at 0x14276f580; read by `checks`, 2026-12-29).
    pub fn leaves_free(&self, area: &Area, guid: i64) -> bool {
        area.kind.eq_ignore_ascii_case("beehive") && self.meadows.contains(&guid)
    }

    /// The number in `all` of the area that the file *cfg* works on.
    pub fn number(&self, cfg: &str) -> Option<usize> {
        let own = self.of(cfg)?;
        self.all.iter().position(|one| std::ptr::eq(one, own))
    }

    /// How much of the *area* is free and what the building makes of it, on ground that is all of
    /// the right kind. *is_taken*: whether something stands at that place, from the middle of the
    /// building, which itself stands there too. *near*: other buildings of the same player.
    /// None: the asset does not say how much is needed.
    ///
    /// What `leaves_free` stands there without taking the tile: *is_taken* has to say no for it.
    /// Not here: forest on the ground, which a beekeeper of Anno 117 uses only beside a building.
    pub fn counted(
        &self,
        area: &Area,
        is_whole: [bool; 2],
        is_taken: impl Fn([f64; 2]) -> bool,
        near: &[Near],
    ) -> Option<Counted> {
        let prio = |own: &Area| {
            // Of the region that the building is for: that is where both stand.
            let region = area.trees.first().map(|own| &own.region);
            own.trees.iter().find(|own| Some(&own.region) == region).map_or(0.0, |own| own.prio)
        };
        let radius = |own: &Area| f64::from(self.rule.radius(own.radius));
        let near = near.iter().filter_map(|own| Some((own.middle, self.all.get(own.area)?)));
        // Of the same kind they share, a higher one takes; the others are not looked at.
        let near = near.filter(|(at, own)| {
            let is_touching = at[0].hypot(at[1]) <= radius(area) + radius(own);
            is_touching && (own.kind == area.kind || prio(own) > prio(area))
        });
        // Its circle is measured from the middle of a tile, too, if its own middle is on a line.
        let near: Vec<_> = near
            .map(|(at, own)| {
                let middle = [0, 1].map(|axis| {
                    let from_line = at[axis] + if is_whole[axis] { 0.0 } else { self.rule.half };
                    at[axis] + if from_line.fract() == 0.0 { self.rule.half } else { 0.0 }
                });
                (middle, radius(own), prio(own) > prio(area))
            })
            .collect();
        let tiles = self.tiles(area, is_whole);
        let worth = tiles.iter().map(|own| {
            let covers = near.iter().filter(|(at, radius, _)| {
                let [x, z] = [0, 1].map(|axis| at[axis] - own.middle[axis]);
                x * x + z * z <= radius * radius
            });
            let mut users = 1.0;
            for (.., takes) in covers {
                if *takes {
                    return 0.0;
                }
                users += 1.0;
            }
            let free = match self.rule.which {
                Which::Anno1800 => usize::from(!is_taken(own.middle)),
                Which::Anno117 => {
                    let quarters = SIDES.iter().zip(own.quarters).filter(|own| own.1);
                    // A point inside of that quarter.
                    let at = |side: &[i32; 2]| {
                        [0, 1].map(|axis| own.middle[axis] + f64::from(side[axis]) / 3.0)
                    };
                    quarters.filter(|(side, _)| !is_taken(at(side))).count()
                }
            };
            free as f64 / users
        });
        self.rule.counted(area, &tiles, worth.sum())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(which: Which) -> Rule {
        let cap = (which == Which::Anno117).then_some(270);
        Rule { which, most: 9, least: 1, half: 0.5, cap }
    }

    fn quarters(tiles: &[Tile]) -> usize {
        tiles.iter().flat_map(|own| own.quarters).filter(|own| *own).count()
    }

    #[test]
    fn a_tile_on_the_rim_counts_in_anno_1800_only() {
        let own = rule(Which::Anno1800);
        // One in the middle and one at each side; a radius of less than 1 is 1.
        assert_eq!(own.tiles(1.9, [false; 2]).len(), 5);
        assert_eq!(own.tiles(0.5, [false; 2]).len(), 5);
        // On a corner: the four around it, and with 2 the eight beside those.
        assert_eq!(own.tiles(1.0, [true; 2]).len(), 4);
        assert_eq!(own.tiles(2.0, [true; 2]).len(), 12);
        // None is larger than the largest.
        assert_eq!(own.tiles(12.0, [false; 2]), own.tiles(9.0, [false; 2]));
        assert!(own.tiles(4.0, [false; 2]).iter().all(|own| own.quarters == [true; 4]));
    }

    #[test]
    fn anno_117_fills_the_steps_of_the_rim_with_quarters() {
        let own = rule(Which::Anno117);
        assert_eq!(own.tiles(1.0, [false; 2]).len(), 1);
        // 3 x 3 whole tiles; past each side three that touch one of them, and none touches two.
        let tiles = own.tiles(2.0, [false; 2]);
        assert_eq!((tiles.len(), quarters(&tiles)), (9, 36));
        // Two at each side of a square of 2 x 2; each corner between them has two quarters.
        let tiles = own.tiles(2.0, [true; 2]);
        assert_eq!((tiles.len(), quarters(&tiles)), (12 + 4, 48 + 8));
        let corner = tiles.iter().find(|own| own.middle == [1.5, 1.5]).unwrap();
        assert_eq!(corner.quarters, [false, false, true, true]);
    }

    fn areas(which: Which, all: Vec<Area>) -> Areas {
        Areas { all, rule: rule(which), by_file: HashMap::new(), meadows: HashSet::from([7]) }
    }

    fn area(radius: f64, needed: Needed, kind: &str, prio: f64) -> Area {
        let trees = vec![Trees { region: "Moderate".into(), prio, ..Trees::default() }];
        let (name, files) = (String::new(), Vec::new());
        let (kind, needed) = (kind.to_owned(), Some(needed));
        let (guid, least, cuts, plants) = (1, 0.0, true, None);
        Area { guid, name, files, radius, kind, needed, least, cuts, gathers: false, plants, works: None, cycle: None, trees }
    }

    /// A building of 4 x 4 tiles.
    fn stands([x, z]: [f64; 2]) -> bool {
        x.abs() < 2.0 && z.abs() < 2.0
    }

    /// The hut of a lumberjack: "205 of 240 tiles" in the wiki of the players.
    #[test]
    fn its_own_ground_is_in_the_circle_but_never_free() {
        let one = |free: f64| Counted {
            free,
            all: 256.0,
            needed: 204.8,
            productivity: (free / 204.8).min(1.0),
        };
        let own = areas(Which::Anno1800, vec![area(9.0, Needed::Percent(80.0), "Lumberjack", 0.0)]);
        let hut = &own.all[0];
        let counted = |taken: &dyn Fn([f64; 2]) -> bool, near: &[Near]| {
            own.counted(hut, [true; 2], taken, near).unwrap()
        };
        assert_eq!(counted(&stands, &[]), one(240.0));
        // Something long stands beside it, too.
        let beside = |at: [f64; 2]| stands(at) || (at[0] > 2.0 && at[0] < 5.0);
        let free = counted(&beside, &[]);
        assert!(free.free < 204.8 && free.productivity < 1.0);
        assert_eq!(free, one(free.free));
        // Another one on the same place would have half of each tile, but for some on the rim: its
        // circle is measured half a tile further.
        let both = counted(&stands, &[Near { middle: [0.0; 2], area: 0 }]);
        assert!((120.0..130.0).contains(&both.free));
        // Too far away.
        assert_eq!(counted(&stands, &[Near { middle: [19.0, 0.0], area: 0 }]), one(240.0));
    }

    #[test]
    fn of_two_kinds_the_higher_one_takes_the_tile() {
        let of = |kind, prio| area(9.0, Needed::Percent(80.0), kind, prio);
        let own = areas(Which::Anno1800, vec![of("Coconut", 1.0), of("Camphor", 2.0)]);
        let free = |of: usize, by: usize| {
            let near = [Near { middle: [0.0; 2], area: by }];
            own.counted(&own.all[of], [true; 2], stands, &near).unwrap().free
        };
        // Its circle around the same middle is measured half a tile further: most is gone.
        assert!(free(0, 1) < 30.0);
        assert_eq!(free(1, 0), 240.0);
    }

    #[test]
    fn some_fields_are_a_meadow_for_bees_alone() {
        let of = |kind| area(7.0, Needed::Tiles(80.0), kind, 0.0);
        let own = areas(Which::Anno117, vec![of("Beehive"), of("Meadow")]);
        let is = |of: usize, guid| own.leaves_free(&own.all[of], guid);
        assert_eq!([is(0, 7), is(0, 8), is(1, 7)], [true, false, false]);
    }

    #[test]
    fn anno_117_counts_whole_tiles_up_to_a_limit() {
        let own = areas(Which::Anno117, vec![area(7.0, Needed::Tiles(80.0), "Forest", 0.0)]);
        let counted = |taken: &dyn Fn([f64; 2]) -> bool| {
            own.counted(&own.all[0], [true; 2], taken, &[]).unwrap()
        };
        let all = counted(&|_| false);
        assert_eq!((all.free, all.needed, all.productivity), (132.0, 80.0, 1.0)); // 49 * 270 / 100
        let half = counted(&|[x, _]| x > -3.5);
        assert!(half.free < 80.0 && half.free.fract() == 0.0);
        assert_eq!(half.productivity, half.free / 80.0);
    }

    #[test]
    fn the_ground_says_where_the_middle_is() {
        let of = |corners: &[[f64; 2]]| {
            let outlines = vec![(BUILDS, corners.to_vec())];
            is_whole(&Markers { outlines, ..Markers::default() })
        };
        assert_eq!(of(&[[-2.0, -1.5], [2.0, 1.5]]), Some([true, false]));
        assert_eq!(of(&[[-2.0, -1.5], [1.5, 1.5]]), None);
        assert_eq!(of(&[[-1.9, 0.0], [2.0, 0.0]]), None);
        assert_eq!(of(&[]), None);
        // The wharf of Anno 1800, one of whose corners is off the grid.
        let wharf = vec![[-3.5, 3.0], [3.5, 3.0], [3.5, -2.911098], [-3.5, -3.0]];
        let markers = |outlines| Markers { outlines, ..Markers::default() };
        let own = markers(vec![(BUILDS, wharf)]);
        assert_eq!(grid_1800(&own), Some([(-3.5, 7), (-3.0, 6)]));
        assert_eq!(on_lines(&own, Which::Anno1800), Some([false, true]));
        assert_eq!(on_lines(&own, Which::Anno117), None);
        assert_eq!(on_lines(&markers(Vec::new()), Which::Anno1800), None);
    }

    #[test]
    #[ignore = "needs the games: ANNO_GAMES"]
    fn both_games_say_which_ground_a_building_works_on() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(std::path::Path::new(folder)).unwrap();
            let clock = std::time::Instant::now();
            let own = Areas::read(&game).unwrap();
            println!("read in {:.2} s: {:?}", clock.elapsed().as_secs_f64(), own.rule);
            let is_117 = game.which == Which::Anno117;
            // 11 fields say it, and four take it from those: the dry ones of sesame, flax,
            // lavender and pomegranates.
            assert_eq!(own.meadows.len(), if is_117 { 15 } else { 0 });
            let dry = [154069, 154070, 154040, 154041];
            assert!(!is_117 || dry.iter().all(|own_guid| own.meadows.contains(own_guid)));
            let mut unclear = 0;
            for area in &own.all {
                let middle = on_lines(&Markers::read(&area.files[0], &game), game.which);
                unclear += usize::from(middle.is_none());
                let tiles = middle.map(|middle| own.tiles(area, middle));
                let count = tiles.as_ref().map(|own| quarters(own) as f64 / 4.0);
                let trees = area.trees.iter().map(|own| {
                    let has = own.objects.iter().filter(|own| game.has(own)).count();
                    (&own.region, own.guid, own.percent, own.objects.len(), has)
                });
                let trees = trees.collect::<Vec<_>>();
                let outlines = Markers::read(&area.files[0], &game);
                let ground: Vec<_> = outlines.of_kind(BUILDS).collect();
                let edge = |axis: usize| {
                    let all = ground.iter().flat_map(|own| own.iter()).map(|own| own[axis]);
                    all.fold([f64::MAX, f64::MIN], |[a, b], own| [a.min(own), b.max(own)])
                };
                let edges = [edge(0), edge(1)];
                let is_on =
                    |at: [f64; 2]| (0..2).all(|i| edges[i][0] < at[i] && at[i] < edges[i][1]);
                let alone = middle.and_then(|middle| own.counted(area, middle, is_on, &[]));
                println!("  alone {alone:?}, least {}, {:?}", area.least, area.plants);
                // The two of a mission (Uncle's island) stand on half of their circle of 3 tiles.
                let is_small = area.radius < 4.0;
                let is_full = |own: Counted| (own.productivity == 1.0) != is_small;
                assert!(alone.is_none_or(|own| is_full(own) && own.free < own.all));
                let says = (area.guid, &area.name, area.radius, &area.kind);
                println!("{says:?} {:?} {middle:?} {count:?} {trees:?}", area.needed);
                assert!(own.of(&area.files[0]).is_some());
            }
            println!("{:?}: {} areas, {unclear} without a clear middle", game.which, own.all.len());
            let is_1800 = game.which == Which::Anno1800;
            assert_eq!(own.rule.most, if is_1800 { 30 } else { 20 });
            assert_eq!((own.rule.least, own.rule.half), (1, 0.5));
            assert_eq!(own.rule.cap, (!is_1800).then_some(270));
            let hut = own.all.iter().find(|own| own.guid == if is_1800 { 1010266 } else { 2878 });
            let trees = &hut.unwrap().trees;
            assert_eq!(trees[0].guid, Some(if is_1800 { 100721 } else { 27743 }));
        }
    }
}
