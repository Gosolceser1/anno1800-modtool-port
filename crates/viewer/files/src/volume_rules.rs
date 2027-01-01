//! What the games draw of the light that lamps leave in the air: glows, beams and lens flares. A lamp whose LIGHT entry
//! has a Volume above 0 goes into a list of the pass "Transparent Light Volumes", which draws the lists with the shipped
//! light.fx. The twin of the rules in app/light_volumes.py.
//!
//! PROVEN in each exe: Anno 1800: sorter 0x141d8d990, pass 0x141e49170, lens flares 0x141e496a0. Anno 117: sorter
//! 0x142584ec0; its light.fx draws no lens flare of a lamp.
//!
//! A point lamp that looks larger than `limit` is half a sphere, a smaller one a square. A spot is a cone.
use std::f64::consts::{FRAC_PI_2, TAU};

use crate::game::{Game, Which};
use crate::operands::{loads, written};
use crate::program::Program;

type Corner = [f32; 3];

#[derive(Clone, Debug, PartialEq)]
pub struct VolumeRules {
    pub limit: f64,
    /// The corners of the triangles of both meshes.
    pub sphere: Vec<Corner>,
    pub cone: Vec<Corner>,
    /// What the colour of a lamp is multiplied by for its light in the air.
    pub share: f64,
    /// Anno 1800.
    pub flares: Option<Flares>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Flares {
    pub pi: f64,
    /// The largest share of a half turn that its angle takes (0x141d8d990).
    pub most: f64,
    pub picture: String,
}

impl VolumeRules {
    /// Err: what was NOT FOUND.
    pub fn read(game: &Game) -> Result<Self, String> {
        let program = Program::open(&game.exe())?;
        let number = |at, code: &str, ends, what: &str| {
            let [own] = loads(&program, at, code, [ends]).ok_or(format!("{what} in the exe"))?;
            Ok::<_, String>(own)
        };
        // Operands of 32 bits, and in Anno 1800 two of 8 bits from an `lea` on a 0.
        let long = |at, code: &str| {
            let [own] = written(&program, at, code, [1]).ok_or("the meshes of light in the exe")?;
            Ok::<_, String>(u32::from_le_bytes(own) as usize)
        };
        let short = |at, code: &str, place: usize| {
            let own = program.located(at, code).ok_or("the meshes of light in the exe")?.1[place];
            Ok::<_, String>(usize::from(own))
        };
        let (limit, share, [points, corners, tips, rims]) = match game.which {
            Which::Anno1800 => (
                number(0x1_41D8_ED78, "0f 2f 35 ?? ?? ?? ?? 76", 7, "how large a glow is a ball")?,
                number(
                    0x1_41D8_DA87,
                    "f3 0f 10 1d ?? ?? ?? ?? f3 0f 59 d3 41 0f 28 c8",
                    8,
                    "the light in the air",
                )?,
                [
                    short(0x1_41D8_F0E9, "8d 53 ?? 48 8d 4d 90 e8", 2)?,
                    long(0x1_41D8_F123, "ba ?? ?? ?? ?? 48 8d 4c")?,
                    short(0x1_41D8_F7E4, "41 8d 54 24 ?? 48 8d 4d", 4)?,
                    long(0x1_41D8_F81E, "ba ?? ?? ?? ?? 48 8d 4d")?,
                ],
            ),
            Which::Anno117 => (
                number(
                    0x1_4258_52F0,
                    "c5 f8 2f 05 ?? ?? ?? ?? 76 43",
                    8,
                    "how large a glow is a ball",
                )?,
                number(
                    0x1_4258_5122,
                    "c5 fa 10 05 ?? ?? ?? ?? c5 32 59 e8",
                    8,
                    "the light in the air",
                )?,
                [
                    long(0x1_4258_71D4, "ba ?? ?? ?? ?? 48 8d 4c")?,
                    long(0x1_4258_71F2, "ba ?? ?? ?? ?? 48 8d 4c")?,
                    long(0x1_4258_7918, "ba ?? ?? ?? ?? 48 8d 4d")?,
                    long(0x1_4258_7933, "ba ?? ?? ?? ?? 48 8d 4d")?,
                ],
            ),
        };
        let flares = || {
            Ok::<_, String>(Flares {
                pi: number(0x1_41D8_EECB, "f3 0f 5e 05 ?? ?? ?? ??", 8, "the angle of a flare")?,
                most: number(0x1_41D8_EEDB, "f3 0f 5d 05 ?? ?? ?? ??", 8, "the angle of a flare")?,
                picture: wide(&program, 0x1_451F_E360).ok_or("the picture of a flare")?,
            })
        };
        Ok(Self {
            limit,
            share,
            sphere: half_sphere(points, corners).ok_or("the ball of light is built another way")?,
            cone: cone(tips, rims).ok_or("the cone of light is built another way")?,
            flares: if game.which == Which::Anno1800 { Some(flares()?) } else { None },
        })
    }
}

/// The path of a picture at *address*, in letters of 16 bits up to a 0.
pub(crate) fn wide(program: &Program, address: u64) -> Option<String> {
    const MOST: usize = 256;
    let raw = program.read(address, 2 * MOST)?;
    let letters = raw.as_chunks::<2>().0.iter().map(|own| u16::from_le_bytes([own[0], own[1]]));
    let letters: Vec<u16> = letters.take_while(|&own| own != 0).collect();
    String::from_utf16(&letters).ok().filter(|own| own.starts_with("data/"))
}

/// The half ball of that many *points* that the game builds as one strip of *indices*: it bulges along -z, pushed out so
/// that its flat faces hold the ball. Anno 1800 0x141d8f060.
fn half_sphere(points: usize, indices: usize) -> Option<Vec<Corner>> {
    let around = points.checked_sub(indices / 2).filter(|&own| own > 1)?; // each ring but the last: two a point
    let rings = points / around;
    if rings < 2 || rings * around != points {
        return None;
    }
    let (turn, rise) = (TAU / (around - 1) as f64, FRAC_PI_2 / (rings - 1) as f64);
    let (wide, deep) = (1.0 / (turn / 2.0).cos(), 1.0 / (rise / 2.0).cos());
    let corner = |at: usize| {
        let (up, side) = ((at / around) as f64 * rise, (at % around) as f64 * turn);
        [side.sin() * up.sin() * wide, side.cos() * up.sin() * wide, -up.cos() * deep]
            .map(|own| own as f32)
    };
    let strip: Vec<usize> = (0..points - around).flat_map(|at| [at, at + around]).collect();
    // Single triangles, all turning the same way.
    let each = strip
        .windows(3)
        .enumerate()
        .filter(|(_, own)| own[0] != own[1] && own[1] != own[2] && own[0] != own[2]);
    let each = each.flat_map(|(at, own)| {
        if at % 2 == 0 { [own[0], own[1], own[2]] } else { [own[1], own[0], own[2]] }
    });
    Some(each.map(corner).collect())
}

/// The cone with its tip at 0 and its rim at y = 1, pushed out likewise. Anno 1800 0x141d8f750.
fn cone(points: usize, indices: usize) -> Option<Vec<Corner>> {
    let sides = points.checked_sub(1).filter(|&own| own > 2)?;
    let turn = TAU / sides as f64;
    let wide = 1.0 / (turn / 2.0).cos();
    let corner = |at: usize| {
        let side = at as f64 * turn;
        if at == sides {
            [0.0; 3]
        } else {
            [side.sin() * wide, 1.0, side.cos() * wide].map(|own| own as f32)
        }
    };
    let walls = (0..sides).map(|at| [sides, at, (at + 1) % sides]);
    let faces: Vec<_> = walls.chain((1..sides - 1).map(|at| [0, at + 1, at])).collect();
    (3 * faces.len() == indices).then(|| faces.into_iter().flatten().map(corner).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_meshes_hold_what_they_stand_for() {
        let ball = half_sphere(35, 56).unwrap();
        let far = |own: &Corner| own.iter().map(|at| at * at).sum::<f32>().sqrt();
        assert!(ball.iter().all(|own| (1.0..1.3).contains(&far(own)) && own[2] < 1e-6));
        let own = cone(11, 54).unwrap();
        assert_eq!((own.len(), own[0]), (54, [0.0; 3]));
        assert_eq!((cone(11, 50), half_sphere(35, 57 * 2)), (None, None));
    }
}
