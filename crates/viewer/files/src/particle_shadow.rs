//! How much of the sun its shadow takes from particles, in both games: the twin of app/particle_shadow.py.
//!
//! A .cfg entry asks for it with ReceiveShadows. Materials that add light, bend the scene or make waves never take it:
//! Anno1800.exe 0x141cb7150-0x141cb7197 defines PARTICLE_USE_SHADOWMAP, Anno117.exe 0x1425a3380 sets
//! PCF_USE_SHADOWMAP (0x800; both of the analysed builds). psMain of particle.fx and ParticleShading of
//! functions_particles.fxh weaken the sun, before Anno 117 adds its lamps.
use crate::game::{Game, Which};
use crate::shader_text::ShaderText;
use crate::shadow::{find, words};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleShadow {
    /// SHADOWMAP_INFLUENCE.
    pub influence: f64,
    /// Of the soft edge, in texels, and how often it is asked.
    pub radius: f64,
    pub samples: u32,
}

impl ParticleShadow {
    /// Err: what was NOT FOUND; then none falls on them.
    pub fn read(game: &Game) -> Result<Self, String> {
        let (file, call) = match game.which {
            Which::Anno1800 => ("data/shaders/fx/particle.fx", "psShadow2Obj"),
            Which::Anno117 => ("data/shaders/include/functions_particles.fxh", "GetShadow"),
        };
        let text = words(ShaderText::read(game, file)?.code());
        let one =
            |pattern: &str| find(&text, pattern).ok_or_else(|| format!("in {file}: {pattern}"));
        let influence = one("define SHADOWMAP_INFLUENCE #")?[0];
        let asked = one(&format!("= {call} ( # , # ,"))?;
        Ok(Self { influence, radius: asked[0], samples: asked[1] as u32 })
    }
}
