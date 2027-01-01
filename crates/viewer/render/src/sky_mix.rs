//! The sky of an hour, blended on the card out of two others once for each hour that is shown. Anno 1800 has three pictures
//! for that. Those of Anno 117 are worked out while its light glides from one hour to another, and take turns in two places.
use anno_files::environment::{Cube, Skies};

use crate::gl::*;
use crate::program::Program;
use crate::scene::Value;
use crate::sky_cubes::{CUBE, FIRST_SIDE, SkyCubes};

const SCREEN: &str = include_str!("../shaders/screen.vert");
const MIX: &str = include_str!("../shaders/sky_mix.frag");
const SIDES: u32 = 6;

pub struct SkyMix {
    /// Noon, dawn and night, as the document of Anno 1800 numbers them; of Anno 117 two places. None: not there.
    pictures: [Option<SkyCubes>; 3],
    /// They are places for skies that come later.
    are_places: bool,
    program: Program,
    /// What the scene is lit by, and which hour it is of.
    mixed: SkyCubes,
    shown: Option<Skies>,
    buffer: u32,
    array: u32,
}

impl SkyMix {
    /// Of those *pictures*. Err: the card does not take the shader.
    pub fn new(gl: &Gl, pictures: [Option<SkyCubes>; 3]) -> Result<Self, String> {
        let program = Program::new(gl, SCREEN, MIX)?;
        let mixed = pictures.iter().flatten().next().map(|own| own.like(gl)).unwrap_or_default();
        let (mut buffer, mut array) = (0, 0);
        gl.makes_frame(&mut buffer);
        gl.makes_array(&mut array);
        Ok(Self { pictures, are_places: false, program, mixed, shown: None, buffer, array })
    }

    /// With two places for skies like *own*, which has to stay.
    pub fn between(gl: &Gl, own: &SkyCubes) -> Result<Self, String> {
        let made = Self::new(gl, [Some(own.like(gl)), Some(own.like(gl)), None])?;
        Ok(Self { are_places: true, ..made })
    }

    /// The first place has now the sky *from*; None: the one that was blended last.
    pub fn begins(&mut self, gl: &Gl, from: Option<&SkyCubes>) {
        if let (true, Some(place)) = (self.are_places, &self.pictures[0]) {
            let from = from.unwrap_or(&self.mixed);
            let with = (&mut self.program, self.buffer, self.array);
            blend(gl, with, [from, from], 0.0, place);
            self.shown = None;
        }
    }

    /// That place has now another sky.
    pub fn takes(&mut self, gl: &Gl, place: usize, own: &Cube) {
        if let (true, Some(Some(place))) = (self.are_places, self.pictures.get(place)) {
            place.takes(gl, own);
            self.shown = None;
        }
    }

    /// The sky as `at` blended it last. None: it is not so blended, as one of its pictures is not there.
    pub fn shown(&self, skies: Skies) -> Option<&SkyCubes> {
        (self.shown == Some(skies)).then_some(&self.mixed)
    }

    /// Blend the sky so.
    pub fn at(&mut self, gl: &Gl, skies: Skies) {
        if self.shown == Some(skies) {
            return;
        }
        let pictures = &self.pictures;
        let picture = |number: usize| pictures.get(number)?.as_ref();
        let Some(first) = picture(skies.first) else { return };
        let second = if skies.share > 0.0 { picture(skies.second) } else { Some(first) };
        let Some(second) = second else { return };
        let with = (&mut self.program, self.buffer, self.array);
        blend(gl, with, [first, second], skies.share, &self.mixed);
        self.shown = Some(skies);
    }

    pub fn forget(&mut self, gl: &Gl) {
        self.pictures.iter_mut().flatten().for_each(|own| own.forget(gl));
        self.mixed.forget(gl);
        gl.deletes_frame(self.buffer);
        gl.deletes_array(self.array);
        gl.glDeleteProgram(self.program.id);
    }
}

/// *with*: the program, a framebuffer and a vertex array.
fn blend(
    gl: &Gl,
    (program, buffer, array): (&mut Program, u32, u32),
    [first, second]: [&SkyCubes; 2],
    share: f64,
    into: &SkyCubes,
) {
    let (before, window) = (gl.bound_frame(), gl.bound_place());
    for what in [BLEND, DEPTH_TEST, CULL_FACE] {
        gl.glDisable(what);
    }
    gl.glBindFramebuffer(FRAMEBUFFER, buffer);
    gl.glBindVertexArray(array);
    gl.glUseProgram(program.id);
    program.set_one(gl, "u_first", &Value::Ints(1, vec![0]));
    program.set_one(gl, "u_second", &Value::Ints(1, vec![1]));
    program.set_one(gl, "u_share", &Value::Floats(1, vec![share as f32]));
    for kind in 0..2 {
        let [from, to, into] = [first, second, into].map(|own| own.cube(kind));
        if from.0 == 0 || to.0 == 0 || into.0 == 0 {
            continue;
        }
        gl.glActiveTexture(TEXTURE0 + 1);
        gl.glBindTexture(CUBE, to.0);
        gl.glActiveTexture(TEXTURE0);
        gl.glBindTexture(CUBE, from.0);
        for (level, side) in (0..).zip(into.1) {
            program.set_one(gl, "u_level", &Value::Floats(1, vec![level as f32]));
            for face in 0..SIDES {
                program.set_one(gl, "u_side", &Value::Ints(1, vec![face as i32]));
                let (place, kind) = (COLOR_PLACE, FIRST_SIDE + face);
                gl.glFramebufferTexture2D(FRAMEBUFFER, place, kind, into.0, level);
                gl.glViewport(0, 0, *side, *side);
                // SAFETY: the context is current on this thread (`Gl::load`); the array that is
                // bound has no streams, the shader makes the corners from their numbers.
                unsafe { (gl.glDrawArrays)(TRIANGLES, 0, 3) };
            }
        }
    }
    gl.glFramebufferTexture2D(FRAMEBUFFER, COLOR_PLACE, FIRST_SIDE, 0, 0);
    gl.glActiveTexture(TEXTURE0 + 1);
    gl.glBindTexture(CUBE, 0);
    gl.glActiveTexture(TEXTURE0);
    gl.glBindTexture(CUBE, 0);
    gl.glBindVertexArray(0);
    gl.glBindFramebuffer(FRAMEBUFFER, before);
    gl.glViewport(window[0], window[1], window[2], window[3]);
}
