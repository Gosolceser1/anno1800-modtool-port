//! How smoke, fire and other effects of Anno 1800 thin out from far away.
//!
//! PROVEN (Anno1800.exe, 0x141cb5ade to 0x141cb5d13): it goes by the distance to the camera less half the size of the
//! effect. Where it begins and where it is gone lies between two numbers for a small one and two shares of
//! `ObjectViewDistance` for a large one (0x141cb5bdc to 0x141cb5c93). Of its alpha is left the square of the rest
//! (0x141cb5cf8), in whole steps of 255 (0x141cb5d07). `DelayFadeOut` makes it count twice as large (0x141cb5ba0).
//!
//! Left alone are `AlwaysVisible` (0x141cb5aeb), all effects of a file with a bit of `RenderPropertyFlags`
//! (0x141cb5ade), and one with a `WaveParticle` (0x141edec70). The game asks for the last only while its sea is there:
//! here it always is.
use crate::effect_afar::{Said, Size};
use crate::game::Game;
use crate::operands::{loads, written};
use crate::program::Program;
use crate::quality::Reach;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EffectAfar {
    /// A size of that counts as small, and no effect is nearer than that.
    one: f64,
    /// So much more is a large one.
    room: f64,
    /// Where a small one begins to go and where it is gone, in metres.
    small: [f64; 2],
    /// The same for a large one.
    large: [f64; 2],
    /// Such a part of the way changes nothing yet.
    nothing: f64,
    excused: u32,
}

impl EffectAfar {
    /// Err: what was not found; then none thins out.
    pub(crate) fn read(game: &Game) -> Result<Self, String> {
        let told = || "NOT FOUND, how effects of Anno 1800 thin out: they do not".to_owned();
        let read = |program: &Program| {
            // test [state+38h], bit; jne; cmp [entry+0D8h], 0: `AlwaysVisible`.
            let test = "f74338????????0f85????????80bed800000000";
            let [excused] = written(program, 0x1_41CB_5ADE, test, [3])?;
            // `DelayFadeOut` adds the size to itself; then less one.
            let twice = "80b8d700000000740a0f28c6f30f58c60f28f0f30f103d????????";
            let [one] = loads(program, 0x1_41CB_5B97, twice, [27])?;
            let near = "f30f5e05????????f30f5c4b08f3440f108998000000f3440f5fe0f30f59db450f28d9f3440f591d????????";
            let [room, begins] = loads(program, 0x1_41CB_5BDC, near, [8, 44])?;
            let [small] = loads(program, 0x1_41CB_5C34, "f30f5905????????f3440f58d8", [8])?;
            let far = "f3440f590d????????0f28cff30f5935????????f3440f5915????????";
            let [ends, half, gone] = loads(program, 0x1_41CB_5C5A, far, [9, 20, 29])?;
            let [nothing] = loads(program, 0x1_41CB_5CCA, "440f2f05????????7642440f2ec7", [8])?;
            let reach = Reach::of(game)?.now(game.which)?.objects;
            (half == 0.5).then_some(Self {
                one,
                room,
                small: [small, gone],
                large: [begins * reach, ends * reach],
                nothing,
                excused: u32::from_le_bytes(excused),
            })
        };
        Program::open(&game.exe()).and_then(|own| read(&own).ok_or_else(told))
    }

    /// Whether effects thin out at all in a file with those `RenderPropertyFlags`.
    pub(crate) fn holds(&self, flags: u32) -> bool {
        flags & self.excused == 0
    }

    /// `effect_afar::EffectAfar::share`. *grown* is +0x1c of the state, which holds the scale of all that holds the entry
    /// (0x141cb5b92); the particles are drawn larger by the same number (0x141cb4d60 copies it to +0x78 of the node).
    pub(crate) fn share(
        &self,
        away: [f64; 3],
        angle: f64,
        (own, grown): (Size, f64),
        said: Said,
    ) -> f64 {
        if said.is_always_visible || own.has_wave {
            return 1.0;
        }
        let size = own.edge * grown * if said.is_delayed { 2.0 } else { 1.0 };
        let large = ((size - self.one) / self.room).clamp(0.0, 1.0).powi(2);
        let [begins, ends] =
            [0, 1].map(|at| self.large[at] * large + self.small[at] * (1.0 - large));
        let far = away[0].hypot(away[1]).hypot(away[2]);
        let seen = (far - size * 0.5).max(self.one) * angle;
        let gone = ((seen - begins) / (ends - begins)).clamp(0.0, 1.0);
        if gone <= self.nothing {
            return 1.0;
        }
        ((1.0 - gone).powi(2) * 255.0).floor() / 255.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULE: EffectAfar = EffectAfar {
        one: 1.0,
        room: 10.0,
        small: [20.0, 40.0],
        large: [400.0, 500.0],
        nothing: 1e-6,
        excused: 4,
    };
    const SMALL: Size = Size { edge: 1.0, only_bends: false, has_wave: false };

    fn at(far: f64, own: Size, said: Said) -> f64 {
        RULE.share([0.0, far, 0.0], 1.0, (own, 1.0), said)
    }

    #[test]
    fn a_small_one_goes_soon_and_a_large_one_late() {
        let quarter = (0.25_f64 * 255.0).floor() / 255.0;
        let small = [10.0, 20.5, 30.5, 40.5].map(|far| at(far, SMALL, Said::default()));
        assert_eq!(small, [1.0, 1.0, quarter, 0.0]);
        // It is measured from its edge.
        let large = Size { edge: 11.0, ..SMALL };
        let large = [405.5, 455.5, 505.5].map(|far| at(far, large, Said::default()));
        assert_eq!(large, [1.0, quarter, 0.0]);
    }

    /// Half as large an effect in a holder of twice its size is the same.
    #[test]
    fn what_its_place_makes_larger_counts_so() {
        let half = Size { edge: 5.5, ..SMALL };
        let own = |size, grown| RULE.share([0.0, 0.0, 355.5], 1.0, (size, grown), Said::default());
        assert_eq!([own(half, 1.0), own(half, 2.0)], [0.0, 1.0]);
        assert_eq!(own(half, 2.0), own(Size { edge: 11.0, ..SMALL }, 1.0));
    }

    #[test]
    fn the_angle_of_the_camera_counts() {
        let own = |angle| RULE.share([0.0, 0.0, 20.5], angle, (SMALL, 1.0), Said::default());
        assert_eq!([0.5, 2.0].map(own), [1.0, 0.0]);
    }

    #[test]
    fn what_its_entry_its_effect_and_its_file_say_counts() {
        let kept = Said { is_always_visible: true, ..Said::default() };
        assert_eq!(at(9000.0, SMALL, kept), 1.0);
        assert_eq!(at(9000.0, Size { has_wave: true, ..SMALL }, Said::default()), 1.0);
        // Twice as large, one of 5.5 counts as large.
        let (own, delayed) =
            (Size { edge: 5.5, ..SMALL }, Said { is_delayed: true, ..Said::default() });
        assert_eq!([Said::default(), delayed].map(|said| at(350.0, own, said)), [0.0, 1.0]);
        assert!(RULE.holds(3) && !RULE.holds(6));
    }
}
