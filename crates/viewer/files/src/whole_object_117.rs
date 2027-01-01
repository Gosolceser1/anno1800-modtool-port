//! How much of a whole object of Anno 117 is seen from far away: a building or a person, not a part of it.
//!
//! PROVEN (Anno117.exe, 0x1423506b0): it is gone beyond `ObjectViewDistance` (0x1423509c0) and when it is too small
//! (0x142350a25). Before that it fades, on the squared distance (0x1423509ca) and by its size (0x142350a2f). Each share is
//! cut to eight bits, and the smaller one counts (0x1423509f7, 0x142350a5c). The draw values have the upper four bits of
//! it (0x1424b4543).
//!
//! OPEN: 0x14252ff40 lengthens the squared distance by up to a tenth, by the place on the island: here is none.
use crate::game::{Game, Which};
use crate::program::Program;
use crate::quality::Reach;

/// The instructions that load the numbers, each up to the end of the way to its number.
const FADES_FROM: (u64, &str) = (0x1_4235_07E2, "c5 7a 10 25 ?? ?? ?? ??");
const WHOLE: (u64, &str) = (0x1_4235_07A6, "c5 7a 10 05 ?? ?? ?? ??");
const AWAY: (u64, &str) = (0x1_4235_07F3, "c5 7a 10 2d ?? ?? ?? ??");
const OVER: (u64, &str) = (0x1_4235_0804, "c5 7a 10 35 ?? ?? ?? ??");
/// The largest number of eight bits, by which a share is multiplied.
const MOST: f64 = 255.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WholeObject {
    /// It fades from this share of the squared `ObjectViewDistance` on.
    fades_from: f64,
    /// So many times the least size is seen fully.
    whole: f64,
    away: f64,
    over: f64,
    /// `MinimumObjectSizeInPixels`.
    least: f64,
    /// `ObjectViewDistance`, squared.
    ends: f64,
}

impl WholeObject {
    /// None: Anno 1800.
    pub fn read(game: &Game) -> Option<Result<Self, String>> {
        if game.which != Which::Anno117 {
            return None;
        }
        let reach = Reach::of(game).and_then(|own| own.now(game.which).cloned());
        let told =
            || "NOT FOUND, how a whole object of Anno 117 fades: it is there at once".to_owned();
        let read = |program: &Program| {
            let reach = reach.as_ref()?;
            let number = |(at, form): (u64, &str)| {
                let (at, code) = program.located(at, form)?;
                let end = at + code.len() as u64;
                let way: [u8; 4] = code[code.len() - 4..].try_into().ok()?;
                let at = end.checked_add_signed(i32::from_le_bytes(way).into())?;
                Some(f64::from(f32::from_le_bytes(program.exactly(at)?)))
            };
            Some(Self {
                fades_from: number(FADES_FROM)?,
                whole: number(WHOLE)?,
                away: number(AWAY)?,
                over: number(OVER)?,
                least: reach.smallest,
                ends: reach.objects * reach.objects,
            })
        };
        Some(Program::open(&game.exe()).and_then(|own| read(&own).ok_or_else(told)))
    }

    /// Its alpha of eight bits, 0: it is not drawn. *size*: how large it counts; *far*: how far away it is, squared,
    /// with the factor of the camera.
    pub fn seen(&self, size: f64, far: f64) -> u8 {
        let share = |own: f64| (own.clamp(0.0, 1.0) * MOST) as u8;
        if far > self.ends {
            return 0;
        }
        let from = self.ends * self.fades_from;
        let by_distance =
            if far > from { share((far - self.ends) / (from - self.ends)) } else { u8::MAX };
        let on_screen = size / (far.max(0.0).sqrt() * self.away) * self.over;
        if self.least > on_screen {
            return 0;
        }
        let whole = self.least * self.whole;
        // Right at the camera it is no number: seen.
        let by_size = if whole > on_screen {
            share((on_screen - self.least) / (whole - self.least))
        } else {
            u8::MAX
        };
        by_distance.min(by_size)
    }
}

/// How much of it the draw values keep of that *alpha*, in sixteen steps.
pub fn kept(alpha: u8) -> f32 {
    f32::from(alpha >> 4) / 15.0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One metre covers 100 / distance; it ends 100 metres away.
    const RULE: WholeObject = WholeObject {
        fades_from: 0.8,
        whole: 1.25,
        away: 1.0,
        over: 100.0,
        least: 2.0,
        ends: 10_000.0,
    };

    #[test]
    fn it_fades_before_its_end() {
        let at = |far: f64| RULE.seen(f64::INFINITY, far);
        assert_eq!([0.0, 8000.0, 9000.0, 10_000.0, 10_001.0].map(at), [255, 255, 127, 0, 0]);
    }

    #[test]
    fn what_is_small_fades_and_the_smaller_share_counts() {
        // 2.5 is whole, 2 the least.
        assert_eq!([40.0, 45.0, 51.0].map(|far| RULE.seen(1.0, far * far)), [255, 113, 0]);
        assert!(RULE.seen(2.0, 9025.0) < RULE.seen(f64::INFINITY, 9025.0));
        assert_eq!(RULE.seen(1.0, 0.0), 255);
    }

    #[test]
    fn it_has_sixteen_steps() {
        assert_eq!([0, 15, 16, 255].map(kept), [0.0, 0.0, 1.0 / 15.0, 1.0]);
    }

    #[test]
    #[ignore = "reads the installed games of ANNO_GAMES"]
    fn only_anno_117_has_them() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let own = WholeObject::read(&game);
            assert_eq!(own.is_some(), game.which == Which::Anno117);
            let Some(own) = own.map(Result::unwrap) else { continue };
            println!("{own:?}");
            assert!(
                (0.0..1.0).contains(&own.fades_from) && own.whole > 1.0 && own.ends > own.least
            );
        }
    }
}
