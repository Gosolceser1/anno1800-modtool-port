//! The sky as it shines back from surfaces: cubes that are the more blurred the rougher a surface is
//! (functions_pbr_lighting.fxh, SampleSpecular), and the table of how much of it comes back (cPrefilteredBRDF).
//!
//! Anno 1800 ships its cubes; an hour blends two of them. Anno 117 makes its own from the sky of the moment
//! (`sky_cube_117`).
use crate::game::{Game, Which};
use crate::half;

pub(crate) const HEADER: usize = 128;
const FURTHER_HEADER: usize = 20; // with "DX10"
pub(crate) const HALF_FLOATS: u32 = 113; // D3DFMT_A16B16G16R16F
const TWO_HALF_FLOATS: u32 = 34; // DXGI_FORMAT_R16G16_FLOAT
const HALF: usize = 2; // bytes
const MOST_LEVELS: u32 = 16;

/// Six sides (+x, -x, +y, -y, +z, -z) in each level, the largest first; four half floats a texel.
#[derive(Clone, Debug, PartialEq)]
pub struct Cube {
    pub levels: Vec<(usize, [Vec<u16>; 6])>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Environment {
    /// Of the light on dull surfaces, only in Anno 1800.
    pub even: Option<Cube>,
    pub shining: Cube,
    /// Across, down and the half floats, two a texel, of each level.
    pub returned: Vec<(usize, usize, Vec<u8>)>,
}

/// The pictures of the sky at a moment: the first, the one that it is blended with, and the share of that.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Skies {
    pub first: usize,
    pub second: usize,
    pub share: f64,
}

impl Environment {
    /// Of Anno 1800: the pictures of an hour, each first and second, and the share of the second.
    pub fn shipped(
        game: &Game,
        even: &[String; 2],
        shining: &[String; 2],
        share: f64,
    ) -> Result<Self, String> {
        let cube = |paths: &[String; 2]| {
            let mut own = Cube::read(&game.bytes(&paths[0])?).ok_or_else(|| paths[0].clone())?;
            if share > 0.0 && !paths[1].is_empty() {
                own.blend(
                    &Cube::read(&game.bytes(&paths[1])?).ok_or_else(|| paths[1].clone())?,
                    share as f32,
                );
            }
            Ok::<_, String>(own)
        };
        Ok(Self { even: Some(cube(even)?), shining: cube(shining)?, returned: returned(game)? })
    }

    /// Of Anno 117, which made the cube itself.
    pub fn made(game: &Game, shining: Cube) -> Result<Self, String> {
        Ok(Self { even: None, shining, returned: returned(game)? })
    }
}

pub(crate) fn number(file: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(*file.get(at..)?.first_chunk()?))
}

/// The table cPrefilteredBRDF of the *game*.
fn returned(game: &Game) -> Result<Vec<(usize, usize, Vec<u8>)>, String> {
    let path = match game.which {
        Which::Anno1800 => "data/graphics/effects/brdf/prefiltered_environment_brdf.dds",
        Which::Anno117 => "data/base/graphics/engine/brdf/prefiltered_environment_brdf.dds",
    };
    let file = game.bytes(path)?;
    let read = || {
        let is_it = file.starts_with(b"DDS ") && file.get(84..88)? == b"DX10";
        (is_it && number(&file, HEADER)? == TWO_HALF_FLOATS).then_some(())?;
        let (down, across) = (number(&file, 12)?, number(&file, 16)?);
        let mut at = HEADER + FURTHER_HEADER;
        let mut levels = Vec::new();
        for level in 0..number(&file, 28)?.clamp(1, MOST_LEVELS) {
            let [across, down] = [across, down].map(|own| (own >> level).max(1) as usize);
            let end = at.checked_add(across.checked_mul(down)?.checked_mul(2 * HALF)?)?;
            levels.push((across, down, file.get(at..end)?.to_vec()));
            at = end;
        }
        Some(levels)
    };
    read().ok_or_else(|| path.to_owned())
}

impl Cube {
    fn read(file: &[u8]) -> Option<Self> {
        let is_it = file.starts_with(b"DDS ") && number(file, 84)? == HALF_FLOATS;
        let (down, across) = (number(file, 12)?, number(file, 16)?);
        (is_it && down == across && across > 0).then_some(())?;
        let count = number(file, 28)?.clamp(1, MOST_LEVELS);
        let sides: Vec<usize> = (0..count).map(|level| (across >> level).max(1) as usize).collect();
        let sizes: Option<Vec<usize>> =
            sides.iter().map(|own| own.checked_mul(*own)?.checked_mul(4 * HALF)).collect();
        let sizes = sizes?;
        let whole: usize = sizes.iter().try_fold(0_usize, |sum, own| sum.checked_add(*own))?;
        (file.len() >= whole.checked_mul(6)?.checked_add(HEADER)?).then_some(())?;
        let mut before = 0;
        let mut levels = Vec::new();
        for (side, size) in sides.into_iter().zip(sizes) {
            levels.push((
                side,
                std::array::from_fn(|face| {
                    let at = HEADER + face * whole + before;
                    let own = file[at..at + size].as_chunks::<HALF>().0.iter();
                    own.map(|own| u16::from_le_bytes([own[0], own[1]])).collect()
                }),
            ));
            before += size;
        }
        Some(Self { levels })
    }

    fn blend(&mut self, other: &Self, share: f32) {
        for ((side, faces), (other_side, others)) in self.levels.iter_mut().zip(&other.levels) {
            if side != other_side {
                return;
            }
            for (own, other) in faces.iter_mut().flatten().zip(others.iter().flatten()) {
                let (one, next) = (half::single(*own), half::single(*other));
                *own = half::stored(one + (next - one) * share);
            }
        }
    }

    /// Of the smallest level.
    pub fn last(&self) -> f32 {
        self.levels.first().map_or(0.0, |own| (own.0 as f32).log2())
    }
}
