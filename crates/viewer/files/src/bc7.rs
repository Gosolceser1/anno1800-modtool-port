//! Unpacks BC7 pictures: blocks of 4 by 4 pixels in 16 bytes, as Direct3D defines the format.
//! app/rust_textures.py says when. Every step is on whole numbers, so any right decoder gives
//! the same bytes; tests/test_rust_textures.py compares this one with Pillow's.
use std::num::NonZero;
use std::thread;

const BLOCK: usize = 16; // bytes of a block, and its pixels
const SIDE: usize = 4;
const PIXEL: usize = 4; // bytes of red, green, blue, alpha
const SMALL: usize = 64; // rows of blocks that are not worth another thread

/// What the eight modes keep, by their number.
struct Mode {
    subsets: usize,
    partition: u32, // bits, as all below
    rotation: u32,
    selector: u32,
    colour: u32,
    alpha: u32,
    own: bool,    // each end has a last bit of its own
    shared: bool, // both ends of a subset share one
    index: u32,
    second: u32, // of the second set of indices, 0 without one
}

const fn mode(bits: [u32; 6], own: bool, shared: bool, index: u32, second: u32) -> Mode {
    let [subsets, partition, rotation, selector, colour, alpha] = bits;
    let subsets = subsets as usize;
    Mode { subsets, partition, rotation, selector, colour, alpha, own, shared, index, second }
}

const MODES: [Mode; 8] = [
    mode([3, 4, 0, 0, 4, 0], true, false, 3, 0),
    mode([2, 6, 0, 0, 6, 0], false, true, 3, 0),
    mode([3, 6, 0, 0, 5, 0], false, false, 2, 0),
    mode([2, 6, 0, 0, 7, 0], true, false, 2, 0),
    mode([1, 0, 2, 1, 5, 6], false, false, 2, 3),
    mode([1, 0, 2, 0, 7, 8], false, false, 2, 2),
    mode([1, 0, 0, 0, 7, 7], true, false, 4, 0),
    mode([2, 6, 0, 0, 5, 5], true, false, 2, 0),
];

/// Which of two subsets a pixel is of, one bit each.
pub(crate) const TWO: [u16; 64] = [
    0xcccc, 0x8888, 0xeeee, 0xecc8, 0xc880, 0xfeec, 0xfec8, 0xec80, 0xc800, 0xffec, 0xfe80, 0xe800,
    0xffe8, 0xff00, 0xfff0, 0xf000, 0xf710, 0x008e, 0x7100, 0x08ce, 0x008c, 0x7310, 0x3100, 0x8cce,
    0x088c, 0x3110, 0x6666, 0x366c, 0x17e8, 0x0ff0, 0x718e, 0x399c, 0xaaaa, 0xf0f0, 0x5a5a, 0x33cc,
    0x3c3c, 0x55aa, 0x9696, 0xa55a, 0x73ce, 0x13c8, 0x324c, 0x3bdc, 0x6996, 0xc33c, 0x9966, 0x0660,
    0x0272, 0x04e4, 0x4e40, 0x2720, 0xc936, 0x936c, 0x39c6, 0x639c, 0x9336, 0x9cc6, 0x817e, 0xe718,
    0xccf0, 0x0fcc, 0x7744, 0xee22,
];

/// Which of three, two bits each.
const THREE: [u32; 64] = [
    0xaa685050, 0x6a5a5040, 0x5a5a4200, 0x5450a0a8, 0xa5a50000, 0xa0a05050, 0x5555a0a0, 0x5a5a5050,
    0xaa550000, 0xaa555500, 0xaaaa5500, 0x90909090, 0x94949494, 0xa4a4a4a4, 0xa9a59450, 0x2a0a4250,
    0xa5945040, 0x0a425054, 0xa5a5a500, 0x55a0a0a0, 0xa8a85454, 0x6a6a4040, 0xa4a45000, 0x1a1a0500,
    0x0050a4a4, 0xaaa59090, 0x14696914, 0x69691400, 0xa08585a0, 0xaa821414, 0x50a4a450, 0x6a5a0200,
    0xa9a58000, 0x5090a0a8, 0xa8a09050, 0x24242424, 0x00aa5500, 0x24924924, 0x24499224, 0x50a50a50,
    0x500aa550, 0xaaaa4444, 0x66660000, 0xa5a0a5a0, 0x50a050a0, 0x69286928, 0x44aaaa44, 0x66666600,
    0xaa444444, 0x54a854a8, 0x95809580, 0x96969600, 0xa85454a8, 0x80959580, 0xaa141414, 0x96960000,
    0xaaaa1414, 0xa05050a0, 0xa0a5a5a0, 0x96000000, 0x40804080, 0xa9a8a9a8, 0xaaaaaa44, 0x2a4a5254,
];

/// The pixel of the second subset of two, and of the second and third of three, whose index
/// lacks its first bit, which is 0. Of the first subset it is always pixel 0.
pub(crate) const ANCHOR: [u8; 64] = [
    15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 2, 8, 2, 2, 8, 8, 15, 2, 8,
    2, 2, 8, 8, 2, 2, 15, 15, 6, 8, 2, 8, 15, 15, 2, 8, 2, 2, 2, 15, 15, 6, 6, 2, 6, 8, 15, 15, 2,
    2, 15, 15, 15, 15, 15, 2, 2, 15,
];
const ANCHOR_SECOND: [u8; 64] = [
    3, 3, 15, 15, 8, 3, 15, 15, 8, 8, 6, 6, 6, 5, 3, 3, 3, 3, 8, 15, 3, 3, 6, 10, 5, 8, 8, 6, 8, 5,
    15, 15, 8, 15, 3, 5, 6, 10, 8, 15, 15, 3, 15, 5, 15, 15, 15, 15, 3, 15, 5, 5, 5, 8, 5, 10, 5,
    10, 8, 13, 15, 12, 3, 3,
];
const ANCHOR_THIRD: [u8; 64] = [
    15, 8, 8, 3, 15, 15, 3, 8, 15, 15, 15, 15, 15, 15, 15, 8, 15, 8, 15, 3, 15, 8, 15, 8, 3, 15, 6,
    10, 15, 15, 10, 8, 15, 3, 15, 10, 10, 8, 9, 10, 6, 15, 8, 15, 3, 6, 6, 8, 15, 3, 15, 15, 15,
    15, 15, 15, 15, 15, 15, 15, 3, 15, 15, 8,
];

/// How much of the second end an index means, of 64.
pub(crate) const WEIGHTS: [&[u16]; 5] = [
    &[],
    &[],
    &[0, 21, 43, 64],
    &[0, 9, 18, 27, 37, 46, 55, 64],
    &[0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64],
];

struct Bits<T>(T);

impl Bits<u128> {
    fn take(&mut self, count: u32) -> u32 {
        let value = self.0 as u32 & ((1 << count) - 1);
        self.0 >>= count;
        value
    }
}

impl Bits<u64> {
    fn take(&mut self, count: u32) -> u32 {
        let value = self.0 as u32 & ((1 << count) - 1);
        self.0 >>= count;
        value
    }
}

/// A number of *bits* bits stretched to 8: its first bits again behind the last.
fn stretched(value: u32, bits: u32) -> u16 {
    let value = value << (8 - bits);
    (value | value >> bits) as u16
}

fn between(first: u16, last: u16, weight: u16) -> u8 {
    ((first * (64 - weight) + last * weight + 32) >> 6) as u8
}

type Pixels = [[u8; PIXEL]; BLOCK]; // row after row

fn block(block: &[u8; BLOCK]) -> Pixels {
    match block[0].trailing_zeros() {
        0 => of_mode::<0>(block),
        1 => of_mode::<1>(block),
        2 => of_mode::<2>(block),
        3 => of_mode::<3>(block),
        4 => of_mode::<4>(block),
        5 => of_mode::<5>(block),
        6 => of_mode::<6>(block),
        7 => of_mode::<7>(block),
        // No such mode: black as Pillow gives it; a card gives nothing at all, alpha 0 too.
        _ => [[0, 0, 0, 255]; BLOCK],
    }
}

/// The pixels of a *block* of mode *NUMBER*, for each of which the compiler makes code.
fn of_mode<const NUMBER: usize>(block: &[u8; BLOCK]) -> Pixels {
    let mode = const { &MODES[NUMBER] };
    let mut bits = Bits(u128::from_le_bytes(*block) >> (NUMBER + 1));
    let partition = bits.take(mode.partition) as usize;
    let rotation = bits.take(mode.rotation) as usize;
    let is_swapped = bits.take(mode.selector) == 1;
    // The ends of the subsets, first and last in turn.
    let mut ends = [[0_u32; PIXEL]; 6];
    let ends = &mut ends[..2 * mode.subsets];
    for channel in 0..PIXEL {
        let size = if channel == 3 { mode.alpha } else { mode.colour };
        for end in ends.iter_mut() {
            end[channel] = bits.take(size);
        }
    }
    let more = u32::from(mode.own || mode.shared);
    if more == 1 {
        let mut last = 0;
        for (at, end) in ends.iter_mut().enumerate() {
            if mode.own || at % 2 == 0 {
                last = bits.take(1);
            }
            *end = end.map(|value| value << 1 | last);
        }
    }
    let mut full = [[255_u16; PIXEL]; 6];
    for (full, end) in full.iter_mut().zip(ends) {
        for channel in 0..3 {
            full[channel] = stretched(end[channel], mode.colour + more);
        }
        if mode.alpha > 0 {
            full[3] = stretched(end[3], mode.alpha + more);
        }
    }
    let subset = |pixel: usize| match mode.subsets {
        1 => 0,
        2 => usize::from(TWO[partition] >> pixel & 1),
        _ => (THREE[partition] >> (2 * pixel) & 3) as usize,
    };
    let is_anchor = |pixel: usize| {
        pixel == 0
            || match mode.subsets {
                1 => false,
                2 => pixel == usize::from(ANCHOR[partition]),
                _ => {
                    pixel == usize::from(ANCHOR_SECOND[partition])
                        || pixel == usize::from(ANCHOR_THIRD[partition])
                }
            }
    };
    // A set of indices has 63 bits at most; the second one stands behind the first.
    let behind = Bits((bits.0 >> (mode.index * BLOCK as u32 - mode.subsets as u32)) as u64);
    let mut bits = Bits(bits.0 as u64);
    let mut first = [0_usize; BLOCK];
    for (pixel, index) in first.iter_mut().enumerate() {
        *index = bits.take(mode.index - u32::from(is_anchor(pixel))) as usize;
    }
    let mut second = first;
    let mut sizes = (mode.index as usize, mode.index as usize);
    if mode.second > 0 {
        let mut bits = behind;
        for (pixel, index) in second.iter_mut().enumerate() {
            *index = bits.take(mode.second - u32::from(pixel == 0)) as usize;
        }
        sizes.1 = mode.second as usize;
        if is_swapped {
            (first, second, sizes) = (second, first, (sizes.1, sizes.0));
        }
    }
    let (colours, alphas) = (WEIGHTS[sizes.0], WEIGHTS[sizes.1]);
    let mut pixels = [[0; PIXEL]; BLOCK];
    for (at, pixel) in pixels.iter_mut().enumerate() {
        let (low, high) = (&full[2 * subset(at)], &full[2 * subset(at) + 1]);
        for channel in 0..3 {
            pixel[channel] = between(low[channel], high[channel], colours[first[at]]);
        }
        pixel[3] = between(low[3], high[3], alphas[second[at]]);
        if rotation > 0 {
            pixel.swap(rotation - 1, 3);
        }
    }
    pixels
}

/// Unpack *blocks* to a picture *width* pixels wide, red, green, blue, alpha, that just fills
/// *pixels*. None: there are not enough blocks, or it is no whole picture.
pub fn unpack(blocks: &[u8], width: usize, pixels: &mut [u8]) -> Option<()> {
    let line = width.checked_mul(PIXEL).filter(|&line| line > 0)?;
    if pixels.is_empty() || !pixels.len().is_multiple_of(line) {
        return None;
    }
    let stride = width.div_ceil(SIDE) * BLOCK;
    let rows = (pixels.len() / line).div_ceil(SIDE);
    let blocks = blocks.get(..rows.checked_mul(stride)?)?;
    let cores = thread::available_parallelism().map_or(1, NonZero::get);
    let share = rows.div_ceil(cores.min(rows.div_ceil(SMALL)));
    let part = |blocks: &[u8], pixels: &mut [u8]| {
        for (blocks, lines) in blocks.chunks(stride).zip(pixels.chunks_mut(line * SIDE)) {
            for (at, one) in blocks.as_chunks::<BLOCK>().0.iter().enumerate() {
                let found = block(one);
                let start = at * SIDE * PIXEL;
                for (from, to) in found.chunks(SIDE).zip(lines.chunks_mut(line)) {
                    // The last block of a row can stand over the edge.
                    let to = &mut to[start..line.min(start + SIDE * PIXEL)];
                    to.copy_from_slice(&from.as_flattened()[..to.len()]);
                }
            }
        }
    };
    thread::scope(|scope| {
        let mut parts = blocks.chunks(share * stride).zip(pixels.chunks_mut(share * line * SIDE));
        let own = parts.next();
        for (blocks, pixels) in parts {
            scope.spawn(move || part(blocks, pixels));
        }
        if let Some((blocks, pixels)) = own {
            part(blocks, pixels);
        }
    });
    Some(())
}

#[cfg(test)]
mod tests {
    use super::unpack;

    #[test]
    fn one_colour_and_an_edge() {
        // Mode 6, both ends 127 with the last bit 1: white everywhere.
        let one = (0x40_u128 | ((1 << 56) - 1) << 7 | 0b11 << 63).to_le_bytes();
        let blocks = [one, one].concat();
        let mut pixels = vec![0; 5 * 3 * 4];
        assert_eq!(unpack(&blocks, 5, &mut pixels), Some(()));
        assert!(pixels.iter().all(|&value| value == 255));
        // Blocks of the mode there is not.
        assert_eq!(unpack(&[0; 32], 5, &mut pixels), Some(()));
        assert!(pixels.chunks(4).all(|pixel| pixel == [0, 0, 0, 255]));
        assert_eq!(unpack(&one, 5, &mut pixels), None); // half of it is missing
        assert_eq!(unpack(&blocks, 0, &mut pixels), None);
        assert_eq!(unpack(&blocks, 7, &mut pixels), None);
    }
}
