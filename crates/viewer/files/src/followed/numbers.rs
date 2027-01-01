//! Whole numbers and the flags that they leave.
use super::Done;

pub(super) const CF: u64 = 1;
const PF: u64 = 4;
const AF: u64 = 16;
pub(super) const ZF: u64 = 64;
const SF: u64 = 128;
const OF: u64 = 2048;

pub(super) fn mask(size: usize) -> u64 {
    u64::MAX >> (64 - 8 * size)
}

/// *value* of *size* bytes with its sign.
pub(super) fn signed(value: u64, size: usize) -> i64 {
    let left = 64 - 8 * size;
    ((value << left) as i64) >> left
}

#[derive(Clone, Copy)]
pub(super) struct Flags(pub u64);

impl Flags {
    pub(super) fn has(self, bit: u64) -> bool {
        self.0 & bit != 0
    }

    pub(super) fn put(&mut self, bit: u64, on: bool) {
        self.0 = if on { self.0 | bit } else { self.0 & !bit };
    }

    /// 0, sign and parity of *value*.
    fn result(&mut self, value: u64, size: usize) {
        self.put(PF, (value as u8).count_ones() % 2 == 0);
        self.put(ZF, value == 0);
        self.put(SF, signed(value, size) < 0);
    }

    /// Two numbers with a point: less is the carry; with something that is no number it is all three.
    pub(super) fn compared(&mut self, a: f64, b: f64) {
        let is_none = a.is_nan() || b.is_nan();
        for (bit, on) in [(ZF, a == b), (PF, false), (CF, a < b)] {
            self.put(bit, on || is_none);
        }
        [OF, SF, AF].into_iter().for_each(|bit| self.put(bit, false));
    }

    pub(super) fn lost(&mut self, on: bool) {
        self.put(CF, on);
        self.put(OF, on);
    }

    pub(super) fn meets(self, code: u8) -> bool {
        let is_less = self.has(SF) != self.has(OF);
        let met = match code >> 1 & 7 {
            0 => self.has(OF),
            1 => self.has(CF),
            2 => self.has(ZF),
            3 => self.has(CF | ZF),
            4 => self.has(SF),
            5 => self.has(PF),
            6 => is_less,
            _ => self.has(ZF) || is_less,
        };
        met != (code & 1 != 0)
    }

    /// ADD OR ADC SBB AND SUB XOR CMP, by their number in the encoding.
    pub(super) fn sum(&mut self, kind: u8, a: u64, b: u64, size: usize) -> u64 {
        let (mask, carry) = (mask(size), u128::from(self.has(CF)));
        let value = match kind {
            1 | 4 | 6 => {
                self.put(CF | OF | AF, false);
                match kind {
                    1 => a | b,
                    4 => a & b,
                    _ => a ^ b,
                }
            }
            0 | 2 => {
                let total = u128::from(a) + u128::from(b) + if kind == 2 { carry } else { 0 };
                let value = total as u64 & mask;
                self.put(CF, total > u128::from(mask));
                self.put(OF, signed((a ^ value) & (b ^ value), size) < 0);
                self.put(AF, (a ^ b ^ value) & 16 != 0);
                value
            }
            _ => {
                let less = u128::from(b) + if kind == 3 { carry } else { 0 };
                let value = u128::from(a).wrapping_sub(less) as u64 & mask;
                self.put(CF, u128::from(a) < less);
                self.put(OF, signed((a ^ b) & (a ^ value), size) < 0);
                self.put(AF, (a ^ b ^ value) & 16 != 0);
                value
            }
        };
        self.result(value, size);
        value
    }

    /// ROL ROR RCL RCR SHL SHR SAL SAR, by their number in the encoding.
    pub(super) fn shift(&mut self, kind: u8, value: u64, count: u32, size: usize) -> u64 {
        let bits = 8 * size as u32;
        let count = count & if size == 8 { 63 } else { 31 };
        if count == 0 {
            return value;
        }
        let mask = mask(size);
        let top = |own: u64, below: u32| own >> (bits - 1 - below) & 1 != 0;
        if kind < 4 {
            // The carry is one more bit of the last two.
            let wide = bits + u32::from(kind > 1);
            let whole =
                u128::from(value) | if kind > 1 { u128::from(self.has(CF)) << bits } else { 0 };
            let left = if kind & 1 == 0 { count % wide } else { (wide - count % wide) % wide };
            let turned = (whole << left | whole >> (wide - left)) & ((1 << wide) - 1);
            let value = turned as u64 & mask;
            let carry = match kind {
                0 => value & 1 != 0,
                1 => top(value, 0),
                _ => turned >> bits & 1 != 0,
            };
            self.put(CF, carry);
            self.put(OF, top(value, 0) != if kind & 1 == 0 { carry } else { top(value, 1) });
            return value;
        }
        let result = match kind {
            4 | 6 => {
                let whole = u128::from(value) << count;
                let carry = whole >> bits & 1 != 0;
                self.put(CF, carry);
                self.put(OF, top(whole as u64 & mask, 0) != carry);
                whole as u64 & mask
            }
            5 => {
                self.put(CF, value >> (count - 1) & 1 != 0);
                self.put(OF, top(value, 0));
                value >> count
            }
            _ => {
                let own = signed(value, size);
                self.put(CF, own >> (count - 1) & 1 != 0);
                self.put(OF, false);
                (own >> count) as u64 & mask
            }
        };
        self.result(result, size);
        result
    }

    /// SHLD and SHRD of *a*, with the bits of *b* behind it. None: nothing moves.
    pub(super) fn double(
        &mut self,
        is_left: bool,
        [a, b]: [u64; 2],
        count: u32,
        size: usize,
    ) -> Done<Option<u64>> {
        let bits = 8 * size as u32;
        let count = count & if size == 8 { 63 } else { 31 };
        if count == 0 {
            return Ok(None);
        }
        if count > bits {
            return Err("a double shift past its operand".into());
        }
        let (a, b) = (u128::from(a), u128::from(b));
        let (value, carry) = if is_left {
            (a << count | b >> (bits - count), a >> (bits - count))
        } else {
            (a >> count | b << (bits - count), a >> (count - 1))
        };
        let value = value as u64 & mask(size);
        self.put(CF, carry & 1 != 0);
        self.put(OF, signed(a as u64 ^ value, size) < 0);
        self.result(value, size);
        Ok(Some(value))
    }

    /// The low half of a product with signs.
    pub(super) fn product(&mut self, a: u64, b: u64, size: usize) -> u64 {
        let whole = i128::from(signed(a, size)) * i128::from(signed(b, size));
        let value = whole as u64 & mask(size);
        self.lost(whole != i128::from(signed(value, size)));
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_leave_the_flags_of_the_processor() {
        let mut own = Flags(0);
        assert_eq!(
            (own.sum(0, 0xff, 1, 1), own.has(CF), own.has(ZF), own.has(OF)),
            (0, true, true, false)
        );
        assert_eq!((own.sum(5, 0, 1, 8), own.has(CF), own.has(SF)), (u64::MAX, true, true));
        assert!(own.meets(0xc) && !own.meets(0xd));
        assert_eq!((own.shift(0, 0x81, 1, 1), own.has(CF)), (3, true));
        assert_eq!((own.shift(3, 2, 1, 1), own.has(CF)), (0x81, false)); // RCR takes the carry in
        assert_eq!(own.shift(7, 0x8000_0000, 4, 4), 0xf800_0000);
        assert_eq!(own.double(true, [1, 1 << 63], 1, 8), Ok(Some(3)));
        let mut all = |a, b| {
            own.compared(a, b);
            [CF, ZF, PF, SF, OF].map(|bit| own.has(bit))
        };
        assert_eq!(all(0.5, 1.0), [true, false, false, false, false]);
        assert_eq!(all(1.0, 1.0), [false, true, false, false, false]);
        assert_eq!(all(2.0, 1.0), [false; 5]);
        assert_eq!(all(f64::NAN, 1.0), [true, true, true, false, false]);
        assert_eq!((own.product(u64::MAX, 5, 8), own.has(CF)), (5_u64.wrapping_neg(), false));
    }
}
