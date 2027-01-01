//! What stays behind an effect that is not bound to its owner (IsEmitterBound 0): the games keep one place and one turn
//! about the upright axis for each frame of its run. The twin of `turn` in app/particle_trail.py and of what `rules` in
//! app/particle_lines.py reads for trails; the proof is there.
use crate::game::{Game, Which};
use crate::operands::loads;
use crate::program::Program;
use crate::shadow::{find, words};

/// LineType of a trail.
pub const TRAIL: i64 = 2;

/// What the turn is taken with when the first axis stands steeply: over *above* or under *below*, half its height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn {
    pub above: f64,
    pub above_times: f64,
    pub below: f64,
}

/// The numbers of a trail in the shader of the game.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrailRules {
    /// Taken off the age before it finds its place.
    pub late: f64,
    /// How much of it is seen: the first less the second times its share, at most 1.
    pub tail: [f64; 2],
    /// GetVolumeLineSelfOcclusion.
    pub contrast: [f64; 2],
    pub along: [f64; 2],
    pub dark: f64,
}

impl Turn {
    /// None: NOT FOUND, and what depends on it is not drawn.
    pub fn read(game: &Game) -> Option<Self> {
        let (at, code, ends) = match game.which {
            Which::Anno1800 => (
                0x1_41CB_53D5,
                "f30f5905????????0f2ff076150f28cd0f28c2e8????????f30f5905????????eb53f30f590d????????0f2fce",
                [8, 32, 42],
            ),
            Which::Anno117 => (
                0x1_424C_5F49,
                "c5aa591d????????c4c14259e1c5ba59d6c5da58eac5f82feb761ac5f828cfc5f828c6e8????????c5fa593d????????e9????????\
                 c4c14259c9c4c14a59c0c5f258d0c5aa590d????????",
                [8, 48, 75],
            ),
        };
        let program = Program::open(&game.exe()).ok()?;
        let [above, above_times, below] = loads(&program, at, code, ends)?;
        Some(Self { above, above_times, below })
    }
}

impl TrailRules {
    pub fn read(game: &Game) -> Option<Self> {
        let (effect, functions) = match game.which {
            Which::Anno1800 => {
                ("data/shaders/fx/particle.fx", "data/shaders/include/functions_particle.fxh")
            }
            Which::Anno117 => {
                ("data/shaders/fx/particle_bindless.fx", "data/shaders/fx/particle_bindless.fx")
            }
        };
        let text = |path: &str| Some(String::from_utf8_lossy(&game.bytes(path).ok()?).into_owned());
        in_shaders(&text(effect)?, &text(functions)?)
    }
}

fn in_shaders(effect: &str, functions: &str) -> Option<TrailRules> {
    let (effect, functions) = (words(effect), words(functions));
    let two = |own: &[String], pattern: &str| find(own, pattern).map(|own| [own[0], own[1]]);
    Some(TrailRules {
        late: ["ParticleAge - # )", "Age - # )"].iter().find_map(|own| find(&effect, own))?[0],
        tail: two(&effect, "saturate ( # - relativeSegmentAge * # )")?,
        contrast: two(&functions, "saturate ( mad ( lightingAtFront , # , - # ) )")?,
        along: two(&functions, "mad ( age , # , - # )")?,
        dark: find(&functions, "occlusion *= SELF_OCCLUSION_INFLUENCE * #")
            .or_else(|| find(&functions, "occlusion * = SELF_OCCLUSION_INFLUENCE * #"))?[0],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shaders_say_the_numbers() {
        let effect = "float particleAge = saturate(cParticlePerConfig[cParticleOffsets.y].ParticleAge - 0.0001);\n\
                      blendOut *= saturate(3.5 - relativeSegmentAge * 4);";
        let functions = "lightingAtFront = saturate(mad(lightingAtFront, 2.4, -0.7));\n\
                         float contrastyAge = saturate(mad(age, 2.0, -0.5));\n\
                         occlusion *= SELF_OCCLUSION_INFLUENCE * 0.8;";
        let wanted = TrailRules {
            late: 0.0001,
            tail: [3.5, 4.0],
            contrast: [2.4, 0.7],
            along: [2.0, 0.5],
            dark: 0.8,
        };
        assert_eq!(in_shaders(effect, functions), Some(wanted));
        assert_eq!(in_shaders(effect, ""), None);
    }
}
