//! The way of something that a caller sends along: it stands, goes to a point, stands again, and
//! begins anew. Ours, for the shows: where the carts of a game go, and when, the caller says.
//!
//! `Step::Goes` faces where it goes and turns at once at a corner; `unit_ways` makes of it the way
//! that the games go (`Step::Moves`).
use super::Actor;
use super::movement::{Piece, heading};
use super::timeline::{Clip, SECOND, Timeline};

/// What it does next. *sequence*: what it plays meanwhile; None: nothing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Stands {
        seconds: f64,
        sequence: Option<i64>,
    },
    /// Metres a second, straight to the point.
    Goes {
        to: [f64; 3],
        speed: f64,
        sequence: Option<i64>,
    },
    /// A piece of a way that is planned, from where the one before it ended.
    Moves {
        piece: Piece,
        sequence: Option<i64>,
    },
}

impl Timeline {
    /// These *steps*, again and again, from *start* on. *yaw*: where it looks until it first goes.
    /// None: no step takes any time.
    pub fn of_steps(start: [f64; 3], yaw: f64, steps: &[Step]) -> Option<Self> {
        let (mut at, mut yaw, mut ms) = (start, yaw, 0);
        let (mut motion, mut clips) = (Vec::new(), Vec::<Clip>::new());
        for step in steps {
            let mut plays = |ms: i64, sequence| {
                if clips.last().is_none_or(|own: &Clip| own.sequence != sequence) {
                    clips.push(Clip { at: ms, sequence, since: ms });
                }
            };
            let (to, seconds, sequence) = match *step {
                Step::Moves { piece, sequence } => {
                    if piece.ms > 0 {
                        motion.push((ms, ms, piece));
                        plays(ms, sequence);
                        ms += piece.ms;
                    }
                    (at, yaw) = (piece.end, piece.end_yaw());
                    continue;
                }
                Step::Stands { seconds, sequence } => (at, seconds, sequence),
                Step::Goes { to, speed, sequence } => {
                    let way = (0..3).map(|axis| (to[axis] - at[axis]).powi(2)).sum::<f64>().sqrt();
                    (to, way / speed, sequence)
                }
            };
            let takes = (seconds * SECOND).round();
            if !(takes >= 1.0 && takes.is_finite()) {
                at = to;
                continue;
            }
            if [at[0], at[2]] != [to[0], to[2]] {
                yaw = heading(at, to);
            }
            let takes = takes as i64;
            motion.push((ms, ms, Piece { end: to, ..Piece::still(takes, at, yaw) }));
            plays(ms, sequence);
            (at, ms) = (to, ms + takes);
        }
        let (opacity, scales) = (vec![(0, 1.0)], vec![(0, 1.0)]);
        (ms > 0).then_some(Self { motion, clips, opacity, scales, lead: 0, length: ms })
    }

    /// The same, so large against its model all the time.
    pub fn sized(mut self, size: f64) -> Self {
        self.scales = vec![(0, size)];
        self
    }

    /// The same way for what is fixed to it so far ahead and aside, x and z in metres: a wagon that
    /// stays straight behind.
    pub fn behind(mut self, [x, z]: [f64; 2]) -> Self {
        for (_, _, piece) in &mut self.motion {
            let off = |mut own: [f64; 3], yaw: f64| {
                own[0] += x * yaw.cos() - z * yaw.sin();
                own[2] += x * yaw.sin() + z * yaw.cos();
                own
            };
            (piece.start, piece.end) =
                (off(piece.start, piece.yaw), off(piece.end, piece.end_yaw()));
        }
        self
    }
}

impl Actor {
    /// The file *cfg* on a way that the caller made. No asset puts it there: its number is 0.
    pub fn going(cfg: String, timeline: Timeline) -> Self {
        Self {
            config: 0,
            index: 0,
            guid: 0,
            cfg: Some(cfg),
            dummy: String::new(),
            is_always_visible: true,
            is_on_ground: false,
            place: timeline.start(),
            timeline,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOADED: Option<i64> = Some(2001);
    const EMPTY: Option<i64> = Some(2000);

    fn trip() -> Timeline {
        let steps = [
            Step::Stands { seconds: 2.0, sequence: Some(1000) },
            Step::Goes { to: [10.0, 0.0, 0.0], speed: 2.0, sequence: LOADED },
            Step::Goes { to: [10.0, 0.0, 6.0], speed: 2.0, sequence: LOADED },
            Step::Goes { to: [0.0; 3], speed: 2.0, sequence: EMPTY },
        ];
        Timeline::of_steps([0.0; 3], 1.0, &steps).unwrap()
    }

    fn near(one: [f64; 3], other: [f64; 3]) -> bool {
        (0..3).all(|axis| (one[axis] - other[axis]).abs() < 3e-3)
    }

    #[test]
    fn it_is_at_each_point_in_time() {
        let own = trip();
        let is_at = |seconds: f64, at: [f64; 3]| near(own.place(seconds).position, at);
        assert!(
            is_at(1.0, [0.0; 3]) && is_at(4.5, [5.0, 0.0, 0.0]) && is_at(7.0, [10.0, 0.0, 0.0])
        );
        assert!(is_at(10.0, [10.0, 0.0, 6.0]));
        let round = own.length as f64 / 1000.0;
        assert!(is_at(round - 0.001, [0.0; 3]) && is_at(round + 4.5, [5.0, 0.0, 0.0]));
        assert_eq!(own.clip(1.0), (Some(1000), 1.0));
        // Round the corner what it plays goes on.
        assert_eq!([own.clip(3.0), own.clip(9.0)], [(LOADED, 1.0), (LOADED, 7.0)]);
        assert_eq!(own.clip(11.0), (EMPTY, 1.0));
        assert_eq!(own.sequences(), [1000, 2001, 2000]);
    }

    #[test]
    fn a_wagon_stays_behind() {
        let (own, wagon) = (trip(), trip().behind([-3.0, 0.5]));
        for seconds in [0.0, 1.9, 4.5, 8.0, 9.9, 12.0] {
            let mut at = own.place(seconds);
            at.then(crate::cfg::Place { position: [-3.0, 0.0, 0.5], ..Default::default() });
            let there = wagon.place(seconds);
            assert!(near(at.position, there.position), "{seconds}: {at:?} {there:?}");
            assert_eq!(at.rotation, there.rotation);
        }
        // It goes along x: the wagon is at the lower x.
        assert!(near(wagon.place(4.5).position, [2.0, 0.0, 0.5]));
    }

    #[test]
    fn a_way_without_time_is_none() {
        assert_eq!(Timeline::of_steps([0.0; 3], 0.0, &[]), None);
        let nowhere = Step::Goes { to: [0.0; 3], speed: 2.0, sequence: None };
        let never = Step::Goes { to: [1.0; 3], speed: 0.0, sequence: None };
        assert_eq!(Timeline::of_steps([0.0; 3], 0.0, &[nowhere, never]), None);
    }
}
