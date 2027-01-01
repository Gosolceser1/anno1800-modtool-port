//! How those go who are on their way between the buildings, on streets and fields: carts, field
//! hands, woodcutters (the games' `TrafficFeedbackUnit`).
//!
//! In both games one function makes the way of each of them out of its points (Anno 1800
//! 0x141883e30, Anno 117 0x143d3cec0). It copies the numbers that belong to the kind of the unit,
//! puts in its speed, and calls the same planner as for the people of a building
//! (0x14188460e calls 0x141c17090, 0x143d3d56b calls 0x1404ed6f0; `movement`): it begins and ends
//! standing, takes a corner in an arc, slower the sharper it is, and turns on the way. The numbers
//! are written where the manager of the units is made (Anno 1800 0x140ee1610, a block of 0x98
//! bytes for each kind from +0x624e8 on; Anno 117 0x143c46aa0, 0x74 bytes from +0x6430 on). In a
//! block: speeding up +0x2c (117: +8), braking +0x30 (+0xc), radians a second +0x34 (+0x10), the
//! same on the spot +0x38 (+0x14), the radius of a corner +0x3c (+0x18), how much slower one is in
//! it +0x44 (+0x20), how far one may go while turning at first, in percent, +0x48 (+0x24), how
//! close the points of an arc lie +0x4c (+0x28). Read again on 2026-12-30.
//!
//! The people of Anno 117 are the exception: bit 1 of the flags at +0x29 is set for them
//! (0x143c46b5b), and with it 0x143d3d530 calls the plain planner 0x1404ec3d0: one speed, the
//! corners sharp, turning a little before and after each. Anno 1800 has no such choice there.
//!
//! A cart comes when the game has reckoned that it comes: its place on the finished way is the
//! share of the time that is over (0x14188e6d4). So its way is stretched, not walked again.
use super::movement::{Mover, Piece, Planner, distance};
use super::numbers::Numbers;
use super::timeline::Timeline;
use crate::game::{Game, Which};
use crate::operands::loads;
use crate::program::Program;

/// Where Anno 1800 writes the numbers of a person, and the radius of a vehicle beside them.
const PERSON_1800: (u64, &str) = (
    0x1_40EE_165C,
    concat!(
        "48c745ac????????410f28cd48c744243c????????48c74424780000003fc644247004c7442474????????",
        "440f28642470440f11a1e824060048c745900000803f440f11a9f8240600895598c7459c????????",
        "450f29b378ffffff440f2835????????440f285d90410f28d6440f119908250600c745a4????????",
        "c745a8????????c745a0????????440f2855a0440f119118250600c745b8????????c745b4????????",
        "668955bc440f284db0440f118928250600",
    ),
);
/// And the other numbers of a vehicle.
const VEHICLE_1800: (u64, &str) = (
    0x1_40EE_1747,
    concat!(
        "c6042402c7442404????????0f2804240f11818025060048c74424200000803f0f11899025060089542428",
        "c744242c????????0f284424200f1181a0250600c7442434????????c7442438????????",
        "c7442430????????0f284c24300f1189b0250600c7442448????????c7442444????????",
        "66c744244c01000f284424400f1181c0250600",
    ),
);
/// Anno 117 takes its numbers from memory, and then puts those of a person and those of a vehicle
/// together out of them.
const BOTH_117: (u64, &str) = (
    0x1_43C4_6AB6,
    concat!(
        "c5fa101d????????c5fa1005????????c5fa102d????????c5fa1025????????80a177640000fe24fe",
        "c4c1782973e8c5fa1035????????c4c178297bd8c5fa103d????????c441782943c8c57a1005????????",
        "c5fa1145b7c5fa1005????????c44178294bb8c57a100d????????c441782953a8c57a1015????????",
        "c57a1155abc44178295b98c44178296388c57a1155b3c5fa115dbbc5fa1175bfc57a1145afc645a7030c02",
        "c5fa1165cbc57a114dd3c5fa117dd7c5fa116ddbc5fa1175c74c894ddf41b80200000044884dcf8845d0",
        "c57c105dc78065d0fcc5e857d2c5fa1155c3c57c1065a7c57c11a130640000c5fa1145c3c57c119950640000",
        "66c78180640000010066c7817c6400000001c5fa115db7c5fa115dbbc57a1155abc5fa116dbfc57a1145af",
        "c57a1155b3c645a702c5fc104da7c5fa1165cbc57a114dd3c5fa117dd7c5fa116ddbc5fa1175c7",
        "4c894ddfc645cf01c5fc1045c7c5fc1189a4640000c5fc1181c4640000",
    ),
);
/// The last number of a block, how close the points of an arc lie, as the code above writes it: a
/// cleared register for a person, 1 for a vehicle.
const ARCS: [usize; 2] = [0, 1];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Person,
    Vehicle,
}

impl Unit {
    /// By its name in the games' files (`FeedbackUnitType`). None: ships, trains and other kinds
    /// that nobody here sends.
    pub(crate) fn named(name: &str) -> Option<Self> {
        match name.trim() {
            "Person" => Some(Self::Person),
            "Vehicle" => Some(Self::Vehicle),
            _ => None,
        }
    }
}

/// How the units of a game go.
pub struct UnitWays {
    numbers: Numbers,
    person: Mover,
    vehicle: Mover,
}

/// The four bytes from each of the places *at* on, in the code there.
fn written<const N: usize>(
    program: &Program,
    (address, form): (u64, &str),
    at: [usize; N],
) -> Option<[f64; N]> {
    let (_, code) = program.located(address, form)?;
    let one = |at: usize| Some(f32::from_le_bytes(code.get(at..at + 4)?.try_into().ok()?));
    let found = at.map(one);
    found.iter().all(Option::is_some).then(|| found.map(|own| own.unwrap_or_default().into()))
}

/// *own*: speeding up, braking, turning, on the spot, the radius, slower in a corner, percent.
fn mover(own: [f64; 7], step: i64, is_primitive: bool) -> Mover {
    let [acceleration, deceleration, turn_speed, turn_in_place, radius, slower, percent] = own;
    Mover {
        speed: 0.0,
        acceleration,
        deceleration,
        turn_speed,
        turn_in_place,
        turn_radius: radius,
        turn_slowdown: slower,
        turn_movement: percent,
        arc_step: step,
        is_primitive,
    }
}

impl UnitWays {
    pub fn read(game: &Game) -> Result<Self, String> {
        let program = Program::open(&game.exe())?;
        let numbers = Numbers::read(game)?;
        let [far, near] = ARCS.map(|own| numbers.arc_steps[own]);
        let both = match game.which {
            Which::Anno1800 => Self::of_1800(&program),
            Which::Anno117 => Self::of_117(&program),
        };
        let [person, vehicle] = both.ok_or("NOT FOUND in the exe: how carts and people turn")?;
        // The code that sets the flag for them is part of `BOTH_117`.
        let is_plain = game.which == Which::Anno117;
        let person = mover(person, far, is_plain);
        Ok(Self { person, vehicle: mover(vehicle, near, false), numbers })
    }

    fn of_1800(program: &Program) -> Option<[[f64; 7]; 2]> {
        let person = [79, 133, 119, 126, 4, 160, 153, 17];
        let [up, down, turn, spot, radius, slower, percent, wide] =
            written(program, PERSON_1800, person)?;
        let vehicle = [47, 83, 67, 75, 111, 103];
        let own = written(program, VEHICLE_1800, vehicle)?;
        let person = [up, down, turn, spot, radius, slower, percent];
        let [up, down, turn, spot, slower, percent] = own;
        Some([person, [up, down, turn, spot, wide, slower, percent]])
    }

    fn of_117(program: &Program) -> Option<[[f64; 7]; 2]> {
        let ends = [8, 16, 24, 32, 55, 83, 124];
        let [quarter, more, half, percent, near, up, down] =
            loads(program, BOTH_117.0, BOTH_117.1, ends)?;
        let person = [up, down, more, quarter, near, near, percent];
        Some([person, [up, down, quarter, quarter, half, near, percent]])
    }

    /// The way through these *points* at that *speed*, from standing to standing. *yaw*: where it
    /// looks before. None: there is no way.
    pub fn way(&self, unit: Unit, points: &[[f64; 3]], yaw: f64, speed: f64) -> Option<Vec<Piece>> {
        let own = match unit {
            Unit::Person => &self.person,
            Unit::Vehicle => &self.vehicle,
        };
        let planner = Planner { numbers: &self.numbers };
        let pieces = planner.plan(points, yaw, None, [0.0; 2], &Mover { speed, ..*own })?;
        (!pieces.is_empty()).then_some(pieces)
    }

    /// The same doings, each walk in them as the game goes it: it takes as long as it needs to speed
    /// up, to brake and to turn, and all after it comes later. A walk is all that goes on without a
    /// halt and plays the same.
    pub fn smooths(&self, unit: Unit, own: Timeline) -> Timeline {
        self.goes(unit, own, false)
    }

    /// `smooths`, but each walk takes as long as before: for whom something else waits.
    pub fn fits(&self, unit: Unit, own: Timeline) -> Timeline {
        self.goes(unit, own, true)
    }

    fn goes(&self, unit: Unit, mut own: Timeline, is_in_time: bool) -> Timeline {
        let old = std::mem::take(&mut own.motion);
        let ends: Vec<i64> = old.iter().skip(1).map(|own| own.0).chain([own.length]).collect();
        let plays = |at: usize| own.clips.iter().rfind(|own| own.at <= old[at].0);
        let plays = |at: usize| plays(at).and_then(|own| own.sequence);
        let goes = |at: usize| old[at].2.start != old[at].2.end && ends[at] > old[at].0;
        let (mut found, mut at): (Vec<(i64, i64, Piece)>, _) = (Vec::new(), 0);
        // From when until when each lasted, and when it begins and how long it lasts now.
        let (mut spans, mut now) = (Vec::<[i64; 4]>::new(), old.first().map_or(0, |own| own.0));
        while at < old.len() {
            let (from, _, first) = old[at];
            let mut last = at;
            if goes(at) {
                while last + 1 < old.len()
                    && goes(last + 1)
                    && old[last].2.end == old[last + 1].2.start
                    && plays(last + 1) == plays(at)
                {
                    last += 1;
                }
            }
            let walk = &old[at..=last];
            let before = found.last().map(|own| own.2).filter(|own| own.end == first.start);
            let points: Vec<_> =
                [first.start].into_iter().chain(walk.iter().map(|own| own.2.end)).collect();
            let long: f64 = points.windows(2).map(|two| distance(two[0], two[1])).sum();
            let ms = ends[last] - from;
            let yaw = before.map_or(first.yaw, |own| own.end_yaw());
            let speed = long / ms as f64 * 1000.0;
            let way = goes(at).then(|| self.way(unit, &points, yaw, speed)).flatten();
            let planned = way.iter().flatten().map(|own| own.ms).sum::<i64>();
            let takes = if way.is_none() || is_in_time { ms } else { planned.max(1) };
            match way {
                Some(way) => {
                    let mut at = now;
                    for piece in stretched(&way, takes) {
                        found.push((at, at, piece));
                        at += piece.ms;
                    }
                }
                None => {
                    let later = now - from;
                    found.extend(walk.iter().map(|own| (own.0 + later, own.1 + later, own.2)));
                }
            }
            spans.push([from, ends[last], now, takes]);
            now += takes;
            at = last + 1;
        }
        own.motion = found;
        // What happened in the middle of a walk happens at the same share of it.
        let moved = |time: i64| {
            let Some(&[from, until, begins, takes]) =
                spans.iter().rfind(|own| own[0] <= time).or(spans.first())
            else {
                return time;
            };
            if time < from || until <= from {
                return begins + time - from;
            }
            begins + ((time - from) as f64 / (until - from) as f64 * takes as f64).round() as i64
        };
        for clip in &mut own.clips {
            (clip.at, clip.since) = (moved(clip.at), moved(clip.since));
        }
        own.opacity.iter_mut().chain(&mut own.scales).for_each(|own| own.0 = moved(own.0));
        (own.lead, own.length) = (moved(own.lead), moved(own.length));
        own
    }
}

/// The *pieces*, all together so many *ms* long.
pub fn stretched(pieces: &[Piece], ms: i64) -> impl Iterator<Item = Piece> + '_ {
    let all: i64 = pieces.iter().map(|own| own.ms).sum();
    let (mut before, mut gone) = (0, 0);
    pieces.iter().filter_map(move |own| {
        gone += own.ms;
        let until = (gone as f64 / all as f64 * ms as f64).round() as i64;
        let ms = until - before;
        before = until;
        (ms > 0).then_some(Piece { ms, ..*own })
    })
}

#[cfg(test)]
mod tests {
    use super::super::steps::Step;
    use super::*;

    fn units() -> Vec<UnitWays> {
        let folders = std::env::var("ANNO_GAMES").unwrap();
        let read = |own: &str| UnitWays::read(&Game::open(own.as_ref()).unwrap()).unwrap();
        folders.split(';').map(read).collect()
    }

    fn stands_still(own: &Piece) -> bool {
        own.start == own.end && own.turn == 0.0
    }

    #[test]
    #[ignore = "needs the installed games: ANNO_GAMES"]
    fn a_walk_takes_as_long_as_before() {
        let goes = |to| Step::Goes { to, speed: 0.5, sequence: Some(1) };
        let steps = [
            Step::Stands { seconds: 2.0, sequence: Some(2) },
            goes([3.0, 0.0, 0.0]),
            goes([3.0, 0.0, 2.0]),
            Step::Stands { seconds: 1.0, sequence: Some(2) },
            goes([0.0; 3]),
        ];
        let sharp = Timeline::of_steps([0.0; 3], 0.0, &steps).unwrap();
        for own in units() {
            let round = own.fits(Unit::Person, sharp.clone());
            assert_eq!((round.length, &round.clips), (sharp.length, &sharp.clips));
            for now in [1.0, 12.5, 12.9] {
                let [a, b] = [&round, &sharp].map(|own| own.place(now).position);
                assert!(distance(a, b) < 1e-6, "{now}: {a:?} {b:?}");
            }
            let steps: Vec<f64> = (0..round.length / 10)
                .map(|at| [at, at + 1].map(|own| round.place(own as f64 / 100.0).position))
                .map(|[a, b]| distance(a, b))
                .collect();
            let jump = steps.windows(2).map(|two| (two[1] - two[0]).abs()).fold(0.0, f64::max);
            let is_plain = own.person.is_primitive;
            assert!(jump < if is_plain { 0.0051 } else { 0.001 }, "{jump}");
            // In its own time: it stands as long as before, and each walk is what the game plans.
            let free = own.smooths(Unit::Person, sharp.clone());
            let points = [[0.0; 3], [3.0, 0.0, 0.0], [3.0, 0.0, 2.0], [0.0; 3]];
            let (mut now, mut wanted) = (free.clips[1].at, Vec::new());
            assert_eq!(now, sharp.clips[1].at);
            let mut yaw = 0.0;
            for (way, stands) in [(&points[..3], 1000), (&points[2..], 0)] {
                for piece in own.way(Unit::Person, way, yaw, 0.5).unwrap() {
                    wanted.push((now, now, piece));
                    now += piece.ms;
                    yaw = piece.end_yaw();
                }
                now += stands;
            }
            let walks = free.motion.iter().filter(|own| own.2.ms > 0 && !stands_still(&own.2));
            let walks: Vec<_> = walks.collect();
            wanted.retain(|own| !stands_still(&own.2));
            let kinds = |all: &[Piece]| all.iter().map(|own| own.kind).collect::<Vec<_>>();
            let [is, should] = [
                walks.iter().map(|own| own.2).collect::<Vec<_>>(),
                wanted.iter().map(|own| own.2).collect(),
            ];
            assert_eq!(kinds(&is), kinds(&should));
            // The old walk had its time in whole ms, so its speed is not 0.5 to the last digit.
            let mut most = [0.0_f64; 3];
            for (one, other) in walks.iter().zip(&wanted) {
                let ends = distance(one.2.start, other.2.start)
                    .max(distance(one.2.end, other.2.end));
                let speeds = (0..2).map(|at| (one.2.speeds[at] - other.2.speeds[at]).abs());
                let own = [(one.0 - other.0).abs() as f64, ends, speeds.fold(0.0, f64::max)];
                most = [0, 1, 2].map(|at| most[at].max(own[at]));
            }
            println!("WALKS: {} pieces, at most {most:?} apart in ms, tiles, speed", is.len());
            assert!(most[0] <= 1.0 && most[1] < 1e-4 && most[2] < 1e-4, "{most:?}");
            // Each of the two walks is rounded by itself.
            assert!((free.length - now).abs() <= 2, "{} {now}", free.length);
        }
    }

    #[test]
    #[ignore = "needs the installed games: ANNO_GAMES"]
    fn the_games_say_how_units_turn() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let own = UnitWays::read(&game).unwrap();
            println!("UNITS {:?}: {:?} {:?}", game.which, own.person, own.vehicle);
            let points = [[0.0; 3], [4.0, 0.0, 0.0], [4.0, 0.0, 4.0]];
            for unit in [Unit::Person, Unit::Vehicle] {
                let way = own.way(unit, &points, 0.0, 0.7).unwrap();
                let is_plain = game.which == Which::Anno117 && unit == Unit::Person;
                let ends = [way[0].speeds[0], way[way.len() - 1].speeds[1]];
                assert!(is_plain || ends == [0.0; 2], "{ends:?}");
                for two in way.windows(2) {
                    let away: f64 =
                        (0..3).map(|at| (two[0].end[at] - two[1].start[at]).abs()).sum();
                    assert!(away < 1e-6, "{two:?}");
                    let turn = (two[0].end_yaw() - two[1].yaw).to_degrees().abs() % 360.0;
                    assert!(!(0.1..=359.9).contains(&turn), "{two:?}");
                }
                let end = way[way.len() - 1];
                assert!((end.end_yaw().to_degrees() - 90.0).abs() < 1.0, "{end:?}");
                let all: i64 = stretched(&way, 20_000).map(|own| own.ms).sum();
                assert_eq!(all, 20_000);
            }
        }
    }
}
