//! When a particle effect runs, and what is still there of it after its sequence has switched it off: nothing new is
//! born then, and what is in the air lives on to its end. `Invincible` effects fade away instead.
//!
//! Anno1800.exe: 0x141dbc1d0 switches, 0x141cb48b0 sets the time, 0x141cb49d0 and 0x141cb5920 say how long it stays,
//! 0x141cb52f0 marks what is born; Anno117.exe: 0x1424777d0, 0x1424c52e0, 0x1424c65b0, 0x1424c5e70. The marks are used
//! by functions_particle.fxh and particle_bindless.fx (GetParticleAliveFac).
use std::sync::Arc;

use crate::game::Which;
use crate::program::Program;
use crate::sequence::{Clock, State, Window};

/// Two moments that are this near to each other are one: the rounds of a sequence meet.
const SAME: f64 = 1e-6;
/// All of the marks set.
pub const ALL: [u32; 8] = [u32::MAX; 8];

/// Seconds that an effect takes to fade in and out, and the number that stands for the first when it comes back while
/// it still fades.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fades {
    pub seconds: f64,
    pub back: f64,
}

impl Fades {
    /// None: NOT FOUND in the exe.
    pub(crate) fn read(program: &Program, which: Which) -> Option<Self> {
        let places = match which {
            Which::Anno1800 => [
                (0x141CB4A4B, "f3 0f 10 2d ?? ?? ?? ?? f3 0f 10 1d"),
                (0x141CB4ADC, "f3 0f 59 0d ?? ?? ?? ?? f3 48 0f 2c"),
            ],
            Which::Anno117 => [
                (0x1424C5378, "c5 fa 10 2d ?? ?? ?? ??"),
                (0x1424C548D, "c5 f2 59 15 ?? ?? ?? ?? c4 e1 fa 2c c2 2b d0"),
            ],
        };
        let [seconds, back] = places.map(|(at, pattern)| {
            let (at, code) = program.located(at, pattern)?;
            let step = i32::from_le_bytes(code[4..8].try_into().ok()?);
            let place = (at + 8).checked_add_signed(step.into())?;
            program.exactly(place).map(|raw| f64::from(f32::from_le_bytes(raw)) / 1000.0)
        });
        Some(Self { seconds: seconds?, back: back? })
    }
}

/// What the end of a window does.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Ends {
    /// Its object is taken away, and all of it with it.
    #[default]
    Gone,
    /// It is only switched off. *keeps_time*, Anno 1800: one that loops goes on by the time of its object and does not
    /// begin anew when it is switched on again, and an effect runs as fast as the sequence. What Anno 117 does there
    /// is in protected code: UNKNOWN; it begins anew, and at its own speed.
    Off { keeps_time: bool, fades: Option<Fades> },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Run {
    /// From when the object is there.
    Own,
    /// While its sequence has it on.
    Windows { clock: Arc<Clock>, windows: Vec<Window>, ends: Ends },
}

/// What of its file and of its entry counts for its end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Habits {
    /// The seconds of one run, with the TimeScale of the entry.
    pub period: f64,
    /// So many frames has a run.
    pub frames: usize,
    pub is_looped: bool,
    pub is_invincible: bool,
    /// Its particles move with what it hangs on.
    pub is_bound: bool,
}

/// An effect in one moment.
#[derive(Clone, Debug, PartialEq)]
pub struct Now {
    /// How long it has been running, before `Look::speed`.
    pub since: f64,
    /// How much of its alpha is left.
    pub share: f64,
    /// Its time goes so many times as fast as that of the object.
    rate: f64,
    /// When something was born, from the first to the last; None: always.
    births: Option<Vec<[f64; 2]>>,
    now: f64,
}

impl Now {
    fn always(since: f64) -> Self {
        Self { since, share: 1.0, rate: 1.0, births: None, now: since }
    }

    /// The mark of each frame of a run: what is born there is to be seen. *since*: `Self::since`, with what else the
    /// viewer adds to it.
    pub fn marks(&self, since: f64, own: &Habits) -> [u32; 8] {
        let Some(births) = &self.births else { return ALL };
        let frames = own.frames.clamp(1, 256);
        let each = own.period / own.frames.max(1) as f64;
        let place = since / each;
        let current = place.floor();
        let mut marks = [0; 8];
        for ago in 0..frames {
            // When its time came to that frame last.
            let born = self.now - (place - current + ago as f64) * each / self.rate;
            let is_born = |one: &[f64; 2]| born >= one[0] - SAME && born < one[1] - SAME;
            if births.iter().any(is_born) {
                let frame = (current - ago as f64).rem_euclid(frames as f64) as usize;
                marks[frame / 32] |= 1 << (frame % 32);
            }
        }
        marks
    }
}

impl Run {
    pub(crate) fn windows(state: &State, effect: usize, ends: Ends) -> Option<Self> {
        let own = state.effects.iter().filter(|one| one.effect == effect);
        let windows: Vec<Window> = own.copied().collect();
        let clock = state.own.clone().filter(|_| !windows.is_empty())?;
        Some(Self::Windows { clock, windows, ends })
    }

    /// How long it has been running, before `Look::speed`, this many seconds after the object began to play. None: it
    /// is not switched on now.
    pub fn since(&self, seconds: f64) -> Option<f64> {
        let Self::Windows { clock, windows, .. } = self else { return Some(seconds) };
        let now = clock.place(seconds);
        let is_on = |one: &&Window| now >= one.start && (now < one.end || one.end >= clock.length);
        // The clock has the speed of the sequence; the effect itself ages by the seconds of the viewer.
        windows.iter().find(is_on).map(|one| (now - one.start) / clock.speed)
    }

    /// The same, with what is left of it after its end. None: nothing is.
    pub fn at(&self, now: f64, own: &Habits) -> Option<Now> {
        let Self::Windows { clock, windows, ends } = self else { return Some(Now::always(now)) };
        let Ends::Off { keeps_time, fades } = *ends else {
            return self.since(now).map(Now::always);
        };
        let rate = if keeps_time { clock.speed } else { 1.0 };
        let period = own.period / rate;
        let fades = fades.filter(|_| own.is_invincible);
        let back = 3.0 * period + fades.map_or(0.0, |own| own.seconds + own.back);
        let (all, begins) = switched(clock, windows, now - back, now);
        let last = *all.last()?;
        let begin = *begins.last()?;
        let is_on = now < last[1];
        let goes_on = own.is_looped && keeps_time;
        let since = if goes_on { now } else { now - begin } * rate;
        if !own.is_looped && since > own.period {
            return None;
        }
        let share = match fades {
            Some(fades) => faded(&all, now, own.is_looped, fades),
            // Without its numbers it stays as long as any other.
            None => f64::from(is_on || now - last[1] <= period),
        };
        if share <= 0.0 {
            return None;
        }
        let births = (!own.is_invincible).then(|| births(&all, &begins, period, own));
        Some(Now { since, share, rate, births, now })
    }
}

/// When it was on, up to *to* and at least from *from* on, in seconds of the object; and when it began.
fn switched(clock: &Clock, windows: &[Window], from: f64, to: f64) -> (Vec<[f64; 2]>, Vec<f64>) {
    let is_looped = clock.is_looped && clock.length > 0.0;
    let round = |at: f64| (at.max(0.0) * clock.speed / clock.length).floor() as i64;
    let rounds = if is_looped { (round(from) - 1).max(0)..=round(to) } else { 0..=0 };
    let mut all = Vec::new();
    for round in rounds {
        let begins = if is_looped { round as f64 * clock.length } else { 0.0 };
        for one in windows.iter().filter(|one| one.end > one.start) {
            // One that plays once stays at its end, and so does what is on there.
            let stays = !is_looped && one.end >= clock.length;
            let end = if stays { f64::INFINITY } else { (begins + one.end) / clock.speed };
            let own = [(begins + one.start) / clock.speed, end];
            if own[0] <= to {
                all.push(own);
            }
        }
    }
    all.sort_by(|one, two| one[0].total_cmp(&two[0]));
    let (mut found, mut begins): (Vec<[f64; 2]>, Vec<f64>) = (Vec::new(), Vec::new());
    for own in all {
        match found.last_mut() {
            Some(last) if own[0] <= last[1] + SAME => {
                // One ends in the same moment as the next begins: it is off in between.
                if own[0] >= last[1] - SAME {
                    begins.push(own[0]);
                }
                last[1] = last[1].max(own[1]);
            }
            _ => {
                begins.push(own[0]);
                found.push(own);
            }
        }
    }
    (found, begins)
}

/// When something was born that is still marked as alive.
fn births(all: &[[f64; 2]], begins: &[f64], period: f64, own: &Habits) -> Vec<[f64; 2]> {
    let mut found: Vec<[f64; 2]> = Vec::new();
    let mut before: Option<[f64; 2]> = None;
    for one in all {
        // The marks go on as long as it is there. When it was away for more than a run they are all set or all
        // cleared as it comes back: set where its particles move with it (0x141cb5d40, 0x1424c6cb0).
        let left = before.map(|last| match begins.iter().rfind(|begin| **begin < last[1]) {
            Some(begin) if !own.is_looped => last[1].min(*begin) + period,
            _ => last[1] + period,
        });
        let is_new = left.is_none_or(|left| one[0] - left > period);
        // Where the object opens it has been there for long: a choice of the viewer.
        let is_full = is_new && (own.is_bound || one[0] <= SAME);
        if is_new {
            found.clear();
        }
        found.push([if is_full { f64::NEG_INFINITY } else { one[0] }, one[1]]);
        before = Some(*one);
    }
    found
}

/// How much is seen of one that fades, *now*.
fn faded(all: &[[f64; 2]], now: f64, is_looped: bool, own: Fades) -> f64 {
    let mut began: Option<f64> = None; // node+0x54, part+0x3c
    let still = |began: Option<f64>, at: f64| began.filter(|own_at| at - own_at <= own.seconds);
    for one in all {
        // Where the object opens it is there at once: a choice of the viewer.
        began = match still(began, one[0]) {
            _ if !is_looped || one[0] <= SAME => None,
            None => Some(one[0]),
            Some(last) => Some(one[0] - (1.0 - (one[0] - last) / own.seconds).max(0.0) * own.back),
        };
        if one[1] <= now {
            let left = |last: f64| (1.0 - ((one[1] - last) / own.seconds).min(1.0)) * own.seconds;
            began = Some(still(began, one[1]).map_or(one[1], |last| one[1] - left(last)));
        }
    }
    let is_on = all.last().is_some_and(|last| now < last[1]);
    match (is_on, began) {
        (true, None) => 1.0,
        (true, Some(began)) => ((now - began) / own.seconds).min(1.0),
        (false, began) => began.map_or(0.0, |began| (1.0 - (now - began) / own.seconds).max(0.0)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FADES: Fades = Fades { seconds: 1.2, back: 1.5 };

    fn run(window: [f64; 2], length: f64, speed: f64, is_looped: bool, keeps_time: bool) -> Run {
        let clock = Clock { script: None, length, is_looped, speed, raised: Vec::new() };
        let windows = vec![Window { effect: 0, start: window[0], end: window[1] }];
        let ends = Ends::Off { keeps_time, fades: Some(FADES) };
        Run::Windows { clock: Arc::new(clock), windows, ends }
    }

    const SMOKE: Habits =
        Habits { period: 2.0, frames: 20, is_looped: true, is_invincible: false, is_bound: true };

    fn many(run: &Run, at: f64, own: &Habits) -> Option<u32> {
        let now = run.at(at, own)?;
        Some(now.marks(now.since, own).iter().map(|own| own.count_ones()).sum())
    }

    #[test]
    fn what_is_in_the_air_lives_on() {
        let run = run([3.0, 5.0], 20.0, 1.0, true, true);
        assert_eq!(many(&run, 2.9, &SMOKE), None);
        // It has been away for long, and is there as a whole when it is bound.
        let all = |at, own: &Habits| many(&run, at, own);
        assert!(all(3.0, &SMOKE) == Some(20) && all(4.9, &SMOKE) == Some(20));
        assert_eq!([5.51, 6.51, 7.01].map(|at| all(at, &SMOKE)), [Some(14), Some(4), None]);
        let free = Habits { is_bound: false, ..SMOKE };
        assert_eq!([3.51, 4.51, 5.51].map(|at| all(at, &free)), [Some(6), Some(16), Some(14)]);
        assert_eq!(run.at(4.0, &SMOKE).unwrap().since, 4.0);
    }

    #[test]
    fn a_new_round_does_not_stop_the_smoke() {
        let own = run([0.0, 3.0], 3.0, 1.0, true, true);
        assert_eq!(own.at(7.5, &SMOKE).unwrap().since, 7.5);
        assert_eq!(many(&own, 7.5, &SMOKE), Some(20));
        // One that plays once begins with each round, and one of Anno 117 too.
        let once = Habits { is_looped: false, ..SMOKE };
        assert_eq!((own.at(7.5, &once).unwrap().since, own.at(8.5, &once)), (1.5, None));
        assert_eq!(run([0.0, 3.0], 3.0, 1.0, true, false).at(7.5, &SMOKE).unwrap().since, 1.5);
        let fast = run([1.0, 3.0], 3.0, 2.0, false, true);
        assert_eq!(fast.at(1.0, &once).unwrap().since, 1.0);
        assert_eq!(fast.at(1.6, &once), None);
    }

    #[test]
    fn a_short_break_leaves_a_gap() {
        let own = run([0.0, 4.0], 5.0, 1.0, true, true);
        // Half a second into the second round: the last second nothing was born.
        assert_eq!(many(&own, 5.51, &SMOKE), Some(6 + 4));
    }

    #[test]
    fn an_invincible_one_fades() {
        let own = Habits { is_invincible: true, ..SMOKE };
        let run = run([3.0, 6.0], 6.6, 1.0, true, true);
        let share = |at| run.at(at, &own).map(|own| (own.share * 1000.0).round() / 1000.0);
        assert_eq!([3.6, 5.0, 6.6 + 0.3].map(share), [Some(0.5), Some(1.0), Some(0.25)]);
        assert_eq!(share(6.6 + 0.7), None);
        assert_eq!(run.at(5.0, &own).unwrap().marks(5.0, &own), ALL);
        let once = Habits { is_looped: false, period: 9.0, ..own };
        assert_eq!(run.at(3.1, &once).unwrap().share, 1.0);
        // It comes back after half of the way: a bit more than half is there at once.
        let all = [[3.0, 6.0], [6.6, 9.0]];
        assert!((faded(&all, 6.6, true, FADES) - 0.625).abs() < 1e-9);
    }

    /// Reads the installed games.
    #[test]
    #[ignore]
    fn the_times_are_in_both_programs() {
        let steam = "C:/Program Files (x86)/Steam/steamapps/common";
        for folder in ["Anno 1800", "Anno 117 - Pax Romana"] {
            let game = crate::game::Game::open(&std::path::Path::new(steam).join(folder)).unwrap();
            let program = Program::open(&game.exe()).unwrap();
            assert_eq!(Fades::read(&program, game.which), Some(FADES), "{folder}");
        }
    }

    /// Counts what ends before its sequence does, in all files of the installed games.
    #[test]
    #[ignore = "reads the installed games of ANNO_GAMES"]
    fn how_many_are_switched_off() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = crate::game::Game::open(folder.as_ref()).unwrap();
            let names: Vec<String> =
                game.names().filter(|own| own.ends_with(".cfg")).map(str::to_owned).collect();
            let mut effects = std::collections::HashMap::new();
            let mut many = std::collections::BTreeMap::<String, (usize, String)>::new();
            let mut most = 0;
            for name in &names {
                let Ok(bytes) = game.bytes(name) else { continue };
                let root = crate::cfg::Node::read(&String::from_utf8_lossy(&bytes));
                let sequences = crate::sequence::Sequences::read(&root);
                let entries: Vec<_> = root.entries("particles", "PARTICLE").collect();
                for own in &sequences.all {
                    for one in &own.effects {
                        let Some(entry) = entries.get(one.effect) else { continue };
                        let file = crate::emitter::named(entry);
                        let known = effects.entry(file.clone()).or_insert_with(|| {
                            let bytes = game.bytes(&game.loaded_cfg(&file)).ok()?;
                            let units = crate::rdp::Units::read(&game).ok()?;
                            let rdp = crate::rdp::Rdp::read(&bytes, units).ok()?;
                            Some((rdp.looped, rdp.invincible, rdp.frame_count))
                        });
                        let Some((looped, invincible, frames)) = *known else { continue };
                        most = most.max(frames);
                        let mut tell = |what: &str| {
                            let own = many.entry(what.into()).or_default();
                            own.0 += 1;
                            own.1 = format!("{name} {}", own_id(own_name(&file), one));
                        };
                        tell(if looped { "looped" } else { "once" });
                        if own.speed != 1.0 {
                            tell(&format!("speed {}", own.speed));
                        }
                        if one.end < own.length {
                            tell(&format!("off early, looped {looped}, invincible {invincible}"));
                        } else if own.is_looped && looped && one.start <= 0.0 {
                            tell("goes on over the rounds");
                        }
                    }
                }
            }
            println!("{folder}: {} files, most frames {most}", names.len());
            many.iter().for_each(|(what, (many, last))| println!("  {many} {what}: {last}"));
            assert!(most <= 256);
        }
    }

    fn own_name(file: &str) -> &str {
        file.rsplit('/').next().unwrap_or(file)
    }

    fn own_id(file: &str, own: &Window) -> String {
        format!("{file} {} to {}", own.start, own.end)
    }
}
