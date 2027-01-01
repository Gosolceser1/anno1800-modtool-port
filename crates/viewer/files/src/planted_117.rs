//! How Anno 117 plants the trees of a work area (`work_area`), read in its exe on 2026-12-28:
//! - Only an area of one kind gets them, Forest: 0x14ff42a90, which works out an area anew, asks for the number of
//!   its kind (0x14ff42b08) and then orders the trees. The names of the kinds stand in the table by which the reader
//!   of the regions goes (0x1427cbb52).
//! - A tile gets one if its four quarters are all in the area and free (0x14412d42b, 0x14372b0b0), and none stands there
//!   yet. No share is left out: `PlantPercent` counts only for the trees that a player paints.
//! - It stands at x + 0.1 + 0.8 * frac(x * z * 0.1234) and z + 0.1 + 0.8 * frac(x * z * 0.4321) (0x142ccbb7d).
//! - By chance, each as likely as any other: which object of the region's asset (0x142ccbb72), and how it is turned about
//!   its height, 0 to 2 pi (0x142ccbc5f).
//! - It is planted small and grows until its `GrowTime` is over; from then on it has its own size (0x142ccbdc8). Here
//!   all are grown.
use crate::cfg::Place;
use crate::game::{Game, Which};
use crate::operands::{loads, place, written};
use crate::planted::Strewn;
use crate::program::Program;

const STANDS: (u64, &str) = (
    0x1_42CC_BB7D,
    "410fafcfc5f857c0c5fa2ac1c5fa5915????????c5fa5935????????c5f057c9c4e3710aca01c5ea5cd1\
     c5ea591d????????c5f857c0c4c17a2ac4c5fa5805????????",
);
const TURNS: (u64, &str) = (0x1_42CC_BC4B, "c5fa114d94c5fa1015????????c5f057c9488bcbe8");
const KIND: (u64, &str) = (0x1_4FF4_2AFE, "807e7d000f84????????6683781c??0f85");
const KINDS: (u64, &str) = (0x1_427C_BB4C, "6683ff057715480fbfc7488d0d????????488b8cc1????????");

/// What the exe says.
#[derive(Clone, Debug, PartialEq)]
pub struct Planted {
    strewn: Strewn,
    turns: f64,
    /// The `FreeAreaType` that gets trees.
    kind: String,
}

impl Planted {
    /// None: another game, or not found in the exe.
    pub fn read(game: &Game) -> Option<Self> {
        if game.which != Which::Anno117 {
            return None;
        }
        let program = Program::open(&game.exe()).ok()?;
        let [along_x, along_z, wide, rim] = loads(&program, STANDS.0, STANDS.1, [20, 28, 50, 67])?;
        let [turns] = loads(&program, TURNS.0, TURNS.1, [13])?;
        let number = *program.located(KIND.0, KIND.1)?.1.get(14)?;
        // The table lies so far behind the start of the exe, which is what is loaded first.
        let (at, code) = program.located(KINDS.0, KINDS.1)?;
        let start = place(at, &code, 17, 17)?;
        let [table] = written(&program, KINDS.0, KINDS.1, [21])?;
        let entry = start + u64::from(u32::from_le_bytes(table)) + 8 * u64::from(number);
        let kind = program.text(u64::from_le_bytes(program.exactly(entry)?))?;
        Some(Self { strewn: Strewn::new([along_x, along_z], wide, rim), turns, kind })
    }

    /// Whether an area of that *kind* gets trees.
    pub fn plants(&self, kind: &str) -> bool {
        kind == self.kind
    }

    /// Whether a tile gets one of which these *quarters* are in the area.
    pub fn is_planted(quarters: [bool; 4]) -> bool {
        quarters.iter().all(|own| *own)
    }

    /// Where on the ground the tree of that *tile* stands: x and z.
    pub fn stands(&self, tile: [i32; 2]) -> [f64; 2] {
        self.strewn.stands(tile)
    }

    /// How a grown tree is turned, for a number from 0 to 1 that chance gives.
    pub fn grown(&self, turn: f64) -> Place {
        let (sin, cos) = (self.turns * turn / 2.0).sin_cos();
        Place { rotation: [0.0, -sin, 0.0, cos], ..Place::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs the installed game: ANNO_117"]
    fn only_whole_tiles_of_a_forest_get_a_tree() {
        let game = Game::open(std::env::var("ANNO_117").unwrap().as_ref()).unwrap();
        let own = Planted::read(&game).unwrap();
        println!("{own:?}");
        assert!(own.plants("Forest") && !own.plants("Meadow") && !own.plants(""));
        assert!(Planted::is_planted([true; 4]) && !Planted::is_planted([true, true, false, true]));
        for tile in (100..300).flat_map(|x| (100..300).map(move |z| [x, z])) {
            let at = own.stands(tile);
            let past = [0, 1].map(|axis| at[axis] - f64::from(tile[axis]));
            assert!(past.iter().all(|own| (0.099..0.901).contains(own)), "{tile:?}: {past:?}");
        }
        assert_eq!(own.grown(0.0).rotation[3], 1.0);
        assert!(own.grown(0.5).rotation[3].abs() < 1e-6, "half a turn");
        assert_eq!(own.grown(0.3).scale, [1.0; 3]);
    }
}
