//! The shadows that archers and guns throw on their earth: the building's own shadow map does not
//! hold them. Their shapes are laid flat along the sun into a small picture, which then darkens
//! the ground by the sun's share of the light there. The viewer's own, as their visit is. The
//! twin of app/gl_figure_shadows.py.
use crate::earth::Stand;
use crate::gl::*;
use crate::program::Program;
use crate::renderer::{Frame, Renderer};
use crate::scene::{Settings, Value};
use crate::targets::Target;

const SIZE: i32 = 1024; // pixels of the small picture
const LOWEST_SUN: f64 = 0.25; // its height, 1 is above: a lower one would throw endless shadows
const SOFT: f64 = 0.03; // of their height: how soft the edge is
const ABOVE: f64 = 0.004; // the same: so far over the ground, which would flicker through

pub struct FigureShadow {
    program: Program,
    mask: Target,
    empty: u32,
}

/// How the shadow lies: x and z from the foot of what is 1 high, for the way to the *sun*.
fn lies(sun: [f64; 3]) -> [f64; 2] {
    let long = sun.iter().map(|own| own * own).sum::<f64>().sqrt();
    let long = if long == 0.0 { 1.0 } else { long };
    let high = (sun[1] / long).max(LOWEST_SUN);
    [-sun[0] / long / high, -sun[2] / long / high]
}

/// The middle on x and z and half the width of a square that holds the shadows of all.
fn field(on: &Stand, lies: [f64; 2]) -> [f64; 3] {
    let ends = [(0, lies[0]), (2, lies[1])].map(|(axis, way)| {
        let along = on.places.iter().flat_map(|own| [own[axis], own[axis] + way * on.tall]);
        along.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), own| {
            (low.min(own), high.max(own))
        })
    });
    let [x, z] = ends.map(|own| (own.0 + own.1) / 2.0);
    let wide = ends.iter().map(|own| own.1 - own.0).fold(0.0, f64::max);
    [x, z, wide / 2.0 + on.tall]
}

/// Lays everything flat into the *field*, column by column.
fn flat([x, z]: [f64; 2], field: [f64; 3], foot: f64) -> Vec<f32> {
    let half = field[2];
    #[rustfmt::skip]
    let own = [
        1.0 / half, 0.0, 0.0, 0.0,
        x / half, z / half, 0.0, 0.0,
        0.0, 1.0 / half, 0.0, 0.0,
        -(field[0] + x * foot) / half, -(field[1] + z * foot) / half, 0.0, 1.0,
    ];
    own.map(|own| own as f32).to_vec()
}

fn floats(many: u8, own: &[f64]) -> Value {
    Value::Floats(many, own.iter().map(|&own| own as f32).collect())
}

impl FigureShadow {
    pub fn new(gl: &Gl) -> Result<Self, String> {
        let program = Program::new(
            gl,
            include_str!("../shaders/earth.vert"),
            include_str!("../shaders/figure_shadow.frag"),
        )?;
        let mut empty = 0;
        gl.makes_array(&mut empty);
        Ok(Self { program, mask: Target::new(RGBA8, 1, false), empty })
    }

    /// Darken the ground beside those of the model in *renderer* whose bones are *posed* and who
    /// stand *on* it. *settings*: those of the scene.
    pub fn draw(
        &mut self,
        renderer: &mut Renderer,
        posed: &[Vec<[f32; 16]>],
        settings: &Settings,
        on: &Stand,
    ) -> Result<(), String> {
        let sun = settings.iter().find(|own| own.0 == "u_sun_dir");
        let Some((_, Value::Floats(_, sun))) = sun else { return Ok(()) };
        let (&[x, y, z], Some(first)) = (&sun[..], on.places.first()) else { return Ok(()) };
        let way = lies([x, y, z].map(f64::from));
        let (square, foot) = (field(on, way), first[1]);
        let mut laid: Settings = Vec::new();
        for (name, value) in settings {
            let value = match name.as_str() {
                "u_proj" => Value::Matrices4(flat(way, square, foot)),
                "u_view" => {
                    let whole = |at: usize| if at % 5 == 0 { 1.0 } else { 0.0 };
                    Value::Matrices4((0..16).map(whole).collect())
                }
                _ => value.clone(),
            };
            laid.push((name.clone(), value));
        }
        let (before, place) = (renderer.gl().bound_frame(), renderer.gl().bound_place());
        let ready = self.mask.ready(renderer.gl(), [SIZE; 2], 0);
        let mut drawn = ready;
        if drawn.is_ok() {
            self.mask.begin(renderer.gl(), 1);
            renderer.gl().glClearColor(0.0, 0.0, 0.0, 0.0);
            renderer.gl().glClear(COLOR_BUFFER_BIT);
            let frame = Frame { settings: &laid, scrolled: 0.0 };
            for bones in posed {
                renderer.pose(bones);
                drawn = drawn.and_then(|()| renderer.draw_solid(&frame).map(|_| ()));
            }
        }
        let gl = renderer.gl();
        gl.glBindFramebuffer(FRAMEBUFFER, before);
        gl.glViewport(place[0], place[1], place[2], place[3]);
        drawn?;
        let own = [
            ("u_field", floats(3, &square)),
            ("u_ground", floats(1, &[foot + ABOVE * on.tall])),
            ("u_soft", floats(1, &[SOFT * on.tall / (2.0 * square[2])])),
            ("u_shown", floats(1, &[on.shown])),
            ("u_mask", Value::Ints(1, vec![0])),
        ];
        gl.glUseProgram(self.program.id);
        self.program.set(gl, settings);
        own.iter().for_each(|(name, value)| self.program.set_one(gl, name, value));
        gl.glActiveTexture(TEXTURE0);
        gl.glBindTexture(TEXTURE_2D, self.mask.colors[0]);
        gl.glEnable(BLEND);
        gl.glBlendFuncSeparate(SRC_ALPHA, ONE_MINUS_SRC_ALPHA, ONE, ONE_MINUS_SRC_ALPHA);
        gl.glDepthMask(0);
        gl.glBindVertexArray(self.empty);
        // SAFETY: the context is current on this thread (`Gl::load`); the array that is bound
        // has no streams, the shader makes the corners from their numbers.
        unsafe { (gl.glDrawArraysInstanced)(TRIANGLE_STRIP, 0, 4, 1) };
        gl.glBindVertexArray(0);
        gl.glDepthMask(1);
        gl.glDisable(BLEND);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shadow_of_a_head_lies_away_from_the_sun_and_in_the_field() {
        let places = [[3.0, 1.0, 4.0]];
        let on = Stand { places: &places, tall: 2.0, tile: 1.0, shown: 1.0 };
        let way = lies([1.0, 1.0, 0.0]);
        assert!((way[0] + 1.0).abs() < 1e-12 && way[1] == 0.0);
        let square = field(&on, way);
        assert!((square[0] - 2.0).abs() < 1e-12 && (square[2] - 3.0).abs() < 1e-12);
        let own = flat(way, square, 1.0);
        let x = own[0] * 3.0 + own[4] * 3.0 + own[8] * 4.0 + own[12];
        assert!((x - (1.0 - 2.0) / 3.0).abs() < 1e-6, "{x}"); // the head is 2 above the foot
    }
}
