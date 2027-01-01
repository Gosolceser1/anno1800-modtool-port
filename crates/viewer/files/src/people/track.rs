//! One actor who plays the loops of a .fc, and the record of it.
//!
//! The twin of `Track` in app/feedback_spawn_1800.py, which names the code of the games: the first loop runs once
//! (0x144033e10 of Anno 1800, 0x144576c00 of Anno 117), the second again and again, each pass made anew.
use super::document::{Config, Loop, Loops, Places};
use super::movement::{Piece, sample};
use super::numbers::Numbers;
use super::script::{Barrier, Compiler, Event, Pass, barriers_of};
use super::timeline::{Clip, Timeline};

/// Which barrier of which loop somebody has come to, and when.
#[derive(Clone, Copy)]
pub(super) struct Arrival {
    pub ms: i64,
    pub barrier: i64,
    pub place: (usize, usize),
}

/// Why a track stops for the others.
pub(super) enum Stop {
    /// Another pass of the second loop begins.
    Round,
    Arrived(Arrival),
    /// From here on it stands still.
    Ended,
}

/// A pass that is being played.
struct Played {
    pass: Pass,
    number: usize,
    /// A time in the pass, and what has to be added to a time from there on.
    starts: Vec<(i64, i64)>,
    waits: Vec<(i64, i64, bool)>,
    /// How many barriers it has come to.
    reached: usize,
}

enum At {
    Begin,
    Between,
    Round,
    Playing(Played),
    Ended,
}

/// Where somebody is when a pass begins; two equal ones can be joined.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Mark {
    /// Position, yaw, size and opacity, in thousandths.
    numbers: [i64; 6],
    sequence: Option<i64>,
}

pub(super) struct Track<'a> {
    pub config: &'a Config,
    pub number: usize,
    pub index: usize,
    pub compiler: Compiler<'a>,
    places: &'a Places,
    constants: &'a Numbers,
    /// All barriers of all states: the games count them all.
    pub registered: Vec<i64>,
    loops: Option<&'a Loops>,
    /// Why it does not play.
    pub problem: Option<&'static str>,
    pub dummy: String,
    pub now: i64,
    level: f64,
    /// A barrier never releases it.
    pub is_stuck: bool,
    /// The end of the record does not meet its beginning.
    pub jumps: bool,
    motion: Vec<(i64, i64, Piece)>,
    clips: Vec<Clip>,
    opacity: Vec<(i64, f64)>,
    scales: Vec<(i64, f64)>,
    pub rounds: Vec<(i64, Mark)>,
    /// One of them began like one before it.
    pub comes_back: bool,
    pub lead: i64,
    pub length: i64,
    at: At,
}

impl<'a> Track<'a> {
    pub fn new(
        places: &'a Places,
        config: &'a Config,
        [number, index]: [usize; 2],
        state: i64,
        compiler: Compiler<'a>,
        constants: &'a Numbers,
    ) -> Self {
        let definition = config.loops.get(&state).and_then(|&number| usize::try_from(number).ok());
        let loops = definition.and_then(|number| config.definitions.get(number));
        let has_any = loops.is_some_and(|loops| loops[0].is_some() || loops[1].is_some());
        Self {
            config,
            number,
            index,
            compiler,
            places,
            constants,
            registered: config
                .definitions
                .iter()
                .flatten()
                .flat_map(|own| barriers_of(own.as_ref()))
                .collect(),
            loops,
            problem: (!has_any).then_some("no loop for this state"),
            dummy: String::new(),
            now: 0,
            level: 1.0,
            is_stuck: false,
            jumps: false,
            motion: Vec::new(),
            clips: Vec::new(),
            opacity: vec![(0, 1.0)],
            scales: vec![(0, 1.0)],
            rounds: Vec::new(),
            comes_back: false,
            lead: 0,
            length: 0,
            at: At::Begin,
        }
    }

    fn own(&self, number: usize) -> Option<&'a Loop> {
        self.loops?[number].as_ref()
    }

    /// The barriers that it can still come to.
    pub fn ahead(&self) -> Vec<i64> {
        let from = usize::from(!self.rounds.is_empty());
        (from..3).flat_map(|number| barriers_of(self.own(number))).collect()
    }

    /// Play on to where it has to stop. *release*: when the barrier at which it waits lets it go; None: never.
    pub fn go_on(&mut self, release: Option<i64>) -> Stop {
        loop {
            match std::mem::replace(&mut self.at, At::Ended) {
                At::Begin => {
                    self.at = At::Between;
                    if let Some(first) = self.own(0) {
                        self.default_state(first);
                        if let Some(played) = self.pass(0, first) {
                            self.at = At::Playing(played);
                            if let Some(arrival) = self.next_barrier() {
                                return Stop::Arrived(arrival);
                            }
                        }
                    }
                }
                At::Between => {
                    let Some(second) = self.own(1).filter(|_| !self.is_stuck) else {
                        return self.stand();
                    };
                    let is_first = self.rounds.is_empty();
                    if second.resets || is_first && self.own(0).is_none() {
                        self.default_state(second);
                    }
                    if is_first {
                        self.compiler.is_locked = false;
                    }
                    let mark = self.mark();
                    self.comes_back |= self.rounds.iter().any(|own| own.1 == mark);
                    self.rounds.push((self.now, mark));
                    self.at = At::Round;
                    return Stop::Round;
                }
                At::Round => {
                    let Some(played) = self.own(1).and_then(|second| self.pass(1, second)) else {
                        return self.stand();
                    };
                    self.at = At::Playing(played);
                    if let Some(arrival) = self.next_barrier() {
                        return Stop::Arrived(arrival);
                    }
                }
                At::Playing(mut played) => {
                    if played.reached < played.pass.barriers.len() {
                        self.leave(&mut played, release);
                    }
                    let is_over = self.is_stuck || played.reached == played.pass.barriers.len();
                    self.at = At::Playing(played);
                    if !is_over {
                        if let Some(arrival) = self.next_barrier() {
                            return Stop::Arrived(arrival);
                        }
                    } else if let At::Playing(played) = std::mem::replace(&mut self.at, At::Between)
                    {
                        self.record(&played);
                    }
                }
                At::Ended => return Stop::Ended,
            }
        }
    }

    /// The barrier that the pass comes to next.
    fn next_barrier(&self) -> Option<Arrival> {
        let At::Playing(played) = &self.at else { return None };
        let Barrier { ms, number, .. } = played.pass.barriers.get(played.reached)?;
        let base = played.starts.last()?.1;
        Some(Arrival { ms: base + ms, barrier: *number, place: (played.number, played.reached) })
    }

    fn leave(&mut self, played: &mut Played, release: Option<i64>) {
        let Barrier { ms, shifts_clip, .. } = played.pass.barriers[played.reached];
        let arrival = played.starts.last().map_or(0, |start| start.1) + ms;
        let Some(release) = release else {
            self.is_stuck = true;
            if let Some((position, yaw)) = sample(&played.pass.pieces, ms) {
                (self.compiler.position, self.compiler.yaw) = (position, yaw);
            }
            played.pass.ms = ms;
            return;
        };
        played.starts.push((ms, release - ms));
        if release > arrival {
            played.waits.push((arrival, release, shifts_clip));
        }
        played.reached += 1;
    }

    /// None: the pass cannot run, or it takes no time.
    fn pass(&mut self, number: usize, own: &Loop) -> Option<Played> {
        let is_seen = self.level > self.constants.fade_rate;
        let show = (own.fades && own.is_visible != is_seen).then_some(own.is_visible);
        let pass = self.compiler.compile(own, show).filter(|pass| pass.ms != 0)?;
        Some(Played { pass, number, starts: vec![(0, self.now)], waits: Vec::new(), reached: 0 })
    }

    /// Visibility, place, facing and sequence that a loop starts from.
    fn default_state(&mut self, own: &Loop) {
        let is_seen =
            if own.fades { self.level > self.constants.fade_rate } else { own.is_visible };
        self.set_level(self.now, f64::from(u8::from(is_seen)));
        let dummy = self.places.start(own, self.index).unwrap_or_default();
        (self.compiler.position, self.compiler.yaw) = (dummy.position, dummy.yaw);
        if self.dummy.is_empty() {
            self.dummy = dummy.name;
        }
        if let Some(sequence) = own.sequence {
            self.start_clip(self.now, sequence, own.restarts);
        }
    }

    fn mark(&self) -> Mark {
        let [x, y, z] = self.compiler.position;
        let numbers = [x, y, z, self.compiler.yaw, self.compiler.scale, self.level];
        let sequence = self.clips.last().and_then(|clip| clip.sequence);
        Mark { numbers: numbers.map(|value| (value * 1000.0).round() as i64), sequence }
    }

    /// Put a pass into the record.
    fn record(&mut self, played: &Played) {
        self.record_motion(played);
        self.record_events(played);
        self.now = played.starts.last().map_or(0, |start| start.1) + played.pass.ms;
    }

    fn record_motion(&mut self, played: &Played) {
        let ends = played.starts.iter().skip(1).map(|start| start.0).chain([played.pass.ms]);
        for (&(begin, base), end) in played.starts.iter().zip(ends) {
            let mut at = 0;
            for &piece in &played.pass.pieces {
                let (first, last) = (at.max(begin), (at + piece.ms).min(end));
                if last > first {
                    self.motion.push((base + first, base + at, piece));
                    if last < at + piece.ms {
                        let (held, yaw) = piece.at((last - at) as f64);
                        self.motion.push((base + last, base + last, Piece::still(1, held, yaw)));
                    }
                }
                at += piece.ms;
            }
        }
    }

    fn record_events(&mut self, played: &Played) {
        let last = played.pass.ms - 1;
        for &(arrival, release, shifts_clip) in &played.waits {
            if let Some(&Clip { sequence, since, .. }) = self.clips.last().filter(|_| shifts_clip) {
                self.clips.push(Clip { at: release, sequence, since: since + release - arrival });
            }
        }
        let mut events: Vec<&(i64, Event)> =
            played.pass.events.iter().filter(|(local, _)| (0..=last).contains(local)).collect();
        events.sort_by_key(|(local, _)| *local);
        let mut fade = None;
        for &&(local, event) in &events {
            let at = recorded(&played.starts, local);
            match event {
                Event::Play { sequence, restarts } => self.start_clip(at, sequence, restarts),
                Event::Scale(scale) => self.scales.push((at, scale)),
                Event::Show { is_shown, fades } => {
                    if let Some((begin, is_shown)) = fade.take() {
                        self.fade(begin, is_shown, local, &played.starts);
                    }
                    let is_so = if is_shown { self.level >= 1.0 } else { self.level <= 0.0 };
                    if !is_so && fades {
                        fade = Some((local, is_shown));
                    } else if !is_so {
                        self.set_level(at, f64::from(u8::from(is_shown)));
                    }
                }
            }
        }
        if let Some((begin, is_shown)) = fade {
            self.fade(begin, is_shown, last, &played.starts);
        }
    }

    fn start_clip(&mut self, at: i64, sequence: i64, restarts: bool) {
        if !restarts && self.clips.last().is_some_and(|clip| clip.sequence == Some(sequence)) {
            return;
        }
        while self.clips.last().is_some_and(|clip| clip.at >= at) {
            self.clips.pop();
        }
        self.clips.push(Clip { at, sequence: Some(sequence), since: at });
    }

    /// It comes or goes evenly, as long as the time of the pass runs.
    fn fade(&mut self, begin: i64, is_shown: bool, until: i64, starts: &[(i64, i64)]) {
        let until = until.min(begin + self.constants.fade_ms);
        let rate = self.constants.fade_rate;
        let level = |local: i64| {
            let share = ((local - begin) as f64 * rate).min(1.0);
            if is_shown { share } else { 1.0 - share }
        };
        self.set_level(recorded(starts, begin), level(begin));
        for two in starts.windows(2) {
            let (base, cut) = (two[0].1, two[1].0);
            if begin < cut && cut <= until {
                self.opacity.push((cut + base, level(cut)));
                self.opacity.push((recorded(starts, cut), level(cut)));
            }
        }
        self.level = level(until);
        self.opacity.push((recorded(starts, until), self.level));
    }

    /// All at once: what was before holds until then.
    fn set_level(&mut self, at: i64, level: f64) {
        self.level = level;
        let before = self.opacity.last().map_or(level, |mark| mark.1);
        self.opacity.extend([(at, before), (at, level)]);
    }

    /// No further pass: it stays, and its last sequence goes on.
    fn stand(&mut self) -> Stop {
        self.motion.push((
            self.now,
            self.now,
            Piece::still(1, self.compiler.position, self.compiler.yaw),
        ));
        let sequence =
            self.clips.last().and_then(|clip| clip.sequence).filter(|&sequence| sequence > 0);
        let ms = sequence.map_or(0, |sequence| self.compiler.player.sequence_ms(sequence));
        self.lead = self.now;
        self.length = self.now + if ms != 0 { ms } else { self.constants.milliseconds as i64 };
        self.at = At::Ended;
        Stop::Ended
    }

    /// Repeat the longest stretch between two equal beginnings of the second loop.
    pub fn close(&mut self) {
        if let Some((lead, length, jumps)) = stretch(&self.rounds) {
            (self.lead, self.length, self.jumps) = (lead, length, jumps);
        }
    }

    pub fn timeline(self) -> Timeline {
        let length = self.length;
        let mut motion = self.motion;
        let count = motion.iter().filter(|own| own.0 < length).count();
        if count == 0 {
            motion.truncate(1);
        } else {
            motion.retain(|own| own.0 < length);
        }
        let mut clips = self.clips;
        clips.retain(|clip| clip.at < length);
        if clips.is_empty() {
            clips.push(Clip { at: 0, sequence: None, since: 0 });
        }
        let kept = |mut marks: Vec<(i64, f64)>| {
            marks.retain(|mark| mark.0 <= length);
            marks
        };
        let (opacity, scales) = (kept(self.opacity), kept(self.scales));
        let own = Timeline { motion, clips, opacity, scales, lead: self.lead, length };
        if self.jumps { own.softened(self.constants.fade_ms) } else { own }
    }
}

/// When a time in the pass is played: at a barrier, after its release.
fn recorded(starts: &[(i64, i64)], local: i64) -> i64 {
    local + starts.iter().rev().find(|start| start.0 <= local).map_or(0, |start| start.1)
}

/// The longest stretch between two equal *marks*, else from the first to the last, which jumps.
pub(super) fn stretch<T: PartialEq>(marks: &[(i64, T)]) -> Option<(i64, i64, bool)> {
    let after = |place: usize| &marks[place + 1..];
    let spans = marks.iter().enumerate().flat_map(|(place, (first, mark))| {
        after(place)
            .iter()
            .filter(move |(_, other)| other == mark)
            .map(move |(last, _)| (last - first, *first, *last))
    });
    match spans.max() {
        Some((_, first, last)) => Some((first, last, false)),
        None => Some((marks.first()?.0, marks.last()?.0, true)),
    }
}
