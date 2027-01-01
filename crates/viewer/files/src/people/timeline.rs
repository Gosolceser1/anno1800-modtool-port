//! What somebody does over time: where they stand and face, what they play since when, how much of them is seen and
//! how large they are.
//!
//! The twin of `EngineTimeline` in app/feedback_timeline.py. It begins with a lead that is seen once and then repeats
//! from there to its end. All times in it are milliseconds.
use super::movement::Piece;
use crate::cfg::Place;
use crate::sequence::{Run, Script};

pub(super) const SECOND: f64 = 1000.0;

/// From when on a sequence plays, and when it began.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clip {
    pub at: i64,
    pub sequence: Option<i64>,
    pub since: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Timeline {
    /// From when on a piece runs, and when its own time is 0.
    pub motion: Vec<(i64, i64, Piece)>,
    pub clips: Vec<Clip>,
    /// Straight from one mark to the next.
    pub opacity: Vec<(i64, f64)>,
    /// From when on it has a size.
    pub scales: Vec<(i64, f64)>,
    pub lead: i64,
    pub length: i64,
}

/// The last of *marks* that has begun.
fn begun<T: Copy>(marks: &[T], ms: f64, at: impl Fn(&T) -> i64) -> T {
    let after = marks.partition_point(|mark| at(mark) as f64 <= ms);
    marks[after.saturating_sub(1)]
}

pub(super) fn turned(position: [f64; 3], yaw: f64, scale: f64) -> Place {
    let half = -yaw / 2.0;
    Place { position, rotation: [0.0, half.sin(), 0.0, half.cos()], scale: [scale; 3] }
}

impl Timeline {
    fn clock(&self, seconds: f64) -> f64 {
        let (at, lead, length) = (seconds.max(0.0) * SECOND, self.lead as f64, self.length as f64);
        if at < length || length <= lead {
            at
        } else {
            lead + (at - lead).rem_euclid(length - lead)
        }
    }

    /// Where it stands on its object after so many seconds.
    pub fn place(&self, seconds: f64) -> Place {
        self.place_at(self.clock(seconds))
    }

    fn place_at(&self, ms: f64) -> Place {
        let (_, base, piece) = begun(&self.motion, ms, |own| own.0);
        let (position, yaw) = piece.at(ms - base as f64);
        turned(position, yaw, begun(&self.scales, ms, |own| own.0).1)
    }

    /// Where it is put at first, with the size that it has once it repeats.
    pub fn start(&self) -> Place {
        let (at, base, piece) = self.motion[0];
        let (position, yaw) = piece.at((at - base) as f64);
        turned(position, yaw, begun(&self.scales, self.lead as f64, |own| own.0).1)
    }

    /// How much of it is seen, from 0 to 1.
    pub fn opacity(&self, seconds: f64) -> f64 {
        self.opacity_at(self.clock(seconds))
    }

    fn opacity_at(&self, ms: f64) -> f64 {
        let after = self.opacity.partition_point(|mark| mark.0 as f64 <= ms);
        let (at, value) = self.opacity[after.saturating_sub(1)];
        match self.opacity.get(after).filter(|_| after > 0) {
            Some(&(then, next)) => value + (next - value) * (ms - at as f64) / (then - at) as f64,
            None => value,
        }
    }

    /// A record whose end does not meet its beginning: they fade out before it and in after it, each in so many *ms*.
    /// The first of what repeats is put behind the end for that, so the next round goes on where they stand.
    // The viewer's own: in the games nobody begins again.
    pub(super) fn softened(mut self, ms: i64) -> Self {
        let (lead, length) = (self.lead, self.length);
        let (by, until) = (length - lead, lead + ms);
        if ms <= 0 || by < 2 * ms {
            return self;
        }
        let is_first = |at: i64| lead < at && at < until;
        let first = begun(&self.motion, lead as f64, |own| own.0);
        let more = self.motion.iter().copied().filter(|own| is_first(own.0));
        let more: Vec<_> = more.map(|(at, base, piece)| (at + by, base + by, piece)).collect();
        self.motion.push((length, first.1 + by, first.2));
        self.motion.extend(more);
        let first = begun(&self.clips, lead as f64, |own| own.at);
        let more = self.clips.iter().copied().filter(|own| is_first(own.at));
        let more: Vec<_> =
            more.map(|own| Clip { at: own.at + by, since: own.since + by, ..own }).collect();
        self.clips.push(Clip { at: length, since: first.since + by, ..first });
        self.clips.extend(more);
        let first = begun(&self.scales, lead as f64, |own| own.0);
        let more = self.scales.iter().copied().filter(|own| is_first(own.0));
        let more: Vec<_> = more.map(|(at, size)| (at + by, size)).collect();
        self.scales.push((length, first.1));
        self.scales.extend(more);
        let goes = length - ms;
        let (before, after) = (self.opacity_at(goes as f64), self.opacity_at(until as f64));
        let share = |from: i64, at: i64| (at - from) as f64 / ms as f64;
        let marks = self.opacity.iter().copied();
        let mut opacity: Vec<(i64, f64)> = marks.clone().filter(|own| own.0 <= goes).collect();
        opacity.push((goes, before));
        let last = marks.clone().filter(|own| goes < own.0 && own.0 < length);
        opacity.extend(last.map(|(at, own)| (at, own * share(at, length))));
        opacity.push((length, 0.0));
        opacity.extend(
            marks.filter(|own| is_first(own.0)).map(|(at, own)| (at + by, own * share(lead, at))),
        );
        opacity.push((length + ms, after));
        self.opacity = opacity;
        (self.lead, self.length) = (until, length + ms);
        self
    }

    /// What it plays, and for how many seconds. Where the lead has ended, the time since its beginning counts on.
    pub fn clip(&self, seconds: f64) -> (Option<i64>, f64) {
        let ms = self.clock(seconds);
        let clip = begun(&self.clips, ms, |own| own.at);
        (clip.sequence, (ms - clip.since as f64) / SECOND)
    }

    /// Each sequence once, in their order.
    pub fn sequences(&self) -> Vec<i64> {
        let mut found = Vec::new();
        for sequence in
            self.clips.iter().filter_map(|clip| clip.sequence).filter(|&sequence| sequence > 0)
        {
            if !found.contains(&sequence) {
                found.push(sequence);
            }
        }
        found
    }

    /// The sequence that it plays longest while it repeats.
    pub fn main_sequence(&self) -> Option<i64> {
        let ends = self.clips.iter().skip(1).map(|clip| clip.at).chain([self.length]);
        let mut totals: Vec<(i64, i64)> =
            self.sequences().into_iter().map(|sequence| (sequence, 0)).collect();
        for (clip, end) in self.clips.iter().zip(ends).filter(|(clip, end)| *end > clip.at) {
            if let Some(own) = totals.iter_mut().find(|own| Some(own.0) == clip.sequence) {
                own.1 += (end - clip.at.max(self.lead)).max(0);
            }
        }
        // The first of the longest.
        totals.iter().rev().max_by_key(|own| own.1).map(|own| own.0)
    }

    /// What it plays while it is seen. A sequence runs on until another one begins, or it is out of sight.
    pub fn script(&self) -> Script {
        let marks = self.sights();
        let ends = self.clips.iter().skip(1).map(|clip| clip.at).chain([self.length]);
        let (mut runs, mut current, mut last): (Vec<Run>, Option<Run>, i64) = (Vec::new(), None, 0);
        for (clip, end) in self.clips.iter().zip(ends) {
            let stops = marks.iter().skip(1).map(|mark| mark.0).chain([self.length]);
            for (&(start, is_seen), stop) in marks.iter().zip(stops) {
                let (begin, until) = (clip.at.max(start), end.min(stop));
                if until <= begin {
                    continue;
                }
                last = last.max(until);
                let plays = clip.sequence.filter(|&sequence| sequence > 0);
                let begin = begin as f64 / SECOND;
                if plays.is_some() || !is_seen {
                    runs.extend(current.take().map(|run| Run { end: begin, ..run }));
                }
                if let Some(sequence) = plays.filter(|_| is_seen) {
                    current = Some(Run {
                        start: begin,
                        end: begin,
                        sequence,
                        since: clip.since as f64 / SECOND,
                    });
                }
            }
        }
        let length = last as f64 / SECOND;
        runs.extend(current.map(|run| Run { end: length, ..run }));
        Script { runs, lead: self.lead as f64 / SECOND, length }
    }

    /// From when on it is seen, or not.
    fn sights(&self) -> Vec<(i64, bool)> {
        let last = self.opacity[self.opacity.len() - 1].1;
        let next = self.opacity.iter().skip(1).copied().chain([(self.length, last)]);
        let mut found: Vec<(i64, bool)> = Vec::new();
        for (&(at, value), (then, following)) in self.opacity.iter().zip(next) {
            let is_seen = value > 0.0 || following > 0.0;
            if then > at && found.last().is_none_or(|mark| mark.1 != is_seen) {
                found.push((at, is_seen));
            }
        }
        found
    }

    pub fn is_ever_seen(&self) -> bool {
        self.sights().iter().any(|mark| mark.1)
    }

    /// From when to when it walks, or turns where it stands: true and false. Joined pieces are one.
    pub fn movements(&self) -> Vec<(i64, i64, bool)> {
        let ends = self.motion.iter().skip(1).map(|own| own.0).chain([self.length]);
        let mut found: Vec<(i64, i64, bool)> = Vec::new();
        for (&(start, _, piece), end) in self.motion.iter().zip(ends) {
            let walks = piece.start != piece.end;
            if end <= start || !walks && piece.turn == 0.0 {
                continue;
            }
            match found.last_mut().filter(|own| own.1 == start && own.2 == walks) {
                Some(own) => own.1 = end,
                None => found.push((start, end, walks)),
            }
        }
        found
    }

    pub fn moves(&self) -> bool {
        self.motion.iter().any(|(_, _, piece)| piece.turn != 0.0 || piece.start != piece.end)
    }
}

#[cfg(test)]
mod tests {
    use super::super::movement::Kind;
    use super::*;

    #[test]
    fn the_lead_is_seen_once() {
        let walk =
            Piece { kind: Kind::Move, end: [4.0, 0.0, 0.0], ..Piece::still(2000, [0.0; 3], 0.0) };
        let own = Timeline {
            motion: vec![(0, 0, walk), (2000, 2000, Piece::still(1000, [4.0, 0.0, 0.0], 0.0))],
            clips: vec![
                Clip { at: 0, sequence: Some(7), since: 0 },
                Clip { at: 2000, sequence: Some(8), since: 2000 },
            ],
            opacity: vec![(0, 1.0), (2000, 1.0), (3000, 0.0)],
            scales: vec![(0, 1.0)],
            lead: 1000,
            length: 3000,
        };
        assert_eq!([0.5, 1.5, 3.5].map(|at| own.place(at).position[0]), [1.0, 3.0, 3.0]);
        let script = own.script();
        assert_eq!(
            (script.runs.len(), script.runs[1].start, script.length, script.lead),
            (2, 2.0, 3.0, 1.0)
        );
        assert_eq!(
            (own.opacity(2.5), own.clip(2.5), own.main_sequence()),
            (0.5, (Some(8), 0.5), Some(7))
        );
        let mut own = own;
        own.motion.insert(1, (1500, 0, walk));
        own.motion[2].2.turn = 1.0;
        assert_eq!(own.movements(), [(0, 2000, true), (2000, 3000, false)]);
    }

    #[test]
    fn who_begins_again_is_out_of_sight_then() {
        let walk = Piece {
            kind: Kind::Move,
            end: [10.0, 0.0, 0.0],
            ..Piece::still(10_000, [0.0; 3], 0.0)
        };
        let clip = |at, sequence| Clip { at, sequence: Some(sequence), since: at };
        let plain = Timeline {
            motion: vec![(0, 0, walk)],
            clips: vec![clip(0, 7), clip(2500, 8)],
            opacity: vec![(0, 1.0)],
            scales: vec![(0, 1.0)],
            lead: 2000,
            length: 10_000,
        };
        let own = plain.clone().softened(1000);
        let x = |at| own.place(at).position[0];
        assert_eq!((own.lead, own.length), (3000, 11_000));
        // Until the end nothing else is new, and at it nobody is seen; then they come on from where they began.
        assert_eq!([1.0, 9.9].map(x), [1.0, 9.9]);
        let seen = [2.0, 9.0, 9.5, 10.0, 10.5, 11.0, 12.0].map(|at| own.opacity(at));
        assert_eq!(seen, [1.0, 1.0, 0.5, 0.0, 0.5, 1.0, 1.0]);
        assert_eq!([10.0, 10.5, 11.0, 11.5].map(x), [2.0, 2.5, 3.0, 3.5]);
        assert_eq!([10.4, 10.6, 11.0].map(|at| own.clip(at).0), [Some(7), Some(8), Some(8)]);
        assert!(
            [10.4, 10.6, 11.0]
                .iter()
                .zip([2.4, 0.1, 0.5])
                .all(|(&at, is)| (own.clip(at).1 - is).abs() < 1e-9)
        );
        assert_eq!(plain.clone().softened(5000), plain, "too short for it");
    }
}
