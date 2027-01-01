//! The patch of earth under guns and archers: beside the building there is no ground. The earth
//! is the game's own; how large the patch is and how it frays at its edge is the viewer's.
//! The twin of app/gl_figure_ground.py.
use crate::gl::*;
use crate::program::Program;
use crate::scene::{Settings, Value};
use crate::sun_shadow::{self, SunShadow};

const MOST: usize = 8; // things that get a patch
const REACH: f64 = 1.9; // of their height: how far the earth goes around each
const UNDER: f64 = 0.004; // of their height: so far under the building's own ground

pub struct Earth {
    program: Program,
    empty: u32,
}

/// What stands on it: how high, where, and so much of it is shown.
pub struct Stand<'a> {
    pub places: &'a [[f64; 3]],
    pub tall: f64,
    /// How wide the picture is laid.
    pub tile: f64,
    pub shown: f64,
}

impl Earth {
    pub fn new(gl: &Gl) -> Result<Self, String> {
        let program = Program::new(
            gl,
            include_str!("../shaders/earth.vert"),
            &sun_shadow::within(include_str!("../shaders/earth.frag")),
        )?;
        let mut empty = 0;
        gl.makes_array(&mut empty);
        Ok(Self { program, empty })
    }

    /// Lay the *texture* under them. *settings*: those of the scene (`light::settings`). *sun*: the
    /// shadow of the building.
    pub fn draw(
        &mut self,
        gl: &Gl,
        (settings, sun): (&Settings, Option<&SunShadow>),
        texture: u32,
        on: &Stand,
    ) {
        let feet = &on.places[..on.places.len().min(MOST)];
        if feet.is_empty() {
            return;
        }
        let reach = REACH * on.tall;
        let ends = [0, 2].map(|axis| {
            let along = feet.iter().map(|own| own[axis]);
            along.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), own| {
                (low.min(own), high.max(own))
            })
        });
        let half = ends.iter().map(|own| own.1 - own.0).fold(0.0, f64::max) / 2.0 + reach;
        let middle = ends.map(|own| (own.0 + own.1) / 2.0);
        let floats = |many: u8, own: &[f64]| {
            Value::Floats(many, own.iter().map(|&own| own as f32).collect())
        };
        let flat: Vec<f64> = feet.iter().flat_map(|own| [own[0], own[2]]).collect();
        let own = [
            ("u_field", floats(3, &[middle[0], middle[1], half])),
            ("u_ground", floats(1, &[feet[0][1] - UNDER * on.tall])),
            ("u_feet", floats(2, &flat)),
            ("u_count", Value::Ints(1, vec![feet.len() as i32])),
            ("u_reach", floats(1, &[reach])),
            ("u_tile", floats(1, &[on.tile])),
            ("u_shown", floats(1, &[on.shown])),
            ("u_earth", Value::Ints(1, vec![0])),
        ];
        gl.glUseProgram(self.program.id);
        self.program.set(gl, settings);
        self.program.set(gl, &sun_shadow::settings(sun));
        sun_shadow::bind(gl, sun);
        own.iter().for_each(|(name, value)| self.program.set_one(gl, name, value));
        gl.glActiveTexture(TEXTURE0);
        gl.glBindTexture(TEXTURE_2D, texture);
        gl.glEnable(BLEND);
        gl.glBlendFuncSeparate(SRC_ALPHA, ONE_MINUS_SRC_ALPHA, ONE, ONE_MINUS_SRC_ALPHA);
        gl.glDepthMask(0);
        gl.glBindVertexArray(self.empty);
        // SAFETY: the context is current on this thread (`Gl::load`); the array that is bound
        // has no streams, the shader makes the corners from their numbers.
        unsafe { (gl.glDrawArraysInstanced)(TRIANGLE_STRIP, 0, 4, 1) };
        gl.glBindVertexArray(0);
        gl.glDepthMask(1);
        gl.glDisable(BLEND);
    }
}
