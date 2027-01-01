//! The moves, the sums of single numbers and the bit operations of SSE and AVX.
use super::Done;
use super::processor::{Place, Processor};

/// An AVX instruction: how many bytes it takes, and its second operand.
type Avx = (usize, usize);

impl Processor<'_, '_> {
    pub(super) fn avx(&mut self, lead: u8) -> Done {
        let mut first = self.fetch(1) as u8;
        self.rex_bits[0] = if first & 0x80 != 0 { 0 } else { 8 };
        let mut is_wide = false;
        if lead == 0xc4 {
            self.rex_bits[1] = if first & 0x40 != 0 { 0 } else { 8 };
            self.rex_bits[2] = if first & 0x20 != 0 { 0 } else { 8 };
            if first & 31 != 1 {
                return Err("a table of AVX".into());
            }
            first = self.fetch(1) as u8;
            is_wide = first & 0x80 != 0;
        }
        (self.is_short, self.repeat) = match first & 3 {
            1 => (true, 0),
            2 => (false, 0xf3),
            3 => (false, 0xf2),
            _ => (false, 0),
        };
        let code = self.fetch(1) as u8;
        if code == 0x77 {
            return Ok(()); // vzeroupper
        }
        let length = if first & 4 != 0 { 32 } else { 16 };
        self.vector(code, Some((length, usize::from(!(first >> 3) & 15))), is_wide)
    }

    fn source(&mut self, size: usize) -> [u8; 32] {
        let mut found = [0; 32];
        match self.place {
            Place::Register(own) => found[..size].copy_from_slice(&self.vectors[own][..size]),
            Place::Memory(at) => self.memory.read(at, &mut found[..size]),
        }
        found
    }

    /// Write the first *size* bytes of register *number*; the rest up to 16 is that of *rest*. SSE leaves the upper
    /// half alone, AVX clears it.
    fn keep(
        &mut self,
        number: usize,
        data: &[u8; 32],
        size: usize,
        rest: Option<[u8; 32]>,
        is_avx: bool,
    ) {
        let old = self.vectors[number];
        let mut own = rest.unwrap_or(old);
        own[16..].copy_from_slice(&if is_avx {
            [0; 16]
        } else {
            old[16..].try_into().expect("16 bytes")
        });
        own[..size].copy_from_slice(&data[..size]);
        self.vectors[number] = own;
    }

    pub(super) fn vector(&mut self, code: u8, avx: Option<Avx>, is_wide: bool) -> Done {
        let is_avx = avx.is_some();
        let length = avx.map_or(16, |own| own.0);
        let single = match self.repeat {
            0xf3 => 4,
            0xf2 => 8,
            _ => 0,
        };
        self.operands(u64::from(code == 0xc6));
        let reg = self.reg;
        let own = self.vectors[reg];
        let other = avx.map_or(own, |(_, second)| self.vectors[second]);
        let rest = is_avx.then_some(other);
        let whole = if is_wide { 8 } else { 4 };
        match (code, self.place) {
            (0x11, Place::Memory(at)) if single > 0 => self.memory.write(at, &own[..single]),
            (0x11, Place::Register(into)) if single > 0 => {
                self.keep(into, &own, single, rest, is_avx)
            }
            (0x10, Place::Memory(_)) if single > 0 => {
                let data = self.source(single);
                self.keep(reg, &data, 16, None, is_avx);
            }
            (0x10, Place::Register(_)) if single > 0 => {
                let data = self.source(single);
                self.keep(reg, &data, single, rest, is_avx);
            }
            (0x10 | 0x28 | 0x6f, _) => {
                let data = self.source(length);
                self.keep(reg, &data, length, None, is_avx);
            }
            (0x11 | 0x29 | 0x7f | 0xe7 | 0x2b, Place::Memory(at)) => {
                self.memory.write(at, &own[..length])
            }
            (0x11 | 0x29 | 0x7f, Place::Register(into)) => {
                self.keep(into, &own, length, None, is_avx)
            }
            (0x13, Place::Memory(at)) => self.memory.write(at, &own[..8]),
            (0x17, Place::Memory(at)) => self.memory.write(at, &own[8..16]),
            (0x12 | 0x16, Place::Memory(_)) => {
                let half = self.source(8);
                let mut data = other;
                let from = if code == 0x12 { 0 } else { 8 };
                data[from..from + 8].copy_from_slice(&half[..8]);
                self.keep(reg, &data, 16, None, is_avx);
            }
            (0x14, _) if !self.is_short && length == 16 => {
                let second = self.source(16);
                let mut data = [0; 32];
                for (at, own) in
                    [&other[..4], &second[..4], &other[4..8], &second[4..8]].into_iter().enumerate()
                {
                    data[4 * at..4 * at + 4].copy_from_slice(own);
                }
                self.keep(reg, &data, 16, None, is_avx);
            }
            // Four whole numbers to floats.
            (0x5b, _) if !self.is_short && single == 0 && length == 16 => {
                let mut data = self.source(16);
                for own in data[..16].as_chunks_mut::<4>().0 {
                    let number = i32::from_le_bytes([own[0], own[1], own[2], own[3]]);
                    own.copy_from_slice(&(number as f32).to_le_bytes());
                }
                self.keep(reg, &data, 16, None, is_avx);
            }
            (0x54..=0x57 | 0xdb | 0xeb | 0xef | 0xdf, _) => {
                let second = self.source(length);
                let one = |at: usize| match code {
                    0x54 | 0xdb => other[at] & second[at],
                    0x55 | 0xdf => !other[at] & second[at],
                    0x56 | 0xeb => other[at] | second[at],
                    _ => other[at] ^ second[at],
                };
                self.keep(reg, &std::array::from_fn(one), length, None, is_avx);
            }
            (0x6e, _) if self.is_short => {
                let mut data = [0; 32];
                data[..8].copy_from_slice(&self.get(whole).to_le_bytes());
                self.keep(reg, &data, 16, None, is_avx);
            }
            (0x7e, _) if self.is_short => {
                let raw = own[..8].try_into().expect("8 bytes");
                self.put(u64::from_le_bytes(raw), whole);
            }
            (0x7e, _) if self.repeat == 0xf3 => {
                let data = self.source(8);
                self.keep(reg, &data, 16, None, is_avx);
            }
            (0xd6, Place::Memory(at)) if self.is_short => self.memory.write(at, &own[..8]),
            (0xd6, Place::Register(into)) if self.is_short => {
                let mut data = [0; 32];
                data[..8].copy_from_slice(&own[..8]);
                self.keep(into, &data, 16, None, is_avx);
            }
            (0xc6, _) if !self.is_short && length == 16 => {
                let second = self.source(16);
                let order = self.fetch(1) as usize;
                let mut data = [0; 32];
                for at in 0..4 {
                    let from = 4 * (order >> (2 * at) & 3);
                    let own = if at < 2 { &other } else { &second };
                    data[4 * at..4 * at + 4].copy_from_slice(&own[from..from + 4]);
                }
                self.keep(reg, &data, 16, None, is_avx);
            }
            // UCOMISS COMISS, and with 0x66 the same of two doubles
            (0x2e | 0x2f, _) if single == 0 => {
                let size = if self.is_short { 8 } else { 4 };
                let second = self.source(size);
                let [a, b] = [&own, &second].map(|own| match size {
                    8 => f64::from_le_bytes(own[..8].try_into().expect("8 bytes")),
                    _ => f32::from_le_bytes(own[..4].try_into().expect("4 bytes")).into(),
                });
                self.flags.compared(a, b);
            }
            (0x58 | 0x59 | 0x5c | 0x5e, _) if single == 4 => {
                let second = self.source(4);
                let [a, b] = [&other, &second]
                    .map(|own| f32::from_le_bytes([own[0], own[1], own[2], own[3]]));
                let value = match code {
                    0x58 => a + b,
                    0x59 => a * b,
                    0x5c => a - b,
                    _ if b == 0.0 => return Err("a share of 0".into()),
                    _ => a / b,
                };
                let mut data = [0; 32];
                data[..4].copy_from_slice(&value.to_le_bytes());
                self.keep(reg, &data, 4, rest, is_avx);
            }
            _ => return Err("a form of a vector".into()),
        }
        Ok(())
    }
}
