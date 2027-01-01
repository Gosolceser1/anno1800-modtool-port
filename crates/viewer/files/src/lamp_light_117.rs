//! How far and how bright Anno 117's lamps shine. PROVEN: the reader of an entry (0x1423311c0) multiplies the colour by
//! its strength (0x1423317be). The update (0x14232f890) multiplies it by the tint, raises it to a power (0x14232fd41),
//! and multiplies by the strength once more, by LightFactor and by the strength of the tint (0x14232fdaf). It ends the
//! reach at sqrt(area * strength * LightFactor / LightFalloffEps) (0x142330342); a lamp without an area counts as 1.
//! The upload (0x142584ec0) multiplies the colour for the surfaces and leaves out what is darker than a limit.
//! With a graph all that is skipped (0x14232fd33): 0x142330490 mixes two keys, raises that to the same power and
//! multiplies by strength, LightFactor and the strength of the tint (0x14233074f); colour and tint do not count.
//! Whether it casts a shadow is asked in the update as well: it has to have any light (0x14232fe18, against the 0 of
//! 0x14232fca7), to reach further than a limit (0x1423303b3), and its entry has to say so (0x1423303bd). The switch that
//! lets all of them cast (+0x125 of the manager) is off (0x142589b32). Who casts none loses its map at once (0x14247d7f6).
//! Range is no end of the light: it only makes the size (0x14232fade) by which far lamps are left out (0x1425852aa).
use crate::daylight::Document;
use crate::game::{Game, Which};
use crate::lamp_light::graph;
use crate::lamps::Lamp;
use crate::operands::{loads, pointed};
use crate::program::Program;

const GLOBALS: &str = "data/base/config/engine/globals.xml";
const POWER: (u64, &str) = (0x1_4232_FD41, "c5fa103d????????c5fa114358c5e2598db0000000");
const UPLOAD: (u64, &str) = (0x1_4258_510E, "c5fa1005????????c52259c0c5aa59f8c5b259f0");
const LEAST: (u64, &str) = (0x1_4233_03B3, "c5f92f05????????7622");
// Each a `vaddss` in front of a sine: 0x1423307a0 moves a lamp along the axes of the world.
const AHEAD: (u64, &str) = (
    0x1_4233_08A3,
    "c5c25805????????c5fa1117e8????????c5c8c6ce55c5fa59c1c5fa584f04c5c25805????????c5fa114f04",
);
const DARKEST: (u64, &str) = (0x1_4258_50EF, "c5fa100d????????c5f82fca0f87");

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rules {
    pub power: f64,
    pub upload: f64,
    /// Red, green and blue together at or below this are no light.
    pub darkest: f64,
    /// Who reaches no further casts no shadow.
    pub least: f64,
    /// LightFactor and LightFalloffEps of globals.xml.
    pub factor: f64,
    pub weakest: f64,
    /// How far the sway along y and along z is ahead of the one along x.
    pub ahead: [f64; 2],
}

/// Err: what was not found.
pub fn read(game: &Game) -> Result<Rules, String> {
    if game.which != Which::Anno117 {
        return Err("these are the lamps of Anno 117".into());
    }
    let program = Program::open(&game.exe())?;
    let number = |(at, code): (u64, &str)| {
        let found = loads(&program, at, code, [8]).map(|[own]| own);
        found.ok_or_else(|| format!("a number of the lamps in Anno117.exe, at {at:#x}"))
    };
    let globals = Document::read(game, GLOBALS).map_err(|missing| missing.join(", "))?;
    let least = || {
        let (at, code) = program.located(LEAST.0, LEAST.1)?;
        Some(f64::from_le_bytes(pointed(&program, at, &code, 8, 8)?)) // vcomisd: a double
    };
    Ok(Rules {
        ahead: loads(&program, AHEAD.0, AHEAD.1, [8, 39]).ok_or("how lamps sway in Anno117.exe")?,
        least: least().ok_or("the reach from which lamps cast shadows in Anno117.exe")?,
        power: number(POWER)?,
        upload: number(UPLOAD)?,
        darkest: number(DARKEST)?,
        factor: globals.number("lightfactor").ok_or("LightFactor in globals.xml")?,
        weakest: globals.number("lightfalloffeps").ok_or("LightFalloffEps in globals.xml")?,
    })
}

impl Rules {
    /// How far a lamp is from its place, along the axes of the world.
    pub fn swayed(&self, lamp: &Lamp, seconds: f64) -> [f64; 3] {
        let Some(more) = lamp.more.filter(|own| own.sway.iter().any(|&far| far != 0.0)) else {
            return [0.0; 3];
        };
        let phase = seconds * more.sway_speed;
        let [y, z] = self.ahead.map(|own| phase + own);
        [more.sway[0] * phase.sin(), more.sway[1] * y.sin(), more.sway[2] * z.sin()]
    }

    pub fn reach(&self, lamp: &Lamp, scale: f64) -> f64 {
        scale * (lamp.color[3].max(0.0) * self.factor / self.weakest).sqrt()
    }

    /// Whether a lamp with that *tint* casts a shadow. With a graph only the tint is asked for light, as the colours are
    /// mixed later (0x14232fd33): one that is dark for a moment keeps its map.
    pub fn casts(&self, lamp: &Lamp, tint: [f64; 4], scale: f64) -> bool {
        let [r, g, b, strength] = lamp.color;
        let own =
            if lamp.graph.is_empty() { [r, g, b].map(|own| own * strength) } else { [1.0; 3] };
        let has_light = tint[3] > 0.0 && (0..3).any(|at| own[at] * tint[at] > 0.0);
        has_light && lamp.casts_shadows && self.reach(lamp, scale) > self.least
    }

    /// What the surfaces get.
    pub fn color(&self, lamp: &Lamp, tint: [f64; 4], seconds: f64) -> [f64; 3] {
        let [r, g, b, strength] = lamp.color;
        let base = graph(lamp, seconds)
            .unwrap_or_else(|| std::array::from_fn(|at| [r, g, b][at] * strength * tint[at]));
        let own = base.map(|own| own.max(0.0).powf(self.power) * strength * self.factor * tint[3]);
        if own.iter().sum::<f64>() <= self.darkest {
            return [0.0; 3];
        }
        own.map(|own| own * self.upload)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lamp_light::lamp;

    #[test]
    fn the_strength_counts_before_and_after_the_power() {
        let rules = Rules {
            power: 2.0,
            upload: 3.0,
            darkest: 1e-4,
            factor: 0.5,
            weakest: 0.25,
            least: 0.3,
            ahead: [0.0; 2],
        };
        let own = Lamp { casts_shadows: true, ..lamp() };
        assert_eq!(rules.color(&own, [1.0, 1.0, 0.5, 1.0], 0.0), [3.0, 0.75, 3.0]);
        assert_eq!(rules.color(&own, [1.0, 1.0, 1.0, 0.0], 0.0), [0.0; 3]);
        assert_eq!(rules.reach(&own, 2.0), 4.0);
        // However dim, but not without light; the reach is 2 at the scale of 1.
        let casts = |own: &Lamp, tint: [f64; 4], scale: f64| rules.casts(own, tint, scale);
        assert!(
            casts(&own, [0.0, 0.01, 0.0, 0.01], 1.0) && !casts(&own, [1.0, 1.0, 1.0, 0.0], 1.0)
        );
        assert!(!casts(&own, [0.0, 0.0, 0.0, 1.0], 1.0) && !casts(&own, [1.0; 4], 0.15));
        assert!(!casts(&lamp(), [1.0; 4], 1.0)); // its entry does not say so
        let black = vec![(0.0, [0.0; 4]), (1.0, [0.0; 4])];
        assert!(casts(&Lamp { graph: black, ..own }, [1.0; 4], 1.0));
    }
    #[test]
    #[ignore = "reads the installed game"]
    fn the_game_says_how_lamps_sway() {
        let folder = "C:/Program Files (x86)/Steam/steamapps/common/Anno 117 - Pax Romana";
        let rules = read(&Game::open(folder.as_ref()).unwrap()).unwrap();
        // As the eye read them in the exe: a quarter turn and half a one, as single floats.
        assert_eq!(
            rules.ahead.map(|own| own as f32),
            [std::f32::consts::FRAC_PI_2, std::f32::consts::PI]
        );
    }
}
