//! The animations of models (.rdm files without a mesh), with the keys that the game plays.
//!
//! The twin of app/rdm_animation.py and, for Anno 117, of app/clip_resample_117.py; they name the code of the games.
use std::iter;

use crate::rdm::{ANIMATION, File, List, Problem, Read, broken};

const RECORD: usize = 16;
const TRACK: usize = 8;
const KEY: usize = 32;
const SECOND: f64 = 1000.0;

pub type Turn = [f64; 4];

/// How a joint stands on the one before it, from *time* on. Up to the next key both change evenly.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key {
    /// x, y, z, w. The keys of a track lie on one side: the way between two of them is the short one.
    pub turn: Turn,
    pub place: [f64; 3],
    /// Seconds.
    pub time: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    /// The joint that it moves.
    pub joint: String,
    pub keys: Vec<Key>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    /// Of its first record: the name of a mesh, and keys in a second.
    pub name: String,
    pub rate: u32,
    /// Seconds.
    pub length: f64,
    /// Of all records. Where two move a joint of one name, the first of them has it.
    pub tracks: Vec<Track>,
}

impl Clip {
    /// The clip in the file *data*. *step*: the milliseconds between two keys that the game makes of those in the file
    /// (Anno 117, `Animations::open`); None: it plays them as they are.
    pub fn read(data: &[u8], step: Option<u32>) -> Read<Self> {
        let file = File::new(data)?;
        let at = file.pointer(file.root()? + ANIMATION)?;
        if at == 0 {
            return broken("no animation");
        }
        let records = file.list(at)?;
        if records.stride < RECORD {
            return broken(format!("animations of {} bytes", records.stride));
        }
        let mut own = Self { name: String::new(), rate: 0, length: 0.0, tracks: Vec::new() };
        let mut longest = 0;
        for index in 0..records.count {
            let at = records.at(index);
            let length = file.long(at + 8)?;
            longest = longest.max(length);
            if index == 0 {
                (own.name, own.rate) = (name(&file, file.pointer(at)?)?, file.long(at + 12)?);
            }
            for mut track in tracks(&file, file.pointer(at + 4)?)? {
                if own.tracks.iter().any(|known| known.joint == track.joint) {
                    continue;
                }
                if let Some(step) = step.filter(|&step| step > 0 && length > 0) {
                    track.keys = resampled(&track.keys, length, step);
                }
                own.tracks.push(track);
            }
        }
        own.length = f64::from(longest) / SECOND;
        Ok(own)
    }

    /// How long it plays: as the file says, or up to its last key.
    pub fn seconds(&self) -> f64 {
        if self.length > 0.0 {
            return self.length;
        }
        self.tracks
            .iter()
            .filter_map(|track| track.keys.last())
            .map(|key| key.time)
            .fold(0.0, f64::max)
    }
}

impl Track {
    /// Turn and place after *seconds*. Before the first key and after the last one it stands still.
    pub fn at(&self, seconds: f64) -> Option<(Turn, [f64; 3])> {
        let next = self.keys.partition_point(|key| key.time <= seconds);
        let from = self.keys.get(next.saturating_sub(1))?;
        let to = self.keys.get(next).unwrap_or(from);
        let span = to.time - from.time;
        let share = if span > 0.0 { ((seconds - from.time) / span).clamp(0.0, 1.0) } else { 0.0 };
        Some((unit(between(from.turn, to.turn, share)), between(from.place, to.place, share)))
    }
}

fn between<const N: usize>(from: [f64; N], to: [f64; N], share: f64) -> [f64; N] {
    std::array::from_fn(|axis| from[axis] + (to[axis] - from[axis]) * share)
}

pub(crate) fn dot(a: Turn, b: Turn) -> f64 {
    iter::zip(a, b).map(|(a, b)| a * b).sum()
}

/// *turn* with the length 1; one without a length turns nothing.
pub(crate) fn unit(turn: Turn) -> Turn {
    let length = dot(turn, turn).sqrt();
    if length > 0.0 { turn.map(|one| one / length) } else { [0.0, 0.0, 0.0, 1.0] }
}

/// Some names are behind a second pointer.
fn name(file: &File, at: usize) -> Read<String> {
    let is_pointer =
        at != 0 && matches!(file.list(at)?, List { count: 1, stride, .. } if stride != 1);
    let at = if is_pointer { file.pointer(at)? } else { at };
    file.words(at).map(|name| name.trim_end_matches('\0').to_string())
}

fn tracks(file: &File, at: usize) -> Read<Vec<Track>> {
    if at == 0 {
        return Ok(Vec::new());
    }
    let list = file.list(at)?;
    if list.stride < TRACK {
        return broken(format!("tracks of {} bytes", list.stride));
    }
    let mut found = Vec::new();
    for index in 0..list.count {
        let joint = name(file, file.pointer(list.at(index))?)?;
        let keys = file.pointer(list.at(index) + 4)?;
        if keys != 0 {
            let keys = self::keys(file, keys).map_err(|problem| match problem {
                Problem::Broken(words) => Problem::Broken(format!("{joint}: {words}")),
                other => other,
            })?;
            found.push(Track { joint, keys });
        }
    }
    Ok(found)
}

fn keys(file: &File, at: usize) -> Read<Vec<Key>> {
    let list = file.list(at)?;
    if list.stride < KEY {
        return broken(format!("keys of {} bytes", list.stride));
    }
    let mut found: Vec<Key> = Vec::with_capacity(list.count);
    for index in 0..list.count {
        let all: [f64; 8] = file.floats(list.at(index))?.map(f64::from);
        if all.iter().any(|one| !one.is_finite()) {
            return broken(format!("key {index} is not finite"));
        }
        let [x, y, z, w, across, up, along, time] = all;
        // The games turn the other way round than the file says.
        let mut turn = [x, y, z, -w];
        if let Some(last) = found.last() {
            if time < last.time {
                return broken(format!("key {index} at {time} s goes back"));
            }
            if dot(last.turn, turn) < 0.0 {
                turn = turn.map(|one| -one);
            }
        }
        found.push(Key { turn, place: [across, up, along], time });
    }
    Ok(found)
}

/// The keys that Anno 117 makes of *keys*, one every *step* milliseconds.
///
/// A clip of *length* milliseconds rarely ends on a step. The last new key then lies beyond the end, placed so that the
/// way to it passes the last key of the file in time. Not done here: the game keeps a turn in 20 bits a number.
fn resampled(keys: &[Key], length: u32, step: u32) -> Vec<Key> {
    let [.., last] = keys else { return Vec::new() };
    if keys.len() < 2 {
        return keys.to_vec();
    }
    let ends: Vec<f64> = keys.iter().map(|key| key.time * SECOND).collect();
    let second = |number: u32| f64::from(number * step) / SECOND;
    let mut place = 0;
    let mut found: Vec<Key> = Vec::new();
    for number in 0..=length / step {
        let at = f64::from(number * step);
        while place + 1 < keys.len() && ends[place + 1] <= at {
            place += 1;
        }
        let next = (place + 1).min(keys.len() - 1);
        let span = ends[next] - ends[place];
        let share = if span > 0.0 { (at - ends[place]) / span } else { 0.0 };
        let turn = unit(between(keys[place].turn, keys[next].turn, share));
        found.push(Key {
            turn,
            place: between(keys[place].place, keys[next].place, share),
            time: second(number),
        });
    }
    if !length.is_multiple_of(step)
        && let Some(&from) = found.last()
    {
        let share = (ends[ends.len() - 1] - from.time * SECOND) / f64::from(step);
        // A track that ended before stays where it is.
        let share = if share > 0.0 { share } else { 1.0 };
        let turn = unit(beyond(from.turn, last.turn, share));
        found.push(Key {
            turn,
            place: beyond(from.place, last.place, share),
            time: second(length / step + 1),
        });
    }
    for key in &mut found {
        key.place = key.place.map(as_half);
    }
    found
}

/// The half float next to *value*.
fn as_half(value: f64) -> f64 {
    const DIGITS: i32 = 10;
    const LOWEST: i32 = -14;
    if value == 0.0 {
        return value;
    }
    let step = 2f64.powi((value.abs().log2().floor() as i32).max(LOWEST) - DIGITS);
    (value / step).round_ties_even() * step
}

/// The end of a way from *from* that is at *passed* after *share* of it.
fn beyond<const N: usize>(from: [f64; N], passed: [f64; N], share: f64) -> [f64; N] {
    std::array::from_fn(|axis| (passed[axis] - (1.0 - share) * from[axis]) / share)
}

#[cfg(test)]
mod tests {
    use super::*;

    const STILL: Turn = [0.0, 0.0, 0.0, 1.0];

    fn key(turn: Turn, across: f64, time: f64) -> Key {
        Key { turn, place: [across, 0.0, 0.0], time }
    }

    fn track(keys: &[Key]) -> Track {
        Track { joint: "a".into(), keys: keys.to_vec() }
    }

    #[test]
    fn a_joint_is_on_the_way_from_key_to_key() {
        let side = 0.5f64.sqrt();
        let own = track(&[key(STILL, 0.0, 1.0), key([side, 0.0, 0.0, side], 2.0, 3.0)]);
        assert_eq!(own.at(0.0), Some((STILL, [0.0; 3])));
        assert_eq!(own.at(9.0).unwrap().1, [2.0, 0.0, 0.0]);
        let (turn, place) = own.at(2.0).unwrap();
        assert_eq!(place, [1.0, 0.0, 0.0]);
        assert!((turn[0] - (std::f64::consts::PI / 8.0).sin()).abs() < 1e-12);
        assert_eq!(track(&[]).at(0.0), None);
    }

    #[test]
    fn the_new_last_key_passes_the_old_one_in_time() {
        let keys = [key(STILL, 0.0, 0.0), key(STILL, 5.0, 0.05)];
        let own = track(&resampled(&keys, 50, 40));
        let times: Vec<f64> = own.keys.iter().map(|key| key.time).collect();
        assert_eq!(times, [0.0, 0.04, 0.08]);
        assert!((own.at(0.05).unwrap().1[0] - 5.0).abs() < 1e-2);
    }

    #[test]
    fn a_number_is_rounded_to_a_half_float() {
        assert_eq!(
            [1.0, 0.333_3, -5e-8, 0.0].map(as_half),
            [1.0, 0.333_251_953_125, -2f64.powi(-24), 0.0]
        );
    }

    #[test]
    fn broken_files_are_told() {
        assert!(Clip::read(b"", None).is_err());
        let mut data = vec![0; 200];
        data[..8].copy_from_slice(b"RDM\x01\x14\0\0\0");
        for at in 8..200 {
            data[at] = 0xff;
            assert!(Clip::read(&data, None).is_err());
        }
    }
}
