//! How long a cart takes from one building to the other, in both games, each read in its own exe on
//! 2026-12-29:
//!
//! `seconds = whole((C + added) / speed * 1000) / 1000 + more`, all in thousandths; none when
//! `C + added` is next to nothing. *C*: what the way costs, a tile of road 1 / its factor; *speed*:
//! the `TransporterSpeed` of the cart; *added*: 2 tiles, *more*: 1 s.
//!
//! - Anno 1800, when a factory makes its connection to who takes the good: 0x140d4e9af..0x140d4e9ed
//!   (the 2 is there 1 * 2). The factor of a road is `Street/SpeedFactor`.
//! - Anno 117: 0x14d2adfe0 is the formula, 0x14371c054 hands over the 2. The factor of a road is
//!   `Street/LogicisticSpeedFactor` (so it is written there).
//!
//! The cart is drawn at the share of its way that is the share of this time (Anno 1800:
//! 0x14188e550, Anno 117: 0x143e4c901), so this, and not `TransporterSpeed`, is what one sees.
//! Used for the carts of a production chain (`rust/app/src/chain_carts.rs`).
use crate::game::{Game, Which};
use crate::inherited;
use crate::operands::{loads, written};
use crate::program::Program;

/// Makes the time of a way in Anno 1800: 1, 2 and 1000 are loaded, the last number is written.
const MAKES_1800: (u64, &str) = (
    0x1_40D4_E9AF,
    "f30f1015????????f30f5915????????f30f5817f30f100d????????0f2fca7205418bfdeb18f30f5ed0\
     f30f5915????????f3480f2cfa4881c7????????",
);
/// The same in Anno 117: 1 and 1000 are loaded.
const MAKES_117: (u64, &str) = (
    0x1_4D2A_DFE0,
    "c5f857c0c4c17a2ac0c5fa5915????????c5ea585910c5fa1005????????c5f82fc3720331c0c3c5e25ec1\
     c5fa5905????????c4e1fa2cc04805????????c3",
);
/// Hands over there how many tiles are added.
const ADDS_117: (u64, &str) = (0x1_4371_C054, "41b8????????c5f828c8498bcee8");

/// The numbers of that formula.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WayTimes {
    /// Tiles.
    added: f64,
    /// Thousandths of a second: in a second, and besides.
    second: f64,
    more: f64,
    /// The factor of a road that says none of its own: the one that is built first.
    road: f64,
}

impl WayTimes {
    /// Err: NOT FOUND, and what.
    pub fn read(game: &Game) -> Result<Self, String> {
        let program = Program::open(&game.exe())?;
        let whole = |own: [u8; 4]| f64::from(i32::from_le_bytes(own));
        let found = || match game.which {
            Which::Anno1800 => {
                let (at, code) = MAKES_1800;
                let [one, two, second] = loads(&program, at, code, [8, 16, 50])?;
                let [more] = written(&program, at, code, [58])?;
                Some((one * two, second, whole(more)))
            }
            Which::Anno117 => {
                let (at, code) = MAKES_117;
                let [one, second] = loads(&program, at, code, [17, 51])?;
                let [more] = written(&program, at, code, [58])?;
                let [added] = written(&program, ADDS_117.0, ADDS_117.1, [2])?;
                Some((one * whole(added), second, whole(more)))
            }
        };
        let (added, second, more) = found().ok_or("NOT FOUND: how long a cart is on its way")?;
        let factor = match game.which {
            Which::Anno1800 => "speedfactor",
            Which::Anno117 => "logicisticspeedfactor",
        };
        let road = || {
            let all = inherited::defaults(game)?;
            let own = inherited::default(&all, "defaultvalues", "street")?;
            own.value(factor).trim().parse::<f64>().ok().filter(|own| *own > 0.0)
        };
        let road = road().ok_or("NOT FOUND: how fast one goes on a road")?;
        Ok(Self { added, second, more, road })
    }

    /// The seconds for so many *tiles* of road at that `TransporterSpeed`.
    pub fn seconds(&self, tiles: f64, speed: f64) -> f64 {
        let costs = tiles / self.road + self.added;
        ((costs / speed * self.second).trunc() + self.more) / self.second
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_way_takes_as_long_as_the_formula_says() {
        let own = WayTimes { added: 2.0, second: 1000.0, more: 1000.0, road: 1.0 };
        assert_eq!(own.seconds(20.0, 0.7), 32.428);
        assert_eq!(WayTimes { road: 2.0, ..own }.seconds(20.0, 1.0), 13.0);
    }

    #[test]
    #[ignore = "needs the installed games: ANNO_GAMES"]
    fn both_games_have_the_numbers() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let own = WayTimes::read(&game).unwrap();
            println!("WAYS {:?} {own:?}", game.which);
            assert_eq!(own, WayTimes { added: 2.0, second: 1000.0, more: 1000.0, road: 1.0 });
        }
    }
}
