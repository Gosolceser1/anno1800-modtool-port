//! The noise that the ghost shaders of both games read (ghost.fx: a building that is planned, built, or taken away). No
//! material names these pictures but the program, in the function that loads what all shaders share: 0x141e66650 in Anno
//! 1800, 0x1425634e0 in Anno 117.
use crate::burnt_1800::{Levels, cube};
use crate::game::{Game, Which};
use crate::operands::place;
use crate::program::Program;
use crate::wind_pictures::WindPictures;

#[derive(Clone, Debug)]
pub struct GhostNoise {
    /// cNoiseTex, "Small and simple pixel noise", a shipped .dds file.
    pub small: Vec<u8>,
    /// cNoiseTex2, "Different noise patterns in the channels", the same.
    pub many: Vec<u8>,
    /// cNoiseTex3D.
    pub cube: Levels,
}

/// Where a path is taken, and how far into that code its distance ends.
type Taken = (u64, &'static str, usize);

/// noise_tex_3_16 and noise_3d.
const TAKEN_1800: [Taken; 2] = [
    (0x1_41E6_672B, "488d15???????? 488d4de0 e8", 7),
    (0x1_41E6_6807, "488d15????????488d4d20e8????????9048c745b8", 7),
];
const TAKEN_117: [Taken; 2] = [
    (0x1_4256_3613, "41b832000000488d15????????488d4d2fe8", 13),
    (0x1_4256_38DD, "41b82c000000488d15????????488d4d2fe8", 13),
];

impl GhostNoise {
    /// Err: what was NOT FOUND.
    pub fn read(game: &Game) -> Result<Self, String> {
        let program = Program::open(&game.exe())?;
        let file = |(address, code, end): Taken| {
            let path = program
                .located(address, code)
                .and_then(|(at, code)| program.wide_text(place(at, &code, end, end)?))
                .ok_or("the path of a noise picture in the exe")?;
            game.bytes(&game.pick(&path).ok_or(path)?)
        };
        let [small, deep] = match game.which {
            Which::Anno1800 => TAKEN_1800,
            Which::Anno117 => TAKEN_117,
        };
        let cube = cube(&file(deep)?).ok_or("the form of noise_3d.dds")?;
        Ok(Self { small: file(small)?, many: WindPictures::read(game)?.noise, cube })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs the installed games: ANNO_1800, ANNO_117"]
    fn both_games_name_their_noise() {
        for name in ["ANNO_1800", "ANNO_117"] {
            let game = Game::open(std::env::var_os(name).unwrap().as_ref()).unwrap();
            let own = GhostNoise::read(&game).unwrap();
            assert_eq!((own.cube.side, own.cube.levels.len()), (64, 7), "{name}");
            assert!(own.small.starts_with(b"DDS ") && own.many.starts_with(b"DDS "), "{name}");
        }
    }
}
