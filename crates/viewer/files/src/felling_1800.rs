//! How Anno 1800 fells the trees of a work area (`work_area`) and lets new ones grow. Read in its exe on
//! 2026-12-29 (docs/shared/fixes/cloth-and-plants.md, "Job 121"); found again by the bytes below. All times are
//! thousandths of a second of the game's clock. Anno 117 does it otherwise.
//!
//! With G = `GrowingTime`, P = `WorkerPause` and R = `InfluenceRadius` of the asset, and chance(a, b) any number
//! from a to b, each as likely as any other:
//! - A tree just planted (0x1408d44a0, at 0x1408d4788 to 0x1408d483d) began to grow chance(0, G / 2) ago, takes
//!   G + chance(0, G / 2) and ends at S = chance(0.75, 1) of its size. Until then it is
//!   (now - began) * S / takes of its size (0x1408d5d10, at 0x1408d5f23): only its size changes, no other model.
//! - A worker (0x140d5f820 and 0x140d60450) goes to any tile that is for a tree (0x140d60a00) and to which no other
//!   goes. The way takes whole(R / 0.3 * 1000) + 2000, whichever tile it is (0x140d61390).
//! - There they wait P / 2. A tree that still grew when they came is left alone and they are at home then
//!   (0x140d607f8 writes that time over the one of the way back). Any other falls, and P / 2 later it is gone and a
//!   new one is planted on its tile; then they go home, which takes as long as the way there.
//! - At home they rest chance(2000, P) (0x140d60862).
//! - A felled tree falls to any side (0x141e93420): t after it was cut it leans by a right angle *
//!   (1 - max(1 - t * t * 0.0000005, 0)), so it lies after 1414. After 2000 the game stops asking; it lies until the
//!   new one comes.
use crate::game::{Game, Which};
use crate::operands::{loads, written};
use crate::program::Program;

const SIZES: (u64, &str) =
    (0x1_408D_47EF, "f30f1015????????f30f100d????????488bcfe8????????0f28f0");
const WAY: (u64, &str) =
    (0x1_40D6_13BE, "f30f104010f30f5e05????????f30f5905????????f3480f2cc04805????????");
const REST: (u64, &str) = (0x1_40D6_0859, "ba????????488b4940e8????????4863c84803d9");
const FALLS: (u64, &str) =
    (0x1_41E9_3529, "f3480f2ac00f28c8f30f590d????????f30f59c8f30f5cd1f3410f5fd0");
const LIES: (u64, &str) = (0x1_41E9_3569, "f30f593d????????440f28e1f3410f59c0f3450f5ce2");

/// The numbers of the exe.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Felling {
    /// How large a tree becomes, of its size: the least and the most.
    pub sizes: [f64; 2],
    /// Tiles a second, a second in the clock's own steps, and what every way takes beside.
    way: [f64; 3],
    /// The shortest rest.
    pub rest: f64,
    falls: f64,
    /// How far it leans when it lies.
    lies: f64,
}

impl Felling {
    /// None: another game, or not found in the exe.
    pub fn read(game: &Game) -> Option<Self> {
        if game.which != Which::Anno1800 {
            return None;
        }
        let program = Program::open(&game.exe()).ok()?;
        let [most, least] = loads(&program, SIZES.0, SIZES.1, [8, 16])?;
        let [speed, second] = loads(&program, WAY.0, WAY.1, [13, 21])?;
        let [beside] = written(&program, WAY.0, WAY.1, [28])?;
        let [rest] = written(&program, REST.0, REST.1, [1])?;
        let [falls] = loads(&program, FALLS.0, FALLS.1, [16])?;
        let [lies] = loads(&program, LIES.0, LIES.1, [8])?;
        let whole = |own| f64::from(i32::from_le_bytes(own));
        let own = Self {
            sizes: [least, most],
            way: [speed, second, whole(beside)],
            rest: whole(rest),
            falls,
            lies,
        };
        (speed > 0.0 && falls > 0.0).then_some(own)
    }

    /// How long a worker goes to a tree or home, for the radius of the asset, in numbers
    /// as short as those of the exe.
    pub fn way(&self, radius: f64) -> f64 {
        let [speed, second, beside] = self.way;
        f64::from((radius as f32 / speed as f32 * second as f32).trunc()) + beside
    }

    /// How far a tree leans so long after it was cut.
    pub fn leans(&self, since: f64) -> f64 {
        let since = since.max(0.0);
        (1.0 - (1.0 - since * since * self.falls).max(0.0)) * self.lies
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs the installed game: ANNO_1800"]
    fn the_exe_says_how_a_tree_falls() {
        let game = Game::open(std::env::var("ANNO_1800").unwrap().as_ref()).unwrap();
        let own = Felling::read(&game).unwrap();
        println!("{own:?}; a way of 9 tiles takes {}", own.way(9.0));
        assert!(own.sizes[0] < own.sizes[1] && own.sizes[1] <= 1.0);
        assert_eq!(own.leans(0.0), 0.0);
        assert!((own.leans(1e6) - std::f64::consts::FRAC_PI_2).abs() < 1e-6);
        // Slowly at first, and faster and faster.
        assert!(own.leans(400.0) < own.leans(800.0) / 3.9 && own.leans(800.0) < own.leans(1200.0));
        assert_eq!(own.way(9.0), 31999.0); // 9 / 0.3 is a little less than 30 in the numbers of the exe
        assert!(own.way(11.0) > own.way(9.0));
    }
}
