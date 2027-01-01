//! The cubes of the sky of Anno 117: the whole sky as it is (TmpSkyTarget), and the one that is the more blurred the
//! rougher a surface is (SkyCube, ConvolveSpecularCube 0x1425f1a90 with csFilterReflection of sky.fx).
//!
//! PROVEN: size, levels and rays are read from the exe; the sky before it is blurred has one level, so the coarser one
//! that the shader asks for is the same. The first level is a copy (0x1425f1b80).
use std::f64::consts::PI;

use crate::atmosphere_117::dot;
use crate::cores::shared;
use crate::daylight::{Rgb, each};
use crate::environment::Cube;
use crate::half;
use crate::operands::written;
use crate::program::Program;

const SIDES: usize = 6;

/// How the game makes its cubes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rules {
    pub side: usize,
    pub(crate) levels: usize,
    /// How many rays a texel has, and how many more on a wholly rough surface.
    pub(crate) rays: [f64; 2],
}

impl Rules {
    pub fn read(program: &Program) -> Option<Self> {
        let made = "c7442430????????c744243401000600c7442438ffff0500c744243c????????";
        let [size, form] = written(program, 0x142476314, made, [4, 28])?;
        let rays =
            "b90004000041ba????????0fb68424d800000084c0440f45d14489542444b90010000041bb????????";
        let rays = written(program, 0x1425F1C22, rays, [7, 37])?;
        Self::of(size, form[3], rays)
    }

    /// The same for a sky that is a finished picture (GenCubeMap): larger, and with more rays.
    pub fn finished(program: &Program) -> Option<Self> {
        let made = "66c745d5????c645d7000fb645d824de0c5e8845d88065daf0c745c7????????";
        let [form, size] = written(program, 0x1425F08A9, made, [4, 28])?;
        let rays =
            "b9????????41ba????????0fb68424d800000084c0440f45d14489542444b9????????41bb????????";
        let rays = written(program, 0x1425F1C22, rays, [1, 31])?;
        Self::of(size, form[1], rays)
    }

    fn of(size: [u8; 4], levels: u8, rays: [[u8; 4]; 2]) -> Option<Self> {
        let (across, down) =
            (u16::from_le_bytes([size[0], size[1]]), u16::from_le_bytes([size[2], size[3]]));
        let own = Self {
            side: across.into(),
            levels: levels.into(),
            rays: rays.map(|own| f64::from(u32::from_le_bytes(own))),
        };
        let is_whole =
            across == down && across.is_power_of_two() && across <= 1 << 10 && own.levels > 0;
        (is_whole && own.levels <= across.ilog2() as usize + 1 && own.rays[0] >= 1.0).then_some(own)
    }
}

/// The whole sky: six sides (+x, -x, +y, -y, +z, -z).
pub struct Whole {
    side: usize,
    faces: [Vec<Rgb>; SIDES],
}

/// The texels of six sides, worked out by all cores. A core gets rows of every side: the lower half is quick.
fn texels<T: Send>(side: usize, one: impl Fn(usize, usize, usize) -> T + Sync) -> [Vec<T>; SIDES] {
    let rows = shared(SIDES * side, |row| {
        let (face, y) = (row % SIDES, row / SIDES);
        (0..side).map(|x| one(face, x, y)).collect::<Vec<T>>()
    });
    let mut faces: [Vec<T>; SIDES] = std::array::from_fn(|_| Vec::with_capacity(side * side));
    for (at, row) in rows.into_iter().enumerate() {
        faces[at % SIDES].extend(row);
    }
    faces
}

fn place(at: i64, side: usize) -> f64 {
    (2 * at + 1) as f64 / side as f64 - 1.0
}

impl Whole {
    pub fn new(side: usize, seen: impl Fn(Rgb) -> Rgb + Sync) -> Self {
        let one = |face, x, y| seen(towards(face, place(x as i64, side), place(y as i64, side)));
        Self { side, faces: texels(side, one) }
    }

    /// With something before it, which gets the direction and what is there.
    pub fn behind(&self, before: impl Fn(Rgb, Rgb) -> Rgb + Sync) -> Self {
        let side = self.side;
        let one = |face: usize, x: usize, y: usize| {
            let own = self.faces[face][y * side + x];
            before(towards(face, place(x as i64, side), place(y as i64, side)), own)
        };
        Self { side, faces: texels(side, one) }
    }

    /// Of a side, also just beyond its edge.
    fn texel(&self, face: usize, x: i64, y: i64) -> Rgb {
        let side = self.side as i64;
        if (0..side).contains(&x) && (0..side).contains(&y) {
            return self.faces[face][(y * side + x) as usize];
        }
        let (face, u, v) = found(towards(face, place(x, self.side), place(y, self.side)));
        let at = |own: f64| (((own + 1.0) / 2.0 * side as f64) as i64).clamp(0, side - 1);
        self.faces[face][(at(v) * side + at(u)) as usize]
    }

    pub fn at(&self, direction: Rgb) -> Rgb {
        let (face, u, v) = found(direction);
        let [x, y] = [u, v].map(|own| (own + 1.0) / 2.0 * self.side as f64 - 0.5);
        let (left, top) = (x.floor(), y.floor());
        let line = |down: i64| {
            let [first, next] =
                [0, 1].map(|more| self.texel(face, left as i64 + more, top as i64 + down));
            each(|k| first[k] + (next[k] - first[k]) * (x - left))
        };
        let [first, next] = [line(0), line(1)];
        each(|k| first[k] + (next[k] - first[k]) * (y - top))
    }

    /// The same half as large, each texel the mean of four; None: it is one texel.
    pub fn halved(&self) -> Option<Self> {
        let side = self.side / 2;
        let one = |face: usize, x: usize, y: usize| {
            let own = [[0, 0], [1, 0], [0, 1], [1, 1]]
                .map(|[a, b]| self.faces[face][(2 * y + b) * self.side + 2 * x + a]);
            each(|k| own.iter().map(|own| own[k]).sum::<f64>() / 4.0)
        };
        (side > 0).then(|| Self { side, faces: texels(side, one) })
    }

    /// The light that shines back, that *factor* of this sky.
    pub fn blurred(&self, rules: &Rules, factor: f64) -> Cube {
        self.blurred_from(rules, factor, |_| |own| self.at(own))
    }

    /// The same, with what the rays of a surface see, by how rough it is.
    pub(crate) fn blurred_from<S: Fn(Rgb) -> Rgb + Sync>(
        &self,
        rules: &Rules,
        factor: f64,
        sees: impl Fn(f64) -> S,
    ) -> Cube {
        let level = |level: usize| {
            let side = self.side >> level;
            let rough = level as f64 / rules.levels as f64;
            let rays = Ray::all((rules.rays[0] + rules.rays[1] * rough) as usize, rough);
            let seen = sees(rough);
            let own = texels(side, |face, x, y| {
                let own = match level {
                    0 => self.faces[face][y * side + x],
                    _ => mirrored(
                        &seen,
                        towards(face, place(x as i64, side), place(y as i64, side)),
                        &rays,
                    ),
                };
                let [r, g, b] = own.map(|own| (own.max(0.0) * factor) as f32);
                [r, g, b, 1.0].map(half::stored)
            });
            (side, own.map(|own| own.concat()))
        };
        Cube { levels: (0..rules.levels).map(level).collect() }
    }
}

/// What a surface that looks along *normal* mirrors of what is *seen*, seen from there.
fn mirrored(seen: &impl Fn(Rgb) -> Rgb, normal: Rgb, rays: &[Ray]) -> Rgb {
    let beside = if normal[2].abs() < 0.999 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
    let x = unit(cross(beside, normal));
    let y = cross(normal, x);
    let mut sum = [0.0; 3];
    for ray in rays {
        let [a, b, c] = ray.towards;
        let own = seen(each(|k| x[k] * a + y[k] * b + normal[k] * c));
        sum = each(|k| sum[k] + own[k] * c);
    }
    let weight: f64 = rays.iter().map(|own| own.towards[2]).sum();
    sum.map(|own| own / weight)
}

/// A mirrored ray, from the surface.
struct Ray {
    towards: Rgb,
}

impl Ray {
    /// Hammersley (functions.fxh) and ImportanceSampleGGX (functions_pbr_lighting.fxh); those that count.
    fn all(count: usize, rough: f64) -> Vec<Self> {
        let one = |ray: usize| {
            let turn = 2.0 * PI * ray as f64 / count as f64;
            let second = f64::from((ray as u32).reverse_bits()) / 2_f64.powi(32);
            let up = ((1.0 - second) / (1.0 + (rough.powi(4) - 1.0) * second)).sqrt();
            let flat = (1.0 - up * up).max(0.0).sqrt();
            // reflect: twice the middle, less the view, which is the surface's own direction.
            let towards =
                [2.0 * up * flat * turn.cos(), 2.0 * up * flat * turn.sin(), 2.0 * up * up - 1.0];
            Self { towards }
        };
        (0..count).map(one).filter(|own| own.towards[2] > 0.0).collect()
    }
}

fn unit(own: Rgb) -> Rgb {
    let long = dot(own, own).sqrt();
    own.map(|own| own / long)
}

fn cross(a: Rgb, b: Rgb) -> Rgb {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// Where the texel of a side of a cube looks.
fn towards(face: usize, u: f64, v: f64) -> Rgb {
    unit(match face {
        0 => [1.0, -v, -u],
        1 => [-1.0, -v, u],
        2 => [u, 1.0, v],
        3 => [u, -1.0, -v],
        4 => [u, -v, 1.0],
        _ => [-u, -v, -1.0],
    })
}

/// The side that a direction goes through, and where.
fn found([x, y, z]: Rgb) -> (usize, f64, f64) {
    let [a, b, c] = [x, y, z].map(f64::abs);
    let (face, long, u, v) = if a >= b && a >= c {
        if x > 0.0 { (0, a, -z, -y) } else { (1, a, z, -y) }
    } else if b >= c {
        if y > 0.0 { (2, b, x, z) } else { (3, b, x, -z) }
    } else if z > 0.0 {
        (4, c, x, -y)
    } else {
        (5, c, -x, -y)
    };
    (face, u / long, v / long)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULES: Rules = Rules { side: 16, levels: 5, rays: [16.0, 64.0] };

    #[test]
    fn a_direction_finds_its_place_again() {
        for face in 0..SIDES {
            for (u, v) in [(0.3, -0.7), (-0.9, 0.2), (0.0, 0.0)] {
                let (side, a, b) = found(towards(face, u, v));
                assert!(side == face && (a - u).abs() < 1e-12 && (b - v).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn a_smooth_sky_is_read_across_the_edges() {
        let own = Whole::new(64, |own| own);
        for direction in
            [[1.0, 0.99, 0.2], [1.0, 1.0, 1.0], [-0.98, -0.3, 1.0], [0.1, -1.0, 0.97]].map(unit)
        {
            let read = own.at(direction);
            assert!(
                (0..3).all(|k| (read[k] - direction[k]).abs() < 0.03),
                "{direction:?} {read:?}"
            );
        }
    }

    #[test]
    fn an_even_sky_shines_back_evenly() {
        let own = Whole::new(RULES.side, |_| [2.0, 3.0, 4.0]).blurred(&RULES, 0.5);
        assert_eq!(own.levels.iter().map(|own| own.0).collect::<Vec<_>>(), [16, 8, 4, 2, 1]);
        let is_even = |own: &[u16]| (0..4).all(|k| half::single(own[k]) == [1.0, 1.5, 2.0, 1.0][k]);
        assert!(own.levels.iter().flat_map(|own| &own.1).all(|own| own.chunks(4).all(is_even)));
    }

    /// ANNO_GAMES: folders of games, `;` between them.
    #[test]
    #[ignore = "needs the games"]
    fn the_exe_says_how_large_it_is() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let own = crate::game::Game::open(folder.as_ref()).ok();
            let Some(game) = own.filter(|own| own.which == crate::game::Which::Anno117) else {
                continue;
            };
            let found = Rules::read(&Program::open(&game.exe()).unwrap());
            assert_eq!(found, Some(Rules { side: 128, levels: 5, rays: [16.0, 64.0] }));
            let found = Rules::finished(&Program::open(&game.exe()).unwrap());
            assert_eq!(found, Some(Rules { side: 256, levels: 8, rays: [1024.0, 4096.0] }));
        }
    }
}
