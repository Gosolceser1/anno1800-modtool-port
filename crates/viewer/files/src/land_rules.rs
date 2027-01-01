//! The numbers that both games bake their ground with, each from its own shipped shaders and, in Anno 1800, its exe.
//! What is done with them stands in rust/app/src/land.rs.
use crate::game::{Game, Which};
use crate::operands::written;
use crate::program::Program;
use crate::shader_text::ShaderText;

const BAKING: &str = "data/shaders/fx/terrain_baking.fx";
const TERRAIN: &str = "data/shaders/include/functions_terrain.fxh";
const INTERNAL: &str = "data/shaders/include/functions_terrain_internal.fxh";
const DRAWN: &str = "data/shaders/include/terrain.fxh";
const BASICS: &str = "data/shaders/include/functions.fxh";
/// What makes the settings of the ground (0x141da4cb0, called when the renderer starts): it writes 20.0 to +0x38, the
/// strength with which heights become slopes, which the drawing of each piece of ground hands to its shader as
/// cTrnRenderParams.x (0x141de4da0). Found again by the four numbers that it writes one after the other.
const STRENGTH: (u64, &str) =
    (0x1_41DA_4D04, "c74138????????c7413c????????c74140????????c74144????????4889");

#[derive(Clone, Debug, PartialEq)]
pub struct LandRules {
    pub which: Which,
    /// Less of a material than this is not painted.
    pub least: f64,
    /// What lies below all materials. None (Anno 1800): its shaders do not say it.
    pub base: Option<f64>,
    /// YCCtoRGB: red of cr, green of cb and of cr, blue of cb.
    pub ycc: [f64; 4],
    /// Anno 117: the a of the curve between the texels of the material map (GetBicubicWeight1D_Hermite). None: straight.
    pub curve: Option<f64>,
    /// The power of GetGritCoverage.
    pub grit: f64,
    /// Anno 1800: how many metres a height map is from black to white, as the slopes show it. With N the strength and S
    /// the side of a baked texture that covers 2^L metres, terrain.fxh takes the difference h of two texels on both
    /// sides times 0.5 N S / 256 / 2^L. Two texels are 2 * 2^L / S metres: S and L fall out, and the slope is that of a
    /// height of N / 256. Anno 117 says the heights with each material.
    pub height: Option<f64>,
}

impl LandRules {
    /// Err: what was NOT FOUND.
    pub fn read(game: &Game) -> Result<Self, String> {
        let [baking, terrain, inside, basics] = [BAKING, TERRAIN, INTERNAL, BASICS].map(|own| ShaderText::read(game, own));
        let (baking, terrain, inside, basics) = (baking?, terrain?, inside?, basics?);
        let number = |own: Result<&str, String>| {
            let own = own?;
            own.trim().parse::<f64>().map_err(|_| format!("a number of the ground, there is {own}"))
        };
        for way in ["#define TINT_YCC_COMPRESSED", "#define TINT_POW2"] {
            if !terrain.code().contains(way) {
                return Err(format!("{way} in {TERRAIN}"));
            }
        }
        let ycc = [
            number(basics.between("rgb.x = y\t\t\t   + ", '*'))?,
            number(basics.between("rgb.y = y - ", '*'))?,
            number(basics.between("rgb.y = y - ", ';').and_then(|own| {
                let own = own.rsplit_once('-').and_then(|own| own.1.split_once('*'));
                own.map(|own| own.0.trim()).ok_or_else(|| "YCCtoRGB".into())
            }))?,
            number(basics.between("rgb.z = y + ", '*'))?,
        ];
        let grit = number(inside.between("pow(saturate(a + slopeThreshold),", ')'));
        let grit = grit.or_else(|_| number(terrain.between("pow(saturate(a + slopeThreshold),", ')')))?;
        let (base, curve, height) = match game.which {
            Which::Anno117 => (
                Some(number(baking.between("BASE_ALBEDO_COLOR = float3(", ','))?),
                Some(number(basics.between("const float a = ", ';'))?),
                None,
            ),
            Which::Anno1800 => {
                let drawn = ShaderText::read(game, DRAWN)?;
                let texels = number(drawn.between("texSizeFactor = TERRAIN_BAKED_TEX_SIZE / ", ';'))?;
                let half = number(drawn.between("normalIntensity = ", '*'))?;
                let program = Program::open(&game.exe())?;
                let [strength] = written(&program, STRENGTH.0, STRENGTH.1, [3])
                    .ok_or("how strongly heights shape the ground, in the exe")?;
                (None, None, Some(2.0 * half * f64::from(f32::from_le_bytes(strength)) / texels))
            }
        };
        let least = number(baking.between("clip(coverage - ", ')'))?;
        Ok(Self { which: game.which, least, base, ycc, curve, grit, height })
    }

    /// UncompressTintColor: what the colour of the ground is multiplied by, both not stored but as light.
    pub fn tint(&self, [red, green, blue]: [f64; 3], linear: impl Fn(f64) -> f64) -> [f64; 3] {
        let signed = |own: f64| {
            let own = own * 2.0 - 1.0;
            own * own.abs() * 0.5
        };
        // The luminance is in the green, cb in the red, cr in the blue.
        let ([cb, cr], [r, gb, gr, b]) = ([signed(red), signed(blue)], self.ycc);
        [green + r * cr, green - gb * cb - gr * cr, green + b * cb].map(|own| linear(own.max(0.0) * 2.0))
    }

    /// How much each of the texels around a place counts, along x and along z: the place is so far (*x*, *z*, 0 to 1) from
    /// texel 0 to texel 1. Of texels -1 to 2; Anno 1800 mixes only 0 and 1.
    pub fn weights(&self, away: [f64; 2]) -> [[f64; 4]; 2] {
        away.map(|away| {
            let Some(a) = self.curve else { return [0.0, 1.0 - away, away, 0.0] };
            [-1.0, 0.0, 1.0, 2.0].map(|texel| {
                let own = (texel - away).abs();
                let two = own * own;
                let three = own * two;
                match own {
                    own if own <= 1.0 => (a + 2.0) * three - (a + 3.0) * two + 1.0,
                    own if own < 2.0 => a * three - 5.0 * a * two + 8.0 * a * own - 4.0 * a,
                    _ => 0.0,
                }
            })
        })
    }

    /// How much of a material is there: its shares *of* the texels around, by their `weights`.
    pub fn coverage(&self, [across, down]: &[[f64; 4]; 2], of: impl Fn(i64, i64) -> f64) -> f64 {
        let row = |z: usize| -> f64 {
            let all = across.iter().zip(-1..).filter(|own| *own.0 != 0.0);
            all.map(|(own, x)| own * of(x, z as i64 - 1)).sum()
        };
        let sum: f64 = (0..4).filter(|z| down[*z] != 0.0).map(|z| down[z] * row(z)).sum();
        sum / (across.iter().sum::<f64>() * down.iter().sum::<f64>())
    }

    /// BlendSplat, and BlendSplatSmooth of Anno 117.
    pub fn blend(&self, alpha: f64, coverage: f64, sharpness: f64) -> f64 {
        let own = sharpness * (alpha.clamp(0.0, 1.0) - 1.0) + (sharpness + 1.0) * coverage;
        let own = own.clamp(0.0, 1.0);
        match self.which {
            Which::Anno1800 => own,
            Which::Anno117 => own * own * (3.0 - 2.0 * own),
        }
    }
}
