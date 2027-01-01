//! How the carts of a street keep apart: how far beside its middle they drive, in both games, and
//! in Anno 1800 how one slows down behind another. Every number is read from the exe of the game.
//!
//! Read in both exes on 2026-12-30 (leads: job 219 with the marks of `checks`):
//! - The way of a cart lies a quarter of the grid's step to the right of the middle: Anno 1800
//!   0x141beadd6, Anno 117 0x1404d750b. The step of a street is one tile (0x14188ed10 and
//!   0x143d3c3b0 make it of the tables 0x1451e1d90 and 0x14544a9a8).
//! - Anno 1800, ten times a second for each cart (0x140c081a0): of what every other cart near it
//!   says (0x140c08c00) the strongest counts, and the cart's own share of its speed goes towards
//!   that by 0.1, or by 0.2 towards 0 and 1.5 (0x140c0870b, 0x140c08715).
//!   With P a place, F the way it looks, R0 = 0.2 and R1 = 0.45 tiles (0x140ee1959):
//!   - nothing from R1 + R1 on, and nothing of one that comes straight towards it (more than 0.985
//!     ahead, turned by more than 0.8 of a half circle);
//!   - one is ahead: |Q - (P + R0 F)| < R1, it lies before P, and less than R0 beside its line:
//!     max(0, (|Q - (P + R0 F)| - R0) / (R1 - R0));
//!   - one comes from behind, the same seen from it: 1.5 (1 - u) + u with its own u;
//!   - ahead goes before behind; where both hold it is ahead only if F.z d.x - F.x d.z > 0, else
//!     nothing (d: the way to the other one).
//!   - a cart that would have to stop (less than 0.01, 0x140c08556) heeds the other only while that
//!     one goes (its own share 0.01 or more), or, if it stands too, when the two look less than a
//!     quarter of a circle apart and are not nearer than half of R0 (0x140c08611, 0x140c08624):
//!     so two that block each other drive on. The question before it, slot 7 of what moves the
//!     other one, is always yes for a cart (0x14006b010).
//! - Its step of 100 ms along its way, counted in ms of that way (0x14188e9a0): see `Paces::step`.
//!   A cart that waited comes in time all the same.
//! - Anno 117: no cart knows of another in the code that can be read, so nothing slows down there.
use crate::game::{Game, Which};
use crate::operands::{loads, place, written};
use crate::program::Program;

const ASIDE_1800: (u64, &str) = (0x1_41BE_ADD2, "450f28f4f3440f5935????????eb04450f57f6");
/// Loads how much of a way has to be gone, or left, that its clip no longer follows the speed.
const WAY_ENDS: (u64, &str) = (0x1_4188_531F, "f30f1015????????f3490f2ac0410fbe51590f2fd0771b");
const ASIDE_117: (u64, &str) = (0x1_404D_7509, "7408c51a5935????????c57a11b5");
/// Writes the two radii of the kind Vehicle.
const RADII: (u64, &str) = (0x1_40EE_1959, "c78100260600????????c78104260600????????");
const BOOST: (u64, &str) = (0x1_40C0_8FAE, "f3440f5ce0f3440f5925????????f3440f58e0");
const AHEAD: (u64, &str) = (0x1_40C0_90A5, "410f5ac6660f2f05????????7618");
const TURNED: (u64, &str) = (0x1_40C0_90BA, "f30f5eca0f2f0d????????0f87");
const HASTE: (u64, &str) = (0x1_40C0_870B, "f30f1015????????eb08f30f1015????????410f28ca");
/// Below this share a cart stands; then what two that stand may be turned, and what of the smaller
/// radius lies between them.
const STANDS: (u64, &str) = (0x1_40C0_839A, "f3440f1025????????450f57ed");
const APART: (u64, &str) = (0x1_40C0_8611, "0f2f05????????7743f30f105580");
const NEXT_TO: (u64, &str) = (0x1_40C0_8624, "f30f5915????????f30f104590");
/// Takes what of a second one step is, and how long before the end the timetable begins to win.
const STEP: (u64, &str) = (0x1_4188_E9B3, "492bd04883c2??0f29742420");
const LAST: (u64, &str) = (0x1_4188_EA06, "f3440f100d????????0f57dbf30f5ed0");
/// Takes the square of the distance up to which two carts are in the very same place.
const SAME: (u64, &str) = (0x1_40C0_8FC1, "f30f1005????????0f2fc60f57c07645418b4650");
const HALF: (u64, &str) = (0x1_4188_EA1C, "f30f5c15????????f34c0f2ac2");
const MOST: (u64, &str) = (0x1_4188_EAA9, "f30f1015????????f30f5cc4");
const AWAY: (u64, &str) = (0x1_4188_EAC0, "0f2f05????????0f97c1");
const LEAST: (u64, &str) = (0x1_4188_EAE1, "f30f1005????????0f2fc57704");
const EVEN: (u64, &str) = (0x1_4188_EB00, "f30f101d????????0f28c4f30f5cc1f30f5905????????f30f58c1");
const OVER: (u64, &str) = (0x1_4188_EB29, "f30f5cc2f30f5e05????????f30f5fd8");
const UNDER: (u64, &str) = (0x1_4188_EB3F, "f30f5c05????????f30f5e05????????f30f5fd8");

/// How far to the right of the middle of a street of one tile a cart drives, in tiles.
pub fn aside(game: &Game) -> Option<f64> {
    let program = Program::open(&game.exe()).ok()?;
    let [own] = match game.which {
        Which::Anno1800 => loads(&program, ASIDE_1800.0, ASIDE_1800.1, [13])?,
        Which::Anno117 => loads(&program, ASIDE_117.0, ASIDE_117.1, [10])?,
    };
    (own > 0.0 && own < 0.5).then_some(own)
}

/// So many seconds at the beginning and at the end of a way the clip of a street unit plays as fast
/// as it goes over the ground, and between them as its file says. None: Anno 117 has no such rule.
pub fn way_ends(game: &Game) -> Option<f64> {
    (game.which == Which::Anno1800).then_some(())?;
    let [own] = loads(&Program::open(&game.exe()).ok()?, WAY_ENDS.0, WAY_ENDS.1, [8])?;
    Some(own / 1000.0).filter(|own| *own > 0.0)
}

/// Where a cart is and which way it looks: x and z of the game, the way one long.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drives {
    pub at: [f64; 2],
    pub looks: [f64; 2],
}

/// Anno 1800's rules for two carts on one street.
#[derive(Clone, Debug, PartialEq)]
pub struct Paces {
    radii: [f64; 2],
    /// So near, squared, they are in one place.
    same: f64,
    boost: f64,
    ahead: f64,
    turned: f64,
    stands: f64,
    apart: f64,
    next_to: f64,
    /// So much its share changes at most in one step: towards a stop or the boost, and else.
    haste: [f64; 2],
    /// One step, in ms.
    pub every: f64,
    last: f64,
    half: f64,
    most: f64,
    least: f64,
    away: f64,
    /// What of the timetable counts on a free way, and how much faster it goes there.
    even: [f64; 2],
    over: f64,
    under: [f64; 2],
}

/// What another cart says.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Says {
    Behind(f64),
    Ahead(f64),
}

fn dot(one: [f64; 2], other: [f64; 2]) -> f64 {
    one[0] * other[0] + one[1] * other[1]
}

fn less(one: [f64; 2], other: [f64; 2]) -> [f64; 2] {
    [one[0] - other[0], one[1] - other[1]]
}

impl Paces {
    /// None in Anno 117. An error: what is NOT FOUND in Anno 1800.
    pub fn read(game: &Game) -> Result<Option<Self>, String> {
        if game.which != Which::Anno1800 {
            return Ok(None);
        }
        let program = Program::open(&game.exe())?;
        let found = Self::of(&program).ok_or("NOT FOUND: how a cart slows down behind another")?;
        Ok(Some(found))
    }

    fn of(program: &Program) -> Option<Self> {
        let one = |from: (u64, &str), end: usize| loads(program, from.0, from.1, [end]);
        let radii = written(program, RADII.0, RADII.1, [6, 16])?.map(f32::from_le_bytes);
        let (at, code) = program.located(AHEAD.0, AHEAD.1)?;
        let ahead = f64::from_le_bytes(program.exactly(place(at, &code, 12, 12)?)?);
        let (_, step) = program.located(STEP.0, STEP.1)?;
        let [half] = one(HALF, 8)?;
        let [even, free] = loads(program, EVEN.0, EVEN.1, [8, 23])?;
        let found = Self {
            radii: radii.map(f64::from),
            same: one(SAME, 8)?[0],
            boost: one(BOOST, 14)?[0],
            ahead,
            turned: one(TURNED, 11)?[0],
            stands: one(STANDS, 9)?[0],
            apart: one(APART, 7)?[0],
            next_to: one(NEXT_TO, 8)?[0],
            haste: loads(program, HASTE.0, HASTE.1, [8, 18])?,
            every: f64::from(step[6]),
            last: one(LAST, 9)?[0],
            half,
            most: one(MOST, 8)?[0],
            least: one(LEAST, 8)?[0],
            away: one(AWAY, 7)?[0],
            even: [even, free],
            over: one(OVER, 12)?[0],
            under: loads(program, UNDER.0, UNDER.1, [8, 16])?,
        };
        let [near, far] = found.radii;
        let all =
            [near, far - near, found.same, found.every, found.last, found.over, found.under[1]];
        all.iter().all(|own| *own > 0.0).then_some(found)
    }

    /// Where *other* lies before *own*: how free the way is, from 0 to 1. None: it does not.
    fn free(&self, own: Drives, other: [f64; 2]) -> Option<f64> {
        let [near, far] = self.radii;
        let tip = [0, 1].map(|axis| own.at[axis] + near * own.looks[axis]);
        let away = less(other, tip);
        let gap = away[0].hypot(away[1]);
        let along = dot(own.looks, less(other, own.at));
        let beside = [0, 1].map(|axis| own.at[axis] + along * own.looks[axis] - other[axis]);
        let is_so = gap < far && along > 0.0 && beside[0].hypot(beside[1]) < near;
        is_so.then(|| ((gap - near) / (far - near)).max(0.0))
    }

    fn says(&self, own: Drives, other: Drives) -> Option<Says> {
        let away = less(other.at, own.at);
        let far = away[0].hypot(away[1]);
        // Two in the very same place look by a number of the first one, whose writer is UNKNOWN.
        if far >= 2.0 * self.radii[1] || far * far < self.same {
            return None;
        }
        let way = away.map(|own| own / far);
        let turned = dot(own.looks, other.looks).clamp(-1.0, 1.0).acos() / std::f64::consts::PI;
        if dot(own.looks, way) > self.ahead && turned > self.turned {
            return None;
        }
        let behind = self.free(other, own.at).map(|own| (1.0 - own) * self.boost + own);
        match (self.free(own, other.at), behind) {
            (Some(free), Some(_)) => {
                let side = own.looks[1] * way[0] - own.looks[0] * way[1];
                (side > 0.0).then_some(Says::Ahead(free))
            }
            (free, behind) => free.map(Says::Ahead).or(behind.map(Says::Behind)),
        }
    }

    /// Whether it heeds what the *other* one *says*, that goes with that *share* of its speed.
    fn heeds(&self, own: Drives, (other, share): (Drives, f64), says: Says) -> bool {
        let (Says::Ahead(wanted) | Says::Behind(wanted)) = says;
        if wanted >= self.stands || share >= self.stands {
            return true;
        }
        let away = less(own.at, other.at);
        let turned = dot(own.looks, other.looks).clamp(-1.0, 1.0).acos();
        turned <= self.apart && away[0].hypot(away[1]) >= self.next_to * self.radii[0]
    }

    /// The share of its speed that a cart has one step later, among all *others* and their shares.
    pub fn share(
        &self,
        share: f64,
        own: Drives,
        others: impl Iterator<Item = (Drives, f64)>,
    ) -> f64 {
        let mut best = None;
        let says = others.filter_map(|other| {
            self.says(own, other.0).filter(|says| self.heeds(own, other, *says))
        });
        for says in says {
            let strength = |own: Says| match own {
                Says::Behind(own) => (0, (1.0 - own).abs()),
                Says::Ahead(own) => (1, (1.0 - own).abs()),
            };
            if best.is_none_or(|own| strength(says) > strength(own)) {
                best = Some(says);
            }
        }
        let wanted = best.map_or(1.0, |own| match own {
            Says::Behind(own) | Says::Ahead(own) => own,
        });
        let is_end = wanted == 0.0 || wanted == self.boost;
        let most = self.haste[usize::from(!is_end)];
        share + (wanted - share).clamp(-most, most)
    }

    /// How far it goes in one step, in ms of its way, which is *whole* long and of which *gone* is
    /// behind it; *left*: the ms until it has to be there. Roads that are faster are not in it.
    pub fn step(&self, share: f64, gone: f64, whole: f64, left: f64) -> f64 {
        let (time, rest) = (left + self.every, whole - gone);
        if time <= self.every {
            return rest;
        }
        let need = rest / time;
        let late = 1.0 - (time / self.last).clamp(0.0, 1.0);
        let end = late.max((2.0 * (gone / whole - self.half)).clamp(0.0, 1.0));
        let mut own = share;
        let table = if time < self.last || need > self.most || need < self.least {
            let hurry = if need > 1.0 {
                ((need - self.most) / self.over).clamp(0.0, 1.0)
            } else {
                1.0 - ((need - self.under[0]) / self.under[1]).clamp(0.0, 1.0)
            };
            hurry.max(end)
        } else if (share - 1.0).abs().min(1.0) > self.away {
            0.0
        } else {
            own *= (1.0 - end) * self.even[1] + end;
            self.even[0]
        };
        (self.every * ((1.0 - table) * own + table * need)).trunc().min(rest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made up, near those of the game.
    fn paces() -> Paces {
        Paces {
            radii: [0.2, 0.45],
            same: 1e-6,
            boost: 1.5,
            ahead: 0.985,
            turned: 0.8,
            stands: 0.01,
            apart: std::f64::consts::FRAC_PI_2,
            next_to: 0.5,
            haste: [0.2, 0.1],
            every: 100.0,
            last: 5000.0,
            half: 0.5,
            most: 1.8,
            least: 0.6,
            away: 0.3,
            even: [0.5, 1.2],
            over: 0.2,
            under: [0.5, 0.1],
        }
    }

    fn at(x: f64, z: f64, looks: [f64; 2]) -> Drives {
        Drives { at: [x, z], looks }
    }

    #[test]
    fn who_is_behind_waits_and_who_is_ahead_hurries() {
        let own = paces();
        let first = at(0.0, 0.0, [1.0, 0.0]);
        let says = |x: f64, z: f64, looks| own.says(first, at(x, z, looks));
        let near = |found: Option<Says>, wanted: f64| match found {
            Some(Says::Ahead(own)) => (own - wanted).abs() < 1e-9,
            _ => false,
        };
        assert!(near(says(0.4, 0.0, [1.0, 0.0]), 0.0), "it stands from 0.4 tiles on");
        assert!(near(says(0.525, 0.0, [1.0, 0.0]), 0.5));
        assert_eq!(says(0.65, 0.0, [1.0, 0.0]), None);
        assert_eq!(says(0.5, 0.21, [1.0, 0.0]), None, "beside it");
        assert_eq!(says(0.5, 0.0, [-1.0, 0.0]), None, "it comes towards it");
        let Some(Says::Behind(fast)) = says(-0.4, 0.0, [1.0, 0.0]) else { panic!("behind") };
        assert!((fast - 1.5).abs() < 1e-9);
    }

    #[test]
    fn its_share_changes_step_by_step() {
        let own = paces();
        let first = at(0.0, 0.0, [1.0, 0.0]);
        let stop = || std::iter::once((at(0.3, 0.0, [1.0, 0.0]), 1.0));
        assert!((own.share(1.0, first, stop()) - 0.8).abs() < 1e-9);
        assert!((own.share(0.1, first, stop())).abs() < 1e-9);
        assert!((own.share(0.5, first, std::iter::empty()) - 0.6).abs() < 1e-9);
        // One that stands holds it up in its own direction, but not when they stand across.
        let stands = |looks| std::iter::once((at(0.3, 0.0, looks), 0.0));
        assert!((own.share(1.0, first, stands([1.0, 0.0])) - 0.8).abs() < 1e-9);
        assert!((own.share(0.5, first, stands([-0.1, 0.995])) - 0.6).abs() < 1e-9);
    }

    /// Alone or held up for a while: each comes at its time.
    #[test]
    fn everybody_comes_in_time() {
        let own = paces();
        for (whole, held) in [(30_000.0, 0), (30_000.0, 60), (8_000.0, 30), (2_000.0, 10)] {
            let (mut gone, mut steps) = (0.0, 0);
            while gone < whole {
                let share = if steps < held { 0.0 } else { 1.0 };
                let step = own.step(share, gone, whole, whole - 100.0 * f64::from(steps));
                assert!((0.0..=whole - gone).contains(&step));
                gone += step;
                steps += 1;
                assert!(steps < 1000);
            }
            let off = (100.0 * f64::from(steps) - whole).abs();
            assert!(off <= 200.0, "{whole} {held}: {off} ms beside its time");
        }
    }

    #[test]
    #[ignore = "needs the installed games: ANNO_GAMES"]
    fn the_games_say_how_carts_keep_apart() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            assert_eq!(aside(&game), Some(0.25));
            assert_eq!(way_ends(&game), (game.which == Which::Anno1800).then_some(2.0));
            let found = Paces::read(&game).unwrap();
            assert_eq!(found.is_some(), game.which == Which::Anno1800);
            let Some(found) = found else { continue };
            let wanted = paces();
            let near = |one: f64, other: f64| assert!((one - other).abs() < 1e-6, "{found:?}");
            near(found.radii[0], wanted.radii[0]);
            near(found.radii[1], wanted.radii[1]);
            near(found.haste[0], wanted.haste[0]);
            near(found.haste[1], wanted.haste[1]);
            near(found.even[1], wanted.even[1]);
            near(found.under[1], wanted.under[1]);
            let numbers = |own: &Paces| {
                let [a, b, c, d] = [own.boost, own.ahead, own.turned, own.every];
                let [e, f, g, h] = [own.last, own.half, own.most, own.least];
                let more = [own.stands, own.apart, own.next_to];
                let all = [a, b, c, d, e, f, g, h, own.away, own.even[0], own.over, own.under[0]];
                [&all[..], &more].concat()
            };
            numbers(&found).into_iter().zip(numbers(&wanted)).for_each(|own| near(own.0, own.1));
        }
    }
}
