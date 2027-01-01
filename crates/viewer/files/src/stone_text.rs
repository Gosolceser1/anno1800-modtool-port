//! The shipped functions of prop_terrain.fx (Anno 1800) as GLSL, for the picture: rocks wear the stone of the landscape
//! from three sides (ENABLE_TERRAIN_MATERIAL), arctic ones ice and snow (ENABLE_ARCTIC_SHADING). psProp is taken once
//! for each setting of the two switches. The twin of the shader part of app/terrain_stone_1800.py.
//!
//! Left out, by name, because it needs the island that a rock stands on: cUseTerrainGrit, USE_TERRAIN_TINT and
//! cAdaptToTerrainNormal.
use crate::game::{Game, Which};
use crate::nodes::source::preprocessed;
use crate::shader_text::{HEAD, ShaderText};
use crate::shaders::code_of;

const EFFECT: &str = "data/shaders/fx/prop_terrain.fx";
const TERRAIN: &str = "data/shaders/include/functions_terrain.fxh";
const SHADOW: &str = "data/shaders/include/functions_shadow.fxh";
const BASICS: &str = "data/shaders/include/functions.fxh";
/// Here the shader has the surface, and goes on to light it.
const END: &str = "DitheredClip(";
/// The bits of `u_stone`.
pub const STONE: i32 = 1;
pub const FROST: i32 = 2;
const SWITCHES: [(i32, &str); 2] =
    [(STONE, "ENABLE_TERRAIN_MATERIAL"), (FROST, "ENABLE_ARCTIC_SHADING")];

/// What the engine supplies by other names.
const GLOBALS: &str = "#define DYNAMIC_LOOP_HINT
#define SAMPLETEXTURE2D_UPSCALED(name, sampler_, at) texture(name, at)
#define SAMPLETEXTURE2D_UPSCALED_GRAD(name, sampler_, at, dx, dy) textureGrad(name, at, dx, dy)
#define SAMPLETEXTURE2D_LOD(name, sampler_, at, level) textureLod(name, at, float(level))
#define MatrixFromRowVectors(a, b, c) mat3(a, b, c)
#define ddx dFdx
#define cPropDiffuseTex u_tex
#define cPropTerrainDiffuseTex u_stone_diffuse
#define cPropTerrainNormalTex u_stone_normal
#define cPropArcticSpecTex u_stone_spec
#define cPropTerrainArcticSpecTex u_stone_spec
#define cSubSurfaceTex u_stone_ice
#define cTerrainTexRepetition u_stone_numbers.x
#define cSubSurfaceTiling u_stone_numbers.y
#define cSubSurfaceDistortion u_stone_numbers.z
#define cSubSurfaceDepth u_stone_numbers.w
#define cLgtDirectionUncapped (-u_stone_sun * vec3(u_stone_side, 1.0, 1.0))
#define cLgtDiffuse u_sun_col
#define cShadowMap u_stone_sun_map
#define BRDF_SHADOW_RADIUS u_shadow_radius
vec3 AbsPow(vec3 f, float e) { return pow(abs(f), vec3(e)); }
struct StoneInput {
    ivec4 Position;
    vec2 TexCoord;
    vec3 PositionWS, NormalWS, TangentWS, BitangentWS;
};
vec4 stone_prop_normal(vec2 at) {       // without a map the surface is flat
    return u_has_normal == 1 ? texture(u_normal_map, at) : vec4(0.5, 0.5, 1.0, 1.0);
}
";
/// SampleCascadedShadowmapDelta with the viewer's own way into the map; the sum is that of functions_shadow.fxh, both
/// distances spread over the depth of the part (DepthRange). How far, in metres, what casts the shadow is
/// ahead of this place. 0: outside of the map.
const DELTA: &str = "
float GetShadowDelta(float radius, int count, vec3 place, ivec2 pixel) {
    vec3 at;
    if (radius <= 0.0 || count - 1 > u_shadow_poisson_count || !sun_place(v_world, at)) return 0.0;
    float metres = 2.0 / length(vec3(u_light_vp[0].z, u_light_vp[1].z, u_light_vp[2].z));
    for (int part = 0; part < u_sun_parts; ++part) {
        vec2 inside = (at.xy - u_sun_piece[part].xy) / u_sun_piece[part].zw;
        if (all(greaterThanEqual(inside, vec2(0.0))) && all(lessThanEqual(inside, vec2(1.0))))
            metres = u_sun_range[part].y - u_sun_range[part].x;
    }
    return (at.z - SampleShadowmapDelta(at.xy, at.z, radius, count)) * metres;
}
";
const CHOICE: &str = "
void stone_surface(StoneInput place, vec3 eye, out vec3 albedo, out vec3 normal, out float gloss,
                   out vec2 frost) {
    if (u_stone == 1) stone_1(place, eye, albedo, normal, gloss, frost);
    else if (u_stone == 2) stone_2(place, eye, albedo, normal, gloss, frost);
    else stone_3(place, eye, albedo, normal, gloss, frost);
}
";
/// What HLSL has in another form.
const SPELLINGS: [(&str, &str); 2] = [
    ("SAMPLETEXTURE2D_UPSCALED(cPropNormalTex, cAnisoWrapSampler,", "stone_prop_normal("),
    ("cShadowSampleOffsets[i].xy", "(u_shadow_poisson[i] / vec2(textureSize(cShadowMap, 0)))"),
];

/// `pow(abs(a), 2)` with as many exponents as *a* has parts: three, wherever the shaders write it so.
fn squares(text: &str) -> String {
    let mut parts = text.split("pow(abs(");
    let mut found = parts.next().unwrap_or("").to_owned();
    for part in parts {
        found.push_str("pow(abs(");
        match part.split_once("), 2)") {
            Some((name, rest))
                if name.chars().all(|own| own.is_alphanumeric() || "_.".contains(own)) =>
            {
                found.extend([name, "), vec3(2.0))", rest]);
            }
            _ => found.push_str(part),
        }
    }
    found
}

fn surface(effect: &str, variant: i32) -> Result<String, String> {
    let on: Vec<&str> =
        SWITCHES.iter().filter(|own| own.0 & variant != 0).map(|own| own.1).collect();
    let file = ShaderText::of(EFFECT, &preprocessed(effect, &on));
    let mut own = String::new();
    if variant & STONE != 0 {
        own += &file.structure("TerrainTexSamples")?;
        own += &file.function("SampleTerrainTextures")?;
    }
    let whole = file.function("psProp")?;
    let body = whole.split_once('{').and_then(|own| own.1.split_once(END));
    let body = body.ok_or_else(|| format!("{END} in psProp of {EFFECT}"))?.0;
    let frost = if variant & FROST != 0 { "specSample" } else { "vec2(0.0)" };
    own += &format!(
        "\nvoid stone_{variant}(StoneInput in_, vec3 cCamPosition, out vec3 made_albedo,\n    out vec3 made_normal, \
         out float made_gloss, out vec2 made_frost) {{\n    const bool simpleShader = false;\n{body}\n    \
         made_albedo = albedo;\n    made_normal = normalWS;\n    made_gloss = gloss;\n    made_frost = {frost};\n}}\n"
    );
    let own = own.replace("SampleTerrainTextures", &format!("SampleTerrainTextures_{variant}"));
    Ok(own.replace("TerrainTexSamples", &format!("TerrainTexSamples_{variant}")))
}

/// What the scene shader has to be given for its rocks.
pub fn stone_text(game: &Game) -> Result<String, String> {
    if game.which != Which::Anno1800 {
        return Err("Anno 117 has no such rocks here".into());
    }
    let read = |name: &str| game.bytes(name).map(|own| code_of(&String::from_utf8_lossy(&own)));
    let effect = read(EFFECT)?;
    let file = |name| read(name).map(|own| ShaderText::of(name, &preprocessed(&own, &[])));
    let (terrain, shadow, basics) = (file(TERRAIN)?, file(SHADOW)?, file(BASICS)?);
    let mut text = format!("{HEAD}{GLOBALS}");
    let mut take = |from: &ShaderText, names: &[&str]| -> Result<(), String> {
        for name in names {
            text += &(from.function(name)? + "\n");
        }
        Ok(())
    };
    take(&basics, &["ToFloat3", "AbsPow", "GammaToLinear", "LinearStep"])?;
    let shapes = [
        "GetTriPlanarWeights",
        "TransformTriPlanarNormalMapsToWS",
        "GetArcticTerrainGloss",
        "AddArcticTerrainIceEffect",
    ];
    take(&terrain, &shapes)?;
    take(&shadow, &["SampleShadowmapDelta"])?;
    text += DELTA;
    text += &(terrain.function("GetArcticTerrainSubSurfaceScattering")? + "\n");
    for variant in [STONE, FROST, STONE | FROST] {
        text += &surface(&effect, variant)?;
    }
    text += CHOICE;
    let text = SPELLINGS.iter().fold(text, |own, (from, to)| own.replace(from, to));
    Ok(squares(&text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_square_gets_an_exponent_for_each_part() {
        assert_eq!(
            squares("a pow(abs(b.xyz), 2) pow(abs(c), 3)"),
            "a pow(abs(b.xyz), vec3(2.0)) pow(abs(c), 3)"
        );
    }
}
