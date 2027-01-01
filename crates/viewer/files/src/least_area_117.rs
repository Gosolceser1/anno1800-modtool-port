//! When Anno 117 leaves out a mesh that covers too little of the picture (0x1424b60c0): below so many dots. No file
//! has that number: it is what a record of `ViewDistance` begins with (its maker, 0x1422f7220).
use crate::game::{Game, Which};
use crate::program::Program;
use crate::quality::Reach;

/// `mov dword ptr [rcx+2Ch], least`, between the fields beside it.
const LEAST: (u64, &str) = (0x1_422F_7253, "c7 41 2c ?? ?? ?? ?? c7 41 30");
/// `vmulss xmm0, xmm0, [share]`, and what follows: so much of the picture is an area of 1.
const SHARE: (u64, &str) = (0x1_424B_613E, "c5 fa 59 05 ?? ?? ?? ?? c5 fa 59 ce 4c 39 73 38");

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LeastArea {
    /// In dots.
    pub least: f64,
    pub share: f64,
    /// `LODBias`: the area is multiplied by it first (0x1424bcc48).
    pub bias: f64,
}

impl LeastArea {
    pub fn read(game: &Game) -> Result<Self, String> {
        if game.which != Which::Anno117 {
            return Err("only Anno 117 has a least area".to_owned());
        }
        let program = Program::open(&game.exe())?;
        let bias = Reach::of(game).and_then(|own| own.now(game.which)?.detail_bias);
        let word =
            |code: &[u8], at: usize| -> Option<[u8; 4]> { code.get(at..at + 4)?.try_into().ok() };
        let found = || {
            let (_, code) = program.located(LEAST.0, LEAST.1)?;
            let least = f64::from(f32::from_le_bytes(word(&code, 3)?));
            let (at, code) = program.located(SHARE.0, SHARE.1)?;
            let at = (at + 8).checked_add_signed(i32::from_le_bytes(word(&code, 4)?).into())?;
            let share = f64::from(f32::from_le_bytes(program.exactly(at)?));
            Some(Self { least, share, bias: bias? })
        };
        found().ok_or_else(|| "NOT FOUND, the least area of a mesh: all are drawn".to_owned())
    }

    /// Whether something of that *area*, of which 4 is all, is drawn in a picture of so many *dots*.
    pub fn is_seen(&self, area: f64, dots: f64) -> bool {
        area * self.bias * dots * self.share >= self.least
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mesh_goes_below_so_many_dots() {
        let rule = LeastArea { least: 25.0, share: 0.25, bias: 1.0 };
        assert!(rule.is_seen(4.0, 25.0) && !rule.is_seen(4.0, 24.0));
        assert!(rule.is_seen(f64::INFINITY, 1.0));
    }
}
