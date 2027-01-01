//! How bright Anno 1800's lamps are. PROVEN: the reader of an entry (0x141ca2c40) multiplies the colour by its strength
//! (0x141ca303d) and holds the falloff at a limit (0x141ca3030). The update (0x141ca1e40) multiplies it by the tint and
//! that by the strength of the tint, or takes the graph, times tint and strength; what adds up to a limit or less is
//! left out (0x141ca251f). The sorter (0x141d8d990) raises each channel to a power and multiplies it for the surfaces.
use crate::game::{Game, Which};
use crate::lamp_light::graph;
use crate::lamps::Lamp;
use crate::operands::loads;
use crate::program::Program;

const POWER: (u64, &str) = (0x1_41D8_DA0C, "f30f103d????????0f28cf0f28c6");
const SURFACE: (u64, &str) = (0x1_41D8_DA65, "f30f100d????????f3440f59d1");
const DARKEST: (u64, &str) = (0x1_41CA_251F, "0f2f05????????7632");
const FALLOFF: (u64, &str) = (0x1_41CA_3030, "f30f5d05????????f30f11070fc6d2ff");

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rules {
    pub power: f64,
    pub surface: f64,
    /// Red, green and blue together at or below this are no light.
    pub darkest: f64,
    pub most_falloff: f64,
}

/// Err: what was not found.
pub fn read(game: &Game) -> Result<Rules, String> {
    if game.which != Which::Anno1800 {
        return Err("these are the lamps of Anno 1800".into());
    }
    let program = Program::open(&game.exe())?;
    let number = |(at, code): (u64, &str), end: usize| {
        let found = loads(&program, at, code, [end]).map(|[own]| own);
        found.ok_or_else(|| format!("a number of the lamps in Anno1800.exe, at {at:#x}"))
    };
    Ok(Rules {
        power: number(POWER, 8)?,
        surface: number(SURFACE, 8)?,
        darkest: number(DARKEST, 7)?,
        most_falloff: number(FALLOFF, 8)?,
    })
}

impl Rules {
    pub fn reach(&self, lamp: &Lamp, scale: f64) -> f64 {
        lamp.range * scale
    }

    pub fn falloff(&self, lamp: &Lamp) -> f64 {
        lamp.falloff.min(self.most_falloff)
    }

    /// What the surfaces get.
    pub fn color(&self, lamp: &Lamp, tint: [f64; 4], seconds: f64) -> [f64; 3] {
        let [r, g, b, strength] = lamp.color;
        let own = graph(lamp, seconds).unwrap_or([r, g, b]);
        let tone: [f64; 3] = std::array::from_fn(|at| own[at] * strength * tint[at] * tint[3]);
        if tone.iter().sum::<f64>() <= self.darkest {
            return [0.0; 3];
        }
        tone.map(|own| own.abs().powf(self.power) * self.surface)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lamp_light::lamp;

    #[test]
    fn the_strength_is_in_the_colour_before_the_power() {
        let rules = Rules { power: 2.0, surface: 3.0, darkest: 0.01, most_falloff: 2.0 };
        let own = lamp();
        assert_eq!(rules.color(&own, [1.0, 1.0, 0.5, 1.0], 0.0), [3.0, 0.75, 3.0]);
        assert_eq!(rules.color(&own, [1.0, 1.0, 1.0, 0.001], 0.0), [0.0; 3]);
        assert_eq!((rules.reach(&own, 2.0), rules.falloff(&own)), (6.0, 2.0));
    }
}
