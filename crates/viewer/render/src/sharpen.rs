//! Anno 117's sharpening on the card, AMD CAS on the light of the scene: the twin of
//! app/gl_sharpen.py. Smooth edges and water are not sharpened, as in the game, and neither is what
//! lies beside the empty background, which is this program's own colour and not light.
use anno_files::sharpen_117::Sharpen;

use crate::curves::{self, Curves};
use crate::gl::*;
use crate::measure::SCREEN;
use crate::program::Program;
use crate::scene::Value;
use crate::targets::Target;

const EDGES: &str = include_str!("../shaders/sharpen_edges.frag");
const FRAGMENT: &str = include_str!("../shaders/sharpen.frag");

pub struct Sharpening {
    numbers: Sharpen,
    curves: Option<Curves>,
    edges: Target,
    sharp: Target,
    /// The edges of a picture with one sample a pixel, those of one with several, and the
    /// sharpening.
    programs: [Option<Program>; 3],
}

impl Sharpening {
    pub fn new(numbers: Sharpen, curves: Option<Curves>) -> Self {
        let picture = || Target::new(RGBA16F, 1, false);
        Self { numbers, curves, edges: picture(), sharp: picture(), programs: [None, None, None] }
    }

    /// The light of *averaged*, one a pixel, sharpened. *source*: the same with all its samples,
    /// for the edges.
    pub fn run(&mut self, gl: &Gl, source: &Target, averaged: &Target) -> Result<u32, String> {
        let size = averaged.size;
        self.edges.ready(gl, size, 0)?;
        self.sharp.ready(gl, size, 0)?;
        for what in [BLEND, DEPTH_TEST, CULL_FACE, POLYGON_OFFSET_FILL] {
            gl.glDisable(what);
        }
        let [scene, glow] = [source.colors[0], source.colors[1]];
        let many = usize::from(source.samples > 0);
        self.edges.begin(gl, 1);
        self.draw(gl, many, source.kind(), size, &[("u_scene", scene), ("u_glow", glow)])?;
        let [scene, glow] = [averaged.colors[0], averaged.colors[1]];
        let three = [("u_scene", scene), ("u_glow", glow), ("u_edges", self.edges.colors[0])];
        self.sharp.begin(gl, 1);
        self.draw(gl, 2, TEXTURE_2D, size, &three)?;
        Ok(self.sharp.colors[0])
    }

    fn draw(
        &mut self,
        gl: &Gl,
        which: usize,
        kind: u32,
        size: [i32; 2],
        pictures: &[(&str, u32)],
    ) -> Result<(), String> {
        let own = &mut self.programs[which];
        if own.is_none() {
            *own = Some(Program::new(gl, SCREEN, &source(self.curves.as_ref(), which))?);
        }
        let Some(program) = own else { return Ok(()) };
        gl.glUseProgram(program.id);
        for (unit, (name, texture)) in pictures.iter().enumerate() {
            gl.glActiveTexture(TEXTURE0 + unit as u32);
            gl.glBindTexture(kind, *texture);
            program.set_one(gl, name, &Value::Ints(1, vec![unit as i32]));
        }
        let Sharpen { peak, white_point, edge } = self.numbers;
        for (name, own) in
            [("u_white_point", white_point), ("u_peak", peak), ("u_edge_threshold", edge)]
        {
            program.set_one(gl, name, &Value::Floats(1, vec![own as f32]));
        }
        program.set_one(gl, "u_size", &Value::Ints(2, size.to_vec()));
        // SAFETY: the context is current on this thread (`Gl::load`); the array that is bound has
        // no streams, the shader makes the corners from their numbers.
        unsafe { (gl.glDrawArrays)(TRIANGLES, 0, 3) };
        Ok(())
    }

    pub fn forget(&mut self, gl: &Gl) {
        self.edges.forget(gl);
        self.sharp.forget(gl);
        for program in self.programs.iter_mut().filter_map(Option::take) {
            gl.glDeleteProgram(program.id);
        }
    }
}

fn source(curves: Option<&Curves>, which: usize) -> String {
    let own = if which == 2 { FRAGMENT } else { EDGES };
    let own = own.replace("@MULTISAMPLED@", if which == 1 { "1" } else { "0" });
    curves::into(&own, curves)
}
