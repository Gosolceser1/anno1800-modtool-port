//! The steady colour of an object as its marks on the ground get it (DECAL, `decal_pbr.fx`).
//!
//! PROVEN. Anno 1800: 0x141c9d590 takes the four bytes of the object's colour as shares of 255 (0x141c9d8b5), white for
//! a Vehicle (0x141c9d98d); 0x141cd0a70 stores half of red, green and blue in 128 steps. Anno 117: the same at
//! 0x14232a26f, 0x14232a2da and 0x1424deb00, in 255 steps. The vertex shaders of both double it again and raise it with
//! `GammaToLinear`; the pixel shaders multiply the alpha of the picture by that of the colour.
use crate::game::{Game, Which};
use crate::lamps::{gaps, there};
use crate::program::Program;

/// How much of a colour is stored, and in how many steps: the first two numbers that these instructions name.
const STORES_1800: (u64, &str) = (
    0x1_41CD_0AAA,
    "f3 44 0f 10 05 ?? ?? ?? ?? 44 0f 29 48 d8 44 0f 10 4b 14 44 0f 29 50 c8 41 0f 28 c1 41 0f c6 c1 55 \
     f3 41 0f 59 c0 f3 0f 59 05 ?? ?? ?? ??",
);
const STORES_117: (u64, &str) = (
    0x1_424D_EB39,
    "c5 fa 10 3d ?? ?? ?? ?? c5 78 29 50 a8 c5 7a 10 15 ?? ?? ?? ?? c5 78 29 40 c8 c5 78 29 48 b8 \
     c5 e0 c6 c3 ff",
);

#[derive(Clone, Copy, Debug)]
pub struct MarkColors {
    /// What a colour is multiplied by before it is stored; the same is added to cut it off at the nearest step.
    share: f64,
    steps: f64,
}

/// Err: NOT FOUND in the exe.
pub(crate) fn read(game: &Game) -> Result<MarkColors, String> {
    let program = Program::open(&game.exe()).map_err(|why| why.to_string())?;
    let (address, pattern) = match game.which {
        Which::Anno1800 => STORES_1800,
        Which::Anno117 => STORES_117,
    };
    let numbers = || {
        let (start, code) = program.located(address, pattern)?;
        let gaps = gaps(pattern);
        let at = |gap: usize| there(&program, start, &code, gaps[gap], 0).filter(|own| *own > 0.0);
        Some(MarkColors { share: at(0)?, steps: at(1)? })
    };
    numbers().ok_or_else(|| "how the colour of a mark on the ground is stored".into())
}

impl MarkColors {
    /// That share of a *color* as the shader has it before its `GammaToLinear`.
    pub fn stored(&self, color: [f64; 3]) -> [f64; 3] {
        color.map(|own| {
            let steps = (own.clamp(0.0, 1.0) * self.share * self.steps + self.share).floor();
            steps / self.steps / self.share
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_is_stored_in_steps_and_doubled_again() {
        assert_eq!((gaps(STORES_1800.1).len(), gaps(STORES_117.1).len()), (2, 2));
        let own = MarkColors { share: 0.5, steps: 128.0 };
        assert_eq!(own.stored([1.0, 0.0, 0.5]), [1.0, 0.0, 0.5]);
        assert_eq!(own.stored([0.48, 0.49, 2.0]), [31.0 / 64.0, 31.0 / 64.0, 1.0]);
        // Half of 255 steps lies between two of them: white is a little more than 1.
        let own = MarkColors { share: 0.5, steps: 255.0 };
        assert_eq!(own.stored([1.0; 3]), [128.0 / 127.5; 3]);
    }
}
