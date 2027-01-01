//! Depth blur and contact shadows: an effect of the viewer's own, no part of a game. What is far
//! before or behind the model is soft, and corners are darker. The twin of `_draw_post` in
//! app/gl_viewer.py; its numbers are typed there too, by eye.
use crate::gl::*;
use crate::matrix::{Matrix, back, moved};
use crate::program::Program;
use crate::scene::{Settings, Value};
use crate::targets::Target;

const VERTEX: &str = include_str!("../shaders/behind.vert");
const FRAGMENT: &str = include_str!("../shaders/depth_blur.frag");

const LEAST_FOCUS: f64 = 0.01;
/// Sharp is this much of the model's radius before and behind its middle.
const SHARP: f64 = 1.6;
const LEAST_SHARP: f64 = 0.05;
/// How wide the blur is in pixels, by the height of the picture.
const BLUR: [f64; 2] = [1.5, 5.0];
const BLUR_BY_HEIGHT: f64 = 3.2 / 900.0;
/// How far a corner reaches and what counts as one, by the radius, and the least of both.
const REACH: [f64; 2] = [0.12, 0.02];
const BIAS: [f64; 2] = [0.008, 0.004];
const DARKNESS: f32 = 0.35;

pub struct DepthBlur {
    program: Program,
    /// The picture as it was.
    copied: Target,
    /// A drawing without corners of its own needs one.
    array: u32,
}

/// How the model is seen.
pub struct Seen<'a> {
    pub projection: &'a Matrix,
    pub view: &'a Matrix,
    pub middle: [f64; 3],
    pub radius: f64,
    /// The game's own shade in corners is in the light already.
    pub is_shaded: bool,
}

fn settings(seen: &Seen, size: [i32; 2]) -> Option<Settings> {
    let float = |own: f64| Value::Floats(1, vec![own as f32]);
    let matrix = |own: &Matrix| Value::Matrices4(own.map(|one| one as f32).to_vec());
    let (radius, [wide, high]) = (seen.radius.max(1e-4), size);
    let focus = (-moved(seen.view, seen.middle)[2]).max(LEAST_FOCUS);
    let by_radius = |[share, least]: [f64; 2]| (radius * share).max(least);
    let blur = (f64::from(high) * BLUR_BY_HEIGHT).clamp(BLUR[0], BLUR[1]);
    let found = [
        ("u_scene", Value::Ints(1, vec![0])),
        ("u_depth", Value::Ints(1, vec![1])),
        ("u_inv_proj", matrix(&back(seen.projection)?)),
        ("u_proj", matrix(seen.projection)),
        ("u_resolution", Value::Floats(2, vec![wide as f32, high as f32])),
        ("u_focus", float(focus)),
        ("u_focus_range", float((radius * SHARP).max(LEAST_SHARP))),
        ("u_dof_px", float(blur)),
        ("u_ao_radius", float(by_radius(REACH))),
        ("u_ao_strength", Value::Floats(1, vec![if seen.is_shaded { 0.0 } else { DARKNESS }])),
        ("u_ao_bias", float(by_radius(BIAS))),
    ];
    Some(found.map(|(name, value)| (name.into(), value)).into())
}

impl DepthBlur {
    pub fn new(gl: &Gl) -> Result<Self, String> {
        let program = Program::new(gl, VERTEX, FRAGMENT)?;
        let mut array = 0;
        gl.makes_array(&mut array);
        Ok(Self { program, copied: Target::new(RGBA8, 1, false), array })
    }

    /// Change the finished picture in the framebuffer *into*. *depth*: `Finish::copy_depth` of
    /// the same scene.
    pub fn draw(
        &mut self,
        gl: &Gl,
        into: u32,
        depth: u32,
        size: [i32; 2],
        seen: &Seen,
    ) -> Result<(), String> {
        let Some(settings) = settings(seen, size) else { return Ok(()) };
        let is_new = self.copied.buffer == 0 || self.copied.size != size;
        self.copied.ready(gl, size, 0)?;
        let [wide, high] = size;
        gl.glActiveTexture(TEXTURE0);
        gl.glBindTexture(TEXTURE_2D, self.copied.colors[0]);
        if is_new {
            for what in [TEXTURE_MIN_FILTER, TEXTURE_MAG_FILTER] {
                gl.glTexParameteri(TEXTURE_2D, what, LINEAR);
            }
        }
        gl.glBindFramebuffer(READ_FRAMEBUFFER, into);
        gl.glBindFramebuffer(DRAW_FRAMEBUFFER, self.copied.buffer);
        let (what, how) = (COLOR_BUFFER_BIT, NEAREST as u32);
        gl.glBlitFramebuffer(0, 0, wide, high, 0, 0, wide, high, what, how);
        gl.glBindFramebuffer(FRAMEBUFFER, into);
        gl.glViewport(0, 0, wide, high);
        for what in [DEPTH_TEST, BLEND, CULL_FACE] {
            gl.glDisable(what);
        }
        gl.glUseProgram(self.program.id);
        gl.glActiveTexture(TEXTURE0 + 1);
        gl.glBindTexture(TEXTURE_2D, depth);
        gl.glActiveTexture(TEXTURE0);
        self.program.set(gl, &settings);
        gl.glBindVertexArray(self.array);
        // SAFETY: the context is current on this thread (`Gl::load`); the array that is bound
        // has no streams, the shader makes the corners from their numbers.
        unsafe { (gl.glDrawArrays)(TRIANGLES, 0, 3) };
        gl.glBindVertexArray(0);
        gl.glEnable(DEPTH_TEST);
        Ok(())
    }

    pub fn forget(&mut self, gl: &Gl) {
        self.copied.forget(gl);
        gl.deletes_array(self.array);
        gl.glDeleteProgram(self.program.id);
    }
}
