//! A black hole in the air: black in its middle, a thin edge of light around it, what is behind it
//! bent, out of a copy of the picture, and the glowing disc of what it tears apart. A look of the
//! viewer; the games have none.
use crate::gl::*;
use crate::program::Program;
use crate::scene::{Settings, Value};

const UNIT: u32 = 4; // the slot of the copy
const CORNERS: i32 = 4;

pub struct Hole {
    program: Program,
    empty: u32,
}

impl Hole {
    pub fn new(gl: &Gl) -> Result<Self, String> {
        let program = Program::new(
            gl,
            include_str!("../shaders/hole.vert"),
            include_str!("../shaders/hole.frag"),
        )?;
        let mut empty = 0;
        gl.makes_array(&mut empty);
        Ok(Self { program, empty })
    }

    /// Draw it at *middle*, half as wide as *wide*, over the scene. *fed*: how much it has
    /// swallowed, 0 to 1, with that its disc glows, which has turned for *clock* seconds.
    /// *settings*: those of the scene; *picture*: a copy of what has been drawn, in its light.
    pub fn draw(
        &mut self,
        gl: &Gl,
        settings: &Settings,
        picture: u32,
        (middle, wide): ([f64; 3], f64),
        [fed, clock]: [f64; 2],
    ) {
        if wide <= 0.0 {
            return;
        }
        let middle = Value::Floats(3, middle.map(|own| own as f32).to_vec());
        gl.glUseProgram(self.program.id);
        self.program.set(gl, settings);
        self.program.set_one(gl, "u_picture", &Value::Ints(1, vec![UNIT as i32]));
        self.program.set_one(gl, "u_middle", &middle);
        for (name, own) in [("u_wide", wide), ("u_fed", fed), ("u_clock", clock)] {
            self.program.set_one(gl, name, &Value::Floats(1, vec![own as f32]));
        }
        gl.glActiveTexture(TEXTURE0 + UNIT);
        gl.glBindTexture(TEXTURE_2D, picture);
        gl.glEnable(DEPTH_TEST);
        gl.glDisable(BLEND);
        gl.glDisable(CULL_FACE);
        gl.glDepthMask(0);
        gl.glBindVertexArray(self.empty);
        // SAFETY: the context is current on this thread (`Gl::load`); the array that is bound
        // has no streams, the shader makes the corners from their numbers.
        unsafe { (gl.glDrawArrays)(TRIANGLE_STRIP, 0, CORNERS) };
        gl.glBindVertexArray(0);
        gl.glDepthMask(1);
        gl.glActiveTexture(TEXTURE0);
    }
}
