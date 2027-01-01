//! How large an effect counts when a game leaves out what is too small on the screen (`least_size`): twice its largest
//! half size, with an allowance for its largest particle. Anno 1800: 0x141cb6e90. Anno 117: 0x14ab87830.
use crate::game::{Game, Which};
use crate::program::Program;
use crate::rdp::Rdp;

/// The two instructions of each game that multiply `MaxScale`; each ends with the way to its number.
const ANNO_1800: [(u64, &str); 2] = [
    (0x1_41CB_6EAF, "f3 0f 59 0d ?? ?? ?? ?? 8b 42 28"),
    (0x1_41CB_6EC4, "f3 0f 59 0d ?? ?? ?? ?? 89 44 24 28"),
];
const ANNO_117: [(u64, &str); 2] = [
    (0x1_4AB8_784B, "c5 fa 59 0d ?? ?? ?? ?? c5 f2 59 15"),
    (0x1_4AB8_7853, "c5 f2 59 15 ?? ?? ?? ?? c5 fb 10 58 24"),
];
/// Where in such an instruction the way to its number is, and where the way begins.
const WAY: std::ops::Range<usize> = 4..8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EffectSize {
    /// So much of the largest particle counts on each side.
    allowance: f64,
}

impl EffectSize {
    pub fn read(game: &Game) -> Result<Self, String> {
        let places = match game.which {
            Which::Anno1800 => &ANNO_1800,
            Which::Anno117 => &ANNO_117,
        };
        let program = Program::open(&game.exe())?;
        let number = |&(at, form): &(u64, &str)| {
            let (at, code) = program.located(at, form)?;
            let way = i32::from_le_bytes(code.get(WAY)?.try_into().ok()?);
            let at = (at + WAY.end as u64).checked_add_signed(way.into())?;
            Some(f64::from(f32::from_le_bytes(program.exactly(at)?)))
        };
        let numbers: Option<Vec<f64>> = places.iter().map(number).collect();
        let numbers = numbers.ok_or("NOT FOUND, how large an effect counts: all are drawn")?;
        Ok(Self { allowance: numbers.iter().product() })
    }

    /// Its full edge before its place makes it larger.
    pub fn of(&self, effect: &Rdp) -> f64 {
        let half = effect.extents.iter().copied().fold(0.0, f64::max);
        2.0 * (half + effect.max_scale * self.allowance)
    }
}
