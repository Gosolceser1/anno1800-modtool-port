//! What the picture shows of the world, measured on the card as the games do it (shadow.fx
//! csReduceZ, csReduceLightBounds): the twin of the first half of app/gl_shadow_partitions.py.
//! Pictures that shrink step by step stand for the compute shaders.
//!
//! What is found stays on the card (`sun_fit`): nothing here waits for it.
use crate::bones::UNIT as BONES;
use crate::gl::*;
use crate::matrix::{Matrix, back};
use crate::program::Program;
use crate::scene::Value;
use crate::split::PARTS;
use crate::targets::{DepthTarget, Target};

pub const SCREEN: &str = include_str!("../shaders/screen.vert");
const DISTANCES: &str = include_str!("../shaders/sun_distances.frag");
const BOUNDS: &str = include_str!("../shaders/sun_bounds.frag");
const SHRINK_1: &str = include_str!("../shaders/shrink_1.frag");
const SHRINK_8: &str = include_str!("../shaders/shrink_8.frag");
/// Anno 1800's csReduceZ also skips a depth of 0.
const ZERO: [&str; 2] = ["#define ZERO_IS_NOTHING false", "#define ZERO_IS_NOTHING true"];
const TILE: i32 = 16; // pixels that a step takes in, each way
const ENDS: usize = PARTS * 2; // low and high of each part

/// What of a view is measured.
pub struct View<'a> {
    pub projection: &'a Matrix,
    pub view: &'a Matrix,
    pub size: [i32; 2],
    /// Nothing was drawn where the depth is at least this.
    pub empty: f64,
    /// Whether the picture has parts that something shines through.
    pub see_through: bool,
}

/// How the bounds of the parts are measured.
pub struct Bounds<'a> {
    pub light: &'a Matrix,
    /// The texture of `Fit::ends`.
    pub ends: u32,
    pub overlap: f64,
    pub plane_limit: f64,
    /// The part that holds all of the view.
    pub volume: Option<usize>,
    /// Lines from the first upwards reach the second ahead.
    pub sky: [f64; 2],
}

pub struct Measure {
    solid: DepthTarget,
    /// The texture that has the solid parts in this picture: that of `solid`, or a given one.
    first: u32,
    after: DepthTarget,
    /// The pictures that shrink, the largest first.
    steps: Vec<Target>,
    distances: Program,
    bounds: Program,
    shrink: [Program; 2],
    /// A drawing without corners of its own needs one.
    array: u32,
}

fn floats(own: &[f64]) -> Vec<f32> {
    own.iter().map(|&at| at as f32).collect()
}

fn sizes([mut across, mut down]: [i32; 2]) -> Vec<[i32; 2]> {
    let mut found = Vec::new();
    loop {
        (across, down) = ((across + TILE - 1) / TILE, (down + TILE - 1) / TILE);
        found.push([across, down]);
        if (across, down) == (1, 1) {
            return found;
        }
    }
}

impl Measure {
    pub fn new(gl: &Gl, zero_is_nothing: bool) -> Result<Self, String> {
        let distances = DISTANCES.replacen(ZERO[0], ZERO[usize::from(zero_is_nothing)], 1);
        let mut array = 0;
        gl.makes_array(&mut array);
        Ok(Self {
            solid: DepthTarget::default(),
            first: 0,
            after: DepthTarget::default(),
            steps: Vec::new(),
            distances: Program::new(gl, SCREEN, &distances)?,
            bounds: Program::new(gl, SCREEN, BOUNDS)?,
            shrink: [Program::new(gl, SCREEN, SHRINK_1)?, Program::new(gl, SCREEN, SHRINK_8)?],
            array,
        })
    }

    /// The depth of the picture; *draw* draws the solid parts, or with true those that something
    /// shines through. *laid*: the solid parts, if they are drawn already.
    pub fn depths(
        &mut self,
        gl: &Gl,
        view: &View,
        laid: Option<&Target>,
        mut draw: impl FnMut(bool),
    ) -> Result<(), String> {
        let from = match laid {
            Some(own) => {
                self.first = own.depth;
                own.buffer
            }
            None => {
                self.solid.ready(gl, view.size, false)?;
                self.solid.begin(gl);
                draw(false);
                self.first = self.solid.texture;
                self.solid.buffer
            }
        };
        if view.see_through {
            self.after.ready(gl, view.size, false)?;
            self.after.begin(gl);
            let [across, down] = view.size;
            // What is solid was just drawn: only the rest comes on top.
            gl.glBindFramebuffer(READ_FRAMEBUFFER, from);
            gl.glBlitFramebuffer(
                0,
                0,
                across,
                down,
                0,
                0,
                across,
                down,
                DEPTH_BUFFER_BIT,
                NEAREST as u32,
            );
            gl.glBindFramebuffer(FRAMEBUFFER, self.after.buffer);
            draw(true);
        }
        let wanted = sizes(view.size);
        if self.steps.iter().map(|own| own.size).ne(wanted.iter().copied()) {
            self.steps.drain(..).for_each(|mut own| own.forget(gl));
            for size in wanted {
                let mut step = Target::new(RGBA32F, ENDS, false);
                step.ready(gl, size, 0)?;
                self.steps.push(step);
            }
        }
        Ok(())
    }

    /// The textures of `depths`: the solid parts, and with those that something shines through.
    pub fn pictures(&self, see_through: bool) -> [u32; 2] {
        [self.first, if see_through { self.after.texture } else { self.first }]
    }

    /// The nearest distance ahead that the picture shows, and the farthest negated: a texture of
    /// one pixel, until the next measure.
    pub fn distances(&mut self, gl: &Gl, view: &View) -> Result<u32, String> {
        let projection = view.projection;
        let reach =
            [projection[14] / (projection[10] - 1.0), projection[14] / (projection[10] + 1.0)];
        begin(gl, self.array, &mut self.distances, view, [self.first, self.after.texture])?;
        self.distances.set_one(gl, "u_reach", &Value::Floats(2, floats(&reach)));
        Ok(self.shrunk(gl, 1)[0])
    }

    /// What each part shows in the view of the light: textures of one pixel with the lowest corner
    /// of each, then with the highest negated.
    pub fn bounds(&mut self, gl: &Gl, view: &View, own: &Bounds) -> Result<&[u32], String> {
        let to_world = back(view.view).ok_or("a view without a way back")?;
        begin(gl, self.array, &mut self.bounds, view, [self.first, self.after.texture])?;
        bind(gl, 2, own.ends);
        let matrix = |own: &Matrix| Value::Matrices4(floats(own));
        let one = |own: f64| Value::Floats(1, vec![own as f32]);
        for (name, value) in [
            ("u_to_world", matrix(&to_world)),
            ("u_view", matrix(view.view)),
            ("u_sun_view", matrix(own.light)),
            ("u_eye", Value::Floats(3, floats(&to_world[12..15]))),
            ("u_ends", Value::Ints(1, vec![2])),
            ("u_overlap", one(own.overlap)),
            ("u_plane_limit", one(own.plane_limit)),
            ("u_volume", Value::Ints(1, vec![own.volume.map_or(-1, |part| part as i32)])),
            ("u_sky", Value::Floats(2, floats(&own.sky))),
        ] {
            self.bounds.set_one(gl, name, &value);
        }
        // The high ends are negated, so that every step only looks for the smallest.
        Ok(self.shrunk(gl, ENDS))
    }

    /// Draw with the program in use, shrink that to one pixel: its textures.
    fn shrunk(&mut self, gl: &Gl, count: usize) -> &[u32] {
        let program = &mut self.shrink[usize::from(count > 1)];
        for (at, step) in self.steps.iter().enumerate() {
            if at > 0 {
                gl.glUseProgram(program.id);
                // The bones stay in their unit for the whole picture.
                let units: Vec<i32> =
                    (0..count as i32).map(|own| own + i32::from(own >= BONES as i32)).collect();
                for (&unit, &texture) in units.iter().zip(&self.steps[at - 1].colors) {
                    bind(gl, unit as u32, texture);
                }
                program.set_one(gl, "u_from", &Value::Ints(1, units));
            }
            step.begin(gl, count);
            // SAFETY: the context is current on this thread (`Gl::load`); the array that is bound
            // has no streams, the shader makes the corners from their numbers.
            unsafe { (gl.glDrawArrays)(TRIANGLES, 0, 3) };
        }
        gl.glActiveTexture(TEXTURE0);
        gl.glBindVertexArray(0);
        self.steps.last().map_or(&[], |own| &own.colors[..count])
    }

    pub fn forget(&mut self, gl: &Gl) {
        self.solid.forget(gl);
        self.after.forget(gl);
        self.steps.drain(..).for_each(|mut own| own.forget(gl));
        let [one, all] = &self.shrink;
        for program in [&self.distances, &self.bounds, one, all] {
            gl.glDeleteProgram(program.id);
        }
        gl.deletes_array(self.array);
        self.array = 0;
    }
}

fn bind(gl: &Gl, unit: u32, texture: u32) {
    gl.glActiveTexture(TEXTURE0 + unit);
    gl.glBindTexture(TEXTURE_2D, texture);
}

/// Use the *program* that reads the depths of *view*.
fn begin(
    gl: &Gl,
    array: u32,
    program: &mut Program,
    view: &View,
    [solid, after]: [u32; 2],
) -> Result<(), String> {
    let to_view = back(view.projection).ok_or("a projection without a way back")?;
    gl.glUseProgram(program.id);
    gl.glDisable(DEPTH_TEST);
    gl.glDisable(BLEND);
    gl.glDisable(CULL_FACE);
    gl.glBindVertexArray(array);
    bind(gl, 0, solid);
    bind(gl, 1, if view.see_through { after } else { solid });
    program.set_one(gl, "u_depth", &Value::Ints(1, vec![0]));
    program.set_one(gl, "u_after", &Value::Ints(1, vec![1]));
    program.set_one(gl, "u_to_view", &Value::Matrices4(floats(&to_view)));
    program.set_one(gl, "u_empty", &Value::Floats(1, vec![view.empty as f32]));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_shrinks_to_one_pixel() {
        assert_eq!(sizes([3840, 2160]), [[240, 135], [15, 9], [1, 1]]);
        assert_eq!(sizes([1, 1]), [[1, 1]]);
    }

    #[test]
    fn the_shader_says_whether_zero_is_nothing() {
        assert_eq!(DISTANCES.matches(ZERO[0]).count(), 1);
    }
}
