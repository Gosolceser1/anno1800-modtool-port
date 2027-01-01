//! The sheet of clouds over Anno 1800's world map: what its material says, and the numbers that its shader has in its
//! own text.
//!
//! data/shaders/fx/model_planet.fx, `psPlanet`. Its planet is switched off in that source: only the clouds are
//! left, and their shadow on the land, which is not drawn yet. The map is ANNO1800-MATERIALS-SHADERS-MAP.md, 6c, lines 15 to 18.
use std::collections::BTreeMap;

use crate::layers::Shipped;
use crate::shaders::defined;
use crate::shadow::{find, words};
use crate::templates::Fields;

pub(crate) const EFFECT: &str = "model_planet.fx";

/// Places in the shader; each `#` is a number, and has its name before it.
const WRITTEN: [(&str, &str); 5] = [
    ("MOVED", "float2(cTimer.x*cCloudMovementSpeed*#,0)"),
    ("LIFTED", "texCoordsClouds-=input.PosToCamTS.xz*#;"),
    ("PUFFY", "size=cMaxCloudLightingPuffyness*#;"),
    ("ANIMATED", "cloudTimer=frac(cTimer.x*#*cCloudAnimationSpeed);"),
    ("NIGHT", "output.Color.rgb*=saturate(cDayNight.x+#);"),
];

/// The numbers of the material, by their names in the shader.
const NUMBERS: [&str; 11] = [
    "cOpacity",
    "cTexCoordScale",
    "cTexCoordRatio",
    "cCloudsHeight",
    "cCloudAnimationSpeed",
    "cCloudMovementSpeed",
    "cCloudLightingDepth",
    "cCloudLightingFalloff",
    "cMaxCloudLightingPuffyness",
    "cCloudLightingPuffynessFalloff",
    "cCloudLightingIntensity",
];

/// What the shader says itself. Without one of its numbers there is none of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Written {
    pub numbers: BTreeMap<&'static str, f64>,
    /// How often the light is looked for on its way through a cloud.
    pub steps: i32,
}

impl Written {
    /// Of the source of the effect without its remarks. Err: what is NOT FOUND.
    pub(crate) fn read(effect: &str) -> Result<Self, String> {
        let said = words(effect);
        let one = |(name, place): (&'static str, &'static str)| {
            let found = find(&said, &words(place).join(" ")).ok_or(place)?;
            Ok((name, *found.first().ok_or(place)?))
        };
        let numbers = WRITTEN.into_iter().map(one).collect::<Result<_, &'static str>>()?;
        let steps = defined(effect, "NUM_CLOUD_LIGHTING_SAMPLES").and_then(|own| own.parse().ok());
        Ok(Self { numbers, steps: steps.ok_or("NUM_CLOUD_LIGHTING_SAMPLES")? })
    }
}

/// model_planet.fx of one material.
#[derive(Clone, Debug, PartialEq)]
pub struct CloudSheet {
    pub written: Written,
    pub numbers: BTreeMap<&'static str, f64>,
    pub tint: [f64; 3],
    /// How high the clouds are, in four pictures: red, green, blue and alpha.
    pub heights: String,
}

impl CloudSheet {
    /// None: a value is missing, or it is of a kind that no shipped file has: a planet seen from afar, or with
    /// air around it.
    pub(crate) fn of(
        fields: &Fields,
        written: &Written,
        linear: impl Fn([f64; 3]) -> [f64; 3],
        shipped: Shipped,
    ) -> Option<Self> {
        let is_on = |name: &str| fields.is_on(name);
        if !is_on("planet_enabled") || !is_on("clouds_enabled") {
            return None;
        }
        if is_on("parallax_enabled") || is_on("atmosphere_enabled") {
            return None;
        }
        let numbers = NUMBERS
            .into_iter()
            .map(|name| Some((name, fields.number(&name.to_lowercase())?)))
            .collect::<Option<_>>()?;
        let (tint, heights) =
            (fields.color("ccloudtintcolor").map(linear)?, shipped("ccloudheighttex")?);
        Some(Self { written: written.clone(), numbers, tint, heights })
    }
}

/// For tests, here and of those who draw it: clouds with every number, and none of the game's.
impl CloudSheet {
    pub fn tried() -> Self {
        let numbers = WRITTEN.iter().map(|own| (own.0, 1.0)).collect();
        Self {
            written: Written { numbers, steps: 2 },
            numbers: NUMBERS.into_iter().map(|name| (name, 1.0)).collect(),
            tint: [1.0; 3],
            heights: "clouds".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::game::{Game, Which};

    #[test]
    #[ignore = "needs the installed game"]
    fn the_clouds_of_the_world_map_are_whole() {
        for folder in std::env::var("ANNO_GAMES").unwrap_or_default().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let is_1800 = game.which == Which::Anno1800;
            let found = game.shaders().clouds.clone();
            println!("{found:?}");
            assert_eq!(found.is_some(), is_1800);
            assert!(!is_1800 || found.is_some_and(|own| own.steps > 1 && own.numbers.len() == 5));
        }
    }
}
