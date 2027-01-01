//! What a lamp cannot reach need not be drawn into its shadow map. The map cuts it off anyway: the shader (lamp_shadows_117.glsl)
//! clips each face at its four sides and behind its reach, and the shipped bias pushes a corner only straight away from
//! the lamp. So leaving it out beforehand changes no map.
//!
//! Known is where a thing is that stands still, hangs on bones or has a place of its own (u_places). Flying pieces, which
//! a shader moves, and what is written anew on bones are always drawn.
//!
//! What the wind moves (plants, sheets that ripple) stands still for the lamps of Anno 117, as in the game: both calls are
//! taken out of `vsLocalShadow` in the shipped include/model_footer.fxh. For the sun it sways, and there nobody knows
//! where it is.
use std::collections::BTreeMap;
use std::ops::Range;

use crate::cores::each_of;
use crate::scene::{Block, Corners, Simpler};

const NO_BONE: usize = usize::MAX;
const SLACK: f64 = 0.01; // metres, for the card's smaller numbers
const STAYS: f64 = 1e-4; // metres that are no movement, but the last digits of a pose
/// a_wind1, whose second number is how a corner sways; plant_wind lets those of the kinds 0 and 8 stand, and 7 are pieces
/// that fly.
const SWAYS: u32 = 6;
const STANDS: [f32; 2] = [0.0, 8.0];
const FLIES: f32 = 7.0;
/// a_shifts of a corner: joint, ground, piece, place.
const SHIFTS: u32 = 9;
/// Of the shader's further joints and weights, in pairs.
const MORE_JOINTS: [u32; 3] = [10, 12, 14];

/// The number of the first place, as `to_place` in scene.vert counts them.
const FIRST_PLACE: f32 = 2.0;

type Point = [f64; 3];
/// Three rows of the matrix that puts what is posed at a place.
pub type Place = [f32; 12];

/// The lowest and the highest corner.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Room([Point; 2]);

impl Room {
    const NONE: Self = Self([[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]]);

    fn takes(&mut self, at: Point) {
        for (axis, at) in at.into_iter().enumerate() {
            self.0[0][axis] = self.0[0][axis].min(at);
            self.0[1][axis] = self.0[1][axis].max(at);
        }
    }

    /// The room that holds both.
    fn with(mut self, other: &Self) -> Self {
        other.0.into_iter().for_each(|own| self.takes(own));
        self
    }

    fn is_off(&self, was: &Self) -> bool {
        let (own, was) = (self.0.as_flattened(), was.0.as_flattened());
        own.iter().zip(was).any(|(own, was)| (own - was).abs() > STAYS)
    }

    fn middle_and_half(&self) -> [Point; 2] {
        let [low, high] = self.0;
        [
            std::array::from_fn(|axis| 0.5 * (low[axis] + high[axis])),
            std::array::from_fn(|axis| 0.5 * (high[axis] - low[axis])),
        ]
    }

    /// The room that holds it at that *place*.
    fn put(&self, place: &Place) -> Self {
        let ([middle, half], own) = (self.middle_and_half(), place.map(f64::from));
        let row = |axis: usize| &own[4 * axis..][..4];
        let at = |axis: usize| {
            let own = row(axis);
            own[0] * middle[0] + own[1] * middle[1] + own[2] * middle[2] + own[3]
        };
        let wide = |axis: usize| {
            let own = row(axis);
            own[0].abs() * half[0] + own[1].abs() * half[1] + own[2].abs() * half[2]
        };
        Self([
            std::array::from_fn(|axis| at(axis) - wide(axis)),
            std::array::from_fn(|axis| at(axis) + wide(axis)),
        ])
    }
}

/// What hangs on one bone, in the card's numbers and four beside each other, for the processor.
#[derive(Clone, Copy)]
struct Hung {
    bone: usize,
    middle: [f32; 4],
    half: [f32; 4],
}

impl Hung {
    fn of(&(bone, room): &(usize, Room)) -> Self {
        let [middle, half] =
            room.middle_and_half().map(|own| [own[0] as f32, own[1] as f32, own[2] as f32, 0.0]);
        Self { bone, middle, half }
    }
}

/// The room around all that is *hung*, on the *bones* from *shift* on.
fn around(hung: &[Hung], bones: &[[f32; 16]], shift: usize) -> Room {
    let (mut low, mut high) = ([f32::INFINITY; 4], [f32::NEG_INFINITY; 4]);
    for Hung { bone, middle, half } in hung {
        // A corner on no bone, or on one that is not there, stays as it was made.
        let bone = (*bone != NO_BONE).then(|| bones.get(bone + shift)).flatten();
        let (at, wide) = match bone {
            None => (*middle, *half),
            Some(own) => {
                let at: [f32; 4] = std::array::from_fn(|k| {
                    own[k] * middle[0]
                        + own[4 + k] * middle[1]
                        + own[8 + k] * middle[2]
                        + own[12 + k]
                });
                let wide: [f32; 4] = std::array::from_fn(|k| {
                    own[k].abs() * half[0] + own[4 + k].abs() * half[1] + own[8 + k].abs() * half[2]
                });
                (at, wide)
            }
        };
        for k in 0..4 {
            let (from, to) = (at[k] - wide[k], at[k] + wide[k]);
            low[k] = if from < low[k] { from } else { low[k] };
            high[k] = if to > high[k] { to } else { high[k] };
        }
    }
    Room([low, high].map(|own| [own[0], own[1], own[2]].map(f64::from)))
}

/// What is drawn into a map (0x142485740: 1, 0 and 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum What {
    Still,
    Moving,
    All,
}

/// One face of a lamp's map.
#[derive(Clone, Copy, Debug)]
pub struct Sees {
    pub place: Point,
    pub reach: f64,
    /// To the side, up and away; None: a cone, of which only the reach counts here.
    pub axes: Option<[Point; 3]>,
    /// Of a cone: how far its map, a square, goes to each side for each metre away.
    pub wide: f64,
    pub what: What,
}

impl Sees {
    fn meets(&self, room: &Room) -> bool {
        let [middle, half] = room.middle_and_half();
        let from: Point = std::array::from_fn(|axis| middle[axis] - self.place[axis]);
        // Most are far away: outside the cube that holds the whole pyramid.
        let around = self.reach * 3.0_f64.sqrt() * self.wide.max(1.0) + SLACK;
        if (0..3).any(|axis| from[axis].abs() - half[axis] > around) {
            return false;
        }
        let dot = |a: &Point, b: &Point| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        // Whether some of the room is on the side that *way* points to, from *start* on.
        let some = |way: Point, start: f64| {
            let wide: f64 = (0..3).map(|axis| way[axis].abs() * half[axis]).sum();
            dot(&way, &from) + wide + SLACK >= start
        };
        let Some([x, y, away]) = self.axes else {
            let farthest = self.reach * (1.0 + 2.0 * self.wide * self.wide).sqrt() + SLACK;
            let gap = |axis: usize| (from[axis].abs() - half[axis]).max(0.0).powi(2);
            return (0..3).map(gap).sum::<f64>() <= farthest * farthest;
        };
        let mixed = |side: Point, by: f64| std::array::from_fn(|axis| away[axis] + by * side[axis]);
        some(away.map(|own| -own), -self.reach)
            && [(x, 1.0), (x, -1.0), (y, 1.0), (y, -1.0)]
                .iter()
                .all(|&(side, by)| some(mixed(side, by), 0.0))
    }
}

/// What a camera shows: the four sides of its picture and the plane before it, each as the numbers by which the dots
/// inside are not below 0. Both games leave out the objects beside the picture (`CVisibilityTree`,
/// `ModelGPUCull_VisibilityCull`); here each part of the one object is asked, which no picture shows.
#[derive(Clone, Copy, Debug)]
pub struct InPicture([[f64; 4]; 5]);

/// Metres around a room that count too: a shader pulls some things toward the camera.
const BESIDE: f64 = 0.25;

impl InPicture {
    /// *into*: from the scene into the picture, column by column.
    pub fn of(into: &[f64; 16]) -> Self {
        let row = |axis: usize| [into[axis], into[4 + axis], into[8 + axis], into[12 + axis]];
        let with = |axis: usize, by: f64| {
            let (own, all) = (row(axis), row(3));
            std::array::from_fn(|at| all[at] + by * own[at])
        };
        Self([with(0, 1.0), with(0, -1.0), with(1, 1.0), with(1, -1.0), with(2, 1.0)])
    }

    fn holds(&self, room: &Room) -> bool {
        let [middle, half] = room.middle_and_half();
        self.0.iter().all(|own| {
            let at = own[3] + (0..3).map(|axis| own[axis] * middle[axis]).sum::<f64>();
            at + (0..3).map(|axis| own[axis].abs() * (half[axis] + BESIDE)).sum::<f64>() >= 0.0
        })
    }

    /// Whether no corner of the room is beside the picture.
    fn holds_whole(&self, room: &Room) -> bool {
        let [middle, half] = room.middle_and_half();
        self.0.iter().all(|own| {
            let at = own[3] + (0..3).map(|axis| own[axis] * middle[axis]).sum::<f64>();
            at - (0..3).map(|axis| own[axis].abs() * half[axis]).sum::<f64>() >= 0.0
        })
    }
}

/// A room as the card gets it: its low corner, 1 or 0: whether anybody knows it, its high corner.
pub type Boxed = [f32; 8];

/// Where the corners of a block are in rest, by the bone they hang on. None: nobody knows.
type Rests = Option<Vec<(usize, Room)>>;

/// What puts a thing where it is.
#[derive(Clone, Copy)]
enum Stands {
    /// Its own bones, from that one on.
    On(usize),
    /// The bones of the figure and one of the `homes`.
    At(usize),
    Unknown,
}

#[derive(Default)]
pub struct Reach {
    rests: Vec<Rests>,
    /// Which blocks the wind moves.
    sways: Vec<bool>,
    /// The same for `around`; nothing where nobody knows.
    hung: Vec<Vec<Hung>>,
    /// The places of the people.
    homes: Vec<Place>,
    /// The numbers of the corners of each block, from the first to the last.
    spans: Vec<Range<u32>>,
    /// The first of its things in `now`; a block without copies is one thing.
    first: Vec<usize>,
    stands: Vec<Stands>,
    /// Where each thing is in this picture. None: nobody knows.
    now: Vec<Option<Room>>,
    /// The room of all of them when all were looked at.
    whole: Option<Room>,
    /// Which things have moved since the model is there. CLOSE: the game asks whether a part has an animation or hangs
    /// on a node that moves (0x1424857f2, 0x142325840), so it knows before the first step.
    moves: Vec<bool>,
    /// Where the bones of each thing were, for that.
    was: Vec<Option<Room>>,
    /// The bones of the last `stand`; none: all things are looked at.
    before: Vec<[f32; 16]>,
    /// How many bones before each one lie elsewhere than they did there.
    turned: Vec<u32>,
}

impl Reach {
    /// *corners*: with the copies that the *blocks* name.
    pub fn new(corners: &Corners, blocks: &[Block], simpler: &Simpler) -> Self {
        let mut own = Self::default();
        let levels: BTreeMap<usize, &[Range<u32>; 4]> =
            simpler.levels.iter().map(|own| (own.0, &own.1)).collect();
        let streams = Streams::new(corners, simpler);
        let found =
            each_of(blocks.len(), corners.first_like.len() + simpler.first_like.len(), || {
                let mut seen = vec![0; streams.count + streams.simpler]; // the last block, from 1 on, that had the corner
                let (streams, levels) = (&streams, &levels);
                move |at| {
                    let block = &blocks[at];
                    let list = &corners.first_like
                        [block.corners.start as usize..block.corners.end as usize];
                    let span = list
                        .iter()
                        .fold((u32::MAX, 0), |(low, high), &own| (low.min(own), high.max(own + 1)));
                    let span = span.0..span.1;
                    let behind = levels.get(&at).into_iter().flat_map(|own| own.iter());
                    let behind = behind
                        .flat_map(|own| &simpler.first_like[own.start as usize..own.end as usize]);
                    let used = list.iter().map(|&own| own as usize);
                    let used = used.chain(behind.map(|&own| own as usize + streams.count));
                    let first = |own: &usize| {
                        seen.get_mut(*own)
                            .is_none_or(|own| std::mem::replace(own, at + 1) != at + 1)
                    };
                    (rests(streams, used.filter(first)), span)
                }
            });
        for (block, ((rests, sways), span)) in blocks.iter().zip(found) {
            own.sways.push(sways);
            own.hung.push(rests.iter().flatten().map(Hung::of).collect());
            own.rests.push(rests);
            own.spans.push(span);
            own.first.push(own.stands.len());
            match &block.copies {
                None => own.stands.push(Stands::On(0)),
                Some(range) => {
                    let copies = &corners.copies[range.start as usize..range.end as usize];
                    own.stands.extend(copies.iter().map(|&[joint, _, _, place]| {
                        if joint < 0.0 {
                            Stands::Unknown
                        } else if place < FIRST_PLACE - 0.5 {
                            Stands::On((joint + 0.5) as usize)
                        } else {
                            Stands::At((place - FIRST_PLACE + 0.5) as usize)
                        }
                    }));
                }
            }
        }
        own.first.push(own.stands.len());
        own.moves = vec![false; own.stands.len()];
        own.was = vec![None; own.stands.len()];
        own
    }

    /// Where the people are, as u_places has it.
    pub fn live(&mut self, homes: &[Place]) {
        self.homes = homes.to_vec();
    }

    /// The corners from *first* on are written anew, *each* so many of the *numbers*: they are somewhere in a room that
    /// only grows, or, on bones, nobody knows where.
    pub fn rewritten(&mut self, first: u32, numbers: &[f32], each: usize) {
        let last = first + (numbers.len() / each) as u32;
        for (at, (span, rests)) in self.spans.iter().zip(&mut self.rests).enumerate() {
            if span.start >= last || first >= span.end {
                continue;
            }
            match rests.as_deref_mut() {
                Some([(NO_BONE, room)]) => {
                    let own = span.start.max(first)..span.end.min(last);
                    for corner in own.map(|own| (own - first) as usize * each) {
                        let place = [0, 1, 2].map(|axis| f64::from(numbers[corner + axis]));
                        room.takes(place);
                    }
                }
                _ => *rests = None,
            }
            self.hung[at] = rests.iter().flatten().map(Hung::of).collect();
            self.moves[self.first[at]..self.first[at + 1]].fill(true);
            self.before.clear();
        }
    }

    /// Which *bones* lie elsewhere than at the last call, for `turned`. False: nothing to compare them with.
    fn turns(&mut self, bones: &[[f32; 16]]) -> bool {
        let keeps = !bones.is_empty() && self.before.len() == bones.len();
        if keeps {
            self.turned.clear();
            self.turned.push(0);
            let mut many = 0;
            self.turned.extend(self.before.iter().zip(bones).map(|(was, own)| {
                many += u32::from(was != own);
                many
            }));
        }
        self.before.clear();
        self.before.extend_from_slice(bones);
        keeps
    }

    /// Where all of them are, with their *bones* there. Whether one moves that never did before. (Several cores at once
    /// gained nothing: 0.28 ms instead of 0.29 for 43,200 boxes, 2026-12-26.)
    pub fn stand(&mut self, bones: &[[f32; 16]]) -> bool {
        let keeps = self.turns(bones);
        self.now.resize(self.stands.len(), None);
        let mut begins = false;
        for (at, rests) in self.rests.iter().enumerate() {
            let hung = &self.hung[at];
            // All copies of a figure with places of their own move as it does.
            let mut figure: Option<Option<Room>> = None;
            let own = hung.iter().map(|own| own.bone).filter(|&own| own != NO_BONE);
            let own =
                own.fold((usize::MAX, 0), |(low, high), bone| (low.min(bone), high.max(bone + 1)));
            let own = own.0..own.1;
            for thing in self.first[at]..self.first[at + 1] {
                let stands = &self.stands[thing];
                // What hangs on bones that lie as they did is where it was.
                if let (true, Stands::On(shift)) = (keeps, stands) {
                    let place = |bone: usize| self.turned[(bone + shift).min(bones.len())];
                    if own.is_empty() || place(own.start) == place(own.end) {
                        continue;
                    }
                }
                let mut shared = || {
                    *figure.get_or_insert_with(|| rests.as_ref().map(|_| around(hung, bones, 0)))
                };
                let now = match stands {
                    Stands::On(shift) => rests.as_ref().map(|_| around(hung, bones, *shift)),
                    Stands::At(home) => {
                        self.homes.get(*home).and_then(|home| Some(shared()?.put(home)))
                    }
                    Stands::Unknown => None,
                };
                if !self.moves[thing] {
                    let here = now.or_else(&mut shared);
                    let was = std::mem::replace(&mut self.was[thing], here);
                    if was.zip(here).is_some_and(|(was, here)| was.is_off(&here)) {
                        (self.moves[thing], begins) = (true, true);
                    }
                }
                self.now[thing] = now;
            }
        }
        if !keeps {
            self.whole = self.now.iter().flatten().copied().reduce(|all, own| all.with(&own));
        }
        begins
    }

    /// Whether something of the *block* has moved since the model is there, sways or nobody knows.
    pub fn has_moved(&self, block: usize) -> bool {
        if self.sways.get(block).is_some_and(|&sways| sways) {
            return true;
        }
        let own = self.first.get(block).zip(self.first.get(block + 1));
        own.is_none_or(|(&from, &to)| {
            (from..to).any(|at| self.moves[at] || self.now.get(at).is_none_or(Option::is_none))
        })
    }

    /// Whether something that moves is where the lamp there may shine: the boxes of both meet (0x14247dc60).
    pub fn is_touched(&self, place: Point, reach: f64) -> bool {
        let near = |own: &Room| {
            (0..3).all(|k| own.0[0][k] <= place[k] + reach && own.0[1][k] >= place[k] - reach)
        };
        self.now.iter().zip(&self.moves).any(|(now, &moves)| moves && now.as_ref().is_none_or(near))
    }

    /// Whether *face* sees something of that copy of the *block*.
    pub fn is_seen(&self, block: usize, copy: usize, face: &Sees) -> bool {
        let at = self.first.get(block).map(|own| own + copy);
        let moves = at.and_then(|at| self.moves.get(at)).copied().unwrap_or_default();
        if matches!((face.what, moves), (What::Still, true) | (What::Moving, false)) {
            return false;
        }
        at.and_then(|at| self.now.get(at))
            .and_then(Option::as_ref)
            .is_none_or(|own| face.meets(own))
    }

    /// Whether the *picture* may show something of the *block*: also when nobody knows where it is.
    pub fn is_in(&self, block: usize, picture: &InPicture) -> bool {
        if self.sways.get(block).is_none_or(|&sways| sways) {
            return true;
        }
        let own = self.now.get(self.first[block]..self.first[block + 1]);
        own.is_none_or(|own| {
            own.iter().any(|own| own.as_ref().is_none_or(|own| picture.holds(own)))
        })
    }

    /// Whether the *picture* shows the whole object, as far as anybody knows without looking for each thing anew.
    pub fn is_whole_in(&self, picture: &InPicture) -> bool {
        self.whole.as_ref().is_some_and(|own| picture.holds_whole(own))
    }

    /// The room of that copy of the *block* for the sun, in whose shadow it sways.
    pub fn boxed(&self, block: usize, copy: usize) -> Boxed {
        if self.sways.get(block).is_some_and(|&sways| sways) {
            return [0.0; 8];
        }
        let at = self.first.get(block).map(|own| own + copy);
        let own = at.and_then(|at| self.now.get(at)).and_then(Option::as_ref);
        own.map_or([0.0; 8], |Room([[x, y, z], [right, up, far]])| {
            let low = [*x, *y, *z].map(|own| (own - SLACK) as f32);
            let high = [*right, *up, *far].map(|own| (own + SLACK) as f32);
            [low[0], low[1], low[2], 1.0, high[0], high[1], high[2], 0.0]
        })
    }

    /// How many things there are, and of how many nobody knows where they are.
    #[cfg(test)]
    fn counts(&self) -> [usize; 2] {
        [self.now.len(), self.now.iter().filter(|own| own.is_none()).count()]
    }
}

/// Where one attribute of the corners is.
struct Kept<'a> {
    numbers: &'a [f32],
    /// Of the simpler ones; None: they do not have it.
    simpler: Option<&'a [f32]>,
    each: usize,
    from: usize,
    parts: usize,
}

/// The attributes that tell where a corner is.
struct Streams<'a> {
    corners: &'a Corners<'a>,
    /// The simpler ones; their numbers follow those of `Corners`.
    behind: &'a [f32],
    count: usize,
    simpler: usize,
    sways: Option<Kept<'a>>,
    shifts: Option<Kept<'a>>,
    more: Vec<[Kept<'a>; 2]>,
}

impl<'a> Streams<'a> {
    fn new(corners: &'a Corners<'a>, simpler: &'a Simpler) -> Self {
        let find = |wanted: u32| {
            corners.more.iter().enumerate().find_map(|(at, stream)| {
                let place = stream.attributes.iter().position(|own| own.0 == wanted)?;
                Some(Kept {
                    numbers: stream.numbers,
                    simpler: simpler.more.get(at).map(Vec::as_slice),
                    each: stream.each(),
                    from: stream.attributes[..place].iter().map(|own| usize::from(own.1)).sum(),
                    parts: usize::from(stream.attributes[place].1),
                })
            })
        };
        let pair = |at: u32| Some([find(at)?, find(at + 1)?]);
        Self {
            corners,
            behind: &simpler.numbers,
            count: corners.numbers.len() / corners.each(),
            simpler: simpler.numbers.len() / corners.each(),
            sways: find(SWAYS),
            shifts: find(SHIFTS),
            more: MORE_JOINTS.into_iter().filter(|_| corners.skinned).filter_map(pair).collect(),
        }
    }

    /// The numbers that an attribute has at a corner.
    fn at(&self, own: &Kept<'a>, corner: usize) -> Option<&'a [f32]> {
        let (numbers, corner) = match corner.checked_sub(self.count) {
            None => (own.numbers, corner),
            Some(corner) => (own.simpler?, corner),
        };
        let first = corner * own.each + own.from;
        numbers.get(first..first + own.parts)
    }
}

/// Where the *used* corners are in rest, by bone, and whether the wind moves one of them. Those from the number of
/// `Corners` on are the simpler ones.
fn rests(streams: &Streams, used: impl Iterator<Item = usize>) -> (Rests, bool) {
    const UNKNOWN: (Rests, bool) = (None, false);
    let (each, skinned) = (streams.corners.each(), streams.corners.skinned);
    let mut found: BTreeMap<usize, Room> = BTreeMap::new();
    let mut still = Room::NONE; // what hangs on no bone
    let mut sways = false;
    for corner in used {
        let own = match corner.checked_sub(streams.count) {
            None => streams.corners.numbers.get(corner * each..(corner + 1) * each),
            Some(corner) => streams.behind.get(corner * each..(corner + 1) * each),
        };
        let Some(own) = own else { return UNKNOWN };
        let of = |kept: &Option<Kept>, number: usize| {
            kept.as_ref().and_then(|kept| streams.at(kept, corner)?.get(number).copied())
        };
        match of(&streams.sways, 1) {
            Some(FLIES) => return UNKNOWN,
            kind => sways |= kind.is_some_and(|kind| !STANDS.contains(&kind)),
        }
        if of(&streams.shifts, 3).is_some_and(|place| place >= 1.5) {
            return UNKNOWN;
        }
        let place = [own[0], own[1], own[2]].map(f64::from);
        let mut hangs = false;
        if skinned {
            let shift = of(&streams.shifts, 0).unwrap_or(0.0);
            let more = streams.more.iter();
            let more = more.filter_map(|[joints, weights]| {
                streams.at(joints, corner).zip(streams.at(weights, corner))
            });
            for (joints, weights) in std::iter::once((&own[8..12], &own[12..16])).chain(more) {
                for (&joint, _) in joints.iter().zip(weights).filter(|own| *own.1 > 0.0) {
                    if joint + shift < 0.0 {
                        return UNKNOWN;
                    }
                    hangs = true;
                    found.entry((joint + shift + 0.5) as usize).or_insert(Room::NONE).takes(place);
                }
            }
        }
        if !hangs {
            still.takes(place);
        }
    }
    if still != Room::NONE {
        found.insert(NO_BONE, still);
    }
    (Some(found.into_iter().collect()), sways)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Stream;

    const FACE: Sees = Sees {
        place: [0.0; 3],
        reach: 5.0,
        axes: Some([[0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]]),
        wide: 1.0,
        what: What::All,
    };

    fn room(at: Point, half: f64) -> Room {
        Room([at.map(|own| own - half), at.map(|own| own + half)])
    }

    #[test]
    fn a_picture_shows_what_is_before_the_camera_and_not_beside_it() {
        // The camera stands at 0 and looks along -z; the picture is as wide as it is far away, to each side.
        let into =
            [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, -1.0, -1.0, 0.0, 0.0, -0.2, 0.0];
        let own = InPicture::of(&into);
        for (at, half, seen) in [
            ([0.0, 0.0, -9.0], 0.5, true),
            ([0.0, 0.0, 9.0], 0.5, false), // behind the camera
            ([12.0, 0.0, -9.0], 0.5, false),
            ([0.0, -12.0, -9.0], 0.5, false),
            ([12.0, 0.0, -9.0], 3.0, true), // a part of it is in
            ([0.0, 0.0, 9.0], 50.0, true),  // the camera is in it
            ([0.0, 0.0, -9e5], 0.5, true),  // far away
        ] {
            assert_eq!(own.holds(&room(at, half)), seen, "{at:?} {half}");
        }
        for (at, half, whole) in [
            ([0.0, 0.0, -9.0], 0.5, true),
            ([9.0, 0.0, -9.0], 0.5, false), // half of it is beside the picture
            ([0.0, 0.0, 9.0], 50.0, false), // the camera is in it
            ([0.0, 0.0, 9.0], 0.5, false),
        ] {
            assert_eq!(own.holds_whole(&room(at, half)), whole, "{at:?} {half}");
        }
        assert!(!own.holds_whole(&Room::NONE), "a room without corners is nowhere");
        assert!(!Reach::default().is_whole_in(&own), "nobody has looked yet");
        let both = room([1.0; 3], 1.0).with(&room([5.0, 0.0, -2.0], 0.5));
        assert_eq!(both.0, [[0.0, -0.5, -2.5], [5.5, 2.0, 2.0]]);
    }

    #[test]
    fn a_face_sees_what_is_before_it() {
        for (at, half, seen) in [
            ([3.0, 0.0, 0.0], 0.5, true),
            ([-3.0, 0.0, 0.0], 0.5, false), // behind the lamp
            ([7.0, 0.0, 0.0], 0.5, false),  // too far
            ([7.0, 0.0, 0.0], 2.5, true),
            ([2.0, 4.0, 0.0], 0.5, false), // beside it
            ([2.0, 2.4, 0.0], 0.5, true),  // its corner is
        ] {
            assert_eq!(FACE.meets(&room(at, half)), seen, "{at:?} {half}");
        }
        let cone = Sees { axes: None, wide: 0.0, ..FACE };
        assert!(cone.meets(&room([-5.2, 0.0, 0.0], 0.5)));
        assert!(!cone.meets(&room([-6.0, 0.0, 0.0], 0.5)));
    }

    /// Every point that a face shows is in a room that it meets.
    #[test]
    fn nothing_that_is_shown_is_left_out() {
        let mut next = 7_u64;
        let mut some = || {
            next = next.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (next >> 40) as f64 / (1_u64 << 24) as f64 * 16.0 - 8.0
        };
        let mut shown = 0;
        for _ in 0..20_000 {
            let (at, half) = ([some(), some(), some()], some().abs() * 0.3);
            let point: Point = at.map(|own| own + some() / 8.0 * half);
            let is_shown =
                point[0] <= 5.0 && point[1].abs() <= point[0] && point[2].abs() <= point[0];
            shown += u32::from(is_shown);
            assert!(!is_shown || FACE.meets(&room(at, half)), "{point:?} in {at:?} {half}");
        }
        assert!(shown > 100);
    }

    #[test]
    fn things_go_with_their_bones_and_plants_stand_for_lamps_alone() {
        let corner = |x: f32| {
            let mut own = [0.0_f32; 16];
            (own[0], own[12]) = (x, 1.0);
            own
        };
        let numbers = [corner(0.0), corner(1.0), corner(2.0)].concat();
        let copies = [[0.0; 4], [1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 2.0]];
        let sways = |kind: f32| [[0.0, kind, 1.0, 0.0]; 3].concat();
        let make = |sway: &[f32]| {
            let more = [Stream { numbers: sway, attributes: &[(SWAYS, 4)] }];
            let corners = Corners {
                skinned: true,
                numbers: &numbers,
                first_like: &[0, 1, 2],
                more: &more,
                copies: &copies,
            };
            let block = Block { corners: 0..3, copies: Some(0..3), ..Block::default() };
            Reach::new(&corners, &[block], &Simpler::default())
        };
        let bone = |x: f32| {
            let mut own = [0.0; 16];
            (own[0], own[5], own[10], own[15], own[12]) = (1.0, 1.0, 1.0, 1.0, x);
            own
        };
        let mut own = make(&sways(0.0));
        own.stand(&[bone(1.0), bone(20.0)]);
        assert_eq!([0, 1, 2].map(|copy| own.is_seen(0, copy, &FACE)), [true, false, true]);
        assert_eq!(own.counts(), [3, 1]); // the third has a place that nobody told
        // The second went from 21 to 2, the third moves as the first does.
        assert!(!own.stand(&[bone(1.0), bone(20.0)]));
        assert!(own.stand(&[bone(1.0), bone(1.0)]));
        let [still, moving] = [What::Still, What::Moving].map(|what| Sees { what, ..FACE });
        assert_eq!([0, 1, 2].map(|copy| own.is_seen(0, copy, &still)), [true, false, true]);
        assert_eq!([0, 1, 2].map(|copy| own.is_seen(0, copy, &moving)), [false, true, false]);
        assert!(own.is_touched([0.0; 3], 5.0) && !own.is_touched([40.0, 0.0, 0.0], 5.0));
        own.rewritten(2, &[0.0; 16], 16); // on bones: nobody knows where
        own.stand(&[bone(20.0), bone(20.0)]);
        assert!(own.is_seen(0, 0, &FACE) && own.is_touched([40.0, 0.0, 0.0], 5.0));
        let mut lives = make(&sways(0.0));
        // The figure is at 1 to 3; a quarter round it lies along z, 30 away.
        lives.live(&[[0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 30.0]]);
        lives.stand(&[bone(1.0), bone(20.0)]);
        assert_eq!(lives.now[2], Some(Room([[0.0, 0.0, 27.0], [0.0, 0.0, 29.0]])));
        assert_eq!((lives.counts(), lives.is_seen(0, 2, &FACE)), ([3, 0], false));
        assert!(lives.is_seen(0, 2, &Sees { place: [0.0, 0.0, 28.0], ..FACE }));
        let mut plant = make(&sways(4.0));
        plant.stand(&[bone(20.0), bone(20.0)]);
        assert!(!plant.is_seen(0, 0, &FACE) && !plant.is_touched([0.0; 3], 5.0));
        assert!(plant.has_moved(0) && plant.boxed(0, 0) == [0.0; 8]);
        // Whatever moves: what is kept is what a new one finds.
        let mut kept = make(&sways(0.0));
        for bones in [[1.0, 20.0], [1.0, 20.0], [1.0, 3.0], [7.0, 3.0], [7.0, 3.0], [1.0, 20.0]] {
            let (bones, mut anew) = (bones.map(bone), make(&sways(0.0)));
            kept.stand(&bones);
            anew.stand(&bones);
            assert_eq!(kept.now, anew.now);
        }
        // Without any bone, again and again: most objects have none.
        let mut anew = make(&sways(0.0));
        anew.stand(&[]);
        for _ in 0..2 {
            kept.stand(&[]);
            assert_eq!(kept.now, anew.now);
        }
        kept.stand(&[bone(1.0)]); // the second bone is gone: its corners stay as they were made
        assert_eq!(kept.now[1], Some(Room([[0.0; 3], [2.0, 0.0, 0.0]])));
        let mut flies = make(&sways(FLIES));
        flies.stand(&[bone(20.0), bone(20.0)]);
        assert!(flies.is_seen(0, 0, &FACE));
    }
}
