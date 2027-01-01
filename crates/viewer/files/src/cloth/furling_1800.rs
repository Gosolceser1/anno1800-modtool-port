//! How a sail of Anno 1800 is taken in and let out: the formula and its numbers.
//!
//! PROVEN in Anno1800.exe, 2026-12-28: 0x141c91530 makes the matrix that a cloth is drawn with, in
//! each picture. f is how much of the sail is out, E the thousandths of a second since it began.
//! * Taken in (0x141c91b42): u = max(0, 1 - E / 3000) 4 pi, and f goes to
//!   0.995 (sin u + u) / 4 pi + 0.005. It rests
//!   at 750 and 2250 and goes fastest halfway between.
//! * Let out (0x141c91bcc): t = min(E / 1200, 1), and f goes to 0.995 t t + 0.005.
//! * It goes there by 0.3 of the way in each picture, whatever its time.
//! * Taken in as far as 0.0050001191 it is gone.
//! * The matrix (0x141c92530) keeps a point along the line of the two marked corners, and brings it
//!   nearer to that line through the origin of the mesh by the root of f.
//! * Below f = 0.05 it is drawn less solid (0x141c91c2a); LEFT OUT.
//!
//! The movement with these numbers: `furling`.
use super::furling::Numbers;
use crate::operands::loads;
use crate::program::Program;

/// None: NOT FOUND, one of them; then the sail is there or not.
pub fn numbers(program: &Program) -> Option<Numbers> {
    let code = "f30f5e15????????0f57ff410f28c0f30f5cc2f30f5ff8f30f593d????????0f28c7e8????????\
                f30f108bd00000000f28d0f30f101d????????f30f58d7f30f590d????????f30f1005????????\
                f30f5e15????????f30f5915????????f30f58d3f30f5915????????";
    let ends = [8, 31, 58, 70, 78, 94, 106];
    let [takes_in, hauls, least, keeps, gone, span, adds] =
        loads(program, 0x1_41C9_1B42, code, ends)?;
    let [lets_out] = loads(program, 0x1_41C9_1BCC, "f30f5e15????????f30f1083d0000000", [8])?;
    Some(Numbers { takes_in, lets_out, hauls, least, span, keeps, adds, gone })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs the installed Anno 1800: ANNO_1800"]
    fn the_numbers_are_read() {
        let folder = std::path::PathBuf::from(std::env::var("ANNO_1800").unwrap());
        let game = crate::game::Game::open(&folder).unwrap();
        let own = numbers(&Program::open(&game.exe()).unwrap()).unwrap();
        assert_eq!((own.takes_in, own.lets_out), (3000.0, 1200.0));
        let near = |own: f64, other: f64| (own - other).abs() < 1e-6;
        assert!(near(own.keeps, 0.7) && near(own.adds, 0.3) && near(own.span, 0.995), "{own:?}");
        assert!(near(own.least, 0.005) && own.gone > own.least, "{own:?}");
        assert!(near(own.hauls, 4.0 * std::f64::consts::PI), "{own:?}");
    }
}
