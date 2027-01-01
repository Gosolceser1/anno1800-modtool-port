//! The dust as the sun sees it, to give all of it one light and one shade: the twin of
//! app/dust_shade.py and app/gl_dust_shade.py.
//!
//! A cloud that shades only itself has its own dark side, and many of them are a row of balls. So
//! all clouds are looked at together from the sun: how much dust lies on the way of its light, how
//! far away in the mean and how deep. From these the card knows how much of the sun is left at any
//! place in the dust, on the walls and on the ground. The viewer's own way (moment shadow
//! mapping), not the games'.

use crate::gl::*;
use crate::matrix::{Matrix, Point, cross, dot, unit};
use crate::program::Program;
use crate::scene::Value;
use crate::targets::{Target, beside};

const SIDE: i32 = 160; // pixels of the picture; clouds have no fine lines
const MARGIN: f64 = 1.04; // of the picture round what is in it
const THINNEST: f64 = 1e-3; // what hides less than this throws no shade
const ZERO: u32 = 0; // of a blend: nothing of it
const DARKEST: f64 = 0.6; // the most that its shade on the scene takes, where only the sun shines
const UNITS: [u32; 2] = [0, 1]; // the slots of the scene's depth and of the picture
const MOST: f64 = 0.995; // what a cloud hides at most, or its thickness would have no end
/// Of one cloud: its middle as the sun sees it, half of its width across and up, half of its
/// depth, how thick it is, and nothing.
type Numbers = [f32; 8];

/// Where a cloud is, half of its width, and how much its middle hides.
pub type Cloud = (Point, f64, f64);

/// Across, up and away from the *sun*, each one long.
fn axes(sun: Point) -> [Point; 3] {
    let away = unit(sun.map(|own| -own));
    let side = if away[1].abs() > 0.9 { [0.0, 0.0, 1.0] } else { [0.0, 1.0, 0.0] };
    let across = unit(cross(side, away));
    [across, cross(away, across), away]
}

/// The way from the world to 0 to 1 across, up and away from the *sun*, and the clouds there.
/// None: nothing throws a shade.
pub fn view(clouds: &[Cloud], sun: Point) -> Option<(Matrix, Vec<Numbers>)> {
    let clouds: Vec<_> = clouds.iter().filter(|own| own.1 > 0.0 && own.2 > THINNEST).collect();
    let axes = axes(sun);
    let at = |cloud: &Cloud| axes.map(|axis| dot(cloud.0, axis));
    let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for own in &clouds {
        for (axis, place) in at(own).into_iter().enumerate() {
            low[axis] = low[axis].min(place - own.1);
            high[axis] = high[axis].max(place + own.1);
        }
    }
    if clouds.is_empty() {
        return None;
    }
    let size: Point = std::array::from_fn(|axis| (high[axis] - low[axis]) * MARGIN);
    let first: Point =
        std::array::from_fn(|axis| 0.5 * (low[axis] + high[axis]) - 0.5 * size[axis]);
    let matrix = std::array::from_fn(|number| match (number / 4, number % 4) {
        (3, 3) => 1.0,
        (_, 3) => 0.0,
        (3, row) => -first[row] / size[row],
        (column, row) => axes[row][column] / size[row],
    });
    let numbers = clouds.iter().map(|own| {
        let place = at(own);
        let [x, y, z]: Point = std::array::from_fn(|axis| (place[axis] - first[axis]) / size[axis]);
        let [wide, tall, deep] = size.map(|size| own.1 / size);
        [x, y, z, wide, tall, deep, -(1.0 - own.2.min(MOST)).ln(), 0.0].map(|own| own as f32)
    });
    Some((matrix, numbers.collect()))
}

/// What the shade on the scene is made of. *dust*: what `make` gave; *behind*: the scene's depth;
/// *ground*: the height of the viewer's own, None for none; *sky* and *sun*: their colours.
pub struct Falls<'a> {
    pub projection: &'a Matrix,
    pub view: &'a Matrix,
    pub dust: (u32, Matrix),
    pub behind: u32,
    pub ground: Option<f64>,
    pub sky: [f32; 3],
    pub sun: [f32; 3],
}

pub struct DustShade {
    map: Target,
    program: Program,
    falls: Program,
    empty: u32,
    array: u32,
    buffer: u32,
}

impl DustShade {
    pub fn new(gl: &Gl) -> Result<Self, String> {
        let program = Program::new(
            gl,
            include_str!("../shaders/dust_map.vert"),
            include_str!("../shaders/dust_map.frag"),
        )?;
        let falls = Program::new(
            gl,
            include_str!("../shaders/screen.vert"),
            include_str!("../shaders/dust_falls.frag"),
        )?;
        let (mut array, mut buffer, mut empty) = (0, 0, 0);
        gl.makes_array(&mut empty);
        gl.makes_array(&mut array);
        gl.makes_buffer(&mut buffer);
        gl.glBindVertexArray(array);
        gl.glBindBuffer(ARRAY_BUFFER, buffer);
        for number in [0, 1] {
            gl.reads_floats(buffer, number, 4, size_of::<Numbers>(), number as usize * 16);
            gl.glVertexAttribDivisor(number, 1);
        }
        gl.glBindVertexArray(0);
        let map = Target::new(RGBA16F, 1, false);
        let mut own = Self { map, program, falls, empty, array, buffer };
        // The driver finishes a program when it first draws: here, not when the first dust rises.
        own.make(gl, &[([0.0; 3], 1.0, 1.0)], [0.0, 1.0, 0.0])?;
        Ok(own)
    }

    /// Darken the bound scene where the dust stands between it and the sun.
    pub fn fall(&mut self, gl: &Gl, seen: &Falls) {
        let bright = |own: [f32; 3]| own.iter().map(|&own| f64::from(own)).sum::<f64>();
        let (sky, sun) = (bright(seen.sky), bright(seen.sun));
        // What the sky lights stays.
        let darkest = DARKEST * sun / (sky + sun).max(1e-6);
        let (projection, view) = (seen.projection, seen.view);
        let lens = [0, 5, 8, 9].map(|at| projection[at]);
        let depth = [10, 14, 11, 15].map(|at| projection[at]);
        let eye: Point = std::array::from_fn(|axis| {
            -(0..3).map(|row| view[4 * axis + row] * view[12 + row]).sum::<f64>()
        });
        let turn: [f64; 9] = std::array::from_fn(|at| view[4 * (at % 3) + at / 3]);
        let ground = [seen.ground.unwrap_or(0.0), f64::from(u8::from(seen.ground.is_some()))];
        let floats = |own: &[f64]| own.iter().map(|&own| own as f32).collect::<Vec<f32>>();
        let some = |own: &[f64]| Value::Floats(own.len() as u8, floats(own));
        let id = self.falls.id;
        let mut set = |name: &str, own: Value| self.falls.set_one(gl, name, &own);
        gl.glDisable(DEPTH_TEST);
        gl.glDisable(CULL_FACE);
        gl.glEnable(BLEND);
        gl.glBlendFuncSeparate(ZERO, ONE_MINUS_SRC_ALPHA, ONE, ONE_MINUS_SRC_ALPHA);
        gl.glUseProgram(id);
        let own = [("u_behind", seen.behind), ("u_dust_map", seen.dust.0)];
        for ((name, texture), unit) in own.into_iter().zip(UNITS) {
            gl.glActiveTexture(TEXTURE0 + unit);
            gl.glBindTexture(TEXTURE_2D, texture);
            set(name, Value::Ints(1, vec![unit as i32]));
        }
        set("u_from_depth", some(&depth));
        set("u_lens", some(&lens));
        set("u_dust_from_world", Value::Matrices4(floats(&seen.dust.1)));
        set("u_turn", Value::Matrices3(floats(&turn)));
        set("u_eye", some(&eye));
        set("u_ground", some(&ground));
        set("u_darkest", some(&[darkest]));
        gl.glBindVertexArray(self.empty);
        // SAFETY: the context is current on this thread (`Gl::load`); the array that is bound
        // has no streams, the shader makes the corners from their numbers.
        unsafe { (gl.glDrawArrays)(TRIANGLES, 0, 3) };
        gl.glBindVertexArray(0);
        gl.glActiveTexture(TEXTURE0);
        gl.glDisable(BLEND);
        gl.glEnable(DEPTH_TEST);
    }

    /// Draw the *clouds* as the *sun* sees them; what `particles::Seen::dust` wants. The target
    /// of before is bound again.
    pub fn make(
        &mut self,
        gl: &Gl,
        clouds: &[Cloud],
        sun: Point,
    ) -> Result<Option<(u32, Matrix)>, String> {
        let Some((matrix, numbers)) = view(clouds, sun) else { return Ok(None) };
        beside(gl, || {
            self.map.ready(gl, [SIDE; 2], 0)?;
            self.map.begin(gl, 1);
            gl.glClearColor(0.0, 0.0, 0.0, 0.0);
            gl.glClear(COLOR_BUFFER_BIT);
            gl.glDisable(DEPTH_TEST);
            gl.glDisable(CULL_FACE);
            gl.glEnable(BLEND);
            gl.glBlendFuncSeparate(ONE, ONE, ONE, ONE);
            gl.glUseProgram(self.program.id);
            gl.glBindVertexArray(self.array);
            gl.glBindBuffer(ARRAY_BUFFER, self.buffer);
            gl.fills_buffer(ARRAY_BUFFER, &numbers, STREAM_DRAW);
            // SAFETY: the context is current on this thread (`Gl::load`); the buffer has just
            // got the numbers of so many copies.
            unsafe { (gl.glDrawArraysInstanced)(TRIANGLE_STRIP, 0, 4, numbers.len() as i32) };
            gl.glBindVertexArray(0);
            gl.glDisable(BLEND);
            gl.glEnable(DEPTH_TEST);
            Ok(Some((self.map.colors[0], matrix)))
        })
    }

    pub fn forget(&mut self, gl: &Gl) {
        self.map.forget(gl);
        gl.glDeleteProgram(self.program.id);
        gl.glDeleteProgram(self.falls.id);
        gl.deletes_arrays(&[self.array, self.empty]);
        gl.deletes_buffer(self.buffer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_clouds_are_in_the_picture() {
        let clouds = [([3.0, 1.0, -2.0], 2.0, 0.5), ([-4.0, 0.5, 6.0], 1.0, 0.9)];
        let (matrix, numbers) = view(&clouds, [-0.65, 0.7, -0.3]).expect("two clouds");
        for (own, cloud) in numbers.iter().zip(clouds) {
            let place = crate::matrix::moved(&matrix, cloud.0);
            for axis in 0..3 {
                assert!((f64::from(own[axis]) - place[axis]).abs() < 1e-6);
                assert!(own[axis] - own[3 + axis] >= 0.0 && own[axis] + own[3 + axis] <= 1.0);
            }
        }
        assert!(view(&[([0.0; 3], 1.0, 0.0)], [0.0, 1.0, 0.0]).is_none());
    }
}
