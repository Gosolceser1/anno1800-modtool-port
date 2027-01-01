//! Anno 117's small contact shadows: their numbers, and who takes them. The twin of the first half of
//! app/screen_shadow_117.py.
//!
//! `screen_space_shadows.fx` walks from every pixel a short way towards the sun through the depth picture; what stands
//! in the way shades it. PROVEN (Anno117.exe, functions by their addresses in the older build that was analysed): the
//! shadow manager's constructor 0x14ada9520 writes the numbers, the pass 0x142480d30 hands them to the shader,
//! 0x142563a80 gives the share (cSSSFactor) to the light. Every Shadow level but the lowest has them (0x14a07ab40).
//! They fade out far away while no upscaler and no forward shading is on (0x14adaa950), as all else is drawn here.
use crate::game::Game;
use crate::material::{Alpha, Material};
use crate::operands::float;
use crate::program::Program;
use crate::shader_text::ShaderText;
use crate::shaders::Shaders;
use crate::shadow::{find, words};

pub const EFFECT: &str = "data/shaders/fx/screen_space_shadows.fx";
const LIGHTING: &str = "data/shaders/include/functions_lighting_base.fxh";

/// The store at +0x8c is 64 bits wide and also fills +0x90, what is left of the shadows behind the fade's end.
const NUMBERS: (u64, &str) = (
    0x1_4AF2_F8DD,
    "c74078????????c7407c????????c78080000000????????c78084000000????????\
     c78088000000????????48c7808c000000????????c78094000000????????",
);
const LEVELS: (u64, &str) = (0x1_4A1E_BB1A, "c68194010000??83ea01");
const FADE: (u64, &str) = (0x1_4AF3_391D, "80bb3c0100000075??83bb80000000007517c68794000000??");

/// The fields of cbScreenSpaceShadows, and the light's share.
#[derive(Clone, Debug, PartialEq)]
pub struct ContactRules {
    /// cSSSFactor.
    pub share: f64,
    /// Of all steps together, in world units.
    pub reach: f64,
    pub thickness: f64,
    pub steps: u32,
    pub fade: [f64; 2],
    /// What is left of them behind that.
    pub fade_left: f64,
    pub adaptive: bool,
}

impl ContactRules {
    /// Err: what was NOT FOUND; then there are none.
    pub fn read(game: &Game) -> Result<Self, String> {
        let program = Program::open(&game.exe()).map_err(|_| "Anno117.exe")?;
        let code = |(at, code): (u64, &str)| {
            let missing = || format!("the contact shadows of Anno 117 at {at:#x}");
            program.located(at, code).map(|own| own.1).ok_or_else(missing)
        };
        let (own, levels, fade) = (code(NUMBERS)?, code(LEVELS)?, code(FADE)?);
        let bytes = |at: usize| [own[at], own[at + 1], own[at + 2], own[at + 3]];
        let steps = u32::from_le_bytes(bytes(30));
        let [fades, adaptive, is_on] = [61, 62, 63].map(|at| own[at] != 0);
        if !(is_on && fades && levels[6] != 0 && fade[24] != 0 && steps > 0) {
            return Err("the contact shadows of Anno 117 are off in its exe".into());
        }
        let text = ShaderText::read(game, LIGHTING)?;
        let text = words(text.code());
        for how in [
            "sssFactor = lerp ( 1.0 , SampleScreenSpaceShadows ( brdfInput ) , cSSSFactor ) ;",
            "shadow = min ( sssFactor , shadow ) ;",
        ] {
            find(&text, how).ok_or_else(|| format!("in {LIGHTING}: {how}"))?;
        }
        // The processor widens the number with its sign.
        let left = if own[54] >> 7 == 0 { [0; 4] } else { [0xFF; 4] };
        Ok(Self {
            share: float(bytes(3)),
            reach: float(bytes(10)),
            thickness: float(bytes(20)),
            steps,
            fade: [float(bytes(40)), float(bytes(51))],
            fade_left: float(left),
            adaptive,
        })
    }
}

/// Whether the light of the material *own* takes them: all that is lit from the shared surface pictures, and of the
/// effects lit on their own those that leave BRDF_FLAG_DISABLE_AO alone (SampleScreenSpaceShadows). A model that
/// blends is drawn later, with what is seen through.
pub fn takes(own: &Material, shaders: &Shaders) -> bool {
    let effect = shaders.corners(&own.effect);
    match effect.way {
        Some(way) => way != crate::gbuffer_117::Way::Fills || own.alpha != Alpha::Blend,
        None => effect.is_lit_alone,
    }
}

/// Whether the *code* of an effect lights without switching the shade in corners off.
pub(crate) fn is_lit_alone(code: &str) -> bool {
    let own = words(code);
    let has = |name: &str| own.iter().any(|own| own == name);
    find(&own, "brdfInput . Flags = 0 ;").is_some()
        && !has("BRDF_FLAG_DISABLE_AO")
        && !has("SHADER_COMPLEXITY_TRANSPARENT")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_is_lit_alone_says_so() {
        assert!(is_lit_alone("x(); brdfInput.Flags = 0;"));
        assert!(!is_lit_alone("brdfInput.Flags = 0; brdfInput.Flags |= BRDF_FLAG_DISABLE_AO;"));
        assert!(!is_lit_alone("brdfInput.Flags = 1;"));
    }
}
