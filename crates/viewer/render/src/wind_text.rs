//! How the wind of a game moves corners, with the text of its own shaders: Anno 1800
//! `ComputeWind` (functions.fxh), `ComputeFieldWind` (functions_prop.fxh) and `ApplyWindRipplesVS`
//! (functions_environment.fxh), Anno 117 `ComputeWind` and `ComputeFieldWind`
//! (functions_wind.fxh), `ComputeRiverMovement` (functions_vegetation.fxh) and the ripples. They
//! come in the place of our functions of the same job in the vertex shaders.
//!
//! OURS: a direction of length 0 stays 0 (HLSL gives no number there), and the distance from which
//! on Anno 117 has no wind is `u_wind_fade`, read from the same file, for the wind of a show that
//! blows everywhere.
use anno_files::game::{Game, Which};
use anno_files::shader_text::{HEAD, ShaderText};

const INCLUDES: &str = "data/shaders/include/";

/// What the shipped text calls our names for.
const SHARED: &str = "
vec4 noise_at(vec2 uv, float level) { return wind_noise(uv); }
vec4 ripple_at(vec2 uv, float level) { return textureLod(u_wind_ripple, uv, level); }
vec2 way_of(vec2 v) { float l = length(v); return l > 0.0 ? v / l : vec2(0.0); }
vec3 way_of(vec3 v) { float l = length(v); return l > 0.0 ? v / l : vec3(0.0); }
#define normalize way_of
#define fmod(x, y) ((x) - (y) * trunc((x) / (y)))
#define cNoiseTex2 noise_at
#define cWindRippleTiling u_ripple_tiling
#define cWindRippleSpeed u_ripple_speed
#define cWindRippleMeshIntensity u_ripple_mesh_intensity
";
/// The shipped text ends here.
const ENDS: &str = "\n#undef normalize\n";

const STEAM_ASKS: &str = "#define cTimer vec4(u_wind_time)
#define cWindDirection g_wind.xy
#define cWindStrength g_wind.z
#define cAccumulatedWind u_wind_way
#define cWindRippleTex ripple_at
float g_color_boost = 0.0;
#define cWindColorBoost g_color_boost
#define SAMPLETEXTURE2D_LOD(picture, way, uv, level) picture(uv, level)
";
const ROMAN_ASKS: &str = "vec4 gust_at(vec2 uv, float level) { return wind_gust_tex(uv); }
#define cWindTex gust_at
#define SAMPLETEXTURE2D_LOD(picture, way, uv, level) picture(uv, level)
#define SAMPLE_BINDLESS_TEXTURE2D_LOD(picture, way, uv, level) ripple_at(uv, level)
#define MATERIAL_TEX_INDEX(kind, name) 0
#define MATERIAL_CONSTANT(kind, name) name
#define float4x3 mat3
#define GetNormaldMatrix(own) (own)
float g_move_frequency = 0.0;
float g_move_amount = 0.0;
#define cMoveFrequency g_move_frequency
#define cMoveAmount g_move_amount
struct ModelPlantStruct {
    float cGlobalWindHeightExponent, cGlobalWindMoveDistance, cGlobalWindFrequency;
    float cGlobalWindDirectionalAdherence, cBranchWindMoveDistance;
    float cLeafRipplesFrequency, cLeafRipplesMoveDistance;
};
float GetWindDistanceFactor(vec3 own) {
    float far = length(u_wind_eye.xyz - own) * u_wind_eye.w;
    float near = u_wind_fade.x == u_wind_fade.y ? 1.0
        : clamp((far - u_wind_fade.x) / (u_wind_fade.y - u_wind_fade.x), 0.0, 1.0);
    return mix(near, 1.0, u_wind_fade.z);
}
";

/// Ours, which go, as they begin; each ends with a brace of its own line.
const OURS: [&str; 10] = [
    "float wind_rand(",
    "vec3 compute_wind(",
    "vec3 compute_field_wind(",
    "vec3 wind_ripple_move(",
    "uint wind117_tea(",
    "vec3 wind117_unit(",
    "vec2 wind117_unit2(",
    "float wind117_gust(",
    "vec3 wind117_move(",
    "vec3 wind117_river(",
];
/// Before it the shipped ones come.
const CALLER: &str = "\nvec3 plant_wind(";

/// What calls the text of Anno 1800.
const STEAM: &str =
    "vec3 compute_wind(vec3 p, float pos_os_y, vec2 centre, vec3 normal, float leaf, float trunk) {
    ComputeWind(p, vec3(0.0, pos_os_y, 0.0), vec3(centre.x, 0.0, centre.y), normal, leaf, trunk);
    return p;
}
vec3 compute_field_wind(vec3 p, float scale_y, float pos_os_y, float color_boost) {
    g_color_boost = color_boost;
    ComputeFieldWind(p, scale_y, g_wind_boost, vec3(0.0, pos_os_y, 0.0));
    return p;
}
vec3 wind_ripple_move(vec3 p, float pos_os_y, float vertex_alpha) {
    float strength = g_wind.z;
    if (u_ripple_vertex_color == 1) g_wind.z *= vertex_alpha;
    ApplyWindRipplesVS(p, vec3(0.0, pos_os_y, 0.0), vec3(0.0));
    g_wind.z = strength;
    return p;
}
";
const ROMAN: &str = "vec3 compute_field_wind(vec3 p, float scale_y, float pos_os_y, float color_boost) {
    float travel;
    ComputeFieldWind(u_wind_time, g_wind.xy, g_wind.z, p, scale_y, vec3(0.0, pos_os_y, 0.0), travel);
    g_wind_boost = 1.0 + travel * color_boost;
    return p;
}
vec3 wind_ripple_move(vec3 p, float pos_os_y, float vertex_alpha) {
    float strength = g_wind.z * (u_ripple_vertex_color == 1 ? vertex_alpha : 1.0);
    ApplyWindRipplesVS(p, vec3(0.0, pos_os_y, 0.0), vec3(0.0), u_wind_way, g_wind.xy, strength);
    return p;
}
vec3 wind117_move(vec3 rest, float pos_os_y, vec2 centre, float leaf, vec4 a, vec4 b, vec4 c) {
    vec3 p = rest;
    ModelPlantStruct own = ModelPlantStruct(a.x, b.x, b.y, b.z, b.w, c.x, c.y);
    ComputeWind(own, u_wind_time, g_wind.xy, g_wind.z, u_wind_way, p, vec3(0.0, pos_os_y, 0.0),
                vec3(centre.x, 0.0, centre.y), leaf, a.w, g_wind_boost);
    return mix(p, rest, saturate(@STAYS@));
}
vec3 wind117_river(vec3 p, vec2 river, float mask, float frequency, float amount) {
    g_move_frequency = frequency;
    g_move_amount = amount;
    // Its matrix turns the x of the plant into the way of the river; the mask is a length.
    mat3 turns = mat3(vec3(river.x, 0.0, river.y), vec3(0.0), vec3(0.0));
    ComputeRiverMovement(p, vec3(mask, 0.0, 0.0), turns, u_wind_time);
    return p;
}
";
/// Of what the other game has, and of what was not found, nothing moves.
const NO_TREE: &str =
    "vec3 compute_wind(vec3 p, float a, vec2 b, vec3 c, float d, float e) { return p; }\n";
const NO_FIELD: &str = "vec3 compute_field_wind(vec3 p, float a, float b, float c) { return p; }\n";
const NO_RIPPLE: &str = "vec3 wind_ripple_move(vec3 p, float a, float b) { return p; }\n";
const NO_ROMAN: &str =
    "vec3 wind117_move(vec3 p, float a, vec2 b, float c, vec4 d, vec4 e, vec4 f) { return p; }
vec3 wind117_river(vec3 p, vec2 a, float b, float c, float d) { return p; }\n";

#[derive(Clone, Debug)]
pub struct WindText(String);

impl WindText {
    /// Err: the function that is NOT FOUND.
    pub fn read(game: &Game) -> Result<Self, String> {
        let own = |file: &str| ShaderText::read(game, &format!("{INCLUDES}{file}"));
        let (basics, ripples) = (own("functions.fxh")?, own("functions_environment.fxh")?);
        let ripples = all(&ripples, &["GetWindRippleCoords", "ApplyWindRipplesVS"])?;
        let curves = all(&basics, &["AbsPow", "LinearStep", "SmoothStep"])?;
        if game.which == Which::Anno1800 {
            let tree = all(&basics, &["Rand", "ComputeWind"])?;
            let field = own("functions_prop.fxh")?.function("ComputeFieldWind")?;
            let texts = [STEAM_ASKS, &curves, &tree, &field, &ripples];
            return Ok(Self::of(&texts, &format!("{STEAM}{NO_ROMAN}")));
        }
        let wind = own("functions_wind.fxh")?;
        #[rustfmt::skip]
        let names = [
            "Oscillate", "WindGustStrength", "GlobalWindSpeedTree", "BranchWind", "LeafRippleSpeedTree",
        ];
        let parts = all(&wind, &names)?;
        // Of its versions that one which is told the numbers of the plant.
        let ends = "windStrengthGusts * windStrength);\n}";
        let tree = wind.passage("void ComputeWind(in ModelPlantStruct", ends)?;
        let field = wind.function("ComputeFieldWind")?;
        let river = own("functions_vegetation.fxh")?.function("ComputeRiverMovement")?;
        let random = seeds(&basics.function("TeaRand")?);
        let defines = own("defines.fxh")?;
        let turn = defines.code().lines().find(|line| line.starts_with("#define TWOPI"));
        let turn = turn.ok_or("NOT FOUND in defines.fxh: TWOPI")?;
        // How much of its place a plant keeps where nothing burns.
        let common = own("model_common.fxh")?;
        let before = "lerp(currWindPos, currPositionWS, saturate(wildfireIntensity +";
        let calls = format!("{ROMAN}{NO_TREE}").replace("@STAYS@", common.between(before, ')')?);
        let texts = [turn, ROMAN_ASKS, &curves, &random, &parts, &tree, &field, &river, &ripples];
        Ok(Self::of(&texts, &calls))
    }

    /// Nothing moves.
    pub fn still() -> Self {
        Self(format!("{NO_TREE}{NO_FIELD}{NO_RIPPLE}{NO_ROMAN}"))
    }

    fn of(texts: &[&str], calls: &str) -> Self {
        let text: Vec<String> = texts.join("\n").lines().map(spelled).collect();
        Self(format!("{HEAD}{SHARED}{}{ENDS}{calls}", text.join("\n")))
    }

    /// The vertex shader *text* with them instead of ours.
    pub fn put_in(&self, text: &str) -> String {
        let mut text = text.replace("\r\n", "\n");
        for begins in OURS {
            let Some(at) = text.find(&format!("\n{begins}")) else { continue };
            let Some(long) = text[at..].find("\n}\n") else { continue };
            text.replace_range(at + 1..at + long + 3, "");
        }
        text.replacen(CALLER, &format!("\n{}{}", self.0, &CALLER[1..]), 1)
    }
}

fn all(text: &ShaderText, names: &[&str]) -> Result<String, String> {
    let found: Result<Vec<_>, _> = names.iter().map(|name| text.function(name)).collect();
    Ok(found?.join("\n"))
}

/// What GLSL wants written otherwise in a *line*: what is worked out at run time is no constant, a
/// vector is not made of one number by itself, and `true` is no number for `#if`.
pub(crate) fn spelled(line: &str) -> String {
    let line = line.replace("const ", "").replace("#if true", "#if 1");
    let bare = line.trim();
    let own = ["vec2", "vec3", "vec4"].into_iter().find(|own| bare.starts_with(&format!("{own} ")));
    let parts = own.zip(bare.strip_suffix(';').and_then(|own| own.split_once('=')));
    match parts {
        Some((kind, (name, value))) => format!("{name}= {kind}({value} );"),
        None => line,
    }
}

/// `TeaRand` with the numbers without a sign that the reader takes for others.
fn seeds(text: &str) -> String {
    let is_word = |own: char| own.is_ascii_alphanumeric() || own == '_';
    let (mut found, mut left) = (String::new(), text);
    while let Some(first) = left.chars().next() {
        let ends = left.find(|own| !is_word(own)).unwrap_or(left.len()).max(first.len_utf8());
        match &left[..ends] {
            "int" => found.push_str("uint"),
            number if first.is_ascii_digit() => found.push_str(&format!("{number}u")),
            other => found.push_str(other),
        }
        left = &left[ends..];
    }
    found + "\nuint TeaRand(int a, int b) { return TeaRand(uint(a), uint(b)); }\n"
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::versions::{DEPTH_VERTEX, SKINNED_DEPTH_VERTEX, SKINNED_VERTEX, VERTEX};

    #[test]
    fn ours_go_and_what_calls_them_stays() {
        for text in [VERTEX, SKINNED_VERTEX, DEPTH_VERTEX, SKINNED_DEPTH_VERTEX] {
            let own = WindText::still().put_in(text);
            for begins in OURS {
                assert_eq!(text.matches(&format!("\n{begins}")).count(), 1, "{begins}");
                let many = own.matches(&format!("\n{begins}")).count();
                assert_eq!(many, usize::from(WindText::still().0.contains(begins)), "{begins}");
            }
            assert!(own.contains("\nvec3 plant_wind(") && !own.contains("0.8127687481"));
            assert!(own.contains("\nvec4 wind_gust_tex(") && !own.contains("43758.5453"));
        }
    }

    #[test]
    fn a_line_is_spelled_as_glsl_wants_it() {
        assert_eq!(spelled("\tconst float a = b;"), "\tfloat a = b;");
        assert_eq!(spelled("\tvec2 a = 0.0;"), "vec2 a = vec2( 0.0 );");
        assert_eq!(spelled("#if true"), "#if 1");
        assert!(
            seeds("int f(int a) { return a >> 0x5; }")
                .starts_with("uint f(uint a) { return a >> 0x5u;")
        );
    }

    #[test]
    #[ignore = "needs the installed games: ANNO_1800, ANNO_117"]
    fn the_games_have_their_wind() {
        let open = |name| Game::open(std::env::var_os(name).unwrap().as_ref()).unwrap();
        for (game, wanted) in [("ANNO_117", "0.8127687481"), ("ANNO_1800", "43758.5453")] {
            let own = WindText::read(&open(game)).unwrap();
            assert!(!own.0.contains("float3") && !own.0.contains("const "));
            let own = own.put_in(VERTEX);
            assert!(own.contains(wanted));
            if let Some(folder) = std::env::var_os("ANNO_INTO") {
                std::fs::write(std::path::Path::new(&folder).join(format!("{game}.vert")), own)
                    .unwrap();
            }
        }
    }
}
