//! What the shipped shaders and the exe say about surfaces in general: how relief is looked for, how sharp textures are
//! at a slant and how a bent surface limits its gloss. The twin of app/parallax_rules.py, app/engine_sampler.py and
//! shader_rules.gloss_exponent.
use std::collections::BTreeSet;

use crate::game::{Game, Which};
use crate::program::Program;
use crate::shadow::{find, words};
use crate::smooth_shine::SmoothShine;

const PARALLAX: &str = "data/shaders/include/functions_parallax.fxh";
const GBUFFER: &str = "data/shaders/include/gbuffer.fxh";
const COMMON_1800: &str = "data/shaders/include/model_common.fxh";
const MODEL_1800: &str = "data/shaders/fx/model_pbr.fx";
const DEFINES: &str = "data/shaders/include/defines.fxh";
const VEGETATION: &str = "data/shaders/include/functions_vegetation.fxh";
const BAKED: &str = "data/shaders/fx/terrain_baking.fx";
const DECALS: &str = "data/shaders/fx/decal_pbr.fx";
const MODEL: &str = "data/shaders/include/model_common.fxh";
const FUNCTIONS: &str = "data/shaders/include/functions.fxh";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SurfaceRules {
    pub relief: Option<ReliefRules>,
    /// MaxAnisotropy of the samplers.
    pub sharpness: Option<f64>,
    /// The places of the pictures that the game reads without it (`plain_pictures`).
    pub plainly: BTreeSet<&'static str>,
    /// GetMaxGeometryGloss.
    pub gloss_exponent: Option<f64>,
    pub shine: Option<SmoothShine>,
    /// The picture of what lies on the ground (decal_terrain.fx) stops at its edge; all others go on from their other
    /// side. Both games lay it on the ground with their own terrain_baking.fx.
    pub paving_ends: bool,
    /// The effects that write their depth also when what is behind them shows.
    pub mixed_depth: BTreeSet<String>,
    /// What damage does to cloth.
    pub torn_cloth: Option<[f64; 4]>,
    /// Anno 117: a cloth of an object that is only partly there is thinner in eight steps (cloth.fx GetObjectColor).
    pub cloth_thins: bool,
    pub sheen: Option<crate::cloth_sheen::Sheen>,
    /// Anno 117, ComputeSunLitSpot: how much brighter, and the power that makes the spot small.
    pub sun_spot: Option<[f64; 2]>,
    /// Anno 117, isDiagonal: below that difference of its sides a decal lies across the grid.
    pub across: Option<f64>,
    /// The grey in place of a diffuse texture that is turned off (`Material::is_plain`).
    pub plain: Option<f64>,
    /// How far what lies on something else is pulled toward the camera.
    pub pulls: Option<crate::nearer::Pulls>,
    /// The skin of portraits (Anno 117).
    pub skin: Option<crate::skin_117::SkinRules>,
    /// The dirt on damaged buildings (Anno 117).
    pub dirt: Option<crate::dirt_117::Dirt>,
    /// The colours that windows shine in by night: without electricity, and with it (Anno 1800 alone).
    pub windows: Option<[Option<[f64; 3]>; 2]>,
    pub missing: Vec<String>,
}

/// Both games step through the height map in the same way, with other counts and another end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReliefRules {
    /// The fewest and the most samples along the view, then along the light.
    pub samples: [f64; 4],
    /// Where it ends and how long it fades. Anno 117 writes 60 - d / 16, so there it ends far later.
    pub fade: [f64; 2],
    /// Anno 117 lets the height map go on past its edge.
    pub wraps: bool,
}

impl SurfaceRules {
    pub fn read(game: &Game) -> Self {
        let mut own = Self::default();
        let mut keep =
            |found: Result<Vec<f64>, String>| found.map_err(|why| own.missing.push(why)).ok();
        let relief = keep(relief(game));
        let sharpness = keep(sharpness(game));
        let gloss = "roughness = pow ( saturate ( max ( dot ( normalWSdx , normalWSdx ) , \
                     dot ( normalWSdy , normalWSdy ) ) ) , # )";
        let gloss = keep(one(game, FUNCTIONS, gloss));
        // Behind `#else //DIFFUSE_ENABLED`: "No texture -> untinted and solid".
        let plain = match game.which {
            Which::Anno1800 => "else { psBase . Diffuse = float4 ( # , # , # , # )",
            Which::Anno117 => "{ diffuse = float4 ( # , # , # , # )",
        };
        let plain = keep(one(game, MODEL, plain));
        let ends =
            keep(one(game, BAKED, "( cDiffuseTexture , cAnisoClampSampler , input . TexCoord )"));
        own.paving_ends = ends.is_some();
        own.plain = plain.map(|own| own[0]);
        match crate::mixed_depth::read(game) {
            Ok(found) => own.mixed_depth = found,
            Err(why) => own.missing.push(why),
        }
        match crate::torn_cloth::read(game) {
            Ok(found) => own.torn_cloth = Some(found),
            Err(why) => own.missing.push(why),
        }
        match crate::plain_pictures::read(game) {
            Ok(found) => own.plainly = found,
            Err(why) => own.missing.push(why),
        }
        own.cloth_thins = game.which == Which::Anno117;
        match crate::nearer::Pulls::read(game) {
            Ok(found) => own.pulls = Some(found),
            Err(why) => own.missing.push(why),
        }
        match crate::cloth_sheen::read(game) {
            Ok(found) => own.sheen = Some(found),
            Err(why) => own.missing.push(why),
        }
        own.relief = relief.map(|own| ReliefRules {
            samples: [own[0], own[1], own[2], own[3]],
            fade: [own[4], own[5]],
            wraps: game.which == Which::Anno117,
        });
        if game.which == Which::Anno117 {
            let spot = "SUN_LIT_SPOT_INTENSITY = # ; const float SUN_LIT_SPOT_SIZE = #";
            match one(game, VEGETATION, spot) {
                Ok(found) => own.sun_spot = Some([found[0], found[1]]),
                Err(why) => own.missing.push(why),
            }
            match one(
                game,
                DECALS,
                "bool isDiagonal = abs ( abs ( matWorld [ 0 ] [ 2 ] ) - abs ( matWorld [ 0 ] [ 0 ] ) ) < #",
            ) {
                Ok(found) => own.across = Some(found[0]),
                Err(why) => own.missing.push(why),
            }
        }
        if game.which == Which::Anno117 {
            match crate::skin_117::SkinRules::read(game) {
                Ok(found) => own.skin = Some(found),
                Err(why) => own.missing.push(why),
            }
            match crate::dirt_117::Dirt::read(game) {
                Ok(found) => own.dirt = Some(found),
                Err(why) => own.missing.push(why),
            }
        }
        match windows(game) {
            Ok(found) => own.windows = Some(found),
            Err(why) => own.missing.push(why),
        }
        own.sharpness = sharpness.map(|own| own[0]);
        own.gloss_exponent = gloss.map(|own| own[0]);
        match SmoothShine::read(game) {
            Ok(shine) => own.shine = Some(shine),
            Err(why) => own.missing.push(why),
        }
        own
    }
}

fn text(game: &Game, file: &str) -> Result<Vec<String>, String> {
    Ok(words(&String::from_utf8_lossy(&game.bytes(file)?)))
}

fn one(game: &Game, file: &str, pattern: &str) -> Result<Vec<f64>, String> {
    find(&text(game, file)?, pattern).ok_or_else(|| format!("in {file}: {pattern}"))
}

/// `SurfaceRules::windows`.
fn windows(game: &Game) -> Result<[Option<[f64; 3]>; 2], String> {
    let (file, pattern) = match game.which {
        Which::Anno1800 => (COMMON_1800, "glowColors [ 2 ] = { { # , # , # } , { # , # , # } }"),
        Which::Anno117 => (GBUFFER, "BASE_GLOW_COLOR = float3 ( # , # , # )"),
    };
    let own = one(game, file, pattern)?;
    let mut colors = own.as_chunks::<3>().0.iter().map(|own| [own[0], own[1], own[2]]);
    Ok([colors.next(), colors.next()])
}

/// The samples for the view and for the light, and the fade. The first counts of each are those without
/// HIGH_QUALITY_PARALLAX: 20 compiled variants of one effect of Anno 117 have that, no material of a building.
fn relief(game: &Game) -> Result<Vec<f64>, String> {
    let own = text(game, PARALLAX)?;
    let shadow =
        own.iter().position(|own| own == "ParallaxSelfShadowing").ok_or("the shadow of relief")?;
    let samples = "MIN_SAMPLES = # ; const float MAX_SAMPLES = #";
    let (view, light) = own.split_at(shadow);
    let mut found = [view, light]
        .map(|own| find(own, samples))
        .into_iter()
        .flatten()
        .flatten()
        .collect::<Vec<_>>();
    let ends = match game.which {
        Which::Anno117 => {
            find(&own, "maxParallaxDistance = # ; const float parallaxFadeDistance = #")
        }
        Which::Anno1800 => {
            let model = text(game, MODEL_1800)?;
            find(&model, "maxParallaxDistance = # ; const float ParallaxFadeDistance = #")
        }
    };
    found.extend(ends.into_iter().flatten());
    if found.len() == 6 { Ok(found) } else { Err("how relief is looked for".into()) }
}

/// Anno 1800 says it in its shaders, Anno 117 in the table of its 13 fixed samplers: filter, three ways to go on, edge,
/// comparison, and in 16 bits the sharpness.
fn sharpness(game: &Game) -> Result<Vec<f64>, String> {
    const TABLE: u64 = 0x1_4557_1868;
    const EACH: usize = 0x20;
    const MANY: usize = 13;
    const AT_A_SLANT: u8 = 2; // the filter that knows it
    if game.which == Which::Anno1800 {
        return one(game, DEFINES, "define MAX_ANISOTROPY #");
    }
    let program = Program::open(&game.exe())?;
    let table = program.read(TABLE, EACH * MANY).ok_or("the table of the samplers")?;
    let mut most = None;
    for own in table.as_chunks::<EACH>().0 {
        let sharp = u16::from_le_bytes([own[6], own[7]]);
        let fits = own[0] <= 2
            && own[1..5].iter().all(|&own| own <= 3)
            && own[5] <= 7
            && (1..=16).contains(&sharp);
        if !fits {
            return Err("the table of the samplers".into());
        }
        if own[0] == AT_A_SLANT {
            most = most.max(Some(sharp));
        }
    }
    most.map(|own| vec![f64::from(own)]).ok_or("a sampler that is sharp at a slant".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "reads the installed games"]
    fn the_games_say_it_of_surfaces() {
        for (name, across, thins) in [("ANNO_117", Some(0.2), true), ("ANNO_1800", None, false)] {
            let Ok(folder) = std::env::var(name) else { continue };
            let own = SurfaceRules::read(&Game::open(std::path::Path::new(&folder)).unwrap());
            assert_eq!(own.missing, Vec::<String>::new(), "{name}");
            assert_eq!(
                (own.across, own.plain, own.cloth_thins),
                (across, Some(0.5), thins),
                "{name}"
            );
            assert_eq!(own.torn_cloth, Some([0.3, 0.01, 0.75, 0.05]), "{name}");
        }
    }
}
