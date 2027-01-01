//! Every lamp of a scene lights it: the games' clustered shading, the twin of app/lamp_grid.py and
//! rust/picture/src/lamp_cells.rs. Both games give each point only the lamps near it (shipped
//! functions_light.fxh). They cut the camera's view into cells, anew for each picture; here the
//! cells cut the box around the lamps, so turning the camera costs nothing. The shader tests a
//! lamp's reach itself, so any cells give the same light.
//!
//! A lamp that moves is *loose*: it is tested everywhere. One that only trembles, as nearly all torches of Anno 117 do,
//! stays in the cells: they take it for a little larger (`Homes`).
use std::ffi::CStr;
use std::ops::RangeInclusive;

use anno_files::lamp_light::Shining;

use crate::gl::Gl;
use crate::scene::{Settings, Value};

const UNIFORM_BUFFER: u32 = 0x8A11;
const DYNAMIC_DRAW: u32 = 0x88E8;
const MISSING: u32 = u32::MAX;
const BLOCKS: [&CStr; 3] = [c"LampData", c"LampCells", c"LampLists"];
/// constants_light.fxh: 4096 float4, the largest block of DX11.
const BLOCK: usize = 65536;
const EACH: usize = 16; // numbers of a lamp: four vec4
pub const MOST: usize = BLOCK / 4 / EACH;
const MOST_CELLS: usize = BLOCK / 4;
const MOST_LISTED: usize = BLOCK / 2;
const SPARE: f64 = 0.01; // of a cell
const THINNEST: f64 = 1e-4; // metres of a room
const TREMBLES: f64 = 0.1; // metres that a lamp may be off its home
const AGAIN: u32 = 128; // pictures until those that went far are looked at again

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lamp {
    pub shining: Shining,
    pub is_loose: bool,
    /// Its shadow maps, as `lamp_shadows_117::Shadows::tile` has them.
    pub tile: [f64; 3],
}

/// Where a lamp is, and how far it reaches.
type Ball = [f64; 4];

/// The box around the lamps that stand still, in cells.
#[derive(Clone, Debug, Default, PartialEq)]
struct Room {
    low: [f64; 3],
    scale: [f64; 3], // cells a metre
    counts: [usize; 3],
}

impl Room {
    /// The most cells are along the longest side.
    fn around(balls: &[Ball], mut counts: [usize; 3]) -> Self {
        let side = |axis: usize, way: f64| balls.iter().map(move |own| own[axis] + way * own[3]);
        let low: [f64; 3] = std::array::from_fn(|axis| side(axis, -1.0).fold(f64::MAX, f64::min));
        let high: [f64; 3] = std::array::from_fn(|axis| side(axis, 1.0).fold(f64::MIN, f64::max));
        let size: [f64; 3] = std::array::from_fn(|axis| (high[axis] - low[axis]).max(THINNEST));
        counts.sort_unstable_by(|a, b| b.cmp(a));
        let mut order = [0, 1, 2];
        order.sort_by(|&a, &b| size[b].total_cmp(&size[a]));
        let mut own = [1; 3];
        for (axis, count) in order.into_iter().zip(counts) {
            own[axis] = count.max(1);
        }
        let scale = std::array::from_fn(|axis| own[axis] as f64 / size[axis]);
        Self { low, scale, counts: own }
    }

    /// The first and the last cell within *reach* along *axis*.
    fn span(&self, axis: usize, ball: &Ball, reach: f64) -> (usize, usize) {
        let middle = (ball[axis] - self.low[axis]) * self.scale[axis];
        let half = reach * self.scale[axis] + SPARE;
        let last = self.counts[axis] as i64 - 1;
        let cell = |at: f64| (at as i64).min(last).max(0) as usize;
        (cell(middle - half), cell(middle + half))
    }

    /// Each cell within *reach* along *axis*, with the square of how far the lamp is from it.
    fn along(&self, axis: usize, ball: &Ball, reach: f64) -> impl Iterator<Item = (usize, f64)> {
        let (first, last) = self.span(axis, ball, reach);
        let (low, scale, at) = (self.low[axis], self.scale[axis], ball[axis]);
        (first..=last).map(move |cell| {
            let start = low + cell as f64 / scale;
            let away = (start - at).max(at - start - 1.0 / scale).max(0.0);
            (cell, (away * away).min(reach * reach))
        })
    }

    /// The cells that a lamp reaches, some that follow each other at a time.
    fn reached(&self, ball: &Ball, mut each: impl FnMut(RangeInclusive<usize>)) {
        let square = ball[3] * ball[3];
        for (z, away_z) in self.along(2, ball, ball[3]) {
            for (y, away_y) in self.along(1, ball, (square - away_z).sqrt()) {
                let left = (square - away_z - away_y).max(0.0).sqrt();
                let row = self.counts[0] * (y + self.counts[1] * z);
                let (first, last) = self.span(0, ball, left);
                each(row + first..=row + last);
            }
        }
    }

    /// The lamps of all cells, one cell's after another's, and for each cell its first place in
    /// there << 16 | how many it has. None: they are too many.
    fn lists(&self, balls: &[Ball]) -> Option<(Vec<u32>, Vec<u32>)> {
        let mut counts = vec![0_u32; self.counts.iter().product()];
        for ball in balls {
            self.reached(ball, |cells| counts[cells].iter_mut().for_each(|count| *count += 1));
        }
        let many: usize = counts.iter().map(|&count| count as usize).sum();
        if many > MOST_LISTED || counts.len() > MOST_CELLS {
            return None;
        }
        let mut next = 0;
        let mut places: Vec<u32> = Vec::with_capacity(counts.len());
        for count in &counts {
            places.push(next);
            next += count;
        }
        let cells = places.iter().zip(&counts).map(|(first, count)| first << 16 | count).collect();
        let mut listed = vec![0; many];
        for (number, ball) in (0..).zip(balls) {
            self.reached(ball, |cells| {
                for place in &mut places[cells] {
                    listed[*place as usize] = number;
                    *place += 1;
                }
            });
        }
        Some((cells, listed))
    }

    /// With fewer cells while the lists are too long for the shader.
    fn sorted(balls: &[Ball], mut counts: [usize; 3]) -> (Self, Vec<u32>, Vec<u32>) {
        loop {
            let own = Self::around(balls, counts);
            if let Some((cells, listed)) = own.lists(balls) {
                return (own, cells, listed);
            }
            if counts.iter().all(|&count| count <= 1) {
                return Self::default().with_none(); // more than MOST lamps: not possible
            }
            counts = counts.map(|count| (count / 2).max(1));
        }
    }

    fn with_none(self) -> (Self, Vec<u32>, Vec<u32>) {
        (self, Vec::new(), Vec::new())
    }
}

/// Where the cells take each lamp to be. They need no work as long as it stays there.
#[derive(Debug, Default)]
struct Homes {
    /// None: it went too far, so it is tested everywhere.
    own: Vec<Option<Ball>>,
    since: u32,
}

impl Homes {
    fn take(&mut self, lamps: &[Lamp]) {
        self.since += 1;
        let is_old = self.since > AGAIN && self.own.contains(&None);
        if self.own.len() != lamps.len() || is_old {
            (self.own, self.since) = (lamps.iter().map(|own| Some(home(own))).collect(), 0);
            return;
        }
        for (home_of, lamp) in self.own.iter_mut().zip(lamps) {
            match home_of {
                Some(own) if !holds(own, lamp) => {
                    *home_of = (!lamp.is_loose).then(|| home(lamp));
                }
                None if !lamp.is_loose => *home_of = Some(home(lamp)),
                _ => {}
            }
        }
    }
}

fn home(lamp: &Lamp) -> Ball {
    let ([x, y, z], reach) = (lamp.shining.place, lamp.shining.reach);
    [x, y, z, if lamp.is_loose { reach + TREMBLES } else { reach }]
}

/// Whether all that the *lamp* reaches lies in its home, and that is not much too large.
fn holds(own: &Ball, lamp: &Lamp) -> bool {
    let now = home(lamp);
    if !lamp.is_loose {
        return *own == now;
    }
    let away = (0..3).map(|axis| (own[axis] - now[axis]).powi(2)).sum::<f64>().sqrt();
    away + lamp.shining.reach <= own[3] && own[3] <= now[3] + TREMBLES
}

#[derive(Default)]
pub struct Lamps {
    buffers: [u32; 3],
    /// Into how many cells the game cuts its picture.
    counts: [usize; 3],
    homes: Homes,
    still: Vec<Ball>,
    room: Room,
    loose: usize,
    sent: Vec<f32>,
    /// How many were too many for the shader at the last `take`.
    pub left_out: usize,
}

impl Lamps {
    /// *counts*: `lamp_light::cells`. Has to be called in the thread that has the card's context.
    pub fn new(gl: &Gl, counts: [usize; 3]) -> Self {
        let mut own = Self { counts, ..Self::default() };
        gl.makes_buffers(&mut own.buffers);
        for (at, &buffer) in (0..).zip(&own.buffers) {
            gl.glBindBuffer(UNIFORM_BUFFER, buffer);
            gl.makes_room(UNIFORM_BUFFER, BLOCK, DYNAMIC_DRAW);
            gl.glBindBufferBase(UNIFORM_BUFFER, at, buffer);
        }
        own
    }

    /// These shine in the next picture.
    pub fn take(&mut self, gl: &Gl, lamps: &[Lamp]) {
        self.left_out = lamps.len().saturating_sub(MOST);
        let lamps = &lamps[..lamps.len().min(MOST)];
        // The loose ones come first.
        self.homes.take(lamps);
        let homes = &self.homes.own;
        let of = |loose: bool| {
            let own = lamps.iter().zip(homes).filter(move |own| own.1.is_none() == loose);
            own.map(|own| own.0)
        };
        self.loose = of(true).count();
        let numbers: Vec<f32> = of(true).chain(of(false)).flat_map(packed).collect();
        let still: Vec<Ball> = homes.iter().copied().flatten().collect();
        if numbers != self.sent {
            send(gl, self.buffers[0], &numbers);
            self.sent = numbers;
        }
        if still == self.still {
            return;
        }
        self.still = still;
        if self.still.is_empty() {
            self.room = Room::default();
            return;
        }
        let (room, cells, listed) = Room::sorted(&self.still, self.counts);
        self.room = room;
        let slot = |own: Option<&u32>| own.map_or(0, |own| own + self.loose as u32);
        let pairs: Vec<u32> =
            listed.chunks(2).map(|own| slot(own.first()) | slot(own.get(1)) << 16).collect();
        send(gl, self.buffers[1], &cells);
        send(gl, self.buffers[2], &pairs);
    }

    pub fn settings(&self) -> Settings {
        let three = |own: [f64; 3]| Value::Floats(3, own.map(|own| own as f32).to_vec());
        vec![
            ("u_lamp_loose".into(), Value::Ints(1, vec![self.loose as i32])),
            ("u_lamp_low".into(), three(self.room.low)),
            ("u_lamp_cells_per_metre".into(), three(self.room.scale)),
            ("u_lamp_cells".into(), three(self.room.counts.map(|own| own as f64))),
        ]
    }

    pub fn end(&mut self, gl: &Gl) {
        gl.deletes_buffers(&self.buffers);
        *self = Self::default();
    }
}

/// The four vec4 of a lamp in the shader: position, reach; colour, falloff; direction, Phi;
/// Delta, and where its shadow map is.
fn packed(own: &Lamp) -> [f32; EACH] {
    let (own, [left, low, size]) = (&own.shining, own.tile);
    let ([x, y, z], [r, g, b], [ax, ay, az]) = (own.place, own.color, own.back);
    let [phi, delta] = own.cone;
    [x, y, z, own.reach, r, g, b, own.falloff, ax, ay, az, phi, delta, left, low, size]
        .map(|own| own as f32)
}

fn send<T: Copy>(gl: &Gl, buffer: u32, own: &[T]) {
    if own.is_empty() {
        return;
    }
    let own = &own[..own.len().min(BLOCK / size_of::<T>())];
    gl.glBindBuffer(UNIFORM_BUFFER, buffer);
    gl.fills_part(UNIFORM_BUFFER, 0, own);
    gl.glBindBuffer(UNIFORM_BUFFER, 0);
}

/// Tell a *program* where its blocks are, if it has them.
pub(crate) fn attach(gl: &Gl, program: u32) {
    for (at, name) in (0..).zip(BLOCKS).chain([crate::sun_fit::BLOCK]) {
        // SAFETY: the context is current on this thread (`Gl::load`); the name is a text of C
        // that ends with 0.
        let block = unsafe { (gl.glGetUniformBlockIndex)(program, name.as_ptr()) };
        if block != MISSING {
            gl.glUniformBlockBinding(program, block, at);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_cell_lists_the_lamps_that_reach_it() {
        let room = Room { low: [0.0; 3], scale: [1.0; 3], counts: [4, 1, 1] };
        let (cells, listed) = room.lists(&[[0.5, 0.5, 0.5, 0.4], [2.0, 0.5, 0.5, 0.5]]).unwrap();
        assert_eq!(listed, [0, 1, 1]);
        assert_eq!(cells, [1, 1 << 16 | 1, 2 << 16 | 1, 3 << 16]);
    }

    #[test]
    fn what_trembles_keeps_its_home() {
        let lamp = |x: f64, is_loose| {
            let shining = Shining {
                place: [x, 0.0, 0.0],
                reach: 2.0,
                color: [1.0; 3],
                falloff: 1.0,
                back: [0.0; 3],
                cone: [0.0; 2],
            };
            Lamp { shining, is_loose, tile: [0.0; 3] }
        };
        let mut homes = Homes::default();
        homes.take(&[lamp(5.0, true), lamp(9.0, false)]);
        let first = homes.own.clone();
        homes.take(&[lamp(5.003, true), lamp(9.0, false)]);
        assert_eq!((&homes.own, first[1]), (&first, Some([9.0, 0.0, 0.0, 2.0])));
        homes.take(&[lamp(5.5, true), lamp(9.5, false)]);
        assert_eq!(homes.own, [None, Some([9.5, 0.0, 0.0, 2.0])]);
        // Who stands again gets a home again.
        (0..=AGAIN).for_each(|_| homes.take(&[lamp(5.5, true), lamp(9.5, false)]));
        assert_eq!(homes.own[0], Some([5.5, 0.0, 0.0, 2.0 + TREMBLES]));
    }

    #[test]
    fn a_point_within_reach_finds_its_lamp() {
        let balls: Vec<Ball> = (0..60)
            .map(|own| [f64::from(own * 7 % 23), f64::from(own % 5), f64::from(own * 3 % 17), 2.5])
            .collect();
        let (room, cells, listed) = Room::sorted(&balls, [32, 16, 16]);
        assert_eq!(room.counts, [32, 16, 16].map(|own| own)); // x is the longest
        for step in 0..4000 {
            let at = [step % 23, step / 23 % 5, step % 17].map(|own| f64::from(own) + 0.37);
            let cell = std::array::from_fn::<_, 3, _>(|axis| {
                let own = ((at[axis] - room.low[axis]) * room.scale[axis]).floor() as usize;
                own.min(room.counts[axis] - 1)
            });
            let own = cells[cell[0] + 32 * (cell[1] + 16 * cell[2])];
            let (first, many) = ((own >> 16) as usize, (own & 0xffff) as usize);
            for (number, ball) in (0..).zip(&balls) {
                let away: f64 = (0..3).map(|axis| (at[axis] - ball[axis]).powi(2)).sum();
                if away.sqrt() <= ball[3] {
                    assert!(listed[first..first + many].contains(&number));
                }
            }
        }
    }
}
