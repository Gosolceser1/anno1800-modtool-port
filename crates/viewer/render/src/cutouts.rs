//! The ground that belongs into a hole (CUT_OUT_TERRAIN: pools, pits, docks) while that is closed.
//!
//! The holes themselves are cut out of the squares of the ground along their own triangles (rust/app/src/holes.rs), so
//! their edges are as sharp as the picture. The games draw those triangles, model_cutout.fx, and put the depth of the ground
//! as far away as it goes there; the models come next, and then the ground is seen only where its depth is still its own.
//! PROVEN, the order of the passes: Anno 117 "Terrain Depth", "CutOut" (0x1422acadc), "Model Depth", "Terrain"; Anno 1800
//! "Terrain", "Streets" and "Decals (Z Pre-Pass)", "CutOut (Z Pre-Pass)" (0x141c38a5e), "Model (Z Pre-Pass)", "Terrain".
use crate::gl::*;
use crate::scene::{Material, Value};
use crate::usual;

/// How many numbers of holes there are, 0 for those that are always open.
pub const NUMBERS: usize = 256;

/// How much of each hole is open, by its number: red, one texel each.
pub struct Openings {
    pub pixels: Vec<u8>,
}

impl Default for Openings {
    fn default() -> Self {
        Self { pixels: vec![255; 4 * NUMBERS] }
    }
}

impl Openings {
    /// *ground* belongs into the hole with that *number*: it is there as far as that is closed. *texture*: `pixels` on the card.
    pub fn fills(ground: &mut Material, number: u8, texture: u32) {
        ground.apart.push(("u_cutout_on".into(), Value::Ints(1, vec![number.into()])));
        ground.apart_textures.extend(usual::unit("u_cutout_mask").map(|unit| (unit, texture)));
    }

    /// Of the hole with that *number* so much is open now, 0 to 1.
    pub fn opens(&mut self, gl: &Gl, texture: u32, number: u8, share: f32) {
        self.pixels[4 * usize::from(number)] = (share.clamp(0.0, 1.0) * 255.0).round() as u8;
        gl.glBindTexture(TEXTURE_2D, texture);
        gl.takes_again(TEXTURE_2D, [NUMBERS as i32, 1], (RGBA, UNSIGNED_BYTE), &self.pixels);
    }
}
