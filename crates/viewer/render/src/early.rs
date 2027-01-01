//! Programs that the driver builds while something else goes on. It builds several at once as long as nobody asks how
//! one of them came out; so all that a model needs are begun together, and each is asked for when it is used.
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Once;

use crate::gl::{Gl, Loader};
use crate::program::{Begun, Program};

/// Under both names the same function (KHR_parallel_shader_compile, ARB_parallel_shader_compile).
const THREADS: [&str; 2] = ["glMaxShaderCompilerThreadsKHR", "glMaxShaderCompilerThreadsARB"];
const AS_MANY_AS_IT_LIKES: u32 = u32::MAX; // the extension's word for it

/// Let the driver build with several threads. NVIDIA's builds one after the other until it is told so, and from then on
/// beside each other in every context of the program. So it is told once: a call after it has built something waits for
/// its threads, 0.2 to 0.3 s (all measured with NVIDIA 621.47, four contexts one after the other). False: a driver
/// without the function, which builds as it always did.
///
/// # Safety
/// As for `Gl::load`.
pub unsafe fn allow_threads(find: Loader) -> bool {
    type Allows = unsafe extern "system" fn(u32);
    static TOLD: Once = Once::new();
    let Some(there) = threads(find) else { return false };
    // SAFETY: the driver's function has this shape: glext.h.
    let allows = unsafe { std::mem::transmute::<*const c_void, Allows>(there) };
    // SAFETY: the caller holds what `Gl::load` asks for; a number only.
    TOLD.call_once(|| unsafe { allows(AS_MANY_AS_IT_LIKES) });
    true
}

/// Whether `allow_threads` finds its function, for a context that has a renderer already.
pub fn has_threads(find: Loader) -> bool {
    threads(find).is_some()
}

fn threads(find: Loader) -> Option<*const c_void> {
    THREADS.into_iter().map(find).find(|there| !there.is_null())
}

/// The begun ones by their texts, vertex and fragment, and those that are begun when these are done.
#[derive(Default)]
pub struct Early(RefCell<HashMap<[String; 2], Begun>>, RefCell<Vec<[String; 2]>>);

const AT_ONCE: usize = 4; // of those that nobody waits for: the driver cannot be told to stop once they are begun

impl Early {
    pub fn begin(&self, gl: &Gl, texts: [String; 2]) {
        self.0
            .borrow_mut()
            .entry(texts)
            .or_insert_with_key(|[vertex, fragment]| Begun::new(gl, vertex, fragment));
    }

    /// Begin it when `finishes` comes to it.
    pub fn later(&self, texts: [String; 2]) {
        let mut waits = self.1.borrow_mut();
        if !waits.contains(&texts) {
            waits.push(texts);
        }
    }

    /// The program of those texts, also when it was not begun.
    pub fn take(&self, gl: &Gl, texts: [String; 2]) -> Result<Program, String> {
        let begun = self.0.borrow_mut().remove(&texts);
        begun.unwrap_or_else(|| Begun::new(gl, &texts[0], &texts[1])).done(gl)
    }

    /// Whether the driver is through with all of them; nobody waits. Only where `allow_threads` found its function.
    pub fn are_built(&self, gl: &Gl) -> bool {
        self.0.borrow().values().all(|own| own.is_built(gl))
    }

    /// Begin the next few, or ask for how one of them came out, if the driver says that all are built. It does a part of its work only then: up
    /// to 0.8 s for the shader of a scene that it does not know yet, in which every thread of the program waits for it
    /// (measured with NVIDIA 621.47, also from a context that shares nothing). So it is done while nothing moves; the
    /// driver keeps it for the next program with the same texts. False: none is left.
    pub fn finishes(&self, gl: &Gl) -> bool {
        if self.0.borrow().is_empty() {
            let mut waits = self.1.borrow_mut();
            let next = waits.len().min(AT_ONCE);
            waits.drain(..next).for_each(|own| self.begin(gl, own));
        }
        let mut begun = self.0.borrow_mut();
        if !begun.is_empty() && !begun.values().all(|own| own.is_built(gl)) {
            return true;
        }
        let next = begun.keys().next().cloned();
        let Some(own) = next.and_then(|texts| begun.remove(&texts)) else { return false };
        if let Ok(program) = own.done(gl) {
            gl.glDeleteProgram(program.id);
        }
        true
    }

    /// Those that nobody asked for.
    pub fn forget(&self, gl: &Gl) {
        self.0.borrow_mut().drain().for_each(|(_, own)| own.forget(gl));
    }
}
