//! How Anno 1800 plants the trees of a work area (`work_area`): which tiles get one, where on its
//! tile it stands, and what chance decides. Read in its exe on 2026-12-28; found again by the
//! bytes below. Anno 117 does it otherwise (`planted_117`).
//!
//! A tile is counted by its corner (x, z), whole numbers over the whole session. All of the hash
//! is whole numbers of 32 bits that overflow:
//! - It gets a tree if `hash % 100 < PlantPercent` (0x140d5dc4b, in the function that counts the
//!   ground of a woodcutter): h = seed * 45247 + (x << 16) + z; h += !(h << 15); h ^= h >> 10;
//!   h *= 9; h ^= h >> 6; h += !(h << 11); h ^= h >> 16. The seed belongs to the session.
//! - It stands at x + 0.1 + 0.8 * frac(x * z * 0.1234) and z + 0.1 + 0.8 * frac(x * z * 0.4321)
//!   (0x1408d6380), so never on the rim of its tile.
//! - By chance, each as likely as any other (0x1408d4e50): which object of the region's asset, how
//!   it is turned about its height, 0 to 2 pi, and how large it is, 0.75 to 1 of its size, for one
//!   that stands there from the beginning. One just planted begins at 0 and grows.
use crate::cfg::Place;
use crate::game::{Game, Which};
use crate::operands::{loads, written};
use crate::planted::Strewn;
use crate::program::Program;

const HASH: (u64, &str) = (
    0x1_40D5_DC4B,
    "698894000000????????f30f2cc1c1e01003c8f30f2cc203c88bc1c1e00ff7d003c88bc1c1e80a33c18d0cc08bc1\
     c1e80633c88bc1c1e00bf7d003c88bc1c1e81033c8b81f85eb51f7e1c1ea056bc2642bc8413bc87305",
);
const STANDS: (u64, &str) = (
    0x1_408D_642B,
    "f3440f590d????????f3440f5905????????410f28c0e8????????f3440f5cc00f57c0f3410f2ac6\
     f3440f5905????????f30f5805????????",
);
const TURNS: (u64, &str) = (0x1_408D_503D, "f30f1015????????0f57c9498bcce8????????");
const SIZES: (u64, &str) = (0x1_408D_5113, "f30f1015????????f30f100d????????498bcce8????????");

/// The numbers of the exe.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Planted {
    seed_by: u32,
    strewn: Strewn,
    turns: f64,
    sizes: [f64; 2],
}

impl Planted {
    /// None: another game, or not found in the exe.
    pub fn read(game: &Game) -> Option<Self> {
        if game.which != Which::Anno1800 {
            return None;
        }
        let program = Program::open(&game.exe()).ok()?;
        let [seed_by] = written(&program, HASH.0, HASH.1, [6])?;
        let [along_z, along_x, wide, rim] = loads(&program, STANDS.0, STANDS.1, [9, 18, 49, 57])?;
        let [turns] = loads(&program, TURNS.0, TURNS.1, [8])?;
        let [most, least] = loads(&program, SIZES.0, SIZES.1, [8, 16])?;
        Some(Self {
            seed_by: u32::from_le_bytes(seed_by),
            strewn: Strewn::new([along_x, along_z], wide, rim),
            turns,
            sizes: [least, most],
        })
    }

    /// Whether the *tile* gets a tree, in a session with that *seed*.
    pub fn is_planted(&self, [x, z]: [i32; 2], percent: f64, seed: u32) -> bool {
        let own = seed.wrapping_mul(self.seed_by).wrapping_add((x as u32) << 16);
        let own = own.wrapping_add(z as u32);
        let own = own.wrapping_add(!(own << 15));
        let own = (own ^ (own >> 10)).wrapping_mul(9);
        let own = own ^ (own >> 6);
        let own = own.wrapping_add(!(own << 11));
        // The game has PlantPercent as a whole number.
        ((own ^ (own >> 16)) % 100) < percent.max(0.0) as u32
    }

    /// Where on the ground the tree of that *tile* stands: x and z.
    pub fn stands(&self, tile: [i32; 2]) -> [f64; 2] {
        self.strewn.stands(tile)
    }

    /// How a tree is turned and how large it is, for two numbers from 0 to 1 that chance gives.
    pub fn grown(&self, [turn, size]: [f64; 2]) -> Place {
        let (sin, cos) = (self.turns * turn / 2.0).sin_cos();
        let [least, most] = self.sizes;
        let scale = [least + (most - least) * size; 3];
        Place { rotation: [0.0, -sin, 0.0, cos], scale, ..Place::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs the installed game: ANNO_1800"]
    fn trees_stand_on_their_tiles_as_densely_as_the_region_says() {
        let game = Game::open(std::env::var("ANNO_1800").unwrap().as_ref()).unwrap();
        let own = Planted::read(&game).unwrap();
        println!("{own:?}");
        let tiles = || (100..300).flat_map(|x| (100..300).map(move |z| [x, z]));
        for percent in [0.0, 40.0, 80.0, 100.0] {
            let many = tiles().filter(|&tile| own.is_planted(tile, percent, 0)).count();
            let share = many as f64 / 400.0;
            println!("{percent} %: {share:.2}");
            assert!((share - percent).abs() < 2.0, "{percent}: {share}");
        }
        for tile in tiles() {
            let at = own.stands(tile);
            let past = [0, 1].map(|axis| at[axis] - f64::from(tile[axis]));
            assert!(past.iter().all(|own| (0.099..0.901).contains(own)), "{tile:?}: {past:?}");
        }
        let (small, large) = (own.grown([0.0, 0.0]), own.grown([0.5, 1.0]));
        assert!(small.scale[0] < large.scale[0] && small.rotation[3] == 1.0);
        assert!(large.rotation[3].abs() < 1e-6, "half a turn: {:?}", large.rotation);
    }
}
