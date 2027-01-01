//! One pass of a loop of a .fc, made into timed movements and events as the games do it, with new draws each time.
//!
//! The twin of app/feedback_compile_1800.py and _117.py, which name the code of the games. Times are milliseconds from
//! the start of the pass. An element that cannot run ends the whole loop.
use super::assets::Event as SequenceEvent;
use super::cast::Cast;
use super::dice::Dice;
use super::document::{Dummy, Element, Loop, Places, Spline};
use super::movement::{Kind, Mover, Piece, Planner, heading};
use super::numbers::Own117;

// The kinds of elements (0x14402b070 of Anno 1800, 0x144567f70 of Anno 117).
pub(super) const WALK: i64 = 0;
pub(super) const PLAY: i64 = 1;
const WAIT: i64 = 2;
const BRANCH: i64 = 3;
pub(super) const SPLINE: i64 = 4;
const CONTAINER: i64 = 5;
const SHOW: i64 = 6;
const BARRIER: i64 = 7;
const LOCK_DIRECTION: i64 = 8;
const SCALE: i64 = 9;
const TURN: i64 = 10;
const RANDOM_WALK: i64 = 11;
const PLAY_ONE_OF: i64 = 12;
const RANDOM_PLACE: i64 = 13;
const SPLINE_STOPS: i64 = 15;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Event {
    Play { sequence: i64, restarts: bool },
    Show { is_shown: bool, fades: bool },
    Scale(f64),
}

pub(super) struct Barrier {
    pub ms: i64,
    pub number: i64,
    pub shifts_clip: bool,
}

#[derive(Default)]
pub(super) struct Pass {
    pub pieces: Vec<Piece>,
    pub events: Vec<(i64, Event)>,
    pub barriers: Vec<Barrier>,
    pub ms: i64,
}

/// The element cannot run.
struct Aborted;

type Ran = Result<(), Aborted>;

/// Whoever plays the loops: an asset, or the object itself.
#[derive(Clone, Copy)]
pub(super) struct Player<'a> {
    pub cast: &'a Cast<'a>,
    pub guid: Option<i64>,
    pub variation: usize,
    /// Its speed grows with its size where the script names none.
    pub scales_speed: bool,
}

impl Player<'_> {
    /// 0: it does not have the sequence.
    pub fn sequence_ms(&self, sequence: i64) -> i64 {
        self.cast.sequence(self.guid, self.variation, sequence).map_or(0, |(ms, _)| ms)
    }

    fn mover(&self, mut factor: f64, sequence: i64, scale: f64) -> Option<Mover> {
        if factor <= 0.0 {
            factor = self
                .cast
                .sequence(self.guid, self.variation, sequence)
                .map_or(1.0, |(_, speed)| speed);
            if self.scales_speed {
                factor *= scale;
            }
        }
        self.cast.mover(self.guid, factor)
    }
}

pub(super) struct Compiler<'a> {
    places: &'a Places,
    pub player: Player<'a>,
    planner: &'a Planner<'a>,
    dice: &'a Dice<'a>,
    own_117: Option<&'a Own117>,
    pub position: [f64; 3],
    pub yaw: f64,
    pub scale: f64,
    pub is_locked: bool,
    done: Pass,
}

impl<'a> Compiler<'a> {
    pub fn new(
        places: &'a Places,
        player: Player<'a>,
        planner: &'a Planner<'a>,
        dice: &'a Dice<'a>,
    ) -> Self {
        Self {
            places,
            player,
            planner,
            dice,
            own_117: planner.numbers.own_117.as_ref(),
            position: [0.0; 3],
            yaw: 0.0,
            scale: 1.0,
            is_locked: false,
            done: Pass::default(),
        }
    }

    /// None: the game drops the loop. *show*: what its state fades to first.
    pub fn compile(&mut self, own: &Loop, show: Option<bool>) -> Option<Pass> {
        self.done = Pass::default();
        let before = (self.position, self.yaw);
        if let Some(is_shown) = show {
            self.show(is_shown, 1, 0);
        }
        if self.run(&own.elements).is_err() {
            (self.position, self.yaw) = before;
            return None;
        }
        Some(std::mem::take(&mut self.done))
    }

    fn add(&mut self, pieces: Vec<Piece>) {
        let Some(last) = pieces.last() else { return };
        let end = last.end;
        for mut piece in pieces {
            if self.is_locked {
                (piece.yaw, piece.turn) = (self.yaw, 0.0);
            }
            self.done.ms += piece.ms;
            self.done.pieces.push(piece);
        }
        self.position = end;
        self.yaw = self.done.pieces.last().map_or(self.yaw, Piece::end_yaw);
    }

    fn stay(&mut self, ms: i64) {
        if ms > 0 {
            self.add(vec![Piece::still(ms, self.position, self.yaw)]);
        }
    }

    fn stay_for_event(&mut self) {
        self.stay(self.planner.numbers.event_ms);
    }

    fn play(&mut self, sequence: i64, restarts: bool) {
        self.done.events.push((self.done.ms, Event::Play { sequence, restarts }));
    }

    fn run(&mut self, elements: &[Element]) -> Ran {
        let mut index = 0;
        while let Some(element) = elements.get(index) {
            index = if matches!(element.kind, WALK | SPLINE) {
                self.walks(elements, index)?
            } else {
                self.element(element)?;
                index + 1
            };
        }
        Ok(())
    }

    fn element(&mut self, element: &Element) -> Ran {
        match element.kind {
            PLAY => {
                let sequence = element.whole("idlesequenceid", 0);
                self.play(sequence, element.is_on("resetstarttime", false));
                let ms = self.play_ms(element, sequence);
                self.stay(ms);
            }
            PLAY_ONE_OF => {
                let sequence = if self.own_117.is_some() {
                    self.chosen(self.player.cast.event(element.whole("sequenceeventid", -1)))?
                } else {
                    self.playable(&element.list("sequenceids"))?
                };
                self.play(sequence, true);
                let ms = self.play_ms(element, sequence);
                self.stay(ms);
            }
            WAIT => {
                let least = element.whole("mintime", 0);
                if least < 0 {
                    return Err(Aborted);
                }
                self.stay(self.dice.between(least, element.whole("maxtime", 0)));
            }
            BRANCH => {
                // A new draw for each branch in turn.
                let sure = self.planner.numbers.sure_percent;
                let is_drawn = |percent: i64| {
                    percent >= sure || (self.dice.below(sure as usize) as i64) < percent
                };
                if let Some((_, branch)) =
                    element.branches.iter().find(|(percent, _)| is_drawn(*percent))
                {
                    self.run(branch)?;
                }
            }
            CONTAINER => self.run(&element.elements)?,
            SHOW => {
                let (mode, offset) =
                    (element.whole("fadingmode", 1), element.whole("timeoffset", 0));
                self.show(element.is_on("showobject", true), mode, offset);
            }
            BARRIER => {
                let (number, offset) =
                    (element.whole("barrierid", 0), element.whole("timeoffset", 0));
                self.done.barriers.push(Barrier {
                    ms: self.done.ms + offset,
                    number,
                    shifts_clip: offset != 0,
                });
                self.stay_for_event();
            }
            LOCK_DIRECTION => {
                self.is_locked = element.is_on("lockdirection", true);
                self.stay_for_event();
            }
            SCALE => {
                let [low, high] = ["minscalefactor", "maxscalefactor"]
                    .map(|name| element.number(name).unwrap_or(1.0));
                if low <= 0.0 {
                    return Err(Aborted);
                }
                self.scale = if high > low { low + self.dice.share() * (high - low) } else { low };
                self.done.events.push((self.done.ms, Event::Scale(self.scale)));
                self.stay_for_event();
            }
            TURN => self.turn(element)?,
            RANDOM_WALK => self.random_walk(element)?,
            RANDOM_PLACE => self.random_place(element)?,
            SPLINE_STOPS if self.own_117.is_none() => self.spline_stops(element)?,
            // Not decoded, or in no file of this game.
            _ => return Err(Aborted),
        }
        Ok(())
    }

    /// One that is drawn, or the next one that the actor has.
    fn playable(&self, listed: &[i64]) -> Result<i64, Aborted> {
        if listed.is_empty() {
            return Err(Aborted);
        }
        let first = self.dice.below(listed.len());
        let mut turned = listed[first..].iter().chain(&listed[..first]);
        turned.find(|&&sequence| self.player.sequence_ms(sequence) > 0).copied().ok_or(Aborted)
    }

    /// By likelihood among the ones that the actor has, else the usual one of the event.
    fn chosen(&self, event: Option<&SequenceEvent>) -> Result<i64, Aborted> {
        let event = event.ok_or(Aborted)?;
        let has = |sequence: i64| self.player.sequence_ms(sequence) > 0;
        let owned: Vec<(i64, f64)> =
            event.choices.iter().filter(|(sequence, _)| has(*sequence)).copied().collect();
        let weights: Vec<f64> = owned.iter().map(|(_, weight)| *weight).collect();
        let drawn = if owned.is_empty() { None } else { self.dice.weighted(&weights) };
        drawn.map(|drawn| owned[drawn].0).or(event.usual.filter(|&usual| has(usual))).ok_or(Aborted)
    }

    fn play_ms(&self, element: &Element, sequence: i64) -> i64 {
        let least = element.whole("minplaytime", 0);
        if least > 0 {
            return self.dice.between(least, element.whole("maxplaytime", 0));
        }
        let least = element.whole("minplaycount", 1);
        if least <= 0 {
            return 0;
        }
        self.player.sequence_ms(sequence)
            * self.dice.between(least, element.whole("maxplaycount", 0))
    }

    /// Only mode 2 waits for the fade.
    fn show(&mut self, is_shown: bool, mode: i64, offset: i64) {
        self.done.events.push((self.done.ms + offset, Event::Show { is_shown, fades: mode != 0 }));
        let numbers = self.planner.numbers;
        self.stay(if mode == 2 { numbers.show_wait_ms } else { numbers.event_ms });
    }

    fn turn(&mut self, element: &Element) -> Ran {
        let target = if element.whole("turntodummyid", 0) != 0 {
            let to = self
                .places
                .dummies
                .get(element.text("turntodummy"))
                .map_or([0.0; 3], |dummy| dummy.position);
            heading(self.position, to)
        } else {
            self.yaw + element.number("turnanglef").unwrap_or(0.0)
        };
        let sequence = element.whole("turnsequence", 0);
        let mover = self.player.mover(0.0, sequence, self.scale);
        self.play(sequence, false);
        let piece = match mover.filter(|mover| mover.turn_speed > 0.0) {
            Some(mover) => self.planner.turn(self.position, self.yaw, target, mover.turn_speed),
            // Anno 117 snaps round.
            None if self.own_117.is_some() => Piece {
                kind: Kind::Turn,
                turn: self.planner.short(target - self.yaw),
                ..Piece::still(self.planner.numbers.event_ms, self.position, self.yaw)
            },
            None => return Err(Aborted),
        };
        self.add(vec![piece]);
        Ok(())
    }

    /// The middle and the radius of a random place.
    fn circle(&self, element: &Element) -> Result<([f64; 3], f64), Aborted> {
        let centre = self.places.dummies.get(element.text("centerdummy")).ok_or(Aborted)?;
        let radius =
            element.number("randomradiusf").filter(|&radius| radius > 0.0).ok_or(Aborted)?;
        Ok((centre.position, radius))
    }

    /// To a point somewhere in the circle.
    fn random_walk(&mut self, element: &Element) -> Ran {
        let (centre, radius) = self.circle(element)?;
        let start =
            if element.is_on("walkfromcurrentposition", true) { self.position } else { centre };
        let angle = self.dice.share() * self.planner.numbers.two_pi;
        let reach = self.dice.share() * radius;
        let target = [centre[0] + angle.cos() * reach, centre[1], centre[2] + angle.sin() * reach];
        let is_told = element.is_on("usetargetdirection", false);
        let facing = is_told.then(|| element.number("targetdirectionf").unwrap_or(0.0));
        self.walk(&[start, target], self.gait(element), facing, [Some(0.0); 2], self.yaw)
    }

    /// Put at a point of the square, without a walk.
    fn random_place(&mut self, element: &Element) -> Ran {
        let (centre, radius) = self.circle(element)?;
        let [x, z] = [(); 2].map(|()| (self.dice.share() * 2.0 - 1.0) * radius);
        let yaw = if element.is_on("userandomdirection", self.own_117.is_none()) {
            (self.dice.share() - 0.5) * self.planner.numbers.two_pi
        } else {
            element.number("rotationy").unwrap_or(0.0)
        };
        let point = [centre[0] + x, centre[1], centre[2] + z];
        self.add(vec![Piece::still(self.planner.numbers.event_ms, point, yaw)]);
        Ok(())
    }

    /// Does *other* go on along the way that *first* starts?
    fn joins(&self, first: &Element, other: &Element) -> bool {
        matches!(other.kind, WALK | SPLINE)
            && self.is_from_here(first)
            && self.gait(first) == self.gait(other)
    }

    fn is_from_here(&self, element: &Element) -> bool {
        match element.kind {
            SPLINE => element.is_on("movetosplinestart", self.own_117.is_some()),
            _ => element.is_on("walkfromcurrentposition", true),
        }
    }

    /// The sequence of a walk and how fast it is.
    fn gait(&self, element: &Element) -> (i64, f64) {
        let old = element.number("speedfactor");
        let factor = match self.own_117 {
            Some(own) if element.kind == RANDOM_WALK => old.unwrap_or(own.random_walk_factor),
            Some(own) => {
                element.number("speedfactorf").unwrap_or(old.unwrap_or(0.0) * own.old_speed_share)
            }
            None => element.number("speedfactorf").or(old).unwrap_or(0.0),
        };
        (element.whole("walksequence", 0), factor)
    }

    /// The dummy that a walk goes to. In Anno 117 it can be any of a group (0x144570e20), drawn anew each time.
    fn target(&self, element: &Element) -> Option<&'a Dummy> {
        let way = if self.own_117.is_some() { element.list("dummygroup") } else { Vec::new() };
        let Some((&depth, path)) = way.split_first().filter(|(depth, _)| **depth != -1) else {
            return self.places.dummies.get(element.text("targetdummy"));
        };
        let (mut groups, mut dummies) = (&self.places.groups[..], &[][..]);
        for &index in path.iter().take(depth.max(0) as usize) {
            let group = groups.get(usize::try_from(index).ok()?)?;
            (dummies, groups) = (&group.dummies, &group.groups);
        }
        if dummies.is_empty() { None } else { dummies.get(self.dice.below(dummies.len())) }
    }

    /// Walks that go on from one another are one way. Which element comes after them.
    fn walks(&mut self, elements: &[Element], index: usize) -> Result<usize, Aborted> {
        let first = &elements[index];
        let more =
            elements[index + 1..].iter().take_while(|other| self.joins(first, other)).count();
        let end = index + 1 + more;
        // It does not brake when the loop walks straight on with its next pass.
        let rolls_on = end == elements.len() && self.joins(first, &elements[0]);
        let mut points = Vec::new();
        for (number, element) in elements[index..end].iter().enumerate() {
            self.way_points(element, number == 0, &mut points);
        }
        if points.len() < 2 {
            return Err(Aborted);
        }
        let is_moved = first.kind == SPLINE && !self.is_from_here(first);
        let yaw = if is_moved { heading(points[0], points[1]) } else { self.yaw };
        let last = &elements[end - 1];
        let is_told = last.kind == WALK && last.is_on("usetargetdummydirection", true);
        let facing = is_told.then(|| self.target(last).map_or(0.0, |dummy| dummy.yaw));
        let speeds = [None, if rolls_on { None } else { Some(0.0) }];
        self.walk(&points, self.gait(first), facing, speeds, yaw)?;
        Ok(end)
    }

    fn way_points(&self, element: &Element, leads: bool, points: &mut Vec<[f64; 3]>) {
        if leads && self.is_from_here(element) {
            points.push(self.position);
        }
        if element.kind == SPLINE {
            points.extend(self.spline(element).1);
            return;
        }
        if leads && !self.is_from_here(element) {
            points.extend(
                self.places.dummies.get(element.text("startdummy")).map(|dummy| dummy.position),
            );
        }
        points.extend(self.target(element).map(|dummy| dummy.position));
    }

    /// The way that an element names, and its points in the order in which they are walked.
    fn spline(&self, element: &Element) -> (Option<&'a Spline>, Vec<[f64; 3]>) {
        let own = self.places.splines.get(element.text("splinename"));
        let mut points = own.map_or(Vec::new(), |own| own.points.clone());
        if element.is_on("followbackwards", false) {
            points.reverse();
        }
        (own, points)
    }

    /// Of *speeds*, None is the full speed of the actor.
    fn walk(
        &mut self,
        points: &[[f64; 3]],
        (sequence, factor): (i64, f64),
        facing: Option<f64>,
        speeds: [Option<f64>; 2],
        yaw: f64,
    ) -> Ran {
        let mover = self.player.mover(factor, sequence, self.scale).ok_or(Aborted)?;
        self.play(sequence, true);
        // Where the planner drops a point, the actor turns on the spot at the end.
        let [.., before, last] = points else { return Err(Aborted) };
        let facing = facing.unwrap_or_else(|| self.planner.wrapped(heading(*before, *last)));
        let speeds = speeds.map(|speed| speed.unwrap_or(mover.speed));
        let pieces = self.planner.plan(points, yaw, Some(facing), speeds, &mover);
        self.add(pieces.unwrap_or_default());
        Ok(())
    }

    /// A way with something to do at each stop.
    fn spline_stops(&mut self, element: &Element) -> Ran {
        let (spline, points) = self.spline(element);
        let spline = spline.filter(|_| points.len() > 1).ok_or(Aborted)?;
        let listed = element.list("sequenceids");
        let keeps_yaw = element.is_on("movetosplinestart", false);
        let mut at = 0;
        let stops = self.stops(element, spline, points.len());
        for stop in stops.into_iter().map(Some).chain([None]) {
            let to = stop.unwrap_or(points.len() - 1);
            let section = points.get(at..=to).unwrap_or(&[]);
            if section.len() > 1 {
                let yaw = if keeps_yaw { self.yaw } else { heading(section[0], section[1]) };
                self.walk(section, self.gait(element), None, [Some(0.0); 2], yaw)?;
                at = to;
            }
            if stop.is_some() {
                let sequence = self.playable(&listed)?;
                self.play(sequence, true);
                self.stay(self.player.sequence_ms(sequence));
            }
        }
        Ok(())
    }

    fn stops(&self, element: &Element, spline: &Spline, count: usize) -> Vec<usize> {
        let mut stops = element.list("stopindices");
        if stops.is_empty() {
            let all = if spline.control_count > 0 { spline.control_count } else { count };
            stops = (0..all as i64).collect();
            while stops.len() > element.whole("randomstops", 0).max(0) as usize {
                stops.remove(self.dice.below(stops.len()));
            }
        }
        let mapped = |stop: i64| {
            let place = usize::try_from(stop).ok()?;
            usize::try_from(spline.mapping.get(place).copied().unwrap_or(stop)).ok()
        };
        stops.into_iter().filter_map(mapped).filter(|&stop| stop < count).collect()
    }
}

/// Every barrier in *elements*, also those of their branches (0x144033350 of Anno 1800, 0x14456f780 of Anno 117).
pub(super) fn barriers(elements: &[Element], found: &mut Vec<i64>) {
    for element in elements {
        if element.kind == BARRIER {
            found.push(element.whole("barrierid", 0));
        }
        barriers(&element.elements, found);
        element.branches.iter().for_each(|(_, branch)| barriers(branch, found));
    }
}

/// The barriers of a loop.
pub(super) fn barriers_of(own: Option<&Loop>) -> Vec<i64> {
    let mut found = Vec::new();
    if let Some(own) = own {
        barriers(&own.elements, &mut found);
    }
    found
}
