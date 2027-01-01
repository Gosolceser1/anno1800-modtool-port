//! How the games go from one hour of the clock to another: the shorter way around the day, but not through the night when
//! it is light at both ends, in whole steps, and in each step the light goes evenly from that of one hour to that of the
//! next, the shorter way around the day again. Proven in each game on its own, with the same result: Anno 1800 0x14f464830,
//! 0x14099ae10 and 0x141c5e580; Anno 117 0x14348bd00, 0x14348b880, 0x14348c9e0 and 0x1422dfae0. The numbers:
//! `hours_1800`, `hours_117`.
use crate::clock::Clock;

const HOURS: f64 = 24.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rule {
    /// More hours than this go the other way around.
    pub(crate) most: f64,
    /// So light it has to be at both ends for the way through the day.
    pub(crate) bright: f64,
    /// Seconds.
    pub(crate) step: f64,
    /// So many steps an hour.
    pub(crate) often: f64,
}

/// A way from one hour to another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glide {
    from: f64,
    each: f64,
    steps: u32,
    step: f64,
    /// The parts of the day of its ends.
    lights: [f64; 2],
}

impl Rule {
    pub fn way(&self, clock: &Clock, [from, to]: [f64; 2], lights: [Option<f64>; 2]) -> Glide {
        let mut way = to - from;
        if way.abs() > self.most || way == -self.most {
            way = (HOURS - way.abs()) * if way < 0.0 { 1.0 } else { -1.0 };
        }
        if [from, to].iter().all(|&hour| clock.period(hour).daylight > self.bright) {
            if to > from && way < 0.0 {
                way += HOURS;
            } else if from > to && way > 0.0 {
                way = -(HOURS - way);
            }
        }
        let steps = ((way.abs() * self.often) as u32).max(1);
        let lights = [(from, lights[0]), (to, lights[1])];
        let lights = lights.map(|(hour, own)| own.unwrap_or_else(|| clock.light(hour)));
        Glide { from, each: way / f64::from(steps), steps, step: self.step, lights }
    }
}

impl Glide {
    pub fn seconds(&self) -> f64 {
        f64::from(self.steps) * self.step
    }

    /// How many steps it has, at least one.
    pub fn steps(&self) -> f64 {
        f64::from(self.steps)
    }

    /// The part of the day that the light is drawn for then, also at its end.
    pub fn light(&self, clock: &Clock, seconds: f64) -> f64 {
        self.at(clock, seconds).map_or(self.lights[1], |own| own.1)
    }

    /// The hour that it has come to after so many *seconds*, and the part of the day that the light is then drawn for.
    /// None: it is over.
    pub fn at(&self, clock: &Clock, seconds: f64) -> Option<(f64, f64)> {
        let done = seconds.max(0.0) / self.step;
        if done >= f64::from(self.steps) {
            return None;
        }
        let (whole, share) = (done.floor(), done.fract());
        let hour = |step: f64| (self.from + self.each * step).rem_euclid(HOURS);
        let light = |step: f64| match step {
            0.0 => self.lights[0],
            own if own >= f64::from(self.steps) => self.lights[1],
            own => clock.light(hour(own)),
        };
        let [start, end] = [light(whole), light(whole + 1.0)];
        let mut way = end - start;
        if way.abs() >= 0.5 {
            way = (1.0 - way.abs()) * if way < 0.0 { 1.0 } else { -1.0 };
        }
        Some((hour(done), (start + way * share).rem_euclid(1.0)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::tests::clock;

    /// Made up, and so are the hours of the clock.
    const RULE: Rule = Rule { most: 12.0, bright: 0.2, step: 0.1, often: 1.0 };

    #[test]
    fn the_shorter_way_goes_over_midnight() {
        let own = RULE.way(&clock(), [21.0, 3.0], [None; 2]);
        assert_eq!((own.steps, own.each), (6, 1.0));
        assert_eq!(RULE.way(&clock(), [3.0, 21.0], [None; 2]).each, -1.0);
        let (hour, _) = own.at(&clock(), 0.35).unwrap();
        assert!((hour - 0.5).abs() < 1e-9, "{hour}");
        assert!(own.at(&clock(), own.seconds()).is_none());
    }

    #[test]
    fn from_light_to_light_it_goes_through_the_day() {
        // Thirteen hours: the shorter way would be the eleven through the night.
        let own = RULE.way(&clock(), [6.5, 19.5], [None; 2]);
        assert_eq!((own.steps, own.each), (13, 1.0));
        let back = RULE.way(&clock(), [19.5, 6.5], [None; 2]);
        assert_eq!((back.steps, back.each), (13, -1.0));
    }

    #[test]
    fn less_than_an_hour_is_one_step() {
        let own = RULE.way(&clock(), [12.0, 12.5], [None; 2]);
        assert_eq!((own.steps, own.each), (1, 0.5));
        assert_eq!(own.at(&clock(), 0.0).unwrap().1, clock().light(12.0));
    }

    #[test]
    fn it_begins_and_ends_at_the_lights_it_is_given() {
        let own = RULE.way(&clock(), [13.0, 18.0], [Some(0.5), None]);
        assert_eq!(own.at(&clock(), 0.0).unwrap().1, 0.5);
        let end = own.at(&clock(), own.seconds() - 1e-9).unwrap().1;
        assert!((end - clock().light(18.0)).abs() < 1e-6, "{end}");
    }

    #[test]
    fn a_rule_can_take_several_steps_an_hour() {
        let own = Rule { often: 4.0, ..RULE }.way(&clock(), [12.0, 18.0], [None; 2]);
        assert_eq!((own.steps, own.each), (24, 0.25));
    }

    #[test]
    fn the_light_never_jumps() {
        let (clock, own) = (clock(), RULE.way(&clock(), [13.0, 0.0], [None; 2]));
        let all: Vec<f64> = (0..own.steps * 100)
            .map(|at| own.at(&clock, f64::from(at) * own.step / 100.0).unwrap().1)
            .collect();
        for two in all.windows(2) {
            let far = (two[1] - two[0]).abs();
            assert!(far.min(1.0 - far) < 0.002, "{two:?}");
        }
    }
}
