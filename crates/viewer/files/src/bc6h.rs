//! Unpacks BC6H pictures: blocks of 4 by 4 pixels in 16 bytes, each three halves of 16 bits, as Direct3D defines the
//! format. The waves of both games are kept so. The tables of the two subsets are those of BC7.
use crate::bc7::{ANCHOR, TWO, WEIGHTS};

const BLOCK: usize = 16; // bytes of a block, and its pixels
const SIDE: usize = 4;

/// Where the bits of a block go behind its mode, in their order: a colour, which of the four ends w, x, y and z, and its
/// bits from the first to the last. *base*: the bits of w; *steps*: of the others in each colour. *is_step*: these are
/// added to w.
struct Mode {
    number: u32,
    base: u32,
    steps: [u32; 3],
    is_step: bool,
    bits: &'static str,
}

const fn mode(number: u32, base: u32, steps: [u32; 3], is_step: bool, bits: &'static str) -> Mode {
    Mode { number, base, steps, is_step, bits }
}

const MODES: [Mode; 14] = [
    mode(
        0,
        10,
        [5, 5, 5],
        true,
        "gy4 by4 bz4 rw0-9 gw0-9 bw0-9 rx0-4 gz4 gy0-3 gx0-4 bz0 gz0-3 bx0-4 bz1 by0-3 \
        ry0-4 bz2 rz0-4 bz3",
    ),
    mode(
        1,
        7,
        [6, 6, 6],
        true,
        "gy5 gz4 gz5 rw0-6 bz0 bz1 by4 gw0-6 by5 bz2 gy4 bw0-6 bz3 bz5 bz4 rx0-5 gy0-3 gx0-5 \
        gz0-3 bx0-5 by0-3 ry0-5 rz0-5",
    ),
    mode(
        2,
        11,
        [5, 4, 4],
        true,
        "rw0-9 gw0-9 bw0-9 rx0-4 rw10 gy0-3 gx0-3 gw10 bz0 gz0-3 bx0-3 bw10 bz1 by0-3 ry0-4 \
        bz2 rz0-4 bz3",
    ),
    mode(
        6,
        11,
        [4, 5, 4],
        true,
        "rw0-9 gw0-9 bw0-9 rx0-3 rw10 gz4 gy0-3 gx0-4 gw10 gz0-3 bx0-3 bw10 bz1 by0-3 ry0-3 \
        bz0 bz2 rz0-3 gy4 bz3",
    ),
    mode(
        10,
        11,
        [4, 4, 5],
        true,
        "rw0-9 gw0-9 bw0-9 rx0-3 rw10 by4 gy0-3 gx0-3 gw10 bz0 gz0-3 bx0-4 bw10 by0-3 \
        ry0-3 bz1 bz2 rz0-3 bz4 bz3",
    ),
    mode(
        14,
        9,
        [5, 5, 5],
        true,
        "rw0-8 by4 gw0-8 gy4 bw0-8 bz4 rx0-4 gz4 gy0-3 gx0-4 bz0 gz0-3 bx0-4 bz1 by0-3 \
        ry0-4 bz2 rz0-4 bz3",
    ),
    mode(
        18,
        8,
        [6, 5, 5],
        true,
        "rw0-7 gz4 by4 gw0-7 bz2 gy4 bw0-7 bz3 bz4 rx0-5 gy0-3 gx0-4 bz0 gz0-3 bx0-4 bz1 \
        by0-3 ry0-5 rz0-5",
    ),
    mode(
        22,
        8,
        [5, 6, 5],
        true,
        "rw0-7 bz0 by4 gw0-7 gy5 gy4 bw0-7 gz5 bz4 rx0-4 gz4 gy0-3 gx0-5 gz0-3 bx0-4 bz1 \
        by0-3 ry0-4 bz2 rz0-4 bz3",
    ),
    mode(
        26,
        8,
        [5, 5, 6],
        true,
        "rw0-7 bz1 by4 gw0-7 by5 gy4 bw0-7 bz5 bz4 rx0-4 gz4 gy0-3 gx0-4 bz0 gz0-3 bx0-5 \
        by0-3 ry0-4 bz2 rz0-4 bz3",
    ),
    mode(
        30,
        6,
        [6, 6, 6],
        false,
        "rw0-5 gz4 bz0 bz1 by4 gw0-5 gy5 by5 bz2 gy4 bw0-5 gz5 bz3 bz5 bz4 rx0-5 gy0-3 \
        gx0-5 gz0-3 bx0-5 by0-3 ry0-5 rz0-5",
    ),
    // One pair of ends only.
    mode(3, 10, [10, 10, 10], false, "rw0-9 gw0-9 bw0-9 rx0-9 gx0-9 bx0-9"),
    mode(7, 11, [9, 9, 9], true, "rw0-9 gw0-9 bw0-9 rx0-8 rw10 gx0-8 gw10 bx0-8 bw10"),
    mode(11, 12, [8, 8, 8], true, "rw0-9 gw0-9 bw0-9 rx0-7 rw11-10 gx0-7 gw11-10 bx0-7 bw11-10"),
    mode(15, 16, [4, 4, 4], true, "rw0-9 gw0-9 bw0-9 rx0-3 rw15-10 gx0-3 gw15-10 bx0-3 bw15-10"),
];

/// Where each bit goes.
fn places(bits: &str) -> Vec<Place> {
    let one = |own: &str| {
        let (names, own) = own.split_at(2);
        let at = |all: &str, at: usize| all.find(&names[at..=at]).unwrap_or(0);
        let (color, end) = (at("rgb", 0), at("wxyz", 1));
        let number = |own: &str| own.parse::<u32>().unwrap_or(0);
        let (first, last) = own.split_once('-').unwrap_or((own, own));
        let (first, last) = (number(first), number(last));
        let many = first.abs_diff(last);
        (0..=many)
            .map(move |step| (end, color, if last < first { first - step } else { first + step }))
    };
    bits.split_whitespace().flat_map(one).collect()
}

/// A number of *bits* bits whose first one is its sign.
fn signed(own: i32, bits: u32) -> i32 {
    own << (32 - bits) >> (32 - bits)
}

/// An end, stretched to 16 bits.
fn stretched(own: i32, bits: u32, is_signed: bool) -> i32 {
    if !is_signed {
        return match own {
            _ if bits >= 15 => own,
            0 => 0,
            own if own == (1 << bits) - 1 => 0xFFFF,
            own => ((own << 16) + 0x8000) >> bits,
        };
    }
    if bits >= 16 {
        return own;
    }
    let size = match own.abs() {
        0 => 0,
        size if size >= (1 << (bits - 1)) - 1 => 0x7FFF,
        size => ((size << 15) + 0x4000) >> (bits - 1),
    };
    if own < 0 { -size } else { size }
}

/// The bits of a half: a stretched number between two ends is a little too large for one.
fn half(own: i32, is_signed: bool) -> u16 {
    match is_signed {
        false => ((own * 31) >> 6) as u16,
        true if own < 0 => 0x8000 | ((-own * 31) >> 5) as u16,
        true => ((own * 31) >> 5) as u16,
    }
}

/// Where a bit goes: the end, the colour and the bit.
type Place = (usize, usize, u32);

struct Unpacker {
    modes: Vec<(&'static Mode, Vec<Place>)>,
    is_signed: bool,
}

impl Unpacker {
    fn new(is_signed: bool) -> Self {
        Self { modes: MODES.iter().map(|own| (own, places(own.bits))).collect(), is_signed }
    }

    /// Row after row; black for the modes that Direct3D keeps for later.
    fn block(&self, block: [u8; BLOCK]) -> [[u16; 3]; BLOCK] {
        let mut rest = u128::from_le_bytes(block);
        let mut take = |count: u32| {
            let own = rest as u32 & ((1 << count) - 1);
            rest >>= count;
            own
        };
        let mut number = take(2);
        if number > 1 {
            number |= take(3) << 2;
        }
        let Some((mode, places)) = self.modes.iter().find(|own| own.0.number == number) else {
            return [[0; 3]; BLOCK];
        };
        let mut ends = [[0_i32; 3]; 4];
        for &(end, color, bit) in places {
            ends[end][color] |= (take(1) as i32) << bit;
        }
        let is_one = number & 3 == 3;
        for color in 0..3 {
            let (base, step) = (mode.base, mode.steps[color]);
            if self.is_signed {
                ends[0][color] = signed(ends[0][color], base);
            }
            let first = ends[0][color];
            for end in &mut ends[1..] {
                let own = &mut end[color];
                if self.is_signed || mode.is_step {
                    *own = signed(*own, step);
                }
                if mode.is_step {
                    *own = (first + *own) & ((1 << base) - 1);
                    if self.is_signed {
                        *own = signed(*own, base);
                    }
                }
            }
        }
        let ends = ends.map(|own| {
            std::array::from_fn::<_, 3, _>(|at| stretched(own[at], mode.base, self.is_signed))
        });
        let shape = if is_one { 0 } else { take(5) as usize };
        let bits: u32 = if is_one { 4 } else { 3 };
        std::array::from_fn(|at| {
            let second = !is_one && TWO[shape] >> at & 1 == 1;
            let is_short = at == 0 || second && at == usize::from(ANCHOR[shape]);
            let weight = WEIGHTS[bits as usize][take(bits - u32::from(is_short)) as usize];
            let weight = i32::from(weight);
            let pair = if second { 2 } else { 0 };
            std::array::from_fn(|color| {
                let (first, last) = (ends[pair][color], ends[pair + 1][color]);
                half((first * (64 - weight) + last * weight + 32) >> 6, self.is_signed)
            })
        })
    }
}

/// The halves of red, green and blue of each pixel, row after row. None: there are not enough *blocks*.
pub fn unpack(blocks: &[u8], across: usize, down: usize, is_signed: bool) -> Option<Vec<[u16; 3]>> {
    let (wide, high) = (across.div_ceil(SIDE), down.div_ceil(SIDE));
    let blocks = blocks.get(..wide.checked_mul(high)?.checked_mul(BLOCK)?)?;
    let unpacker = Unpacker::new(is_signed);
    let mut found = vec![[0; 3]; across.checked_mul(down)?];
    for (number, block) in blocks.as_chunks::<BLOCK>().0.iter().enumerate() {
        let (left, top) = (number % wide * SIDE, number / wide * SIDE);
        for (at, pixel) in unpacker.block(*block).into_iter().enumerate() {
            let (x, y) = (left + at % SIDE, top + at / SIDE);
            if x < across && y < down {
                found[y * across + x] = pixel;
            }
        }
    }
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_mode_fills_its_block() {
        for own in &MODES {
            let places = places(own.bits);
            let is_one = own.number & 3 == 3;
            let head = if own.number < 2 { 2 } else { 5 };
            assert_eq!(places.len(), if is_one { 65 } else { 82 - 5 } - head, "{}", own.number);
            let mut sorted = places.clone();
            sorted.sort_unstable();
            sorted.dedup();
            assert_eq!(sorted.len(), places.len(), "a bit twice in {}", own.number);
            for (end, color, bit) in places {
                assert!(bit < if end == 0 { own.base } else { own.steps[color] });
            }
        }
    }

    #[test]
    fn one_colour_in_a_block() {
        // Mode 3: both ends are red 512 of 1023, all indices 0.
        let own = 3_u128 | 512 << 5 | 512 << 35;
        let found = unpack(&own.to_le_bytes(), 3, 2, false).unwrap();
        // ((512 << 16) + 0x8000) >> 10 = 32800, and 31 of 64 of it.
        assert_eq!(found, [[15887, 0, 0]; 6]);
        assert!(unpack(&[0; 15], 4, 4, false).is_none());
        assert_eq!(unpack(&[0xFF; 16], 1, 1, true).unwrap().len(), 1);
    }
}
