//! The rings that a shot leaves in the air, and a thin line of vapour: the twin of
//! app/gl_shots.py. They are thin as glass: they show what is behind them a little off its place,
//! out of a copy of the picture, and catch a little of the sky's light. A look of the viewer.
use crate::gl::*;
use crate::program::Program;
use crate::scene::{Settings, Value};

const CORNERS: i32 = 6 * 40 * 8; // of one ring: 40 sides around and 8 across, as in rings.vert,
const RINGS: i32 = 6; // and so many of each shot
const UNIT: u32 = 4; // the slot of the copy

/// A shot: where it is, its unit way, how far it has flown and half of how thick it is.
pub struct Flies {
    pub place: [f64; 3],
    pub way: [f64; 3],
    pub flown: f64,
    pub thick: f64,
}

pub struct Rings {
    program: Program,
    empty: u32,
}

impl Rings {
    pub fn new(gl: &Gl) -> Result<Self, String> {
        let program = Program::new(
            gl,
            include_str!("../shaders/rings.vert"),
            include_str!("../shaders/rings.frag"),
        )?;
        let mut empty = 0;
        gl.makes_array(&mut empty);
        Ok(Self { program, empty })
    }

    /// Draw those of all *shots* over the scene. *settings*: those of the scene; *picture*: a
    /// copy of what has been drawn, in the light of the scene and not yet for the screen.
    pub fn draw(&mut self, gl: &Gl, settings: &Settings, picture: u32, shots: &[Flies]) {
        if shots.is_empty() {
            return;
        }
        let three = |own: [f64; 3]| Value::Floats(3, own.map(|own| own as f32).to_vec());
        let one = |own: f64| Value::Floats(1, vec![own as f32]);
        gl.glUseProgram(self.program.id);
        self.program.set(gl, settings);
        self.program.set_one(gl, "u_picture", &Value::Ints(1, vec![UNIT as i32]));
        gl.glActiveTexture(TEXTURE0 + UNIT);
        gl.glBindTexture(TEXTURE_2D, picture);
        gl.glEnable(DEPTH_TEST);
        gl.glDisable(BLEND);
        gl.glDisable(CULL_FACE);
        gl.glDepthMask(0);
        gl.glBindVertexArray(self.empty);
        for shot in shots {
            self.program.set_one(gl, "u_head", &three(shot.place));
            self.program.set_one(gl, "u_way", &three(shot.way));
            self.program.set_one(gl, "u_flown", &one(shot.flown));
            self.program.set_one(gl, "u_thick", &one(shot.thick));
            // SAFETY: the context is current on this thread (`Gl::load`); the array that is
            // bound has no streams, the shader makes the corners from their numbers.
            unsafe { (gl.glDrawArraysInstanced)(TRIANGLES, 0, CORNERS, RINGS + 1) };
        }
        gl.glBindVertexArray(0);
        gl.glDepthMask(1);
        gl.glActiveTexture(TEXTURE0);
    }
}
