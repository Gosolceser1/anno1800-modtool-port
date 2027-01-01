//! Draws the picture of a studio world behind the model, as EEVEE draws a world
//! (eevee_surf_world.bsl.hh): faded by its opacity, blurred by its blur, with the ground grid on
//! it. The twin of app/gl_studio_background.py and app/gl_studio_blur.py.
//!
//! The blur is made on the card as EEVEE blurs a world probe (mip_convolve in
//! eevee_lightprobe_sphere_bake.bsl.hh): each size is the one before it seen through a cone of
//! directions. It has to follow the strength: EEVEE takes the sun out of the picture and clamps
//! what is left after the strength is applied.
use std::f64::consts::TAU;

use anno_files::png_read;

use crate::gl::*;
use crate::ground::{self, Floor};
use crate::matrix::Matrix;
use crate::program::Program;
use crate::scene::{Settings, Value};
use crate::studio::{Studio, World};
use crate::studio_worlds::{SUN_THRESHOLD, SURFACE_INDIRECT_CLAMP};
use crate::targets::beside;

const VERTEX: &str = include_str!("../shaders/behind.vert");
const FRAGMENT: &str = include_str!("../shaders/behind.frag");
const BLUR: &str = include_str!("../shaders/blur.frag");
// eevee_defines.hh, eevee_lightprobe_sphere_bake.bsl.hh
const LEVELS: i32 = 5;
const MOST_ROUGHNESS: f64 = 0.7;
const LEAST_ROUGHNESS: f64 = 2e-2;
const SAMPLES: u32 = 196;
/// The largest number of 16 bits.
const MOST: f32 = 65504.0;
/// gpu_shader_math_spherical_harmonics.bsl.hh, dering: the first band must stay this much above the
/// slope of the next.
const BAND: f64 = 0.488602512 * 2.0 / 3.0;
const MARGIN: f64 = 0.05;

/// The picture of one world, and its blurred sizes at one strength.
#[derive(Clone, Copy)]
struct Picture {
    world: &'static str,
    size: [i32; 2],
    texture: u32,
    blurred: u32,
    strength: Option<f64>,
}

pub struct Behind {
    program: Program,
    blur: Program,
    frame: u32,
    /// A drawing without corners of its own needs one.
    array: u32,
    picture: Option<Picture>,
}

impl Behind {
    pub fn new(gl: &Gl) -> Result<Self, String> {
        let program = Program::new(gl, VERTEX, &ground::into(FRAGMENT))?;
        let blur =
            Program::new(gl, VERTEX, BLUR).inspect_err(|_| gl.glDeleteProgram(program.id))?;
        let (mut frame, mut array) = (0, 0);
        gl.makes_frame(&mut frame);
        gl.makes_array(&mut array);
        Ok(Self { program, blur, frame, array, picture: None })
    }

    /// Fill the bound framebuffer, after `Finish::begin` and before the model. Without opacity
    /// nothing of it would be seen, and nothing is drawn.
    pub fn draw(
        &mut self,
        gl: &Gl,
        studio: &Studio,
        projection: &Matrix,
        view: &Matrix,
        floor: Option<&Floor>,
    ) -> Result<(), String> {
        if studio.opacity <= 0.0 {
            return Ok(());
        }
        let [picture, blurred] = self.ready(gl, studio)?;
        let mut own = settings(studio, projection, view);
        own.extend(ground::settings(floor));
        gl.glUseProgram(self.program.id);
        for (unit, texture) in [(1, blurred), (0, picture)] {
            gl.glActiveTexture(TEXTURE0 + unit);
            gl.glBindTexture(TEXTURE_2D, texture);
        }
        self.program.set(gl, &own);
        self.fill(gl);
        gl.glEnable(DEPTH_TEST);
        Ok(())
    }

    fn fill(&self, gl: &Gl) {
        for what in [DEPTH_TEST, BLEND, CULL_FACE] {
            gl.glDisable(what);
        }
        gl.glBindVertexArray(self.array);
        // SAFETY: the context is current on this thread (`Gl::load`); the array that is bound
        // has no streams, the shader makes the corners from their numbers.
        unsafe { (gl.glDrawArrays)(TRIANGLES, 0, 3) };
        gl.glBindVertexArray(0);
    }

    /// The picture of the world and its blurred sizes.
    fn ready(&mut self, gl: &Gl, studio: &Studio) -> Result<[u32; 2], String> {
        let own = match self.picture {
            Some(own) if own.world == studio.world.name => own,
            _ => {
                self.drop_picture(gl);
                *self.picture.insert(Picture::new(gl, studio.world)?)
            }
        };
        if own.strength != Some(studio.strength) {
            beside(gl, || self.make_blurred(gl, &own, studio.strength as f32))?;
            self.picture = Some(Picture { strength: Some(studio.strength), ..own });
        }
        Ok([own.texture, own.blurred])
    }

    fn make_blurred(&mut self, gl: &Gl, own: &Picture, strength: f32) -> Result<(), String> {
        let one = |value: f32| Value::Floats(1, vec![value]);
        let levels = |first: i32, last: i32| {
            gl.glTexParameteri(TEXTURE_2D, BASE_LEVEL, first);
            gl.glTexParameteri(TEXTURE_2D, MAX_LEVEL, last);
        };
        for level in 0..LEVELS {
            let is_first = level == 0;
            let (samples, spread) = cone(level);
            let status = {
                gl.glUseProgram(self.blur.id);
                gl.glBindFramebuffer(FRAMEBUFFER, self.frame);
                gl.glActiveTexture(TEXTURE0);
                gl.glBindTexture(TEXTURE_2D, if is_first { own.texture } else { own.blurred });
                if !is_first {
                    // Only the size that is read, never the one being drawn.
                    levels(level - 1, level - 1);
                }
                let (place, kind) = (COLOR_PLACE, TEXTURE_2D);
                gl.glFramebufferTexture2D(FRAMEBUFFER, place, kind, own.blurred, level);
                gl.glViewport(0, 0, own.size[0] >> level, own.size[1] >> level);
                gl.glCheckFramebufferStatus(FRAMEBUFFER)
            };
            if status != FRAMEBUFFER_COMPLETE {
                return Err(format!("size {level} of a studio picture cannot be drawn into"));
            }
            let limits = if is_first { [SUN_THRESHOLD, SURFACE_INDIRECT_CLAMP] } else { [MOST; 2] };
            let own = [
                ("u_source", Value::Ints(1, vec![0])),
                ("u_strength", one(if is_first { strength } else { 1.0 })),
                ("u_limits", Value::Floats(2, limits.to_vec())),
                ("u_count", Value::Ints(1, vec![samples.len() as i32])),
                ("u_samples", Value::Floats(3, samples.as_flattened().to_vec())),
                ("u_m2", one(spread)),
            ];
            self.blur.set(gl, &own.map(|(name, value)| (name.to_owned(), value)).to_vec());
            self.fill(gl);
        }
        gl.glBindTexture(TEXTURE_2D, own.blurred);
        levels(0, LEVELS - 1);
        Ok(())
    }

    fn drop_picture(&mut self, gl: &Gl) {
        if let Some(own) = self.picture.take() {
            gl.deletes_textures(&[own.texture, own.blurred]);
        }
    }

    pub fn forget(&mut self, gl: &Gl) {
        self.drop_picture(gl);
        gl.glDeleteProgram(self.program.id);
        gl.glDeleteProgram(self.blur.id);
        gl.deletes_frame(self.frame);
        gl.deletes_array(self.array);
        (self.frame, self.array) = (0, 0);
    }
}

impl Picture {
    fn new(gl: &Gl, world: &World) -> Result<Self, String> {
        let (size, texels) = texels(world.picture).ok_or("a studio picture is damaged")?;
        let mut own = [0; 2];
        gl.makes_textures(&mut own);
        gl.glActiveTexture(TEXTURE0);
        let [across, down] = size;
        gl.glBindTexture(TEXTURE_2D, own[0]);
        let form = (RGB, UNSIGNED_INT_5_9_9_9);
        gl.takes_flat(TEXTURE_2D, 0, RGB9_E5, size, form, &texels);
        gl.glTexParameteri(TEXTURE_2D, MAX_LEVEL, 0);
        read_with(gl, LINEAR);
        gl.glBindTexture(TEXTURE_2D, own[1]);
        for level in 0..LEVELS {
            gl.has_flat(TEXTURE_2D, level, RGBA16F, [across >> level, down >> level], RGBA);
        }
        read_with(gl, LINEAR_MIPMAP_LINEAR);
        Ok(Self { world: world.name, size, texture: own[0], blurred: own[1], strength: None })
    }
}

/// The picture goes round the sides and ends at the top and the bottom.
fn read_with(gl: &Gl, small: i32) {
    for (what, value) in [
        (TEXTURE_MIN_FILTER, small),
        (TEXTURE_MAG_FILTER, LINEAR),
        (WRAP_S, REPEAT),
        (WRAP_T, CLAMP_TO_EDGE),
    ] {
        gl.glTexParameteri(TEXTURE_2D, what, value);
    }
}

fn settings(studio: &Studio, projection: &Matrix, view: &Matrix) -> Settings {
    let floats =
        |parts: u8, own: &[f64]| Value::Floats(parts, own.iter().map(|&one| one as f32).collect());
    let turn = studio.to_picture(view);
    // Column by column, as the axes of the camera are the rows of the view.
    let turned = (0..9).map(|at| turn[at % 3][at / 3] as f32).collect();
    let camera = (0..9).map(|at| view[(at % 3) * 4 + at / 3] as f32).collect();
    let is_parallel = projection[11] == 0.0;
    let slope = [0, 5].map(|at| if is_parallel { 0.0 } else { 1.0 / projection[at] });
    let sky = studio.sky(view);
    let sky = [sky[0], sky[1], sky[2], sky[3]];
    [
        ("u_picture", Value::Ints(1, vec![0])),
        ("u_blurred", Value::Ints(1, vec![1])),
        ("u_to_picture", Value::Matrices3(turned)),
        ("u_camera", Value::Matrices3(camera)),
        ("u_slope", floats(2, &slope)),
        ("u_sky", floats(3, without_dip(&sky).as_flattened())),
        ("u_strength", floats(1, &[studio.strength])),
        ("u_opacity", floats(1, &[studio.opacity])),
        ("u_blur", floats(1, &[studio.blur * studio.blur])),
    ]
    .map(|(name, value)| (name.to_owned(), value))
    .to_vec()
}

/// The first bands of a sky without the dip below black that a strong slope towards the sun gives
/// it.
fn without_dip(sky: &[[f64; 3]; 4]) -> [[f64; 3]; 4] {
    let keep = (0..3).fold(1.0, |keep: f64, at| {
        let [mean, y, z, x] = sky.map(|band| band[at]);
        let slope = y.hypot(z).hypot(x);
        if slope > 0.0 { keep.min(mean / (slope / BAND * (BAND + MARGIN))) } else { keep }
    });
    let [mean, slopes @ ..] = *sky;
    let [y, z, x] = slopes.map(|band| band.map(|one| one * keep));
    [mean, y, z, x]
}

/// sphere_probe_lod_to_roughness.
fn roughness(level: i32) -> f64 {
    let (a, b, c) = (f64::from(level) / f64::from(LEVELS - 1), 0.6, 0.4_f64.powi(2));
    (-(4.0 * a * b * c + c * c).sqrt() + 2.0 * a * b + c) / (2.0 * b * b) * MOST_ROUGHNESS
}

/// The directions around +Z that turn the size before into this one, and how wide they spread. The
/// first size is the picture itself, clamped.
fn cone(level: i32) -> (Vec<[f32; 3]>, f32) {
    if level == 0 {
        return (vec![[0.0, 0.0, 1.0]], 1.0);
    }
    let [before, after] = [level - 1, level].map(|own| roughness(own).powi(3));
    let m = (after - before).powf(1.0 / 3.0).max(LEAST_ROUGHNESS).powi(2);
    let half = 1.0 + (0.01 + (0.14 - 0.01) * m).ln() * m * m / 2.0;
    let widest = 2.0 * half * half - 1.0;
    let sample = |index: u32| {
        // Hammersley points
        let turn = f64::from(index.reverse_bits()) / 2.0_f64.powi(32) * TAU;
        let up = widest + (1.0 - widest) * f64::from(index) / f64::from(SAMPLES);
        let side = (1.0 - up * up).max(0.0).sqrt();
        [side * turn.cos(), side * turn.sin(), up].map(|one| one as f32)
    };
    ((0..SAMPLES).map(sample).collect(), (m * m) as f32)
}

/// The size and the pixels of a PNG *file* with four bytes a pixel, as the pictures are.
fn texels(file: &[u8]) -> Option<([i32; 2], Vec<u8>)> {
    let own = png_read::read(file).filter(|own| own.channels == 4)?;
    Some((own.size.map(|side| side as i32), own.pixels))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::studio_worlds::WORLDS;

    #[test]
    fn every_picture_can_be_read() {
        for world in &WORLDS {
            let (size, texels) = texels(world.picture).expect(world.name);
            assert_eq!((size, texels.len()), ([1024, 512], 1024 * 512 * 4), "{}", world.name);
        }
    }

    #[test]
    fn a_damaged_picture_is_none() {
        assert!(texels(&WORLDS[0].picture[..1000]).is_none());
        assert!(texels(b"text").is_none());
    }

    #[test]
    fn no_sky_is_darker_than_black() {
        let own = without_dip(&[[1.0, 1.0, 1.0], [3.0, 0.1, 0.0], [0.0; 3], [4.0, 0.0, 0.0]]);
        assert!(own[1][0].hypot(own[3][0]) < 1.0 && own[0] == [1.0; 3]);
    }
}
