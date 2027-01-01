//! What turns, swings or bobs by itself: the ANIMATION_TRANSFORM steps of an entry (app/rdm_skin.py, _motion_step).
//! And what grows with its distance from the camera: the DISTANCESCALE_TRANSFORM steps, which are only read here.
//!
//! In each picture a game takes the place that the steps before it have reached, and turns what comes behind it there.
//! Anno 1800: 0x141c8c110, the turn 0x141c8c220, the alignment 0x141c8ce80. Anno 117: the shift 0x1423180d0, the turn
//! 0x1423184a0, the alignment 0x142318f60. A step whose conditions fail keeps the angle that it has reached; only its
//! alignment stops (1800 0x141c8c46f, 117 0x142317576).
//!
//! Left out: the spring (1800 0x141c8c6d0, 117 0x1423188f0), which feels for the ground below. One shipped step has it,
//! a light of a portrait of Anno 117.
use std::sync::Arc;

use crate::cfg::{Node, Place, multiplied, rotated, unit};
use crate::game::{Game, Which};
use crate::links::RUNS;
use crate::program::Program;
use crate::sequence::{Clock, State};

type Quat = [f64; 4];
type Matrix = [f64; 16];

const STILL: Quat = [0.0, 0.0, 0.0, 1.0];

/// The numbers of the exe.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rules {
    which: Which,
    half: f64,
    two_pi: f64,
    pi: f64,
    acos: f64,
    swing: f64,
    /// From where on the alignment has no sideways part.
    steep: f64,
    /// Degrees of an hour and of a minute on the face of a clock, and one degree.
    hour: f64,
    minute: f64,
    degree: f64,
}

/// What some steps look at.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct View {
    /// Where the wind blows to, along x and z.
    pub wind: Option<[f64; 2]>,
    /// Where the light of the sun goes, along x, y and z.
    pub light: Option<[f64; 3]>,
    /// How the camera is turned.
    pub camera: Option<Quat>,
    /// Hour, minute and second of the user's own clock.
    pub clock: Option<[f64; 3]>,
}

/// What a step says.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    pub offset: [f64; 3],
    pub offset_speed: f64,
    pub offset_turns: bool,
    /// In radians, about y, x and z.
    pub rotation: [f64; 3],
    pub speed: f64,
    /// Degrees from one end of a swing to the other; 0: it goes round.
    pub swing: f64,
    /// A number of the game: towards what it is turned.
    pub alignment: u32,
}

/// The object with a size of its own that something belongs to.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Whole {
    /// Its .cfg as it was asked for. If the game's table of sizes names it, its parts do not grow by themselves.
    pub cfg: String,
    /// The .cfg whose box is measured, and where that one stands: itself, or what it is mounted on.
    pub measured: (String, Place),
}

/// A DISTANCESCALE_TRANSFORM: how large it makes what is behind it, about `Turn::place`, by how far the camera is from
/// the whole object.
#[derive(Clone, Debug, PartialEq)]
pub struct Size {
    pub scale_start: f64,
    pub scale_end: f64,
    pub distance_start: f64,
    pub distance_end: f64,
    pub whole: Arc<Whole>,
}

impl Size {
    /// None: it lacks a number, or it changes nothing.
    fn of(step: &Node, whole: &Arc<Whole>) -> Option<Self> {
        let own = Self {
            scale_start: step.number("scalestart")?,
            scale_end: step.number("scaleend")?,
            distance_start: step.number("distancestart")?,
            distance_end: step.number("distanceend")?,
            whole: whole.clone(),
        };
        ((own.scale_start, own.scale_end) != (1.0, 1.0)).then_some(own)
    }
}

/// What moves a part.
#[derive(Clone, Debug, PartialEq)]
pub enum Moves {
    /// A step that makes it larger or smaller. `Turn::delta` leaves it as it is: it knows no camera.
    Size(Size),
    /// A step that turns it all the time.
    Motion(Motion),
    /// Steps that place it otherwise while some of the bits `Turn::need` are up: those bits, and where it is then.
    Cases(Vec<(u32, Place)>),
}

/// What moves a part, and where.
#[derive(Clone, Debug, PartialEq)]
pub struct Turn {
    pub moves: Moves,
    /// Where it stands at rest, before the steps behind this one.
    pub place: Place,
    /// How many links of `Part::hung` are above it: what those do comes first.
    pub joints: usize,
    /// It goes on while one of these bits is up; 0: always.
    pub need: u32,
    pub clocks: Vec<Arc<Clock>>,
}

impl Rules {
    pub fn read(game: &Game) -> Result<Self, String> {
        let program = Program::open(&game.exe())?;
        let float = |(at, form): (u64, &str)| {
            let (at, code) = program.located(at, form)?;
            let step = i32::from_le_bytes(code[code.len() - 4..].try_into().ok()?);
            let place = (at + code.len() as u64).checked_add_signed(step.into())?;
            Some(f64::from(f32::from_le_bytes(program.exactly(place)?)))
        };
        // For each number an instruction that loads it, which ends with the way to it.
        let places = match game.which {
            Which::Anno1800 => [
                (0x1_41C8_C291, "f3 44 0f 10 3d ?? ?? ?? ??"),
                (0x1_41C8_C435, "f3 0f 10 35 ?? ?? ?? ??"),
                (0x1_41C8_C462, "0f 2f 0d ?? ?? ?? ??"),
                (0x1_41C8_C42D, "f3 0f 59 05 ?? ?? ?? ??"),
                (0x1_41C8_C4D1, "f3 0f 59 35 ?? ?? ?? ??"),
                (0x1_41C8_D11C, "f3 0f 59 05 ?? ?? ?? ??"),
                (0x1_41C8_D40C, "f3 0f 59 35 ?? ?? ?? ??"),
                (0x1_41C8_D576, "f3 0f 59 3d ?? ?? ?? ??"),
                (0x1_41C8_D414, "f3 0f 59 0d ?? ?? ?? ??"),
            ],
            Which::Anno117 => [
                (0x1_4231_8510, "c5 7a 10 3d ?? ?? ?? ??"),
                (0x1_4231_865C, "c5 7a 10 05 ?? ?? ?? ??"),
                (0x1_4231_8697, "c5 f8 2f 3d ?? ?? ?? ??"),
                (0x1_4231_8664, "c5 fa 59 05 ?? ?? ?? ??"),
                (0x1_4231_875E, "c5 f2 59 3d ?? ?? ?? ??"),
                (0x1_4231_924C, "c5 fa 59 1d ?? ?? ?? ??"),
                (0x1_4231_9709, "c5 fa 59 0d ?? ?? ?? ??"),
                (0x1_4231_983F, "c5 fa 59 0d ?? ?? ?? ??"),
                (0x1_4231_9711, "c5 f2 59 1d ?? ?? ?? ??"),
            ],
        };
        let mut own = [0.0; 9];
        for (own, place) in own.iter_mut().zip(places) {
            *own = float(place).ok_or_else(|| format!("{:#x}: how parts turn", place.0))?;
        }
        let [half, two_pi, pi, acos, swing, steep, hour, minute, degree] = own;
        Ok(Self { which: game.which, half, two_pi, pi, acos, swing, steep, hour, minute, degree })
    }

    /// The axis of a *rotation* and how far it goes in a second at speed 1.
    fn axis(&self, [x, y, z]: [f64; 3]) -> Option<([f64; 3], f64)> {
        let [(sx, cx), (sy, cy), (sz, cz)] = [x, y, z].map(|own| (own * self.half).sin_cos());
        let own = [
            cx * sy * sz - sx * cy * cz,
            -sy * cx * cz - sx * cy * sz,
            -cy * cx * sz - sx * sy * cz,
            cx * cy * cz - sx * sy * sz,
        ];
        let length = own.iter().map(|own| own * own).sum::<f64>().sqrt();
        let own = own.map(|one| if length > 0.0 { one / length } else { 0.0 });
        let angle = self.wrapped(own[3].clamp(-1.0, 1.0).acos() * self.acos);
        let angle = if angle > self.pi { angle - self.two_pi } else { angle };
        let long = (own[0] * own[0] + own[1] * own[1] + own[2] * own[2]).sqrt();
        (long > 0.0).then(|| ([own[0] / long, own[1] / long, own[2] / long], angle))
    }

    fn wrapped(&self, own: f64) -> f64 {
        let own = own % self.two_pi;
        if own < 0.0 { own + self.two_pi } else { own }
    }

    /// The common end of the alignments, 0x141c8d0a3 of Anno 1800: *own* without its turn about y, behind *aligned*.
    fn upright(&self, own: Quat, aligned: Quat) -> Quat {
        let [x, y, z, w] = own;
        let norm = x * x + y * y + z * z + w * w;
        if norm <= 0.0 {
            return unit(aligned);
        }
        let tilt = x * y + z * w;
        let (about_x, about_z) = if tilt.abs() > self.steep * norm {
            (0.0, -(self.pi * self.half).copysign(tilt))
        } else {
            let about_x = (2.0 * (w * x - y * z)).atan2(w * w + y * y - x * x - z * z);
            (-about_x, -(2.0 * tilt / norm).clamp(-1.0, 1.0).asin())
        };
        let (s1, c1) = (self.wrapped(about_x) * self.half).sin_cos();
        let (s2, c2) = (self.wrapped(about_z) * self.half).sin_cos();
        unit(multiplied(aligned, [-s1 * c2, s1 * s2, -c1 * s2, c1 * c2]))
    }

    /// *own* turned towards what the *alignment* names. What *view* does not say leaves it as it is.
    fn aligned(&self, alignment: u32, own: Quat, view: &View) -> Quat {
        let about_z = |angle: f64| {
            let (sin, cos) = (angle * self.half).sin_cos();
            unit(multiplied(own, [0.0, 0.0, -sin, cos]))
        };
        // Anno 117 has one more that looks at the camera, before those of the clock.
        let clock = match self.which {
            Which::Anno1800 => 4,
            Which::Anno117 => 5,
        };
        match (alignment, view.camera) {
            (0, _) => own,
            (1, _) => view.light.map_or(own, |light| {
                let (sin, cos) = ((-light[2]).atan2(-light[0]) * self.half).sin_cos();
                self.upright(own, [0.0, -sin, 0.0, cos])
            }),
            (2, _) => view.wind.map_or(own, |wind| self.upright(own, from_x_to(wind))),
            (3, Some(camera)) => unit(camera),
            (4, Some(camera)) if self.which == Which::Anno117 => self.upright(camera, STILL),
            (mode, _) if mode >= clock => {
                let Some([hour, minute, second]) = view.clock else { return own };
                match mode - clock {
                    0 => about_z(((hour % 12.0) * self.hour + minute * self.half) * self.degree),
                    1 => about_z(minute * self.minute * self.degree),
                    2 => about_z(second * self.minute * self.degree),
                    _ => own,
                }
            }
            _ => own,
        }
    }
}

/// The shortest way from x to where the wind blows.
fn from_x_to([x, z]: [f64; 2]) -> Quat {
    let long = x.hypot(z);
    if long <= 0.0 {
        return STILL;
    }
    let (x, z) = (x / long, z / long);
    // The games turn about y when it is just the other way.
    if x < -1.0 + 1e-6 { [0.0, 1.0, 0.0, 0.0] } else { unit([0.0, -z, 0.0, 1.0 + x]) }
}

impl Motion {
    /// None: the step never moves anything.
    pub(crate) fn of(step: &Node) -> Option<Self> {
        let number = |name: &str| step.number(name).unwrap_or(0.0);
        let three = |name: &str| ["x", "y", "z"].map(|axis| number(&format!("{name}.{axis}")));
        let runs = step.number(RUNS).unwrap_or(1.0);
        let own = Self {
            offset: three("positionoffset"),
            offset_speed: number("positionspeed") * runs,
            offset_turns: number("positionrotate") != 0.0,
            rotation: three("rotation"),
            speed: number("rotationspeed") * runs,
            swing: number("oscillation"),
            alignment: number("alignment") as u32,
        };
        let moves = |own: [f64; 3]| own.iter().any(|&own| own != 0.0);
        (moves(own.offset) || moves(own.rotation) || own.alignment != 0).then_some(own)
    }

    /// How far it is shifted in the world, *seconds* after it began.
    fn shift(&self, seconds: f64, rules: &Rules) -> [f64; 3] {
        if self.offset == [0.0; 3] {
            return self.offset;
        }
        let phase = seconds * self.offset_speed % rules.two_pi;
        let (sin, cos) = phase.sin_cos();
        let own = [self.offset[0] * sin, self.offset[1] * cos, -self.offset[2] * sin];
        if !self.offset_turns {
            return own;
        }
        let (sin, cos) = (-phase * rules.half).sin_cos();
        let [x, y, z] = [[sin, 0.0, 0.0, cos], [0.0, sin, 0.0, cos], [0.0, 0.0, sin, cos]];
        rotated(multiplied(y, multiplied(x, z)), own)
    }

    fn turn(&self, seconds: f64, rules: &Rules) -> Quat {
        let Some((axis, each)) = rules.axis(self.rotation) else { return STILL };
        let phase = seconds * each * self.speed % rules.two_pi;
        let angle = if self.swing == 0.0 { phase } else { phase.sin() * self.swing * rules.swing };
        let (sin, cos) = (angle * rules.half).sin_cos();
        [-axis[0] * sin, -axis[1] * sin, -axis[2] * sin, cos]
    }
}

impl Turn {
    /// The steps of *entry* that move what it places, each with its number. *place* gives where it is at rest before that step; None: a joint
    /// takes over behind it.
    pub(crate) fn all(
        entry: &Node,
        state: Option<&State>,
        joints: usize,
        place: impl Fn(&Node) -> Option<Place>,
    ) -> Vec<(usize, Self)> {
        let number = |step: &Node| entry.steps().position(|own| std::ptr::eq(own, step));
        let steps = entry.steps().filter(|step| step.is_type("ANIMATION_TRANSFORM"));
        let found: Vec<(u32, Motion, &Node)> = steps
            .filter_map(|step| Some((step.bits("conditions"), Motion::of(step)?, step)))
            .collect();
        // Nothing says which of several runs when nothing plays: the last one does.
        let last = found.iter().rposition(|own| own.0 != 0);
        let of = |(at, (need, motion, step)): (usize, (u32, Motion, &Node))| {
            let place = place(step)?;
            let moves = Moves::Motion(motion);
            let own = Self { moves, place, joints, need: 0, clocks: Vec::new() };
            let Some(state) = state else {
                return (need == 0 || Some(at) == last).then_some(own);
            };
            let is_changing = need & state.changing() != 0;
            if need == 0 || !is_changing && need & state.bits != 0 {
                return Some(own);
            }
            // One that never runs has begun its bob, which starts at the top.
            let is_kept = is_changing || motion.offset[1] != 0.0;
            is_kept.then(|| Self { need, clocks: state.clocks.clone(), ..own })
        };
        let steps: Vec<_> = found.iter().map(|own| number(own.2).unwrap_or_default()).collect();
        let all = found.into_iter().enumerate().zip(steps);
        all.filter_map(|(own, step)| Some((step, of(own)?))).collect()
    }

    /// The steps of *entry* that make it larger with the distance, each with its number. *place* as for `all`; behind a
    /// joint it grows about where the joint is, *parent*. No shipped one has conditions: it runs by those of *drawn*.
    pub(crate) fn sizes(
        entry: &Node,
        drawn: u32,
        joints: usize,
        (parent, whole): (Place, &Arc<Whole>),
        place: impl Fn(&Node) -> Option<Place>,
    ) -> Vec<(usize, Self)> {
        let runs = |step: &Node| {
            let need = step.bits("conditions");
            step.is_type("DISTANCESCALE_TRANSFORM") && (need == 0 || drawn & need != 0)
        };
        let of = |(number, step): (usize, &Node)| {
            let (moves, place) =
                (Moves::Size(Size::of(step, whole)?), place(step).unwrap_or(parent));
            Some((number, Self { moves, place, joints, need: 0, clocks: Vec::new() }))
        };
        entry.steps().enumerate().filter(|own| runs(own.1)).filter_map(of).collect()
    }

    /// The steps of *entry* that place it otherwise while what plays raises other bits; None: there are none. *place*
    /// gives where it is under some bits; None: on another joint, which it does not change to here.
    pub(crate) fn switch(
        entry: &Node,
        state: &State,
        joints: usize,
        place: impl Fn(u32) -> Option<Place>,
    ) -> Option<Self> {
        let kinds = ["ORIENTATION_TRANSFORM", "BONELINK_TRANSFORM"];
        let steps = entry.steps().filter(|step| kinds.iter().any(|kind| step.is_type(kind)));
        let need = steps.fold(0, |bits, step| bits | step.bits("conditions"));
        if need & state.changing() == 0 {
            return None;
        }
        let first = place(state.first(entry.need()))?;
        let mut cases: Vec<(u32, Place)> = Vec::new();
        for &mask in state.masks() {
            // While it is hidden it stands anywhere.
            let is_seen = entry.need() == 0 || mask & entry.need() != 0;
            if is_seen && cases.iter().all(|own| own.0 != mask & need) {
                cases.extend(place(mask).map(|own| (mask & need, own)));
            }
        }
        let clocks = state.clocks.clone();
        let changes = cases.iter().any(|own| own.1 != first);
        changes.then_some(Self { moves: Moves::Cases(cases), place: first, joints, need, clocks })
    }

    /// Seconds until it is where it was; None: it only looks at something, or stands still.
    pub fn period(&self, rules: &Rules) -> Option<f64> {
        self.rounds(rules).map(|own| own[0])
    }

    /// The same of the slower and of the faster of its two movements: it turns and it bobs.
    pub fn rounds(&self, rules: &Rules) -> Option<[f64; 2]> {
        let Moves::Motion(motion) = &self.moves else { return None };
        let each = rules.axis(motion.rotation).map_or(0.0, |own| own.1 * motion.speed);
        let bobs = if motion.offset == [0.0; 3] { 0.0 } else { motion.offset_speed };
        let long = |own: f64| (own.abs() > 1e-6).then(|| rules.two_pi / own.abs());
        let both = || long(each).into_iter().chain(long(bobs));
        Some([both().reduce(f64::max)?, both().reduce(f64::min)?])
    }

    /// How it is turned away from its rest by then, and where the middle of the turn is. None: no step that turns it. As
    /// `delta`, for a place that is as large along all sides.
    pub fn stands(&self, seconds: f64, rules: &Rules, view: &View) -> Option<(Quat, [f64; 3])> {
        let Moves::Motion(motion) = &self.moves else { return None };
        let moment = self.moment(seconds);
        let alignment = if self.is_open(seconds) { motion.alignment } else { 0 };
        let own = unit(self.place.rotation);
        let aimed = multiplied(rules.aligned(alignment, own, view), motion.turn(moment, rules));
        let shift = motion.shift(moment, rules);
        let back = [-own[0], -own[1], -own[2], own[3]];
        let place = std::array::from_fn(|axis| self.place.position[axis] + shift[axis]);
        Some((unit(multiplied(aimed, back)), place))
    }

    fn is_open(&self, seconds: f64) -> bool {
        self.need == 0 || self.clocks.iter().any(|own| own.at(seconds) & self.need != 0)
    }

    /// How long it has gone on by then.
    fn moment(&self, seconds: f64) -> f64 {
        if self.need == 0 {
            return seconds;
        }
        self.clocks.iter().map(|own| open_for(own, self.need, seconds)).fold(0.0, f64::max)
    }

    /// What moves the part at rest to where it is, column by column. That of the outermost turn comes first:
    /// `first * second * ... * place`.
    pub fn delta(&self, seconds: f64, rules: &Rules, view: &View) -> Matrix {
        let motion = match &self.moves {
            Moves::Motion(own) => own,
            Moves::Size(_) => return Place::default().matrix(),
            Moves::Cases(cases) => {
                let up = self.clocks.iter().fold(0, |bits, own| bits | own.at(seconds)) & self.need;
                let now = cases.iter().find(|own| own.0 == up).map_or(self.place, |own| own.1);
                return product(&now.matrix(), &inverse(&self.place));
            }
        };
        let moment = self.moment(seconds);
        let alignment = if self.is_open(seconds) { motion.alignment } else { 0 };
        let own = unit(self.place.rotation);
        let aimed = rules.aligned(alignment, own, view);
        let aimed = multiplied(aimed, motion.turn(moment, rules));
        let back = [-own[0], -own[1], -own[2], own[3]];
        let turn = Place { rotation: unit(multiplied(back, aimed)), ..Place::default() };
        let mut moved = self.place;
        let shift = motion.shift(moment, rules);
        moved.position = std::array::from_fn(|axis| moved.position[axis] + shift[axis]);
        product(&product(&moved.matrix(), &turn.matrix()), &inverse(&self.place))
    }
}

/// How long one of the bits was up in the first *seconds* of a clock. OPEN: for somebody who plays several sequences only
/// whether it is up now counts.
fn open_for(clock: &Clock, need: u32, seconds: f64) -> f64 {
    if clock.script.is_some() || clock.speed <= 0.0 {
        return if clock.at(seconds) & need != 0 { seconds } else { 0.0 };
    }
    let mut spans: Vec<[f64; 2]> = clock
        .raised
        .iter()
        .filter(|own| own.bits & need != 0)
        .map(|own| [own.start, own.end])
        .collect();
    spans.sort_by(|one, other| one[0].total_cmp(&other[0]));
    // One that lasts as long as its sequence does not end before that.
    let until = |now: f64| {
        let (mut sum, mut reached) = (0.0, 0.0_f64);
        for &[start, end] in &spans {
            let end = if end >= clock.length { now } else { end.min(now) };
            sum += (end - start.max(reached)).max(0.0);
            reached = reached.max(end);
        }
        sum
    };
    let now = seconds * clock.speed;
    let sum = if clock.is_looped && clock.length > 0.0 {
        (now / clock.length).floor() * until(clock.length) + until(now % clock.length)
    } else {
        until(now)
    };
    sum / clock.speed
}

fn product(one: &Matrix, other: &Matrix) -> Matrix {
    std::array::from_fn(|at| {
        let (column, row) = (at / 4, at % 4);
        (0..4).map(|own| one[own * 4 + row] * other[column * 4 + own]).sum()
    })
}

pub fn inverse(place: &Place) -> Matrix {
    let [x, y, z, w] = unit(place.rotation);
    let turned = Place { rotation: [-x, -y, -z, w], ..Place::default() }.matrix();
    let shifted = Place { position: place.position.map(|own| -own), ..Place::default() }.matrix();
    let scale = place.scale.map(|own| if own == 0.0 { 0.0 } else { 1.0 / own });
    let scaled = Place { scale, ..Place::default() }.matrix();
    product(&product(&scaled, &turned), &shifted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sequence::Raised;
    use std::f64::consts::{FRAC_PI_2, PI, TAU};

    const RULES: Rules = Rules {
        which: Which::Anno1800,
        half: 0.5,
        two_pi: TAU,
        pi: PI,
        acos: -2.0,
        swing: PI / 360.0,
        steep: 0.499,
        hour: 30.0,
        minute: 6.0,
        degree: PI / 180.0,
    };

    fn moved(own: &Turn, seconds: f64, view: &View, point: [f64; 3]) -> [f64; 3] {
        let delta = own.delta(seconds, &RULES, view);
        std::array::from_fn(|row| {
            let own = (0..3).map(|column| delta[column * 4 + row] * point[column]).sum::<f64>();
            let own = own + delta[12 + row];
            (own * 1e6).round() / 1e6 + 0.0
        })
    }

    fn turn(text: &str) -> Turn {
        let root = Node::read(text);
        let motion = Motion::of(&root).unwrap();
        let place = Place { position: [1.0, 0.0, 0.0], scale: [2.0; 3], ..Place::default() };
        Turn { moves: Moves::Motion(motion), place, joints: 0, need: 0, clocks: Vec::new() }
    }

    #[test]
    fn a_part_grows_about_where_it_was_before_the_step() {
        let size = "<Config><ConfigType>DISTANCESCALE_TRANSFORM</ConfigType><ScaleStart>1</ScaleStart>\
                    <ScaleEnd>1.3</ScaleEnd><DistanceStart>300</DistanceStart><DistanceEnd>700</DistanceEnd></Config>";
        let moved = "<Config><ConfigType>ORIENTATION_TRANSFORM</ConfigType><Position.x>2</Position.x></Config>";
        let of = |text: String| {
            let root = Node::read(&format!("<Entry><Transformer>{text}</Transformer></Entry>"));
            let entry = root.child("entry").unwrap();
            let whole = Arc::new(Whole::default());
            let own =
                Turn::sizes(entry, 0, 0, (Place::default(), &whole), |step| entry.before(0, step));
            own.into_iter()
                .map(|own| (own.0, own.1.place.position[0], own.1.moves))
                .collect::<Vec<_>>()
        };
        let found = of(format!("{moved}{size}{moved}"));
        let [(1, x, Moves::Size(own))] = &found[..] else { panic!("{found:?}") };
        assert_eq!((*x, own.scale_end, own.distance_start), (2.0, 1.3, 300.0));
        assert_eq!(of(format!("{size}{moved}"))[0].1, 0.0);
        assert!(of(size.replace("1.3", "1")).is_empty());
        assert!(
            of(size.replace("</ConfigType>", "</ConfigType><Conditions>4</Conditions>")).is_empty()
        );
        assert!(of(size.replace("<ScaleEnd>1.3</ScaleEnd>", "")).is_empty());
    }

    #[test]
    fn a_wheel_goes_round_its_own_place() {
        let own =
            turn(&format!("<Rotation.z>{FRAC_PI_2}</Rotation.z><RotationSpeed>1</RotationSpeed>"));
        let view = View::default();
        assert_eq!(moved(&own, 0.0, &view, [3.0, 0.0, 0.0]), [3.0, 0.0, 0.0]);
        let after = moved(&own, 1.0, &view, [3.0, 0.0, 0.0]);
        assert_eq!((after[0], after[1].abs(), after[2]), (1.0, 2.0, 0.0));
        assert_eq!(moved(&own, 2.0, &view, [3.0, 0.0, 0.0]), [-1.0, 0.0, 0.0]);
        assert_eq!(moved(&own, 9.0, &view, [1.0, 0.0, 0.0]), [1.0, 0.0, 0.0]);
    }

    #[test]
    fn a_swing_goes_half_its_way_to_each_side() {
        let text = "<Rotation.z>1</Rotation.z><RotationSpeed>1</RotationSpeed><Oscillation>60</Oscillation>";
        let own = turn(text);
        let at = moved(&own, FRAC_PI_2, &View::default(), [2.0, 0.0, 0.0]);
        assert_eq!((at[0], at[1].abs()), (1.866025, 0.5));
    }

    #[test]
    fn the_hands_of_a_clock_show_the_time() {
        let own = turn("<Alignment>4</Alignment>");
        let view = View { clock: Some([15.0, 0.0, 0.0]), ..View::default() };
        let at = moved(&own, 0.0, &view, [1.0, 1.0, 0.0]);
        assert_eq!((at[0].abs(), at[1]), (2.0, 0.0));
        assert_eq!(moved(&own, 0.0, &View::default(), [1.0, 1.0, 0.0]), [1.0, 1.0, 0.0]);
        let wind = View { wind: Some([0.0, 1.0]), ..View::default() };
        let own = turn("<Alignment>2</Alignment>");
        assert_eq!(moved(&own, 0.0, &wind, [2.0, 0.0, 0.0]), [1.0, 0.0, 1.0]);
    }

    #[test]
    fn a_door_stands_elsewhere_while_it_is_open() {
        let raised = vec![Raised { bits: 4, start: 1.0, end: 3.0 }];
        let clock = Clock { script: None, length: 10.0, is_looped: true, speed: 1.0, raised };
        let at = |x: f64| Place { position: [x, 0.0, 0.0], ..Place::default() };
        let moves = Moves::Cases(vec![(0, at(1.0)), (4, at(5.0))]);
        let own = Turn { moves, place: at(1.0), joints: 0, need: 4, clocks: vec![clock.into()] };
        let x = |seconds| moved(&own, seconds, &View::default(), [1.0, 0.0, 0.0])[0];
        assert_eq!([0.0, 2.0, 5.0, 12.0].map(x), [1.0, 5.0, 1.0, 5.0]);
    }

    #[test]
    fn a_closed_gate_keeps_the_angle() {
        let raised = vec![Raised { bits: 4, start: 1.0, end: 3.0 }];
        let own = Clock { script: None, length: 10.0, is_looped: true, speed: 1.0, raised };
        let open = [0.5, 2.0, 5.0, 12.5].map(|seconds| open_for(&own, 4, seconds));
        assert_eq!(open, [0.0, 1.0, 2.0, 3.5]);
        assert_eq!(open_for(&own, 8, 5.0), 0.0);
    }

    /// Every .cfg of both games as it opens: what goes round is back where it was after one round, and not before that.
    /// What only other sequences move (doors) is not in it.
    #[test]
    #[ignore = "reads the installed games"]
    fn the_games_say_how_things_turn() {
        for folder in ["Anno 1800", "Anno 117 - Pax Romana"] {
            let folder =
                std::path::Path::new("C:/Program Files (x86)/Steam/steamapps/common").join(folder);
            let game = Game::open(&folder).unwrap();
            let rules = *game.turning().unwrap();
            assert!((rules.two_pi - TAU).abs() < 1e-5 && (rules.pi - PI).abs() < 1e-5, "{rules:?}");
            let (mut round, mut swinging, mut standing) = (0, 0, 0);
            for (name, raw) in game.all(|name| name.ends_with(".cfg")) {
                let text = String::from_utf8_lossy(&raw.unwrap()).into_owned();
                if !text.contains("<Transformer>") {
                    continue;
                }
                let play = crate::sequence::Play::default();
                let wish = crate::parts::Wish { play, variant: 0, ground: 0.0, random: &|| 0 };
                let parts = crate::parts::whole(&name, &Default::default(), &wish, &game);
                for turn in parts.all.iter().flat_map(|own| &own.turns) {
                    let at = |seconds: f64| turn.delta(seconds, &rules, &View::default());
                    assert!(at(1.5).iter().all(|one| one.is_finite()), "{name}");
                    let own = match &turn.moves {
                        Moves::Motion(own) => own,
                        Moves::Cases(_) => {
                            standing += 1;
                            continue;
                        }
                        Moves::Size(_) => continue,
                    };
                    if own.swing != 0.0 {
                        swinging += 1;
                        continue;
                    }
                    // About one axis its round is easy to tell; nearly all go about one.
                    let about: Vec<f64> =
                        own.rotation.into_iter().filter(|own| *own != 0.0).collect();
                    let is_plain = own.offset == [0.0; 3] && own.alignment == 0 && turn.need == 0;
                    let &[each] = &about[..] else { continue };
                    if !is_plain || each.abs() > PI || own.speed == 0.0 {
                        continue;
                    }
                    let long = TAU / (each * own.speed).abs();
                    let far = |seconds: f64| {
                        let (now, first) = (at(seconds), at(0.0));
                        now.iter()
                            .zip(first)
                            .map(|(now, first)| (now - first).abs())
                            .fold(0.0, f64::max)
                    };
                    let size = 1.0
                        + turn.place.position.iter().fold(0.0_f64, |most, own| most.max(own.abs()));
                    assert!(far(long) < 1e-3 * size && far(long / 2.0) > 0.5, "{name}: {own:?}");
                    round += 1;
                }
            }
            println!(
                "{:?}: {round} go round, {swinging} swing, {standing} stand elsewhere at times",
                game.which
            );
            assert!(round > 0);
        }
    }
}
