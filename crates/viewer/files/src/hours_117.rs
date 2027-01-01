//! The numbers by which Anno 117 goes from one hour to another (`hours`).
use crate::clock::Clock;
use crate::game::Game;
use crate::hours::Rule;
use crate::operands::loads;
use crate::program::Program;

/// PROVEN: 100 from the begin of a step to its end (0x14348cb13, 0x14348cb27), in thousandths of a second: the clock it is
/// compared with is the seconds of the computer's counter times 1000 (0x142fb5017 in 0x142fb4fd0, confirmed 2026-12-28).
const THOUSANDTHS: f64 = 1000.0;

/// Err: what was not found in the exe or in the asset of the *clock*.
pub fn read(game: &Game, clock: &Clock) -> Result<Rule, String> {
    let program = Program::open(&game.exe())?;
    let find = || {
        let far = "c5fa1005????????c5f828fec5c8543d????????33f6";
        let [most] = loads(&program, 0x14348BDB9, far, [8])?;
        let light = "c5f82f05????????c5fa104c24340f97c0c5f82f0d????????765984c07455";
        let [bright, again] = loads(&program, 0x14348BE5F, light, [8, 25])?;
        let (_, step) = program.located(0x14348CB0C, "488b99980000004883c3??c5f828ca498bce")?;
        let step = Some(step[10]).filter(|own| *own > 0 && bright == again)?;
        Some(Rule { most, bright, step: f64::from(step) / THOUSANDTHS, often: clock.often? })
    };
    find().ok_or_else(|| "how the hour glides in the exe and in the asset of the clock".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs the installed game: ANNO_117"]
    fn the_game_says_how_an_hour_glides() {
        let game = Game::open(std::env::var("ANNO_117").unwrap().as_ref()).unwrap();
        let mut clock = crate::clock::tests::clock();
        clock.often = Some(4.0);
        let own = read(&game, &clock).unwrap();
        assert_eq!((own.most, own.step, own.often), (12.0, 0.1, 4.0));
        assert!((own.bright - 0.2).abs() < 1e-6);
    }
}
