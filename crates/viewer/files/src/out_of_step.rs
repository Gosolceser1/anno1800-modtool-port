//! How far into it an effect begins that goes round and round, so that two beside each other are not in step. PROVEN, each
//! game on its own: where the seconds of an effect become a share of it, the rest of its place in the memory, divided by
//! a number, is added as a share (Anno1800.exe 0x141cb48f0, Anno117.exe 0x1424c4f10). The viewer has no such places and
//! takes a number of its own for each.
use crate::game::{Game, Which};
use crate::operands::loads;
use crate::program::Program;

/// `and ecx, 0FFFh`, a division by multiplying, `imul eax, eax, ??`, `sub ecx, eax`, `mulss xmm0, [??]`.
const OF_1800: (u64, &str) = (
    0x1_41CB_495F,
    "81e1ff0f0000b8????????f7e10f57c08bc12bc2d1e803c2c1e8056bc0??2bc88bc1f3480f2ac0f30f5905????????",
);
const OF_117: (u64, &str) = (
    0x1_424C_4FA8,
    "81e1ff0f0000b8????????f7e18bc12bc2d1e803c2c1e8056bc0??c5f857c02bc88bc1c4e1fa2ac0c5fa5905????????",
);

/// Into so many parts the length is divided.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OutOfStep(usize);

impl OutOfStep {
    pub fn read(game: &Game) -> Result<Self, String> {
        let program = Program::open(&game.exe())?;
        let ((address, code), many, share) = match game.which {
            Which::Anno1800 => (OF_1800, 29, 47),
            Which::Anno117 => (OF_117, 26, 48),
        };
        let found = || {
            let (_, own) = program.located(address, code)?;
            let many = usize::from(*own.get(many)?);
            let [share] = loads(&program, address, code, [share])?;
            // What it is divided by, and the share of one part, belong together.
            ((share * many as f64 - 1.0).abs() < 1e-6).then_some(Self(many))
        };
        found().ok_or_else(|| "NOT FOUND: how looped effects start out of step, in the exe".into())
    }

    /// The share of its length at which the one with that number begins.
    pub fn share(self, number: usize) -> f64 {
        (number % self.0) as f64 / self.0 as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_goes_round() {
        assert_eq!([0, 3, 4, 9].map(|own| OutOfStep(4).share(own)), [0.0, 0.75, 0.0, 0.25]);
    }

    #[test]
    #[ignore = "reads the installed games"]
    fn both_games_say_into_how_many_parts() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(std::path::Path::new(folder)).unwrap();
            assert_eq!(OutOfStep::read(&game), Ok(OutOfStep(37)), "{folder}");
        }
    }
}
