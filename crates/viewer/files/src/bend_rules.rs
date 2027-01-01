//! How a particle bends the picture behind it: hot air, oil that boils, shock waves (Refractive). Each game has the
//! numbers in its own shader; the twin of app/particle_refraction.py.
use crate::game::{Game, Which};
use crate::shadow::{find, words};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BendRules {
    /// It covers as much as its alpha to this power.
    pub power: f64,
    /// Below that much it is left out.
    pub least: f64,
    /// The largest shift, as a share of the picture.
    pub strength: f64,
    /// What of that is left so many metres away and beyond.
    pub far_strength: f64,
    pub far: f64,
    /// To the right and down.
    pub direction: [f64; 2],
}

impl BendRules {
    /// None: NOT FOUND, and nothing bends the picture.
    pub fn read(game: &Game) -> Option<Self> {
        let effect = match game.which {
            Which::Anno1800 => "data/shaders/fx/particle.fx",
            Which::Anno117 => "data/shaders/fx/particle_bindless.fx",
        };
        Self::of(&String::from_utf8_lossy(&game.bytes(effect).ok()?))
    }

    fn of(text: &str) -> Option<Self> {
        let own = words(text);
        let one = |pattern: &str| find(&own, pattern).map(|own| own[0]);
        let direction = find(&own, "REFRACT_DIRECTION_TS = float2 ( # , # )")?;
        Some(Self {
            power: one("alpha = AbsPow ( refractionFactor , # )")?,
            least: one("clip ( alpha - # )")?,
            strength: one("REFRACTION_STRENGTH = #")?,
            far_strength: one("minRefractionStrength = #")?,
            far: one("maxRefractionDistVS = #")?,
            direction: [direction[0], direction[1]],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_numbers_or_none() {
        let text = "float alpha = AbsPow(refractionFactor, 0.4); clip(alpha - 0.01);\nREFRACTION_STRENGTH = 0.05;
            const float2 REFRACT_DIRECTION_TS = float2(0.6,0.8); minRefractionStrength = 0.2; ";
        assert_eq!(BendRules::of(text), None);
        let own = BendRules::of(&format!("{text} float maxRefractionDistVS   = 300;")).unwrap();
        assert_eq!((own.power, own.least, own.far, own.direction), (0.4, 0.01, 300.0, [0.6, 0.8]));
    }
}
