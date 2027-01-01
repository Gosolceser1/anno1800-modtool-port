//! Which material is at a place of the picture, and the line around one: the twins of `pick` in
//! app/gl_viewer.py and of app/gl_outline.py. Both draw with the scene shader itself, so that a
//! hole in a fence is a hole for the mouse too.
use super::{Frame, Renderer};
use crate::gl::*;
use crate::matrix::{Matrix, Point, back, moved, times};
use crate::program::Program;
use crate::scene::Value;
use crate::targets::{Target, beside};

const VERTEX: &str = include_str!("../../shaders/behind.vert");
const FRAGMENT: &str = include_str!("../../shaders/marked.frag");
const COLOR: [f32; 3] = [0.35, 0.72, 1.0]; // SELECTION_COLOR in app/gl_viewer.py
const SHARE: f64 = 1.0 / 500.0; // how wide the line is, of the height of the picture,
const NARROWEST: f64 = 2.0; // and in pixels
const WIDEST: f64 = 6.0;
/// The setting with which the scene shader writes numbers and no colours, and the number.
const PICKS: &str = "u_pick";
pub(super) const NUMBER: &str = "u_pick_color";

/// What of a picture *size* pixels large lies *at* that place, counted from its top.
#[derive(Clone, Copy)]
pub struct Spot {
    pub size: [i32; 2],
    pub at: [i32; 2],
}

impl Spot {
    /// The pixel as the card counts it.
    fn counted_from_below(self) -> [i32; 2] {
        [self.at[0], self.size[1] - 1 - self.at[1]]
    }

    /// Where what is there at that *depth*, from 0 to 1, stands before the camera whose way *into*
    /// the picture that is.
    fn in_world(self, depth: f64, into: &Matrix) -> Option<Point> {
        let middle = |axis: usize| {
            2.0 * (f64::from(self.counted_from_below()[axis]) + 0.5) / f64::from(self.size[axis])
                - 1.0
        };
        let seen = [middle(0), middle(1), 2.0 * depth - 1.0];
        let [x, y, z, share] = moved(&back(into)?, seen);
        (share != 0.0).then(|| [x, y, z].map(|own| own / share))
    }
}

pub struct Marks {
    mask: Target,
    line: Option<Program>,
    /// Of the last `pick`: which piece was there, from 1; 0: none, or the model is whole.
    pub piece: usize,
    /// A drawing without corners of its own needs one.
    array: u32,
}

/// A bit for each of those *pieces*, as marked.frag looks for it; it has room for 32,768.
fn bits(pieces: &[usize]) -> Vec<u32> {
    let mut found = vec![0; 1024];
    for piece in pieces {
        if let Some(own) = found.get_mut(piece >> 5) {
            *own |= 1 << (piece & 31);
        }
    }
    found
}

/// The number of a *material* as the shader writes it, from 1.
pub(super) fn number(material: usize) -> Value {
    let part = |own: usize| (own & 0xFF) as f32 / 255.0;
    Value::Floats(3, vec![part(material + 1), part((material + 1) >> 8), 0.0])
}

impl Default for Marks {
    fn default() -> Self {
        Self { mask: Target::new(RGBA8, 1, true), line: None, piece: 0, array: 0 }
    }
}

impl Marks {
    /// The material that is there; None: the place is beside the model. The *frame* is that of
    /// the picture that the user sees.
    pub fn pick(
        &mut self,
        own: &mut Renderer,
        frame: &Frame,
        spot: Spot,
    ) -> Result<Option<usize>, String> {
        let size = spot.size;
        self.piece = 0;
        let [across, down] = spot.counted_from_below();
        if !(0..size[0]).contains(&across) || !(0..size[1]).contains(&down) {
            return Ok(None);
        }
        let all: Vec<usize> =
            (0..own.blocks.len()).filter(|&at| !own.hidden[own.blocks[at].material]).collect();
        self.numbers(own, frame, size, &all)?;
        let mut pixel = [0_u8; 4];
        let (gl, buffer) = (&own.gl, self.mask.buffer);
        beside(gl, || {
            gl.glBindFramebuffer(FRAMEBUFFER, buffer);
            let into = pixel.as_mut_ptr().cast();
            // SAFETY: the context is current on this thread (`Gl::load`); the driver writes one
            // pixel, four bytes.
            unsafe { (gl.glReadPixels)(across, down, 1, 1, RGBA, UNSIGNED_BYTE, into) };
        });
        let [low, high, piece, more] = pixel.map(usize::from);
        self.piece = piece | more << 8;
        Ok((low | high << 8).checked_sub(1))
    }

    /// The place in the world that is seen there, by a camera with those matrices; None: the place
    /// is beside the model. For the rest as `pick`.
    pub fn place(
        &mut self,
        own: &mut Renderer,
        frame: &Frame,
        spot: Spot,
        [projection, view]: [&Matrix; 2],
    ) -> Result<Option<Point>, String> {
        if self.pick(own, frame, spot)?.is_none() {
            return Ok(None);
        }
        let mut depth = 0.0_f32;
        let ([across, down], (gl, buffer)) =
            (spot.counted_from_below(), (&own.gl, self.mask.buffer));
        beside(gl, || {
            gl.glBindFramebuffer(FRAMEBUFFER, buffer);
            let into = (&raw mut depth).cast();
            // SAFETY: the context is current on this thread (`Gl::load`); the driver writes one
            // pixel, a float.
            unsafe { (gl.glReadPixels)(across, down, 1, 1, DEPTH_COMPONENT, FLOAT, into) };
        });
        Ok(spot.in_world(depth.into(), &times(projection, view)))
    }

    /// Draw one line around all of those *materials* over the picture that is finished, in the
    /// framebuffer that is bound. *pieces*: only what belongs to one of them, by its number in
    /// `Split::numbers`; None: all, also of a model that is whole.
    pub fn surround(
        &mut self,
        own: &mut Renderer,
        frame: &Frame,
        size: [i32; 2],
        materials: &[usize],
        pieces: Option<&[usize]>,
    ) -> Result<(), String> {
        let is_one = |at: &usize| materials.contains(&own.blocks[*at].material);
        let all: Vec<usize> = (0..own.blocks.len()).filter(is_one).collect();
        self.numbers(own, frame, size, &all)?;
        let gl = &own.gl;
        let line = match &mut self.line {
            Some(own) => own,
            none => {
                gl.makes_array(&mut self.array);
                none.insert(Program::new(gl, VERTEX, FRAGMENT)?)
            }
        };
        gl.glUseProgram(line.id);
        let width = (f64::from(size[1]) * SHARE).round_ties_even().clamp(NARROWEST, WIDEST);
        line.set_one(gl, "u_mask", &Value::Ints(1, vec![0]));
        line.set_one(gl, "u_color", &Value::Floats(3, COLOR.to_vec()));
        line.set_one(gl, "u_some", &Value::Ints(1, vec![pieces.is_some().into()]));
        if let Some(pieces) = pieces {
            line.set_one(gl, "u_pieces", &Value::Uints4(bits(pieces)));
        }
        line.set_one(gl, "u_width", &Value::Ints(1, vec![width as i32]));
        gl.glViewport(0, 0, size[0], size[1]);
        gl.glBindVertexArray(self.array);
        gl.glDisable(DEPTH_TEST);
        gl.glDisable(CULL_FACE);
        gl.glEnable(BLEND);
        gl.glBlendFuncSeparate(SRC_ALPHA, ONE_MINUS_SRC_ALPHA, ONE, ONE_MINUS_SRC_ALPHA);
        gl.glActiveTexture(TEXTURE0);
        gl.glBindTexture(TEXTURE_2D, self.mask.colors[0]);
        // SAFETY: the context is current on this thread (`Gl::load`); the array that is bound
        // has no streams, the shader makes the corners from their numbers.
        unsafe { (gl.glDrawArrays)(TRIANGLES, 0, 3) };
        gl.glDisable(BLEND);
        gl.glEnable(DEPTH_TEST);
        gl.glBindVertexArray(0);
        Ok(())
    }

    /// The numbers of the materials of those *blocks*, from 1, where they are to be seen.
    fn numbers(
        &mut self,
        own: &mut Renderer,
        frame: &Frame,
        size: [i32; 2],
        blocks: &[usize],
    ) -> Result<(), String> {
        let mut settings = frame.settings.clone();
        settings.push((PICKS.into(), Value::Ints(1, vec![1])));
        let (before, place) = (own.gl.bound_frame(), own.gl.bound_place());
        let ready = self.mask.ready(&own.gl, size, 0);
        let drawn = ready.and_then(|()| {
            self.mask.begin(&own.gl, 1);
            own.gl.glEnable(DEPTH_TEST);
            own.gl.glDepthFunc(LESS);
            own.gl.glDepthMask(1);
            own.gl.glDisable(BLEND);
            own.gl.glClearColor(0.0, 0.0, 0.0, 0.0);
            own.gl.glClear(COLOR_BUFFER_BIT | DEPTH_BUFFER_BIT);
            let frame = Frame { settings: &settings, scrolled: frame.scrolled };
            own.draw_numbers(blocks, &frame)
        });
        for program in own.programs.values_mut() {
            own.gl.glUseProgram(program.id);
            program.set_one(&own.gl, PICKS, &Value::Ints(1, vec![0]));
        }
        own.gl.glBindFramebuffer(FRAMEBUFFER, before);
        own.gl.glViewport(place[0], place[1], place[2], place[3]);
        drawn.map(|_| ())
    }

    pub fn forget(&mut self, gl: &Gl) {
        self.mask.forget(gl);
        if let Some(own) = self.line.take() {
            gl.glDeleteProgram(own.id);
            gl.deletes_array(self.array);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matrix::look_along;

    #[test]
    fn each_piece_has_a_bit() {
        let own = bits(&[0, 33, 32_767, 32_768]);
        assert_eq!((own[0], own[1], own[1023]), (1, 2, 1 << 31));
        assert_eq!(own.iter().map(|own| own.count_ones()).sum::<u32>(), 3);
    }

    #[test]
    fn a_place_is_found_where_it_was_seen() {
        let mut view = look_along([0.3, -0.8, 0.5], [0.0, 1.0, 0.0]);
        (view[12], view[13], view[14]) = (1.0, -2.0, -30.0);
        // Near 1, far 100, as wide as it is high.
        let mut projection = [0.0; 16];
        (projection[0], projection[5], projection[11]) = (1.5, 1.5, -1.0);
        (projection[10], projection[14]) = (-101.0 / 99.0, -200.0 / 99.0);
        let into = times(&projection, &view);
        let spot = Spot { size: [640, 480], at: [100, 350] };
        let there = spot.in_world(0.93, &into).unwrap();
        let [x, y, z, share] = moved(&into, there);
        for (seen, wanted) in [
            ((x / share + 1.0) / 2.0 * 640.0, 100.5),
            ((1.0 - y / share) / 2.0 * 480.0, 350.5),
            ((z / share + 1.0) / 2.0, 0.93),
        ] {
            assert!((seen - wanted).abs() < 1e-9, "{seen} and not {wanted}");
        }
        assert_eq!(spot.in_world(0.5, &[0.0; 16]), None);
    }
}
