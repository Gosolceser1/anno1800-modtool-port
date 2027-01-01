//! The matrices of the bones as a texture: the twin of GLMeshRenderer.set_bones.
use crate::gl::*;

pub const UNIT: u32 = 7; // the texture unit that is kept for it
const IN_A_ROW: usize = 256; // as `bone` in scene_skinned.vert reads them
const TEXELS: usize = 4; // of a matrix
const NOTHING: [f32; 16] = {
    let mut found = [0.0; 16];
    (found[0], found[5], found[10], found[15]) = (1.0, 1.0, 1.0, 1.0);
    found
};

#[derive(Default)]
pub struct Bones {
    texture: u32,
    size: (i32, i32),
    /// Those of the picture before, for how far each corner moves.
    before: (u32, (i32, i32)),
    /// They were set after `drawn`.
    pub is_new: bool,
    /// Whether anyone asks for the ones before.
    pub keeps: bool,
    /// The matrices, filled up to whole rows.
    rows: Vec<[f32; 16]>,
    pub count: i32,
}

impl Bones {
    /// Give the card the matrices of all bones, column by column. What a figure lacks to being
    /// fully there stands in the fourth number of each of its matrices.
    pub fn set(&mut self, gl: &Gl, matrices: &[[f32; 16]]) {
        self.rows.clear();
        self.rows.extend_from_slice(if matrices.is_empty() { &[NOTHING] } else { matrices });
        self.count = self.rows.len() as i32;
        let down = self.rows.len().div_ceil(IN_A_ROW);
        let across = if down > 1 { IN_A_ROW } else { self.rows.len() };
        self.rows.resize(across * down, [0.0; 16]);
        let size = ((across * TEXELS) as i32, down as i32);
        self.turns();
        if self.texture == 0 {
            gl.makes_texture(&mut self.texture);
        }
        self.bind(gl);
        let (size_now, form) = ([size.0, size.1], (RGBA, FLOAT));
        if self.size == size {
            gl.takes_again(TEXTURE_2D, size_now, form, &self.rows);
        } else {
            gl.takes_flat(TEXTURE_2D, 0, RGBA32F, size_now, form, &self.rows);
            for what in [TEXTURE_MIN_FILTER, TEXTURE_MAG_FILTER] {
                gl.glTexParameteri(TEXTURE_2D, what, NEAREST);
            }
            self.size = size;
        }
    }

    /// Keep those of the picture before when the first of this one come.
    fn turns(&mut self) {
        if self.keeps && !self.is_new {
            let own = (self.texture, self.size);
            (self.texture, self.size) = std::mem::replace(&mut self.before, own);
        }
        self.is_new = true;
    }

    /// Room for *count* matrices, which the card fills itself (`Poses`): the texture.
    pub fn room(&mut self, gl: &Gl, count: usize) -> u32 {
        let wanted = ((IN_A_ROW * TEXELS) as i32, count.max(1).div_ceil(IN_A_ROW) as i32);
        self.turns();
        if self.size != wanted {
            self.set(gl, &vec![NOTHING; IN_A_ROW * wanted.1 as usize]);
        }
        self.count = count as i32;
        self.texture
    }

    /// The matrices that the card has; of those that it fills itself nothing is known here.
    pub fn matrices(&self) -> &[[f32; 16]] {
        &self.rows[..self.count as usize]
    }

    pub fn bind(&self, gl: &Gl) {
        gl.glActiveTexture(TEXTURE0 + UNIT);
        gl.glBindTexture(TEXTURE_2D, self.texture);
    }

    /// What the card has, for a comparison.
    pub fn read(&self, gl: &Gl) -> Vec<[f32; 16]> {
        let mut found = vec![[0.0f32; 16]; self.size.0 as usize / TEXELS * self.size.1 as usize];
        let (mut frame, before) = (0, gl.bound_frame());
        gl.makes_frame(&mut frame);
        gl.glBindFramebuffer(FRAMEBUFFER, frame);
        gl.glFramebufferTexture2D(FRAMEBUFFER, COLOR_PLACE, TEXTURE_2D, self.texture, 0);
        let (across, down) = self.size;
        let into = found.as_mut_ptr().cast();
        // SAFETY: the context is current on this thread (`Gl::load`); the list has room for across * down
        // texels of four floats: a matrix is TEXELS of them.
        unsafe { (gl.glReadPixels)(0, 0, across, down, RGBA, FLOAT, into) };
        gl.glBindFramebuffer(FRAMEBUFFER, before);
        gl.deletes_frame(frame);
        found.truncate(self.count as usize);
        found
    }

    /// The texture of those of the picture before; the same as now when nothing has moved.
    pub fn before(&self) -> u32 {
        let own = self.before.0;
        if self.is_new && own != 0 && self.before.1 == self.size { own } else { self.texture }
    }

    /// A picture is through: what is set now belongs to the next one.
    pub fn drawn(&mut self) {
        (self.is_new, self.keeps) = (false, true);
    }

    pub fn forget(&mut self, gl: &Gl) {
        gl.deletes_textures(&[self.texture, self.before.0]);
        *self = Self::default();
    }
}
