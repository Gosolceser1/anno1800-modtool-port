//! Pictures that go to the card while others are drawn, in rounds: the next one starts only when the card has ended
//! the last one, as in Anno 117 (0x1423915c0), whose copies are work of the card too.
use std::ffi::c_void;

use crate::gl::*;

const PIXEL_UNPACK_BUFFER: u32 = 0x88EC;

#[derive(Default)]
pub struct Rounds {
    fence: Option<*const c_void>,
}

impl Rounds {
    /// All that was asked of the card so far is one round.
    pub fn begins(&mut self, gl: &Gl) {
        self.forget(gl);
        // SAFETY: the context is current on this thread (`Gl::load`).
        let fence = unsafe { (gl.glFenceSync)(COMMANDS_COMPLETE, 0) };
        self.fence = (!fence.is_null()).then_some(fence);
        gl.glFlush(); // or the card may never hear of it
    }

    /// Whether the card has ended the last round; it does not wait for it.
    pub fn is_over(&mut self, gl: &Gl) -> bool {
        let Some(fence) = self.fence else { return true };
        // SAFETY: the context is current on this thread (`Gl::load`); the driver gave this fence,
        // and it is deleted only once, when it is taken out.
        let state = unsafe { (gl.glClientWaitSync)(fence, 0, 0) };
        let is_over = [ALREADY_SIGNALED, CONDITION_SATISFIED].contains(&state);
        if is_over {
            self.forget(gl);
        }
        is_over
    }

    pub fn forget(&mut self, gl: &Gl) {
        if let Some(fence) = self.fence.take() {
            // SAFETY: the context is current on this thread (`Gl::load`); the driver gave this
            // fence, and it is deleted only once, when it is taken out.
            unsafe { (gl.glDeleteSync)(fence) };
        }
    }
}

/// Put *file* where the card fetches it by itself, while *does* runs; that gets how to name a part of it.
pub fn fetched<T>(
    gl: &Gl,
    file: &[u8],
    does: impl FnOnce(&dyn Fn(&[u8]) -> *const c_void) -> T,
) -> T {
    let mut buffer = 0;
    gl.makes_buffer(&mut buffer);
    gl.glBindBuffer(PIXEL_UNPACK_BUFFER, buffer);
    gl.fills_buffer(PIXEL_UNPACK_BUFFER, file, STREAM_DRAW);
    let from = file.as_ptr() as usize;
    let done = does(&|part| (part.as_ptr() as usize - from) as *const c_void);
    gl.glBindBuffer(PIXEL_UNPACK_BUFFER, 0);
    gl.deletes_buffer(buffer); // it stays until the card has fetched it
    done
}
