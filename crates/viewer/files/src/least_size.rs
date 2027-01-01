//! When a game leaves out a part that is too small on the screen: part by part of an object, by the distance of the
//! whole object. Anno 1800: 0x141cbf770. Anno 117: 0x1424ca3e0, which asks 0x142326ea0.
//!
//! The size of the picture is not in the rule. What just passes fades in.
use crate::game::{Game, Which};
use crate::program::Program;
use crate::quality::Reach;

/// The instructions of one game that load the numbers, each up to the end of the way to its number.
struct Places {
    over: (u64, &'static str),
    away: (u64, &'static str),
    whole: (u64, &'static str),
    /// `test [..], bit`: with it in its RenderPropertyFlags a file loses no part.
    excused: (u64, &'static str),
}

const ANNO_1800: Places = Places {
    over: (0x1_41CB_F866, "f3 0f 10 35 ?? ?? ?? ??"),
    away: (0x1_41CB_F857, "f3 0f 59 05 ?? ?? ?? ??"),
    whole: (0x1_41CB_F8A2, "f3 44 0f 10 05 ?? ?? ?? ??"),
    excused: (0x1_41CB_F7B3, "f7 47 38 ?? ?? ?? ??"),
};

const ANNO_117: Places = Places {
    over: (0x1_424C_A57F, "c5 fa 10 05 ?? ?? ?? ??"),
    away: (0x1_424C_A577, "c5 fa 59 0d ?? ?? ?? ??"),
    whole: (0x1_4232_6F0D, "c5 fa 59 15 ?? ?? ?? ??"),
    excused: (0x1_424C_A4E6, "41 f7 46 44 ?? ?? ?? ??"),
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LeastSize {
    over: f64,
    away: f64,
    /// So many times the least size is seen fully.
    whole: f64,
    /// `MinimumObjectSizeInPixels` of the ViewDistance that was chosen.
    least: f64,
    excused: u32,
}

impl LeastSize {
    pub fn read(game: &Game) -> Result<Self, String> {
        let places = match game.which {
            Which::Anno1800 => &ANNO_1800,
            Which::Anno117 => &ANNO_117,
        };
        let not_found = || "NOT FOUND, when small parts are left out: all are drawn".to_owned();
        let least = Reach::of(game).and_then(|own| Some(own.now(game.which)?.smallest));
        let program = Program::open(&game.exe())?;
        Self::of(&program, places, least.ok_or_else(not_found)?).ok_or_else(not_found)
    }

    fn of(program: &Program, places: &Places, least: f64) -> Option<Self> {
        let last = |(at, form): (u64, &str)| {
            let (at, code) = program.located(at, form)?;
            let word: [u8; 4] = code[code.len() - 4..].try_into().ok()?;
            Some((at + code.len() as u64, word))
        };
        let number = |place| {
            let (end, way) = last(place)?;
            let at = end.checked_add_signed(i32::from_le_bytes(way).into())?;
            Some(f64::from(f32::from_le_bytes(program.exactly(at)?)))
        };
        Some(Self {
            over: number(places.over)?,
            away: number(places.away)?,
            whole: number(places.whole)?,
            least,
            excused: u32::from_le_bytes(last(places.excused)?.1),
        })
    }

    /// Whether a file with those `RenderPropertyFlags` loses parts at all.
    pub fn holds(&self, flags: u32) -> bool {
        flags & self.excused == 0
    }

    /// How much is seen of a part, 0: it is left out. *size*: its largest edge as it is drawn; *far*: how far away its
    /// object is, squared, with the factor of the camera.
    pub fn seen(&self, size: f64, far: f64) -> f64 {
        let on_screen = size * self.over / (far.max(0.0).sqrt() * self.away);
        // Right at the camera it is no number or endless: seen.
        if on_screen < self.least {
            return 0.0;
        }
        let room = self.least * (self.whole - 1.0);
        ((on_screen - self.least) / room).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULE: LeastSize =
        LeastSize { over: 100.0, away: 2.0, whole: 1.5, least: 10.0, excused: 4 };

    #[test]
    fn what_is_small_goes_and_what_just_passes_fades() {
        // One metre covers 50 / distance.
        assert_eq!([4.0, 5.0, 6.0].map(|far| RULE.seen(1.0, far * far)), [0.5, 0.0, 0.0]);
        assert_eq!([1.0, 3.0].map(|far| RULE.seen(1.0, far * far)), [1.0, 1.0]);
        assert_eq!(RULE.seen(2.0, 36.0), 1.0);
        assert_eq!(RULE.seen(1.0, 0.0), 1.0);
        assert_eq!(RULE.seen(f64::INFINITY, 1e9), 1.0);
    }

    #[test]
    fn a_file_can_excuse_its_parts() {
        assert!(RULE.holds(3) && !RULE.holds(5));
    }
}
