//! The bits that fall from the burning hole, with the textures of the walls that they were part
//! of: the twin of app/gl_burn_bits.py. A look of the viewer.
use crate::gl::*;
use crate::program::Program;
use crate::scene::{Alpha, Material, Settings, Value};

/// How many numbers a corner has, as bits.vert reads them.
pub const FLOATS: usize = 25;
const ATTRIBUTES: [i32; 9] = [3, 2, 3, 2, 3, 3, 3, 4, 2];

/// What of the corners has which material.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bits {
    pub numbers: Vec<f32>,
    /// The material, the first corner and how many.
    pub runs: Vec<(usize, i32, i32)>,
}

pub struct BitsPass {
    program: Program,
    array: u32,
    buffer: u32,
}

impl BitsPass {
    pub fn new(gl: &Gl) -> Result<Self, String> {
        let program = Program::new(
            gl,
            include_str!("../shaders/bits.vert"),
            include_str!("../shaders/bits.frag"),
        )?;
        let (mut array, mut buffer) = (0, 0);
        gl.makes_array(&mut array);
        gl.makes_buffer(&mut buffer);
        gl.glBindVertexArray(array);
        gl.glBindBuffer(ARRAY_BUFFER, buffer);
        let mut before = 0;
        for (place, many) in (0..).zip(ATTRIBUTES) {
            let (step, at) = (FLOATS * size_of::<f32>(), before as usize * size_of::<f32>());
            gl.reads_floats(buffer, place, many, step, at);
            before += many;
        }
        gl.glBindVertexArray(0);
        Ok(Self { program, array, buffer })
    }

    /// Those that are drawn from now on.
    pub fn takes(&self, gl: &Gl, own: &Bits) {
        gl.glBindBuffer(ARRAY_BUFFER, self.buffer);
        gl.fills_buffer(ARRAY_BUFFER, &own.numbers, STATIC_DRAW);
    }

    /// Draw them as they are *seconds* after the hole was lit, into the light of the scene.
    /// *settings*: those of the scene; *falls*: how fast they get faster.
    pub fn draw<'a>(
        &mut self,
        gl: &Gl,
        settings: &Settings,
        own: &Bits,
        (seconds, falls, sun): (f64, f64, [f32; 3]),
        material: impl Fn(usize) -> Option<&'a Material>,
    ) {
        let one = |own: f64| Value::Floats(1, vec![own as f32]);
        gl.glUseProgram(self.program.id);
        self.program.set(gl, settings);
        self.program.set_one(gl, "u_now", &one(seconds));
        self.program.set_one(gl, "u_gravity", &one(falls));
        self.program.set_one(gl, "u_sun", &Value::Floats(3, sun.to_vec()));
        self.program.set_one(gl, "u_tex", &Value::Ints(1, vec![0]));
        gl.glEnable(DEPTH_TEST);
        gl.glDepthFunc(LESS);
        gl.glDepthMask(1);
        gl.glDisable(BLEND);
        gl.glDisable(CULL_FACE);
        gl.glActiveTexture(TEXTURE0);
        gl.glBindVertexArray(self.array);
        for &(number, first, many) in &own.runs {
            let Some(material) = material(number) else { continue };
            let set = |name: &str| material.settings.iter().find(|own| own.0 == name);
            let factor = set("u_factor").map(|own| own.1.clone());
            let factor = factor.unwrap_or(Value::Floats(4, vec![1.0; 4]));
            self.program.set_one(gl, "u_factor", &factor);
            let limit = if material.alpha == Alpha::Mask { 0.5 } else { -1.0 };
            self.program.set_one(gl, "u_cutoff", &one(limit));
            let texture = material.textures.iter().find(|own| own.0 == 0);
            gl.glBindTexture(TEXTURE_2D, texture.map_or(0, |own| own.1));
            // SAFETY: the context is current on this thread (`Gl::load`); `Bits::runs` are
            // ranges of the corners that `takes` has filled.
            unsafe { (gl.glDrawArrays)(TRIANGLES, first, many) };
        }
        gl.glBindVertexArray(0);
    }
}
