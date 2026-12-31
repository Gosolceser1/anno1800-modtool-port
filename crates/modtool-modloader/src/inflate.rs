//! Unpacks zlib streams (RFC 1950 and 1951).

const LENGTHS: [(u16, u8); 29] = [
    (3, 0),
    (4, 0),
    (5, 0),
    (6, 0),
    (7, 0),
    (8, 0),
    (9, 0),
    (10, 0),
    (11, 1),
    (13, 1),
    (15, 1),
    (17, 1),
    (19, 2),
    (23, 2),
    (27, 2),
    (31, 2),
    (35, 3),
    (43, 3),
    (51, 3),
    (59, 3),
    (67, 4),
    (83, 4),
    (99, 4),
    (115, 4),
    (131, 5),
    (163, 5),
    (195, 5),
    (227, 5),
    (258, 0),
];
const DISTANCES: [(u16, u8); 30] = [
    (1, 0),
    (2, 0),
    (3, 0),
    (4, 0),
    (5, 1),
    (7, 1),
    (9, 2),
    (13, 2),
    (17, 3),
    (25, 3),
    (33, 4),
    (49, 4),
    (65, 5),
    (97, 5),
    (129, 6),
    (193, 6),
    (257, 7),
    (385, 7),
    (513, 8),
    (769, 8),
    (1025, 9),
    (1537, 9),
    (2049, 10),
    (3073, 10),
    (4097, 11),
    (6145, 11),
    (8193, 12),
    (12289, 12),
    (16385, 13),
    (24577, 13),
];
const ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    held: u64,
    count: u32,
}

impl Bits<'_> {
    /// Holds at least 32 bits after this; behind the end there are zeros.
    fn fill(&mut self) {
        while self.count <= 56 {
            self.held |= u64::from(self.data.get(self.at).copied().unwrap_or(0)) << self.count;
            self.at += 1;
            self.count += 8;
        }
    }

    fn take(&mut self, count: u32) -> usize {
        self.fill();
        let value = self.held & ((1 << count) - 1);
        self.held >>= count;
        self.count -= count;
        value as usize
    }

    /// Were bits taken that the data does not have?
    fn is_past_the_end(&self) -> bool {
        self.at - self.count as usize / 8 > self.data.len()
    }
}

/// The symbols by the next bits: each entry is the symbol << 4 with the length of its code.
struct Codes {
    table: Vec<u16>,
    width: u32,
}

impl Codes {
    fn new(lengths: &[u8]) -> Option<Self> {
        let width = u32::from(*lengths.iter().max()?).max(1);
        let mut table = vec![0; 1 << width];
        let mut code = 0_u32;
        for length in 1..=width {
            for (symbol, _) in lengths
                .iter()
                .enumerate()
                .filter(|(_, one)| u32::from(**one) == length)
            {
                if code >= 1 << length {
                    return None; // more codes than there can be
                }
                let first = (code.reverse_bits() >> (32 - length)) as usize;
                for place in (first..1 << width).step_by(1 << length) {
                    table[place] = (symbol as u16) << 4 | length as u16;
                }
                code += 1;
            }
            code <<= 1;
        }
        Some(Self { table, width })
    }

    fn next(&self, bits: &mut Bits) -> Option<usize> {
        bits.fill();
        let found = self.table[bits.held as usize & ((1 << self.width) - 1)];
        let length = u32::from(found & 15);
        bits.held >>= length;
        bits.count -= length;
        (length > 0).then_some(usize::from(found >> 4))
    }
}

/// A code of one bit at best stands for 258 bytes: no stream makes more of a byte than this.
pub(crate) const MOST: usize = 8 * 258;

/// The *size* bytes packed in *data*; none if it is damaged or of another size.
pub fn inflate(data: &[u8], size: usize) -> Option<Vec<u8>> {
    // The size is what a file says of itself: a damaged one can say anything.
    let mut out = Vec::new();
    out.try_reserve_exact(size).ok()?;
    unpacked(data, size, out).filter(|own| own.len() == size)
}

/// The bytes packed in *data*, where nothing says how many; none if it is damaged.
pub fn inflate_all(data: &[u8]) -> Option<Vec<u8>> {
    unpacked(data, data.len().saturating_mul(MOST), Vec::new())
}

/// The same without the frame of zlib around it, as in a .zip (RFC 1951).
pub fn inflate_raw(data: &[u8], size: usize) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    out.try_reserve_exact(size).ok()?;
    let mut bits = Bits {
        data,
        at: 0,
        held: 0,
        count: 0,
    };
    blocks(&mut bits, size, &mut out)?;
    (out.len() == size).then_some(out)
}

/// What *data* unpacks to, at most *size* bytes, in the empty *out*.
fn unpacked(data: &[u8], size: usize, mut out: Vec<u8>) -> Option<Vec<u8>> {
    let (&[method, flags], body) = data.split_first_chunk()?;
    if method & 15 != 8
        || flags & 32 != 0
        || !u16::from_be_bytes([method, flags]).is_multiple_of(31)
    {
        return None;
    }
    let mut bits = Bits {
        data: body,
        at: 0,
        held: 0,
        count: 0,
    };
    blocks(&mut bits, size, &mut out)?;
    let end = bits.at - bits.count as usize / 8;
    let sum = u32::from_be_bytes(body.get(end..end + 4)?.try_into().ok()?);
    (adler(&out) == sum).then_some(out)
}

/// All blocks of a stream, which make at most *size* bytes of *out*.
fn blocks(bits: &mut Bits, size: usize, out: &mut Vec<u8>) -> Option<()> {
    loop {
        let is_last = bits.take(1) == 1;
        match bits.take(2) {
            0 => stored(bits, out)?,
            1 => {
                let lengths: Vec<u8> = (0..288)
                    .map(|symbol| match symbol {
                        0..144 => 8,
                        144..256 => 9,
                        256..280 => 7,
                        _ => 8,
                    })
                    .collect();
                block(
                    bits,
                    out,
                    size,
                    &Codes::new(&lengths)?,
                    &Codes::new(&[5; 30])?,
                )?;
            }
            2 => {
                let (symbols, distances) = codes(bits)?;
                block(bits, out, size, &symbols, &distances)?;
            }
            _ => return None,
        }
        if bits.is_past_the_end() || out.len() > size {
            return None;
        }
        if is_last {
            return Some(());
        }
    }
}

fn adler(data: &[u8]) -> u32 {
    let (mut low, mut high) = (1_u32, 0_u32);
    for part in data.chunks(5552) {
        // as many as fit before the sums can overflow
        for &byte in part {
            low += u32::from(byte);
            high += low;
        }
        low %= 65521;
        high %= 65521;
    }
    high << 16 | low
}

fn stored(bits: &mut Bits, out: &mut Vec<u8>) -> Option<()> {
    let start = bits.at - bits.count as usize / 8; // whole bytes that are held go back
    let head = bits.data.get(start..start + 4)?;
    let length = u16::from_le_bytes([head[0], head[1]]);
    if length != !u16::from_le_bytes([head[2], head[3]]) {
        return None;
    }
    let end = start + 4 + usize::from(length);
    out.extend_from_slice(bits.data.get(start + 4..end)?);
    (bits.at, bits.held, bits.count) = (end, 0, 0);
    Some(())
}

fn codes(bits: &mut Bits) -> Option<(Codes, Codes)> {
    let (symbols, distances) = (bits.take(5) + 257, bits.take(5) + 1);
    let mut lengths = [0; 19];
    for &place in &ORDER[..bits.take(4) + 4] {
        lengths[place] = bits.take(3) as u8;
    }
    let own = Codes::new(&lengths)?;
    let mut lengths: Vec<u8> = Vec::new();
    while lengths.len() < symbols + distances {
        let (value, times) = match own.next(bits)? {
            16 => (*lengths.last()?, 3 + bits.take(2)),
            17 => (0, 3 + bits.take(3)),
            18 => (0, 11 + bits.take(7)),
            length => (length as u8, 1),
        };
        lengths.extend(std::iter::repeat_n(value, times));
    }
    (lengths.len() == symbols + distances).then(|| {
        Some((
            Codes::new(&lengths[..symbols])?,
            Codes::new(&lengths[symbols..])?,
        ))
    })?
}

fn block(
    bits: &mut Bits,
    out: &mut Vec<u8>,
    size: usize,
    symbols: &Codes,
    distances: &Codes,
) -> Option<()> {
    while out.len() <= size {
        let symbol = symbols.next(bits)?;
        if symbol < 256 {
            out.push(symbol as u8);
            continue;
        }
        if symbol == 256 {
            return Some(());
        }
        let &(base, extra) = LENGTHS.get(symbol - 257)?;
        let length = usize::from(base) + bits.take(extra.into());
        let &(base, extra) = DISTANCES.get(distances.next(bits)?)?;
        let from = out
            .len()
            .checked_sub(usize::from(base) + bits.take(extra.into()))?;
        for at in from..from + length {
            out.push(out[at]);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{inflate, inflate_all};

    #[test]
    fn a_short_text() {
        // zlib.compress(b"abcabcabcabcabc")
        let packed = [
            0x78, 0x9C, 0x4B, 0x4C, 0x4A, 0x4E, 0x44, 0x42, 0x00, 0x2D, 0xF5, 0x05, 0xBF,
        ];
        assert_eq!(
            inflate(&packed, 15).as_deref(),
            Some(&b"abcabcabcabcabc"[..])
        );
        assert_eq!(inflate(&packed, 14), None);
        assert_eq!(inflate(&packed, 16), None);
        assert_eq!(
            inflate_all(&packed).as_deref(),
            Some(&b"abcabcabcabcabc"[..])
        );
        assert_eq!(inflate_all(&packed[..9]), None);
        assert_eq!(inflate(&packed[..9], 15), None);
        assert_eq!(inflate(b"", 0), None);
        assert_eq!(inflate(&packed, usize::MAX), None);
    }
}
