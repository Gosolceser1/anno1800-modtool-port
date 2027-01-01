//! The sky that shines back from surfaces, on the card (`anno_files::environment`).
use anno_files::environment::{Cube, Environment};

use crate::gl::*;
use crate::scene::{Settings, Value};
use crate::usual;

pub(crate) const CUBE: u32 = 0x8513;
pub(crate) const FIRST_SIDE: u32 = 0x8515;

/// None: nothing shines back but the three colours of `u_env`.
#[derive(Default)]
pub struct SkyCubes {
    /// For dull surfaces, for shining ones, and the table.
    textures: [u32; 3],
    last: f32,
    /// How wide the levels of the first two are.
    levels: [Vec<i32>; 2],
    /// The table belongs to another one.
    borrows: bool,
}

impl SkyCubes {
    pub fn new(gl: &Gl, own: &Environment) -> Self {
        let shining = cube(gl, &own.shining);
        let even = own.even.as_ref().map_or(0, |own| cube(gl, own));
        let levels = |own: &Cube| own.levels.iter().map(|own| own.0 as i32).collect();
        let levels = [own.even.as_ref().map(levels).unwrap_or_default(), levels(&own.shining)];
        let textures = [even, shining, table(gl, own)];
        Self { textures, last: own.shining.last(), levels, borrows: false }
    }

    /// One of the same sizes with nothing in its cubes, and with the table of this one, which has to stay.
    pub(crate) fn like(&self, gl: &Gl) -> Self {
        let empty = |levels: &Vec<i32>| {
            if levels.is_empty() {
                return 0;
            }
            let texture = begin(gl, CUBE);
            for (level, &side) in (0..).zip(levels) {
                for face in FIRST_SIDE..FIRST_SIDE + 6 {
                    gl.has_flat(face, level, RGBA16F, [side; 2], RGBA);
                }
            }
            gl.glTexParameteri(CUBE, MAX_LEVEL, levels.len() as i32 - 1);
            gl.glBindTexture(CUBE, 0);
            texture
        };
        let levels = self.levels.clone();
        let textures = [empty(&levels[0]), empty(&levels[1]), self.textures[2]];
        Self { textures, last: self.last, levels, borrows: true }
    }

    /// That of dull surfaces (0) or of shining ones (1), and how wide its levels are.
    pub(crate) fn cube(&self, kind: usize) -> (u32, &[i32]) {
        (self.textures[kind], &self.levels[kind])
    }

    /// Have another sky for shining surfaces, one of the same sizes.
    pub(crate) fn takes(&self, gl: &Gl, own: &Cube) {
        let is_alike = own.levels.iter().map(|own| own.0 as i32).eq(self.levels[1].iter().copied());
        if is_alike && self.textures[1] != 0 {
            gl.glActiveTexture(TEXTURE0);
            gl.glBindTexture(CUBE, self.textures[1]);
            fill(gl, own);
            gl.glBindTexture(CUBE, 0);
        }
    }

    /// What the scene shader is told, always: a program keeps what it was told before.
    pub fn settings(&self) -> Settings {
        let there = i32::from(self.textures[1] != 0);
        vec![
            ("u_env_has_cubes".into(), Value::Ints(1, vec![there])),
            ("u_has_brdf_lut".into(), Value::Ints(1, vec![there])),
            ("u_env_max_lod".into(), Value::Floats(1, vec![self.last])),
        ]
    }

    pub fn bind(&self, gl: &Gl) {
        let [even, shining, table] = self.textures;
        if shining == 0 {
            return;
        }
        let even = if even == 0 { shining } else { even };
        let all = [
            ("u_env_diffuse", CUBE, even),
            ("u_env_specular", CUBE, shining),
            ("u_brdf_map", TEXTURE_2D, table),
        ];
        for (name, kind, texture) in all {
            if let Some(unit) = usual::unit(name) {
                gl.glActiveTexture(TEXTURE0 + unit);
                gl.glBindTexture(kind, texture);
            }
        }
        gl.glActiveTexture(TEXTURE0);
    }

    pub fn forget(&mut self, gl: &Gl) {
        let own = self.textures.len() - usize::from(self.borrows);
        gl.deletes_textures(&self.textures[..own]);
        *self = Self::default();
    }
}

fn begin(gl: &Gl, kind: u32) -> u32 {
    let mut texture = 0;
    gl.makes_texture(&mut texture);
    gl.glActiveTexture(TEXTURE0);
    gl.glBindTexture(kind, texture);
    for (what, value) in [
        (TEXTURE_MIN_FILTER, LINEAR_MIPMAP_LINEAR),
        (TEXTURE_MAG_FILTER, LINEAR),
        (WRAP_S, CLAMP_TO_EDGE),
        (WRAP_T, CLAMP_TO_EDGE),
        (WRAP_R, CLAMP_TO_EDGE),
    ] {
        gl.glTexParameteri(kind, what, value);
    }
    texture
}

fn cube(gl: &Gl, own: &Cube) -> u32 {
    let texture = begin(gl, CUBE);
    fill(gl, own);
    gl.glTexParameteri(CUBE, MAX_LEVEL, own.levels.len() as i32 - 1);
    gl.glBindTexture(CUBE, 0);
    texture
}

/// What is in the cube that is bound.
fn fill(gl: &Gl, own: &Cube) {
    for (level, (side, faces)) in (0..).zip(&own.levels) {
        let side = *side as i32;
        for (face, own) in (FIRST_SIDE..).zip(faces) {
            gl.takes_flat(face, level, RGBA16F, [side; 2], (RGBA, HALF_FLOAT), own);
            crate::pause::gives();
        }
    }
}

fn table(gl: &Gl, own: &Environment) -> u32 {
    let texture = begin(gl, TEXTURE_2D);
    for (level, (across, down, texels)) in (0..).zip(&own.returned) {
        let size = [*across as i32, *down as i32];
        gl.takes_flat(TEXTURE_2D, level, RG16F, size, (RG, HALF_FLOAT), texels);
    }
    gl.glTexParameteri(TEXTURE_2D, MAX_LEVEL, own.returned.len() as i32 - 1);
    gl.glBindTexture(TEXTURE_2D, 0);
    texture
}
