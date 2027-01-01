//! How people, animals and carts move along their way points: a list of timed pieces.
//!
//! The twin of app/feedback_motion.py and of `Planner` in app/feedback_spawn_117.py, which name the code of the games.
//! Those whose asset forces the primitive movement have one speed and sharp corners (Anno 1800 0x141c16820, Anno 117
//! 0x1404ec3d0), all others speed up, brake and take corners in an arc (0x141c17090, 0x1404ed6f0). Angles are radians.
use std::f64::consts::PI;

use super::numbers::Numbers;

type Point = [f64; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// On the spot, begun and ended slowly.
    Turn,
    Move,
    /// It changes its speed.
    Ramp,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    pub kind: Kind,
    pub ms: i64,
    pub start: Point,
    pub end: Point,
    pub yaw: f64,
    /// Added to the yaw while it runs.
    pub turn: f64,
    /// The speed at its start and at its end.
    pub speeds: [f64; 2],
}

/// How an asset moves.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Mover {
    /// Metres a second.
    pub speed: f64,
    pub acceleration: f64,
    /// Below 0.
    pub deceleration: f64,
    /// Radians a second.
    pub turn_speed: f64,
    pub turn_in_place: f64,
    pub turn_radius: f64,
    pub turn_slowdown: f64,
    /// Percent.
    pub turn_movement: f64,
    pub arc_step: i64,
    pub is_primitive: bool,
}

/// A way point.
#[derive(Clone, Copy)]
struct Step {
    point: Point,
    yaw: f64,
    speed: f64,
    is_on_arc: bool,
}

pub(super) fn heading(start: Point, end: Point) -> f64 {
    (end[2] - start[2]).atan2(end[0] - start[0])
}

fn between(start: Point, end: Point, share: f64) -> Point {
    std::array::from_fn(|axis| start[axis] + (end[axis] - start[axis]) * share)
}

pub(super) fn distance(start: Point, end: Point) -> f64 {
    (0..3).map(|axis| (end[axis] - start[axis]).powi(2)).sum::<f64>().sqrt()
}

/// The points without close pairs: the earlier point of a pair goes.
fn merged(points: &[Point], least: f64) -> Vec<Point> {
    let mut kept: Vec<Point> = Vec::new();
    for &point in points {
        while kept.last().is_some_and(|&last| distance(last, point) < least) {
            kept.pop();
        }
        kept.push(point);
    }
    kept
}

impl Piece {
    pub fn still(ms: i64, point: Point, yaw: f64) -> Self {
        Self { kind: Kind::Move, ms, start: point, end: point, yaw, turn: 0.0, speeds: [0.0; 2] }
    }

    pub fn end_yaw(&self) -> f64 {
        self.yaw + self.turn
    }

    /// Of a piece that goes somewhere: what of it lies between these two moments, in its own ms, and takes so many
    /// *ms* now.
    pub fn part(&self, [from, until]: [f64; 2], ms: i64) -> Self {
        let [(start, yaw), (end, last)] = [from, until].map(|own| self.at(own));
        let [v0, v1] = self.speeds;
        let speeds =
            [from, until].map(|own| v0 + (v1 - v0) * (own / self.ms as f64).clamp(0.0, 1.0));
        Self { ms, start, end, yaw, turn: last - yaw, speeds, ..*self }
    }

    /// Place and yaw after so many milliseconds.
    pub fn at(&self, ms: f64) -> (Point, f64) {
        let share = (ms / self.ms as f64).clamp(0.0, 1.0);
        let [v0, v1] = self.speeds;
        let turned = if self.kind == Kind::Turn { 0.5 * (1.0 - (PI * share).cos()) } else { share };
        let is_ramp = self.kind == Kind::Ramp && v0 + v1 > 0.0;
        let way = if is_ramp { share * (2.0 * v0 + (v1 - v0) * share) / (v0 + v1) } else { share };
        (between(self.start, self.end, way), self.yaw + self.turn * turned)
    }
}

/// Place and yaw so many milliseconds into *pieces*; the end is held.
pub(super) fn sample(pieces: &[Piece], mut ms: i64) -> Option<(Point, f64)> {
    for piece in pieces {
        if ms <= piece.ms {
            return Some(piece.at(ms as f64));
        }
        ms -= piece.ms;
    }
    pieces.last().map(|piece| piece.at(piece.ms as f64))
}

pub(super) struct Planner<'a> {
    pub numbers: &'a Numbers,
}

impl Planner<'_> {
    /// The pieces of a walk through *points*; None: it cannot start. *end_yaw* None: it keeps facing its last leg.
    pub fn plan(
        &self,
        points: &[Point],
        start_yaw: f64,
        end_yaw: Option<f64>,
        speeds: [f64; 2],
        mover: &Mover,
    ) -> Option<Vec<Piece>> {
        if points.is_empty() {
            None
        } else if !mover.is_primitive {
            self.accelerated(points, start_yaw, end_yaw, speeds, mover)
        } else if self.numbers.own_117.is_some() && mover.speed <= 0.0 && points.len() > 1 {
            // 0x1404ec3d0 does not guard: each leg takes its least time.
            let leg = |two: &[Point]| Piece {
                end: two[1],
                ..Piece::still(self.numbers.event_ms, two[0], end_yaw.unwrap_or(0.0))
            };
            Some(points.windows(2).map(leg).collect())
        } else {
            self.primitive(points, start_yaw, end_yaw, mover)
        }
    }

    fn ms(&self, seconds: f64) -> i64 {
        ((seconds * self.numbers.milliseconds) as i64).max(1)
    }

    /// Turning on the spot, the short way round.
    pub fn turn(&self, point: Point, yaw: f64, target: f64, speed: f64) -> Piece {
        let turn = self.short(target - yaw);
        Piece { kind: Kind::Turn, turn, ..Piece::still(self.ms(turn.abs() / speed), point, yaw) }
    }

    fn walk(&self, start: Point, end: Point, speed: f64, yaw: f64, target: f64) -> Piece {
        let ms = self.ms(distance(start, end) / speed);
        Piece {
            kind: Kind::Move,
            ms,
            start,
            end,
            yaw,
            turn: self.short(target - yaw),
            speeds: [speed; 2],
        }
    }

    fn ramp(&self, start: Point, end: Point, speeds: [f64; 2], yaw: f64, target: f64) -> Piece {
        let mean = (speeds[0] + speeds[1]) * self.numbers.half;
        let ms = if mean > 0.0 { self.ms(distance(start, end) / mean) } else { 1 };
        Piece { kind: Kind::Ramp, ms, start, end, yaw, turn: self.short(target - yaw), speeds }
    }

    pub fn wrapped(&self, angle: f64) -> f64 {
        angle.rem_euclid(self.numbers.two_pi)
    }

    /// The angle from minus to plus half a turn.
    pub fn short(&self, angle: f64) -> f64 {
        let angle = self.wrapped(angle);
        if angle >= self.numbers.two_pi / 2.0 { angle - self.numbers.two_pi } else { angle }
    }

    fn primitive(
        &self,
        points: &[Point],
        start: f64,
        end: Option<f64>,
        mover: &Mover,
    ) -> Option<Vec<Piece>> {
        let points = merged(points, self.numbers.primitive_merge);
        if points.len() == 1 {
            return self.stand(points[0], start, end, mover.turn_speed);
        }
        if mover.speed <= 0.0 || mover.turn_speed <= 0.0 {
            return None;
        }
        let mut yaw = heading(points[0], points[1]);
        let mut pieces = vec![self.turn(points[0], start, yaw, mover.turn_speed)];
        for (index, two) in points.windows(2).enumerate() {
            let (here, there) = (two[0], two[1]);
            let leg = heading(here, there);
            // Seen from the start of this leg, not from the corner.
            let next = points.get(index + 2).map_or(leg, |&next| heading(here, next));
            let turn_in = self.short(leg - yaw).abs() / mover.turn_speed;
            let turn_out = self.short(next - leg).abs() / mover.turn_speed;
            let seconds = distance(here, there) / mover.speed;
            if seconds > turn_in + turn_out {
                let first = between(here, there, turn_in / seconds);
                let last = between(here, there, (seconds - turn_out) / seconds);
                if turn_in != 0.0 {
                    pieces.push(self.walk(here, first, mover.speed, yaw, leg));
                }
                pieces.push(self.walk(first, last, mover.speed, leg, leg));
                if turn_out != 0.0 {
                    pieces.push(self.walk(last, there, mover.speed, leg, next));
                }
                yaw = next;
            } else {
                let part = yaw + self.short(next - yaw) * turn_in / seconds;
                let target = if seconds > turn_in { part } else { next };
                pieces.push(self.walk(here, there, mover.speed, yaw, target));
                yaw = target;
            }
        }
        // Anno 117 compares the plain numbers (0x1404ecaf9): a whole turn between them takes a millisecond.
        let is_else = |end: &f64| match self.numbers.own_117 {
            Some(_) => *end as f32 != yaw as f32,
            None => self.short(end - yaw) != 0.0,
        };
        if let Some(end) = end.filter(is_else) {
            pieces.push(self.turn(points[points.len() - 1], yaw, end, mover.turn_speed));
        }
        Some(pieces)
    }

    /// A way of one point: a turn there, or one millisecond.
    fn stand(&self, point: Point, yaw: f64, end: Option<f64>, speed: f64) -> Option<Vec<Piece>> {
        match end.filter(|&end| end != yaw) {
            None => Some(vec![Piece::still(1, point, yaw)]),
            Some(end) => (speed > 0.0).then(|| vec![self.turn(point, yaw, end, speed)]),
        }
    }

    fn accelerated(
        &self,
        points: &[Point],
        start_yaw: f64,
        end_yaw: Option<f64>,
        [start_speed, end_speed]: [f64; 2],
        mover: &Mover,
    ) -> Option<Vec<Piece>> {
        let own = self.numbers;
        let is_able = mover.speed > 0.0
            && mover.speed < own.speed_limit
            && mover.acceleration > 0.0
            && mover.deceleration < 0.0
            && mover.turn_speed > 0.0;
        if !is_able {
            return None;
        }
        let points = merged(points, own.merge);
        if points.len() == 1 {
            return self.stand(points[0], start_yaw, end_yaw, mover.turn_in_place);
        }
        let (mut pieces, first) = self.start(points[0], points[1], start_yaw, start_speed, mover);
        let mut way = vec![first];
        self.corners(&mut way, &points, mover);
        let lengths: Vec<f64> =
            way.windows(2).map(|two| distance(two[0].point, two[1].point)).collect();
        self.set_speeds(&mut way, &lengths, end_speed, mover);
        self.smooth(&mut way, &lengths, mover);
        for (index, &length) in lengths.iter().enumerate() {
            let (here, there) = (way[index], way[index + 1]);
            if length >= own.short_segment {
                let usual = if here.is_on_arc { here.speed } else { mover.speed };
                self.segment(
                    &here,
                    &there,
                    length,
                    here.speed.max(usual).max(there.speed),
                    mover,
                    &mut pieces,
                );
            } else if index == lengths.len() - 1 {
                pieces.push(self.ramp(
                    here.point,
                    there.point,
                    [here.speed, there.speed],
                    here.yaw,
                    there.yaw,
                ));
            }
        }
        let yaw = way[way.len() - 1].yaw;
        let last = points[points.len() - 1];
        match end_yaw {
            Some(end) if (yaw - end).abs() >= own.end_turn => {
                pieces.push(self.turn(last, yaw, end, mover.turn_in_place));
            }
            // Anno 117 always ends on the last point itself (0x1404ef223), Anno 1800 where the way does (0x141c18a33).
            Some(end) if own.own_117.is_some() => pieces.push(Piece::still(1, last, end)),
            _ => {}
        }
        Some(pieces)
    }

    /// The first way point. One that may not turn at full movement turns on a short ramp first.
    fn start(
        &self,
        first: Point,
        second: Point,
        yaw: f64,
        speed: f64,
        mover: &Mover,
    ) -> (Vec<Piece>, Step) {
        let own = self.numbers;
        let ahead = heading(first, second);
        let angle = self.short(yaw - ahead).abs();
        let flat = (second[0] - first[0]).hypot(second[2] - first[2]);
        if angle <= own.start_turn_angle || flat <= 0.0 || mover.turn_movement >= own.full_movement
        {
            return (Vec::new(), Step { point: first, yaw, speed, is_on_arc: false });
        }
        let share = own.movement_floor.max(mover.turn_movement * own.movement_percent);
        let seconds = angle / mover.turn_speed;
        let rate = if speed > mover.speed { mover.deceleration } else { mover.acceleration };
        let ramp = ((mover.speed - speed) / rate).min(seconds);
        let way = (seconds - ramp) * mover.speed + rate * own.half * ramp * ramp + ramp * speed;
        let reach = (share * way).min(flat);
        let mean = reach / seconds;
        let low = speed.min(mean);
        let high = mean + mean - low;
        let point = between(first, second, reach / flat);
        let step = Step { point, yaw: ahead, speed: high, is_on_arc: false };
        (vec![self.ramp(first, point, [low, high], yaw, ahead)], step)
    }

    /// On a long leg the turn ends before the leg does.
    fn push(&self, way: &mut Vec<Step>, step: Step, mover: &Mover) {
        let own = self.numbers;
        let last = way[way.len() - 1];
        let angle = self.short(step.yaw - last.yaw).abs();
        let mean = (last.speed + step.speed + mover.speed) / own.push_mean;
        let seconds = distance(last.point, step.point) / mean;
        if seconds > own.push_seconds && angle > own.push_angle {
            let share = angle / mover.turn_speed / seconds;
            if share < own.push_share {
                let point = between(last.point, step.point, share);
                way.push(Step {
                    point,
                    yaw: step.yaw,
                    speed: mover.speed,
                    is_on_arc: last.is_on_arc,
                });
            }
        }
        way.push(step);
    }

    /// The way points after the first: corners become the chords of an arc.
    fn corners(&self, way: &mut Vec<Step>, points: &[Point], mover: &Mover) {
        let own = self.numbers;
        for (index, &corner) in points.iter().enumerate().skip(1) {
            let before = way[way.len() - 1].point;
            let away =
                |point: Point| -> Point { std::array::from_fn(|axis| point[axis] - corner[axis]) };
            let back = away(before);
            let leg = back[0].hypot(back[2]);
            if leg < own.corner_leg {
                continue;
            }
            let yaw = self.wrapped(heading(before, corner));
            let straight = Step { point: corner, yaw, speed: mover.speed, is_on_arc: false };
            let Some(&next) = points.get(index + 1) else {
                self.push(way, straight, mover);
                continue;
            };
            let ahead = away(next);
            let onward = ahead[0].hypot(ahead[2]);
            if onward < own.corner_leg {
                continue;
            }
            let (u1, u2) = (back.map(|value| value / leg), ahead.map(|value| value / onward));
            let dot = u1[0] * u2[0] + u1[2] * u2[2];
            if dot > own.fold_dot {
                // The legs fold back on themselves: no arc.
                self.push(way, straight, mover);
            } else if dot < own.straight_dot {
                // Nearly straight on: a needless point between short legs is dropped.
                let is_level = dot + u1[1] * u2[1] >= own.straight_dot;
                if is_level || leg.max(onward * own.half) >= own.straight_leg {
                    self.push(way, straight, mover);
                }
            } else {
                let cut = mover.turn_radius.min(leg).min(onward * own.half);
                self.arc(way, corner, [u1, u2], dot, cut, mover);
            }
        }
    }

    fn arc(
        &self,
        way: &mut Vec<Step>,
        corner: Point,
        [u1, u2]: [Point; 2],
        dot: f64,
        cut: f64,
        mover: &Mover,
    ) {
        let own = self.numbers;
        let first = [corner[0] + u1[0] * cut, corner[2] + u1[2] * cut];
        let second = [corner[0] + u2[0] * cut, corner[2] + u2[2] * cut];
        // Where the normals of both legs meet.
        let cross = u1[0] * u2[2] - u1[2] * u2[0];
        let centre = if cross != 0.0 {
            let reach = ((second[0] - first[0]) * u2[0] + (second[1] - first[1]) * u2[2]) / cross;
            [first[0] - u1[2] * reach, first[1] + u1[0] * reach]
        } else {
            [
                corner[0] * 2.0 - (first[0] + second[0]) * own.half,
                corner[2] * 2.0 - (first[1] + second[1]) * own.half,
            ]
        };
        let radius = (first[0] - centre[0]).hypot(first[1] - centre[1]);
        let start = (first[1] - centre[1]).atan2(first[0] - centre[0]);
        let angle = self.short((second[1] - centre[1]).atan2(second[0] - centre[0]) - start);
        let slowdown = mover.turn_slowdown;
        let bend = 1.0 - ((1.0 + dot) * own.half).max(0.0).sqrt();
        let share = (cut / mover.turn_radius).min(1.0) * bend * slowdown + 1.0 - slowdown;
        let speed = mover.speed * own.corner_floor.max(share);
        // No faster than it can turn.
        let seconds = (angle.abs() / mover.turn_speed).max(angle.abs() * radius / speed);
        if seconds.is_nan() || seconds <= 0.0 {
            return;
        }
        let (ms, speed) = (self.ms(seconds), angle.abs() * radius / seconds);
        let count = (ms / mover.arc_step).max(own.fewest_samples).min(own.most_samples);
        let side = own.quarter_turn.copysign(angle);
        for index in 0..count {
            let turned = start
                + angle * ((index as f64 / (count - 1) as f64 * ms as f64).trunc() / ms as f64);
            let point =
                [centre[0] + radius * turned.cos(), corner[1], centre[1] + radius * turned.sin()];
            let last = way[way.len() - 1].point;
            if (point[0] - last[0]).abs().max((point[2] - last[2]).abs()) >= own.end_turn {
                let yaw = self.wrapped(turned + side);
                self.push(way, Step { point, yaw, speed, is_on_arc: true }, mover);
            }
        }
        if let Some(last) = way.last_mut() {
            last.is_on_arc = false;
        }
    }

    fn set_speeds(&self, way: &mut [Step], lengths: &[f64], end_speed: f64, mover: &Mover) {
        let own = self.numbers;
        if let Some(last) = way.last_mut() {
            last.speed = end_speed;
        }
        for (index, length) in lengths.iter().enumerate() {
            if way[0].speed <= mover.speed && mover.speed < way[index].speed {
                way[index].speed = mover.speed;
            }
            let (now, then) = (way[index].speed, way[index + 1].speed);
            if then > now {
                let reach = (now * now + 2.0 * mover.acceleration * length)
                    .max(0.0)
                    .sqrt()
                    .min(mover.speed);
                if then > reach {
                    match own.blend_next.filter(|_| index == lengths.len() - 1) {
                        None => way[index + 1].speed = reach,
                        Some(next) if index > 0 => {
                            way[index].speed = then * next + now * own.blend_own
                        }
                        Some(_) => {}
                    }
                }
            } else if then < now {
                self.brake(way, lengths, index, mover);
            }
        }
    }

    /// Lower the speeds before a slower point until the braking fits.
    fn brake(&self, way: &mut [Step], lengths: &[f64], from: usize, mover: &Mover) {
        for index in (0..=from).rev() {
            let (now, then) = (way[index].speed, way[index + 1].speed);
            let square = then * then - 2.0 * mover.deceleration * lengths[index];
            let reach = square.max(0.0).sqrt().min(mover.speed);
            if then >= now || now <= reach {
                return;
            }
            if index > 0 {
                way[index].speed = reach;
            } else if lengths.len() > 1 {
                way[1].speed = then * self.numbers.blend_own + now * self.numbers.blend_first;
            }
        }
    }

    /// Spread turns over close way points, one group after the other.
    fn smooth(&self, way: &mut [Step], lengths: &[f64], mover: &Mover) {
        for (index, three) in lengths.windows(3).enumerate() {
            let total = three[0] + three[1] + three[2];
            let from = way[index].yaw;
            if total < self.numbers.smooth_floor {
                (way[index + 1].yaw, way[index + 2].yaw) = (from, from);
            } else if total < mover.speed * self.numbers.smooth_seconds {
                let angle = self.short(way[index + 3].yaw - from);
                way[index + 1].yaw = self.wrapped(from + three[0] * angle / total);
                way[index + 2].yaw = self.wrapped(from + (three[0] + three[1]) * angle / total);
            }
        }
    }

    /// Speeding up to *top*, going on and braking between two points.
    fn segment(
        &self,
        here: &Step,
        there: &Step,
        length: f64,
        top: f64,
        mover: &Mover,
        pieces: &mut Vec<Piece>,
    ) {
        let own = self.numbers;
        let (up, down, v0, v1) = (mover.acceleration, mover.deceleration, here.speed, there.speed);
        let ramp_length =
            |low: f64, high: f64, rate: f64| (high - low) / rate * (low + high) * own.half;
        let reached = |rate: f64| (2.0 * rate * length + v0 * v0).max(0.0).sqrt().min(top);
        let whole = |end: f64| self.ramp(here.point, there.point, [v0, end], here.yaw, there.yaw);
        let speeding = ramp_length(v0, top, up);
        if v1 == top {
            if (v0 - top).abs() < own.end_turn {
                pieces.push(whole(v1));
            } else if length <= speeding {
                pieces.push(whole(reached(up)));
            } else {
                self.split(here, there, length, &[(speeding, top)], pieces);
            }
            return;
        }
        let braking = ramp_length(top, v1, down);
        if length > speeding + braking {
            return self.split(
                here,
                there,
                length,
                &[(speeding, top), (length - braking, top)],
                pieces,
            );
        }
        if (v1 - v0).abs() >= own.end_turn {
            let need = ramp_length(v0, v1, if v1 > v0 { up } else { down });
            if need > length || (need - length).abs() < own.ramp_slack {
                pieces.push(whole(if v1 > v0 {
                    reached(up).min(v1)
                } else {
                    v1.max(reached(down))
                }));
                return;
            }
        }
        let square = (v0 * v0 * down - v1 * v1 * up + 2.0 * up * down * length) / (down - up);
        let peak = if square >= 0.0 { square.sqrt() } else { v0.max(v1) };
        self.split(
            here,
            there,
            length,
            &[(ramp_length(v0, peak, up).max(0.0).min(length), peak)],
            pieces,
        );
    }

    /// Ramps, and even stretches, between marks of distance and speed.
    fn split(
        &self,
        here: &Step,
        there: &Step,
        length: f64,
        marks: &[(f64, f64)],
        pieces: &mut Vec<Piece>,
    ) {
        let turn = self.short(there.yaw - here.yaw);
        let mut last = (0.0, here.speed);
        for &(to, high) in marks.iter().chain([&(length, there.speed)]) {
            let (at, low) = last;
            let (a, b) = (at / length, to / length);
            let start = if at == 0.0 { here.point } else { between(here.point, there.point, a) };
            let end = if to == length { there.point } else { between(here.point, there.point, b) };
            let (yaw, target) = (here.yaw + turn * a, here.yaw + turn * b);
            pieces.push(if low == high {
                self.walk(start, end, low, yaw, target)
            } else {
                self.ramp(start, end, [low, high], yaw, target)
            });
            last = (to, high);
        }
    }
}
