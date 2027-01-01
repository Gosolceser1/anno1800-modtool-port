//! The games' colour tables on the card: the twin of app/gl_color_grade.py. Anno 117 looks the
//! light of the scene up in its table, Anno 1800 the finished colour; the shaders say how.
use anno_files::color_table::{ColorTable, Texels};

use crate::gl::*;
use crate::scene::{Settings, Value};

/// The unit of the table in every shader that has one.
const UNIT: i32 = 3;

pub struct Grade {
    texture: u32,
    white_point: f32,
    weight: f32,
}

/// The shader *text* with what reads the table in its place.
pub fn into(text: &str) -> String {
    text.replace("@GRADE@", include_str!("../shaders/grade.glsl"))
}

impl Grade {
    pub fn new(gl: &Gl, table: &ColorTable) -> Self {
        let mut texture = 0;
        gl.makes_texture(&mut texture);
        fill(gl, texture, table);
        Self { texture, white_point: table.white_point as f32, weight: table.weight as f32 }
    }

    /// Have this *table* from now on.
    pub fn changes(&mut self, gl: &Gl, table: &ColorTable) {
        fill(gl, self.texture, table);
        (self.white_point, self.weight) = (table.white_point as f32, table.weight as f32);
    }

    pub fn forget(&self, gl: &Gl) {
        gl.deletes_texture(self.texture);
    }
}

fn fill(gl: &Gl, texture: u32, table: &ColorTable) {
    let size = table.size as i32;
    let (kept, given, texels) = match &table.texels {
        Texels::Bytes(own) => (RGB8, UNSIGNED_BYTE, own),
        Texels::HalfFloats(own) => (RGB16F, HALF_FLOAT, own),
        Texels::Floats(own) => (RGB32F, FLOAT, own),
    };
    gl.glActiveTexture(TEXTURE0);
    gl.glBindTexture(TEXTURE_3D, texture);
    gl.takes_deep(TEXTURE_3D, 0, kept, [size; 3], (RGB, given), texels);
    for (what, value) in [
        (TEXTURE_MIN_FILTER, LINEAR),
        (TEXTURE_MAG_FILTER, LINEAR),
        (WRAP_S, CLAMP_TO_EDGE),
        (WRAP_T, CLAMP_TO_EDGE),
        (WRAP_R, CLAMP_TO_EDGE),
    ] {
        gl.glTexParameteri(TEXTURE_3D, what, value);
    }
    gl.glBindTexture(TEXTURE_3D, 0);
}

/// Bind the table *own* and give the settings for it, also for none: the shaders have a unit of its
/// own for it, as two kinds of pictures in one unit draw nothing.
pub fn settings(gl: &Gl, own: Option<&Grade>) -> Settings {
    gl.glActiveTexture(TEXTURE0 + UNIT as u32);
    gl.glBindTexture(TEXTURE_3D, own.map_or(0, |own| own.texture));
    let (white_point, weight) = own.map_or((0.0, 0.0), |own| (own.white_point, own.weight));
    [
        ("u_graded", Value::Ints(1, vec![own.is_some().into()])),
        ("u_grade_table", Value::Ints(1, vec![UNIT])),
        ("u_white_point", Value::Floats(1, vec![white_point])),
        ("u_grade_weight", Value::Floats(1, vec![weight])),
    ]
    .map(|(name, value)| (name.to_owned(), value))
    .to_vec()
}
