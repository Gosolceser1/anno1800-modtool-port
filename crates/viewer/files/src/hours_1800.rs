//! The numbers by which Anno 1800 goes from one hour to another (`hours`).
use crate::game::Game;
use crate::hours::Rule;
use crate::operands::loads;
use crate::program::Program;

/// PROVEN: 100 from one step to the next (0x14099c0e8, 0x14099c11f), in thousandths of a second: the clock is the seconds of
/// the computer's counter times 1000 (0x1407240be in 0x140724080, confirmed 2026-12-28). So is the length of the day in the
/// assets, which 0x14f466170 divides by the same 100 to have what a step of the running day adds.
const THOUSANDTHS: f64 = 1000.0;

/// Err: what was not found in the exe.
pub fn read(game: &Game) -> Result<Rule, String> {
    let program = Program::open(&game.exe())?;
    let find = || {
        let far = "f30f1005????????0f28fe410f54fb0f2ff87713";
        let [most] = loads(&program, 0x14F4648F9, far, [8])?;
        let light = "f30f100d????????f30f104424300f2fc17656f30f104424380f2fc1764b";
        let [bright] = loads(&program, 0x14F464988, light, [8])?;
        let (_, step) = program.located(0x14099C11B, "4983c0??498d40??0f28ce488bcb")?;
        let step = Some(step[3]).filter(|own| *own == step[7] && *own > 0)?;
        Some(Rule { most, bright, step: f64::from(step) / THOUSANDTHS, often: 1.0 })
    };
    find().ok_or_else(|| "how the hour glides in the exe".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs the installed game: ANNO_1800"]
    fn the_game_says_how_an_hour_glides() {
        let game = Game::open(std::env::var("ANNO_1800").unwrap().as_ref()).unwrap();
        let own = read(&game).unwrap();
        assert_eq!((own.most, own.step), (12.0, 0.1));
        assert!((own.bright - 0.2).abs() < 1e-6);
    }
}
