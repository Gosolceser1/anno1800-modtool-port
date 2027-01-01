//! Anno 117 smooths its edges over several pictures at the lowest level of Anti-Aliasing: what of that stands in its
//! exe and in its files. The passes themselves are the shipped smaa.fx (anno_render::over_time); they are listed in
//! docs/anno117/engine/rendering/ANNO117-TAA.md.
use crate::game::{Game, Which};
use crate::operands::{float, pointed, written};
use crate::program::Program;
use crate::quality;

/// Takes the counter of the pictures, and by its last bit one of two shifts (0x14252df4c).
const SHIFTS: (u64, &str) = (0x1_4252_DF4C, "8b8238030000488d0d????????83e001");
/// The numbers that the effect is built with; behind each its name is pushed (0x142648d60).
const NUMBER: &str = "c74567????????4c8d4567";
const NUMBERS: [(&str, u64); 5] = [
    ("MAX_LIVESEARCHDIST", 0x1_4264_8DA1),
    ("MAX_BAKEDSEARCHDIST", 0x1_4264_8DBC),
    ("NUM_BAKEDPATTERNS", 0x1_4264_8DD7),
    ("NUM_BAKEDEDGETYPES", 0x1_4264_8DF2),
    ("NUM_BAKEDSUBSAMPLES", 0x1_4264_8E1D),
];
/// How much of a pixel lies on each side of an edge, for both shifts (0x142648f9f).
const AREAS: &str = "data/base/graphics/engine/smaa/areas2x.dds";

#[derive(Clone, Debug, PartialEq)]
pub struct TimeRules {
    /// How far every other picture is shifted, in pixels: to the right and up.
    pub shifts: [[f64; 2]; 2],
    /// By their names in the effect.
    pub numbers: Vec<(&'static str, i32)>,
    /// A shipped picture.
    pub areas: Vec<u8>,
    /// How bright white is (`color_table_117`).
    pub white_point: f64,
}

impl TimeRules {
    /// Whether the user has chosen that level in the game's own settings.
    pub fn is_chosen(which: Which) -> bool {
        which == Which::Anno117 && quality::level(which, "AA") == Some(0)
    }

    /// Err: what was NOT FOUND.
    pub fn read(game: &Game) -> Result<Self, String> {
        let program = Program::open(&game.exe()).map_err(|_| "Anno117.exe")?;
        let missing = |what: &str| format!("{what} of the edges over several pictures");
        let (at, code) =
            program.located(SHIFTS.0, SHIFTS.1).ok_or_else(|| missing("the shifts"))?;
        let four: [u8; 16] =
            pointed(&program, at, &code, 13, 13).ok_or_else(|| missing("the shifts"))?;
        let one = |at: usize| float([four[at], four[at + 1], four[at + 2], four[at + 3]]);
        let shifts = [[one(0), one(4)], [one(8), one(12)]];
        let number = |(name, at): (&'static str, u64)| {
            let [own] = written(&program, at, NUMBER, [3]).ok_or_else(|| missing(name))?;
            Ok::<_, String>((name, i32::from_le_bytes(own)))
        };
        let numbers = NUMBERS.into_iter().map(number).collect::<Result<_, _>>()?;
        let white_point =
            crate::color_table_117::white_point(game).ok_or_else(|| missing("the white point"))?;
        Ok(Self { shifts, numbers, areas: game.bytes(AREAS)?, white_point })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `ANNO_GAMES`: folders with a game, `;` between them.
    #[test]
    #[ignore = "needs the games"]
    fn the_rules_are_found() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            if game.which == Which::Anno117 {
                let own = TimeRules::read(&game).unwrap();
                assert_eq!(own.shifts, [[-0.25, 0.25], [0.25, -0.25]]);
                assert_eq!(
                    own.numbers.iter().map(|own| own.1).collect::<Vec<_>>(),
                    [8, 8, 4, 4, 2]
                );
                assert!(!own.areas.is_empty() && own.white_point > 0.0);
            }
        }
    }
}
