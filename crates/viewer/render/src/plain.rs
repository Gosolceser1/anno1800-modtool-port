//! A picture that is not made of light, for the wireframe: its colours are those of the screen, so
//! nothing is tone mapped. Its edges are smooth as those of `Finish`, and the ground grid is behind
//! it. The twin of GroundPass in app/gl_ground_grid.py with app/gl_antialias.py.
use crate::gl::*;
use crate::ground::{self, Floor};
use crate::program::Program;
use crate::scene::Value;
use crate::targets::Target;

const VERTEX: &str = include_str!("../shaders/behind.vert");
const FRAGMENT: &str = include_str!("../shaders/floor.frag");

pub struct Plain {
    many: Target,
    even: Target,
    deep: Target,
    floor: Option<Program>,
    /// A drawing without corners of its own needs one.
    array: u32,
}

impl Default for Plain {
    fn default() -> Self {
        let [many, even] = [true, false].map(|depth| Target::new(RGBA8, 1, depth));
        let deep = Target::new(RGBA8, 1, true);
        Self { many, even, deep, floor: None, array: 0 }
    }
}

impl Plain {
    /// Draw into it from now on, with nothing in it but the *floor* on the *background*.
    pub fn begin(
        &mut self,
        gl: &Gl,
        size: [i32; 2],
        samples: i32,
        background: [f32; 3],
        floor: Option<&Floor>,
    ) -> Result<(), String> {
        self.many.ready(gl, size, samples)?;
        self.many.begin(gl, 1);
        let [red, green, blue] = background;
        gl.glDepthMask(1);
        gl.glClearColor(red, green, blue, 1.0);
        gl.glClear(COLOR_BUFFER_BIT | DEPTH_BUFFER_BIT);
        let Some(floor) = floor else { return Ok(()) };
        if self.floor.is_none() {
            self.floor = Some(Program::new(gl, VERTEX, &ground::into(FRAGMENT))?);
            gl.makes_array(&mut self.array);
        }
        if let Some(program) = &mut self.floor {
            gl.glUseProgram(program.id);
            program.set(gl, &ground::settings(Some(floor)));
            program.set_one(gl, "u_background", &Value::Floats(3, background.to_vec()));
            gl.glDisable(DEPTH_TEST);
            gl.glDisable(BLEND);
            gl.glDisable(CULL_FACE);
            gl.glBindVertexArray(self.array);
            // SAFETY: the context is current on this thread (`Gl::load`); the array that is
            // bound has no streams, the shader makes the corners from their numbers.
            unsafe { (gl.glDrawArrays)(TRIANGLES, 0, 3) };
            gl.glBindVertexArray(0);
            gl.glEnable(DEPTH_TEST);
        }
        Ok(())
    }

    /// Put it into the framebuffer *into*.
    pub fn end(&mut self, gl: &Gl, into: u32) -> Result<(), String> {
        if self.many.samples == 0 {
            self.many.copy(gl, into);
            return Ok(());
        }
        // Averaged straight into a window, a driver may make it brighter.
        self.even.ready(gl, self.many.size, 0)?;
        self.many.copy(gl, self.even.buffer);
        self.even.copy(gl, into);
        Ok(())
    }

    /// The depth of the finished scene, for lines that it hides; *into* takes what is drawn next.
    pub fn depth_after(&mut self, gl: &Gl, into: u32) -> Result<u32, String> {
        self.deep.ready(gl, self.many.size, 0)?;
        self.many.copy_depth(gl, &self.deep);
        gl.glBindFramebuffer(FRAMEBUFFER, into);
        Ok(self.deep.depth)
    }

    pub fn forget(&mut self, gl: &Gl) {
        self.many.forget(gl);
        self.even.forget(gl);
        self.deep.forget(gl);
        if let Some(own) = self.floor.take() {
            gl.glDeleteProgram(own.id);
            gl.deletes_array(self.array);
        }
    }
}
