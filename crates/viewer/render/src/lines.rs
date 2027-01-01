//! Lines of one colour in front of the finished picture, for what the viewer explains: the bones.
//! The twin of _draw_lines in app/gl_viewer.py.

use crate::gl::*;
use crate::matrix::Matrix;
use crate::program::Program;
use crate::scene::Value;

const VERTEX: &str = include_str!("../shaders/lines.vert");
const FRAGMENT: &str = include_str!("../shaders/lines.frag");

#[derive(Default)]
pub struct Lines {
    made: Option<(Program, u32, u32)>,
}

impl Lines {
    /// Draw a line from each first to each second one of the *ends*. *depth*: the texture of the
    /// scene's depth, which hides what is behind it; None: all lines are in front.
    pub fn draw(
        &mut self,
        gl: &Gl,
        (projection, view): (&Matrix, &Matrix),
        ends: &[[f32; 3]],
        color: [f32; 3],
        depth: Option<u32>,
    ) -> Result<(), String> {
        let (program, array, buffer) = match &mut self.made {
            Some(own) => own,
            none => {
                let (program, mut array, mut buffer) = (Program::new(gl, VERTEX, FRAGMENT)?, 0, 0);
                gl.makes_array(&mut array);
                gl.makes_buffer(&mut buffer);
                gl.glBindVertexArray(array);
                gl.glBindBuffer(ARRAY_BUFFER, buffer);
                gl.reads_floats(buffer, 0, 3, 12, 0);
                none.insert((program, array, buffer))
            }
        };
        let floats = |own: &Matrix| Value::Matrices4(own.iter().map(|&at| at as f32).collect());
        gl.glUseProgram(program.id);
        program.set_one(gl, "u_proj", &floats(projection));
        program.set_one(gl, "u_view", &floats(view));
        program.set_one(gl, "u_color", &Value::Floats(3, color.to_vec()));
        program.set_one(gl, "u_hides", &Value::Ints(1, vec![depth.is_some().into()]));
        if let Some(depth) = depth {
            program.set_one(gl, "u_depth", &Value::Ints(1, vec![0]));
            gl.glActiveTexture(TEXTURE0);
            gl.glBindTexture(TEXTURE_2D, depth);
        }
        gl.glDisable(DEPTH_TEST);
        gl.glDisable(BLEND);
        gl.glBindVertexArray(*array);
        gl.glBindBuffer(ARRAY_BUFFER, *buffer);
        gl.fills_buffer(ARRAY_BUFFER, ends, STREAM_DRAW);
        // SAFETY: the context is current on this thread (`Gl::load`); the buffer has just got
        // so many ends.
        unsafe { (gl.glDrawArrays)(LINES, 0, ends.len() as i32) };
        gl.glBindVertexArray(0);
        gl.glEnable(DEPTH_TEST);
        Ok(())
    }

    pub fn forget(&mut self, gl: &Gl) {
        if let Some((program, array, buffer)) = self.made.take() {
            gl.glDeleteProgram(program.id);
            gl.deletes_array(array);
            gl.deletes_buffer(buffer);
        }
    }
}
