//! How smoke, fire and other effects of Anno 117 thin out from far away.
//!
//! PROVEN (Anno117.exe, 0x1424c67e0, called at 0x1424c669f): two shares of what is gone are added. One goes evenly over
//! the last part of a distance across the ground (0x1424c6917 to 0x1424c695d), not for `VolumeBlended`. The other goes by
//! how large the effect counts from there (0x1424c6a56). Of its alpha is left the square of the rest (0x1424c66c9), in
//! whole steps of 255 (0x1424c66f7). `AlwaysVisible` is left alone (0x1424c6683), and so is an effect with a wave
//! (0x142633f90 asks for the bit that the reader sets for `WaveParticle`, 0x14262fe72).
//!
//! `DelayFadeOut` makes it count larger (0x1424c69bb); one whose materials all are `Refractive` counts smaller
//! (0x142633a2a, 0x1424c69e3). The numbers are those that the maker of the particle manager writes (0x14259e481); that
//! nobody changes them later is INFERRED.
use crate::effect_afar::{Said, Size};
use crate::game::Game;
use crate::operands::{float, loads, written};
use crate::program::Program;
use crate::quality::Reach;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EffectAfar {
    /// Metres across the ground at which it is gone, and from which share of them on it goes.
    ends: f64,
    begins: f64,
    /// By its size it is gone from here on, and whole before that share of it.
    gone: f64,
    whole: f64,
    /// How much larger it counts with `DelayFadeOut`, and how large where it only bends what is behind it.
    delayed: f64,
    bends: f64,
}

impl EffectAfar {
    /// Err: what was not found; then none thins out.
    pub(crate) fn read(game: &Game) -> Result<Self, String> {
        let told = || "NOT FOUND, how effects of Anno 117 thin out: they do not".to_owned();
        let read = |program: &Program| {
            let made = "c786d0040000????????c786d4040000????????c786d8040000????????";
            let [share, whole, ends] =
                written(program, 0x1_4259_E481, made, [6, 16, 26])?.map(float);
            // Its switches: that it thins out, that `AlwaysVisible` and `DelayFadeOut` count, and that the size is not squared.
            let switches = "c786e8040000????????c686ec040000??";
            let (_, code) = program.located(0x1_4259_E4BA, switches)?;
            if code.get(6..10)? != [1; 4] || code.get(16)? != &0 {
                return None;
            }
            let [begins] = loads(program, 0x1_424C_691F, "c5c25935????????", [8])?;
            let [delayed, bends] =
                loads(program, 0x1_424C_69CE, "c5ca5935????????c5fa103d????????", [8, 16])?;
            let gone = share * Reach::of(game)?.now(game.which)?.objects;
            Some(Self { ends, begins, gone, whole, delayed, bends })
        };
        Program::open(&game.exe()).and_then(|own| read(&own).ok_or_else(told))
    }

    /// How much is left of its alpha. *away*: from it to the camera, in metres, the second one up; *angle*: that of the
    /// camera, `unit_scale::scale`; *grown*: how much larger its place makes it.
    pub fn share(&self, away: [f64; 3], angle: f64, (own, grown): (Size, f64), said: Said) -> f64 {
        if said.is_always_visible || own.has_wave {
            return 1.0;
        }
        let across = away[0].hypot(away[2]);
        let begins = self.ends * self.begins;
        let outer = if said.is_in_volume {
            0.0
        } else {
            ((across - begins) / (self.ends - begins)).clamp(0.0, 1.0)
        };
        let edge = own.edge * grown;
        let mut counts = edge * said.alpha;
        if said.is_delayed {
            counts *= self.delayed;
        }
        if own.only_bends {
            counts *= self.bends;
        }
        let far = (across.hypot(away[1]) - edge * 0.5).max(1.0);
        let whole = self.gone * self.whole;
        let by_size = ((far * angle / counts - whole) / (self.gone - whole)).clamp(0.0, 1.0);
        let left = 1.0 - (outer + by_size).min(1.0);
        (left * left * 255.0).floor() / 255.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Which;

    /// By its size one of a metre is whole up to 50 and gone from 100 on.
    const RULE: EffectAfar =
        EffectAfar { ends: 200.0, begins: 0.5, gone: 100.0, whole: 0.5, delayed: 3.0, bends: 0.5 };
    const ONE: Size = Size { edge: 1.0, only_bends: false, has_wave: false };

    fn at(far: f64, own: Size, said: Said) -> f64 {
        RULE.share([0.0, 0.0, far], 1.0, (own, 1.0), Said { alpha: 1.0, ..said })
    }

    #[test]
    fn it_goes_by_its_size_and_across_the_ground() {
        let quarter = (0.25_f64 * 255.0).floor() / 255.0;
        assert_eq!(
            [10.0, 50.5, 75.5, 100.5].map(|far| at(far, ONE, Said::default())),
            [1.0, 1.0, quarter, 0.0]
        );
        // A large one goes only by the distance across the ground.
        let large = Size { edge: 100.0, ..ONE };
        assert_eq!(
            [100.0, 150.0, 200.0].map(|far| at(far, large, Said::default())),
            [1.0, quarter, 0.0]
        );
        assert_eq!(at(500.0, large, Said { is_in_volume: true, ..Said::default() }), 1.0);
        // From above it is as far, but not across the ground.
        assert_eq!(
            RULE.share(
                [0.0, 500.0, 0.0],
                1.0,
                (large, 1.0),
                Said { alpha: 1.0, ..Said::default() }
            ),
            1.0
        );
    }

    #[test]
    fn a_faint_one_goes_sooner() {
        let faint = Said { alpha: 0.5, ..Said::default() };
        assert_eq!(RULE.share([0.0, 0.0, 50.5], 1.0, (ONE, 1.0), faint), 0.0);
    }

    #[test]
    fn what_its_entry_and_its_materials_say_counts() {
        assert_eq!(at(500.0, ONE, Said { is_always_visible: true, ..Said::default() }), 1.0);
        assert_eq!(at(500.0, Size { has_wave: true, ..ONE }, Said::default()), 1.0);
        assert_eq!(at(99.0, ONE, Said { is_delayed: true, ..Said::default() }), 1.0);
        assert_eq!(at(60.0, Size { only_bends: true, ..ONE }, Said::default()), 0.0);
    }

    #[test]
    #[ignore = "reads the installed games of ANNO_GAMES"]
    fn its_numbers_are_there() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            if game.which != Which::Anno117 {
                continue;
            }
            let own = EffectAfar::read(&game).unwrap();
            println!("{own:?}");
            assert!((0.0..1.0).contains(&own.begins) && (0.0..1.0).contains(&own.whole));
            assert!(own.ends > 1.0 && own.gone > 1.0 && own.delayed > 1.0 && own.bends < 1.0);
        }
    }
}
