//! How many different numbers the models of a game can get. Each model that stands in a game carries one into its shader:
//! it says which of the three groups of windows is lit at night, and in Anno 117 the colours of clothes.
//!
//! The games make it from the address of the model in memory, scrambled (Anno 1800 0x141caa610), so each number is as
//! likely as any other and no file says which one a model has. How many there are is in the exe, for each game its own.
use crate::game::{Game, Which};
use crate::program::Program;

/// `mov eax, factor; mul r11d`: a remainder of a division, compiled as a multiplication (model_base.fxh, GetRandomValue).
const OF_1800: (u64, &str) =
    (0x1_41CA_B21A, "b8 ?? ?? ?? ?? 41 f7 e3 03 c9 41 c1 e3 05 41 0b ca d1 ea");
/// `and ecx, mask`: the bits that are kept (functions_model.fxh, GetRandomValue, shifts them down again).
const OF_117: (u64, &str) = (0x1_424B_59C3, "41 c1 e1 04 41 03 c9 83 e1 ?? 09 4b 14");

/// The picture of the lit windows has them in its red, green and blue (cNightGlowMap is sampled as .rgb).
const GROUPS: u32 = 3;

/// Err: not found.
pub fn count(game: &Game) -> Result<u32, String> {
    let program = Program::open(&game.exe())?;
    let own = match game.which {
        Which::Anno1800 => OF_1800,
        Which::Anno117 => OF_117,
    };
    let missing = || format!("how many numbers a model can get, at {:#x}", own.0);
    let (_, code) = program.located(own.0, own.1).ok_or_else(missing)?;
    let count = match game.which {
        Which::Anno1800 => divisor(u32::from_le_bytes([code[1], code[2], code[3], code[4]])),
        Which::Anno117 => kept(code[9].into()),
    };
    count.ok_or_else(missing)
}

/// A 32-bit number times *factor*, 33 bits down, is the number divided by this.
fn divisor(factor: u32) -> Option<u32> {
    (factor != 0).then(|| ((1_u64 << 33) as f64 / f64::from(factor)).round() as u32)
}

fn kept(mask: u32) -> Option<u32> {
    (mask != 0).then(|| (mask >> mask.trailing_zeros()) + 1)
}

/// Which group of windows is lit at a model whose address was scrambled to *scrambled*: 1800 model_common.fxh takes the
/// number itself, which is below three; 117 its remainder.
pub fn windows(scrambled: u32, count: u32) -> u8 {
    (scrambled % count.max(1) % GROUPS) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_exe_says_how_many_there_are() {
        assert_eq!((divisor(0xAAAA_AAAB), divisor(0)), (Some(3), None));
        assert_eq!((kept(0x70), kept(0)), (Some(8), None));
        assert_eq!([0, 1, 2, 3, 7].map(|own| windows(own, 8)), [0, 1, 2, 0, 1]);
        assert_eq!([2, 3].map(|own| windows(own, 3)), [2, 0]);
    }
}
