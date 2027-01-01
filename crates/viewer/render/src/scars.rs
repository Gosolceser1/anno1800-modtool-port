//! What a building that came down leaves on the ground: cracks, a dent and dust, laid over
//! whatever stands or lies there. The twin of app/gl_ground_marks.py. As the games lay their
//! decals: each pixel asks the picture's depth which place it shows. Where nothing is drawn
//! beside the building it takes the height that the building stands on: dust lies there and dents,
//! but no cracks, which would hang in the air.
use crate::gl::*;
use crate::program::Program;
use crate::scene::{Settings, Value};
use crate::sun_shadow::{self, SunShadow};

const MOST: usize = 6;

/// One mark.
#[derive(Clone, Copy, Debug)]
pub struct Scar {
    pub is_dent: bool,
    /// x and z, how far it reaches to each side, its turn, and so much of it shows.
    pub place: [f64; 2],
    pub room: f64,
    pub turn: f64,
    pub shown: f64,
}

/// All that lies in one picture, on the height *ground*.
pub struct Lies {
    pub scars: Vec<Scar>,
    pub ground: f64,
    /// The dust: x and z of its middle, half its width and depth, how high it lies on things, and
    /// so much of it shows.
    pub middle: [f64; 2],
    pub half: [f64; 2],
    pub high: f64,
    pub shown: f64,
    pub color: [f64; 3],
}

pub struct Scars {
    program: Program,
    empty: u32,
    /// The pictures of a crack and of a dent; a game has not both.
    pictures: [Option<u32>; 2],
}

impl Scars {
    pub fn new(gl: &Gl, pictures: [Option<u32>; 2]) -> Result<Self, String> {
        let program = Program::new(
            gl,
            include_str!("../shaders/scars.vert"),
            &sun_shadow::within(include_str!("../shaders/scars.frag")),
        )?;
        let mut empty = 0;
        gl.makes_array(&mut empty);
        Ok(Self { program, empty, pictures })
    }

    /// Lay them over the scene, whose *depth* so far is in that texture. *settings*: those of the
    /// scene (`light::settings`). *sun*: its shadow. *left*: so much of it all is still there.
    pub fn draw(
        &mut self,
        gl: &Gl,
        (settings, sun): (&Settings, Option<&SunShadow>),
        depth: u32,
        (lies, left): (&Lies, f64),
    ) {
        let there = |own: &&Scar| self.pictures[usize::from(own.is_dent)].is_some();
        let scars: Vec<&Scar> = lies.scars.iter().filter(there).take(MOST).collect();
        let floats = |many: u8, own: &[f64]| {
            Value::Floats(many, own.iter().map(|&own| own as f32).collect())
        };
        let where_: Vec<f64> =
            scars.iter().flat_map(|own| [own.place[0], own.place[1], own.room, own.turn]).collect();
        let looks: Vec<f64> = scars
            .iter()
            .flat_map(|own| [f64::from(u8::from(own.is_dent)), left * own.shown])
            .collect();
        let ([x, z], [wide, deep]) = (lies.middle, lies.half);
        let mut own = vec![
            ("u_ground", floats(1, &[lies.ground])),
            ("u_dust", floats(4, &[x, z, wide.max(1e-6), deep.max(1e-6)])),
            ("u_high", floats(1, &[lies.high.max(1e-6)])),
            ("u_lies", floats(1, &[left * lies.shown])),
            ("u_rgb", floats(3, &lies.color)),
            ("u_count", Value::Ints(1, vec![scars.len() as i32])),
        ];
        if !scars.is_empty() {
            own.extend([("u_marks", floats(4, &where_)), ("u_looks", floats(2, &looks))]);
        }
        let textures = [Some(depth), self.pictures[0], self.pictures[1]];
        gl.glUseProgram(self.program.id);
        self.program.set(gl, settings);
        self.program.set(gl, &sun_shadow::settings(sun));
        sun_shadow::bind(gl, sun);
        own.iter().for_each(|(name, value)| self.program.set_one(gl, name, value));
        for (unit, name) in ["u_depth", "u_crack", "u_dent"].into_iter().enumerate() {
            self.program.set_one(gl, name, &Value::Ints(1, vec![unit as i32]));
            gl.glActiveTexture(TEXTURE0 + unit as u32);
            gl.glBindTexture(TEXTURE_2D, textures[unit].unwrap_or(0));
        }
        gl.glActiveTexture(TEXTURE0);
        gl.glDisable(DEPTH_TEST);
        gl.glDisable(CULL_FACE);
        gl.glEnable(BLEND);
        gl.glBlendFuncSeparate(SRC_ALPHA, ONE_MINUS_SRC_ALPHA, ONE, ONE_MINUS_SRC_ALPHA);
        gl.glBindVertexArray(self.empty);
        // SAFETY: the context is current on this thread (`Gl::load`); the array that is bound
        // has no streams, the shader makes the corners from their numbers.
        unsafe { (gl.glDrawArrays)(TRIANGLES, 0, 3) };
        gl.glBindVertexArray(0);
        gl.glDisable(BLEND);
        gl.glEnable(DEPTH_TEST);
    }
}
