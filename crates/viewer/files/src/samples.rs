//! How many samples a pixel has at the level of Anti-Aliasing. Both games make a list of the numbers that they can use,
//! the smallest first, and the level is a place in it (Anno1800.exe 0x141e98a68, Anno117.exe 0x14236b9f1).
//!
//! The first is one sample, which is no smoothing in Anno 1800. Anno 117 smooths over several pictures then (`taa_117`).
use std::iter::successors;

use crate::game::{Game, Which};
use crate::operands::written;
use crate::program::Program;
use crate::quality;

/// Anno 1800 asks the card for every number from none to the last (0x141d45b80).
const FROM_NONE: (u64, &str) = (0x1_41D4_5BB3, "33f68bde4c8d35");
const LAST_1800: (u64, &str) = (0x1_41D4_5CD6, "ffc383fb??0f86dffeffffb001");
/// Anno 117 takes the first and doubles it up to the last (0x14236b8b0); it asks nobody.
const FIRST_117: (u64, &str) = (0x1_4236_B8EE, "bb????????33ffc5fa6f35");
const LAST_117: (u64, &str) = (0x1_4236_B981, "03db83fb??0f8674ffffffb001");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Samples {
    counts: Vec<u32>,
    asks: bool,
    level: usize,
}

impl Samples {
    /// Ok(None): no level was chosen, or it is the one of `taa_117`.
    pub fn chosen(game: &Game) -> Result<Option<Self>, String> {
        let (name, first) = match game.which {
            Which::Anno1800 => ("Anti-Aliasing", 0),
            Which::Anno117 => ("AA", 1),
        };
        let Some(level) = quality::level(game.which, name).filter(|&own| own >= first) else {
            return Ok(None);
        };
        let counts = Program::open(&game.exe()).ok().and_then(|own| counts(&own, game.which));
        let counts = counts.ok_or("the numbers of samples in the exe")?;
        Ok(Some(Self { counts, asks: game.which == Which::Anno1800, level }))
    }

    /// So many has a pixel, on a card that *can* do that many; 1: nothing is smoothed.
    pub fn of(&self, can: impl Fn(u32) -> bool) -> u32 {
        let mut own = self.counts.iter().copied().filter(|&own| !self.asks || can(own));
        own.nth(self.level).unwrap_or(1)
    }
}

fn counts(program: &Program, which: Which) -> Option<Vec<u32>> {
    let last =
        |(place, code): (u64, &str)| Some(u32::from(written(program, place, code, [4])?[0][0]));
    match which {
        Which::Anno1800 => {
            program.located(FROM_NONE.0, FROM_NONE.1)?;
            Some((0..=last(LAST_1800)?).collect())
        }
        Which::Anno117 => {
            let [first] = written(program, FIRST_117.0, FIRST_117.1, [1])?.map(u32::from_le_bytes);
            let last = last(LAST_117)?;
            let twice = |own: &u32| own.checked_mul(2).filter(|&own| own <= last);
            Some(successors(Some(first).filter(|&own| own > 0), twice).collect())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `ANNO_GAMES`: folders with a game, `;` between them.
    #[test]
    #[ignore = "needs the games"]
    fn the_levels_of_anti_aliasing() {
        // What D3D12 answers for the usual cards.
        let can = |own: u32| [1, 2, 4, 8].contains(&own);
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let at = |level| {
                let names = ["Anti-Aliasing", "AA"].map(|own| (own.to_string(), level));
                quality::takes(game.which, names.to_vec());
                Samples::chosen(&game).unwrap().map(|own| own.of(can))
            };
            let own = [0, 1, 2, 3, 4].map(at);
            let none = if game.which == Which::Anno117 { None } else { Some(1) };
            assert_eq!(own, [none, Some(2), Some(4), Some(8), Some(1)]);
            quality::takes(game.which, Vec::new());
            assert_eq!(Samples::chosen(&game), Ok(None));
        }
    }
}
