//! The ropes of a cloth (washing lines, the seams of sails) are strips that face the camera, as the lines of each
//! game's own cloth.fx (gsClothLine of Anno 117, gsLine of Anno 1800).
use crate::game::Game;
use crate::shadow::{find, words};

const EFFECT: &str = "data/shaders/fx/cloth.fx";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ropes {
    pub width: f64,
    /// The fixed part of the width in metres, and how much of it that is; the rest is one pixel.
    pub size: f64,
    pub share: f64,
    /// Each end is longer by so many widths.
    pub longer: f64,
    /// How far the normals of its edges turn, as if it were round.
    pub round: f64,
}

impl Ropes {
    /// None: NOT FOUND, and no rope is drawn.
    pub fn read(game: &Game) -> Option<Self> {
        Self::of(&String::from_utf8_lossy(&game.bytes(EFFECT).ok()?))
    }

    fn of(text: &str) -> Option<Self> {
        let own = words(text);
        let [size, share] = find(&own, "sizeFactor = lerp ( sizeFactor , # , # )")?[..] else { return None };
        Some(Self {
            width: find(&own, "LINE_WIDTH = #")?[0],
            size,
            share,
            longer: find(&own, "stretchWS = # * lineDirWS")?[0],
            round: find(&own, "lerp ( vecNormal , vecUp , # )")?[0],
        })
    }
}
