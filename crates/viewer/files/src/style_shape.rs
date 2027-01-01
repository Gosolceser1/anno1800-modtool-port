//! The form of a building in numbers, beside those of the game's: how many triangles and draws it
//! takes, how high it is, how far it reaches beyond its ground, how steep its slopes are, and how
//! many pixels its pictures have on a tile of surface. This is the viewer's own, and no rule of a
//! game.
//!
//! Measured is the object as it stands, with all that its files put on it, the pieces of the game
//! too, without people. A number stands out when at most `EDGE` of a hundred of the game's
//! buildings have less, or at most so many have more. So up to twice as many of the game's own
//! stand out in each number, by the way it is made.
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::cfg::Place;
use crate::footprints::Ground;
use crate::game::Game;
use crate::material::Material;
use crate::parts::{Around, Kind, Wish, whole};
use crate::rdm::{self, Model};
use crate::sequence::Play;
use crate::style_kept::keeps;
use crate::style_looks::Paint;
use crate::style_work::{Failed, each};

/// Our own choice.
const EDGE: usize = 5;
/// Fewer buildings than this say nothing. Our own choice.
const ENOUGH: usize = 20;
/// Slopes are faces between these angles, in degrees: flatter ones are floors, steeper ones walls.
/// Our own choice.
const SLOPES: [f64; 2] = [10.0, 70.0];
/// Only what lies higher than this part of the height is taken for a roof. Our own choice.
const LOW: f64 = 0.25;

/// What is less or more than usual by less than this factor does not stand out. Our own choice, by the
/// games' own buildings (`the_games_own_are_judged`).
pub const CLEAR: f64 = 2.5;
/// The same of the pixels on a tile: half a size of the picture too small, and two too large.
pub const SHARP: [f64; 2] = [1.5, 4.0];
/// A picture that covers less of the surface than this is hardly seen: a rope, a glass, the bark of a
/// bush. It is told and not blamed, and says nothing of how sharp the game's are. Our own choice.
pub const SEEN: f64 = 0.02;
/// A picture with fewer pixels on a tile than this gives only its colour. Our own choice.
pub const PLAIN: f64 = 8.0;

/// The place of the reach in `MEASURES`, and how many tiles of it do no harm: a street is one tile wide.
/// Our own choice.
pub const REACH: (usize, f64) = (4, 1.0);

/// What is measured, and what to do with too little and with too much of it; "": that does no harm.
pub const MEASURES: [(&str, [&str; 2]); 6] = [
    (
        "triangles for each tile of ground",
        ["It has less detail than the game's: add some", "Use fewer triangles, or simpler props"],
    ),
    ("separate draws for each tile of ground", ["", "Join meshes with the same material"]),
    ("megabytes of pictures", ["", "Use smaller pictures, or the game's own"]),
    // Fields and pits are lower than any house.
    ("height in tiles", ["", "Make it lower"]),
    ("reach beyond its ground in tiles", ["", "Pull it in, or give it more ground in its .ifo"]),
    ("slope of its roofs in degrees", ["Make the roofs steeper", "Make the roofs flatter"]),
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape {
    /// `MEASURES`; None: it has nothing of the kind.
    pub own: [Option<f64>; 6],
    /// The pixels along a tile of surface for each picture of colours.
    pub pixels: BTreeMap<String, f64>,
    /// The part of its whole surface that each picture of colours covers.
    pub shares: BTreeMap<String, f64>,
    /// The materials of all that stands on it, also of the props in a .prp.
    paints: BTreeSet<Paint>,
}
keeps!(Shape { own, pixels, shares, paints });

/// Where a number lies among those of the game.
#[derive(Clone, Debug, PartialEq)]
pub struct Among {
    pub own: f64,
    /// So many of `of` have less, and so many have more.
    pub less: usize,
    pub more: usize,
    pub of: usize,
    /// The least of what is usual, the middle, and the most.
    pub usual: [f64; 3],
    /// Those of the game, by size.
    pub all: Vec<f64>,
}

/// The least of what is usual among *all*, which are sorted, the middle, and the most.
fn usual(all: &[f64]) -> [f64; 3] {
    let (of, edge) = (all.len(), all.len() * EDGE / 100);
    [all[edge], all[of / 2], all[of - 1 - edge]]
}

impl Among {
    fn new(own: f64, mut all: Vec<f64>) -> Option<Self> {
        all.sort_by(f64::total_cmp);
        let of = all.len();
        (of >= ENOUGH).then(|| Self {
            own,
            less: all.iter().filter(|one| **one < own).count(),
            more: all.iter().filter(|one| **one > own).count(),
            of,
            usual: usual(&all),
            all,
        })
    }

    /// Some(false): it is less than usual by more than the first factor; Some(true): more, by more
    /// than the second.
    pub fn is_more(&self, [below, above]: [f64; 2]) -> Option<bool> {
        let [least, _, most] = self.usual;
        if self.own * below < least {
            return Some(false);
        }
        (self.own > most * above).then_some(true)
    }

    /// How many of the game's own `is_more` calls the same as this one, each compared with the others.
    /// Only those that have *from* and more are asked.
    pub fn alike(&self, by: [f64; 2], from: f64) -> usize {
        let same = self.is_more(by);
        let is_alike = |at: &usize| {
            let mut others = self.all.clone();
            let own = others.remove(*at);
            let one = Self { own, usual: usual(&others), all: others, ..*self };
            own >= from && one.is_more(by) == same
        };
        (0..self.all.len()).filter(is_alike).count()
    }
}

/// What a shape says beside the game's: the measures by their place in `MEASURES`, and the
/// pictures of the mod.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shaped {
    pub measures: Vec<(usize, Among)>,
    pub pixels: Vec<(String, Among)>,
}

fn moved(matrix: &[f64; 16], point: [f64; 3], end: f64) -> [f64; 3] {
    std::array::from_fn(|row| {
        (0..3).map(|at| matrix[at * 4 + row] * point[at]).sum::<f64>() + matrix[12 + row] * end
    })
}

/// The middle by weight of *all*, each with its weight.
fn middle(mut all: Vec<(f64, f64)>) -> Option<f64> {
    all.sort_by(|one, other| one.0.total_cmp(&other.0));
    let half = all.iter().map(|own| own.1).sum::<f64>() / 2.0;
    let mut sum = 0.0;
    let found = all.iter().find(|own| {
        sum += own.1;
        sum >= half
    })?;
    Some(found.0)
}

/// What is summed over the triangles of all parts.
#[derive(Default)]
struct Sums {
    triangles: usize,
    draws: usize,
    highest: f64,
    beyond: f64,
    /// Of each face that slopes: its angle, its area and its height.
    slopes: Vec<[f64; 3]>,
    /// Of each picture: the area that it covers in tiles, and in parts of itself.
    covered: HashMap<String, [f64; 2]>,
    /// The area of each picture, also of those that the mesh does not lay.
    areas: HashMap<String, f64>,
    /// That of all.
    area: f64,
}

impl Sums {
    fn adds(&mut self, materials: &[Material], model: &Model, place: Place, ground: [[f64; 2]; 2]) {
        let matrix = place.matrix();
        for mesh in &model.meshes {
            let points: Vec<[f64; 3]> =
                mesh.positions.iter().map(|own| moved(&matrix, own.map(f64::from), 1.0)).collect();
            for [x, y, z] in &points {
                self.highest = self.highest.max(*y);
                for (own, [least, most]) in [x, z].into_iter().zip(ground) {
                    self.beyond = self.beyond.max(least - own).max(own - most);
                }
            }
            self.draws += mesh.groups.len();
            for group in &mesh.groups {
                // One that lies in the directions of the world is not laid by the mesh.
                let material = materials.get(group.material as usize);
                let area_before = self.area;
                let picture = material.filter(|own| own.layers.world_tiling.is_none());
                let picture = picture.and_then(|own| own.diffuse.as_deref());
                let first = group.first as usize;
                let own = mesh.indices.get(first..first + group.count as usize).unwrap_or(&[]);
                let mut covered = [0.0; 2];
                for corner in own.as_chunks::<3>().0 {
                    let corner = corner.map(|own| own as usize);
                    if corner.iter().any(|own| *own >= points.len()) {
                        continue;
                    }
                    self.triangles += 1;
                    let [a, b, c] = corner.map(|own| points[own]);
                    let side =
                        |to: [f64; 3]| -> [f64; 3] { std::array::from_fn(|at| to[at] - a[at]) };
                    let ([ax, ay, az], [bx, by, bz]) = (side(b), side(c));
                    let up = [ay * bz - az * by, az * bx - ax * bz, ax * by - ay * bx];
                    let area = up.iter().map(|own| own * own).sum::<f64>().sqrt() / 2.0;
                    if area <= 0.0 {
                        continue;
                    }
                    self.area += area;
                    // Which way a face looks is said by its corners: faces from below are no roof.
                    let looks = |own: usize| {
                        mesh.normals.get(own).map(|own| moved(&matrix, own.map(f64::from), 0.0)[1])
                    };
                    let is_up = corner.into_iter().filter_map(looks).sum::<f64>() > 0.0;
                    let angle = (up[1].abs() / (2.0 * area)).min(1.0).acos().to_degrees();
                    if is_up && (SLOPES[0]..=SLOPES[1]).contains(&angle) {
                        self.slopes.push([angle, area, (a[1] + b[1] + c[1]) / 3.0]);
                    }
                    if let [Some(a), Some(b), Some(c)] = corner.map(|own| mesh.uvs.get(own)) {
                        let [a, b, c] = [a, b, c].map(|own| own.map(f64::from));
                        let own = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
                        covered[0] += area;
                        covered[1] += own.abs() / 2.0;
                    }
                }
                if let Some(own) = material.and_then(|own| own.diffuse.as_ref()) {
                    *self.areas.entry(own.clone()).or_default() += self.area - area_before;
                }
                if let Some(picture) = picture {
                    let own = self.covered.entry(picture.into()).or_default();
                    own[0] += covered[0];
                    own[1] += covered[1];
                }
            }
        }
    }
}

/// How many pixels a .dds has, as its head says.
fn pixels(file: &[u8]) -> Option<f64> {
    let number = |at: usize| Some(u32::from_le_bytes(file.get(at..at + 4)?.try_into().ok()?));
    file.starts_with(b"DDS ").then_some(())?;
    Some(f64::from(number(12)?) * f64::from(number(16)?))
}

impl Shape {
    /// None: it takes no ground, or nothing of it is drawn.
    fn of(cfg: &str, game: &Game) -> Option<Self> {
        let ground = Ground::read(cfg, game).filter(|own| !own.tiles.is_empty())?;
        let tiles = ground.tiles.len() as f64;
        let ends = [0, 1].map(|axis| {
            let all = || ground.tiles.iter().map(|own| own[axis]);
            [all().fold(f64::MAX, f64::min) - 0.5, all().fold(f64::MIN, f64::max) + 0.5]
        });
        let wish = Wish { play: Play::default(), variant: 0, ground: 0.0, random: &|| 0 };
        let found = whole(cfg, &Around::default(), &wish, game);
        let mut models: HashMap<&str, Option<Model>> = HashMap::new();
        let mut sums = Sums::default();
        for part in found.all.iter().filter(|own| matches!(own.kind, Kind::Model | Kind::Prop)) {
            let model = models.entry(&part.mesh).or_insert_with(|| {
                game.bytes(&part.mesh).ok().and_then(|own| rdm::read(&own, false).ok())
            });
            if let Some(model) = model {
                sums.adds(&part.materials, model, part.place, ends);
            }
        }
        if sums.triangles == 0 {
            return None;
        }
        let materials = found.all.iter().flat_map(|own| own.materials.iter());
        let all: HashSet<&String> = materials
            .flat_map(|own| [&own.diffuse, &own.normal, &own.metallic])
            .flatten()
            .collect();
        let files: HashMap<&String, (usize, Option<f64>)> = all
            .into_iter()
            .filter_map(|own| game.bytes(own).ok().map(|file| (own, (file.len(), pixels(&file)))))
            .collect();
        let memory = files.values().map(|own| own.0).sum::<usize>() as f64 / f64::from(1 << 20);
        let highest = sums.highest;
        let slopes = sums.slopes.iter().filter(|own| own[2] > highest * LOW);
        let slope = middle(slopes.map(|own| (own[0], own[1])).collect());
        let pixels = sums.covered.iter().filter_map(|(name, [area, parts])| {
            let own = files.get(name)?.1?;
            (*area > 0.0 && *parts > 0.0).then(|| (name.clone(), (own * parts / area).sqrt()))
        });
        Some(Self {
            own: [
                Some(sums.triangles as f64 / tiles),
                Some(sums.draws as f64 / tiles),
                Some(memory),
                Some(highest),
                Some(sums.beyond.max(0.0)),
                slope,
            ],
            pixels: pixels.collect(),
            shares: (sums.areas.into_iter())
                .map(|(name, own)| (name, own / sums.area.max(f64::MIN_POSITIVE)))
                .collect(),
            paints: found
                .all
                .iter()
                .flat_map(|own| own.materials.iter().filter_map(Paint::of))
                .collect(),
        })
    }
}

/// The shapes of a game that were measured, each once.
pub struct Shapes<'a> {
    game: &'a Game,
    known: HashMap<String, Option<Shape>>,
    pub(crate) failed: Failed,
}

impl<'a> Shapes<'a> {
    /// *kept*: what was measured of the same game before.
    pub(crate) fn new(game: &'a Game, kept: Vec<(String, Shape)>) -> Self {
        let known = kept.into_iter().map(|(name, own)| (name, Some(own))).collect();
        Self { game, known, failed: Failed::new() }
    }

    pub(crate) fn count(&self) -> usize {
        self.known.values().flatten().count()
    }

    pub(crate) fn kept(&self) -> Vec<(String, Shape)> {
        let all = self.known.iter();
        all.filter_map(|(name, own)| Some((name.clone(), own.clone()?))).collect()
    }

    fn reads(&mut self, all: &[String]) {
        let game = self.game;
        let left: BTreeSet<&String> =
            all.iter().filter(|own| !self.known.contains_key(*own)).collect();
        // Each holds the meshes of a whole building.
        let found = each(&left, 8, |own| Shape::of(own, game), &mut self.failed);
        self.known.extend(found);
    }

    /// The materials of these objects, as `Sheets::paints`; nothing for what takes no ground.
    pub fn paints(&mut self, all: &[String], only_mods: bool) -> BTreeSet<Paint> {
        self.reads(all);
        let game = self.game;
        let all = all.iter().filter_map(|own| self.known.get(own)?.as_ref());
        let all = all.flat_map(|own| &own.paints);
        all.filter(|own| !only_mods || game.is_modded(&own.diffuse)).cloned().collect()
    }

    /// What part of its surface each picture of that object covers. None: it takes no ground.
    pub fn shares(&mut self, cfg: &str) -> Option<BTreeMap<String, f64>> {
        self.reads(&[cfg.to_owned()]);
        Some(self.known.get(cfg)?.as_ref()?.shares.clone())
    }

    /// The object *cfg* beside the *buildings* of the game. None: it takes no ground.
    /// *kin*: those that it is compared with. A wall is with walls: only pictures that cover `SEEN`.
    /// *only*: these pictures of it.
    pub fn judged(
        &mut self,
        cfg: &str,
        (kin, only): (&[String], &BTreeSet<String>),
        games: &mut Shapes,
    ) -> Option<Shaped> {
        self.reads(&[cfg.to_owned()]);
        let own = self.known.get(cfg)?.clone()?;
        games.reads(kin);
        let kin: Vec<&Shape> =
            kin.iter().filter_map(|own| games.known.get(own)?.as_ref()).collect();
        let measures = own.own.iter().enumerate().filter_map(|(at, own)| {
            let all = kin.iter().filter_map(|own| own.own[at]).collect();
            Some((at, Among::new((*own)?, all)?))
        });
        // A picture that many buildings share counts once, as it lies on the first.
        let mut pixels: BTreeMap<&String, f64> = BTreeMap::new();
        for shape in &kin {
            let is_seen = |name: &String| shape.shares.get(name).is_some_and(|own| *own >= SEEN);
            for (name, one) in shape.pixels.iter().filter(|one| is_seen(one.0)) {
                if !own.pixels.contains_key(name) {
                    pixels.entry(name).or_insert(*one);
                }
            }
        }
        let all: Vec<f64> = pixels.into_values().collect();
        let its = own.pixels.iter().filter(|own| only.contains(own.0));
        let its =
            its.filter_map(|(name, one)| Some((name.clone(), Among::new(*one, all.clone())?)));
        Some(Shaped { measures: measures.collect(), pixels: its.collect() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rdm::{Group, Mesh};

    #[test]
    fn a_roof_is_measured() {
        // A slope of 45 degrees over a tile, and the same from below.
        let mesh = |up: f32| Mesh {
            positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 1.0], [1.0, 1.0, 1.0]],
            normals: vec![[0.0, up, -up]; 4],
            uvs: vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]],
            indices: vec![0, 1, 2, 1, 3, 2],
            groups: vec![Group { material: 0, first: 0, count: 6 }],
            ..Mesh::default()
        };
        let model = |up| Model {
            meshes: vec![mesh(up)],
            materials: Vec::new(),
            skeleton: Vec::new(),
            is_skinned: false,
        };
        let mut sums = Sums::default();
        let place = Place { position: [0.0, 1.0, 0.0], scale: [2.0; 3], ..Place::default() };
        let ground = [[0.0, 1.5], [0.0, 2.0]];
        sums.adds(&[], &model(1.0), place, ground);
        assert_eq!((sums.triangles, sums.draws, sums.highest, sums.beyond), (2, 1, 3.0, 0.5));
        let all = || sums.slopes.iter().map(|own| (own[0], own[1])).collect();
        assert!((middle(all()).unwrap() - 45.0).abs() < 1e-6);
        assert!((sums.slopes.iter().map(|own| own[1]).sum::<f64>() - 32_f64.sqrt()).abs() < 1e-6);
        sums.adds(&[], &model(-1.0), place, ground);
        assert_eq!((sums.triangles, sums.slopes.len()), (4, 2));
    }

    #[test]
    fn those_of_the_game_that_get_the_same_are_counted() {
        let mut all = vec![10.0; 97];
        all.extend([1.0, 100.0, 200.0]);
        let of = |own| Among::new(own, all.clone()).unwrap();
        assert_eq!([500.0, 0.5].map(|own| of(own).alike([CLEAR; 2], 0.0)), [2, 1]);
        assert_eq!(of(500.0).alike([CLEAR; 2], 150.0), 1);
    }

    #[test]
    fn a_number_lies_among_others() {
        let all: Vec<f64> = (0..100).map(f64::from).collect();
        let of = |own| Among::new(own, all.clone()).unwrap();
        assert_eq!(of(50.0).usual, [5.0, 50.0, 94.0]);
        assert_eq!(
            [4.0, 5.0, 94.0, 95.0].map(|own| of(own).is_more([1.0; 2])),
            [Some(false), None, None, Some(true)]
        );
        // Five is the least of what is usual, 94 the most.
        assert_eq!(
            [3.9, 4.0, 188.0, 189.0].map(|own| of(own).is_more([1.25, 2.0])),
            [Some(false), None, None, Some(true)]
        );
        assert_eq!((of(95.0).less, of(95.0).more), (95, 4));
        assert!(Among::new(1.0, vec![1.0; ENOUGH - 1]).is_none());
        assert_eq!(middle(vec![(3.0, 1.0), (1.0, 5.0), (2.0, 1.0)]), Some(1.0));
    }
}
