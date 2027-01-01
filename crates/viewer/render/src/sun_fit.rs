//! The parts of the sun's shadow map, fitted on the card to what the picture shows, as the games
//! do it: the processor never waits for what was measured. The numbers land in a uniform block
//! that the scene shader and the depth shader read (`SunFound`).
use std::ffi::{CStr, c_void};

use crate::bones::UNIT as BONES;
use crate::gl::*;
use crate::matrix::{Matrix, Point, dot};
use crate::measure::SCREEN;
use crate::program::Program;
use crate::scene::Value;
use crate::split::{Glide, PARTS, Split};
use crate::targets::Target;

pub(crate) const BLOCK: (u32, &CStr) = (3, c"SunFound"); // the lamps have 0 to 2
const UNIFORM_BUFFER: u32 = 0x8A11;
const DYNAMIC_COPY: u32 = 0x88EA;
const TEXELS: i32 = 2 * PARTS as i32 + 4 * PARTS as i32;
const BYTES: isize = TEXELS as isize * 16;

/// The buffer behind the block, with nothing in it.
pub fn buffer(gl: &Gl) -> u32 {
    let (mut own, nothing) = (0, [0_u8; BYTES as usize]);
    gl.makes_buffer(&mut own);
    gl.glBindBuffer(UNIFORM_BUFFER, own);
    gl.fills_buffer(UNIFORM_BUFFER, &nothing, DYNAMIC_COPY);
    bind(gl, own);
    own
}

/// The shaders read this one from now on.
pub fn bind(gl: &Gl, buffer: u32) {
    gl.glBindBufferBase(UNIFORM_BUFFER, BLOCK.0, buffer);
}

/// What the ends of one picture are worked out from.
pub struct View<'a> {
    pub count: usize,
    pub eye: Point,
    pub ahead: Point,
    pub glide: Option<&'a Glide>,
}

/// Whether the ends of a view that stands still have arrived.
enum Asked {
    Nothing,
    Waits(*const c_void),
    Arrived,
}

pub struct Fit {
    ends: Program,
    fit: Program,
    array: u32,
    /// Of this picture and of the one before.
    both: [Target; 2],
    row: Target,
    last: Option<(usize, Point, Point)>,
    asked: Asked,
    answer: u32,
}

impl Fit {
    pub fn new(gl: &Gl) -> Result<Self, String> {
        let mut array = 0;
        gl.makes_array(&mut array);
        let mut own = Self {
            ends: Program::new(gl, SCREEN, include_str!("../shaders/sun_ends.frag"))?,
            fit: Program::new(gl, SCREEN, include_str!("../shaders/sun_fit.frag"))?,
            array,
            both: [Target::new(RGBA32F, 1, false), Target::new(RGBA32F, 1, false)],
            row: Target::new(RGBA32F, 1, false),
            last: None,
            asked: Asked::Nothing,
            answer: 0,
        };
        for target in &mut own.both {
            target.ready(gl, [2, 1], 0)?;
        }
        own.row.ready(gl, [TEXELS, 1], 0)?;
        Ok(own)
    }

    /// Nothing glides from the last picture.
    pub fn another(&mut self) {
        self.last = None;
    }

    /// Where the parts end now, for `fits` and for what is measured next: its texture.
    /// *distances*: the texture that `Measure::distances` made.
    pub fn ends(&mut self, gl: &Gl, split: &Split, view: &View, distances: u32) -> u32 {
        let share = match (view.glide, self.last) {
            (Some(glide), Some((count, eye, ahead))) if count == view.count => {
                let way: Point = std::array::from_fn(|axis| view.eye[axis] - eye[axis]);
                glide.share(dot(way, way).sqrt(), dot(view.ahead, ahead))
            }
            _ => 0.0,
        };
        self.last = Some((view.count, view.eye, view.ahead));
        // Not the last part: its end is where the shadows stop.
        let stays = std::array::from_fn(|part| if part + 1 < view.count { share } else { 0.0 });
        let wanted = split.wanted(view.count);
        self.both.swap(0, 1);
        let [now, last] = &self.both;
        now.begin(gl, 1);
        begin(gl, &self.ends, self.array);
        for (unit, name, texture) in [(0, "u_from", distances), (1, "u_last", last.colors[0])] {
            texture_at(gl, unit, texture);
            self.ends.set_one(gl, name, &Value::Ints(1, vec![unit as i32]));
        }
        for (name, value) in [
            ("u_within", floats(&wanted.within)),
            ("u_power", floats(&wanted.power)),
            ("u_factor", floats(&wanted.factor)),
            ("u_fixed", floats(&wanted.fixed)),
            ("u_stays", floats::<PARTS>(&stays)),
            ("u_seen", floats(&[split.seen()])),
        ] {
            self.ends.set_one(gl, name, &value);
        }
        // SAFETY: the context is current on this thread (`Gl::load`); the array that is bound has
        // no streams, the shader makes the corners from their numbers.
        unsafe { (gl.glDrawArrays)(TRIANGLES, 0, 3) };
        now.colors[0]
    }

    /// Put a box around what each part shows and write all into the *buffer* of the block.
    /// *found*: the textures of `Measure::bounds`; *more*: what the last part holds besides.
    pub fn fits(
        &mut self,
        gl: &Gl,
        (split, count, bias): (&Split, usize, [f64; 2]),
        light: &Matrix,
        found: &[u32],
        [low, high]: [Point; 2],
        buffer: u32,
    ) {
        self.row.begin(gl, 1);
        begin(gl, &self.fit, self.array);
        let units: Vec<i32> =
            (0..found.len() as i32).map(|own| own + i32::from(own >= BONES as i32)).collect();
        for (&unit, &texture) in units.iter().zip(found) {
            texture_at(gl, unit as u32, texture);
        }
        let last = found.len() as u32 + 1;
        texture_at(gl, last, self.both[0].colors[0]);
        for (name, value) in [
            ("u_from", Value::Ints(1, units)),
            ("u_ends", Value::Ints(1, vec![last as i32])),
            ("u_light", Value::Matrices4(light.iter().map(|&at| at as f32).collect())),
            ("u_count", Value::Ints(1, vec![count as i32])),
            ("u_more_low", floats(&low)),
            ("u_more_high", floats(&high)),
            ("u_margin", floats(&[split.margin])),
            ("u_bias", floats(&bias)),
        ] {
            self.fit.set_one(gl, name, &value);
        }
        // SAFETY: the context is current on this thread (`Gl::load`); the array that is bound
        // has no streams, the shader makes the corners from their numbers.
        unsafe { (gl.glDrawArrays)(TRIANGLES, 0, 3) };
        gl.glReadBuffer(COLOR_PLACE);
        gl.glBindBuffer(PIXEL_PACK_BUFFER, buffer);
        // SAFETY: the context is current on this thread (`Gl::load`); a buffer is bound for it,
        // so null is its beginning.
        unsafe { (gl.glReadPixels)(0, 0, TEXELS, 1, RGBA, FLOAT, std::ptr::null_mut()) };
        gl.glBindBuffer(PIXEL_PACK_BUFFER, 0);
        gl.glActiveTexture(TEXTURE0);
        gl.glBindVertexArray(0);
    }

    /// The view is another one.
    pub fn moved(&mut self, gl: &Gl) {
        if let Asked::Waits(fence) = std::mem::replace(&mut self.asked, Asked::Nothing) {
            // SAFETY: the context is current on this thread (`Gl::load`); the driver gave this
            // fence, and it is deleted only once, when it is taken out.
            unsafe { (gl.glDeleteSync)(fence) };
        }
    }

    /// The same view again: whether its ends have arrived, as far as the card has said so.
    pub fn arrived(&mut self, gl: &Gl) -> bool {
        let Asked::Waits(fence) = self.asked else { return self.has_arrived() };
        // SAFETY: the context is current on this thread (`Gl::load`); the driver gave this fence,
        // and it is deleted only once, when it is taken out.
        let state = unsafe { (gl.glClientWaitSync)(fence, 0, 0) };
        if ![ALREADY_SIGNALED, CONDITION_SATISFIED].contains(&state) {
            return false;
        }
        self.moved(gl);
        let mut moving = [1.0_f32; 4];
        gl.glBindBuffer(PIXEL_PACK_BUFFER, self.answer);
        // SAFETY: the context is current on this thread (`Gl::load`); the list has four floats,
        // 16 bytes.
        unsafe { (gl.glGetBufferSubData)(PIXEL_PACK_BUFFER, 0, 16, moving.as_mut_ptr().cast()) };
        gl.glBindBuffer(PIXEL_PACK_BUFFER, 0);
        if moving[0] == 0.0 {
            self.asked = Asked::Arrived;
        }
        self.has_arrived()
    }

    pub fn has_arrived(&self) -> bool {
        matches!(self.asked, Asked::Arrived)
    }

    /// Ask whether the ends that were just drawn still glide, for `arrived` of a later picture.
    pub fn ask(&mut self, gl: &Gl) {
        if !matches!(self.asked, Asked::Nothing) {
            return;
        }
        if self.answer == 0 {
            gl.makes_buffer(&mut self.answer);
            gl.glBindBuffer(PIXEL_PACK_BUFFER, self.answer);
            gl.makes_room(PIXEL_PACK_BUFFER, 16, STREAM_READ);
        }
        gl.glBindFramebuffer(READ_FRAMEBUFFER, self.both[0].buffer);
        gl.glReadBuffer(COLOR_PLACE);
        gl.glBindBuffer(PIXEL_PACK_BUFFER, self.answer);
        // SAFETY: the context is current on this thread (`Gl::load`); a buffer is bound for it,
        // so null is its beginning.
        unsafe { (gl.glReadPixels)(1, 0, 1, 1, RGBA, FLOAT, std::ptr::null_mut()) };
        gl.glBindBuffer(PIXEL_PACK_BUFFER, 0);
        // SAFETY: the context is current on this thread (`Gl::load`).
        let fence = unsafe { (gl.glFenceSync)(COMMANDS_COMPLETE, 0) };
        if !fence.is_null() {
            self.asked = Asked::Waits(fence);
        }
    }

    pub fn forget(&mut self, gl: &Gl) {
        self.moved(gl);
        self.both.iter_mut().chain([&mut self.row]).for_each(|own| own.forget(gl));
        gl.glDeleteProgram(self.ends.id);
        gl.glDeleteProgram(self.fit.id);
        gl.deletes_array(self.array);
        gl.deletes_buffer(self.answer);
    }
}

fn floats<const N: usize>(own: &[f64; N]) -> Value {
    Value::Floats(N as _, own.iter().map(|&at| at as f32).collect())
}

/// Use the *program* for a picture without corners of its own.
fn begin(gl: &Gl, program: &Program, array: u32) {
    gl.glUseProgram(program.id);
    gl.glDisable(DEPTH_TEST);
    gl.glDisable(BLEND);
    gl.glDisable(CULL_FACE);
    gl.glBindVertexArray(array);
}

fn texture_at(gl: &Gl, unit: u32, texture: u32) {
    gl.glActiveTexture(TEXTURE0 + unit);
    gl.glBindTexture(TEXTURE_2D, texture);
}
