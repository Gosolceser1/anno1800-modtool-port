//! Anno 117's colour table: the light of the scene is looked up in it, before exposure and tone map (default.pfx,
//! posteffect_colorgrade.fx). The twin of app/color_grade_117.py.
//!
//! It is the strip at the top left of the picture, as composite.fx writes it: red = column within a tile, green =
//! line, blue = tile. A second table is there at night (`Daylight::color_tables`).
use crate::color_table::{ColorTable, Texels};
use crate::exr;
use crate::game::{Game, Which};
use crate::rdm::half;
use crate::shadow::{find, words};

const EFFECT: &str = "data/shaders/fx/posteffect_colorgrade.fx";
const HALF_FLOATS: usize = 6; // bytes of a colour

/// The number that a compiled shader has behind the *name* of a define; it is written in digits.
fn told(shader: &[u8], name: &[u8]) -> Option<f64> {
    let start = shader.windows(name.len()).position(|own| own == name)? + name.len();
    let behind = shader[start..].iter().take(80).skip_while(|own| !own.is_ascii_digit());
    let digits = behind.take_while(|own| own.is_ascii_digit() || **own == b'.');
    let digits: String = digits.map(|&own| char::from(own)).collect();
    digits.parse().ok()
}

/// The brightness of a light of 1 in nits, which the compiler of the shaders was told.
pub(crate) fn white_point(game: &Game) -> Option<f64> {
    define(game, b"DEFAULT_HDR_WHITEPOINT\0")
}

/// What the compiler of the shaders of Anno 117 was told for that *name*, which ends with a 0.
pub(crate) fn define(game: &Game, wanted: &[u8]) -> Option<f64> {
    if game.which != Which::Anno117 {
        return None;
    }
    let mut names: Vec<&str> = game.names().filter(|name| name.ends_with(".fxo")).collect();
    names.sort_unstable();
    names.iter().find_map(|name| told(&game.bytes(name).ok()?, wanted))
}

/// How many colours the shader takes the table to have each way.
fn size(text: &str) -> Option<usize> {
    let found = find(&words(text), "LinearColorToLUTCoords ( originalColor . rgb ) + ( 0.5 / # )")?;
    Some(found[0] as usize).filter(|&own| own > 0)
}

/// The half floats of the table at *path*.
fn table(game: &Game, path: &str, size: usize) -> Result<Vec<u8>, String> {
    let strip = exr::top_left(&game.bytes(path)?, [size * size, size])
        .map_err(|error| format!("{path}: {error}"))?;
    let tile = size * HALF_FLOATS;
    let lines =
        |blue: usize| strip.chunks_exact(size * tile).map(move |line| &line[blue * tile..][..tile]);
    Ok((0..size).flat_map(lines).flatten().copied().collect())
}

/// The sum of the tables, each with its share.
fn mixed(all: &[(Vec<u8>, f64)]) -> Vec<f32> {
    let values = |own: &[u8]| {
        own.as_chunks().0.iter().map(|&raw| half(u16::from_le_bytes(raw))).collect::<Vec<_>>()
    };
    let mut sum = vec![0.0; all.first().map_or(0, |own| own.0.len() / 2)];
    for (table, share) in all {
        sum.iter_mut().zip(values(table)).for_each(|(sum, own)| *sum += f64::from(own) * share);
    }
    sum.into_iter().map(|own| own as f32).collect()
}

/// The two tables of a document, by day and by night, for a light that goes from one hour to another.
pub struct Tables {
    size: usize,
    white_point: f64,
    own: [Vec<f32>; 2],
}

impl Tables {
    pub fn read(game: &Game, paths: [&str; 2]) -> Result<Self, String> {
        let size = size(&String::from_utf8_lossy(&game.bytes(EFFECT)?))
            .ok_or("the size of the colour table")?;
        let white_point = white_point(game).ok_or("the white point in the shaders")?;
        let one = |path: &str| Ok::<_, String>(mixed(&[(table(game, path, size)?, 1.0)]));
        Ok(Self { size, white_point, own: [one(paths[0])?, one(paths[1])?] })
    }

    /// Both together, as `read` has them. *share*: of the first.
    pub fn mixed(&self, share: f64) -> ColorTable {
        let (share, [first, second]) = (share as f32, &self.own);
        let sums =
            first.iter().zip(second).map(|(first, second)| first * share + second * (1.0 - share));
        let texels = Texels::Floats(sums.flat_map(f32::to_le_bytes).collect());
        ColorTable { size: self.size, texels, white_point: self.white_point, weight: 0.0 }
    }
}

/// *all*: the tables, each with its share, one together. The shader looks each of them up and adds what they give with
/// these shares (posteffect_colorgrade.fx); as all have the same places, that is the table of their sums.
pub(crate) fn read(game: &Game, all: &[(&str, f64)]) -> Result<ColorTable, String> {
    let size = size(&String::from_utf8_lossy(&game.bytes(EFFECT)?))
        .ok_or("the size of the colour table")?;
    let white_point = white_point(game).ok_or("the white point in the shaders")?;
    let tables = all.iter().map(|&(path, share)| Ok((table(game, path, size)?, share)));
    let mut tables = tables.collect::<Result<Vec<_>, String>>()?;
    let texels = match &mut tables[..] {
        [(only, _)] => Texels::HalfFloats(std::mem::take(only)),
        all => Texels::Floats(mixed(all).into_iter().flat_map(f32::to_le_bytes).collect()),
    };
    Ok(ColorTable { size, texels, white_point, weight: 0.0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_tables_go_over_into_each_other() {
        let own =
            Tables { size: 1, white_point: 200.0, own: [vec![1.0, 2.0, 4.0], vec![3.0, 2.0, 0.0]] };
        let floats =
            |all: [f32; 3]| Texels::Floats(all.into_iter().flat_map(f32::to_le_bytes).collect());
        assert_eq!(own.mixed(1.0).texels, floats([1.0, 2.0, 4.0]));
        assert_eq!(own.mixed(0.25).texels, floats([2.5, 2.0, 1.0]));
        assert_eq!(own.mixed(0.0).texels, floats([3.0, 2.0, 0.0]));
    }

    #[test]
    fn the_size_stands_in_the_shader() {
        let line = "x = LinearColorToLUTCoords(originalColor.rgb) + (0.5 / 32.0);";
        assert_eq!((size(line), size("x = 0.5 / 32.0")), (Some(32), None));
    }

    #[test]
    fn several_tables_are_one_of_their_sums() {
        let table = |own: [u16; 3]| own.into_iter().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
        let (day, night) = (table([0x3C00, 0x4000, 0]), table([0, 0x3C00, 0x4400])); // 1, 2, 0 and 0, 1, 4
        assert_eq!(mixed(&[(day, 0.75), (night, 0.25)]), [0.75, 1.75, 1.0]);
    }

    #[test]
    fn a_define_stands_in_the_compiled_shader() {
        let shader = b"\x16\0POINT\0\0\x03\0\0\0\x02\x80\0\x00200\0\0";
        assert_eq!((told(shader, b"POINT\0"), told(shader, b"OTHER\0")), (Some(200.0), None));
    }
}
