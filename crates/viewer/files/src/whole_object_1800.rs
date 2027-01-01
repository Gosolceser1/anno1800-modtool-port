//! How much of a whole object of Anno 1800 is seen from far away: a building, not a part of it.
//!
//! PROVEN (Anno1800.exe). Before anything is drawn 0x141d14520 asks each object for its squared
//! distance, still without the factor of the camera: beyond `ObjectViewDistance` it is gone
//! (0x141d14724), and from a share of that square on it fades (0x141d14730 to 0x141d14763). No file
//! is spared. Then 0x141cc1f90 asks with the factor: in the last squared metres before the same end
//! the object fades once more (0x141cc206f to 0x141cc20ad, 0x141cc2125), but not one whose file says
//! so (`LeastSize::holds`, 0x141cc1faa), and from the last of `LODDistances` on nobody has models or
//! decals (0x141cc2035, 0x141ccedc7).
use crate::game::{Game, Which};
use crate::operands::loads;
use crate::program::Program;
use crate::quality::Reach;

/// mulss xmm0, [share]; comiss xmm2, xmm0; jbe
const FADES_FROM: (u64, &str) = (0x1_41D1_4730, "f3 0f 59 05 ?? ?? ?? ?? 0f 2f d0 76 35");
/// subss xmm0, [metres]; jbe
const LAST: (u64, &str) = (0x1_41CC_206F, "f3 0f 5c 05 ?? ?? ?? ?? 76 0e");
/// The largest number of eight bits, by which a share is multiplied.
const MOST: f64 = 255.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WholeObject {
    /// It fades from this share of the squared `ObjectViewDistance` on.
    fades_from: f64,
    /// Over so many squared metres it fades once more.
    last: f64,
    /// `ObjectViewDistance`, squared.
    ends: f64,
    /// The squared distance, with the factor of the camera, from which on there are no models.
    pub models: f64,
}

impl WholeObject {
    /// None: Anno 117.
    pub fn read(game: &Game) -> Option<Result<Self, String>> {
        if game.which != Which::Anno1800 {
            return None;
        }
        let told = || "NOT FOUND, how a whole object of Anno 1800 fades: it is there".to_owned();
        let read = |program: &Program| {
            let reach = Reach::of(game)?.now(game.which).cloned()?;
            let [fades_from] = loads(program, FADES_FROM.0, FADES_FROM.1, [8])?;
            let [last] = loads(program, LAST.0, LAST.1, [8])?;
            let (ends, models) = (reach.objects.powi(2), reach.details[4].powi(2));
            Some(Self { fades_from, last, ends, models })
        };
        Some(Program::open(&game.exe()).and_then(|own| read(&own).ok_or_else(told)))
    }

    /// Its alpha of eight bits, 0: nothing of it is drawn. *far*: how far away it is, squared;
    /// *factor*: that of the camera, squared too. *is_excused*: its file says so.
    pub fn seen(&self, far: f64, factor: f64, is_excused: bool) -> u8 {
        let share = |own: f64| own.clamp(0.0, 1.0);
        if far > self.ends {
            return 0;
        }
        let from = self.ends * self.fades_from;
        let first = match far > from {
            true => (share((far - self.ends) / (from - self.ends)) * MOST) as u8,
            false => u8::MAX,
        };
        let left = share((self.ends - far * factor) / self.last);
        let once_more = if is_excused { 1.0 } else { left };
        (f64::from(first) / MOST * once_more * MOST) as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULE: WholeObject =
        WholeObject { fades_from: 0.8, last: 1000.0, ends: 10_000.0, models: 10_000.0 };

    #[test]
    fn it_fades_before_its_end_and_faster_in_the_last_metres() {
        let at = |far: f64| RULE.seen(far, 1.0, false);
        assert_eq!([0.0, 8000.0, 9000.0, 9500.0, 10_000.0].map(at), [255, 255, 127, 31, 0]);
        assert_eq!(RULE.seen(10_001.0, 1.0, true), 0);
    }

    #[test]
    fn a_file_can_be_spared_from_the_last_metres_only() {
        assert_eq!(RULE.seen(9500.0, 1.0, true), 63);
        // A camera by which all counts as farther away.
        assert_eq!([false, true].map(|own| RULE.seen(5000.0, 2.0, own)), [0, 255]);
    }

    #[test]
    #[ignore = "reads the installed games of ANNO_GAMES"]
    fn only_anno_1800_has_them() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let own = WholeObject::read(&game);
            assert_eq!(own.is_some(), game.which == Which::Anno1800);
            let Some(own) = own.map(Result::unwrap) else { continue };
            println!("{own:?}");
            assert!((0.0..1.0).contains(&own.fades_from) && own.last > 0.0);
            assert_eq!(own.models, own.ends);
        }
    }
}
