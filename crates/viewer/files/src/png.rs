//! Pictures to PNG files, on all cores.
//!
//! A PNG is one stream of packed bytes, but its pieces need not know each other: each part of
//! the picture's lines becomes a block of its own that ends on a whole byte, in an IDAT chunk of
//! its own with its own checksum. Only the sum over the whole stream is put together at the end.
use std::{array, num::NonZero, thread};

/// So many bytes of the picture go into one part, at least one line.
const PART: usize = 1 << 17;
const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
/// The head of the packed stream: a window of 32 KB, quickly packed.
const STREAM: [u8; 2] = [0x78, 0x01];
const FILTERS: u8 = 5;

/// The largest prime below 2^16 (RFC 1950).
const PRIME: u32 = 65521;
/// So many bytes can be summed before a sum has to be cut.
const SUMMED: usize = 5552;

const SHORTEST: usize = 4;
const LONGEST: usize = 258;
const WINDOW: usize = 1 << 15;
const PLACES: u32 = 14;
/// A stored block holds no more.
const STORED: usize = 65535;
const END: usize = 256;
const LONGEST_CODE: usize = 15;
/// The lengths of the codes that tell the lengths have three bits.
const LONGEST_TOLD: usize = 7;
/// The order in which those are written (RFC 1951, 3.2.7).
const TOLD: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

/// *pixels*, *width* wide with *channels* bytes each (grey; red, green, blue; and alpha), as a
/// PNG file. None: it is no whole picture.
pub fn packed(pixels: &[u8], width: usize, channels: usize) -> Option<Vec<u8>> {
    let kind = match channels {
        1 => 0,
        3 => 2,
        4 => 6,
        _ => return None,
    };
    let line = width.checked_mul(channels).filter(|&line| line > 0)?;
    if pixels.is_empty() || !pixels.len().is_multiple_of(line) {
        return None;
    }
    let height = pixels.len() / line;
    let mut head = Vec::with_capacity(13);
    head.extend(u32::try_from(width).ok()?.to_be_bytes());
    head.extend(u32::try_from(height).ok()?.to_be_bytes());
    head.extend([8, kind, 0, 0, 0]);

    let lines = PART.div_ceil(line);
    let count = height.div_ceil(lines);
    let mut parts: Vec<Option<Part>> = (0..count).map(|_| None).collect();
    let cores = thread::available_parallelism().map_or(1, NonZero::get);
    let share = count.div_ceil(cores);
    let work = |first: usize, parts: &mut [Option<Part>]| {
        for (at, part) in parts.iter_mut().enumerate() {
            let start = (first + at) * lines;
            let end = height.min(start + lines);
            *part = Some(Part::of(pixels, line, channels, start..end));
        }
    };
    thread::scope(|scope| {
        let mut shares = parts.chunks_mut(share).enumerate();
        let own = shares.next();
        for (at, parts) in shares {
            scope.spawn(move || work(at * share, parts));
        }
        if let Some((_, parts)) = own {
            work(0, parts);
        }
    });

    let parts: Vec<Part> = parts.into_iter().flatten().collect();
    let size: usize = parts.iter().map(|part| part.chunk.len()).sum();
    let mut file = Vec::with_capacity(size + 100);
    file.extend(SIGNATURE);
    file.extend(chunk(*b"IHDR", &head));
    file.extend(chunk(*b"IDAT", &STREAM));
    let mut sum = Sum::default();
    for part in &parts {
        file.extend(&part.chunk);
        sum = sum.then(part.sum, part.length);
    }
    // An empty last block of the fixed codes ends the stream, then comes the sum.
    let mut end = vec![0b011, 0];
    end.extend((sum.high << 16 | sum.low).to_be_bytes());
    file.extend(chunk(*b"IDAT", &end));
    file.extend(chunk(*b"IEND", &[]));
    Some(file)
}

/// Some lines of the picture as a finished chunk.
struct Part {
    chunk: Vec<u8>,
    sum: Sum,
    length: usize,
}

impl Part {
    fn of(pixels: &[u8], line: usize, channels: usize, lines: std::ops::Range<usize>) -> Part {
        let mut bytes = Vec::with_capacity(lines.len() * (line + 1));
        let nothing = vec![0; line];
        let mut tried = vec![0; line];
        let mut best = vec![0; line];
        for at in lines {
            let own = &pixels[at * line..][..line];
            let above = if at == 0 { &nothing[..] } else { &pixels[(at - 1) * line..][..line] };
            let mut least = u64::MAX;
            let mut chosen = 0;
            for filter in 0..FILTERS {
                filtered(filter, own, above, channels, &mut tried);
                let cost =
                    tried.iter().map(|&byte| u64::from(byte.cast_signed().unsigned_abs())).sum();
                if cost < least {
                    (least, chosen) = (cost, filter);
                    std::mem::swap(&mut tried, &mut best);
                }
            }
            bytes.push(chosen);
            bytes.extend(&best);
        }
        Part {
            sum: Sum::of(&bytes),
            length: bytes.len(),
            chunk: chunk(*b"IDAT", &deflated(&bytes)),
        }
    }
}

/// One line as its difference from what a reader has already (PNG specification, 9.2).
fn filtered(filter: u8, own: &[u8], above: &[u8], channels: usize, out: &mut [u8]) {
    let (first, rest) = out.split_at_mut(channels);
    // The first pixel has none to its left.
    for (at, out) in first.iter_mut().enumerate() {
        *out = own[at].wrapping_sub(match filter {
            2 | 4 => above[at],
            3 => above[at] / 2,
            _ => 0,
        });
    }
    let now = &own[channels..];
    let left = &own[..now.len()];
    let up = &above[channels..];
    let corner = &above[..now.len()];
    let all = rest.iter_mut().zip(now).zip(left).zip(up).zip(corner);
    match filter {
        0 => rest.copy_from_slice(now),
        1 => all.for_each(|((((out, now), left), _), _)| *out = now.wrapping_sub(*left)),
        2 => all.for_each(|((((out, now), _), up), _)| *out = now.wrapping_sub(*up)),
        3 => all.for_each(|((((out, now), left), up), _)| {
            *out = now.wrapping_sub(left.midpoint(*up));
        }),
        _ => all.for_each(|((((out, now), left), up), corner)| {
            *out = now.wrapping_sub(nearest(*left, *up, *corner));
        }),
    }
}

/// The one of three neighbours that is nearest to left + up - corner (Paeth).
fn nearest(left: u8, up: u8, corner: u8) -> u8 {
    let [a, b, c] = [left, up, corner].map(i16::from);
    let to_left = (b - c).abs();
    let to_up = (a - c).abs();
    let to_corner = (a + b - 2 * c).abs();
    let other = if to_up <= to_corner { up } else { corner };
    if to_left <= to_up && to_left <= to_corner { left } else { other }
}

fn chunk(name: [u8; 4], data: &[u8]) -> Vec<u8> {
    let mut chunk = Vec::with_capacity(data.len() + 12);
    // A part has some hundred thousand bytes, or one line of a picture that fits in memory.
    chunk.extend((data.len() as u32).to_be_bytes());
    chunk.extend(name);
    chunk.extend(data);
    chunk.extend(checksum(&chunk[4..]).to_be_bytes());
    chunk
}

/// The checksum of a chunk (CRC-32), eight bytes at a time.
fn checksum(bytes: &[u8]) -> u32 {
    static TABLES: [[u32; 256]; 8] = tables();
    let mut sum = u32::MAX;
    let (eights, rest) = bytes.as_chunks::<8>();
    for eight in eights {
        let mixed = u64::from_le_bytes(*eight) ^ u64::from(sum);
        sum = mixed
            .to_le_bytes()
            .iter()
            .zip(TABLES.iter().rev())
            .fold(0, |sum, (&byte, table)| sum ^ table[usize::from(byte)]);
    }
    for &byte in rest {
        sum = sum >> 8 ^ TABLES[0][usize::from(sum as u8 ^ byte)];
    }
    !sum
}

const fn tables() -> [[u32; 256]; 8] {
    let mut tables = [[0; 256]; 8];
    let mut byte = 0;
    while byte < 256 {
        let mut value = byte as u32;
        let mut bit = 0;
        while bit < 8 {
            value = if value & 1 == 1 { value >> 1 ^ 0xedb8_8320 } else { value >> 1 };
            bit += 1;
        }
        tables[0][byte] = value;
        byte += 1;
    }
    let mut table = 1;
    while table < 8 {
        let mut byte = 0;
        while byte < 256 {
            let before = tables[table - 1][byte];
            tables[table][byte] = before >> 8 ^ tables[0][(before & 255) as usize];
            byte += 1;
        }
        table += 1;
    }
    tables
}

/// The sum over the stream before packing (Adler-32).
#[derive(Clone, Copy)]
struct Sum {
    low: u32,
    high: u32,
}

impl Default for Sum {
    fn default() -> Sum {
        Sum { low: 1, high: 0 }
    }
}

impl Sum {
    fn of(bytes: &[u8]) -> Sum {
        let mut sum = Sum::default();
        for some in bytes.chunks(SUMMED) {
            for &byte in some {
                sum.low += u32::from(byte);
                sum.high += sum.low;
            }
            sum.low %= PRIME;
            sum.high %= PRIME;
        }
        sum
    }

    /// The sum of what this one stands for, followed by *length* bytes with the sum *next*.
    fn then(self, next: Sum, length: usize) -> Sum {
        let prime = u64::from(PRIME);
        let [low, high, next_low, next_high] =
            [self.low, self.high, next.low, next.high].map(u64::from);
        let before = low + prime - 1; // each sum starts with 1
        let length = length as u64 % prime;
        Sum {
            low: ((before + next_low) % prime) as u32,
            high: ((high + next_high + length * before) % prime) as u32,
        }
    }
}

/// Bits, the lowest first.
struct Bits {
    bytes: Vec<u8>,
    held: u64,
    count: u32,
}

impl Bits {
    /// At most 32 bits.
    fn put(&mut self, value: u32, count: u32) {
        self.held |= u64::from(value) << self.count;
        self.count += count;
        if self.count >= 32 {
            self.bytes.extend((self.held as u32).to_le_bytes());
            self.held >>= 32;
            self.count -= 32;
        }
    }

    /// The bytes, the last one filled up.
    fn finished(mut self) -> Vec<u8> {
        let rest = self.held.to_le_bytes();
        self.bytes.extend(&rest[..self.count.div_ceil(8) as usize]);
        self.bytes
    }
}

/// A byte as it is, or the length and distance of something that was there before.
#[derive(Clone, Copy)]
enum Piece {
    Byte(u8),
    Again { length: u16, distance: u16 },
}

/// The code for a length or a distance, how many more bits it has, and those.
/// Both go up in steps that double after every 2^*fine* codes.
fn step(value: u32, fine: u32) -> (usize, u32, u32) {
    if value < 2 << fine {
        return (value as usize, 0, 0);
    }
    let extra = value.ilog2() - fine;
    ((extra << fine) as usize + (value >> extra) as usize, extra, value & ((1 << extra) - 1))
}

fn length_code(length: u16) -> (usize, u32, u32) {
    if usize::from(length) == LONGEST {
        return (285, 0, 0);
    }
    let (code, extra, bits) = step(u32::from(length) - 3, 2);
    (257 + code, extra, bits)
}

fn distance_code(distance: u16) -> (usize, u32, u32) {
    // The window's 32768 stands as 0 below 1: one less is what counts here.
    step(u32::from(distance.wrapping_sub(1)), 1)
}

/// *bytes* as blocks that end on a whole byte and are not the last ones.
fn deflated(bytes: &[u8]) -> Vec<u8> {
    let pieces = pieces(bytes);
    let mut letters = [0_u32; 286];
    let mut distances = [0_u32; 30];
    letters[END] = 1;
    for piece in &pieces {
        match *piece {
            Piece::Byte(byte) => letters[usize::from(byte)] += 1,
            Piece::Again { length, distance } => {
                letters[length_code(length).0] += 1;
                distances[distance_code(distance).0] += 1;
            }
        }
    }
    let letter_lengths = code_lengths(&letters, LONGEST_CODE);
    let distance_lengths = code_lengths(&distances, LONGEST_CODE);
    let mut bits = Bits { bytes: Vec::with_capacity(bytes.len() / 2), held: 0, count: 0 };
    bits.put(0b100, 3); // not the last, with codes of its own
    tell_codes(&mut bits, &letter_lengths, &distance_lengths);
    let letters = codes(&letter_lengths);
    let distances = codes(&distance_lengths);
    // Every length with its code and bits, for they come often.
    let lengths: [(u32, u32); LONGEST + 1] = array::from_fn(|length| {
        if length < 3 {
            return (0, 0);
        }
        let (code, extra, more) = length_code(length as u16);
        let (value, count) = letters[code];
        (value | more << count, count + extra)
    });
    for piece in &pieces {
        match *piece {
            Piece::Byte(byte) => {
                let (value, count) = letters[usize::from(byte)];
                bits.put(value, count);
            }
            Piece::Again { length, distance } => {
                let (value, count) = lengths[usize::from(length)];
                bits.put(value, count);
                let (code, extra, more) = distance_code(distance);
                let (value, count) = distances[code];
                bits.put(value | more << count, count + extra);
            }
        }
    }
    bits.put(letters[END].0, letters[END].1);
    // An empty stored block: its head, zeros to the next byte, no length and its opposite.
    bits.put(0, 3);
    let mut packed = bits.finished();
    packed.extend([0, 0, 0xff, 0xff]);
    if packed.len() < bytes.len() { packed } else { stored(bytes) }
}

/// *bytes* as they are, for what does not get smaller.
fn stored(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len() + 5 * bytes.len().div_ceil(STORED));
    for some in bytes.chunks(STORED) {
        let length = some.len() as u16;
        out.push(0);
        out.extend(length.to_le_bytes());
        out.extend((!length).to_le_bytes());
        out.extend(some);
    }
    out
}

/// *bytes* with what was there before told by its place. Only the last place with the same
/// four bytes is looked at, and where nothing is found the steps get longer.
fn pieces(bytes: &[u8]) -> Vec<Piece> {
    let mut pieces = Vec::with_capacity(bytes.len() / 2);
    let mut places = vec![u32::MAX; 1 << PLACES];
    let four = |at: usize| u32::from_le_bytes(array::from_fn(|step| bytes[at + step]));
    let mut at = 0;
    let mut written = 0;
    while at + SHORTEST <= bytes.len() {
        let here = four(at);
        let place = (here.wrapping_mul(0x9e37_79b1) >> (32 - PLACES)) as usize;
        let before = std::mem::replace(&mut places[place], at as u32) as usize;
        if before >= at || at - before >= WINDOW || four(before) != here {
            at += 1 + (at - written) / 32;
            continue;
        }
        let most = LONGEST.min(bytes.len() - at);
        let length = SHORTEST
            + bytes[at + SHORTEST..at + most]
                .iter()
                .zip(&bytes[before + SHORTEST..])
                .take_while(|(now, then)| now == then)
                .count();
        pieces.extend(bytes[written..at].iter().map(|&byte| Piece::Byte(byte)));
        pieces.push(Piece::Again { length: length as u16, distance: (at - before) as u16 });
        at += length;
        written = at;
    }
    pieces.extend(bytes[written..].iter().map(|&byte| Piece::Byte(byte)));
    pieces
}

/// How many bits each letter gets: few for one that comes often, none for one that never comes.
fn code_lengths<const N: usize>(counts: &[u32; N], longest: usize) -> [u8; N] {
    let mut lengths = [0; N];
    let mut counts = *counts;
    let used: Vec<usize> = (0..N).filter(|&letter| counts[letter] > 0).collect();
    if let [only] = used[..] {
        lengths[only] = 1;
        return lengths;
    }
    loop {
        // The two rarest are joined under a knot until one is left; a knot comes after both.
        let mut leaves: Vec<(u32, usize)> = used.iter().map(|&at| (counts[at], at)).collect();
        leaves.sort_unstable();
        let mut leaves = leaves.into_iter().peekable();
        let mut knots: Vec<u32> = Vec::with_capacity(N);
        let mut above = [0_usize; N];
        let mut knots_above = vec![0_usize; N];
        let mut taken = 0;
        while knots.len() + 1 < used.len() {
            let mut sum = 0;
            for _ in 0..2 {
                match leaves.peek() {
                    Some(&(count, letter))
                        if knots.get(taken).is_none_or(|&knot| count <= knot) =>
                    {
                        above[letter] = knots.len();
                        sum += count;
                        leaves.next();
                    }
                    _ => {
                        knots_above[taken] = knots.len();
                        sum += knots[taken];
                        taken += 1;
                    }
                }
            }
            knots.push(sum);
        }
        let mut depths = vec![0_usize; knots.len()];
        for at in (0..knots.len().saturating_sub(1)).rev() {
            depths[at] = depths[knots_above[at]] + 1;
        }
        let deepest = used.iter().map(|&letter| depths[above[letter]] + 1).max().unwrap_or(0);
        if deepest <= longest {
            for &letter in &used {
                lengths[letter] = (depths[above[letter]] + 1) as u8;
            }
            return lengths;
        }
        // Too deep: with counts nearer to each other the tree is flatter.
        for &letter in &used {
            counts[letter] = counts[letter] / 2 + 1;
        }
    }
}

/// The code of each letter, turned round for writing, and its length (RFC 1951, 3.2.2).
fn codes<const N: usize>(lengths: &[u8; N]) -> [(u32, u32); N] {
    // First how many letters have one bit less, then the next free code of that length.
    let mut next = [0_u32; LONGEST_CODE + 2];
    for &length in lengths.iter().filter(|&&length| length > 0) {
        next[usize::from(length) + 1] += 1;
    }
    for length in 1..next.len() {
        next[length] = (next[length - 1] + next[length]) << 1;
    }
    lengths.map(|length| {
        if length == 0 {
            return (0, 0);
        }
        let code = next[usize::from(length)];
        next[usize::from(length)] += 1;
        (code.reverse_bits() >> (32 - u32::from(length)), u32::from(length))
    })
}

/// Write the lengths of both codes, themselves in a code (RFC 1951, 3.2.7).
fn tell_codes(bits: &mut Bits, letters: &[u8; 286], distances: &[u8; 30]) {
    let used = |lengths: &[u8], least: usize| {
        lengths.iter().rposition(|&length| length > 0).map_or(least, |last| least.max(last + 1))
    };
    let letter_count = used(letters, 257);
    let distance_count = used(distances, 1);
    let all = [&letters[..letter_count], &distances[..distance_count]].concat();
    // (letter, more bits, how many)
    let mut told: Vec<(usize, u32, u32)> = Vec::new();
    for run in all.chunk_by(|one, next| one == next) {
        let mut left = run.len();
        if run[0] == 0 {
            while left >= 3 {
                let some = left.min(138);
                told.push(if some < 11 {
                    (17, some as u32 - 3, 3)
                } else {
                    (18, some as u32 - 11, 7)
                });
                left -= some;
            }
        } else {
            told.push((run[0].into(), 0, 0));
            left -= 1;
            while left >= 3 {
                let some = left.min(6);
                told.push((16, some as u32 - 3, 2));
                left -= some;
            }
        }
        told.extend(std::iter::repeat_n((run[0].into(), 0, 0), left));
    }
    let mut counts = [0_u32; 19];
    for &(letter, _, _) in &told {
        counts[letter] += 1;
    }
    let lengths = code_lengths(&counts, LONGEST_TOLD);
    let codes = codes(&lengths);
    let count =
        TOLD.iter().rposition(|&letter| lengths[letter] > 0).map_or(4, |last| 4.max(last + 1));
    bits.put(letter_count as u32 - 257, 5);
    bits.put(distance_count as u32 - 1, 5);
    bits.put(count as u32 - 4, 4);
    for &letter in &TOLD[..count] {
        bits.put(u32::from(lengths[letter]), 3);
    }
    for (letter, more, extra) in told {
        let (code, length) = codes[letter];
        bits.put(code | more << length, length + extra);
    }
}

#[cfg(test)]
mod tests {
    use super::{Sum, checksum, code_lengths, codes, distance_code, length_code, packed};

    #[test]
    fn known_sums() {
        assert_eq!(checksum(b"123456789"), 0xcbf4_3926);
        let sum = Sum::of(b"Wikipedia");
        assert_eq!((sum.high, sum.low), (0x11e6, 0x0398));
        let parts = Sum::of(b"Wiki").then(Sum::of(b"pedia"), 5);
        assert_eq!((parts.high, parts.low), (0x11e6, 0x0398));
    }

    #[test]
    fn codes_of_the_specification() {
        assert_eq!(length_code(3), (257, 0, 0));
        assert_eq!(length_code(12), (265, 1, 1));
        assert_eq!(length_code(257), (284, 5, 30));
        assert_eq!(length_code(258), (285, 0, 0));
        assert_eq!(distance_code(1), (0, 0, 0));
        assert_eq!(distance_code(5), (4, 1, 0));
        assert_eq!(distance_code(24577), (29, 13, 0));
        assert_eq!(distance_code(1 << 15), (29, 13, 8191));
        // The example of 3.2.2, turned round.
        let told = codes(&[3, 3, 3, 3, 3, 2, 4, 4]).map(|(code, _)| code);
        assert_eq!(told, [0b010, 0b110, 0b001, 0b101, 0b011, 0b00, 0b0111, 0b1111]);
    }

    #[test]
    fn no_code_gets_too_long() {
        let mut counts = [1_u32; 30];
        for at in 2..30 {
            counts[at] = counts[at - 1] + counts[at - 2];
        }
        let lengths = code_lengths(&counts, 15);
        assert!(lengths.iter().all(|&length| (1..=15).contains(&length)));
        let full: u32 = lengths.iter().map(|&length| 1 << (15 - length)).sum();
        assert_eq!(full, 1 << 15);
    }

    #[test]
    fn only_whole_pictures() {
        assert!(packed(&[0; 12], 2, 3).is_some());
        assert_eq!(packed(&[0; 12], 5, 1), None);
        assert_eq!(packed(&[0; 12], 2, 2), None);
        assert_eq!(packed(&[], 2, 3), None);
        assert_eq!(packed(&[0; 12], 0, 3), None);
    }
}
