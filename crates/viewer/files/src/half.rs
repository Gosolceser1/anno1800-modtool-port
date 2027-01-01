//! Numbers of 16 bits, as the games ship them and as the card keeps them: what is stored like that
//! goes there as it is, without a detour over larger ones.
pub use crate::rdm::half as single;

/// The largest one that is a number.
const LARGEST: u16 = 0x7bff;
/// The power of two of the digits that a single one has more.
const MORE_DIGITS: u32 = 13;
/// The smallest single one with all digits here, and how far the powers of the two are apart.
const SMALLEST: u32 = (127 - 14) << 23;
const APART: u32 = (127 - 15) << 23;

/// The one next to *value*, of two the even one (as vcvtps2ph with 0 does it); `LARGEST` for what
/// is beyond it.
pub fn stored(value: f32) -> u16 {
    let sign = (value.to_bits() >> 16 & 0x8000) as u16;
    let size = value.to_bits() & 0x7fff_ffff;
    if size < SMALLEST {
        // Beside one half the last digit of a single one is the last one here.
        let digits = (f32::from_bits(size) + 0.5).to_bits() - 0.5_f32.to_bits();
        return sign | digits as u16;
    }
    let is_odd = size >> MORE_DIGITS & 1;
    let rounded = (size + (1 << (MORE_DIGITS - 1)) - 1 + is_odd - APART) >> MORE_DIGITS;
    sign | rounded.min(u32::from(LARGEST)) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_stored_number_comes_back_as_it_was() {
        for own in (0..=u16::MAX).filter(|own| own & 0x7fff <= LARGEST) {
            assert_eq!(stored(single(own)), own);
        }
    }

    #[test]
    fn what_lies_between_two_goes_to_the_nearer_one() {
        for own in (0..LARGEST).step_by(7) {
            let (low, high) = (single(own), single(own + 1));
            let (middle, even) = ((low + high) / 2.0, own + own % 2);
            let found = [low + (high - low) * 0.49, middle, low + (high - low) * 0.51].map(stored);
            assert_eq!(found, [own, even, own + 1], "{low} to {high}");
        }
        let beyond = [70000.0, -1e9, f32::INFINITY].map(stored);
        assert_eq!(beyond, [LARGEST, 0x8000 | LARGEST, LARGEST]);
    }
}
