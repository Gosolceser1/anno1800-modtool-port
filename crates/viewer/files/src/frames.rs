//! The frames of clips and the joints of skeletons as Anno 117 gives them to the graphics card (`animation.fx`).
//!
//! One frame of one joint is 16 bytes: 0x144dd3fb0 packs it, `CompressedKey` and `CompressedBone` of the shader name the
//! parts. All frames of a joint stand one behind the other (0x142527db9).
use std::collections::HashMap;
use std::sync::Arc;

use crate::clip::{Clip, Key, Turn, unit};

/// Two words for the turn, one for x and y, and one for z with, for a joint, how far back its parent is.
pub type Packed = [u32; 4];

const HALF: f64 = 524_287.0; // 0x1463246e4: half of what 20 bits hold
const SECOND: f64 = 1000.0;

/// Where the frames of a clip are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub first: u32,
    /// Of each track.
    pub frames: u32,
    /// Milliseconds.
    pub step: f64,
}

/// The frames of all clips.
#[derive(Default)]
pub struct Frames {
    pub keys: Vec<Packed>,
    /// By the address of the clip; the clip stays as long as this, so no other one gets it.
    known: HashMap<usize, (Arc<Clip>, Place)>,
}

impl Frames {
    pub fn add(&mut self, clip: &Arc<Clip>) {
        let at = Arc::as_ptr(clip) as usize;
        if self.known.contains_key(&at) {
            return;
        }
        let frames = clip.tracks.iter().map(|own| own.keys.len()).max().unwrap_or(0);
        let longest = clip.tracks.iter().find(|own| own.keys.len() == frames && frames > 1);
        let step = longest.map_or(0.0, |own| (own.keys[1].time - own.keys[0].time) * SECOND);
        let first = self.keys.len() as u32;
        for track in &clip.tracks {
            let still = Key { turn: [0.0, 0.0, 0.0, 1.0], place: [0.0; 3], time: 0.0 };
            let last = track.keys.last().unwrap_or(&still);
            let own = track.keys.iter().chain(std::iter::repeat(last)).take(frames);
            self.keys.extend(own.map(|own| packed(own.turn, own.place)));
        }
        self.known.insert(at, (clip.clone(), Place { first, frames: frames as u32, step }));
    }

    pub fn of(&self, clip: &Clip) -> Option<Place> {
        self.known.get(&(std::ptr::from_ref(clip) as usize)).map(|own| own.1)
    }
}

impl Place {
    /// How many frames into the clip that is; after its end it stays there.
    pub fn at(&self, seconds: f64, clip: &Clip) -> f32 {
        if self.step <= 0.0 {
            return 0.0;
        }
        let now = seconds.clamp(0.0, clip.seconds()) * SECOND / self.step;
        now.min(f64::from(self.frames.saturating_sub(1))) as f32
    }
}

/// 0x144dd3fb0: the three smaller parts of the turn in 20 bits each, which one is left out, and its sign.
pub fn packed(turn: Turn, place: [f64; 3]) -> Packed {
    let turn = unit(turn);
    // The first of two that are alike (seta, cmova).
    let largest =
        (1..4).fold(0, |most, at| if turn[at].abs() > turn[most].abs() { at } else { most });
    let mut bits = 0u64;
    for (at, part) in turn.iter().enumerate() {
        if at != largest {
            bits = bits << 20 | (part * (HALF / 0.5f64.sqrt()) + HALF) as u64;
        }
    }
    bits = bits << 4 | largest as u64 | if turn[largest] < 0.0 { 4 } else { 0 };
    let [x, y, z] = place.map(|own| u32::from(half(own)));
    [bits as u32, (bits >> 32) as u32, x << 16 | y, z]
}

/// The half float next to it, the even one of two (vcvtps2ph with 0).
fn half(value: f64) -> u16 {
    let sign = if value.is_sign_negative() { 0x8000 } else { 0 };
    let value = value.abs();
    if value == 0.0 {
        return sign;
    }
    let power = (value.log2().floor() as i32).clamp(-14, 16);
    if power > 15 {
        return sign | 0x7c00;
    }
    // Too many digits go over into the next power by themselves.
    let digits = (value / 2f64.powi(power - 10)).round_ties_even() as u16;
    sign | if digits < 1024 { digits } else { ((power + 14) as u16 * 1024) + digits }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// UncompressQuaternion64 of functions.fxh.
    fn opened([low, high, ..]: Packed) -> Turn {
        let stored = [high >> 12 & 0xf_ffff, low >> 24 | high << 8 & 0xf_ff00, low >> 4 & 0xf_ffff];
        let stored = stored.map(|own| (f64::from(own) - HALF) * 0.5f64.sqrt() / HALF);
        let rest = (1.0 - stored.iter().map(|own| own * own).sum::<f64>()).sqrt();
        let mut found = stored.to_vec();
        found.insert((low & 3) as usize, if low & 4 != 0 { -rest } else { rest });
        found.try_into().unwrap()
    }

    #[test]
    fn a_turn_comes_back_out_of_twenty_bits() {
        for own in [[0.1, -0.2, 0.3, 0.9], [-0.9, 0.1, 0.2, 0.3], [0.0, 0.0, 0.0, -1.0], [0.5; 4]] {
            let (own, found) = (unit(own), opened(packed(own, [0.0; 3])));
            assert!(own.iter().zip(found).all(|(a, b)| (a - b).abs() < 5e-6), "{own:?} {found:?}");
        }
    }

    #[test]
    fn halves_are_those_of_the_format() {
        let all = [0.0, 1.0, -2.0, 0.5, 65504.0, 5.960_464_5e-8, 1.0 + 1.0 / 2048.0, 2047.9, 1e9];
        let found = [0, 0x3c00, 0xc000, 0x3800, 0x7bff, 1, 0x3c00, 0x6800, 0x7c00];
        assert_eq!(all.map(half), found);
    }
}
