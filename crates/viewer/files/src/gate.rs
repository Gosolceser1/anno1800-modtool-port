//! When a part or an effect is there: by the bits that its sequence raises, and by the time of day.
//!
//! The twin of `ShareRun`, `ColorRun` and `GateRun` of app/cfg_text.py and of app/day_fade.py, which name the code of
//! the games. A gate says what an entry waits for; a `Running` is that gate while the picture moves.
use std::sync::Arc;

use crate::cfg::Node;
use crate::parts::gather;
use crate::sequence::{Clock, State};

type Color = [f64; 4];

const WHITE: Color = [1.0; 4];
const CLEAR: Color = [1.0, 1.0, 1.0, 0.0];

/// AnimationMode and AnimationTime of a VISIBILITY_TRANSFORM.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fade {
    /// 1: its alpha changes, 2: its size.
    pub mode: u32,
    pub seconds: f64,
}

/// One state of a COLOR_TRANSFORM.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shade {
    pub color: Color,
    /// How long it takes to get there.
    pub seconds: f64,
    pub need: u32,
}

/// A COLOR_TRANSFORM.
#[derive(Clone, Debug, PartialEq)]
pub struct Colors {
    pub listens: u32,
    pub starts_clear: bool,
    pub states: Vec<Shade>,
}

/// A DAYNIGHT_TRANSFORM.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slice {
    /// 0 to 2 are parts of the night, 3 to 5 of the day; any other is always there.
    pub number: i64,
    /// How long it takes to come and go.
    pub seconds: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gate {
    /// It is there while one of these bits is up; 0: it waits for none that comes and goes.
    pub need: u32,
    pub fade: Option<Fade>,
    /// The colours that it is multiplied by, if they change.
    pub colors: Vec<Colors>,
    pub slice: Option<Slice>,
    /// What raises the bits.
    pub clocks: Vec<Arc<Clock>>,
}

impl Fade {
    fn of(step: &Node) -> Option<Self> {
        let own = Self {
            mode: step.bits("animationmode"),
            seconds: step.number("animationtime").unwrap_or(0.0),
        };
        (own.mode != 0 && own.seconds > 0.0).then_some(own)
    }
}

impl Colors {
    pub(crate) fn of(step: &Node) -> Self {
        let mut states = Vec::new();
        gather(step, "state", &mut states);
        let states = states.into_iter().map(|state| Shade {
            color: ["r", "g", "b", "a"]
                .map(|axis| state.number(&format!("color.{axis}")).unwrap_or(1.0)),
            seconds: state.number("time").unwrap_or(0.0).max(0.0),
            need: state.bits("condition"),
        });
        Self {
            listens: step.bits("conditions"),
            starts_clear: step.value("startinvisible") == "1",
            states: states.collect(),
        }
    }

    fn pick(&self, raised: u32) -> Option<usize> {
        let bits = if raised & self.listens == 0 { 0 } else { raised };
        self.states.iter().position(|state| bits & state.need != 0 || bits == 0 && state.need == 0)
    }

    /// Where it goes in that state, and in how many seconds.
    fn target(&self, state: Option<usize>) -> (Color, f64) {
        match state {
            Some(index) => (self.states[index].color, self.states[index].seconds),
            None if self.starts_clear => (CLEAR, 0.0),
            None => (WHITE, 1.0),
        }
    }

    /// The colour that it comes to rest at.
    pub fn resting(&self, raised: u32) -> Color {
        self.target(self.pick(raised)).0
    }

    /// The same for something that is shown although nothing raises what it waits for: as in the lowest state in which
    /// it is seen, like `Node::drawn_state`. The viewer's own choice.
    pub fn seen(&self, raised: u32) -> Color {
        let own = self.resting(raised);
        if own[3] > 0.0 {
            return own;
        }
        let bits = (0..u32::BITS).map(|bit| 1 << bit).filter(|bit| self.listens & bit != 0);
        bits.map(|bit| self.resting(raised | bit)).find(|own| own[3] > 0.0).unwrap_or(own)
    }
}

impl Slice {
    fn of(entry: &Node) -> Option<Self> {
        let step = entry.steps().find(|step| step.is_type("DAYNIGHT_TRANSFORM"))?;
        let number = step.value("timeslice").parse().ok()?;
        Some(Self { number, seconds: step.number("fadetime").unwrap_or(0.0).max(0.0) })
    }
}

impl Gate {
    /// What *entry* waits for while *state* plays; None: it stays as it is. *marked*: as for `colors_of`.
    pub fn of(entry: &Node, state: Option<&State>, marked: bool) -> Option<Self> {
        let toggled = state.map_or(0, State::changing);
        let changes = |step: &&Node| step.bits("conditions") & toggled != 0;
        let mut own = Self { slice: Slice::of(entry), ..Self::default() };
        let shown = entry.steps().filter(|step| step.is_type("VISIBILITY_TRANSFORM"));
        if let Some(step) = shown.filter(changes).last() {
            (own.need, own.fade) = (step.bits("conditions"), Fade::of(step));
        }
        own.colors = colors_of(entry, marked).filter(changes).map(Colors::of).collect();
        if own.need != 0 || !own.colors.is_empty() {
            own.clocks = state.map_or(Vec::new(), |state| state.clocks.clone());
        }
        (own != Self::default()).then_some(own)
    }

    /// The same without its colours but with their alpha: an effect takes no more of it (`emitter::read`).
    pub(crate) fn colorless(mut self) -> Self {
        let states = self.colors.iter_mut().flat_map(|own| &mut own.states);
        states.for_each(|own| own.color[..3].fill(1.0));
        self
    }
}

/// The COLOR_TRANSFORMs of an *entry* that count. The first one leaves a mark, and after that only one with ApplyAlways
/// counts, and is multiplied in: Anno1800.exe 0x141c955b5, 0x141c952cd, 0x141c954d2; Anno117.exe 0x14231efe8, 0x14231ed0d,
/// 0x14231eefa. A file hands the mark on with the colour (0x141c9d590 does not take it away).
/// *marked*: what holds the entry has left it.
fn colors_of(entry: &Node, marked: bool) -> impl Iterator<Item = &Node> {
    let steps = entry.steps().filter(|step| step.is_type("COLOR_TRANSFORM")).enumerate();
    let counts =
        move |own: &(usize, &Node)| own.0 == 0 && !marked || own.1.value("applyalways") == "1";
    steps.filter(counts).map(|own| own.1)
}

/// The colour *before*, of what holds the *entry*, with those that it has all the time; what comes and goes is in its
/// `Gate`. None: no COLOR_TRANSFORM has left its mark. *shows_all*: as for `Colors::seen`.
/// LEFT OUT: the first colour takes the alpha that there is already also for red, green and blue, if its state is
/// without `Multiply` (0x141c9553c, 0x14231ef70): seen only while something fades.
pub(crate) fn shaded(
    before: Option<Color>,
    entry: &Node,
    state: Option<&State>,
    shows_all: bool,
) -> Option<Color> {
    let (changing, raised) = state.map_or((0, 0), |state| (state.changing(), state.bits));
    colors_of(entry, before.is_some()).fold(before, |before, step| {
        let own = Colors::of(step);
        let own = match shows_all {
            _ if own.listens & changing != 0 => WHITE,
            true => own.seen(raised),
            false => own.resting(raised),
        };
        Some(before.map_or(own, |before| [0, 1, 2, 3].map(|at| before[at] * own[at])))
    })
}

/// How far something has come that goes from 0 to 1 and back.
#[derive(Clone, Copy, Debug)]
struct Share {
    now: f64,
    at: f64,
}

/// A step of *moment* seconds from what was seen last; the first one and one back in time are at their end at once.
fn moved(last: Option<Share>, is_up: bool, moment: f64, seconds: f64) -> Share {
    let target = f64::from(u8::from(is_up));
    let now = match last.filter(|last| moment >= last.at && seconds > 0.0) {
        Some(last) if is_up => (last.now + (moment - last.at) / seconds).min(target),
        Some(last) => (last.now - (moment - last.at) / seconds).max(target),
        None => target,
    };
    Share { now, at: moment }
}

#[derive(Clone, Copy, Debug)]
struct Blend {
    state: Option<usize>,
    color: Color,
    elapsed: f64,
    at: f64,
}

impl Blend {
    fn step(last: Option<Self>, colors: &Colors, raised: u32, moment: f64) -> Self {
        let state = colors.pick(raised);
        let start = || Self {
            state,
            color: if colors.starts_clear { CLEAR } else { colors.target(state).0 },
            elapsed: 0.0,
            at: moment,
        };
        let mut own = last.filter(|last| moment >= last.at).unwrap_or_else(start);
        let time = moment - own.at;
        own.at = moment;
        if state != own.state {
            (own.state, own.elapsed) = (state, 0.0);
        }
        let (target, seconds) = colors.target(state);
        if seconds <= own.elapsed + time {
            (own.color, own.elapsed) = (target, own.elapsed.max(seconds));
        } else {
            let share = time / (seconds - own.elapsed);
            own.color = std::array::from_fn(|axis| {
                own.color[axis] + (target[axis] - own.color[axis]) * share
            });
            own.elapsed += time;
        }
        own
    }
}

/// What a gate lets through now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown {
    /// The colour to multiply by; with an alpha of 0 it is not there.
    pub color: Color,
    /// What it is scaled by. In Anno 1800 the whole scale of the entry stays above `emitter::Unsaid::smallest_scale`.
    pub scale: f64,
}

/// A gate while the picture moves. One for each thing that is drawn.
#[derive(Clone, Debug, Default)]
pub struct Running {
    day: Option<Share>,
    share: Option<Share>,
    blends: Vec<Blend>,
}

impl Running {
    /// *seconds*: since the object began to play. *time*: seconds of a clock that never stops, for the time of day.
    /// *is_day_part*: whether a part of the day (`Slice::number`) is now.
    pub fn step(
        &mut self,
        gate: &Gate,
        seconds: f64,
        time: f64,
        is_day_part: impl Fn(i64) -> bool,
    ) -> Shown {
        let (mut color, mut scale) = (WHITE, 1.0);
        if let Some(slice) = gate.slice {
            let share = moved(self.day, is_day_part(slice.number), time, slice.seconds);
            (self.day, color[3]) = (Some(share), share.now);
        }
        if gate.clocks.is_empty() {
            return Shown { color, scale };
        }
        let raised = gate.clocks.iter().fold(0, |bits, clock| bits | clock.at(seconds));
        let is_up = raised & gate.need != 0;
        if let Some(fade) = gate.fade {
            let share = moved(self.share, is_up, seconds, fade.seconds);
            self.share = Some(share);
            color[3] *= if fade.mode == 1 { share.now } else { share.now.ceil() };
            scale = if fade.mode == 2 { share.now.powi(2) } else { 1.0 };
        } else if gate.need != 0 && !is_up {
            color[3] = 0.0;
        }
        for (number, colors) in gate.colors.iter().enumerate() {
            if color[3] <= 0.0 {
                break; // what comes behind it stands still
            }
            let blend = Blend::step(self.blends.get(number).copied(), colors, raised, seconds);
            match self.blends.get_mut(number) {
                Some(own) => *own = blend,
                None => self.blends.push(blend),
            }
            color = std::array::from_fn(|axis| color[axis] * blend.color[axis]);
        }
        Shown { color, scale }
    }
}

/// What all of these gates let through together, those of an entry and of what holds it. *runs* belongs to the thing that
/// is drawn and is empty at first; for the rest see `Running::step`.
pub fn through(
    gates: &[Gate],
    runs: &mut Vec<Running>,
    seconds: f64,
    time: f64,
    is_day_part: impl Fn(i64) -> bool,
) -> Shown {
    runs.resize_with(gates.len(), Running::default);
    let mut all = Shown { color: WHITE, scale: 1.0 };
    for (gate, run) in gates.iter().zip(runs) {
        let own = run.step(gate, seconds, time, &is_day_part);
        all.color = std::array::from_fn(|axis| all.color[axis] * own.color[axis]);
        all.scale *= own.scale;
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sequence::{Play, Sequences};

    const TEXT: &str = "<Config><Sequences><Config><ConfigType>SEQUENCE</ConfigType><SequenceID>0</SequenceID>
        <TrackElement><Type>2</Type><Condition>8</Condition><StartTime>1000</StartTime><EndTime>3000</EndTime>
        </TrackElement><TrackElement><EndTime>4000</EndTime></TrackElement></Config></Sequences><Files><Config>
        <Transformer><Config><ConfigType>VISIBILITY_TRANSFORM</ConfigType><Conditions>8</Conditions>
        <AnimationMode>1</AnimationMode><AnimationTime>0.5</AnimationTime></Config><Config>
        <ConfigType>DAYNIGHT_TRANSFORM</ConfigType><TimeSlice>1</TimeSlice></Config></Transformer></Config>
        <Config><Transformer><Config><ConfigType>COLOR_TRANSFORM</ConfigType><Conditions>8</Conditions><State>
        <Condition>8</Condition><Color.r>0</Color.r><Time>2</Time></State><State><Color.a>0.5</Color.a></State>
        </Config></Transformer></Config></Files></Config>";

    /// The mark of impact_ground_big_01.cfg (117): only the impact shows it.
    #[test]
    fn what_is_shown_on_purpose_has_the_colour_of_a_state_that_shows_it() {
        let shade = |alpha, need| Shade { color: [1.0, 1.0, 1.0, alpha], seconds: 0.0, need };
        let states = vec![shade(0.8, 32), shade(0.0, 64), shade(0.0, 0)];
        let own = Colors { listens: 96, starts_clear: false, states };
        assert_eq!((own.resting(0)[3], own.seen(0)[3], own.seen(64)[3]), (0.0, 0.8, 0.8));
        let never = Colors { listens: 0, states: vec![shade(0.0, 0)], ..own };
        assert_eq!(never.seen(0)[3], 0.0);
    }

    #[test]
    fn a_gate_opens_while_its_bits_are_up() {
        let root = Node::read(TEXT);
        let state = Sequences::read(&root).playing(&Play::default()).unwrap();
        let entries = &root.find("files").unwrap().children;
        let gate = |index: usize| Gate::of(&entries[index], Some(&state), false).unwrap();
        let (fading, mut run) = (gate(0), Running::default());
        let mut alpha = |seconds, is_night| run.step(&fading, seconds, 0.0, |_| is_night).color[3];
        assert_eq!(
            [0.875, 1.0, 1.25, 2.0, 3.5].map(|at| alpha(at, true)),
            [0.0, 0.25, 0.75, 1.0, 0.0]
        );
        assert_eq!(alpha(2.0, false), 0.0);
        let (coloured, mut run) = (gate(1), Running::default());
        let mut color = |seconds| run.step(&coloured, seconds, 0.0, |_| true).color;
        assert_eq!((color(0.0), color(1.0)), ([1.0, 1.0, 1.0, 0.5], [0.5, 1.0, 1.0, 0.75]));
        assert_eq!(color(2.0), [0.0, 1.0, 1.0, 1.0]);
        assert!(Gate::of(&entries[1], None, false).is_none());
        assert!(Gate::of(&entries[1], Some(&state), true).is_none());
        let shown = through(&[fading, coloured], &mut Vec::new(), 2.0, 0.0, |_| true);
        assert_eq!((shown.color, shown.scale), ([0.0, 1.0, 1.0, 1.0], 1.0));
    }

    /// Smoke of heavy_colony01_01.cfg (1800), and a file of egypt_basin_01_connector.cfg (117).
    #[test]
    fn a_later_colour_counts_only_with_applyalways() {
        let entry = |second: &str| {
            let step = |alpha: f64, applies: &str| {
                format!(
                    "<Config><ConfigType>COLOR_TRANSFORM</ConfigType><Conditions>0</Conditions>
                    <ApplyAlways>{applies}</ApplyAlways><State><Color.r>0.5</Color.r><Color.a>{alpha}</Color.a>
                    </State></Config>"
                )
            };
            let text =
                format!("<Transformer>{}{}</Transformer>", step(0.6, "0"), step(0.1, second));
            Node::read(&format!("<Config>{text}</Config>")).child("config").unwrap().clone()
        };
        let near = |own: Option<Color>, red: f64, alpha: f64| {
            let own = own.unwrap();
            assert!((own[0] - red).abs() < 1e-12 && (own[3] - alpha).abs() < 1e-12, "{own:?}");
        };
        near(shaded(None, &entry("1"), None, false), 0.25, 0.06);
        near(shaded(None, &entry("0"), None, false), 0.5, 0.6);
        // What lies in a coloured file: its first one is a later one too.
        near(shaded(Some([1.0, 1.0, 1.0, 0.5]), &entry("1"), None, false), 0.5, 0.05);
        near(shaded(Some([1.0, 1.0, 1.0, 0.5]), &entry("0"), None, false), 1.0, 0.5);
    }
}
