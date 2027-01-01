//! How fast a game lets its time run: slow, normal, fast and fastest, as factors of real time. Each
//! game by its own exe and assets.xml; read again in both exes on 2026-12-28 (job 102).
//!
//! Both main loops work out in each pass, in ms (0x1400e4cb5 in Anno 1800, 0x14046a05f in 117):
//!   game time = whole part of (real time since the last pass * factor * second factor),
//! the second one being 1 from the start in Anno 1800 (0x140723eba); what else writes it, and that
//! of Anno 117, was not read. A step of the game is 100 ms of that time (0x14072470a, 0x142fb59c3).
//!
//! - Anno 1800: 0x1407579b0 sets the factor when a speed is picked. It loads normal, fast and
//!   fastest from the exe, and slow from a place that the clock fills at its start (0x140723f74)
//!   with `GameSpeedFeature/SlowdownSpeed`. Each is kept between the two limits that it loads.
//!   Found again by the bytes below.
//! - Anno 117: 0x142e2e470 sets it, normal from `GameSpeedFeature/NormalGameSpeedFactor` (+0x7C,
//!   filled by 0x1429406e0, which also reads `FastGameSpeedFactor` and `FastestGameSpeedFactor`).
//!   It has no slow one. How it takes the other two is in a part of the exe that is not read: that
//!   they are the factors of fast and fastest is what their names say.
use crate::catalogue::sources;
use crate::game::{Game, Which};
use crate::inherited::{Assets, defaults};
use crate::modules::Part;
use crate::operands::{float, loads, place, pointed};
use crate::program::Program;

/// The factors by which the game's time runs faster than ours.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Speeds {
    /// None: the game has no such speed.
    pub slow: Option<f64>,
    pub normal: f64,
    pub fast: f64,
    pub fastest: f64,
}

/// Loads normal, the least and the most, before the function looks at which speed was picked.
const NORMAL: (u64, &str) = (
    0x1_4075_7A20,
    "f30f1005????????f30f1015????????0f2fd0488b3d????????f30f100d????????76050f28c2eb080f2fc1",
);
/// Counts the speed down: 1 and 2 go on and pause, 3 is fast, 4 fastest, 5 slow.
const PICKS: (u64, &str) = (
    0x1_4075_7A77,
    "83eb010f84????????83eb010f84????????83eb010f84????????83eb0174??83fb010f85????????f30f1005",
);
/// Behind the jumps to fast and to fastest in it.
const TO_FAST: usize = 27;
const TO_FASTEST: usize = 32;
/// The instruction that loads a number into xmm0; its distance ends at 8.
const LOAD: [u8; 4] = [0xf3, 0x0f, 0x10, 0x05];

/// The number that the instruction at *at* loads.
fn loaded(program: &Program, at: u64) -> Option<f64> {
    let code = program.exactly::<8>(at).filter(|own| own.starts_with(&LOAD))?;
    pointed(program, at, &code, 8, 8).map(float)
}

/// Normal, fast, fastest, and the two limits of Anno 1800.
fn of_1800(program: &Program) -> Option<([f64; 3], [f64; 2])> {
    let [normal, least, most] = loads(program, NORMAL.0, NORMAL.1, [8, 16, 34])?;
    let (at, code) = program.located(PICKS.0, PICKS.1)?;
    let fast = loaded(program, place(at, &code, TO_FAST, TO_FAST)?)?;
    let away = i8::from_le_bytes([*code.get(TO_FASTEST - 1)?]);
    let fastest = (at + TO_FASTEST as u64).checked_add_signed(away.into())?;
    Some(([normal, fast, loaded(program, fastest)?], [least, most]))
}

impl Speeds {
    /// Err: what of the game was not found.
    pub fn read(game: &Game) -> Result<Self, String> {
        let from = sources(game.which);
        let text = game.bytes(from.assets)?;
        let fails = |path: &str| format!("{path}: not readable");
        let mut assets =
            Assets::read(&text, b"<GameSpeedFeature>").ok_or_else(|| fails(from.assets))?;
        let all = defaults(game).ok_or_else(|| fails(from.properties))?;
        let part = Part::new("gamespeedfeature", game, &all)?;
        let lines = assets.with_tag();
        let own = lines.first().and_then(|line| part.of(&mut assets, line));
        let own = own.ok_or("the speeds of the game: NOT FOUND in its assets")?;
        let said = |tag: &str| {
            let own = own.number(tag).filter(|own| *own > 0.0);
            own.ok_or_else(|| format!("the speeds of the game: {tag} NOT FOUND"))
        };
        match game.which {
            Which::Anno1800 => {
                let program = Program::open(&game.exe())?;
                let found = of_1800(&program).filter(|own| own.1[0] <= own.1[1]);
                let (speeds, [least, most]) =
                    found.ok_or("the speeds of the game: NOT FOUND in its exe")?;
                let [normal, fast, fastest] = speeds.map(|own| own.clamp(least, most));
                let slow = Some(said("slowdownspeed")?.clamp(least, most));
                Ok(Self { slow, normal, fast, fastest })
            }
            Which::Anno117 => Ok(Self {
                slow: None,
                normal: said("normalgamespeedfactor")?,
                fast: said("fastgamespeedfactor")?,
                fastest: said("fastestgamespeedfactor")?,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs the games: ANNO_GAMES"]
    fn both_games_have_their_speeds() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(std::path::Path::new(folder)).unwrap();
            let clock = std::time::Instant::now();
            let own = Speeds::read(&game).unwrap();
            println!("{:?} {own:?} in {:.2} s", game.which, clock.elapsed().as_secs_f64());
            assert_eq!([own.normal, own.fast, own.fastest], [1.0, 2.0, 5.0]);
            assert_eq!(own.slow, (game.which == Which::Anno1800).then_some(0.5));
        }
    }
}
