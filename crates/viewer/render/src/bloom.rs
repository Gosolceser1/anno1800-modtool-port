//! The bloom of both games, the light around what is very bright: the twin of app/gl_bloom.py. Each
//! game has its own shaders and steps (bloom_1800, bloom_117); here is what they draw with, and
//! what the finished picture adds.
//!
//! Lines go upwards here and downwards in the games' shaders: their `game_pixel` is the games' own.
use std::collections::HashMap;

use crate::curves::{self, Curves};
use crate::gl::*;
use crate::grade::{self, Grade};
use crate::measure::SCREEN;
use crate::program::Program;
use crate::scene::{Settings, Value};
use crate::targets::Target;
use crate::{bloom_117, bloom_1800};

const HEAD: &str = include_str!("../shaders/bloom_head.glsl");
const SCENE: &str = include_str!("../shaders/bloom_scene.glsl");
/// The size of the lists in the shaders.
const MOST: &str = "16";
/// The first of the three units in `finish.frag`.
pub const UNIT: i32 = 4;

/// The numbers of a game's bloom, from the reader of that game.
#[derive(Clone, Debug)]
pub enum Bloom {
    Anno117(anno_files::bloom_117::Bloom),
    Anno1800(anno_files::bloom_1800::Bloom),
}

/// The light of the scene, one a pixel, and what glows over it.
#[derive(Clone, Copy)]
pub struct Lit {
    pub scene: u32,
    pub glow: u32,
    pub size: [i32; 2],
}

/// What the finished picture adds.
#[derive(Clone, Copy, Default)]
pub struct Made {
    /// `u_bloom_game`; 0: nothing.
    pub game: i32,
    /// Anno 1800: the blur and the wider one; Anno 117: bloom, lens flare, dirt.
    pub pictures: [u32; 3],
    pub factors: [f32; 3],
}

impl Made {
    pub fn settings(&self) -> Settings {
        let factors = if self.game == 0 { [1.0, 0.0, 0.0] } else { self.factors };
        [
            ("u_bloom_game", Value::Ints(1, vec![self.game])),
            ("u_bloom_factors", Value::Floats(3, factors.to_vec())),
        ]
        .map(|(name, value)| (name.to_owned(), value))
        .to_vec()
    }
}

/// A picture that a step drew.
#[derive(Clone, Copy)]
pub(crate) struct Drawn {
    buffer: u32,
    pub texture: u32,
    pub size: [i32; 2],
}

/// The programs and pictures of the steps.
#[derive(Default)]
pub struct Steps {
    /// Of the game; the programs have them in their text, so another one asks for `forget`.
    pub(crate) curves: Option<Curves>,
    programs: HashMap<&'static str, Program>,
    pictures: HashMap<(&'static str, usize), Target>,
}

fn source(text: &str, curves: Option<&Curves>) -> String {
    let own = text.replace("@HEAD@", HEAD).replace("@SCENE@", SCENE).replace("@MOST@", MOST);
    curves::into(&grade::into(&own), curves)
}

pub(crate) fn one(own: f64) -> Value {
    Value::Floats(1, vec![own as f32])
}

pub(crate) fn whole(own: i32) -> Value {
    Value::Ints(1, vec![own])
}

pub(crate) fn several<const N: usize>(own: &[[f64; N]]) -> Value {
    Value::Floats(N as u8, own.as_flattened().iter().map(|&one| one as f32).collect())
}

impl Steps {
    /// Make the bloom of *lit*. *dirt*: the picture of Anno 117's lens; *bright*: how far its eye
    /// brightens. A drawing without corners needs the *array* that is bound.
    pub fn run(
        &mut self,
        gl: &Gl,
        bloom: &Bloom,
        lit: Lit,
        grade: Option<&Grade>,
        dirt: Option<u32>,
        bright: f64,
    ) -> Result<Made, String> {
        for what in [BLEND, DEPTH_TEST, CULL_FACE, POLYGON_OFFSET_FILL] {
            gl.glDisable(what);
        }
        match bloom {
            Bloom::Anno1800(own) => bloom_1800::draw(self, gl, own, lit),
            Bloom::Anno117(own) => {
                let dirt = dirt.ok_or("the dirt of the lens")?;
                bloom_117::draw(self, gl, own, lit, grade, dirt, bright)
            }
        }
    }

    /// The picture *name*, *number* in this *size*, read with smooth edges.
    pub(crate) fn picture(
        &mut self,
        gl: &Gl,
        (name, number): (&'static str, usize),
        size: [i32; 2],
        is_small: bool,
    ) -> Result<Drawn, String> {
        let format = if is_small { R11F_G11F_B10F } else { RGBA16F };
        let new = || Target::new(format, 1, false);
        let own = self.pictures.entry((name, number)).or_insert_with(new);
        if own.size != size {
            own.ready(gl, size, 0)?;
            gl.glBindTexture(TEXTURE_2D, own.colors[0]);
            for what in [TEXTURE_MIN_FILTER, TEXTURE_MAG_FILTER] {
                gl.glTexParameteri(TEXTURE_2D, what, LINEAR);
            }
        }
        Ok(Drawn { buffer: own.buffer, texture: own.colors[0], size })
    }

    /// Fill *into* by the shader *text*, called *name*, from *pictures* of the size *from*.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw<const N: usize>(
        &mut self,
        gl: &Gl,
        (name, text): (&'static str, &str),
        into: Drawn,
        from: [i32; 2],
        pictures: &[(&str, u32)],
        settings: [(&str, Value); N],
        more: &Settings,
    ) -> Result<(), String> {
        if !self.programs.contains_key(name) {
            let made = Program::new(gl, SCREEN, &source(text, self.curves.as_ref()))
                .map_err(|error| format!("{name}: {error}"))?;
            self.programs.insert(name, made);
        }
        let Some(program) = self.programs.get_mut(name) else { return Ok(()) };
        gl.glBindFramebuffer(FRAMEBUFFER, into.buffer);
        gl.glViewport(0, 0, into.size[0], into.size[1]);
        gl.glUseProgram(program.id);
        for (unit, (place, texture)) in pictures.iter().enumerate() {
            gl.glActiveTexture(TEXTURE0 + unit as u32);
            gl.glBindTexture(TEXTURE_2D, *texture);
            program.set_one(gl, place, &whole(unit as i32));
        }
        program.set_one(gl, "u_in", &Value::Ints(2, from.to_vec()));
        program.set_one(gl, "u_out", &Value::Ints(2, into.size.to_vec()));
        for (place, value) in &settings {
            program.set_one(gl, place, value);
        }
        program.set(gl, more);
        // SAFETY: the context is current on this thread (`Gl::load`); the array that is bound has
        // no streams, the shader makes the corners from their numbers.
        unsafe { (gl.glDrawArrays)(TRIANGLES, 0, 3) };
        Ok(())
    }

    pub fn forget(&mut self, gl: &Gl) {
        for (_, program) in self.programs.drain() {
            gl.glDeleteProgram(program.id);
        }
        for (_, mut picture) in self.pictures.drain() {
            picture.forget(gl);
        }
    }
}
