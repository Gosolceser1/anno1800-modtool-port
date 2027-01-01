//! Looks how bright the drawn scene is and follows it as Anno 117's eye does
//! (`anno_files::eye_117`): the twin of GLMeshRenderer._brightened, app/gl_readback.py and
//! scene_colours in app/gl_hdr.py.
//!
//! A plain reading of a picture waits until the card has drawn it. While the picture moves the card
//! copies what is looked at into a buffer when it gets there, and that is read some pictures later.
use std::ffi::c_void;
use std::ptr::null_mut;

use anno_files::eye_117;

use crate::gl::*;
use crate::targets::Target;

// This program's own choices: how many pixels it looks at, ...
const ACROSS: usize = 96;
const DOWN: usize = 60;
/// ... after how many seconds without a picture the eye is there at once, and how many are between
/// two looks.
const PAUSE: f64 = 0.5;
const LOOK: f64 = 0.05;
const NUMBERS: usize = ACROSS * DOWN * 4;

struct State {
    seconds: f64,
    bright: f64,
    /// What it would go to without its upper limit.
    direct: f64,
    looked: f64,
}

pub struct Eye {
    rules: eye_117::Eye,
    state: Option<State>,
    /// In the format that is read: the driver waits for the card to convert another.
    small: Target,
    buffer: u32,
    /// Set while the card copies.
    fence: Option<*const c_void>,
}

impl Eye {
    pub fn new(rules: eye_117::Eye) -> Self {
        let small = Target::new(RGBA32F, 1, false);
        Self { rules, state: None, small, buffer: 0, fence: None }
    }

    /// How far to brighten the *scene*, which has one sample a pixel, at this second of a clock.
    /// Not *moves*: it is a still, and the eye is there at once.
    pub fn look(
        &mut self,
        gl: &Gl,
        scene: &Target,
        seconds: f64,
        moves: bool,
    ) -> Result<f64, String> {
        let state = match self.state.take() {
            Some(last) if moves && seconds - last.seconds < PAUSE => {
                self.follow(gl, scene, seconds, last)?
            }
            _ => {
                self.forget_question(gl);
                self.shrink(gl, scene)?;
                let mut found = vec![0.0; NUMBERS];
                // SAFETY: the context is current on this thread (`Gl::load`); the list has room for
                // all NUMBERS.
                unsafe { self.read(gl, found.as_mut_ptr().cast()) };
                let direct = self.rules.direct(covered(&found));
                State { seconds, bright: self.rules.capped(direct), direct, looked: seconds }
            }
        };
        Ok(self.state.insert(state).bright)
    }

    fn follow(
        &mut self,
        gl: &Gl,
        scene: &Target,
        seconds: f64,
        last: State,
    ) -> Result<State, String> {
        let found = self.answer(gl);
        let direct = found.map_or(last.direct, |found| self.rules.direct(covered(&found)));
        let looks = seconds - last.looked >= LOOK;
        if looks && self.fence.is_none() {
            self.shrink(gl, scene)?;
            self.ask(gl);
        }
        let goal = self.rules.capped(direct);
        let bright = self.rules.step(last.bright, goal, seconds - last.seconds);
        Ok(State { seconds, bright, direct, looked: if looks { seconds } else { last.looked } })
    }

    /// By what a colour without light is divided (cExposureBuffer[6]): neither limited upwards nor
    /// followed slowly. None: it has not looked yet.
    pub fn direct(&self) -> Option<f64> {
        self.state.as_ref().map(|own| own.direct)
    }

    /// Evenly spread pixels of the scene, in the framebuffer that is read from now on.
    fn shrink(&mut self, gl: &Gl, scene: &Target) -> Result<(), String> {
        self.small.ready(gl, [ACROSS as i32, DOWN as i32], 0)?;
        let ([across, down], [to_right, to_high]) = (scene.size, self.small.size);
        let (what, how) = (COLOR_BUFFER_BIT, NEAREST as u32);
        gl.glBindFramebuffer(READ_FRAMEBUFFER, scene.buffer);
        gl.glReadBuffer(COLOR_PLACE);
        gl.glBindFramebuffer(DRAW_FRAMEBUFFER, self.small.buffer);
        gl.glBlitFramebuffer(0, 0, across, down, 0, 0, to_right, to_high, what, how);
        gl.glBindFramebuffer(READ_FRAMEBUFFER, self.small.buffer);
        Ok(())
    }

    /// Read what `shrink` made into *into*, a place in the memory or in the buffer that is bound.
    /// # Safety
    /// *into* has room for NUMBERS floats, or it is null and a buffer with that room is bound.
    unsafe fn read(&self, gl: &Gl, into: *mut c_void) {
        // SAFETY: the caller holds what `read` asks for.
        unsafe { (gl.glReadPixels)(0, 0, ACROSS as i32, DOWN as i32, RGBA, FLOAT, into) };
    }

    fn ask(&mut self, gl: &Gl) {
        if self.buffer == 0 {
            gl.makes_buffer(&mut self.buffer);
            gl.glBindBuffer(PIXEL_PACK_BUFFER, self.buffer);
            gl.makes_room(PIXEL_PACK_BUFFER, NUMBERS * 4, STREAM_READ);
        }
        gl.glBindBuffer(PIXEL_PACK_BUFFER, self.buffer);
        // SAFETY: the context is current on this thread (`Gl::load`); a buffer with room for all NUMBERS is bound.
        unsafe { self.read(gl, null_mut()) };
        gl.glBindBuffer(PIXEL_PACK_BUFFER, 0);
        // SAFETY: the context is current on this thread (`Gl::load`).
        let fence = unsafe { (gl.glFenceSync)(COMMANDS_COMPLETE, 0) };
        self.fence = (!fence.is_null()).then_some(fence);
    }

    /// What was asked for, once; None as long as the card is not there.
    fn answer(&mut self, gl: &Gl) -> Option<Vec<f32>> {
        // SAFETY: the context is current on this thread (`Gl::load`); the driver gave this fence,
        // and it is deleted only once, when it is taken out.
        let state = unsafe { (gl.glClientWaitSync)(self.fence?, 0, 0) };
        if ![ALREADY_SIGNALED, CONDITION_SATISFIED].contains(&state) {
            return None;
        }
        self.forget_question(gl);
        let mut found = vec![0.0_f32; NUMBERS];
        gl.glBindBuffer(PIXEL_PACK_BUFFER, self.buffer);
        let bytes = NUMBERS as isize * 4;
        // SAFETY: the context is current on this thread (`Gl::load`); the list has room for all
        // NUMBERS.
        unsafe { (gl.glGetBufferSubData)(PIXEL_PACK_BUFFER, 0, bytes, found.as_mut_ptr().cast()) };
        gl.glBindBuffer(PIXEL_PACK_BUFFER, 0);
        Some(found)
    }

    fn forget_question(&mut self, gl: &Gl) {
        if let Some(fence) = self.fence.take() {
            // SAFETY: the context is current on this thread (`Gl::load`); the driver gave this
            // fence, and it is deleted only once, when it is taken out.
            unsafe { (gl.glDeleteSync)(fence) };
        }
    }

    pub fn forget(&mut self, gl: &Gl) {
        self.forget_question(gl);
        self.small.forget(gl);
        gl.deletes_buffer(self.buffer);
        (self.buffer, self.state) = (0, None);
    }
}

/// The light of the pixels that the scene covers, without the empty background.
fn covered(pixels: &[f32]) -> impl Iterator<Item = [f64; 3]> {
    pixels.as_chunks::<4>().0.iter().map(|own| own.map(f64::from)).filter_map(
        |[red, green, blue, share]| {
            (share > 0.5).then_some([red / share, green / share, blue / share])
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_covered_counts() {
        let own: Vec<_> =
            covered(&[1.0, 2.0, 3.0, 1.0, 9.0, 9.0, 9.0, 0.5, 0.75, 0.0, 1.5, 0.75]).collect();
        assert_eq!(own, [[1.0, 2.0, 3.0], [1.0, 0.0, 2.0]]);
    }
}
