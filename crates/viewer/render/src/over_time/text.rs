//! The passes of the shipped smaa.fx, spelled as GLSL. No formula of the game is written here: its functions are taken
//! as they stand, and where the two languages differ a piece of them is replaced (`FIXES`). A piece that is not
//! there any more is NOT FOUND.
use anno_files::game::Game;
use anno_files::shader_text::{HEAD, ShaderText};
use anno_files::taa_117::TimeRules;

const EFFECT: &str = "data/shaders/fx/smaa.fx";
const FUNCTIONS: &str = "data/shaders/include/functions.fxh";
const REPROJECTION: &str = "data/shaders/include/functions_reprojection.fxh";
const DEFINES: &str = "data/shaders/include/defines.fxh";

const OWN: &str = include_str!("../../shaders/over_time.glsl");
const GATHER: &str = include_str!("../../shaders/over_time_gather.glsl");
const COVER: &str = include_str!("../../shaders/over_time_cover.glsl");

/// See-through things have it in the stencil.
const SEEN_THROUGH: &str = "NO_TEMPORAL_RESOLUTION_STENCIL_REF";
const LIGHT: &str = "r11f_g11f_b10f";

/// A pass: its functions in smaa.fx, those of functions.fxh, the pictures that it writes with their formats, those
/// that it reads, and its call.
pub(super) struct Pass {
    own: &'static [&'static str],
    common: &'static [&'static str],
    pub writes: &'static [(&'static str, &'static str)],
    pub reads: &'static [&'static str],
    /// Shared by a group of 64 pixels.
    shared: &'static [&'static str],
    covers: bool,
    call: &'static str,
}

pub(super) const PASSES: [Pass; 5] = [
    // 2: the edges, and the greatest depth around each pixel.
    Pass {
        own: &["DilationTriplet", "DilateFetch", "DilateStore", "csSMAAEdges"],
        common: &[
            "FromRec709ToRec2020",
            "NormalizeRec2020",
            "ApplyST2048PQToNormalizedRec2020",
            "LinearToHDR10",
        ],
        writes: &[("cEdgeTextureRW", "rgba8"), ("cDilatedMaxDepthRW", "r16f")],
        reads: &["cColorBufferRO", "cDepthBuffer"],
        shared: &["groupshared uint3 g_DilateTripletLocMinMax"],
        covers: false,
        call: "csSMAAEdges(at, ivec2(gl_LocalInvocationID.xy), true);",
    },
    // 3: how much of each edge's pixels its neighbours get. The game lists the edges first and works on those; here
    // each pixel without one ends at once, which gives the same.
    Pass {
        own: &[
            "TexelIDToTS",
            "Gather4",
            "CountEdgeLengthLeft",
            "CountEdgeLengthRight",
            "CountEdgeLengthUp",
            "CountEdgeLengthDown",
            "CountEdgeLengthDiagRising",
            "CountEdgeLengthDiagFalling",
            "GetHorizontalIntersections",
            "GetVerticalIntersections",
            "GetRisingDiagonalIntersections",
            "GetFallingDiagonalIntersections",
            "AdjustHorizontalCorners",
            "AdjustVerticalCorners",
            "csSMAACalcWeights",
        ],
        common: &[],
        writes: &[("cWeightsTextureRW", "rgba8")],
        reads: &["cEdgeTextureRO", "cAreaLUT"],
        shared: &[],
        covers: false,
        call: "imageStore(cWeightsTextureRW, at.xy, vec4(0.0)); csSMAACalcWeights(at);",
    },
    // 4: the neighbours are blended, with the cover as the game does it for its portraits.
    Pass {
        own: &["TexelIDToTS", "csSMAABlend"],
        common: &[],
        writes: &[("cCurrSamplesRW", LIGHT), ("cAlphaBufferRW", "r8")],
        reads: &["cWeightsTextureRO", "cColorBufferRO", "cAlphaCopyRO"],
        shared: &[],
        covers: false,
        call: "csSMAABlend(at, true);",
    },
    // 5: this picture and the one before, which was shifted the other way.
    Pass {
        own: &["TexelIDToTS", "Reproject", "NeighborhoodStencilFlags", "csSMAAResolve"],
        common: &["CoordinatesTStoPS", "CoordinatesPStoTS", "DepthToViewZInf"],
        writes: &[
            ("cCurrVSDepthRW", "r16f"),
            ("cResolvedColorRW", LIGHT),
            ("cResolvedAlphaRW", "r16f"),
            ("o_cover", "r16f"),
        ],
        reads: &[
            "cCurrSamples",
            "cLastSamples",
            "cDilatedMaxDepthRO",
            "cStencilBuffer",
            "cVelocity",
            "cCompVSDepthRO",
            "cLastVSDepthRO",
            "u_cover_now",
            "u_cover_last",
        ],
        shared: &[],
        covers: true,
        call: "csSMAAResolve(at, 0);",
    },
    // 6: what came out before stays for the most part.
    Pass {
        own: &[
            "TexelIDToTS",
            "YCoCgClip",
            "ClipHistory",
            "Reproject",
            "IsValidTexcoord",
            "SampleTextureGaussWeightedRGB",
            "CalcLocalContrast",
            "NanCheckColour",
            "LoadNeighborhoodTriplet",
            "LoadNeighborhood",
            "GetNeighborhood",
            "csSMAAFilter",
        ],
        common: &[
            "CoordinatesTStoPS",
            "CoordinatesPStoTS",
            "DepthToViewZInf",
            "PSToTexCoord",
            "RGBtoYCoCg",
            "YCoCgtoRGB",
            "MitchellNetravaliFilterWeight",
            "SampleBicubicCombined",
        ],
        writes: &[("cResultRW", LIGHT), ("cResultDepthRW", "r16f"), ("o_cover", "r16f")],
        reads: &[
            "cDepthBuffer",
            "cStencilBuffer",
            "cVelocity",
            "cCurrSamples",
            "cResolvedColorRO",
            "cResolvedAlphaRO",
            "cFeedback",
            "cFeedbackDepthRO",
            "cCurrVSDepth",
            "u_cover_now",
            "u_cover_last",
        ],
        shared: &[
            "groupshared float  g_NeighborhoodMin",
            "groupshared float  g_NeighborhoodMax",
            "groupshared float2 g_NeighborhoodVel",
        ],
        covers: true,
        call: "csSMAAFilter(at, ivec3(gl_LocalInvocationID), 0);",
    },
];

impl Pass {
    pub fn name(&self) -> &'static str {
        self.own.last().copied().unwrap_or_default()
    }
}

/// The first one, which is not the game's: its pictures.
pub(super) const GATHERED: [(&str, &str); 5] = [
    ("o_color", LIGHT),
    ("o_depth", "r32f"),
    ("o_moved", "rg16f"),
    ("o_stencil", "r8"),
    ("o_cover", "r8"),
];

/// Pictures with fewer than four numbers that are read without saying so.
const FETCHES: [(&str, &str); 14] = [
    ("cStencilBuffer", "FETCH_STENCIL"),
    ("cDilatedMaxDepthRO", "FETCH_X"),
    ("cCompVSDepthRO", "FETCH_X"),
    ("cLastVSDepthRO", "FETCH_X"),
    ("cFeedbackDepthRO", "FETCH_X"),
    ("cResolvedAlphaRO", "FETCH_X"),
    ("cVelocity", "FETCH_XY"),
    ("cLastSamples", "FETCH_XYZ"),
    ("cResolvedColorRO", "FETCH_XYZ"),
    ("cColorBufferRO", "FETCH_XYZ"),
    ("cCurrSamples", "FETCH_XYZ"),
    ("cFeedback", "FETCH_XYZ"),
    ("cEdgeTextureRO", "TEXELFETCH2D"),
    ("cDepthBuffer", "TEXELFETCH2D"),
];

/// What GLSL spells differently, beyond `ShaderText`: the function that has it, there, here.
const FIXES: [(&str, &str, &str); 54] = [
    ("ApplyST2048PQToNormalizedRec2020", "pow(abs(color), m1)", "pow(abs(color), vec3(m1))"),
    ("ApplyST2048PQToNormalizedRec2020", "(1 + c3 * cp), m2)", "(1 + c3 * cp), vec3(m2))"),
    ("SampleBicubicCombined", "sampler2D<vec3>", "sampler2D"),
    (
        "SampleBicubicCombined",
        "= floor(texLocation - vec2(0.5f, 0.5f));",
        "= ivec2(floor(texLocation - vec2(0.5f, 0.5f)));",
    ),
    ("SampleBicubicCombined", "vec3 result = 0.0f;", "vec3 result = vec3(0.0f);"),
    ("SampleBicubicCombined", "SAMPLETEXTURE2D_LOD(", "SAMPLE_RGB("),
    ("DilationTriplet", ", 0, texSize)", ", ivec2(0), texSize)"),
    ("DilationTriplet", ".x : minValue;", ".x : int(minValue);"),
    ("DilateFetch", "all(dtID.xy < texSize)", "all(lessThan(dtID.xy, texSize))"),
    ("DilateStore", "all(dtID.xy < texSize)", "all(lessThan(dtID.xy, texSize))"),
    ("csSMAAEdges", "uniform bool", "bool"),
    (
        "csSMAAEdges",
        "ivec2 isCandidate = (testContrasts > PARAM_THRESHOLD);",
        "bvec2 isCandidate = greaterThan(testContrasts, vec2(PARAM_THRESHOLD));",
    ),
    (
        "csSMAAEdges",
        "ivec2 hasHighContrast = (testContrasts > 0.5f * maxContrast);",
        "bvec2 hasHighContrast = greaterThan(testContrasts, 0.5f * maxContrast);",
    ),
    ("csSMAAEdges", "ivec2 isEdge;", "bvec2 isEdge;"),
    (
        "GetVerticalIntersections",
        "((gatherValueTop.g & NEIGHBOR_BOTTOMRIGHT)))",
        "((gatherValueTop.g & NEIGHBOR_BOTTOMRIGHT) != 0))",
    ),
    (
        "GetVerticalIntersections",
        "((gatherValueBot.g & NEIGHBOR_BOTTOMRIGHT)))",
        "((gatherValueBot.g & NEIGHBOR_BOTTOMRIGHT) != 0))",
    ),
    ("csSMAACalcWeights", "int numEdgeSamples = cEdgeSampleCounter.Load(0);", ""),
    ("csSMAACalcWeights", "int sampleIndex = dtID.x + dtID.y * 8u;", ""),
    (
        "csSMAACalcWeights",
        "if (sampleIndex < numEdgeSamples)",
        "if (fetched(cEdgeTextureRO, dtID.xy).xy != vec2(0.0))",
    ),
    ("csSMAACalcWeights", "UnpackSampleLocation(cEdgeSampleList[sampleIndex])", "dtID.xy"),
    ("csSMAACalcWeights", "vec4 weights = 0.0f;", "vec4 weights = vec4(0.0f);"),
    (
        "csSMAACalcWeights",
        "texelID += distances - ivec2(1, 1);",
        "texelID += ivec2(distances) - ivec2(1, 1);",
    ),
    ("csSMAACalcWeights", "cFrameCounter % cNumSubsamples", "cFrameCounter % NUM_BAKEDSUBSAMPLES"),
    ("csSMAABlend", "uniform bool", "bool"),
    ("csSMAABlend", "all(dtID.xy < viewportSize)", "all(lessThan(dtID.xy, viewportSize))"),
    ("csSMAABlend", "dot(allWeights, 1.0f)", "dot(allWeights, vec4(1.0f))"),
    ("csSMAABlend", "dot(blendWeights, 1.0f)", "dot(blendWeights, vec2(1.0f))"),
    ("csSMAAResolve", "uniform int", "int"),
    ("csSMAAResolve", "all(dtID.xy < ivec2(texSize))", "all(lessThan(dtID.xy, ivec2(texSize)))"),
    ("csSMAAResolve", "cCameraBuffer[cameraID].ProjDesc", "camera_ProjDesc"),
    ("csSMAAResolve", "cCameraBuffer[CAMERA_MAIN].MtxDepthProjection", "camera_MtxDepthProjection"),
    (
        "csSMAAResolve",
        "= ivec2(prevPositionTS * texSize);",
        "= max(ivec2(prevPositionTS * texSize), ivec2(0));",
    ),
    (
        "csSMAAResolve",
        "((stencil.Union & overlayBitmask) == overlayBitmask)",
        "int((stencil.Union & overlayBitmask) == overlayBitmask)",
    ),
    ("csSMAAResolve", "= ((stencil.Center &", "= int((stencil.Center &"),
    ("csSMAAResolve", "(overlayReject) ?", "(overlayReject != 0) ?"),
    ("csSMAAResolve", "(alwaysReject) ?", "(alwaysReject != 0) ?"),
    (
        "csSMAAResolve",
        "(currStencil & NO_TEMPORAL_RESOLUTION_STENCIL_REF) ?",
        "((currStencil & NO_TEMPORAL_RESOLUTION_STENCIL_REF) != 0) ?",
    ),
    // It puts its samples back as they are.
    (
        "csSMAAResolve",
        "half3 currSample = cCurrSamplesRW[dtID.xy];",
        "half3 currSample = FETCH_XYZ(cCurrSamples, dtID.xy, 0);",
    ),
    ("csSMAAResolve", "cCurrSamplesRW[dtID.xy] = currSample;", ""),
    (
        "csSMAAResolve",
        "= mix(lastSample, currSample, weight);",
        "= mix(lastSample, currSample, weight); cover_joined(dtID.xy, prevPositionIndex, weight);",
    ),
    ("YCoCgClip", "vec3 dist = 0.0f;", "vec3 dist = vec3(0.0f);"),
    ("ClipHistory", "sampler2D<vec3>", "sampler2D"),
    ("SampleTextureGaussWeightedRGB", "sampler2D<vec3>", "sampler2D"),
    ("SampleTextureGaussWeightedRGB", "vec3 value = 0.0;", "vec3 value = vec3(0.0);"),
    ("CalcLocalContrast", "sampler2D<vec3>", "sampler2D"),
    ("csSMAAFilter", "uniform int", "int"),
    ("csSMAAFilter", "cCameraBuffer[cameraID].ProjDesc", "camera_ProjDesc"),
    ("csSMAAFilter", "cCameraBuffer[CAMERA_JITTERED].MtxJitterInv", "camera_MtxJitterInv"),
    (
        "csSMAAFilter",
        "= ivec2(prevPositionTS * texSize);",
        "= max(ivec2(prevPositionTS * texSize), ivec2(0));",
    ),
    (
        "csSMAAFilter",
        "cCurrVSDepthRW[ivec2(threadUV * texSize)]",
        "FETCH_X(cCurrVSDepth, ivec2(threadUV * texSize), 0)",
    ),
    ("csSMAAFilter", "(skippedSample) ?", "(skippedSample != 0) ?"),
    ("csSMAAFilter", "1 - (int(skippedSample) > 0)", "1 - int(skippedSample > 0)"),
    ("csSMAAFilter", "return;", "cover_filtered(dtID.xy, prevPositionTS, 1.0); return;"),
    (
        "csSMAAFilter",
        "cResultRW[dtID.xy] = result;",
        "cResultRW[dtID.xy] = result; cover_filtered(dtID.xy, prevPositionTS, lerpParam);",
    ),
];

/// What the edges are listed with, for the pass after them: it is not needed here (`PASSES`).
const LIST: (&str, &str) = ("int baseIndex;", "PackSampleLocation(dtID.xy);");

/// What a function can give beyond what `ShaderText::function` looks for.
const KINDS: [&str; 6] = ["uint2", "uint3", "int2", "half", "half2", "half3"];

/// All programs: `gather`, then `PASSES`. Err: what was not found.
pub fn sources(game: &Game, rules: &TimeRules) -> Result<Vec<String>, String> {
    let [effect, functions, reprojection, defines] =
        [EFFECT, FUNCTIONS, REPROJECTION, DEFINES].map(|own| ShaderText::read(game, own));
    let texts = (effect?, functions?, reprojection?, defines?);
    let seen = texts.3.define(SEEN_THROUGH)?;
    let gather =
        format!("{OWN}{seen}#define SEEN_THROUGH {SEEN_THROUGH}\n{}{GATHER}", pictures(&GATHERED));
    let all = PASSES.iter().map(|own| source(&texts, rules, own));
    std::iter::once(Ok(gather)).chain(all).collect()
}

type Texts = (ShaderText, ShaderText, ShaderText, ShaderText);

fn source(
    (effect, functions, reprojection, defines): &Texts,
    rules: &TimeRules,
    pass: &Pass,
) -> Result<String, String> {
    let mut found = format!("{OWN}{HEAD}");
    for (name, own) in &rules.numbers {
        found.push_str(&format!("#define {name} {own}\n"));
    }
    found.push_str(&format!(
        "#define DEFAULT_HDR_WHITEPOINT {:?}\n#define NAN_CHECK\n",
        rules.white_point
    ));
    if effect.code().contains("#define COLOURCLIP_VARIANCE_BASED") {
        found.push_str("#define COLOURCLIP_VARIANCE_BASED\n");
    }
    for name in [SEEN_THROUGH, "NO_POST_COLORIZATION_STENCIL_REF", "FLT_16BIT_MAX"] {
        found.push_str(&defines.define(name)?);
    }
    found.push_str(&reprojection.define("MAX_REPROJECTION_DISTANCE")?);
    let kinds = ["HORIZONTAL", "VERTICAL", "DIAGONAL"];
    let ends = [
        ["NONE", "UP", "DOWN", "BOTH"],
        ["NONE", "LEFT", "RIGHT", "BOTH"],
        ["NONE", "VERTICAL", "HORIZONTAL", "BOTH"],
    ];
    let patterns = kinds
        .iter()
        .zip(ends)
        .flat_map(|(kind, ends)| ends.map(|end| format!("{kind}PATTERN_{end}")));
    let types =
        ["HORIZONTAL", "VERTICAL", "DIAGRISE", "DIAGFALL"].map(|own| format!("EDGETYPE_{own}"));
    let own = ["PARAM_THRESHOLD", "PARAM_ROUNDING"].map(String::from);
    for name in patterns.chain(types).chain(own) {
        found.push_str(&effect.define(&name)?);
    }
    found.push_str(&effect.passage("static const uint NEIGHBOR_INVALID", "};")?);
    found.push('\n');
    for name in ["NeighborhoodInfo", "StencilNeighborhood"] {
        found.push_str(&effect.structure(name)?);
    }
    for own in pass.shared {
        found.push_str(&effect.passage(own, ";")?);
        found.push('\n');
    }
    found.push_str(&pictures(pass.writes));
    for name in pass.reads.iter().filter(|own| !own.starts_with("u_cover")) {
        found.push_str(&format!("uniform sampler2D {name};\n"));
    }
    if pass.covers {
        found.push_str(COVER);
    }
    for name in pass.common {
        let text = match *name {
            "DepthToViewZInf" => functions.function_giving("float", name),
            _ => functions.function(name),
        };
        found.push_str(&spelled(name, &text?, FUNCTIONS)?);
    }
    for name in pass.own {
        let text = match *name {
            "GetNeighborhood" => effect.function_giving("NeighborhoodInfo", name),
            "NeighborhoodStencilFlags" => effect.function_giving("StencilNeighborhood", name),
            _ => effect.function(name).or_else(|why| {
                let mut kinds = KINDS.iter();
                kinds.find_map(|kind| effect.function_giving(kind, name).ok()).ok_or(why)
            }),
        };
        found.push_str(&spelled(name, &text?, EFFECT)?);
    }
    Ok(format!("{found}void main() {{ ivec3 at = ivec3(gl_GlobalInvocationID); {} }}\n", pass.call))
}

/// The pictures that a program writes, unit by unit.
fn pictures(own: &[(&str, &str)]) -> String {
    let one = |(unit, (name, format)): (usize, &(&str, &str))| {
        format!("layout({format}, binding = {unit}) writeonly uniform image2D {name};\n")
    };
    own.iter().enumerate().map(one).collect()
}

fn spelled(name: &str, text: &str, file: &str) -> Result<String, String> {
    let lines = text.lines().map(|own| own.split_whitespace().collect::<Vec<_>>().join(" "));
    let mut text = lines.filter(|own| !own.is_empty()).collect::<Vec<_>>().join("\n") + "\n";
    if name == "csSMAAEdges" {
        let from = text.find(LIST.0);
        let until = from.and_then(|from| Some(from + text[from..].find(LIST.1)? + LIST.1.len()));
        let (from, until) = from.zip(until).ok_or_else(|| format!("{} in {file}", LIST.0))?;
        text.replace_range(from..until, "{");
    }
    for (_, there, here) in FIXES.iter().filter(|own| own.0 == name) {
        if !text.contains(there) {
            return Err(format!("{there} of {name} in {file}"));
        }
        text = text.replace(there, here);
    }
    for (picture, how) in FETCHES {
        text = text.replace(&format!("TEXELFETCH2D({picture},"), &format!("{how}({picture},"));
    }
    Ok(stored(&text))
}

/// `picture[at] = own;` as `imageStore(picture, at, four(own));`.
fn stored(text: &str) -> String {
    let (mut found, mut left) = (String::with_capacity(text.len()), text);
    while let Some(at) = left.find("RW[") {
        let begins =
            left[..at].rfind(|own: char| !own.is_ascii_alphanumeric()).map_or(0, |own| own + 1);
        let (name, rest) = (&left[begins..at + 2], &left[at + 3..]);
        let parts = rest.split_once(']').and_then(|(place, rest)| {
            let (own, rest) = rest.trim_start().strip_prefix('=')?.split_once(';')?;
            Some((place, own.trim(), rest))
        });
        let Some((place, own, rest)) = parts else { break };
        found.push_str(&left[..begins]);
        found.push_str(&format!("imageStore({name}, {place}, four({own}));"));
        left = rest;
    }
    found + left
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `ANNO_GAMES`: folders with a game, `;` between them. `ANNO_TEXTS`: a folder for the texts.
    #[test]
    #[ignore = "needs the games"]
    fn every_piece_is_found() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            if game.which == anno_files::game::Which::Anno117 {
                let rules = TimeRules::read(&game).unwrap();
                let all = sources(&game, &rules).unwrap();
                assert_eq!(all.len(), PASSES.len() + 1);
                if let Ok(into) = std::env::var("ANNO_TEXTS") {
                    for (at, own) in all.iter().enumerate() {
                        std::fs::write(format!("{into}/{at}.glsl"), own).unwrap();
                    }
                }
            }
        }
    }

    #[test]
    fn a_picture_is_written_as_glsl_does() {
        let own = "if (a) {\ncResultRW[dtID.xy] = mix(a, b, c);\ncOtherRW[at] = 1.0; }";
        let wanted = "if (a) {\nimageStore(cResultRW, dtID.xy, four(mix(a, b, c)));\n\
                      imageStore(cOtherRW, at, four(1.0)); }";
        assert_eq!(stored(own), wanted);
    }
}
