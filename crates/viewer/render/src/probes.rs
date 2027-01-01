//! The probe volume on the card: soft darkening around buildings and, in Anno 1800, the sun thrown back by their
//! walls. The twin of app/gl_probe_volume.py; the formulas are in scene.frag.
use crate::gl::{
    CLAMP_TO_EDGE, Gl, LINEAR, RGBA, TEXTURE_3D, TEXTURE_MAG_FILTER, TEXTURE_MIN_FILTER, TEXTURE0,
    WRAP_R, WRAP_S, WRAP_T,
};
use crate::matrix::Matrix;
use crate::scene::{Settings, Value};
use crate::usual;

const RGBA8_SNORM: i32 = 0x8F97;
const BYTE: u32 = 0x1400;

/// The numbers of one object and its game, as the shader takes them, and the picture.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Surroundings {
    pub texels: Vec<i8>,
    /// Cells along x and z, and the layers of the picture.
    pub size: [i32; 3],
    /// x and z of the first cell's corner, 1 / cells along both.
    pub place: [f32; 4],
    pub fade: [f32; 2],
    pub ranges: [f32; 4],
    /// The strength, the most of it, the weight of the directions and how far a sample is moved.
    pub dark: [f32; 4],
    /// The strength of the bounced light, its shadow's radius, the layers and the lowest height.
    pub bounce: [f32; 4],
    pub random: [f32; 3],
    /// What the camera turns around when it opens.
    pub middle: [f64; 3],
}

pub struct Probes {
    texture: u32,
    around: Surroundings,
}

impl Probes {
    pub fn new(gl: &Gl, mut around: Surroundings) -> Self {
        let texels = std::mem::take(&mut around.texels);
        let mut texture = 0;
        gl.makes_texture(&mut texture);
        gl.glActiveTexture(TEXTURE0 + usual::unit("u_probe").unwrap_or(0));
        gl.glBindTexture(TEXTURE_3D, texture);
        gl.takes_deep(TEXTURE_3D, 0, RGBA8_SNORM, around.size, (RGBA, BYTE), &texels);
        for (what, value) in [
            (TEXTURE_MIN_FILTER, LINEAR),
            (TEXTURE_MAG_FILTER, LINEAR),
            (WRAP_S, CLAMP_TO_EDGE),
            (WRAP_T, CLAMP_TO_EDGE),
            (WRAP_R, CLAMP_TO_EDGE),
        ] {
            gl.glTexParameteri(TEXTURE_3D, what, value);
        }
        Self { texture, around }
    }

    /// Bind it. *is_lit*: under the light of its game; that of a studio has none of it.
    pub fn settings(&self, gl: &Gl, view: &Matrix, is_lit: bool) -> Settings {
        gl.glActiveTexture(TEXTURE0 + usual::unit("u_probe").unwrap_or(0));
        gl.glBindTexture(TEXTURE_3D, self.texture);
        let own = &self.around;
        let [x, _, z] = looked_at(view, own.middle);
        // Without ranges nothing is covered.
        let ranges = if is_lit { own.ranges } else { [0.0; 4] };
        let look = [-x as f32, z as f32, own.fade[0], own.fade[1]];
        [
            ("u_probe_place", own.place.to_vec()),
            ("u_probe_look", look.to_vec()),
            ("u_probe_ranges", ranges.to_vec()),
            ("u_probe_dark", own.dark.to_vec()),
            ("u_probe_bounce", own.bounce.to_vec()),
            ("u_probe_random", own.random.to_vec()),
        ]
        .map(|(name, own)| (name.to_owned(), Value::Floats(own.len() as u8, own)))
        .into()
    }
}

/// The point in the middle of the picture, as far away as *middle* is.
fn looked_at(view: &Matrix, middle: [f64; 3]) -> [f64; 3] {
    let depth: f64 = (0..3).map(|axis| view[4 * axis + 2] * middle[axis]).sum();
    let seen = [-view[12], -view[13], depth];
    std::array::from_fn(|axis| (0..3).map(|row| view[4 * axis + row] * seen[row]).sum())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_middle_of_the_picture_is_looked_at() {
        let mut view = [0.0; 16];
        (0..4).for_each(|own| view[5 * own] = 1.0);
        (view[12], view[14]) = (-3.0, -20.0); // the camera is at (3, 0, 20)
        assert_eq!(looked_at(&view, [5.0, 1.0, 2.0]), [3.0, 0.0, 2.0]);
    }
}
