//! How a sail of Anno 117 is taken in and let out: its numbers. The movement with them: `furling`.
//!
//! PROVEN in Anno117.exe, 2026-12-28. 0x14231c680 compares the taken-in bit of the draw flags with what the cloth does
//! (0x14231c7ad to 0x14231c7e9); where they differ it begins at once to go in (0x14231c83d) or out (0x14231c849).
//! 0x14231acd0 makes its size in each picture; f is how much of the sail is out, E the thousandths of a second since:
//! * Taken in (0x14231b28b): u = max(0, 1 - E / 2000) 4 pi, and f goes to 0.995 (sin u + u) / 4 pi + 0.005.
//! * Let out (0x14231b316): t = min(E / 2000, 1), and f goes to 0.995 t t + 0.005. One instruction divides for both.
//! * It goes there by 0.3 of the way in each picture (0x14231b2dc, 0x14231b32f).
//! * Taken in as far as 0.0050001191 it is gone (0x14231b2f8).
//! * Below f = 0.05 it is drawn less solid (0x14231b35a); LEFT OUT.
//!
//! What sets the bit is in the files (`sails_117`): a ship that idles raises it. UNKNOWN: who reads the
//! `ShortenSailsWhenIdleTime` of the units (2500, kept at +0x38 by 0x1428b5ebf), so there is no wait before it.
use super::furling::Numbers;
use crate::operands::loads;
use crate::program::Program;

/// None: NOT FOUND, one of them; then the sail is there or not.
pub fn numbers(program: &Program) -> Option<Numbers> {
    let code = "c5fa5e0d????????83fa037576c5ba5cc1c5e057dbc5e25fc8c5f25935????????c5f828c6c5f877e8????????\
                c5fa1025????????c5fa58cec5f25e15????????c5ea5905????????c5fa58ccc5fa1007c5fa5905????????\
                c5f25915????????c5ea58c8c5fa1005????????";
    let ends = [8, 33, 53, 73, 89, 97, 109];
    let [each, hauls, least, span, keeps, adds, gone] = loads(program, 0x1_4231_B28B, code, ends)?;
    Some(Numbers { takes_in: each, lets_out: each, hauls, least, span, keeps, adds, gone })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs the installed Anno 117: ANNO_117"]
    fn the_numbers_are_read() {
        let folder = std::path::PathBuf::from(std::env::var("ANNO_117").unwrap());
        let game = crate::game::Game::open(&folder).unwrap();
        let own = numbers(&Program::open(&game.exe()).unwrap()).unwrap();
        assert_eq!((own.takes_in, own.lets_out), (2000.0, 2000.0));
        let near = |own: f64, other: f64| (own - other).abs() < 1e-6;
        assert!(near(own.keeps, 0.7) && near(own.adds, 0.3) && near(own.span, 0.995), "{own:?}");
        assert!(near(own.least, 0.005) && own.gone > own.least, "{own:?}");
        assert!(near(own.hauls, 4.0 * std::f64::consts::PI), "{own:?}");
    }
}
