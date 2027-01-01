//! Which of the files `_0`, `_1`, `_2` of a texture the level of Texture opens.
//!
//! PROVEN (Anno1800.exe): 0x141c359bc turns the level into the first size to try (+0x180: 0 at the
//! best, 2 at the lowest), and 0x141ec1750 goes from there to the finer ones until one is shipped.
//! That holds for every picture from a file (0x141ec0ee0 asks for no kind), those of effects too.
//! Anno 117 ships one file with all sizes: `fewer_sizes_117`.
use std::path::PathBuf;
use std::sync::Mutex;

use crate::game::{Game, Which};
use crate::operands::written;
use crate::program::Program;
use crate::quality;

/// `mov dword ptr [rbx+180h], number` of the levels 0, 1 and 2, with what follows each.
const FIRST: [(u64, &str); 3] = [
    (0x1_41C3_59EB, "c78380010000????????398380010000"),
    (0x1_41C3_59DF, "c78380010000????????eb0a"),
    (0x1_41C3_59D3, "c78380010000????????eb16"),
];

/// The number that was read last, for which exe and level: each effect asks for it.
static KNOWN: Mutex<Option<((PathBuf, usize), u32)>> = Mutex::new(None);

/// The first size to try; 0 is the whole one. That also when nobody chose a level.
pub fn first(game: &Game) -> u32 {
    let Some(level) =
        quality::level(game.which, "Texture").filter(|_| game.which == Which::Anno1800)
    else {
        return 0;
    };
    let own = (game.exe(), level.min(FIRST.len() - 1));
    let mut known = KNOWN.lock().unwrap_or_else(|own| own.into_inner());
    if let Some((_, found)) = known.as_ref().filter(|known| known.0 == own) {
        return *found;
    }
    let (at, code) = FIRST[own.1];
    let program = Program::open(&own.0).ok();
    let found = program.and_then(|own| written(&own, at, code, [6]));
    let found = found.map_or(0, |[own]| u32::from_le_bytes(own));
    *known = Some((own, found));
    found
}

/// The file that is opened instead of the whole texture *name*, with *first* of the function above.
pub fn file(name: &str, first: u32, is_there: impl Fn(&str) -> bool) -> String {
    let Some(stem) = name.strip_suffix("_0.dds") else { return name.to_owned() };
    let mut all = (1..=first).rev().map(|size| format!("{stem}_{size}.dds"));
    all.find(|own| is_there(own)).unwrap_or_else(|| name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_size_that_is_not_shipped_gives_the_next_finer_one() {
        let there = |own: &str| ["a_0.dds", "a_1.dds", "b_0.dds"].contains(&own);
        assert_eq!(
            ["a_0.dds", "b_0.dds", "c.dds"].map(|own| file(own, 2, there)),
            ["a_1.dds", "b_0.dds", "c.dds"]
        );
        assert_eq!(file("a_0.dds", 0, there), "a_0.dds");
    }

    #[test]
    #[ignore = "needs the games"]
    fn the_levels_of_the_games() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let own = [0, 1, 2].map(|level| {
                quality::takes(game.which, vec![("Texture".into(), level)]);
                first(&game)
            });
            quality::takes(game.which, Vec::new());
            assert_eq!(own, if game.which == Which::Anno1800 { [2, 1, 0] } else { [0; 3] });
        }
    }
}
