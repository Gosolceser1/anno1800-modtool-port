//! The numbers of what covers a model, out of the shipped shaders of each game: relief, glow by night, leaves seen from
//! the side, painted layers, ripples, glass. The twin of `water_shader`.
use crate::game::{Game, Which};
use crate::shadow::{find, words};

const PARALLAX: &str = "functions_parallax.fxh";
/// Anno 1800 lowers the sun for the shadows of a relief in the effect itself.
const WALLS: &str = "model_pbr.fx";
const BASICS: &str = "functions.fxh";
const LIGHT: &str = "functions_pbr_lighting.fxh";
const AIR: &str = "functions_environment.fxh";
const MODEL: &str = "model_common.fxh";
const STORE: &str = "gbuffer.fxh";
/// What a lamp of Anno 117 shines, and the numbers it does so with.
const LAMPS: &str = "functions_lighting_base.fxh";
const PLANTS: &str = "functions_vegetation.fxh";
const PBR: &str = "functions_pbr.fxh";

/// The name in the viewer's shader, the shipped file, the words around it, which number of them, and what stands for it
/// where it is NOT FOUND or only the other game has it: with that, what needs the number does nothing.
type Wanted = (&'static str, &'static str, &'static str, usize, f64);

const GREY: &str = "return ( # * c . r + # * c . g + # * c . b )";
const DAY: &str = "nightGlowColorFactor = LinearStep ( # , # , cDayNight . x )";
const LATER: &str = "nightGlow = saturate ( ( nightGlow - progress ) * # )";
const RIPPLE_1800: [&str; 2] = ["cAccumulatedWind * #", "cAccumulatedWind * - #"];
const RIPPLE_117: [&str; 2] = ["accumulatedWind * #", "accumulatedWind * - #"];
const LOWERED: &str = "lightTS . z = max ( lightTS . z * # , # )";
const PLAIN: &str = "return float3 ( # , # , # )";

const GAMMA: &str = "float3 GammaToLinear ( float3 x ) { return AbsPow ( x , ToFloat3 ( # ) ) ; }";

/// Fresnel_Schlick_Spherical: 2 ^ ((-a * cos - b) * cos).
const EDGE: &str = "sphg = pow ( 2.0 , ( - # * cosT - # ) * cosT )";

const BOTH: [Wanted; 13] = [
    // The shine of the sun and of lamps: D_GGX, Vis_Schlick, Fresnel_Schlick_Spherical, GetAnalyticalLighting.
    ("ROUGH_LEAST", LIGHT, "roughness = max ( # , roughness )", 0, 1.0),
    ("SPREAD_LEAST", LIGHT, "tmp = alpha / max ( # ,", 0, 1.0),
    ("HIDDEN_PART", LIGHT, "k = k * k ; k / = #", 0, 1.0),
    ("EDGE_ONE", LIGHT, EDGE, 0, 0.0),
    ("EDGE_TWO", LIGHT, EDGE, 1, 100.0),
    ("FACING_LEAST", LIGHT, "nDotV = max ( # , dot ( N , V ) )", 0, 0.0),
    // The power that makes light of a stored colour.
    ("STORED", BASICS, GAMMA, 0, 1.0),
    ("RELIEF_RANGE", PARALLAX, "PARALLAX_SCALE_RANGE #", 0, 0.0),
    ("RELIEF_SHADOW", PARALLAX, "selfShadow = 1.0 - selfShadow * #", 0, 0.0),
    (
        "GLOW_LOW",
        BASICS,
        "const float threshold = # ; STATIC_BRANCH_HINT if ( glow < threshold )",
        0,
        0.0,
    ),
    ("GREY_R", BASICS, GREY, 0, 0.0),
    ("GREY_G", BASICS, GREY, 1, 0.0),
    ("GREY_B", BASICS, GREY, 2, 0.0),
];
const ONLY_1800: [Wanted; 11] = [
    ("RELIEF_SUN", WALLS, LOWERED, 0, 1.0),
    ("RELIEF_SUN_LEAST", WALLS, LOWERED, 1, 0.0),
    ("GLASS_POWER", LIGHT, "return F0 + ( 1 - F0 ) * pow ( 1 - cosT , # )", 0, 1.0),
    ("GLOW_TIMES", MODEL, LATER, 0, 0.0),
    ("GLOW_DAY_FROM", MODEL, DAY, 0, 0.0),
    ("GLOW_DAY_TO", MODEL, DAY, 1, 1.0),
    ("RIPPLE_ONE", AIR, RIPPLE_1800[0], 0, 0.0),
    ("RIPPLE_TWO", AIR, RIPPLE_1800[1], 0, 0.0),
    ("PLAIN_R", LIGHT, PLAIN, 0, 0.0),
    ("PLAIN_G", LIGHT, PLAIN, 1, 0.0),
    ("PLAIN_B", LIGHT, PLAIN, 2, 0.0),
];
const ONLY_117: [Wanted; 24] = [
    ("SHINE_POWER", LIGHT, "pow ( clamp ( 1.0 - cosT , 0.0 , 1.0 ) , # )", 0, 1.0),
    ("HAIR_LEAST", LIGHT, "at2 = max ( # , alphaT * alphaT )", 0, 1.0),
    ("HAIR_ROUGH_LEAST", LIGHT, "alphaT = max ( alpha * ( 1.0 + anisotropy ) , # )", 0, 1.0),
    ("LAMP_LEAST", LAMPS, "LIGHT_RADIUS_RANGE_MIN #", 0, 1.0),
    ("LAMP_PART", LAMPS, "LIGHT_RADIUS_RANGE_FACTOR #", 0, 0.0),
    ("RELIEF_SUN", PARALLAX, LOWERED, 0, 1.0),
    ("RELIEF_SUN_LEAST", PARALLAX, LOWERED, 1, 0.0),
    ("GLASS_POWER", LIGHT, "return F0 + ( 1 - F0 ) * Pow# ( abs ( 1 - cosT ) )", 0, 1.0),
    ("GLOW_TIMES", STORE, LATER, 0, 0.0),
    ("GLOW_DAY_FROM", STORE, DAY, 0, 0.0),
    ("GLOW_DAY_TO", STORE, DAY, 1, 1.0),
    ("GLOW_STORED", STORE, "GBUFFER_NIGHT_GLOW_MASK_FACTOR #", 0, 1.0),
    ("GLOW_STEPS", STORE, "GBUFFER_UDATA_MASK ) / #", 0, 255.0),
    ("RIPPLE_ONE", AIR, RIPPLE_117[0], 0, 0.0),
    ("RIPPLE_TWO", AIR, RIPPLE_117[1], 0, 0.0),
    ("VANISHES_FROM", PLANTS, "vanishStartAngle = #", 0, -1.0),
    ("VANISHES_TO", PLANTS, "vanishEndAngle = #", 0, -2.0),
    ("EDGE_SOFT", PBR, "LinearStep ( 0 , # , height )", 0, 1.0),
    ("BLEND_SHARP", MODEL, "SHARPNESS = #", 0, 0.0),
    ("SPLAT_LEAST", MODEL, "d = max ( d , ToFloat4 ( # ) )", 0, 0.0),
    ("SPLAT_SHARP", MODEL, "pow ( saturate ( w ) , # * d )", 0, 1.0),
    ("SPLAT_NONE", MODEL, "albedo = float3 ( # , # , # ) ; normalTS", 0, 0.0),
    ("SPLAT_ANY", MODEL, "if ( wsum > # )", 0, 0.0),
    ("SPLAT_TINT", MODEL, "splatMapAlbedo * ( # * psBase . Diffuse . r )", 0, 1.0),
];

/// The numbers of one game, by the names that the viewer's shader has for them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SurfaceShader {
    numbers: Vec<(&'static str, f64)>,
    /// What was NOT FOUND.
    pub missing: Vec<String>,
}

impl SurfaceShader {
    pub fn read(game: &Game) -> Self {
        let only: &[Wanted] = if game.which == Which::Anno1800 { &ONLY_1800 } else { &ONLY_117 };
        let mut found = Self::default();
        let mut texts: Vec<(&str, Vec<String>)> = Vec::new();
        for &(name, file, pattern, number, _) in BOTH.iter().chain(only) {
            if !texts.iter().any(|own| own.0 == file) {
                let folder = if file.ends_with(".fx") { "fx" } else { "include" };
                let raw = game.bytes(&format!("data/shaders/{folder}/{file}")).unwrap_or_default();
                texts.push((file, words(&String::from_utf8_lossy(&raw))));
            }
            let text = texts.iter().find(|own| own.0 == file).map_or(&[][..], |own| &own.1[..]);
            match find(text, pattern) {
                Some(own) => found.numbers.push((name, own[number])),
                None => found.missing.push(format!("{name} in {file}")),
            }
        }
        found
    }

    pub fn number(&self, name: &str) -> Option<f64> {
        self.numbers.iter().find(|own| own.0 == name).map(|own| own.1)
    }

    /// For the viewer's shader, which has what both games do.
    pub fn text(&self) -> String {
        let mut names: Vec<(&str, f64)> =
            BOTH.iter().chain(&ONLY_1800).chain(&ONLY_117).map(|own| (own.0, own.4)).collect();
        names.sort_unstable_by_key(|own| own.0);
        names.dedup_by_key(|own| own.0);
        let one = |(name, without): (&str, f64)| {
            format!("const float SURFACE_{name} = {:?};\n", self.number(name).unwrap_or(without))
        };
        names.into_iter().map(one).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_name_is_there_once() {
        let own = SurfaceShader { numbers: vec![("GLOW_LOW", 0.35)], missing: Vec::new() };
        let text = own.text();
        assert!(
            text.contains("SURFACE_GLOW_LOW = 0.35;")
                && text.contains("SURFACE_VANISHES_TO = -2.0;")
        );
        for name in ["GLOW_TIMES", "RIPPLE_ONE", "PLAIN_R", "EDGE_SOFT"] {
            assert_eq!(text.matches(&format!("float SURFACE_{name} ")).count(), 1, "{name}");
        }
    }

    /// The numbers that were typed in scene.frag until 2026-12-27.
    #[test]
    #[ignore = "needs the installed games: ANNO_GAMES"]
    fn the_games_say_what_covers_their_models() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let own = SurfaceShader::read(&game);
            println!("{:?}: {:?}", game.which, own.numbers);
            assert!(own.missing.is_empty(), "{:?}", own.missing);
            let is = |all: &[(&str, f64)]| {
                all.iter()
                    .for_each(|&(name, value)| assert_eq!(own.number(name), Some(value), "{name}"));
            };
            is(&[
                ("RELIEF_RANGE", 0.01),
                ("RELIEF_SHADOW", 6.0),
                ("GLOW_LOW", 0.35),
                ("GREY_G", 0.7154),
            ]);
            is(&[
                ("GLOW_TIMES", 4.0),
                ("GLOW_DAY_FROM", 0.9),
                ("GLOW_DAY_TO", 1.0),
                ("GLASS_POWER", 5.0),
            ]);
            is(&[
                ("ROUGH_LEAST", 0.01),
                ("SPREAD_LEAST", 0.00000001),
                ("HIDDEN_PART", 8.0),
                ("FACING_LEAST", 0.0001),
            ]);
            is(&[("EDGE_ONE", 5.55473), ("EDGE_TWO", 6.98316)]);
            is(&[("RELIEF_SUN", 0.5), ("RELIEF_SUN_LEAST", 0.3)]);
            is(&[("RIPPLE_ONE", 0.05), ("RIPPLE_TWO", 0.015), ("STORED", 2.2)]);
            match game.which {
                Which::Anno1800 => is(&[("PLAIN_R", 0.3), ("PLAIN_G", 0.37), ("PLAIN_B", 0.4)]),
                Which::Anno117 => {
                    is(&[("HAIR_LEAST", 0.01), ("HAIR_ROUGH_LEAST", 0.001), ("SHINE_POWER", 5.0)]);
                    is(&[("LAMP_LEAST", 0.1), ("LAMP_PART", 0.001)]);
                    is(&[
                        ("GLOW_STORED", 4.0),
                        ("GLOW_STEPS", 31.0),
                        ("EDGE_SOFT", 0.06),
                        ("BLEND_SHARP", 4.0),
                    ]);
                    is(&[
                        ("VANISHES_FROM", 0.3),
                        ("VANISHES_TO", 0.1),
                        ("SPLAT_LEAST", 0.1),
                        ("SPLAT_SHARP", 8.0),
                    ]);
                    is(&[("SPLAT_NONE", 0.3), ("SPLAT_ANY", 0.0001), ("SPLAT_TINT", 2.0)]);
                }
            }
        }
    }
}
