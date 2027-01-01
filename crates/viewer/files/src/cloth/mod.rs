//! What the files and the exe of a game say about its cloth: flags, sails, awnings and ropes. The steps of the
//! simulation are the same in both games (crate anno_cloth); their numbers, and what is one game's own, are read for
//! each game by itself.
use crate::cfg::{Node, Place};
use crate::game::{Game, Which};
use crate::program::Program;

pub mod collisions;
pub mod furling;
pub mod furling_117;
pub mod furling_1800;
mod marks;
pub mod ropes;
mod rules_117;
mod rules_1800;
pub mod sails_117;
pub mod sails_1800;

pub use collisions::{Kind, Shape};
pub use marks::Marks;

/// The wind of the session on one cloth: a wave that runs over the object, and gusts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blowing {
    /// The wave: its angle in a second, and how many metres of x and z are one unit of it.
    pub drift: f64,
    pub wide: [f64; 2],
    /// From the strength of the wind to what it adds in a step.
    pub scale: f64,
    pub gust: Gust,
    pub share: f64,
}

/// sin(pace * t) to the first power, times sin(beat * t) to the second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gust {
    pub pace: f64,
    pub power: f64,
    pub beat: f64,
    pub beat_power: f64,
}

/// The numbers of a game's exe for a step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rules {
    pub which: Which,
    /// Seconds: a longer picture counts as this one.
    pub longest: f64,
    /// A step that is further from the lengths of its edges begins anew at rest.
    pub reset: f64,
    /// Pulled back when so many times the way to the pin away from it.
    pub slack: f64,
    pub half: f64,
    /// What is left of a correction after 1 / this many seconds.
    pub ease: f64,
    pub ease_rate: f64,
    pub blowing: Blowing,
    /// The wind that a cloth makes for itself: its strength, which is the share of its gusts too.
    pub own: (f64, Gust),
    /// Long pictures have weaker forces: 1 where `fades[0] + fades[1]` seconds are over, `faded` at `fades[0]`.
    pub fades: [f64; 2],
    pub faded: f64,
    /// growth ^ level * share - less.
    pub passes: [f64; 3],
    /// Up to so many passes run that many before the one that measures.
    pub few: [i64; 2],
    /// Whether the limit of all cloths counts one more than runs (Anno 1800).
    pub counts_more: i64,
    /// The longest edge of the finer meshes: that of the first, how much shorter each next is, and how many there are.
    pub edges: [f64; 2],
    pub finest: usize,
    /// A cloth goes to the next one only in one of so many steps.
    pub seldom: usize,
    /// Up to so many metres away the finest one is stepped, and so many further on the coarsest.
    pub away: [f64; 2],
    /// The most that all cloths together may cost: edges times passes.
    pub most: usize,
    /// How far a cloth stays off what it hangs on: at most that, less by the growth on finer levels; and how far
    /// beyond that it is pushed.
    pub margin: [f64; 2],
    pub clear: f64,
    /// The most simulations of one entry without <UniqueSimulation> 1.
    pub shared: usize,
    pub tears: Tears,
    /// What the colours of its mesh say.
    pub marks: Marks,
    /// A cloth that blows by itself does so only up to that damage of its object; above it, it blows in the weather.
    pub own_until: u8,
}

/// How damage frees the pins of a cloth. A pin whose number is below the damage of its object holds nothing. Else it
/// holds a little more after each step: `grows` times as much and `adds`, up to all. The middle of an edge has twice
/// the number of its first end, `most` at the most, and of that the lowest byte.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tears {
    pub grows: f64,
    pub adds: f64,
    pub most: u32,
}

impl Rules {
    /// None: something was NOT FOUND, and cloth hangs still.
    pub fn read(game: &Game) -> Option<Self> {
        let program = Program::open(&game.exe()).ok()?;
        match game.which {
            Which::Anno1800 => rules_1800::read(&program),
            Which::Anno117 => rules_117::read(&program),
        }
    }

    /// How often the edges are pulled in a step on that *level*, with the last pass, which measures.
    pub fn passes(&self, level: usize) -> u32 {
        let [growth, share, less] = self.passes;
        let passes = (growth.powi(level as i32) * share - less) as i64;
        let [few, least] = self.few;
        let plain = match self.which {
            Which::Anno1800 if passes > few => passes - few,
            Which::Anno117 if passes > few => passes - 1,
            _ => least,
        };
        plain.max(0) as u32 + 1
    }

    /// The level of a cloth so *far* away, that times how much the camera's angle brings it nearer (*scale*; 1800:
    /// 0x141d88562, 117: 0x14acf73ed). The higher, the finer.
    pub fn level(&self, far: f64, scale: f64) -> usize {
        let [near, span] = self.away;
        ((1.0 - ((far - near) * scale / span).clamp(0.0, 1.0)) * self.finest as f64) as usize
    }

    /// The longest edge of each finer mesh, the coarsest first.
    pub fn limits(&self) -> Vec<f64> {
        (0..self.finest).map(|step| self.edges[0] / self.edges[1].powi(step as i32)).collect()
    }
}

/// What a CLOTH entry says of its cloth.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sheet {
    pub gravity: f64,
    pub wind: f64,
    /// Radians around its own y, and whether it can blow that way by itself.
    pub direction: f64,
    pub is_let: bool,
    /// It does (`sails_117`, `sails_1800`).
    pub blows_itself: bool,
    /// Anno 1800: it is being taken in or let out.
    pub furls: Option<furling::Furling>,
    /// Its pieces share a few simulations (no <UniqueSimulation> 1), and none of them tears.
    pub shares: bool,
    /// Damage of its object tears it off. Anno 117 wants <DamageTearingEnabled> as well.
    pub tears: bool,
    /// What it hangs on, as seen from the cloth.
    pub shapes: Vec<Shape>,
    /// What was named and left out.
    pub left_out: Vec<String>,
}

impl Sheet {
    /// *stands*: where the entry stands in its file.
    pub(crate) fn of(root: &Node, entry: &Node, stands: &Place, raised: u32, which: Which) -> Self {
        let number = |name: &str, usual: f64| entry.number(name).unwrap_or(usual);
        let (shapes, left_out) = collisions::of(root, entry, stands, raised);
        // 1800 asks for it at 0x141c90d62 and 0x141c92461, and it is off when nothing is said (0x141c93247). Each CLOTH
        // that Anno 117 ships says it.
        let is_alone = number("uniquesimulation", 0.0) == 1.0;
        let tears = which == Which::Anno1800 || number("damagetearingenabled", 0.0) == 1.0;
        Self {
            gravity: number("gravity", 0.0),
            wind: number("windstrength", 1.0),
            direction: number("localwinddirection", 0.0),
            is_let: number("allowlocalwind", 0.0) == 1.0,
            blows_itself: false,
            furls: None,
            shares: !is_alone,
            tears: is_alone && tears,
            shapes,
            left_out,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 0x146324384 and 0x146324468 of the exe of 117; in 1800 what 0x141d88483 and 0x141d88490 load.
    #[test]
    #[ignore = "needs the games"]
    fn the_numbers_of_both_games_are_read() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let own = Rules::read(&game).expect("the numbers of cloth");
            assert_eq!((own.away, own.finest), ([20.0, 60.0], 7), "{folder}");
            let tears = [own.tears.grows, own.tears.adds, f64::from(own.tears.most)];
            let near = |(a, b): (&f64, &f64)| (a - b).abs() < 1e-6;
            assert!(tears.iter().zip(&[1.01, 0.001, 257.0]).all(near), "{folder} {tears:?}");
            assert_eq!((own.shared, own.own_until), (3, 220), "{folder}");
            assert_eq!([own.level(20.0, 1.0), own.level(50.0, 1.0), own.level(80.0, 1.0)], [7, 3, 0]);
        }
    }
}
