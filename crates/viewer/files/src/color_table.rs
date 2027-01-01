//! The table that changes the colours of the finished picture, by the rules of its own game: color_table_117,
//! color_table_1800.
use crate::color_table_117;
pub use crate::color_table_117::Tables;
use crate::color_table_1800;
use crate::game::{Game, Which};

#[derive(Clone, Debug, PartialEq)]
pub enum Texels {
    Bytes(Vec<u8>),
    HalfFloats(Vec<u8>),
    /// Of several tables at once.
    Floats(Vec<u8>),
}

/// So many colours each way: red, green and blue of each, first by red, then by green, then by blue.
#[derive(Clone, Debug, PartialEq)]
pub struct ColorTable {
    pub size: usize,
    pub texels: Texels,
    /// How bright a light of 1 is, in nits. Anno 117 alone.
    pub white_point: f64,
    /// The share of the changed colour in the picture. Anno 1800 alone.
    pub weight: f64,
}

/// The table out of *all* (`Daylight::color_tables`); without a path there is none. Err: what was not found.
pub fn read(game: &Game, all: &[(String, f64)]) -> Result<Option<ColorTable>, String> {
    let all: Vec<(&str, f64)> =
        all.iter().filter(|own| !own.0.is_empty()).map(|own| (&*own.0, own.1)).collect();
    match (&all[..], game.which) {
        ([], _) => Ok(None),
        (all, Which::Anno117) => color_table_117::read(game, all).map(Some),
        ([(path, _), ..], Which::Anno1800) => color_table_1800::read(game, path).map(Some),
    }
}
