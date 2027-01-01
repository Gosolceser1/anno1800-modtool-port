//! Which lamps of Anno 117 get a shadow map, and where it lies in the picture: the twin of app/lamp_shadow_plan_117.py.
//!
//! The picture is cut into 8 x 8 squares, each into quarters, twice. A lamp that shines all around takes 3 x 2 tiles
//! side by side, a cone one; when the wanted size is not to be had, a smaller one is (tools/Anno117.exe, `lamp_shadow_117`
//! has the places). The game changes the scale of all importances a little in every frame until the picture is well
//! filled. A still picture shows where that ends, so `settle` takes such steps until the tiles stay as they are.
//! PROVEN: the levels lost are those of one frame (0x14258a0c0 sets +0x11c to 0, 0x14247e600 and 0x14aa51ec0 add).
//! With more than ten lost the game's scale would turn round (0x14247e54c has no limit); here it stops at one half.
use std::collections::{BTreeSet, HashMap};

use anno_files::lamp_shadow_117::Numbers;

/// A cone needs one tile; how the faces of a cube lie says the game (`Numbers::cube`).
const CONE: [i32; 2] = [1, 1];
// Settling, not the game's: the seconds that a step stands for, the most steps, and how little the scale may change.
const STEP: f64 = 0.25;
const MOST_STEPS: usize = 60;
const SAME: f64 = 1e-3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tile {
    pub level: u32,
    /// In texels.
    pub at: [i32; 2],
    pub size: i32,
}

/// Who asks for a map.
#[derive(Clone, Copy, Debug)]
pub struct Asks {
    pub key: usize,
    pub place: [f64; 3],
    pub reach: f64,
    /// The cosine of half the opening of a cone.
    pub cone: Option<f64>,
    /// How much of what it lights is in the picture (`lamp_seen_117`).
    pub seen: f64,
    /// Not: it only keeps what it has until its shadow has gone away.
    pub is_wanted: bool,
}

impl Asks {
    /// The tiles that its maps take, across and down.
    pub fn shape(&self, rules: &Numbers) -> [i32; 2] {
        shape(self.cone, rules)
    }
}

/// The same for a lamp with that *cone*, or none.
pub fn shape(cone: Option<f64>, rules: &Numbers) -> [i32; 2] {
    if cone.is_some() { CONE } else { rules.cube }
}

/// The free tiles of each level, as (row, column) in tiles of that level.
struct Atlas {
    free: Vec<BTreeSet<[i32; 2]>>,
    losses: f64,
}

impl Atlas {
    fn new(rules: &Numbers) -> Self {
        let across = rules.atlas / size_of(rules, 0);
        let mut free = vec![BTreeSet::new(); rules.levels as usize];
        free[0] =
            (0..across).flat_map(|row| (0..across).map(move |column| [row, column])).collect();
        Self { free, losses: 0.0 }
    }

    /// A tile, the first of its *shape*, of *level* or a smaller one.
    fn take(&mut self, rules: &Numbers, level: u32, shape: [i32; 2]) -> Option<Tile> {
        for smaller in level..rules.levels {
            if let Some([row, column]) = self.place(smaller, shape) {
                self.losses += f64::from(smaller - level);
                let size = size_of(rules, smaller);
                return Some(Tile { level: smaller, at: [column * size, row * size], size });
            }
        }
        self.losses += f64::from(rules.levels + 1 - level);
        None
    }

    fn place(&mut self, level: u32, shape: [i32; 2]) -> Option<[i32; 2]> {
        // The smallest squares that hold it first: large ones stay whole.
        for source in (0..=level).rev() {
            let up = level - source;
            let corner = self.free[source as usize]
                .iter()
                .map(|own| own.map(|at| at << up))
                .find(|&own| each(own, shape).all(|tile| self.is_free(level, tile)));
            if let Some(corner) = corner {
                each(corner, shape).for_each(|tile| self.split(level, tile));
                return Some(corner);
            }
        }
        None
    }

    /// How many levels above the free square is that *tile* lies in.
    fn above(&self, level: u32, tile: [i32; 2]) -> Option<u32> {
        (0..=level).find(|up| self.free[(level - up) as usize].contains(&tile.map(|at| at >> up)))
    }

    fn is_free(&self, level: u32, tile: [i32; 2]) -> bool {
        self.above(level, tile).is_some()
    }

    /// Take one tile; what is left of the square around it becomes smaller tiles.
    fn split(&mut self, level: u32, tile: [i32; 2]) {
        let Some(up) = self.above(level, tile) else { return };
        self.free[(level - up) as usize].remove(&tile.map(|at| at >> up));
        for step in (1..=up).rev() {
            let own = &mut self.free[(level - step + 1) as usize];
            own.extend(each(tile.map(|at| at >> step << 1), [2, 2]));
            own.remove(&tile.map(|at| at >> (step - 1)));
        }
    }

    /// Take back what `take` gave; four free quarters are a square again.
    fn give(&mut self, tile: Tile, shape: [i32; 2]) {
        let [x, y] = tile.at.map(|at| at / tile.size);
        each([y, x], shape).for_each(|own| self.join(tile.level, own));
    }

    fn join(&mut self, level: u32, tile: [i32; 2]) {
        let own = &mut self.free[level as usize];
        own.insert(tile);
        let square = tile.map(|at| at & !1);
        if level > 0 && each(square, [2, 2]).all(|tile| own.contains(&tile)) {
            each(square, [2, 2]).for_each(|tile| {
                own.remove(&tile);
            });
            self.join(level - 1, tile.map(|at| at >> 1));
        }
    }

    /// The game counts the two larger sizes only.
    fn free_share(&self, rules: &Numbers) -> f64 {
        let last = self.free.len() - 1;
        let cells: usize =
            (0..last).map(|level| self.free[level].len() << (2 * (last - level))).sum();
        cells as f64 * rules.cell_share
    }
}

/// The tiles, (row, column), of a *shape* (columns, rows) from *corner* on.
fn each([row, column]: [i32; 2], [across, down]: [i32; 2]) -> impl Iterator<Item = [i32; 2]> {
    (0..down).flat_map(move |y| (0..across).map(move |x| [row + y, column + x]))
}

fn size_of(rules: &Numbers, level: u32) -> i32 {
    rules.tile << (rules.levels - 1 - level)
}

/// The exact level of a lamp's tile.
fn level_of(rules: &Numbers, importance: f64, scale: f64, cone: Option<f64>) -> f64 {
    if importance <= 0.0 {
        return f64::INFINITY;
    }
    let level = ((rules.nearest / (importance * scale)).log2() + rules.first).max(0.0);
    let less = cone.map_or(0.0, |cos| {
        let opening = 2.0 * cos.clamp(-1.0, 1.0).acos();
        ((opening - rules.wide) / rules.narrowing).clamp(0.0, 1.0)
    });
    level + less
}

/// What the picture's fullness asks for. *free*: its free part.
fn wanted_scale(rules: &Numbers, mut scale: f64, free: f64, losses: f64) -> f64 {
    let Numbers { half, crowded, roomy, .. } = *rules;
    if free < crowded {
        scale = (1.0 - free / crowded) * half + free / crowded * scale;
    }
    let lost = (losses / rules.losses).min(1.0); // more would turn the scale around
    scale = (1.0 - lost) * scale + lost * half;
    if free > half {
        let room = (free - half) / half;
        scale = (1.0 - room) * scale + room * roomy;
    }
    scale
}

/// The tiles of a scene's lamps; a lamp keeps its tile while that is near the level it asks for.
pub struct Plan {
    rules: Numbers,
    scale: f64,
    atlas: Atlas,
    pub tiles: HashMap<usize, Tile>,
    /// Who keeps its tile only while its shadow goes away.
    pub going: BTreeSet<usize>,
    shapes: HashMap<usize, [i32; 2]>,
}

impl Plan {
    pub fn new(rules: &Numbers) -> Self {
        let (tiles, shapes) = (HashMap::new(), HashMap::new());
        Self {
            rules: *rules,
            scale: rules.scale,
            atlas: Atlas::new(rules),
            tiles,
            going: BTreeSet::new(),
            shapes,
        }
    }

    /// Choose the tiles for *lamps*, seen from *eye*. *seen*: whose shadow is still there; it goes away slowly, and the
    /// tile stays until then (0x14247d7d3 to 0x14247d84e).
    pub fn settle(&mut self, lamps: &[Asks], eye: [f64; 3], seen: &BTreeSet<usize>) {
        let mut ranked: Vec<(f64, Asks)> =
            lamps.iter().map(|own| (self.importance(own, eye), *own)).collect();
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
        let shapes: HashMap<_, _> =
            lamps.iter().map(|own| (own.key, own.shape(&self.rules))).collect();
        let mut gone: Vec<usize> = self.tiles.keys().copied().collect();
        gone.retain(|key| shapes.get(key) != self.shapes.get(key));
        gone.sort_unstable();
        gone.into_iter().for_each(|key| self.release(key));
        self.shapes = shapes;
        let kept = (-self.rules.per_second * STEP).exp();
        for _ in 0..MOST_STEPS {
            let changed = self.step(&ranked, seen);
            let free = self.atlas.free_share(&self.rules);
            let target = wanted_scale(&self.rules, self.scale, free, self.atlas.losses);
            let scale = (1.0 - kept) * target + kept * self.scale;
            let still = !changed && (scale - self.scale).abs() < SAME * scale;
            self.scale = scale;
            if still {
                break;
            }
        }
    }

    pub fn importance(&self, own: &Asks, eye: [f64; 3]) -> f64 {
        let away = (0..3).map(|at| (own.place[at] - eye[at]).powi(2)).sum::<f64>().sqrt();
        own.seen * own.reach / ((away - own.reach).max(0.0) * self.rules.fall + 1.0)
    }

    /// One frame of the game: true when a tile changed.
    fn step(&mut self, ranked: &[(f64, Asks)], seen: &BTreeSet<usize>) -> bool {
        self.atlas.losses = 0.0;
        self.going.clear();
        let (mut asking, before) = (Vec::new(), self.tiles.clone());
        for (importance, own) in ranked {
            let tile = self.tiles.get(&own.key).copied();
            if tile.is_none() && (*importance <= self.rules.least || !own.is_wanted) {
                continue;
            }
            let exact = match own.is_wanted {
                true => level_of(&self.rules, *importance, self.scale, own.cone),
                false => f64::INFINITY,
            };
            if tile.is_some_and(|tile| (exact - f64::from(tile.level)).abs() < self.rules.keep) {
                continue;
            }
            let level = (exact.min(self.rules.levels.into()) + 0.5) as u32;
            if tile.is_some() && level >= self.rules.levels && seen.contains(&own.key) {
                self.going.insert(own.key);
                continue;
            }
            if tile.is_some() {
                self.release(own.key);
            }
            if level < self.rules.levels {
                asking.push((own, level));
            }
        }
        for (own, level) in asking {
            if let Some(tile) = self.atlas.take(&self.rules, level, own.shape(&self.rules)) {
                self.tiles.insert(own.key, tile);
            }
        }
        self.tiles != before
    }

    fn release(&mut self, key: usize) {
        if let Some((tile, shape)) = self.tiles.remove(&key).zip(self.shapes.get(&key)) {
            self.atlas.give(tile, *shape);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULES: Numbers = Numbers {
        scale: 2.0,
        least: 0.25,
        fall: 0.04,
        keep: 0.8,
        faces_a_frame: 8,
        lamps_a_frame: 4,
        squares_a_frame: 12,
        moving: 0.8,
        beyond: 1.5,
        slack: 1e-4,
        levels: 3,
        cube: [3, 2],
        tile: 128,
        atlas: 4096,
        nearest: 5.0,
        first: 1.0,
        wide: 1.0,
        narrowing: 1.0,
        cell_share: 1.0 / 1024.0,
        crowded: 0.2,
        half: 0.5,
        losses: 100.0,
        roomy: 2.0,
        per_second: 1.0,
        fades: [[0.5; 2]; 2],
        steep: 3.0,
    };

    #[test]
    fn no_tiles_lie_on_each_other_and_all_come_back() {
        let mut plan = Plan::new(&RULES);
        let lamp = |key: usize| {
            let cone = (key % 3 == 0).then_some(0.7);
            Asks {
                key,
                place: [key as f64, 0.0, 0.0],
                reach: 1.0 + key as f64 % 7.0,
                cone,
                seen: 1.0,
                is_wanted: true,
            }
        };
        let lamps: Vec<Asks> = (0..200).map(lamp).collect();
        plan.settle(&lamps, [0.0; 3], &BTreeSet::new());
        assert!(!plan.tiles.is_empty());
        let mut taken = BTreeSet::new();
        for (key, own) in &plan.tiles {
            let [across, down] =
                lamps[*key].shape(&RULES).map(|own_count| own_count * own.size / 128);
            for tile in each([own.at[1] / 128, own.at[0] / 128], [across, down]) {
                assert!(tile.iter().all(|at| (0..32).contains(at)));
                assert!(taken.insert(tile));
            }
        }
        // Nobody is wanted any more; whose shadow is seen keeps its tile until that is gone.
        let first = *plan.tiles.keys().min().unwrap();
        let away: Vec<Asks> = lamps.iter().map(|own| Asks { is_wanted: false, ..*own }).collect();
        plan.settle(&away, [0.0; 3], &BTreeSet::from([first]));
        assert!(plan.tiles.len() == 1 && plan.going.contains(&first));
        plan.settle(&lamps, [0.0; 3], &BTreeSet::from([first]));
        assert!(plan.tiles.len() > 1 && plan.going.is_empty());
        plan.settle(&[], [0.0; 3], &BTreeSet::new());
        assert_eq!(plan.atlas.free[0].len(), 64);
    }
}
