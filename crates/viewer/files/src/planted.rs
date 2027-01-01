//! The trees that a game plants in a work area (`work_area`), each game by its own rule.
use crate::cfg::Place;
use crate::game::{Game, Which};
use crate::work_area::Tile;
use crate::{planted_117, planted_1800};

/// Where on its tile a tree stands. Both games have that formula, each its own numbers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Strewn {
    /// What x * z is multiplied with, for x and for z.
    by: [f32; 2],
    wide: f32,
    rim: f32,
}

impl Strewn {
    pub fn new(by: [f64; 2], wide: f64, rim: f64) -> Self {
        Self { by: by.map(|own| own as f32), wide: wide as f32, rim: rim as f32 }
    }

    pub fn stands(&self, tile: [i32; 2]) -> [f64; 2] {
        let both = tile[0].wrapping_mul(tile[1]) as f32;
        std::array::from_fn(|axis| {
            let own = both * self.by[axis];
            f64::from((own - own.floor()) * self.wide + (tile[axis] as f32 + self.rim))
        })
    }
}

pub enum Planted {
    Anno1800(planted_1800::Planted),
    Anno117(planted_117::Planted),
}

impl Planted {
    /// None: not found in the exe.
    pub fn read(game: &Game) -> Option<Self> {
        match game.which {
            Which::Anno1800 => planted_1800::Planted::read(game).map(Self::Anno1800),
            Which::Anno117 => planted_117::Planted::read(game).map(Self::Anno117),
        }
    }

    /// Whether an area of that *kind* gets trees at all. Anno 1800: where its region names some.
    pub fn plants(&self, kind: &str) -> bool {
        match self {
            Self::Anno1800(_) => true,
            Self::Anno117(own) => own.plants(kind),
        }
    }

    /// Whether a tree stands on the *tile*, which is number *at* of the session with that *seed*.
    pub fn is_planted(&self, tile: &Tile, at: [i32; 2], percent: Option<f64>, seed: u32) -> bool {
        match self {
            Self::Anno1800(own) => own.is_planted(at, percent.unwrap_or(0.0), seed),
            Self::Anno117(_) => planted_117::Planted::is_planted(tile.quarters),
        }
    }

    /// Where on the ground the tree of that *tile* stands: x and z.
    pub fn stands(&self, tile: [i32; 2]) -> [f64; 2] {
        match self {
            Self::Anno1800(own) => own.stands(tile),
            Self::Anno117(own) => own.stands(tile),
        }
    }

    /// How a tree is turned and how large it is, for two numbers from 0 to 1 that chance gives.
    pub fn grown(&self, chance: [f64; 2]) -> Place {
        match self {
            Self::Anno1800(own) => own.grown(chance),
            Self::Anno117(own) => own.grown(chance[0]),
        }
    }
}
