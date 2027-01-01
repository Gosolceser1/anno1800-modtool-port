//! The random numbers behind the people of both games.
//!
//! The twin of app/feedback_random.py and of feedback_random_1800.py and _117.py, which name the code of the games.
//! Each game has one Mersenne Twister, begun from the clock, from which every object draws in turn: its people differ
//! each time a game starts.
use std::cell::{Cell, RefCell};

use super::numbers::{Chance, Events, Numbers};

const SIZE: usize = 624;
const MIDDLE: usize = 397;

/// The Mersenne Twister MT19937.
#[derive(Clone)]
pub(super) struct Twister {
    words: [u32; SIZE],
    at: usize,
}

impl Twister {
    /// None: the loop in the exe that fills it is for another generator.
    pub fn new(seed: u32, numbers: &Numbers) -> Option<Self> {
        let mut words = [seed; SIZE];
        for index in 1..SIZE {
            let last = words[index - 1];
            let mixed = (last >> numbers.seed_shift ^ last).wrapping_mul(numbers.seed_factor);
            words[index] = mixed.wrapping_add(index as u32);
        }
        (numbers.seed_words == SIZE as i64).then_some(Self { words, at: SIZE })
    }

    pub fn next(&mut self) -> u32 {
        if self.at == SIZE {
            for index in 0..SIZE {
                let joined =
                    self.words[index] & 0x8000_0000 | self.words[(index + 1) % SIZE] & 0x7fff_ffff;
                let twist = if joined & 1 == 1 { 0x9908_b0df } else { 0 };
                self.words[index] = self.words[(index + MIDDLE) % SIZE] ^ joined >> 1 ^ twist;
            }
            self.at = 0;
        }
        let mut word = self.words[self.at];
        self.at += 1;
        word ^= word >> 11;
        word ^= word << 7 & 0x9d2c_5680;
        word ^= word << 15 & 0xefc6_0000;
        word ^ word >> 18
    }
}

pub(super) struct Dice<'a> {
    source: RefCell<&'a mut Twister>,
    chance: &'a Chance,
    /// How often chance decided something.
    pub count: Cell<usize>,
}

impl<'a> Dice<'a> {
    pub fn new(source: &'a mut Twister, numbers: &'a Numbers) -> Self {
        Self { source: RefCell::new(source), chance: &numbers.chance, count: Cell::new(0) }
    }

    fn next(&self) -> u64 {
        u64::from(self.source.borrow_mut().next())
    }

    /// A whole number from 0 on, below *limit*.
    pub fn below(&self, limit: usize) -> usize {
        self.count.set(self.count.get() + usize::from(limit > 1));
        let limit = limit as u64;
        if limit == 0 {
            return 0;
        }
        match self.chance {
            // 0x140cdaa00: one possible outcome costs no draw; what falls in the last, incomplete round is drawn again.
            Chance::Anno1800 { .. } if limit == 1 => 0,
            Chance::Anno1800 { .. } => loop {
                let drawn = self.next();
                if drawn / limit < (1 << 32) / limit {
                    return (drawn % limit) as usize;
                }
            },
            // 0x142262150
            Chance::Anno117 { .. } => loop {
                let product = self.next() * limit;
                if product & 0xffff_ffff >= (1 << 32) % limit {
                    return (product >> 32) as usize;
                }
            },
        }
    }

    /// A whole number from *low* to *high*; without a draw where there is only one.
    pub fn between(&self, low: i64, high: i64) -> i64 {
        if high > low { low + self.below((high - low + 1) as usize) as i64 } else { low }
    }

    /// A part of one.
    pub fn share(&self) -> f64 {
        self.count.set(self.count.get() + 1);
        match self.chance {
            // 0x141e20bb0
            Chance::Anno1800 { range, bits } => {
                let (mut total, mut scale) = (0.0, 1.0);
                for _ in 0..(bits / range.log2()).ceil().max(1.0) as usize {
                    total += f64::from(self.next() as f32) * scale;
                    scale *= range;
                }
                single(total / scale)
            }
            // 0x144568370
            Chance::Anno117 { shift, step, .. } => (self.next() >> shift) as f64 * step,
        }
    }

    /// Which of *weights* (0x143d6a8b0 of Anno 117); None when they add up to nothing.
    pub fn weighted(&self, weights: &[f64]) -> Option<usize> {
        let Chance::Anno117 { events, .. } = self.chance else { return None };
        let mut chooser = Chooser::new(self.below(events.seeds as usize) as u32, events);
        let total: f64 = weights.iter().sum();
        if total <= 0.0 {
            return None;
        }
        let share =
            ((u64::from(chooser.next()) * events.weight_steps) >> 32) as f64 / events.weight_top;
        let (mut reached, wanted) = (0.0, single(share * total));
        weights.iter().position(|weight| {
            reached += weight;
            reached >= wanted
        })
    }
}

/// As the games keep it.
fn single(value: f64) -> f64 {
    f64::from(value as f32)
}

/// The small generator behind one choice (0x1482d9ed0, 0x1482e3ef0): two entries of a ring are turned and added.
struct Chooser<'a> {
    ring: Vec<u32>,
    at: usize,
    other: usize,
    events: &'a Events,
}

impl<'a> Chooser<'a> {
    fn new(seed: u32, events: &'a Events) -> Self {
        let step =
            |seed: &u32| Some(events.ring_add.wrapping_sub(seed.wrapping_mul(events.ring_factor)));
        let ring = std::iter::successors(step(&seed), step).take(events.ring_last + 1).collect();
        let mut own = Self { ring, at: events.ring_at, other: events.ring_other, events };
        for _ in 0..events.ring_warmup {
            own.next();
        }
        own
    }

    fn next(&mut self) -> u32 {
        let before = |at: usize| at.checked_sub(1).unwrap_or(self.events.ring_last);
        (self.at, self.other) = (before(self.at), before(self.other));
        let other = self.ring[self.other].rotate_left(self.events.ring_turn_other);
        let value = other.wrapping_add(self.ring[self.at].rotate_left(self.events.ring_turn));
        self.ring[self.at] = value;
        value
    }
}
