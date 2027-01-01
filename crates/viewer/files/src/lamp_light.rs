//! How a LIGHT entry of a .cfg (`lamps::Lamp`) lights the surfaces around it: the twin of app/lamp_rules_1800.py,
//! app/lamp_rules_117.py and of the lights in app/scene_markers.py. Each game has numbers and formulas of its own
//! (`lamp_light_1800`, `lamp_light_117`); here is what the lines of both do with them.
//!
//! Not lit yet, though decoded (docs/anno117/engine/data-loading-speed.md, "E13"): lamps of Anno 117 that shine with an
//! area (Type 5, 6 and 8), 94 of the 6,683 that are shipped, all
//! of them in the light files of the portraits and in stone_henge_mold_01.cfg.
use crate::game::{Game, Which};
use crate::lamps::Lamp;
use crate::shadow::{find, words};
use crate::{lamp_light_117, lamp_light_1800};

const CLUSTERS: &str = "data/shaders/include/functions_light.fxh";
const SPOT: u32 = 2;

pub enum Rules {
    Anno1800(lamp_light_1800::Rules),
    Anno117(lamp_light_117::Rules),
}

/// Where a lamp is now, and what its gates let through (`gate::through`).
#[derive(Clone, Copy, Debug)]
pub struct Now {
    pub seconds: f64,
    pub place: [f64; 3],
    /// Where a spot shines to, of length 1.
    pub aim: [f64; 3],
    pub color: [f64; 4],
    pub scale: f64,
}

/// What the shader takes of a lamp.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shining {
    pub place: [f64; 3],
    pub reach: f64,
    pub color: [f64; 3],
    pub falloff: f64,
    /// From what is lit to the lamp, as `SpotLight::Direction`; 0 for one that shines to all sides.
    pub back: [f64; 3],
    /// The cosine of the outer half angle, and 1 / (that of the inner one - it): Phi and Delta. 0, 0: no spot.
    pub cone: [f64; 2],
}

impl Rules {
    /// Err: what was not found; then no lamp shines.
    pub fn read(game: &Game) -> Result<Self, String> {
        Ok(match game.which {
            Which::Anno1800 => Self::Anno1800(lamp_light_1800::read(game)?),
            Which::Anno117 => Self::Anno117(lamp_light_117::read(game)?),
        })
    }

    /// Whether *lamp* lights surfaces, and in a way that is known here.
    pub fn knows(lamp: &Lamp) -> bool {
        lamp.kind == 0 || lamp.kind == SPOT
    }

    /// How far *lamp* is from its place now. Only the lamps of Anno 117 sway: 1800's exe knows no AnimateOffset.
    pub fn swayed(&self, lamp: &Lamp, seconds: f64) -> [f64; 3] {
        match self {
            Self::Anno1800(_) => [0.0; 3],
            Self::Anno117(rules) => rules.swayed(lamp, seconds),
        }
    }

    /// None: it does not shine now.
    pub fn shining(&self, lamp: &Lamp, now: &Now) -> Option<Shining> {
        self.of(lamp, now).filter(|own| own.color.iter().any(|&own| own > 0.0))
    }

    /// What the shadow of *lamp* is drawn with; it can be dark now. None: it casts none. Only Anno 117 has such shadows,
    /// the shaders of Anno 1800 know of none for a lamp.
    pub fn casting(&self, lamp: &Lamp, now: &Now) -> Option<Shining> {
        let Self::Anno117(rules) = self else { return None };
        self.of(lamp, now).filter(|_| rules.casts(lamp, tint(lamp, now), now.scale))
    }

    fn of(&self, lamp: &Lamp, now: &Now) -> Option<Shining> {
        if !lamp.lights_surfaces || !Self::knows(lamp) {
            return None;
        }
        let tint = tint(lamp, now);
        let (reach, color, falloff) = match self {
            Self::Anno1800(rules) => (
                rules.reach(lamp, now.scale),
                rules.color(lamp, tint, now.seconds),
                rules.falloff(lamp),
            ),
            // Its shader has a falloff of its own.
            Self::Anno117(rules) => {
                (rules.reach(lamp, now.scale), rules.color(lamp, tint, now.seconds), 0.0)
            }
        };
        if reach <= 0.0 {
            return None;
        }
        let spot = lamp.kind == SPOT;
        let [inner, outer] = lamp.cone.map(f64::cos);
        Some(Shining {
            place: now.place,
            reach,
            color,
            falloff,
            // PROVEN: a spot shines along its own -y (1800 0x141ca1f9b, 117 0x14232fb28), and what surfaces get is
            // that turned round (1800 0x141d8e911, 117 0x142585533). No exe keeps the two cosines apart; we do.
            back: if spot { now.aim.map(|own| -own) } else { [0.0; 3] },
            cone: if spot { [outer, 1.0 / (inner - outer).max(1e-4)] } else { [0.0; 2] },
        })
    }
}

/// What a lamp leaves in the air: its reach, the colour of that, its own colour, and how fast it falls off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InAir {
    pub reach: f64,
    pub color: [f64; 3],
    pub own: [f64; 3],
    pub falloff: f64,
}

impl Rules {
    /// *share*: `VolumeRules::share`. None: nothing now.
    pub fn in_air(&self, lamp: &Lamp, now: &Now, share: f64) -> Option<InAir> {
        let tint = tint(lamp, now);
        // The colour that surfaces get, without what only that is multiplied by.
        let (reach, color, factor, falloff) = match self {
            Self::Anno1800(rules) => (
                rules.reach(lamp, now.scale),
                rules.color(lamp, tint, now.seconds),
                rules.surface,
                rules.falloff(lamp),
            ),
            Self::Anno117(rules) => (
                rules.reach(lamp, now.scale),
                rules.color(lamp, tint, now.seconds),
                rules.upload,
                lamp.falloff,
            ),
        };
        if reach <= 0.0 || factor <= 0.0 || color.iter().all(|&own| own <= 0.0) {
            return None;
        }
        let own = color.map(|own| own / factor);
        Some(InAir { reach, color: own.map(|own| own * share), own, falloff })
    }
}

fn tint(lamp: &Lamp, now: &Now) -> [f64; 4] {
    std::array::from_fn(|own| lamp.tint[own] * now.color[own])
}

/// Into how many cells along x, y and z the game sorts its lamps; None: NOT FOUND.
pub fn cells(game: &Game) -> Option<[usize; 3]> {
    let bytes = game.bytes(CLUSTERS).ok()?;
    let words = words(&String::from_utf8_lossy(&bytes));
    let count = |axis: &str| {
        find(&words, &format!("NUM_LIGHT_CLUSTERS_{axis} #")).map(|own| own[0] as usize)
    };
    Some([count("X")?, count("Y")?, count("Z")?])
}

/// The colour of the graph of *lamp* at that second; None: it has none.
pub(crate) fn graph(lamp: &Lamp, seconds: f64) -> Option<[f64; 3]> {
    let (first, last) = (lamp.graph.first()?, lamp.graph.last()?);
    if lamp.graph.len() < 2 || lamp.graph_seconds <= 0.0 {
        return None;
    }
    let at = (seconds / lamp.graph_seconds).rem_euclid(1.0);
    let of = |own: &(f64, [f64; 4])| [own.1[0], own.1[1], own.1[2]];
    if at < first.0 || at >= last.0 {
        return Some(of(last)); // the exe leaves what it had: the last one
    }
    let pair = lamp.graph.windows(2).find(|pair| pair[0].0 <= at && at < pair[1].0)?;
    let (from, to, share) =
        (of(&pair[0]), of(&pair[1]), (at - pair[0].0) / (pair[1].0 - pair[0].0));
    Some(std::array::from_fn(|own| from[own] + (to[own] - from[own]) * share))
}

#[cfg(test)]
pub(crate) fn lamp() -> Lamp {
    Lamp {
        name: String::new(),
        cfg: String::new(),
        entry: 0,
        kind: 0,
        color: [0.5, 0.25, 1.0, 2.0],
        tint: [1.0; 4],
        range: 3.0,
        falloff: 4.0,
        cone: [0.0, 0.0],
        casts_shadows: false,
        lights_surfaces: true,
        volume: 0.0,
        base_offset: 0.0,
        volume_picture: None,
        has_flare: false,
        graph: Vec::new(),
        graph_seconds: 2.0,
        more: None,
        place: Default::default(),
        hung: Vec::new(),
        gates: Vec::new(),
        turns: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_graph_goes_from_key_to_key_and_begins_again() {
        let mut own = lamp();
        assert_eq!(graph(&own, 0.0), None);
        own.graph =
            vec![(0.0, [0.0, 0.0, 0.0, 1.0]), (0.5, [1.0, 2.0, 4.0, 1.0]), (0.75, [8.0; 4])];
        assert_eq!(graph(&own, 0.5), Some([0.5, 1.0, 2.0]));
        assert_eq!(graph(&own, 2.5), Some([0.5, 1.0, 2.0]));
        assert_eq!(graph(&own, 1.8), Some([8.0; 3]));
    }
}
