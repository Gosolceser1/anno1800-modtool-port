//! The curve that a game puts over its finished light, with the text of its own shaders: Anno 117
//! as `Tonemap` of tonemap.fxh (the way for a usual screen) and then `ExactLinearToGamma`
//! (composite.fx), Anno 1800 as posteffect_aa_bloom.fx: `LinearToGamma`, the exposure,
//! `ToneMappingLite`.
//!
//! Beside it the change of colours that Anno 117 reads its colour table and sharpens with.
//!
//! OURS: light below 0 is 0 in both games before anything else.
use anno_files::game::{Game, Which};
use anno_files::shader_text::ShaderText;

/// Where it stands in a shader that calls `game_tonemap`; before it `u_exposure`, `g_noise` and the
/// curve without a game have to stand.
const MARK: &str = "@CURVES@";
/// Where the change of colours stands; before it `u_white_point` has to stand.
const COLOR: &str = "@COLOR@";
const FUNCTIONS: &str = "data/shaders/include/functions.fxh";
const ROMAN: &str = "data/shaders/include/tonemap.fxh";
/// Its way to find edges knows how bright each colour is.
const EDGES: &str = "data/shaders/fx/smaa.fx";
/// Its quick ways to divide and to take a root, of AMD.
const QUICK: &str = "data/shaders/include/amd_ffx_a.fxh";
const STEAM: &str = "data/shaders/fx/posteffect_aa_bloom.fx";
/// Without it the effect of Anno 1800 bends the brightness and not each colour.
const EACH: &str = "#define TONE_MAPPING_LITE_PER_CHANNEL\n";

const ROMAN_ASKS: &str = "uniform vec2 u_tm_lows;  // globals.xml TonemapLowEdge, TonemapLowPower
#define cTonemapLowEdge u_tm_lows.x
#define cTonemapLowPower u_tm_lows.y
";
const ROMAN_CURVE: &str = "vec3 game_tonemap(vec3 c) {
    c = max(c * u_exposure, vec3(0.0));
    c = vec3(FixLows(c.r), FixLows(c.g), FixLows(c.b));
    return ExactLinearToGamma(ApproxACES(c) + g_noise);
}
";
const STEAM_ASKS: &str = "uniform float u_tm_max, u_tm_white;
#define cToneMappingMaxLinear u_tm_max
#define cToneMappingWhite u_tm_white
";
const STEAM_CURVE: &str = "vec3 game_tonemap(vec3 c) {
    c = LinearToGamma(max(c, vec3(0.0))) * u_exposure;
    return clamp(ToneMappingLite(c), 0.0, 1.0);
}
";
/// GLSL wants an exponent for each colour; the shipped text has one for all.
const COLOR_ASKS: &str = "#define MUL(v, m) ((m) * (v))
vec3 raised(vec3 own, float by) { return pow(own, vec3(by)); }
#define pow raised
";
const COLOR_CHANGES: &str = "#undef pow
vec3 to_normalized_2020(vec3 c) { return NormalizeRec2020(FromRec709ToRec2020(c), u_white_point); }
vec3 from_normalized_2020(vec3 c) {
    return FromRec2020ToRec709(DenormalizeRec2020(c, u_white_point));
}
vec3 pq_curve(vec3 c) { return ApplyST2048PQToNormalizedRec2020(c); }
";
/// What the text of AMD calls the words of GLSL.
const QUICK_ASKS: &str = "#define AF1 float
#define AU1 uint
#define AF1_(a) float(a)
#define AU1_(a) uint(a)
#define AF1_AU1(a) uintBitsToFloat(a)
#define AU1_AF1(a) floatBitsToUint(a)
";
/// Only Anno 117 asks for it.
const NO_COLOR: &str = "vec3 to_normalized_2020(vec3 c) { return c; }
vec3 from_normalized_2020(vec3 c) { return c; }
vec3 pq_curve(vec3 c) { return c; }
float brightness_2020(vec3 c) { return 0.0; }
float APrxLoRcpF1(float a) { return 1.0 / a; }
float APrxMedRcpF1(float a) { return 1.0 / a; }
float APrxLoSqrtF1(float a) { return sqrt(a); }
";
/// Where the curve of the game was not found.
const NONE: &str = "vec3 game_tonemap(vec3 c) { return agx_tonemap_srgb(c); }\n";

#[derive(Clone, Debug, PartialEq)]
pub struct Curves {
    tone: String,
    color: String,
}

impl Curves {
    /// Err: the function that is NOT FOUND.
    pub fn read(game: &Game) -> Result<Self, String> {
        let functions = ShaderText::read(game, FUNCTIONS)?;
        let own = |file| ShaderText::read(game, file);
        match game.which {
            Which::Anno117 => Self::roman(&functions, &own(ROMAN)?, &own(EDGES)?, &own(QUICK)?),
            Which::Anno1800 => Self::steam(&functions, &own(STEAM)?),
        }
    }

    fn roman(
        functions: &ShaderText,
        own: &ShaderText,
        edges: &ShaderText,
        quick: &ShaderText,
    ) -> Result<Self, String> {
        let shared = ["AbsPow", "ExactLinearToGamma", "ApproxACES"];
        let parts = [all(functions, &shared)?, ROMAN_ASKS.into(), own.function("FixLows")?];
        let changes = [
            "FromRec709ToRec2020",
            "FromRec2020ToRec709",
            "NormalizeRec2020",
            "DenormalizeRec2020",
            "ApplyST2048PQToNormalizedRec2020",
        ];
        let weights = edges.between("float3 weightsLuma = float3(", ')')?;
        let bright = format!(
            "float brightness_2020(vec3 c) {{ return dot(vec3({weights}), c); }}\n{COLOR_CHANGES}"
        );
        let mut quickly = QUICK_ASKS.to_owned();
        for name in ["APrxLoRcpF1", "APrxMedRcpF1", "APrxLoSqrtF1"] {
            // The file has it for several languages, a line for each; they are the same.
            let versions = quick.function_giving("AF1", name)?;
            quickly += versions.trim().lines().next().unwrap_or_default();
            quickly.push('\n');
        }
        let color = text_of(&[quickly, COLOR_ASKS.into(), all(functions, &changes)?], &bright);
        Ok(Self { tone: text_of(&parts, ROMAN_CURVE), color })
    }

    fn steam(functions: &ShaderText, own: &ShaderText) -> Result<Self, String> {
        let is_each = own.code().lines().any(|line| line.trim() == EACH.trim());
        let shared = all(functions, &["ToFloat3", "AbsPow", "LinearToGamma"])?;
        let each = if is_each { EACH } else { "" };
        let parts = [shared, STEAM_ASKS.into(), each.into(), own.function("ToneMappingLite")?];
        Ok(Self { tone: text_of(&parts, STEAM_CURVE), color: NO_COLOR.into() })
    }
}

/// HLSL calls constant what does not change any more; in GLSL its value has to be known.
fn text_of(parts: &[String], last: &str) -> String {
    format!("{}\n{last}", parts.join("\n").replace("const ", ""))
}

fn all(text: &ShaderText, names: &[&str]) -> Result<String, String> {
    let found: Result<Vec<_>, _> = names.iter().map(|name| text.function(name)).collect();
    Ok(found?.join("\n"))
}

/// *text* with the curve and the change of colours of the game in it.
pub(crate) fn into(text: &str, own: Option<&Curves>) -> String {
    text.replace(MARK, own.map_or(NONE, |own| &own.tone))
        .replace(COLOR, own.map_or(NO_COLOR, |own| &own.color))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs the installed games: ANNO_1800, ANNO_117"]
    fn the_games_have_their_curves() {
        let open = |name| Game::open(std::env::var_os(name).unwrap().as_ref()).unwrap();
        let Curves { tone: roman, color } = Curves::read(&open("ANNO_117")).unwrap();
        assert!(color.contains("78.84375") && color.contains("0.6274040"));
        assert!(color.contains("0.2627, 0.6780, 0.0593") && !color.contains("float3"));
        assert!(roman.contains("2.51") && roman.contains("12.92") && !roman.contains("const "));
        let steam = Curves::read(&open("ANNO_1800")).unwrap().tone;
        assert!(steam.contains(EACH) && steam.contains("1.0 / 2.2") && !steam.contains("float3"));
    }

    #[test]
    fn the_mark_goes_in_any_case() {
        assert_eq!(into("@CURVES@@COLOR@", None), format!("{NONE}{NO_COLOR}"));
        let own = Curves { tone: "b".into(), color: "c".into() };
        assert_eq!(into("a @CURVES@ @COLOR@", Some(&own)), "a b c");
    }
}
