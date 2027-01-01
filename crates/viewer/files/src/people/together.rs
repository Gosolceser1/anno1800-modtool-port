//! Actors who play together, because they wait for each other at barriers.
//!
//! The twin of `_Performance` in app/feedback_spawn_1800.py, which names the code of the games. The games play on for
//! ever with new draws; the record ends where everybody is as they were before, or after a while.
use std::cell::Cell;
use std::collections::HashMap;

use super::dice::Dice;
use super::track::{Arrival, Stop, Track, stretch};

// Choices of the viewer: how much of an endless performance is recorded.
const PREVIEW_MS: i64 = 120_000;
/// For those who meet, until they do so again in the same way.
const MEETING_MS: i64 = 3 * PREVIEW_MS;
const MOST_ROUNDS: usize = 40;
/// For those who would begin again somewhere else: hardly anybody looks on until then.
const LONG_MS: i64 = 1_200_000;
const LONG_ROUNDS: usize = 400;

/// A barrier, and who waited where in its loops.
type Meeting = (i64, Vec<(usize, usize, (usize, usize))>);

/// Play every track, those with the same barriers together.
pub(super) fn perform<'a>(tracks: &mut [Track<'a>], dice: &Dice<'a>) {
    let mut groups: Vec<(Vec<i64>, Vec<usize>)> = Vec::new();
    for (place, track) in tracks.iter().enumerate() {
        let (joined, others): (Vec<_>, Vec<_>) = groups
            .into_iter()
            .partition(|(ids, _)| ids.iter().any(|id| track.registered.contains(id)));
        groups = others;
        let mut own = (track.registered.clone(), Vec::new());
        for (ids, members) in joined {
            own.0.extend(ids);
            own.1.extend(members);
        }
        own.1.push(place);
        groups.push(own);
    }
    for (_, members) in groups {
        Performance::new(tracks, &members, dice).play();
    }
}

/// For how many releases and players a meeting was looked for, and the one that was found.
type Met = ([usize; 2], Option<(i64, i64)>);

struct Performance<'t, 'a> {
    tracks: &'t mut [Track<'a>],
    dice: &'t Dice<'a>,
    /// How many have to come to a barrier.
    expected: HashMap<i64, usize>,
    /// Those who do not stand still for good, in their order.
    playing: Vec<usize>,
    /// In the order in which they came.
    waiting: Vec<(usize, Arrival)>,
    releases: Vec<(i64, Meeting)>,
    /// What `meeting` found the last time.
    met: Cell<Option<Met>>,
}

impl<'t, 'a> Performance<'t, 'a> {
    fn new(tracks: &'t mut [Track<'a>], members: &[usize], dice: &'t Dice<'a>) -> Self {
        // Every barrier of every state counts, so one that is not played here keeps the others waiting, as in the game.
        let mut expected = HashMap::new();
        for barrier in members.iter().flat_map(|&member| &tracks[member].registered) {
            *expected.entry(*barrier).or_default() += 1;
        }
        let playing =
            members.iter().copied().filter(|&member| tracks[member].problem.is_none()).collect();
        Self {
            tracks,
            dice,
            expected,
            playing,
            waiting: Vec::new(),
            releases: Vec::new(),
            met: Cell::new(None),
        }
    }

    fn play(&mut self) {
        let draws = self.dice.count.get();
        while !self.playing.is_empty() {
            let Some(next) = self.free().min_by_key(|&member| self.tracks[member].now) else {
                self.give_up();
                continue;
            };
            self.advance(next, None);
            if self.is_long_enough(draws) {
                return self.close();
            }
            if self.has_outlasted() {
                self.give_up();
            }
        }
    }

    /// Those who wait for nobody.
    fn free(&self) -> impl Iterator<Item = usize> {
        self.playing
            .iter()
            .copied()
            .filter(|&member| !self.waiting.iter().any(|(who, _)| *who == member))
    }

    fn advance(&mut self, member: usize, release: Option<i64>) {
        match self.tracks[member].go_on(release) {
            Stop::Round => {}
            Stop::Ended => self.playing.retain(|&who| who != member),
            Stop::Arrived(arrival) => {
                self.waiting.push((member, arrival));
                self.release(arrival.barrier);
            }
        }
    }

    /// The last to come sets everyone going.
    fn release(&mut self, barrier: i64) {
        let there: Vec<(usize, Arrival)> = self
            .waiting
            .iter()
            .copied()
            .filter(|(_, arrival)| arrival.barrier == barrier)
            .collect();
        if there.len() < self.expected.get(&barrier).copied().unwrap_or(0) {
            return;
        }
        let Some(ms) = there.iter().map(|(_, arrival)| arrival.ms).max() else { return };
        let who = |(member, arrival): &(usize, Arrival)| {
            (self.tracks[*member].number, self.tracks[*member].index, arrival.place)
        };
        let mut everybody: Vec<_> = there.iter().map(who).collect();
        everybody.sort_unstable();
        self.releases.push((ms, (barrier, everybody)));
        self.waiting.retain(|(_, arrival)| arrival.barrier != barrier);
        for (member, _) in there {
            self.advance(member, Some(ms));
        }
    }

    /// Somebody waits and none of the others can come, or none did for a long time.
    fn has_outlasted(&self) -> bool {
        if self.waiting.is_empty() || self.free().next().is_none() {
            return false;
        }
        let can_come = |member: usize| {
            let track = &self.tracks[member];
            let ahead = track.ahead();
            track.rounds.len() <= MOST_ROUNDS
                && self.waiting.iter().any(|(_, own)| ahead.contains(&own.barrier))
        };
        !self.free().any(can_come)
    }

    /// Those who wait do so for somebody who never comes.
    fn give_up(&mut self) {
        for (member, _) in std::mem::take(&mut self.waiting) {
            self.advance(member, None);
        }
    }

    /// Nothing was drawn and all are back where they were, or enough is recorded.
    fn is_long_enough(&self, draws: usize) -> bool {
        let rounds = || self.playing.iter().map(|&member| &self.tracks[member].rounds);
        if rounds().map(Vec::len).min().is_none_or(|fewest| fewest < 2) {
            return false;
        }
        let is_back = |own: &Vec<(i64, _)>| own[own.len() - 1].1 == own[own.len() - 2].1;
        let is_settled = self.dice.count.get() == draws && rounds().all(is_back);
        if is_settled && (!self.has_barriers() || self.meeting().is_some()) {
            return true;
        }
        let enough =
            if self.is_together() && self.meeting().is_none() { MEETING_MS } else { PREVIEW_MS };
        let lasts = |ms: i64, most: usize| {
            self.playing.iter().all(|&member| self.tracks[member].now >= ms)
                || rounds().any(|own| own.len() > most)
        };
        lasts(enough, MOST_ROUNDS) && (!self.would_jump() || lasts(LONG_MS, LONG_ROUNDS))
    }

    /// Whether somebody would begin again somewhere else if the record ended now: see `close`.
    fn would_jump(&self) -> bool {
        if self.has_barriers() && self.meeting().is_some() {
            return false;
        }
        self.is_together() || self.playing.iter().any(|&member| !self.tracks[member].comes_back)
    }

    /// Does more than one come to a barrier in every round?
    fn is_together(&self) -> bool {
        self.playing.iter().filter(|&&member| !self.tracks[member].ahead().is_empty()).count() > 1
    }

    fn has_barriers(&self) -> bool {
        self.playing.iter().any(|&member| !self.tracks[member].registered.is_empty())
    }

    /// The stretch between two equal releases in which everybody took part.
    fn meeting(&self) -> Option<(i64, i64)> {
        let now = [self.releases.len(), self.playing.len()];
        if let Some((_, found)) = self.met.get().filter(|own| own.0 == now) {
            return found;
        }
        let found = self.look_for_meeting();
        self.met.set(Some((now, found)));
        found
    }

    fn look_for_meeting(&self) -> Option<(i64, i64)> {
        let is_there = |who: &Meeting| {
            let has = |&member: &usize| {
                let track = &self.tracks[member];
                who.1.iter().any(|own| (own.0, own.1) == (track.number, track.index))
            };
            let is_playing = |own: &(usize, usize, (usize, usize))| {
                let same = |&member: &usize| {
                    (self.tracks[member].number, self.tracks[member].index) == (own.0, own.1)
                };
                self.playing.iter().any(same) && own.2.0 == 1
            };
            self.playing.iter().all(has) && who.1.iter().all(is_playing)
        };
        let marks: Vec<(i64, &Meeting)> = self
            .releases
            .iter()
            .filter(|(_, who)| is_there(who))
            .map(|(ms, who)| (*ms, who))
            .collect();
        stretch(&marks).filter(|(_, _, jumps)| !jumps).map(|(lead, length, _)| (lead, length))
    }

    fn close(&mut self) {
        let mut shared = if self.has_barriers() { self.meeting() } else { None };
        let jumps = shared.is_none() && self.is_together();
        if jumps {
            // They jump, but all at the same time.
            let lead = self.playing.iter().map(|&member| self.tracks[member].rounds[0].0).max();
            let length = self.playing.iter().map(|&member| self.tracks[member].now).min();
            shared = lead.zip(length);
        }
        for &member in &self.playing {
            let track = &mut self.tracks[member];
            match shared.filter(|(lead, length)| length > lead) {
                Some((lead, length)) => {
                    (track.lead, track.length, track.jumps) = (lead, length, jumps)
                }
                None => track.close(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::super::{Asked, People};
    use crate::game::Game;

    /// ANNO_GAMES: folders of games, `;` between them. Everybody of every object: who begins again in sight and
    /// somewhere else, how many have a long record, and what it costs.
    #[test]
    #[ignore = "reads the installed games of ANNO_GAMES"]
    fn nobody_leaps() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(std::path::Path::new(folder)).unwrap();
            let people = People::read(&game, 1).unwrap();
            let own = game
                .names()
                .filter(|own| own.starts_with("data/"))
                .filter_map(|own| own.strip_suffix(".fc"));
            let cfgs: Vec<String> =
                own.map(|own| format!("{own}.cfg")).filter(|own| game.has(own)).collect();
            let (mut all, mut long, mut waiting, mut marks, mut leaps) = (0, 0, 0, 0, Vec::new());
            let mut took: Vec<(f64, usize, &str)> = Vec::new();
            for cfg in &cfgs {
                let begun = Instant::now();
                let Some(found) = people.on(cfg, &Asked { state: None, ground: 0.0 }, &game) else {
                    continue;
                };
                took.push((begun.elapsed().as_secs_f64(), found.actors.len(), cfg));
                (all, long, waiting) =
                    (all + found.actors.len(), long + found.jumps, waiting + found.waiting);
                for own in found.actors.iter().map(|own| &own.timeline) {
                    marks += own.motion.len() + own.clips.len() + own.opacity.len();
                    let [before, after] = [-0.001, 0.0].map(|at| own.length as f64 / 1e3 + at);
                    let [a, b] = [before, after].map(|at| own.place(at).position);
                    let far = (0..3).map(|at| (a[at] - b[at]).powi(2)).sum::<f64>().sqrt();
                    if far > 0.1 && own.opacity(before).min(own.opacity(after)) > 0.05 {
                        leaps.push((far, own.length, found.jumps, found.actors.len(), cfg));
                    }
                }
            }
            took.sort_by(|a, b| b.0.total_cmp(&a.0));
            let sum: f64 = took.iter().map(|own| own.0).sum();
            println!("LEAPS {:?}: {} objects, {all} people", game.which, took.len());
            println!("LEAPS {long} with a long record, {waiting} wait for ever");
            let ours = leaps.iter().filter(|own| own.2 > 0).count();
            println!("LEAPS {ours} of them beside a long record");
            println!(
                "LEAPS {} in sight; {marks} marks; {sum:.2} s for all, the longest {:?}",
                leaps.len(),
                &took[..took.len().min(4)]
            );
            leaps.sort_by(|a, b| b.0.total_cmp(&a.0));
            println!("LEAPS {:?}", &leaps[..leaps.len().min(24)]);
        }
    }
}
