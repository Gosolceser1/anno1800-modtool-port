//! The sum of all grids on level ground, as the graphics card gets it.
use std::ops::Range;

use super::ProbeRules;
use super::grid::{CELL, Grid, PARTS};

type World = [f64; 16];

/// Signed bytes, four a cell.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Volume {
    /// x and z of the first cell's corner, in the space of the object.
    pub origin: [i64; 2],
    /// Cells along x and z.
    pub size: [usize; 2],
    pub layers: usize,
    /// The bytes of each of the occlusion and the bounced red, green and blue; x runs fastest, then z, then the layer.
    pub parts: [Vec<i8>; PARTS.len()],
    pub grids: usize,
}

/// Rounded to even and held in a signed byte, as cvtps2dq and packsswb do. What fits no 32-bit number becomes the
/// lowest one there: 253 shipped grids of Anno 1800 have directions of their bounced light that are no number.
pub(super) fn byte(own: f64) -> i8 {
    let fits = (-f64::from(1_u32 << 31)..f64::from(1_u32 << 31)).contains(&own);
    if fits { own.round_ties_even().clamp(-128.0, 127.0) as i8 } else { i8::MIN }
}

/// How much it enlarges; objects are enlarged alike on every side.
pub(super) fn even_scale(world: &World) -> f64 {
    world[..3].iter().map(|own| own * own).sum::<f64>().sqrt()
}

impl Volume {
    /// With a rim of cells that only have the ground in them: it stands for the endless ground.
    pub(super) fn new(placed: &[(&Grid, World)], rules: &ProbeRules) -> Self {
        let boxes: Vec<[Range<i64>; 2]> =
            placed.iter().map(|(grid, world)| columns(grid, world)).collect();
        let [across, along] = [0, 1].map(|axis| {
            let first = boxes.iter().map(|own| own[axis].start).min().unwrap_or(0) - 1;
            first..boxes.iter().map(|own| own[axis].end).max().unwrap_or(0) + 1
        });
        let [wide, deep] = [&across, &along].map(|own| (own.end - own.start) as usize);
        let cells = wide * deep;
        let mut sums = vec![0.0; CELL * cells * rules.layers];
        sums[..CELL * cells]
            .as_chunks_mut::<CELL>()
            .0
            .iter_mut()
            .for_each(|own| own[..4].copy_from_slice(&rules.ground));
        let origin = [across.start, along.start];
        for ((grid, world), own) in placed.iter().zip(&boxes) {
            add(&mut sums, (grid, world), own, origin, wide, deep, rules.layers);
        }
        let factors = rules.ranges.map(|own| rules.steps / own);
        let parts = std::array::from_fn(|part| {
            let cells = sums
                .as_chunks::<CELL>()
                .0
                .iter()
                .flat_map(|own| own[4 * part..4 * part + 4].iter().zip(factors));
            cells.map(|(own, factor)| byte(own * factor)).collect()
        });
        Self { origin, size: [wide, deep], layers: rules.layers, parts, grids: placed.len() }
    }

    /// The bytes for a 3D picture, and how many layers that makes: each part has its layers and, on either side, the
    /// one that it starts over with. The games look the same picture up in two ways: for the darkening nothing lies
    /// above the top layer, for reflections and bounced light the volume starts over there.
    pub fn picture(&self, has_bounce: bool) -> (Vec<i8>, usize) {
        let layer = 4 * self.size[0] * self.size[1];
        let parts = &self.parts[..if has_bounce { self.parts.len() } else { 1 }];
        let rows = parts.iter().flat_map(|own| [&own[own.len() - layer..], own, &own[..layer]]);
        (rows.flatten().copied().collect(), parts.len() * (self.layers + 2))
    }
}

/// The columns of cells under a placed grid, along x and z.
fn columns(grid: &Grid, world: &World) -> [Range<i64>; 2] {
    let low = grid.origin;
    let high: [f64; 3] = std::array::from_fn(|axis| low[axis] + grid.size[axis] as f64 * grid.cell);
    [0, 2].map(|row| {
        let corner = |number: usize| {
            let at: [f64; 3] =
                std::array::from_fn(
                    |axis| if number >> axis & 1 == 0 { low[axis] } else { high[axis] },
                );
            world[row] * at[0] + world[4 + row] * at[1] + world[8 + row] * at[2] + world[12 + row]
        };
        let all = (0..8).map(corner);
        let (first, last) =
            all.fold((f64::MAX, f64::MIN), |(low, high), own| (low.min(own), high.max(own)));
        first.floor() as i64..last.floor() as i64 + 1
    })
}

/// Add one grid: read between its cells at the middle of every column of the volume, at each layer's height; its
/// directions turn with the object.
///
/// Both games work the eight shares out once, for the first cell of the first grid after their start, and keep them
/// (1800 0x141efb340, 117 0x1424556d0, addresses of the analysed build). No single object shows what they were: here
/// every cell has its own. A share of zero counts too, for a cell that is no number.
fn add(
    sums: &mut [f64],
    (grid, world): (&Grid, &World),
    own: &[Range<i64>; 2],
    [left, near]: [i64; 2],
    wide: usize,
    deep: usize,
    layers: usize,
) {
    let scale = even_scale(world);
    if scale <= 0.0 {
        return;
    }
    let turn = [0, 1, 2, 4, 5, 6, 8, 9, 10].map(|at| world[at] / scale);
    let back: [[f64; 3]; 3] = std::array::from_fn(|column| {
        std::array::from_fn(|row| world[4 * column + row] / (scale * scale))
    });
    let shift: [f64; 3] = std::array::from_fn(|axis| {
        -(0..3).map(|row| back[axis][row] * world[12 + row]).sum::<f64>() - grid.origin[axis]
    });
    for layer in 0..layers {
        for z in own[1].clone() {
            let middle = z as f64 + 0.5;
            let fixed: [f64; 3] = std::array::from_fn(|axis| {
                back[axis][1] * layer as f64 + back[axis][2] * middle + shift[axis]
            });
            for x in own[0].clone() {
                let across = x as f64 + 0.5;
                let at: [f64; 3] = std::array::from_fn(|axis| {
                    (back[axis][0] * across + fixed[axis]) / grid.cell - 0.5
                });
                if (0..3).any(|axis| !(-1.0 < at[axis] && at[axis] < grid.size[axis] as f64)) {
                    continue;
                }
                let found = between(grid, at);
                let to = ((layer * deep + (z - near) as usize) * wide + (x - left) as usize) * CELL;
                for (to, own) in sums[to..to + CELL]
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(found.as_chunks::<4>().0.iter())
                {
                    to[0] += own[0];
                    for axis in 0..3 {
                        to[1 + axis] +=
                            turn[axis] * own[1] + turn[3 + axis] * own[2] + turn[6 + axis] * own[3];
                    }
                }
            }
        }
    }
}

fn between(grid: &Grid, at: [f64; 3]) -> [f64; CELL] {
    let mut found = [0.0; CELL];
    let first = at.map(f64::floor);
    let part: [f64; 3] = std::array::from_fn(|axis| at[axis] - first[axis]);
    for corner in 0..8_usize {
        let next: [usize; 3] = std::array::from_fn(|axis| corner >> axis & 1);
        let cell: [i64; 3] = std::array::from_fn(|axis| first[axis] as i64 + next[axis] as i64);
        if (0..3).any(|axis| !(0..grid.size[axis] as i64).contains(&cell[axis])) {
            continue;
        }
        let [x, y, z] =
            std::array::from_fn(|axis| if next[axis] == 0 { 1.0 - part[axis] } else { part[axis] });
        let share: f64 = x * y * z;
        let [x, y, z] = cell.map(|own| own as usize);
        let from = ((z * grid.size[1] + y) * grid.size[0] + x) * CELL;
        for (to, own) in found.iter_mut().zip(&grid.values[from..from + CELL]) {
            *to += share * f64::from(*own);
        }
    }
    found
}

/// The occlusion that level ground puts into the lowest layer, from the numbers of the engine's own code: *share* along
/// the inverted normal.
pub(super) fn ground(three: f64, share: f64, one: f64) -> [f64; 4] {
    [one / three.sqrt() * share, 0.0, -share, 0.0]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_byte_is_rounded_as_the_processor_does() {
        assert_eq!([0.5, 1.5, -2.5, 300.0, f64::NAN, 1e12].map(byte), [0, 2, -2, 127, -128, -128]);
    }

    #[test]
    fn between_two_cells_lies_their_middle() {
        let mut values = vec![0.0; 2 * CELL];
        (values[0], values[CELL]) = (1.0, 3.0);
        let grid = Grid { size: [2, 1, 1], origin: [0.0; 3], cell: 1.0, values };
        assert_eq!(between(&grid, [0.5, 0.0, 0.0])[0], 2.0);
        assert_eq!(between(&grid, [1.5, 0.0, 0.0])[0], 1.5);
    }
}
