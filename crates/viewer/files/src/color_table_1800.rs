//! Anno 1800's colour table: every finished, tone mapped colour is looked up in it (default.pfx: after BloomCombineAA;
//! posteffect_colorgrade.fx psColorGrade). The twin of app/color_table_1800.py, where it is told how it was found.
//!
//! 0x141ee47e0 makes the texture, 0x141ee49d0 copies the strip at the top left of the picture into it unchanged: red =
//! column within a tile, green = line, blue = tile. 0x141e95bc0 gives it its share of the picture; the session starts
//! that value (0x141dbaf40), and only a script changes it, so that LUTTexturePath1, which gets the rest, takes no part.
use crate::color_table::{ColorTable, Texels};
use crate::game::Game;
use crate::operands::{float, loads, written};
use crate::png_read::{self, Picture};
use crate::program::Program;

struct Rules {
    size: usize,
    /// Columns from one step of blue to the next.
    tile: usize,
    weight: f64,
}

impl Rules {
    fn read(program: &Program) -> Option<Self> {
        // Format 6; width and height as two numbers of 16 bits, then depth and one size.
        let made = "c745cf06000000c745d3????????c745d7????????8b45df2501fcffff83c801";
        let [flat, deep] = written(program, 0x141E_E48C0, made, [10, 17])?;
        let [width, height, depth] =
            [[flat[0], flat[1]], [flat[2], flat[3]], [deep[0], deep[1]]].map(u16::from_le_bytes);
        let step = "8bc3c1e0??8945c88d141b8995a8000000"; // shl eax, from tile to tile
        let [shift] = written(program, 0x141E_E4C49, step, [4])?;
        let [start] =
            written(program, 0x141D_BB0DB, "c786284d0000????????c7862c4d0000????????", [6])?;
        let share = "f30f5e05????????4533c9458bc1418d7101f30f101d????????0f28d3f30f5d";
        let [full, largest] = loads(program, 0x141E_95C35, share, [8, 26])?;
        (width > 0 && width == height && height == depth && full != 0.0).then_some(())?;
        let tile = 1_usize.checked_shl(shift[0].into())?;
        Some(Self { size: width.into(), tile, weight: largest.min(float(start) / full) })
    }
}

fn strip(picture: &Picture, size: usize, tile: usize) -> Option<Vec<u8>> {
    let [across, down] = picture.size;
    if across < (size - 1) * tile + size || down < size {
        return None;
    }
    let mut found = Vec::with_capacity(size.pow(3) * 3);
    for at in (0..size * size).map(|at| (at % size) * across + at / size * tile) {
        for pixel in
            picture.pixels[at * picture.channels..].chunks_exact(picture.channels).take(size)
        {
            found.extend_from_slice(&pixel[..3]);
        }
    }
    Some(found)
}

pub(crate) fn read(game: &Game, path: &str) -> Result<ColorTable, String> {
    let rules = Rules::read(&Program::open(&game.exe())?)
        .ok_or("the size or share of the colour table in the exe")?;
    let picture = png_read::read(&game.bytes(path)?)
        .ok_or(format!("{path}: no PNG picture of eight bits"))?;
    let texels =
        strip(&picture, rules.size, rules.tile).ok_or(format!("{path}: smaller than the table"))?;
    Ok(ColorTable {
        size: rules.size,
        texels: Texels::Bytes(texels),
        white_point: 0.0,
        weight: rules.weight,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_strip_goes_by_red_then_green_then_blue() {
        let pixels =
            (0..2).flat_map(|down| (0..6).flat_map(move |across| [across, down, 9, 255])).collect();
        let own = Picture { size: [6, 2], channels: 4, pixels };
        let found = strip(&own, 2, 3).unwrap();
        assert_eq!(found, [0, 0, 9, 1, 0, 9, 0, 1, 9, 1, 1, 9, 3, 0, 9, 4, 0, 9, 3, 1, 9, 4, 1, 9]);
        assert!(strip(&own, 2, 5).is_none() && strip(&own, 3, 1).is_none());
    }
}
