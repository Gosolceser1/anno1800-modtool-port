//! The numbers and tables by which Anno 1800 lays the rows of a farm's vehicles and says where they
//! may drive (`rust/app/src/farm_rows.rs` and `farm_drivers.rs` work with them). Each is taken from
//! the instruction that uses it, all read in the exe on 2026-12-30.
use crate::operands::{loads, pointed, written};
use crate::program::Program;

/// Take the shares of all the ground and of the farm: the free ground begins nearest to there.
const MIDDLES: (u64, &str) = (0x1_40EF_9547, "f30f1035????????f30f103d????????f3440f1005????????");
/// Takes the width of the strip that an object frees which names no outlines.
const STRIP: (u64, &str) = (0x1_40CA_B0B2, "f30f1035????????f30f58c6f30f114534");
/// Take the side of a quarter and half of it, by which the places of the quarters are counted.
const QUARTER: (u64, &str) = (0x1_40BE_BF9F, "f3440f1035????????410f2ec6");
const EIGHTH: (u64, &str) = (0x1_40BE_BFE7, "f3440f103d????????f3410f58df");
/// Take the middle of a tile, and how far a row ends beside it where only one more quarter is free.
const ENDS: (u64, &str) = (0x1_40BE_D0A2, "f3440f101d????????f3440f1025????????488b5db0");
/// Takes how much the way to the first end of a row counts, below nothing.
const NEARER: (u64, &str) = (0x1_40BE_C83B, "f30f1035????????4c8d85300100004183f964");
/// Works out what a row costs that is not beside the one before it: a number is added, and two
/// `lea` make of it `(1 + 4) * 2` times as much.
const APART: (u64, &str) = (0x1_40BE_C9A2, "418d47??8d14??8d1c??418bf1");
/// Multiplies what lies between two rows, against the way.
const ACROSS: (u64, &str) = (0x1_40BE_CA34, "69d3????????2bd0f30f2cc4");
/// The shortest rows that go at any rate, and the length from which on none goes.
const SHORT: (u64, &str) = (0x1_40BE_CD17, "41bf????????488d45c0488b5dc0");
const LONG: (u64, &str) = (0x1_40BE_CCA9, "41bc????????7466410f100a");
/// Compare the rows and the tiles that are left with the fewest that have to stay.
const STAY: (u64, &str) = (0x1_40BE_CD87, "83fa??7c154183f9??7c0f41ffc7");
/// Take the way back of each way, and the step of each, from tables of the exe.
const BACK: (u64, &str) = (0x1_40BE_D7E4, "0fb68408????????0fb6c8488d05");
const WAYS: (u64, &str) = (0x1_40BE_D7F6, "488b84c8????????48894590488b54cd70");
/// Take the two quarters at the side of each way: first one of each, then the other.
const SIDES: (u64, &str) = (
    0x1_40BE_D04E,
    "660f6f05????????f30f7f4570660f6f0d????????f30f7f8d80000000\
     660f6f05????????f30f7f8590000000660f6f0d????????f30f7f8da0000000",
);
/// Take the quarters of a tile in the order in which a free one is looked for.
const ORDER: (u64, &str) = (
    0x1_40BE_DD8B,
    "660f6f05????????660f7f85b0000000660f6f0d????????660f7f8dc0000000\
     660f6f05????????660f7f85d0000000660f6f0d????????660f7f8de0000000\
     660f6f05????????660f7f85f0000000660f6f0d????????660f7f8d00010000\
     660f6f05????????660f7f8510010000660f6f0d????????660f7f8d20010000",
);

/// A quarter of a tile, or a step, along x and z.
pub type Two = [i32; 2];

/// All of it; lengths in tiles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lays {
    /// Where the free ground begins: so much of the middle of the farm, and of that of it all.
    pub farm: f64,
    pub all: f64,
    pub strip: f64,
    pub quarter: f64,
    pub eighth: f64,
    /// From a corner of a tile to its middle.
    pub half: f64,
    /// So far from the middle a row ends with one free quarter less.
    pub nearly: f64,
    /// The cost of a row: the way to its first end so many times,
    pub nearer: i32,
    /// what is between the rows so many times,
    pub across: i32,
    /// and where it is not beside the one before, `(rows between + apart) * apart_times` more of it.
    pub apart: i32,
    pub apart_times: i32,
    /// Rows up to `short` tiles go, and longer ones below `long`, while so many rows and tiles stay.
    pub short: i32,
    pub long: i32,
    pub rows: i32,
    pub tiles: i32,
    /// The step of each way, and which one leads back.
    pub ways: [Two; 4],
    pub back: [usize; 4],
    /// The two quarters of a tile at its side of each way.
    pub sides: [[Two; 2]; 4],
    /// The quarters of a tile in the order in which a free one is looked for. The game
    /// has [2, 1] twice and [2, 2] not at all: a tile with nothing else free has no point.
    pub order: [Two; 16],
}

/// Four numbers of four bytes each: two quarters.
fn two(own: [u8; 16]) -> [Two; 2] {
    let one = |at: usize| i32::from_le_bytes(std::array::from_fn(|byte| own[4 * at + byte]));
    [[one(0), one(1)], [one(2), one(3)]]
}

/// What an address with an index is multiplied with.
fn times(index: u8) -> i32 {
    1 << (index >> 6)
}

impl Lays {
    pub(super) fn read(program: &Program) -> Option<Self> {
        let four = |(at, code): (u64, &str), place: usize| {
            Some(i32::from_le_bytes(written(program, at, code, [place])?[0]))
        };
        let table = |own: (u64, &str)| Some(program.base + u64::from(four(own, 4)? as u32));
        let [all, farm] = loads(program, MIDDLES.0, MIDDLES.1, [8, 16])?;
        let [strip] = loads(program, STRIP.0, STRIP.1, [8])?;
        let [quarter] = loads(program, QUARTER.0, QUARTER.1, [9])?;
        let [eighth] = loads(program, EIGHTH.0, EIGHTH.1, [9])?;
        let [half, nearly] = loads(program, ENDS.0, ENDS.1, [9, 18])?;
        let [nearer] = loads(program, NEARER.0, NEARER.1, [8])?;
        let (_, apart) = program.located(APART.0, APART.1)?;
        let (_, stay) = program.located(STAY.0, STAY.1)?;
        let steps = table(WAYS)?;
        let mut ways = [[0; 2]; 4];
        for (own, at) in ways.iter_mut().zip([0, 8, 16, 24]) {
            let read = program.exactly::<8>(steps + at)?;
            *own = [0, 4].map(|at| i32::from_le_bytes(std::array::from_fn(|byte| read[at + byte])));
        }
        let back = program.exactly::<4>(table(BACK)?)?.map(usize::from);
        let (at, code) = program.located(SIDES.0, SIDES.1)?;
        let ends = [8, 21, 37, 53];
        let mut sides = [[[0; 2]; 2]; 4];
        for (number, own) in ends.iter().enumerate() {
            // Of one table the near and the far ones follow each other, so each fills two ways.
            for (way, quarter) in two(pointed(program, at, &code, *own, *own)?).iter().enumerate() {
                sides[(number * 2 + way) % 4][number / 2] = *quarter;
            }
        }
        let (at, code) = program.located(ORDER.0, ORDER.1)?;
        let mut order = [[0; 2]; 16];
        for (number, own) in order.chunks_mut(2).enumerate() {
            let end = 16 * number + 8;
            own.copy_from_slice(&two(pointed(program, at, &code, end, end)?));
        }
        let found = Self {
            farm,
            all,
            strip,
            quarter,
            eighth,
            half,
            nearly,
            nearer: -nearer as i32,
            across: four(ACROSS, 2)?,
            apart: apart[3].into(),
            apart_times: (1 + times(apart[6])) * times(apart[9]),
            short: four(SHORT, 2)?,
            long: four(LONG, 2)?,
            rows: stay[2].into(),
            tiles: stay[8].into(),
            ways,
            back,
            sides,
            order,
        };
        found.back.iter().all(|own| *own < 4).then_some(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_has_two_quarters_in_sixteen_bytes() {
        let own = [1, 0, 0, 0, 2, 0, 0, 0, 255, 255, 255, 255, 3, 0, 0, 0];
        assert_eq!(two(own), [[1, 2], [-1, 3]]);
        assert_eq!([0x80, 0x53, 0x00].map(times), [4, 2, 1]);
    }

    #[test]
    #[ignore = "needs the installed games: ANNO_GAMES"]
    fn the_exe_says_how_rows_lie() {
        let games = std::env::var("ANNO_GAMES").unwrap();
        let game = crate::game::Game::open(games.split(';').next().unwrap().as_ref()).unwrap();
        let own = Lays::read(&Program::open(&game.exe()).unwrap()).unwrap();
        println!("{own:?}");
        assert!((own.farm + own.all - 1.0).abs() < 1e-6);
        assert!(own.order.iter().flatten().all(|own| (0..4).contains(own)));
        for way in 0..4 {
            let (step, back) = (own.ways[way], own.ways[own.back[way]]);
            assert_eq!([step[0] + back[0], step[1] + back[1]], [0, 0]);
            // Both quarters lie at the side of the tile to which the way leads.
            let edge = |own: Two| [0, 1].map(|at| [0, 3][usize::from(step[at] > 0)] == own[at]);
            let axis = usize::from(step[0] == 0);
            assert!(own.sides[way].iter().all(|own| edge(*own)[axis]), "{way}");
        }
    }
}
