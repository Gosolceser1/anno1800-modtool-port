//! In which order a game draws the particles of an effect whose file says `DoSort`, proven in both games.
//!
//! Each frame it gives every such particle a depth and draws the deepest first (Anno 1800: 0x141cb3ed0, sorted at
//! 0x141cf8460; Anno 117: 0x1424c4510, sorted at 0x14253c700). For that it goes in a straight line from where the
//! particle is born to where it ends, not by its real way. Left out are those of a material that adds light, bends
//! the scene, goes into the water or is a line (Anno 1800: 0x141edb754, Anno 117: 0x14262e4d1).
use crate::rdp::{Material, Rdp};

/// A particle as the sorting sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Straight {
    from: [f64; 3],
    to: [f64; 3],
    /// Shares of the run of the effect.
    start: f64,
    end: f64,
}

/// What the depth is measured by, all of it in the space of the effect.
#[derive(Clone, Copy, Debug)]
pub struct Sight {
    pub eye: [f64; 3],
    /// The way that the camera looks. The games bring it there as if it were a place, so where the effect stands
    /// counts as well: kept as shipped.
    pub ahead: [f64; 3],
    /// The way of the wind, brought there like that too.
    pub wind: [f64; 3],
    /// How far that carries a particle in a frame.
    pub carried: f64,
}

/// Whether the particles of *material* are put in order when their file asks for it.
pub fn is_sorted(material: &Material) -> bool {
    !material.additive && !material.refractive && !material.wave_particle && material.line_type == 0
}

/// The particles of *material*, in the order of the file; None: they are drawn in that order.
pub fn straight(rdp: &Rdp, material: usize) -> Option<Vec<Straight>> {
    if !rdp.sorted || !is_sorted(rdp.materials.get(material)?) {
        return None;
    }
    let frames = rdp.frame_count as f64;
    let one = |own: &crate::rdp::Particle| {
        let last = own.life - 1;
        let at = |frame: usize| rdp.ticks[own.first_tick + frame].place;
        let share = |frame: usize| (frame % rdp.frame_count) as f64 / frames;
        Straight {
            from: at(0),
            to: at(last),
            start: share(own.starts),
            end: share(own.starts + last),
        }
    };
    Some(rdp.particles.iter().filter(|own| own.material == material).map(one).collect())
}

impl Straight {
    /// How deep it is when the effect is at that share of its run of so many *frames*.
    pub fn depth(&self, phase: f64, frames: f64, sight: &Sight) -> f64 {
        let long = self.end - self.start;
        let share = if self.start > self.end {
            (phase + 1.0 - self.start) % 1.0 / (long + 1.0)
        } else {
            (phase - self.start) / long
        };
        // Of one that lives a single frame both are the same place.
        let share = if share.is_nan() { 0.0 } else { share.clamp(0.0, 1.0) };
        let blown = share * share * frames * sight.carried;
        let along = |at: usize| {
            let place =
                (1.0 - share) * self.from[at] + share * self.to[at] + blown * sight.wind[at];
            (place - sight.eye[at]) * sight.ahead[at]
        };
        along(0) + along(1) + along(2)
    }
}

/// The numbers of them, the deepest first.
pub fn deepest_first(all: &[Straight], phase: f64, frames: f64, sight: &Sight) -> Vec<u32> {
    let depths: Vec<f64> = all.iter().map(|own| own.depth(phase, frames, sight)).collect();
    let mut order: Vec<u32> = (0..all.len() as u32).collect();
    order.sort_by(|&a, &b| depths[b as usize].total_cmp(&depths[a as usize]));
    order
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{Game, Which};
    use crate::rdp::Units;

    const SIGHT: Sight =
        Sight { eye: [0.0; 3], ahead: [0.0, 0.0, 1.0], wind: [0.0, 0.0, 1.0], carried: 0.0 };

    fn along(from: f64, to: f64, start: f64, end: f64) -> Straight {
        Straight { from: [0.0, 0.0, from], to: [0.0, 0.0, to], start, end }
    }

    #[test]
    fn the_far_ones_are_drawn_first() {
        // The first goes away from the camera, the second stays.
        let all = [along(1.0, 5.0, 0.0, 0.8), along(3.0, 3.0, 0.0, 0.8)];
        assert_eq!(deepest_first(&all, 0.1, 10.0, &SIGHT), [1, 0]);
        assert_eq!(deepest_first(&all, 0.7, 10.0, &SIGHT), [0, 1]);
        // From the other side it is the other way round.
        let behind = Sight { ahead: [0.0, 0.0, -1.0], ..SIGHT };
        assert_eq!(deepest_first(&all, 0.1, 10.0, &behind), [0, 1]);
    }

    #[test]
    fn a_life_goes_over_the_end_of_the_run() {
        let own = along(0.0, 10.0, 0.8, 0.3);
        for (phase, wanted) in [(0.8, 0.0), (0.05, 5.0), (0.3, 10.0)] {
            assert!((own.depth(phase, 10.0, &SIGHT) - wanted).abs() < 1e-9, "{phase}");
        }
        // One frame only, and the wind: by the square of its age.
        assert_eq!(along(4.0, 4.0, 0.5, 0.5).depth(0.5, 10.0, &SIGHT), 4.0);
        let blown = Sight { carried: 0.1, ..SIGHT };
        assert!((along(0.0, 0.0, 0.0, 1.0).depth(0.5, 10.0, &blown) - 0.25).abs() < 1e-9);
    }

    /// Reads every effect: 5 of Anno 1800 and 51 of Anno 117 are sorted (counted on 2026-12-27).
    #[test]
    #[ignore = "needs the installed games: ANNO_GAMES"]
    fn the_games_have_sorted_effects() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let units = Units::read(&game).unwrap();
            let names: Vec<String> =
                game.names().filter(|own| own.ends_with(".rdp")).map(str::to_owned).collect();
            let mut sorted = 0;
            for name in names {
                let Ok(rdp) = Rdp::read(&game.bytes(&name).unwrap(), units) else {
                    continue;
                };
                let parts = (0..rdp.materials.len()).filter_map(|own| straight(&rdp, own));
                sorted += usize::from(parts.filter(|own| !own.is_empty()).count() > 0);
            }
            assert_eq!(sorted, if game.which == Which::Anno1800 { 5 } else { 51 });
        }
    }
}
