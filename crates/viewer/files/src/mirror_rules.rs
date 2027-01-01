//! How the water of each game finds what it mirrors in the picture itself: the numbers of the shipped shaders and of
//! the exe. The twin of the first halves of app/water_reflections_1800.py and app/water_reflections_117.py.
use crate::game::{Game, Which};
use crate::occlusion;
use crate::operands::{float, loads, written};
use crate::program::Program;
use crate::quality;
use crate::shader_text::ShaderText;
use crate::shadow::{find, words};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Size {
    /// This share of the picture's sides (cScreenReflectResFactor), and what rounds that. `range`: near and far
    /// distance of the game's camera.
    Anno1800 { factor: f64, rounding: f64, range: [f64; 2] },
    /// The sides are halved so many times (cSSRDownscale). Rougher water mirrors nothing (cSSRRoughnessThreshold); how
    /// thick everything counts, in metres (cSSRDepthThicknessScale).
    /// So many rays for four texels (cSSRSamplesPerQuad); *varies*: one more for a texel that changes much
    /// (cSSRTemporalVarianceEnabled). `nearest`: of the game's camera.
    Anno117 {
        halved: u32,
        rough_limit: f64,
        thickness: f64,
        rays: u32,
        varies: bool,
        nearest: f64,
        walls: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct MirrorRules {
    /// The numbers of the shaders, by the names that the viewer's passes have for them.
    pub numbers: Vec<(&'static str, f64)>,
    pub size: Size,
    pub chance: Option<Chance>,
}

/// Anno 117 follows one direction by chance and smooths what comes out over place and time.
#[derive(Clone, Debug, PartialEq)]
pub struct Chance {
    /// The shipped picture with the chances, cBlueNoiseTexRG.
    pub noise: Vec<u8>,
    /// Which texels help each other, across and down in turn, as the shader has them.
    pub reused: String,
}

type Wanted = (&'static str, usize, &'static str, usize); // name, shader, words around it, which number of them

const SHADERS_1800: [&str; 4] = [
    "data/shaders/fx/model_water.fx",
    "data/shaders/include/functions_ssr.fxh",
    "data/shaders/fx/posteffect_ssr.fx",
    "data/shaders/include/functions_pbr_lighting.fxh",
];
const CALL: &str = "blurIntensity , viewAngleFac , # , # , # , # , #";
const ANGLE: &str =
    "viewAngleFac = AbsPow ( 1.0 - min ( # , abs ( dot ( pixelToCamWS . xyz , normalWS ) ) ) , # )";
#[rustfmt::skip]
const NUMBERS_1800: [Wanted; 28] = [
    ("STEPS", 0, CALL, 0),
    ("STEP_SIZE", 0, CALL, 1),
    ("START", 0, CALL, 2),
    ("STEP_POWER", 0, CALL, 3),
    ("SKIP", 0, CALL, 4),
    ("ANGLE_MAX", 0, ANGLE, 0),
    ("ANGLE_POWER", 0, ANGLE, 1),
    ("GLOSS", 0, "float gloss = #", 0),
    ("GLOSS_ROOT", 0, "AbsPow ( gloss , 1.0 / # )", 0),
    ("BLUR_GLOSS", 0, "lerp ( # * ( 1 - gloss ) * totalBlurIntensity", 0),
    ("JITTER", 1, "startOffset + = # * offsetFactor", 0),
    ("DEPTH_POWER", 1, "AbsPow ( depthPS , # )", 0),
    ("HIT", 1, "depthDiff > = #", 0),
    ("BEHIND", 1, "depthDiff > # * viewAngleFac", 0),
    ("BORDER_POWER", 1, "saturate ( abs ( texCoord * 2 - 1 ) ) , # )", 0),
    ("BORDER_FADE", 1, "AbsPow ( reflectionIntensity , # )", 0),
    ("END_FADE", 1, "AbsPow ( sampleIntensity , # )", 0),
    ("BILINEAR_FLOOR", 1, "b0 = ( 1.0 - bilin . x ) * ( 1.0 - bilin . y ) + #", 0),
    ("KERNEL", 2, "const int ke = #", 0),
    ("KERNEL_POWER", 2, "AbsPow ( blurIntensity , # ) * #", 0),
    ("KERNEL_SCALE", 2, "AbsPow ( blurIntensity , # ) * #", 1),
    ("COPY_LAST_X", 2, "aaOffset . x = ( cScreenReflectFrameCounter ) & #", 0),
    ("COPY_LAST_Y", 2, "aaOffset . y = ( cScreenReflectFrameCounter > > 1 ) & #", 0),
    ("BLUR_FLOOR", 2, "blurIntensity = # + blurIntensitySum", 0),
    ("BLUR_BASE", 2, "blurIntensity = # + # * blurIntensity", 0),
    ("BLUR_SHARE", 2, "blurIntensity = # + # * blurIntensity", 1),
    ("RIPPLE_SHIFT", 3, "PixelPos + N . xz * #", 0),
    ("RIPPLE_POWER", 3, "AbsPow ( normalDifference , # )", 0),
];

const SHADERS_117: [&str; 6] = [
    "data/shaders/fx/ssr.fx",
    "data/shaders/include/amd_ffx_sssr.fxh",
    "data/shaders/include/amd_ffx_denoiser_reflections_common.fxh",
    PLACE_117,
    "data/shaders/include/amd_ffx_denoiser_reflections_resolve_temporal.fxh",
    "data/shaders/fx/model_water.fx",
];
const PLACE_117: &str = "data/shaders/include/amd_ffx_denoiser_reflections_resolve_spatial.fxh";
#[rustfmt::skip]
const NUMBERS_117: [Wanted; 39] = [
    // How much of its roughness the water says (psModelWaterSSR). ssr.fx does not undo it, only the ray tracing does.
    ("SAYS_ROUGH", 5, "0.5 * normalWS , # * roughness )", 0),
    ("LIFT", 0, "screen_uv_space_ray_origin + = # * screen_space_ray_direction", 0),
    ("STEPS", 0, "maxTraversalInterSections = #", 0),
    ("FIRST_LEVEL", 0, "int most_detailed_mip = #", 0),
    ("LEVELS_LEFT", 0, "log2 ( ssrSize . y ) ) - #", 0),
    ("BRIGHTEST", 0, "if ( lr > # )", 0),
    ("ROUGH_FADE", 0, "cSSRRoughnessThreshold - # ,", 0),
    ("MIRROR", 0, "return roughness < = #", 0),
    ("NOISE_LOW", 0, "clamp ( u . x , # , # )", 0),
    ("NOISE_HIGH", 0, "clamp ( u . x , # , # )", 1),
    ("BEHIND", 1, "surface_z > # * position . z", 0),
    ("OVERSHOOT", 1, "uv_offset = # * exp2", 0),
    ("NEAREST_HIT", 1, "manhattan_dist < ( # / screen_size )", 0),
    ("BORDER", 1, "fov = # * float2", 0),
    ("BORDER_POWER", 1, "pow ( border . x * border . y , # )", 0),
    ("THICKNESS_START", 1, "smoothstep ( # * depth_buffer_thickness", 0),
    ("NOISE_ACROSS", 0, "BLUE_NOISE_PRIMES = uint2 ( # , # )", 0),
    ("NOISE_DOWN", 0, "BLUE_NOISE_PRIMES = uint2 ( # , # )", 1),
    ("SMOOTH_LEAST", 0, "if ( roughness < = # )", 0),
    ("SMOOTH_FROM", 0, "blurFactor = LinearStep ( # , # , roughness )", 0),
    ("SMOOTH_WHOLE", 0, "blurFactor = LinearStep ( # , # , roughness )", 1),
    ("DEPTH_SIGMA", 0, "define SSR_DEPTH_SIGMA #", 0),
    ("ROUGH_LEAST", 0, "define SSR_ROUGH_SIGMA_MIN #", 0),
    ("ROUGH_MOST", 0, "define SSR_ROUGH_SIGMA_MAX #", 0),
    ("KEEPS", 0, "temporalStability = #", 0),
    ("VARIES", 0, "temporalVarianceThreshold = #", 0),
    ("NORMAL_SCALE", 2, "clamp ( # * dot ( normal_p , normal_q )", 0),
    ("LIGHT_R", 2, "dot ( color , float3 ( # , # , # ) ) , # )", 0),
    ("LIGHT_G", 2, "dot ( color , float3 ( # , # , # ) ) , # )", 1),
    ("LIGHT_B", 2, "dot ( color , float3 ( # , # , # ) ) , # )", 2),
    ("LIGHT_LEAST", 2, "dot ( color , float3 ( # , # , # ) ) , # )", 3),
    ("REUSED_COUNT", 3, "sample_count = #", 0),
    ("NORMAL_PLACE", 3, "normal_sigma = #", 0),
    ("BLUR_LEAST", 3, "# + # * blur_factor", 0),
    ("BLUR_MORE", 3, "# + # * blur_factor", 1),
    ("SPREAD", 4, "color_std * = #", 0),
    ("SPREAD_LEAST", 4, "( aabb_max - aabb_min ) + #", 0),
    ("NORMAL_TIME", 4, "normal_sigma = #", 0),
    ("FOLLOWS_HIT", 4, "( roughness < = # ) ? hit_reprojection_uv", 0),
];

/// The size field +0xc of the reflection object, where it is made (0x141e78050): mov [rax+0xc], <share>.
const FACTOR_1800: (u64, &str) = (0x1_41E7_8207, "c7 40 0c ?? ?? ?? ?? 48 89 70 10");
/// What is added before the size is cut to whole texels: addss xmm0, [..].
const ROUNDING_1800: (u64, &str) = (0x1_4F98_DCC4, "f3 0f 58 15 ?? ?? ?? ?? f3 0f 58 05");
/// Where the reflection object is made (0x142582be0 in an older build): +0x1b8 and +0x1c0.
const MADE_117: (u64, &str) = (
    0x1_4258_405B,
    "44 89 b3 b0 01 00 00 66 c7 83 b4 01 00 00 ?? ?? 44 88 b3 b6 01 00 00 c7 83 b8 01 00 00 ?? ?? ?? ?? \
     c7 83 bc 01 00 00 ?? ?? ?? ?? c7 83 c0 01 00 00 ?? ?? ?? ?? c7 83 c4 01 00 00 ?? ?? ?? ?? 66 c7 83",
);
/// The path of cBlueNoiseTexRG, for the function that loads a texture: lea rdx, [rip+d].
const CHANCE_117: (u64, &str, usize) = (0x1_4256_3ABF, "41b836000000488d15????????488d4d2fe8", 13);
/// The best level of Lighting: +0x200, the size as a shift. The pass takes it over at 0x1425231b7 (+0x1b0) and hands it to
/// the shader as the sixth number of cbSSR, cSSRDownscale (0x142525979 to 0x14252597c, +0x15c behind +0x148).
const HIGHEST_117: (u64, &str) = (
    0x1_4A1E_7C90,
    "c6 81 d8 01 00 00 ?? c6 81 fc 01 00 00 ?? 41 83 f8 01 74 3c c7 81 40 01 00 00 ?? ?? ?? ?? 66 c7 81 44 01 00 00 \
     ?? ?? c7 81 d4 01 00 00 ?? ?? ?? ?? 66 c7 81 ec 01 00 00 ?? ?? c6 81 ee 01 00 00 ?? c7 81 00 02 00 00 ?? ?? ?? ??",
);

/// The level below it, and +0x1fc of the two lowest: whether there is a mirror at all.
const LOWER_117: (u64, &str) =
    (0x1_4A1E_7CE0, "c78140010000????????c781d4010000????????c78100020000????????eb");
const OFF_117: (u64, &str) = (0x1_4A1E_7D5A, "c681fc010000??66c78140010000");

/// Which level of Water has the mirror in Anno 1800: `cmp dword ptr [rax+4Ch], number; jl` before the pass is made.
const LEAST_1800: (u64, &str) = (0x1_41E4_A36E, "83784c??7c05e8");

/// Whether the levels that count have the mirror: that of Water in Anno 1800, that of Lighting in Anno 117. Without it
/// the water mirrors only the sky.
pub fn is_on(game: &Game) -> bool {
    if game.which == Which::Anno1800 {
        let Some(level) = quality::level(game.which, "Water") else { return true };
        let program = Program::open(&game.exe()).ok();
        let least = program.and_then(|own| written(&own, LEAST_1800.0, LEAST_1800.1, [3]));
        return least.is_none_or(|[own]| level >= usize::from(own[0]));
    }
    occlusion::lighting(game.which) >= 2
        || Program::open(&game.exe())
            .ok()
            .and_then(|program| written(&program, OFF_117.0, OFF_117.1, [6]))
            .is_some_and(|[own]| own[0] != 0)
}

impl MirrorRules {
    /// Err: what was NOT FOUND; the water mirrors only the sky then.
    pub fn read(game: &Game) -> Result<Self, String> {
        let program = Program::open(&game.exe())?;
        let (shaders, wanted): (&[&str], &[Wanted]) = match game.which {
            Which::Anno1800 => (&SHADERS_1800, &NUMBERS_1800),
            Which::Anno117 => (&SHADERS_117, &NUMBERS_117),
        };
        let texts: Vec<Vec<String>> = shaders
            .iter()
            .map(|name| Ok(words(&String::from_utf8_lossy(&game.bytes(name)?))))
            .collect::<Result<_, String>>()?;
        let one = |&(name, shader, pattern, number): &Wanted| {
            let found = find(&texts[shader], pattern).map(|own| (name, own[number]));
            found.ok_or_else(|| format!("{name} in {}", shaders[shader]))
        };
        let numbers = wanted.iter().map(one).collect::<Result<_, String>>()?;
        let size = match game.which {
            Which::Anno1800 => size_1800(&program, game)?,
            Which::Anno117 => {
                let nearest = occlusion::read(game)?.nearest;
                size_117(&program, nearest).ok_or("the settings of the reflections in the exe")?
            }
        };
        let chance = (game.which == Which::Anno117).then(|| chance(&program, game)).transpose()?;
        Ok(Self { numbers, size, chance })
    }

    pub fn number(&self, name: &str) -> f64 {
        self.numbers.iter().find(|own| own.0 == name).map_or(0.0, |own| own.1)
    }

    /// The *shader* with each `@NAME@` replaced by its number.
    pub fn filled(&self, shader: &str) -> String {
        let own = self.numbers.iter();
        let text = match &self.chance {
            Some(own) => shader.replace("@REUSED@", &own.reused),
            None => shader.to_owned(),
        };
        own.fold(text, |text, (name, number)| {
            text.replace(&format!("@{name}@"), &format!("{number:?}"))
        })
    }
}

fn size_1800(program: &Program, game: &Game) -> Result<Size, String> {
    let [factor] = written(program, FACTOR_1800.0, FACTOR_1800.1, [3])
        .ok_or("cScreenReflectResFactor")?
        .map(float);
    let [rounding] = loads(program, ROUNDING_1800.0, ROUNDING_1800.1, [8])
        .ok_or("what rounds the reflection's size")?;
    let camera = occlusion::read(game)?;
    Ok(Size::Anno1800 { factor, rounding, range: [camera.nearest, camera.farthest] })
}

fn chance(program: &Program, game: &Game) -> Result<Chance, String> {
    let (address, code, end) = CHANCE_117;
    let path = program.located(address, code).and_then(|(at, code)| {
        let way = i32::from_le_bytes(code.get(end - 4..end)?.try_into().ok()?);
        program.wide_text((at + end as u64).checked_add_signed(way.into())?)
    });
    let path = path.ok_or("the path of the chances in the exe")?;
    let noise = game.bytes(&game.pick(&path).ok_or(path)?)?;
    let text = ShaderText::read(game, PLACE_117)?.passage("reuse_offsets[] = {", "}")?;
    let reused = text
        .split_once('{')
        .and_then(|own| own.1.split_once('}'))
        .map(|own| own.0.trim().to_owned());
    let reused = reused.ok_or("the neighbours that help in resolve_spatial.fxh")?;
    Ok(Chance { noise, reused })
}

fn size_117(program: &Program, nearest: f64) -> Option<Size> {
    let [rough_limit, rays, thickness, varies] =
        written(program, MADE_117.0, MADE_117.1, [29, 39, 49, 59])?;
    let [rough_limit, thickness] = [rough_limit, thickness].map(float);
    // Four switches in a row: the last one is cSSREnableOnGBuffer (0x14252596c).
    let (rays, walls) = (u32::from_le_bytes(rays), varies[3] != 0);
    let varies = varies[0] != 0 && varies[1] == 0;
    let (place, at) =
        if occlusion::lighting(Which::Anno117) > 2 { (HIGHEST_117, 71) } else { (LOWER_117, 26) };
    let [halved] = written(program, place.0, place.1, [at])?.map(u32::from_le_bytes);
    (halved < 8).then_some(Size::Anno117 {
        halved,
        rough_limit,
        thickness,
        rays,
        varies,
        nearest,
        walls,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs the installed game: ANNO_117"]
    fn the_water_of_anno_117_says_a_part_of_its_roughness() {
        let game = Game::open(std::env::var_os("ANNO_117").unwrap().as_ref()).unwrap();
        let says = MirrorRules::read(&game).unwrap().number("SAYS_ROUGH");
        println!("the water says {says} of its roughness");
        assert!(says > 0.0 && says < 1.0);
    }
}
