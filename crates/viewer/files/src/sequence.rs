//! What a .cfg plays, and the condition bits that this raises while it runs.
//!
//! The twin of the parts of app/cfg_text.py, app/state_clock.py and app/sequence_models.py that decide what stands in
//! a still picture; they name the code of the games.
use std::collections::HashSet;
use std::ops::RangeInclusive;
use std::sync::Arc;

use crate::cfg::Node;

/// A mask that lasts less than a frame at 30 frames a second is no state of its own. The viewer's choice.
const SHORTEST: f64 = 1.0 / 30.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clip {
    pub model: usize,
    pub animation: usize,
    /// Seconds on the clock of the sequence.
    pub start: f64,
    pub end: f64,
    /// So long it runs beside the one before it of its model, by the order of the tracks: both games
    /// count it when they have read the file (Anno 1800 0x141cc9af0, Anno 117 0x1424d8a6f).
    pub beside: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Raised {
    pub bits: u32,
    pub start: f64,
    pub end: f64,
}

/// When a sequence runs one of the particle effects of its file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    /// Its number among the PARTICLE entries.
    pub effect: usize,
    pub start: f64,
    pub end: f64,
}

/// When a sequence begins a sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sounded {
    /// That of the sound in the game's assets.
    pub guid: i64,
    pub start: f64,
    /// It sounds until the sequence stops.
    pub is_looped: bool,
}

/// A stretch of a script in which one sequence plays, in seconds. The sequence began at `since`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Run {
    pub start: f64,
    pub end: f64,
    pub sequence: i64,
    pub since: f64,
}

/// What somebody plays one after the other. It repeats from `lead` on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Script {
    pub runs: Vec<Run>,
    pub lead: f64,
    pub length: f64,
}

impl Script {
    /// Where it is this long after it began.
    pub fn place(&self, seconds: f64) -> f64 {
        let at = seconds.max(0.0);
        if at < self.length || self.length <= self.lead {
            return at;
        }
        self.lead + (at - self.lead).rem_euclid(self.length - self.lead)
    }

    /// What runs then, by its number in `runs`, and for how long. None: nothing is seen.
    pub fn at(&self, seconds: f64) -> Option<(usize, f64)> {
        let at = self.place(seconds);
        let number = self.runs.iter().position(|run| run.start <= at && at < run.end)?;
        Some((number, at - self.runs[number].since))
    }
}

/// The time of a sequence, and the bits that it raises.
#[derive(Clone, Debug, PartialEq)]
pub struct Clock {
    /// That of somebody who plays several sequences, with the time of each run.
    pub script: Option<(Script, Vec<Arc<Clock>>)>,
    pub length: f64,
    pub is_looped: bool,
    pub speed: f64,
    pub raised: Vec<Raised>,
}

impl Clock {
    /// Where it is, in its own seconds, this long after it began.
    pub fn place(&self, seconds: f64) -> f64 {
        let own = seconds * self.speed;
        match (self.length > 0.0, self.is_looped) {
            (false, _) => own,
            (true, true) => own.rem_euclid(self.length),
            (true, false) => own.min(self.length),
        }
    }

    /// The bits that are up this long after it began.
    pub fn at(&self, seconds: f64) -> u32 {
        if let Some((script, clocks)) = &self.script {
            return script.at(seconds).map_or(0, |(run, since)| clocks[run].at(since));
        }
        let own = if self.is_looped { self.place(seconds) } else { seconds * self.speed };
        let is_up = |one: &&Raised| own >= one.start && (own < one.end || one.end >= self.length);
        self.raised.iter().filter(is_up).fold(0, |bits, one| bits | one.bits)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sequence {
    pub id: i64,
    pub speed: f64,
    pub is_looped: bool,
    pub length: f64,
    pub clips: Vec<Clip>,
    pub raised: Vec<Raised>,
    pub effects: Vec<Window>,
    pub sounds: Vec<Sounded>,
    /// While it plays the models of its file do not glow by day (DisableEffects). The bit EffectsEnabled of an instance:
    /// model_common.fxh multiplies the blue of the normal map by it, not the glow at night, in both games.
    pub dims: bool,
}

/// Whether that field is switched on.
fn is_set(text: &str) -> bool {
    matches!(text.to_lowercase().as_str(), "1" | "true" | "yes")
}

impl Sequence {
    fn read(node: &Node) -> Self {
        let mut own = Self {
            id: node.value("sequenceid").parse().unwrap_or(0),
            speed: node.number("speed").filter(|&speed| speed > 0.0).unwrap_or(1.0),
            is_looped: match node.value("looped") {
                "" => true,
                text => is_set(text),
            },
            length: 0.0,
            clips: Vec::new(),
            raised: Vec::new(),
            effects: Vec::new(),
            sounds: Vec::new(),
            dims: is_set(node.value("disableeffects")),
        };
        own.elements(node);
        own.goes_beside();
        own.clips.sort_by(|one, other| one.start.total_cmp(&other.start));
        own
    }

    /// The clips still stand in the order of their tracks.
    fn goes_beside(&mut self) {
        for at in 1..self.clips.len() {
            let own = self.clips[at];
            let before = self.clips[..at].iter().rfind(|other| other.model == own.model);
            self.clips[at].beside = before.map_or(0.0, |before| (before.end - own.start).max(0.0));
        }
    }

    fn elements(&mut self, node: &Node) {
        for one in &node.children {
            if one.name != "trackelement" {
                self.elements(one);
                continue;
            }
            let seconds = |name| one.number(name).unwrap_or(0.0) / 1000.0;
            let (start, end) = (seconds("starttime"), seconds("endtime"));
            self.length = self.length.max(end);
            match one.value("type") {
                "1" => {
                    let effect = one.value("particleid").parse().unwrap_or(0);
                    self.effects.push(Window { effect, start, end });
                    continue;
                }
                "3" => {
                    let is_looped = !matches!(one.value("looped"), "" | "0");
                    let guid = one.value("guid").parse();
                    self.sounds.extend(guid.map(|guid| Sounded { guid, start, is_looped }));
                    continue;
                }
                "2" => {
                    if let Ok(bits) = one.value("condition").parse() {
                        self.raised.push(Raised { bits, start, end });
                    }
                }
                _ => {}
            }
            if let (Ok(model), Ok(animation)) =
                (one.value("modelid").parse(), one.value("animationid").parse())
            {
                self.clips.push(Clip { model, animation, start, end, beside: 0.0 });
            }
        }
    }

    /// The bits that are up after *seconds* of its own clock.
    fn at(&self, seconds: f64) -> u32 {
        let is_up =
            |one: &&Raised| seconds >= one.start && (seconds < one.end || one.end >= self.length);
        self.raised.iter().filter(is_up).fold(0, |bits, one| bits | one.bits)
    }

    /// The masks that last, in the order they come.
    fn masks(&self) -> Vec<u32> {
        let mut moments = vec![0.0];
        moments.extend(self.raised.iter().flat_map(|one| [one.start, one.end]));
        moments.retain(|&moment| self.length <= 0.0 || moment < self.length);
        moments.sort_by(f64::total_cmp);
        moments.dedup();
        let last = if self.length > 0.0 { self.length } else { f64::INFINITY };
        let ends = moments.iter().skip(1).copied().chain([last]);
        moments
            .iter()
            .zip(ends)
            .filter(|(start, end)| end - **start >= SHORTEST)
            .map(|(&at, _)| self.at(at))
            .collect()
    }
}

/// The state of a .cfg while it plays: its own bits, and those that come down from the file that holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    /// None: it plays nothing of its own.
    pub sequence: Option<i64>,
    /// Every bit that is up at some time.
    pub bits: u32,
    masks: Vec<u32>,
    clips: Vec<usize>,
    /// What raises the bits: its own sequence, and those of the files that hold it.
    pub clocks: Vec<Arc<Clock>>,
    /// The time of its own sequence, and the effects that this starts.
    pub own: Option<Arc<Clock>>,
    pub effects: Vec<Window>,
    /// `Sequence::dims` of what plays.
    pub dims: bool,
    /// The file has sequences and is told to play one that it does not have (`Sequences::handed`).
    pub is_idle: bool,
}

fn distinct(masks: impl IntoIterator<Item = u32>) -> Vec<u32> {
    let mut found = Vec::new();
    for mask in masks {
        if !found.contains(&mask) {
            found.push(mask);
        }
    }
    found
}

impl State {
    /// These bits all the time.
    pub fn steady(bits: u32) -> Self {
        let raised = vec![Raised { bits, start: 0.0, end: 0.0 }];
        let clock = Clock { script: None, length: 0.0, is_looped: true, speed: 1.0, raised };
        Self {
            sequence: None,
            bits,
            masks: vec![bits],
            clips: Vec::new(),
            clocks: vec![Arc::new(clock)],
            own: None,
            effects: Vec::new(),
            dims: false,
            is_idle: false,
        }
    }

    fn of(sequence: &Sequence, placed: u32) -> Self {
        let mut raised = sequence.raised.clone();
        raised.push(Raised { bits: placed, start: 0.0, end: sequence.length });
        let (length, is_looped, speed) = (sequence.length, sequence.is_looped, sequence.speed);
        let clock = Arc::new(Clock { script: None, length, is_looped, speed, raised });
        Self {
            sequence: Some(sequence.id),
            bits: sequence.raised.iter().fold(placed, |bits, one| bits | one.bits),
            masks: sequence.masks().into_iter().map(|mask| mask | placed).collect(),
            clips: sequence.clips.iter().map(|clip| clip.model).collect(),
            clocks: vec![clock.clone()],
            own: Some(clock),
            effects: sequence.effects.clone(),
            dims: sequence.dims,
            is_idle: false,
        }
    }

    /// All that is up together at some time.
    pub(crate) fn masks(&self) -> &[u32] {
        &self.masks
    }

    fn always(&self) -> u32 {
        self.masks.iter().copied().reduce(|all, mask| all & mask).unwrap_or(0)
    }

    /// The bits that are up at some times and not at others.
    pub fn changing(&self) -> u32 {
        if self.masks.iter().any(|mask| *mask != self.masks[0]) {
            self.bits & !self.always()
        } else {
            0
        }
    }

    /// It with the bits of *above* as well.
    #[must_use]
    pub fn under(self, above: &Self) -> Self {
        let both = self.bits | above.bits;
        if both == self.bits && both == self.always() {
            return self;
        }
        let or_none = |masks: &[u32]| {
            if masks.is_empty() { vec![0] } else { distinct(masks.iter().copied()) }
        };
        let lows = or_none(&self.masks);
        let pairs = or_none(&above.masks)
            .into_iter()
            .flat_map(|high| lows.iter().map(move |low| low | high));
        let clocks = above.clocks.iter().chain(&self.clocks).cloned().collect();
        Self { bits: both, masks: distinct(pairs), clocks, ..self }
    }

    /// The bits under which it first draws an entry that waits for *need* (0: for none).
    pub fn first(&self, need: u32) -> u32 {
        if self.changing() == 0 {
            return self.bits;
        }
        self.masks
            .iter()
            .copied()
            .find(|mask| need == 0 || mask & need != 0)
            .unwrap_or(self.masks[0])
    }
}

/// What a viewer lets an object do. The numbers of sequences and states are the caller's, who has them from the game's
/// files: assets.xml has the list `SequenceIDs` for Anno 1800, sequence_action.lua the actions of Anno 117.
#[derive(Clone, Debug, Default)]
pub struct Play {
    /// The sequence that was asked for.
    pub sequence: Option<i64>,
    /// Without one: the first looped sequence with a number in the first of these ranges that has any.
    pub preferred: Vec<RangeInclusive<i64>>,
    /// The bits that an object has up as it stands on an island (Anno 1800): `Game::placed`, which `parts::whole` asks.
    pub placed: u32,
    /// The bits that say what became of an object. An entry that waits for one of them is not shown by default, even in
    /// a file that plays nothing.
    pub fates: u32,
    /// Anno 1800: the draw flags of the object itself (`cloth::sails_1800`).
    pub flags: u32,
    /// It has just begun something else, and its sails go in or out. None: that is long past.
    pub turns: Option<Turns>,
}

/// How the sails of something follow what it does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Turns {
    /// Anno 1800: at once let out, or taken in when it has stood for so many seconds.
    After(f64),
    /// Anno 117: as the .cfg has them in this sequence, which it played before.
    From(Option<i64>),
}

/// The sequences of one .cfg, and which models they move.
pub struct Sequences {
    pub all: Vec<Sequence>,
    /// How many clips each model has.
    clips: Vec<usize>,
    /// Whether an entry waits for one of `Play::fates`, by its conditions.
    conditions: Vec<u32>,
    /// The models that some sequence moves.
    named: HashSet<usize>,
    /// The effects that some sequence starts.
    started: HashSet<usize>,
}

/// The last of each number, in the order of the file.
fn kept(all: Vec<Sequence>) -> Vec<Sequence> {
    let mut known = HashSet::new();
    let mut all: Vec<_> = all.into_iter().rev().filter(|one| known.insert(one.id)).collect();
    all.reverse();
    all
}

impl Sequences {
    pub fn read(root: &Node) -> Self {
        let all: Vec<Sequence> =
            root.entries("sequences", "SEQUENCE").map(Sequence::read).collect();
        let count =
            |list: &Node| list.children.iter().filter(|one| one.is_type("ANIMATION")).count();
        let models: Vec<Option<&Node>> =
            root.entries("models", "MODEL").map(|model| model.child("animations")).collect();
        // The old files have one list for all of their models.
        let shared =
            if models.iter().any(Option::is_some) { None } else { root.find("animations") };
        let mut clips: Vec<usize> =
            models.iter().map(|own| own.or(shared).map_or(0, count)).collect();
        if clips.is_empty() {
            clips.push(shared.map_or(0, count));
        }
        let mut conditions = Vec::new();
        gather(root, &mut conditions);
        let named = all.iter().flat_map(|one| &one.clips).map(|clip| clip.model).collect();
        let started = all.iter().flat_map(|one| &one.effects).map(|one| one.effect).collect();
        // Of several with one number the games start the last (`handed`), so the others never play.
        Self { all: kept(all), clips, conditions, named, started }
    }

    /// Whether an entry of the file waits for one of these *bits*.
    pub fn waits_for(&self, bits: u32) -> bool {
        self.conditions.iter().any(|own| own & bits != 0)
    }

    fn moves(&self, sequence: &Sequence) -> bool {
        sequence
            .clips
            .iter()
            .any(|clip| self.clips.get(clip.model).is_some_and(|&count| clip.animation < count))
    }

    fn preferred<'a>(&self, among: &[&'a Sequence], play: &Play) -> Option<&'a Sequence> {
        play.preferred
            .iter()
            .find_map(|range| among.iter().find(|one| range.contains(&one.id)))
            .copied()
    }

    /// The one that is asked for, also when it has no clips (`puts_away`); else the sequence that moves a model;
    /// without one, that which raises bits, or any.
    fn chosen(&self, play: &Play) -> Option<&Sequence> {
        let plays = |one: &&Sequence| one.clips.is_empty() || self.moves(one);
        if let Some(asked) = play.sequence
            && let Some(own) = self.all.iter().filter(|one| one.id == asked).find(plays)
        {
            return Some(own);
        }
        let looped: Vec<&Sequence> =
            self.all.iter().filter(|one| one.is_looped && self.moves(one)).collect();
        if let Some(own) = self.preferred(&looped, play).or(looped.first().copied()) {
            return Some(own);
        }
        let last = |among: &[&Sequence], id| among.iter().rposition(|one| one.id == id);
        let all: Vec<&Sequence> = self.all.iter().collect();
        if let Some(at) = play.sequence.and_then(|asked| last(&all, asked)) {
            return Some(&self.all[at]);
        }
        let raising: Vec<&Sequence> = all
            .iter()
            .copied()
            .filter(|one| one.raised.iter().any(|raised| raised.bits != 0))
            .collect();
        // An object starts with the sequence 0.
        [raising, all].iter().find_map(|among| {
            self.preferred(among, play).or_else(|| last(among, 0).map(|at| among[at]))
        })
    }

    /// The state of an object that plays its default, or what *play* asks for; None: it plays nothing.
    pub fn playing(&self, play: &Play) -> Option<State> {
        if let Some(own) = self.chosen(play) {
            return Some(State::of(own, play.placed));
        }
        self.waits_for(play.fates).then(|| State::steady(play.placed))
    }

    /// That of a file mounted on an object that plays the sequence *handed*.
    ///
    /// Who starts a sequence by its number (Anno 1800 0x141cc1370, Anno 117 0x1424ce3e0) calls itself for each file
    /// mounted on the object, with the same number, and starts the last sequence with that number in each. A file
    /// without it starts none, and takes no other. One that has no sequence at all is as it was asked to be.
    pub fn handed(&self, handed: i64, play: &Play) -> Option<State> {
        match self.all.iter().find(|one| one.id == handed) {
            Some(own) => Some(State::of(own, play.placed)),
            None if self.all.is_empty() => self.playing(&Play { sequence: None, ..play.clone() }),
            None => Some(State { is_idle: true, ..State::steady(play.placed) }),
        }
    }

    /// The state of somebody who plays *script*, and most of the time the sequence *main*.
    pub fn scripted(&self, main: Option<i64>, script: &Script, play: &Play) -> Option<State> {
        let playing = |sequence| self.playing(&Play { sequence, ..play.clone() });
        let own = playing(main)?;
        let mut played: Vec<(i64, State)> = Vec::new();
        for run in &script.runs {
            if !played.iter().any(|(number, _)| *number == run.sequence) {
                let state = playing(Some(run.sequence)).unwrap_or_else(|| State::steady(0));
                played.push((run.sequence, state));
            }
        }
        if played.len() < 2 && script.runs.iter().all(|run| run.since == 0.0) {
            return Some(own);
        }
        let of_run = |run: &Run| {
            played.iter().find(|(number, _)| *number == run.sequence).map(|(_, state)| state)
        };
        let states: Vec<&State> = script.runs.iter().filter_map(of_run).collect();
        let clocks = states.iter().filter_map(|state| state.clocks.first().cloned()).collect();
        let clock = Clock {
            script: Some((script.clone(), clocks)),
            length: script.length,
            is_looped: true,
            speed: 1.0,
            raised: Vec::new(),
        };
        Some(State {
            bits: states.iter().fold(0, |bits, state| bits | state.bits),
            masks: states.iter().flat_map(|state| state.masks.iter().copied()).collect(),
            clocks: vec![Arc::new(clock)],
            ..own
        })
    }

    /// The models that some sequence moves, and none of *played* does.
    pub fn puts_away_for(&self, model: usize, played: &[i64]) -> bool {
        let runs = || self.all.iter().filter(|one| played.contains(&one.id));
        self.named.contains(&model)
            && runs().next().is_some()
            && !runs().flat_map(|one| &one.clips).any(|clip| clip.model == model)
    }

    /// The sequence that an object hands to the files mounted on it.
    pub fn hands(&self, play: &Play) -> Option<i64> {
        let own = self.playing(play).and_then(|state| state.sequence);
        own.or_else(|| self.all.iter().find(|one| one.is_looped).map(|one| one.id))
    }

    /// Whether some sequence starts the effect with this number.
    pub fn starts(&self, effect: usize) -> bool {
        self.started.contains(&effect)
    }

    /// Whether other sequences move the model, and the one that plays does not: the games then do not draw it, also
    /// when that one has no clips at all. The player starts what it is told and looks at nothing in it (Anno 1800
    /// 0x141cc1370, Anno 117 0x1424cf340), and a model that a sequence names begins with the count 0 (0x141cc7980,
    /// 0x1424ce130). So a file that plays nothing because it has not what it was told shows none that it names.
    pub fn puts_away(&self, model: usize, state: Option<&State>) -> bool {
        let playing = state.filter(|own| own.sequence.is_some() || own.is_idle);
        playing.is_some_and(|own| self.named.contains(&model) && !own.clips.contains(&model))
    }
}

fn gather(node: &Node, conditions: &mut Vec<u32>) {
    for one in &node.children {
        if matches!(one.name.as_str(), "condition" | "conditions") {
            conditions.extend(one.text.parse::<u32>());
        }
        gather(one, conditions);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "<Config><Models><Config><ConfigType>MODEL</ConfigType><Animations><Config>
        <ConfigType>ANIMATION</ConfigType></Config></Animations></Config><Config><ConfigType>MODEL</ConfigType>
        </Config></Models><Sequences><Config><ConfigType>SEQUENCE</ConfigType><SequenceID>5</SequenceID><Track>
        <TrackElement><ModelID>0</ModelID><AnimationID>0</AnimationID><EndTime>2000</EndTime></TrackElement>
        <TrackElement><Type>2</Type><Condition>8</Condition><StartTime>1000</StartTime><EndTime>2000</EndTime>
        </TrackElement></Track></Config><Config><ConfigType>SEQUENCE</ConfigType><SequenceID>9</SequenceID>
        <TrackElement><ModelID>1</ModelID><AnimationID>0</AnimationID></TrackElement></Config></Sequences></Config>";

    #[test]
    fn a_sequence_raises_its_bits_for_a_while() {
        let own = Sequences::read(&Node::read(TEXT));
        let state = own.playing(&Play::default()).unwrap();
        assert_eq!((state.sequence, state.bits, state.changing()), (Some(5), 8, 8));
        assert_eq!((state.first(0), state.first(8), state.first(4)), (0, 8, 0));
        assert!(own.puts_away(1, Some(&state)) && !own.puts_away(0, Some(&state)));
        let under = state.under(&State::steady(2));
        assert_eq!((under.bits, under.changing(), under.first(8)), (10, 8, 10));
        assert_eq!(own.handed(9, &Play::default()).unwrap().sequence, Some(9));
        // Without the one that it is told to play it starts none, and what one of them moves is not there.
        let idle = own.handed(6, &Play::default()).unwrap().under(&State::steady(2));
        assert_eq!((idle.sequence, idle.bits, idle.is_idle), (None, 2, true));
        assert!(own.puts_away(0, Some(&idle)) && !own.puts_away(2, Some(&idle)));
        // Of two with one number the last plays.
        let twice = Sequences::read(&Node::read(&TEXT.replace("ID>9<", "ID>5<")));
        assert_eq!(
            twice.all.iter().map(|own| (own.id, own.clips[0].model)).collect::<Vec<_>>(),
            [(5, 1)]
        );
        assert!(twice.puts_away(0, twice.handed(5, &Play::default()).as_ref()));
        let still = Sequences::read(&Node::read("<Config></Config>"));
        assert_eq!(still.handed(6, &Play::default()), None);
    }

    #[test]
    fn one_without_clips_puts_away_what_others_move() {
        let more = "<Config><ConfigType>SEQUENCE</ConfigType><SequenceID>7</SequenceID></Config></Sequences>";
        let own = Sequences::read(&Node::read(&TEXT.replace("</Sequences>", more)));
        let empty = own.playing(&Play { sequence: Some(7), ..Play::default() });
        let empty = empty.filter(|state| state.sequence == Some(7));
        let away = |model| own.puts_away(model, empty.as_ref()) && own.puts_away_for(model, &[7]);
        assert!(own.all.len() == 3 && away(0) && away(1) && !own.puts_away(2, empty.as_ref()));
        // Nothing plays, and there is no such sequence.
        assert!(!own.puts_away(0, None) && !own.puts_away(0, Some(&State::steady(0))));
        assert!(!own.puts_away_for(0, &[8]));
    }

    #[test]
    fn a_script_raises_the_bits_of_what_runs() {
        let own = Sequences::read(&Node::read(TEXT));
        let run = |start, end, sequence, since| Run { start, end, sequence, since };
        let script = Script {
            runs: vec![run(0.0, 3.0, 9, 0.0), run(3.0, 5.0, 5, 3.0)],
            lead: 3.0,
            length: 5.0,
        };
        let state = own.scripted(Some(5), &script, &Play::default()).unwrap();
        assert_eq!((state.bits, state.changing()), (8, 8));
        assert_eq!([0.5, 3.5, 4.5, 5.5, 6.5].map(|at| state.clocks[0].at(at)), [0, 0, 8, 0, 8]);
        assert!(
            own.puts_away_for(1, &[5])
                && !own.puts_away_for(1, &[5, 9])
                && !own.puts_away_for(1, &[7])
        );
    }
}
