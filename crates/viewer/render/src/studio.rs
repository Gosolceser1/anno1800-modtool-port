//! The studio worlds and what the lighting controls do to them, as in the viewport of Blender 5.3:
//! the twin of app/studio_lighting.py. The world and its picture come from `studio_worlds`.
use crate::light::Light;
use crate::matrix::Matrix;
use crate::studio_worlds::WORLDS;

/// One that Blender ships.
pub struct World {
    pub name: &'static str,
    /// Its sky by the direction of a surface: 1, y, z, x, xz, yz, 3y^2-1, xy, x^2-z^2.
    pub sky: [[f64; 3]; 9],
    pub sun: [f64; 3],
    pub sun_color: [f64; 3],
    /// A PNG file whose pixels are texels of `RGB9_E5`.
    pub picture: &'static [u8],
}

/// The world in which it is night.
const NIGHT: &str = "Night";

/// A world with its controls; they begin as Blender's do.
#[derive(Clone, Copy)]
pub struct Studio {
    pub world: &'static World,
    /// In radians.
    pub rotation: f64,
    pub strength: f64,
    /// How much of its picture is seen behind the model, and how blurred that is.
    pub opacity: f64,
    pub blur: f64,
    /// Off: the light follows the camera.
    pub world_space: bool,
}

pub(crate) type Turn = [[f64; 3]; 3]; // rows

impl Studio {
    /// The world of that name. None: there is none.
    pub fn named(name: &str) -> Option<Self> {
        let world = WORLDS.iter().find(|own| own.name.eq_ignore_ascii_case(name))?;
        Some(Self {
            world,
            rotation: 0.0,
            strength: 1.0,
            opacity: 0.0,
            blur: 0.5,
            world_space: true,
        })
    }

    /// The rows that turn a direction of the world into one of the picture. eevee_lookdev.cc turns
    /// the picture about the axis that goes up; without *world_space* it first takes the direction
    /// into the axes of the camera.
    pub fn to_picture(&self, view: &Matrix) -> Turn {
        let (sin, cos) = self.rotation.sin_cos();
        let turn = [[cos, 0.0, sin], [0.0, 1.0, 0.0], [-sin, 0.0, cos]];
        if self.world_space {
            return turn;
        }
        turn.map(|row| [0, 1, 2].map(|column| (0..3).map(|k| row[k] * view[column * 4 + k]).sum()))
    }

    /// The sky by the direction of a surface, in the order of `World::sky`.
    pub fn sky(&self, view: &Matrix) -> [[f64; 3]; 9] {
        turned(&self.world.sky, &self.to_picture(view))
            .map(|band| band.map(|one| one * self.strength))
    }

    pub fn light(&self, view: &Matrix) -> Light {
        let turn = self.to_picture(view);
        let sky = self.sky(view).map(|band| band.map(|one| one as f32));
        Light {
            sky,
            sun: [0, 1, 2]
                .map(|i| (0..3).map(|k| turn[k][i] * self.world.sun[k]).sum::<f64>() as f32),
            sun_color: self.world.sun_color.map(|one| (one * self.strength) as f32),
            day: if self.world.name == NIGHT { 0.0 } else { 1.0 },
            windows: [0.0; 3],
            game: None,
        }
    }
}

/// A sky that is asked with the directions *turn* gives, for the directions themselves.
pub(crate) fn turned(sky: &[[f64; 3]; 9], turn: &Turn) -> [[f64; 3]; 9] {
    let mut found = [[0.0; 3]; 9];
    for channel in 0..3 {
        let [mean, y, z, x, xz, yz, upright, xy, across] = sky.map(|band| band[channel]);
        // The second order as n^T q n, with 3y^2-1 written as 2y^2-x^2-z^2 on the sphere.
        let q = [
            [across - upright, xy / 2.0, xz / 2.0],
            [xy / 2.0, 2.0 * upright, yz / 2.0],
            [xz / 2.0, yz / 2.0, -across - upright],
        ];
        let linear = [x, y, z];
        let [x, y, z] = [0, 1, 2].map(|i| (0..3).map(|k| turn[k][i] * linear[k]).sum::<f64>());
        let t = |i: usize, j: usize| -> f64 {
            (0..9).map(|at| turn[at / 3][i] * q[at / 3][at % 3] * turn[at % 3][j]).sum()
        };
        let own = [
            mean,
            y,
            z,
            x,
            2.0 * t(0, 2),
            2.0 * t(1, 2),
            t(1, 1) / 2.0,
            2.0 * t(0, 1),
            (t(0, 0) - t(2, 2)) / 2.0,
        ];
        for (band, one) in found.iter_mut().zip(own) {
            band[channel] = one;
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn along(sky: &[[f64; 3]; 9], [x, y, z]: [f64; 3]) -> f64 {
        let terms = [1.0, y, z, x, x * z, y * z, 3.0 * y * y - 1.0, x * y, x * x - z * z];
        sky.iter().zip(terms).map(|(band, term)| band[0] * term).sum()
    }

    #[test]
    fn a_turned_sky_is_the_same_sky_seen_from_elsewhere() {
        let view = crate::matrix::look_along([0.3, -0.5, 0.8], [0.0, 1.0, 0.0]);
        for studio in WORLDS.iter().filter_map(|world| Studio::named(world.name)) {
            let own = Studio { rotation: 0.7, world_space: false, ..studio };
            let turn = own.to_picture(&view);
            let sky = turned(&own.world.sky, &turn);
            for way in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [0.6, 0.48, -0.64]] {
                let there = turn.map(|row| (0..3).map(|k| row[k] * way[k]).sum());
                assert!((along(&sky, way) - along(&own.world.sky, there)).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn a_world_is_found_by_its_name() {
        assert!(Studio::named("forest").is_some_and(|own| own.world.name == "Forest"));
        assert!(Studio::named("Moon").is_none());
    }
}
