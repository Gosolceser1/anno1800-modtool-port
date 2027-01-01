//! The grid that a game lays on the ground while one builds, written after vsBuildGrid, gsBuildGrid and psBuildGrid of
//! shaders/fx/misc.fx of each game. Its numbers are in `anno_files::build_grid`.
//!
//! It is drawn into the light of the scene, before its tone mapping, as in the games.
//!
//! While one builds here too (`Seen::over`) it comes after the solid parts, as in the games: Anno 1800 asks for no depth
//! (ZEnable = FALSE), so that the lines go over the walls; Anno 117 asks for it. The always-on grid of the viewer, which no
//! game has, lies behind the model.
//!
//! What differs: the ground is flat, where the games ask their terrain. Anno 117 pulls the lines 0.02 towards the camera
//! before the division by w; how much that is hangs on the near plane of its camera, which is NOT FOUND, so it is left out.
use std::collections::BTreeSet;

use anno_files::build_grid::Grid;
use anno_files::game::Which;

use crate::gl::*;
use crate::ground::Cover;
use crate::matrix::Matrix;
use crate::program::Program;
use crate::scene::Value;

const VERTEX: &str = include_str!("../shaders/build_grid.vert");
const FRAGMENT: &str = include_str!("../shaders/build_grid.frag");
/// Numbers of a corner: `a_ends` and `a_how`.
const NUMBERS: usize = 8;

/// How the tiles of a grid are cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tiles {
    /// Anno 1800: squares.
    Squares,
    /// Anno 117: four triangles, of which the lines show the square or, slanted, the two diagonals (`cIsDiagonal`).
    Quarters { slanted: bool },
}

impl Tiles {
    pub fn of(which: Which, slanted: bool) -> Self {
        if which == Which::Anno117 { Self::Quarters { slanted } } else { Self::Squares }
    }
}

/// A grid of a game on the ground of one building.
#[derive(Clone, Debug, PartialEq)]
pub struct Laid {
    pub grid: Grid,
    pub tiles: Tiles,
    /// Where a tile begins, and the middle of the building.
    pub start: [f64; 2],
    pub middle: [f64; 2],
    /// Tiles where one cannot build, counted from *start*: the game leaves them empty.
    pub taken: BTreeSet<[i32; 2]>,
    /// The ground of a region that lies on it: no line is there. The viewer's own.
    pub cover: Cover,
}

const NONE: f32 = 0.0;
const LINE: f32 = 1.0;
const EDGE: f32 = 2.0;

/// Two triangles along a line: to its right, seen from above in the picture, and for the edge of the grid to its left too.
/// *bare*: how much of a line is there, at a place.
fn line(
    found: &mut Vec<f32>,
    kind: f32,
    [from, to]: [[f64; 2]; 2],
    bare: impl Fn([f64; 2]) -> f32,
) {
    let left = if kind == EDGE { -1.0 } else { 0.0 };
    let corner = |is_end: bool, side: f32| {
        let (own, other) = if is_end { (to, from) } else { (from, to) };
        let [x, z, far_x, far_z] = [own[0], own[1], other[0], other[1]].map(|own| own as f32);
        [x, z, far_x, far_z, kind, side, f32::from(u8::from(is_end)), bare(own)]
    };
    for (is_end, side) in
        [(false, 1.0), (false, left), (true, 1.0), (true, 1.0), (false, left), (true, left)]
    {
        found.extend(corner(is_end, side));
    }
}

impl Laid {
    /// TestTile: whether the tile that begins at *x*, *z* tiles from the start belongs to it.
    fn has(&self, [x, z]: [i32; 2]) -> bool {
        let away =
            |axis: usize, own: i32| self.start[axis] + f64::from(own) + 0.5 - self.middle[axis];
        away(0, x).hypot(away(1, z)) <= self.grid.radius
    }

    fn corners(&self) -> Vec<f32> {
        let first = [0, 1].map(|axis| {
            (self.middle[axis] - self.start[axis] - self.grid.radius).floor() as i32 - 1
        });
        let count = (2.0 * self.grid.radius).ceil() as i32 + 3;
        let mut found = Vec::new();
        for (x, z) in (0..count * count).map(|own| (first[0] + own % count, first[1] + own / count))
        {
            if self.has([x, z]) {
                self.tile([x, z], &mut found);
            }
        }
        found
    }

    fn tile(&self, [x, z]: [i32; 2], found: &mut Vec<f32>) {
        let at = |[dx, dz]: [f64; 2]| {
            [self.start[0] + f64::from(x) + dx, self.start[1] + f64::from(z) + dz]
        };
        let bare = |own: [f64; 2]| 1.0 - self.cover.at(own) as f32;
        let is_taken = |own: [i32; 2]| self.taken.contains(&own);
        let empty = is_taken([x, z]);
        let covers = [self.grid.fill, self.grid.line, self.grid.border].map(|own| own[3] > 0.0);
        let mut draws = |kind: f32, ends: [[f64; 2]; 2]| {
            if covers[kind as usize] {
                line(found, kind, ends.map(at), bare);
            }
        };
        let fill: &[[[f64; 2]; 3]] = match self.tiles {
            Tiles::Squares => {
                // cornerOffsets and tileNeighbours of Anno 1800. A tile without a colour has the edge of the circle only.
                let corners = [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]];
                let beside = [[-1, 0], [0, 1], [1, 0], [0, -1]];
                for (side, [dx, dz]) in beside.into_iter().enumerate() {
                    let kind = if self.has([x + dx, z + dz]) { LINE } else { EDGE };
                    if kind == EDGE || !empty {
                        draws(kind, [corners[side], corners[(side + 1) % 4]]);
                    }
                }
                &[[[0.0, 0.0], [0.0, 1.0], [1.0, 0.0]], [[1.0, 0.0], [0.0, 1.0], [1.0, 1.0]]]
            }
            Tiles::Quarters { slanted } => {
                // subtileCornerOffsets and tileNeighbours of Anno 117: the edge is where the circle ends and between two
                // tiles of which one is taken.
                let corners = [[1.0, 0.0], [1.0, 1.0], [0.0, 1.0], [0.0, 0.0], [1.0, 0.0]];
                let beside = [[1, 0], [0, 1], [-1, 0], [0, -1]];
                let middle = [0.5, 0.5];
                for (quarter, [dx, dz]) in beside.into_iter().enumerate() {
                    let (own, next) = (corners[quarter], corners[quarter + 1]);
                    let next_to = [x + dx, z + dz];
                    let differs = !self.has(next_to) || is_taken(next_to) != empty;
                    let is_edge = covers[EDGE as usize] && differs;
                    if empty && !is_edge {
                        continue;
                    }
                    if slanted && !empty {
                        draws(LINE, [middle, own]);
                    }
                    if is_edge || !slanted {
                        draws(if is_edge { EDGE } else { LINE }, [own, next]);
                    }
                    if slanted && !empty {
                        draws(LINE, [next, middle]);
                    }
                }
                &[
                    [[0.5, 0.5], [1.0, 0.0], [1.0, 1.0]],
                    [[0.5, 0.5], [1.0, 1.0], [0.0, 1.0]],
                    [[0.5, 0.5], [0.0, 1.0], [0.0, 0.0]],
                    [[0.5, 0.5], [0.0, 0.0], [1.0, 0.0]],
                ]
            }
        };
        if covers[0] && !empty {
            for own in fill.as_flattened() {
                let is_bare = bare(at(*own));
                let [x, z] = at(*own).map(|own| own as f32);
                found.extend([x, z, x, z, NONE, 0.0, 0.0, is_bare]);
            }
        }
    }
}

/// What of it is on the card.
#[derive(Default)]
pub struct BuildGrid {
    made: Option<(Program, u32, u32)>,
    laid: Option<Laid>,
    count: i32,
}

/// How the grid is seen in one picture.
pub struct Seen<'a> {
    pub projection: &'a Matrix,
    pub view: &'a Matrix,
    /// The height of the ground.
    pub level: f64,
    /// By what a colour without light is multiplied (GetUnshadedExposureFactor of Anno 117; 1 in Anno 1800).
    pub unshaded: f64,
    /// 0 to 1: how much of it is there.
    pub there: f64,
    /// While one builds: after the solid parts of the scene and not before them.
    pub over: bool,
}

impl BuildGrid {
    /// Draw it into the bound picture of the scene.
    pub fn draw(&mut self, gl: &Gl, laid: &Laid, seen: &Seen) -> Result<(), String> {
        if seen.there <= 0.0 {
            return Ok(());
        }
        let (program, array, buffer) = match &mut self.made {
            Some(own) => own,
            none => {
                let (program, mut array, mut buffer) = (Program::new(gl, VERTEX, FRAGMENT)?, 0, 0);
                gl.makes_array(&mut array);
                gl.makes_buffer(&mut buffer);
                gl.glBindVertexArray(array);
                gl.glBindBuffer(ARRAY_BUFFER, buffer);
                for (at, parts, from) in [(0, 4, 0_usize), (1, 4, 16)] {
                    gl.reads_floats(buffer, at, parts, 4 * NUMBERS, from);
                }
                none.insert((program, array, buffer))
            }
        };
        gl.glBindVertexArray(*array);
        gl.glBindBuffer(ARRAY_BUFFER, *buffer);
        if self.laid.as_ref() != Some(laid) {
            let own = laid.corners();
            gl.fills_buffer(ARRAY_BUFFER, &own, STATIC_DRAW);
            self.count = (own.len() / NUMBERS) as i32;
            self.laid = Some(laid.clone());
        }
        let floats = |parts: u8, own: &[f64]| {
            Value::Floats(parts, own.iter().map(|&own| own as f32).collect())
        };
        let matrix = |own: &Matrix| Value::Matrices4(own.iter().map(|&own| own as f32).collect());
        let own = &laid.grid;
        let bright = |[red, green, blue, covers]: [f32; 4]| {
            let [red, green, blue] = [red, green, blue].map(|own| f64::from(own) * seen.unshaded);
            [red, green, blue, f64::from(covers)]
        };
        let colors = [own.fill, own.line, own.border].map(bright);
        gl.glUseProgram(program.id);
        program.set_one(gl, "u_proj", &matrix(seen.projection));
        program.set_one(gl, "u_view", &matrix(seen.view));
        program.set_one(gl, "u_level", &floats(1, &[seen.level]));
        program.set_one(gl, "u_middle", &floats(2, &laid.middle));
        program.set_one(gl, "u_thick", &floats(2, &[own.thin, own.thick]));
        program.set_one(gl, "u_colors", &floats(4, colors.as_flattened()));
        program.set_one(gl, "u_fade", &floats(2, &own.fade));
        program.set_one(gl, "u_there", &floats(1, &[seen.there]));
        if seen.over && laid.tiles != Tiles::Squares {
            gl.glEnable(DEPTH_TEST);
            gl.glDepthFunc(LEQUAL as u32);
        } else {
            gl.glDisable(DEPTH_TEST);
        }
        gl.glDepthMask(0);
        gl.glDisable(CULL_FACE);
        gl.glEnable(BLEND);
        // STANDARD_ALPHA_BLEND_STATES; the fourth number stays how much is covered.
        gl.glBlendFuncSeparate(SRC_ALPHA, ONE_MINUS_SRC_ALPHA, ONE, ONE_MINUS_SRC_ALPHA);
        // SAFETY: the context is current on this thread (`Gl::load`); the buffer has *count*
        // corners, as many as were laid.
        unsafe { (gl.glDrawArrays)(TRIANGLES, 0, self.count) };
        gl.glDisable(BLEND);
        gl.glDepthMask(1);
        gl.glEnable(DEPTH_TEST);
        gl.glBindVertexArray(0);
        Ok(())
    }

    pub fn forget(&mut self, gl: &Gl) {
        if let Some((program, array, buffer)) = self.made.take() {
            gl.glDeleteProgram(program.id);
            gl.deletes_array(array);
            gl.deletes_buffer(buffer);
        }
        self.laid = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn laid(tiles: Tiles, radius: f64, covers: [f32; 3]) -> Laid {
        let [fill, line, border] = covers.map(|own| [1.0, 1.0, 1.0, own]);
        let grid = Grid { fill, line, border, thick: 0.1, thin: 0.1, radius, fade: [0.0; 2] };
        Laid {
            grid,
            tiles,
            start: [0.0; 2],
            middle: [0.5; 2],
            taken: BTreeSet::new(),
            cover: Cover::default(),
        }
    }

    fn kinds(own: &Laid) -> [usize; 3] {
        let all = own.corners();
        [NONE, LINE, EDGE].map(|kind| all.chunks(NUMBERS).filter(|own| own[4] == kind).count())
    }

    #[test]
    fn a_square_has_two_triangles_and_four_sides() {
        // One tile: its sides are the edge. Radius 1: five tiles, 12 sides outside and 8 inside.
        assert_eq!(kinds(&laid(Tiles::Squares, 0.5, [1.0; 3])), [6, 0, 4 * 6]);
        assert_eq!(kinds(&laid(Tiles::Squares, 1.0, [1.0; 3])), [5 * 6, 8 * 6, 12 * 6]);
        assert_eq!(kinds(&laid(Tiles::Squares, 1.0, [0.0, 1.0, 0.0])), [0, 8 * 6, 0]);
    }

    #[test]
    fn a_tile_that_is_taken_is_empty() {
        let of = |tiles| {
            let mut own = laid(tiles, 1.0, [1.0; 3]);
            own.taken.insert([0, 0]);
            kinds(&own)
        };
        // The middle one of five: the sides of its neighbours stay.
        assert_eq!(of(Tiles::Squares), [4 * 6, 4 * 6, 12 * 6]);
        assert_eq!(of(Tiles::Quarters { slanted: false }), [4 * 12, 0, 20 * 6]);
    }

    #[test]
    fn a_tile_of_anno_117_has_its_sides_or_its_diagonals() {
        let own = |slanted, covers| kinds(&laid(Tiles::Quarters { slanted }, 1.0, covers));
        assert_eq!(own(false, [1.0; 3]), [5 * 12, 8 * 6, 12 * 6]);
        // Each half of a diagonal belongs to two quarters.
        assert_eq!(own(true, [1.0; 3]), [5 * 12, 5 * 8 * 6, 12 * 6]);
        // An edge that covers nothing is a line as the others.
        assert_eq!(own(false, [0.0, 1.0, 0.0]), [0, 20 * 6, 0]);
        assert_eq!(own(true, [0.0, 1.0, 0.0]), [0, 5 * 8 * 6, 0]);
    }
}
