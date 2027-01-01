//! Pictures on the graphics card: the twin of GLMeshRenderer._upload_texture.
use std::ffi::c_void;

use crate::dds::Dds;
use crate::gl::*;

/// The textures of a model. They belong to the context that was current.
#[derive(Default)]
pub struct Textures {
    own: Vec<u32>,
    /// How much sharper a surface seen from the side may be; 1 or less: nothing for it.
    sharpness: f32,
    /// The card fetches the shipped files by itself: for those that come while others are drawn.
    pub fetches: bool,
}

/// The game's *limit*, or that of the card.
pub(crate) fn sharpest(gl: &Gl, limit: Option<f32>) -> f32 {
    let mut most = 0.0;
    // SAFETY: the context is current on this thread (`Gl::load`); the driver writes one number.
    unsafe { (gl.glGetFloatv)(MAX_ANISOTROPY, &mut most) };
    limit.map_or(0.0, |limit| limit.min(most))
}

impl Textures {
    /// *limit*: the most that the game allows, from its exe; None: nothing was found.
    pub fn new(gl: &Gl, limit: Option<f32>) -> Self {
        Self { own: Vec::new(), sharpness: sharpest(gl, limit), fetches: false }
    }

    /// A shipped file with every size that it has, block by block, as the engine does it (Anno
    /// 1800 `0x141d67d10`); the smallest shipped size ends the row. None: `Dds::read`.
    pub fn shipped(&mut self, gl: &Gl, file: &[u8]) -> Option<u32> {
        if let Some((across, down, pixels)) = crate::unpacked::plain(file) {
            return self.picture(gl, across, down, pixels);
        }
        if let Some((across, down, pixels)) = crate::unpacked::loose(file) {
            return self.picture(gl, across, down, &pixels);
        }
        if let Some(levels) = crate::unpacked::halves(file) {
            let texture = self.start(gl);
            for (level, (across, down, texels)) in levels.iter().enumerate() {
                self.fill_level(gl, level, (*across, *down), RGBA16F, HALF_FLOAT, texels);
            }
            gl.glTexParameteri(TEXTURE_2D, MAX_LEVEL, levels.len() as i32 - 1);
            self.sampled(gl, levels.len() > 1);
            return Some(texture);
        }
        let dds = Dds::read(file)?;
        let texture = self.start(gl);
        let fill = |at: &dyn Fn(&[u8]) -> *const c_void| {
            for (level, &(across, down, blocks)) in dds.levels.iter().enumerate() {
                let (level, across, down) = (level as i32, across as i32, down as i32);
                let (bytes, blocks) = (blocks.len() as i32, at(blocks));
                // SAFETY: the context is current on this thread (`Gl::load`); *blocks* is a list of so many
                // bytes, or their place in the buffer that `fetched` has bound.
                unsafe {
                    (gl.glCompressedTexImage2D)(
                        TEXTURE_2D, level, dds.format, across, down, 0, bytes, blocks,
                    );
                }
                crate::pause::gives();
            }
        };
        match self.fetches {
            true => crate::fetched::fetched(gl, file, fill),
            false => fill(&|blocks| blocks.as_ptr().cast()),
        }
        let several = dds.levels.len() > 1;
        if several && !dds.complete() {
            gl.glTexParameteri(TEXTURE_2D, MAX_LEVEL, dds.levels.len() as i32 - 1);
        }
        self.sampled(gl, several);
        Some(texture)
    }

    /// A picture of red, green, blue and alpha, a byte each; the card makes its smaller sizes.
    /// None: there are not as many pixels.
    pub fn picture(&mut self, gl: &Gl, across: u32, down: u32, pixels: &[u8]) -> Option<u32> {
        if pixels.len() as u64 != u64::from(across) * u64::from(down) * 4 || pixels.is_empty() {
            return None;
        }
        let texture = self.start(gl);
        self.fill(gl, (across, down), RGBA8, UNSIGNED_BYTE, pixels);
        gl.glGenerateMipmap(TEXTURE_2D);
        self.sampled(gl, true);
        Some(texture)
    }

    /// A movement of Anno 117, four half floats a texel: it is read texel by texel, never
    /// blended (functions_vat2.fxh). None: there are not as many texels.
    pub fn movement(&mut self, gl: &Gl, across: u32, down: u32, texels: &[u8]) -> Option<u32> {
        if texels.len() as u64 != u64::from(across) * u64::from(down) * 8 || texels.is_empty() {
            return None;
        }
        let texture = self.start(gl);
        self.fill(gl, (across, down), RGBA16F, HALF_FLOAT, texels);
        set(gl, [NEAREST, NEAREST, CLAMP_TO_EDGE, CLAMP_TO_EDGE]);
        Some(texture)
    }

    fn start(&mut self, gl: &Gl) -> u32 {
        let mut texture = 0;
        gl.makes_texture(&mut texture);
        gl.glBindTexture(TEXTURE_2D, texture);
        self.own.push(texture);
        texture
    }

    fn fill(&self, gl: &Gl, size: (u32, u32), inside: i32, numbers: u32, texels: &[u8]) {
        self.fill_level(gl, 0, size, inside, numbers, texels);
    }

    fn fill_level(
        &self,
        gl: &Gl,
        level: usize,
        size: (u32, u32),
        inside: i32,
        numbers: u32,
        texels: &[u8],
    ) {
        let size = [size.0 as i32, size.1 as i32];
        gl.takes_flat(TEXTURE_2D, level as i32, inside, size, (RGBA, numbers), texels);
        crate::pause::gives();
    }

    fn sampled(&self, gl: &Gl, several: bool) {
        let small = if several { LINEAR_MIPMAP_LINEAR } else { LINEAR };
        set(gl, [small, LINEAR, REPEAT, REPEAT]);
        if self.sharpness > 1.0 {
            gl.glTexParameterf(TEXTURE_2D, ANISOTROPY, self.sharpness);
        }
    }

    /// Have a picture of these read with the sharpness, or without it.
    pub(crate) fn sharpens(&self, gl: &Gl, texture: u32, is_sharp: bool) {
        let own = if is_sharp { self.sharpness } else { 1.0 };
        if self.sharpness > 1.0 {
            gl.glBindTexture(TEXTURE_2D, texture);
            gl.glTexParameterf(TEXTURE_2D, ANISOTROPY, own);
        }
    }

    pub fn forget(&mut self, gl: &Gl) {
        gl.deletes_textures(&self.own);
        self.own.clear();
    }
}

/// That *texture* stops at its edge and does not go on from its other side.
pub fn ends_at_edge(gl: &Gl, texture: u32) {
    gl.glBindTexture(TEXTURE_2D, texture);
    for side in [WRAP_S, WRAP_T] {
        gl.glTexParameteri(TEXTURE_2D, side, CLAMP_TO_EDGE);
    }
}

/// How the bound texture is read: when it is smaller, when it is larger, past its sides, past
/// its top and bottom.
fn set(gl: &Gl, values: [i32; 4]) {
    let what = [TEXTURE_MIN_FILTER, TEXTURE_MAG_FILTER, WRAP_S, WRAP_T];
    for (what, value) in what.into_iter().zip(values) {
        gl.glTexParameteri(TEXTURE_2D, what, value);
    }
}
