//! Anno 117: the dirt on damaged buildings (functions_pbr.fxh, DAMAGE_DIRT). A noise picture (cNoiseTex2, blue) is laid
//! on from three sides; the more hit points are gone, the more of it makes a surface brown and dull.
use crate::game::Game;
use crate::shadow::{find, words};
use crate::wind_pictures::WindPictures;

const FILE: &str = "data/shaders/include/functions_pbr.fxh";
const START: &str = "DAMAGE_DIRT";
const SIDES: &str = "- positionDD . y ) * # )";
const ABOVE: &str = "float2 ( positionDD . x , positionDD . z ) * # )";
const AGAIN: &str = "dirtDamage3 * = SAMPLETEXTURE2D_UPSCALED ( cNoiseTex2 , cLinearWrapSampler , float2 ( positionDD . x , positionDD . z ) * # )";
const MORE: &str = "dirtDamage3 * = # ;";
const GROWS: &str = "smoothstep ( # , # , damage ) * # )";
const COLOR: &str = "GammaToLinear ( float3 ( # , # , # ) / # )";

#[derive(Clone, Debug, PartialEq)]
pub struct Dirt {
    /// cNoiseTex2, the same picture that the wind of plants reads: a shipped .dds file.
    pub noise: Vec<u8>,
    /// How often the noise repeats in a metre: from the sides, from above twice.
    pub scales: [f64; 3],
    /// How much more lies on what is seen from above.
    pub above: f64,
    /// Between which damages it grows, and how strong it is.
    pub grows: [f64; 3],
    /// Linear: the file has it from 0 to 1, and GammaToLinear is laid on.
    pub color: [f64; 3],
}

impl Dirt {
    pub fn read(game: &Game) -> Result<Self, String> {
        let own = Self::of(&String::from_utf8_lossy(&game.bytes(FILE)?));
        let mut own = own.ok_or_else(|| format!("in {FILE}: the dirt of damage"))?;
        let gamma = game.shaders().gamma.ok_or("the exponent of GammaToLinear")?;
        own.color = own.color.map(|part| part.powf(gamma));
        own.noise = WindPictures::read(game)?.noise;
        Ok(own)
    }

    /// Its color as the file has it.
    fn of(text: &str) -> Option<Self> {
        let all = words(text);
        let start = all.iter().position(|own| own == START)?;
        let own = &all[start..];
        let side = find(own, SIDES)?;
        let first = find(own, ABOVE)?;
        let second = find(own, AGAIN)?;
        let more = find(own, MORE)?;
        let grows = find(own, GROWS)?;
        let color = find(own, COLOR)?;
        Some(Self {
            noise: Vec::new(),
            scales: [side[0], first[0], second[0]],
            above: more[0],
            grows: [grows[0], grows[1], grows[2]],
            color: [color[0], color[1], color[2]].map(|own| own / color[3]),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_game_says_how_dirty_damage_is() {
        let text = "#ifdef DAMAGE_DIRT
            float a = SAMPLETEXTURE2D_UPSCALED(cNoiseTex2, cLinearWrapSampler, float2(positionDD.x, -positionDD.y) * 0.5).b;
            float dirtDamage3 = SAMPLETEXTURE2D_UPSCALED(cNoiseTex2, cLinearWrapSampler, float2(positionDD.x, positionDD.z)  * 0.4).b;
            dirtDamage3 *= SAMPLETEXTURE2D_UPSCALED(cNoiseTex2, cLinearWrapSampler, float2(positionDD.x, positionDD.z)  * 0.3).b; // more
            dirtDamage3 *= 3.0;
            float f = saturate(dirtDamage * smoothstep(0.0, 0.7, damage) * 1.25);
            c = lerp(c, GammaToLinear(float3(51, 102, 153) / 255.0), f);";
        let own = Dirt::of(text).unwrap();
        assert_eq!((own.scales, own.above, own.grows), ([0.5, 0.4, 0.3], 3.0, [0.0, 0.7, 1.25]));
        assert_eq!(own.color, [0.2, 0.4, 0.6]);
        assert_eq!(Dirt::of(&text.replace("0.3)", "x)")), None);
    }

    #[test]
    #[ignore = "needs the installed game: ANNO_117"]
    fn the_shipped_shader_has_the_dirt() {
        let game = Game::open(std::path::Path::new(&std::env::var("ANNO_117").unwrap())).unwrap();
        let own = Dirt::read(&game).unwrap();
        println!(
            "{:?} {:?} {:?} {:?}, noise of {}",
            own.scales,
            own.above,
            own.grows,
            own.color,
            own.noise.len()
        );
        assert!(!own.noise.is_empty());
    }
}
