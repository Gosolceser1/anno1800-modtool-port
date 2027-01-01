//! Draws Anno 117's lava rivers with the game's own shaders. water_cluster_flow.fx draws the flow
//! picture of the rivers (direction and speed, one texel a metre), water_inland_water.fx's
//! LavaRiverDefault the lava on it: vsRiver, hsRiverLava, dsRiverLava, psRiverLava. This takes
//! those functions as they are and gives them what the engine gives; only what GLSL spells in
//! another way is changed. The twin of app/gl_lava_117.py and app/lava_glsl_117.py.
//!
//! The flow picture is made once, as the engine makes it: the strips of the rivers, one
//! ExpandFlow, one Dilate (0x142513c40 of the analysed copy). Then the lava is drawn in every
//! picture after the solid parts: sbInlandWater mixes by alpha, asks and writes the depth and
//! leaves backs out.
//!
//! What the game has and this does not: the ground of the island. It hides what of a river lies
//! below it, so the shader drops that itself. Of PbrLighting there are the sun, the sky with its
//! cube, the point and the spot lights. Nothing throws a shadow on lava: the effect does not
//! define BRDF_SHADOW, and BRDF_FLAG_DISABLE_AO also turns off those of the screen.
use anno_files::game::Game;
use anno_files::lava_117::{CORNER_FLOATS, Lava, Numbers};
use anno_files::shader_text::{HEAD, ShaderText};
use anno_files::surface_shader::SurfaceShader;

use crate::gl::*;
use crate::matrix::{Matrix, times};
use crate::program::{Begun, Program};
use crate::scene::{Settings, Value};
use crate::targets::{Target, beside};
use crate::usual;

const FLOW: &str = "data/shaders/fx/water_cluster_flow.fx";
const SURFACE: &str = "data/shaders/fx/water_inland_water.fx";
const INCLUDES: &str = "data/shaders/include/";
const WHOLE: &str = include_str!("../shaders/lava_whole.vert");
const SCENE: &str = include_str!("../shaders/scene.frag");
const CLUSTER: &str = "uniform vec2 cClusterFlowOriginWS, cClusterFlowRecSizeWS;
uniform vec4 cClusterFlowTextureSize;
";
/// The picture that is read and the one that is written have one size.
const BETWEEN: &str = "uniform sampler2D cExpandFlowSrc;
#define cExpandFlowDst cExpandFlowSrc
vec4 g_made;
";
/// These passes write one texel each: that of the fragment. Dilate leaves those that flow as they
/// are.
const COMPUTE: &str = "out vec4 frag;
void main() {
    g_made = texelFetch(cExpandFlowSrc, ivec2(gl_FragCoord.xy), 0);
    @(ivec3(gl_FragCoord.xy, 0));
    frag = g_made;
}
";
const STILL: &str = "out vec4 frag;
void main() { frag = PackFlow(vec4(0.0)); }
";
const LIGHT: [(&str, &str); 9] = [
    ("vec3", "world_irradiance"),
    ("float", "engine_d_ggx"),
    ("float", "engine_g1"),
    ("float", "engine_vis_schlick"),
    ("vec3", "engine_fresnel_schlick_spherical"),
    ("vec3", "engine_analytical_lighting"),
    ("vec3", "fresnel_schlick_roughness"),
    ("float", "engine_light_attenuation"),
    ("vec3", "eval_anno_point_lights"),
];
/// The lamps of the model, in scene.frag.
const LAMPS: [&str; 2] = ["layout(std140) uniform LampData", "uniform int u_anno_mode;"];
/// What the lava takes of the settings of the scene: a name that both have means the same.
const SHARED: [&str; 3] = ["u_s", "u_env_", "u_lamp_"];
/// How many numbers each part of a corner has.
const PARTS: [i32; 7] = [3, 4, 4, 4, 2, 3, 1];
const FLOW_UNIT: i32 = 2;
const GROUND_UNIT: i32 = 3;
const SRC1_ALPHA: u32 = 0x8589;
const TESS_CONTROL_SHADER: u32 = 0x8E88;
const TESS_EVALUATION_SHADER: u32 = 0x8E87;
const PATCHES: u32 = 0x000E;
const PATCH_VERTICES: u32 = 0x8E72;
const R16_SNORM: i32 = 0x8F98;
const SHORT: u32 = 0x1402;

/// The texts of the programs, read with the game.
#[derive(Clone, Debug)]
pub struct Texts {
    flow: [String; 2],
    still: String,
    between: [String; 2], // expand, dilate
    surface: [String; 4], // vertex, tessellation control, evaluation, fragment
}

/// Several parts of one file, one after the other.
fn all(file: &ShaderText, names: &[&str]) -> Result<String, String> {
    let one = |own: &&str| file.function(own).map(|own| own + "\n");
    names.iter().map(one).collect::<Result<String, _>>().map(|own| plain(&own))
}

fn structures(file: &ShaderText, names: &[&str]) -> Result<String, String> {
    names.iter().map(|own| file.structure(own)).collect()
}

fn defines(file: &ShaderText, names: &[&str]) -> Result<String, String> {
    names.iter().map(|own| file.define(own)).collect()
}

/// *text* with single blanks, without `const` before what does not change there, and with whole
/// numbers that stand for a truth value compared with 0.
fn plain(text: &str) -> String {
    let line = |own: &str| {
        let own = own.split_whitespace().collect::<Vec<_>>().join(" ");
        own.strip_prefix("const ").map(str::to_owned).unwrap_or(own)
    };
    let mut found = text.lines().map(line).collect::<Vec<_>>().join("\n");
    let mut from = 0;
    while let Some(at) = found[from..].find(" & ").map(|own| own + from) {
        from = at + 3;
        let Some((opens, closes)) = around(&found, at) else { continue };
        if !found[closes + 1..].trim_start().starts_with("==") {
            let own = format!("(({}) != 0)", &found[opens + 1..closes]);
            found.replace_range(opens..=closes, &own);
            from += 1;
        }
    }
    found
}

/// The brackets around the place *at*.
fn around(text: &str, at: usize) -> Option<(usize, usize)> {
    let mut depth = 0;
    let opens = text[..at].char_indices().rev().find(|own| match own.1 {
        '(' if depth == 0 => true,
        '(' => {
            depth -= 1;
            false
        }
        ')' => {
            depth += 1;
            false
        }
        _ => false,
    })?;
    depth = 0;
    let closes = text[at..].char_indices().find(|own| match own.1 {
        ')' if depth == 0 => true,
        ')' => {
            depth -= 1;
            false
        }
        '(' => {
            depth += 1;
            false
        }
        _ => false,
    })?;
    Some((opens.0, at + closes.0))
}

/// *text* with each of *changes*; Err: what is to be changed is not there.
fn spelled(mut text: String, changes: &[(&str, &str)]) -> Result<String, String> {
    for &(from, into) in changes {
        if !text.contains(from) {
            return Err(format!("\"{from}\" in the shaders of lava"));
        }
        text = text.replace(from, into);
    }
    Ok(text)
}

/// *text* with *into* for the statement that has *mark* in it.
fn statement(text: &mut String, mark: &str, into: &str) -> Result<(), String> {
    let at = text.find(mark).ok_or_else(|| format!("\"{mark}\" in the shader of lava"))?;
    let begins = text[..at].rfind([';', '{', '}']).map_or(0, |own| own + 1);
    let ends = text[at..].find(';').map(|own| at + own + 1).ok_or("the end of a statement")?;
    text.replace_range(begins..ends, into);
    Ok(())
}

impl Texts {
    /// Err: the part of the shipped shaders that is not there.
    pub fn read(game: &Game, numbers: &Numbers) -> Result<Self, String> {
        let include = |own: &str| ShaderText::read(game, &format!("{INCLUDES}{own}"));
        let (flow, surface) = (ShaderText::read(game, FLOW)?, ShaderText::read(game, SURFACE)?);
        let (common, water) = (include("functions.fxh")?, include("functions_water.fxh")?);
        let terrain = include("functions_terrain.fxh")?;
        let head = [
            include_str!("../shaders/lava_head.glsl"),
            HEAD,
            &all(&common, &["LinearStep", "UnBias", "BGRAToRGBA"])?,
            CLUSTER,
            &defines(&water, &["IVF_IS_RIGHT_SHORE", "IVF_IS_START", "IVF_IS_END"])?,
        ]
        .concat();
        let ground = [
            include_str!("../shaders/lava_ground.glsl"),
            &terrain.define("COARSE_HEIGHT_MAP_RESOLUTION")?,
            "#define ToFloat2(value) vec2(value)\n",
            &all(&terrain, &["SampleTerrainHeightMapEx", "UnpackTerrainHeightSample"])?,
        ]
        .concat();
        let packing = [
            flow.define("MAX_WATER_HEIGHT")?,
            format!("#define MAX_RIVER_FLOW_SPEED {:?}\n", numbers.most_speed),
            all(&flow, &["UnpackFlow", "PackFlow"])?,
        ]
        .concat();
        let corner = include_str!("../shaders/lava_corner.glsl");
        let ways = ["VSInputInlandWater", "VSOutputClusterFlow", "PSOutputClusterFlow"];
        let begins = [&head[..], &packing, &structures(&flow, &ways)?].concat();
        let between = |name: &str, changes: &[(&str, &str)]| {
            let own = spelled(all(&flow, &[name])?, changes)?;
            let end = COMPUTE.replace('@', name);
            Ok::<_, String>([&head[..], &packing, BETWEEN, &own, "\n", &end].concat())
        };
        Ok(Self {
            flow: [
                [
                    &begins[..],
                    &all(&flow, &["UnpackVertexInput", "vsClusterFlow"])?,
                    corner,
                    include_str!("../shaders/lava_flow.vert"),
                ]
                .concat(),
                [
                    &begins[..],
                    &ground,
                    &all(&flow, &["GetFlowSpeed", "psClusterFlow"])?,
                    include_str!("../shaders/lava_flow.frag"),
                ]
                .concat(),
            ],
            still: [&head[..], &packing, STILL].concat(),
            between: [
                between(
                    "csExpandFlow",
                    &[
                        ("any(dtID.xy >= texDims)", "any(greaterThanEqual(dtID.xy, texDims))"),
                        ("all(texCoord > ivec2(0, 0))", "all(greaterThan(texCoord, ivec2(0, 0)))"),
                        ("all(texCoord <= texDims)", "all(lessThanEqual(texCoord, texDims))"),
                        ("cExpandFlowDst[dtID.xy]", "g_made"),
                    ],
                )?,
                between(
                    "csDilateFlow",
                    &[
                        ("any(dtID.xy >= dstSize)", "any(greaterThanEqual(dtID.xy, dstSize))"),
                        ("any(pos < 0)", "any(lessThan(pos, ivec2(0)))"),
                        ("any(pos >= srcSize)", "any(greaterThanEqual(pos, srcSize))"),
                        ("cExpandFlowDst[dtID.xy]", "g_made"),
                    ],
                )?,
            ],
            surface: river(game, numbers, &surface, &common, (&head, &ground))?,
        })
    }
}

fn river(
    game: &Game,
    numbers: &Numbers,
    surface: &ShaderText,
    common: &ShaderText,
    (head, ground): (&str, &str),
) -> Result<[String; 4], String> {
    let include = |own: &str| ShaderText::read(game, &format!("{INCLUDES}{own}"));
    let (inland, noise) = (include("functions_inland_water.fxh")?, include("functions_noise.fxh")?);
    let patches = include("functions_tessellation.fxh")?;
    let members = inland.members();
    let flags =
        members.iter().filter(|own| ["IWF_", "ISF_"].iter().any(|at| own.0.starts_with(at)));
    let flags: String = flags.map(|own| format!("#define {} {}\n", own.0, own.1)).collect();
    let field = |own: &(String, Vec<f32>)| match own.1.len() {
        1 => format!("uniform float {};\n", own.0),
        many => format!("uniform vec{many} {};\n", own.0),
    };
    let fields: String = numbers.fields.iter().map(field).collect();
    let names = [
        "FlowTexels",
        "RiverFlow",
        "VSInputInlandWater",
        "VSOutputRiver",
        "HSOutputRiver_PatchConst",
    ];
    let shared = [
        head,
        include_str!("../shaders/lava_camera.glsl"),
        &flags,
        &fields,
        &structures(surface, &names)?,
    ]
    .concat();
    let texels = [
        ("Pos00 = uvTexels + ivec2(0, 0)", "Pos00 = ivec2(uvTexels + ivec2(0, 0))"),
        ("Pos01 = uvTexels + ivec2(0, 1)", "Pos01 = ivec2(uvTexels + ivec2(0, 1))"),
        ("Pos10 = uvTexels + ivec2(1, 0)", "Pos10 = ivec2(uvTexels + ivec2(1, 0))"),
        ("Pos11 = uvTexels + ivec2(1, 1)", "Pos11 = ivec2(uvTexels + ivec2(1, 1))"),
    ];
    let flowing = plain(&surface.function_giving("RiverFlow", "DetermineRiverFlow")?);
    // Of SNoise's versions the one for three coordinates; GLSL does not take the other one.
    let single = noise.function("SNoise")?;
    let of_three = single.find("float SNoise(vec3").ok_or("SNoise of three coordinates")?;
    let single = &single[of_three..];
    let single = &single[..=single.find('}').ok_or("the end of SNoise")?];
    let fbm = spelled(all(&noise, &["FbmGrad"])?, &[("vec4 sum = 0.f;", "vec4 sum = vec4(0.0);")])?;
    let moving = [
        &all(&inland, &["LavaAppearFac", "LavaDisappearFac", "GetLavaTime"])?,
        &spelled(flowing, &texels)?,
        "\n",
        &all(&noise, &["mod289", "permute", "taylorInvSqrt", "SNoiseGrad"])?,
        "\n",
        &plain(single),
        "\n",
        &fbm,
        "\n",
        &all(surface, &["LavaNoiseGrad"])?,
        "\n",
    ]
    .concat();
    // The game adds cIWHeightOffset, which no lava river of the islands has.
    let mut vertex = all(surface, &["UnpackVertexInput", "vsRiver"])?;
    if let Some(at) = vertex.find("#ifdef ENABLE_HEIGHT_OFFSET") {
        let ends = vertex[at..].find("#endif").ok_or("the end of ENABLE_HEIGHT_OFFSET")?;
        vertex.replace_range(at..at + ends + "#endif".len(), "");
    }
    let patch = plain(&surface.function_giving("HSOutputRiver_PatchConst", "hsRiverConstant")?);
    let patch = spelled(
        patch,
        &[
            ("in InputPatch<VSOutputRiver, 4> in_", "VSOutputRiver in_[4]"),
            (
                "vec2 insideTessFactors = TessFactor(",
                "vec2 insideTessFactors = vec2(1.0) * TessFactor(",
            ),
        ],
    )?;
    let domain = spelled(
        all(surface, &["dsRiverLava"])?,
        &[
            ("const OutputPatch<VSOutputRiver, 4> in_", "VSOutputRiver in_[4]"),
            ("o.Position = FLT_NAN;", "g_gone = 1.0;"),
        ],
    )?;
    // What only water needs. The depth behind is asked for a stopped river alone, whose alpha the
    // line before already took.
    let mut pixel = all(surface, &["psRiverLava"])?;
    for own in ["waterInfo", "scatterStrength", "surface", "rays", "shadowFinal", "shadow"] {
        statement(&mut pixel, &format!(" {own} ="), "")?;
    }
    statement(&mut pixel, "brdfInput.Flags =", "")?;
    statement(&mut pixel, " scene =", "\nSceneInfo scene = SceneInfo(0.0);")?;
    let (base, pbr) =
        (include("functions_lighting_base.fxh")?, include("functions_pbr_lighting.fxh")?);
    let own = ShaderText::of("scene.frag", SCENE);
    let light = LIGHT.iter().map(|&(kind, name)| own.function_giving(kind, name));
    let mut light = light.map(|own| own.map(|own| own + "\n")).collect::<Result<String, _>>()?;
    // Lava has no hair, and nobody blurs its light as that of skin.
    statement(&mut light, "u_has_hair", "")?;
    statement(&mut light, "g_soft", "")?;
    let numbers = SurfaceShader::read(game);
    let name = |own: &String| own.split(' ').next().unwrap_or_default().to_owned();
    let lacks =
        numbers.missing.iter().find(|own| light.contains(&format!("SURFACE_{}", name(own))));
    if let Some(lacks) = lacks {
        return Err(lacks.clone());
    }
    let lamps = SCENE.find(LAMPS[0]).zip(SCENE.find(LAMPS[1])).map(|(from, to)| &SCENE[from..to]);
    let lit = [
        include_str!("../shaders/lava_light.glsl"),
        &format!(
            "#define DIELECTRIC {}\n#define ZERO_GLOSS {}\n#define ZERO_GLOSS_SKY {}\n",
            base.between("dielectricColor\t= half3(", ',')?,
            pbr.between("zeroGlossFactor = LinearStep(0.0,", ',')?,
            base.between("result.Specular *= LinearStep(0.0,", ',')?
        ),
        lamps.ok_or("the lamps in scene.frag")?,
        &numbers.text(),
        &light,
        include_str!("../shaders/lava_lit.glsl"),
    ]
    .concat();
    Ok([
        [
            &shared[..],
            &vertex,
            include_str!("../shaders/lava_corner.glsl"),
            include_str!("../shaders/lava.vert"),
        ]
        .concat(),
        [
            &shared[..],
            &all(surface, &["TessFactor"])?,
            &patch,
            "\n",
            include_str!("../shaders/lava.tesc"),
        ]
        .concat(),
        [
            &shared[..],
            &moving,
            "float g_gone = 0.0;\n",
            &patches.macro_of("MIX_QUAD_UV")?,
            &all(surface, &["LavaDisplacement"])?,
            &domain,
            "\n",
            include_str!("../shaders/lava.tese"),
        ]
        .concat(),
        [
            &shared[..],
            &moving,
            ground,
            &all(surface, &["LavaMaterial"])?,
            &all(common, &["Blackbody"])?,
            &lit,
            &pixel,
            "\n",
            include_str!("../shaders/lava.frag"),
        ]
        .concat(),
    ])
}

/// The rivers of one model on the card.
pub struct Rivers {
    lava: Lava,
    surface: Program,
    array: u32,
    buffer: u32,
    heights: u32,
    flow: [Target; 2], // the one to read first
    /// Of each river: its flags, its offset, its first corner and how many there are.
    draws: Vec<(u32, f64, i32, i32)>,
    cluster: Settings,
}

impl Rivers {
    /// Err: what the card refused.
    pub fn new(gl: &Gl, lava: Lava, texts: &Texts) -> Result<Self, String> {
        beside(gl, || Self::made(gl, lava, texts))
    }

    fn made(gl: &Gl, lava: Lava, texts: &Texts) -> Result<Self, String> {
        let [vertex, control, evaluation, pixel] = &texts.surface;
        let mut surface = Begun::of(
            gl,
            &[
                (VERTEX_SHADER, vertex),
                (TESS_CONTROL_SHADER, control),
                (TESS_EVALUATION_SHADER, evaluation),
                (FRAGMENT_SHADER, pixel),
            ],
        )
        .done(gl)
        .map_err(|why| format!("lava: {why}"))?;
        for (name, own) in &lava.numbers.fields {
            surface.set_one(gl, name, &Value::Floats(own.len() as u8, own.clone()));
        }
        for name in ["cIWWaveSpeed", "cIWWaveSize"] {
            surface.set_one(gl, name, &number(lava.numbers.wave_speed));
        }
        for name in ["u_env_specular", "u_brdf_map"] {
            let unit = usual::unit(name).unwrap_or_default() as i32;
            surface.set_one(gl, name, &Value::Ints(1, vec![unit]));
        }
        // 0: the flow comes from the rivers and not from a picture file.
        surface.set_one(gl, "cIWShaderFlags", &Value::Ints(1, vec![0]));
        let (mut corners, mut draws, mut strips) = (Vec::<f32>::new(), Vec::new(), Vec::new());
        let of = |own: &anno_files::lava_117::River| own.mesh(lava.numbers.pieces, lava.flags);
        let meshes: Vec<_> = lava.rivers.iter().map(of).collect();
        let count = |own: &[f32]| (own.len() / CORNER_FLOATS) as i32;
        for (river, (own, patches)) in lava.rivers.iter().zip(&meshes) {
            draws.push((river.flags, river.offset, count(&corners), patches.len() as i32));
            for &at in patches {
                corners.extend_from_slice(&own[at as usize * CORNER_FLOATS..][..CORNER_FLOATS]);
            }
        }
        for (own, _) in &meshes {
            strips.push((count(&corners), count(own)));
            corners.extend_from_slice(own);
        }
        let (array, buffer) = upload(gl, &corners);
        // Whole metres around all corners.
        let range = |axis: usize| {
            let own = corners.iter().skip(axis).step_by(CORNER_FLOATS);
            let (low, high) =
                own.fold((f32::MAX, f32::MIN), |(low, high), &own| (low.min(own), high.max(own)));
            (low.floor(), (high.ceil() - low.floor()) as i32)
        };
        let ((left, across), (front, deep)) = (range(0), range(2));
        let (wide, long) = (across as f32, deep as f32);
        let ground = (1.0 / lava.terrain.size) as f32;
        let cluster: Settings = vec![
            ("cClusterFlowOriginWS".into(), Value::Floats(2, vec![left, front])),
            ("cClusterFlowRecSizeWS".into(), Value::Floats(2, vec![1.0 / wide, 1.0 / long])),
            (
                "cClusterFlowTextureSize".into(),
                Value::Floats(4, vec![wide, long, 1.0 / wide, 1.0 / long]),
            ),
            ("cClusterFlowRecTerrainSize".into(), Value::Floats(2, vec![ground; 2])),
            ("cFlowTerrainHeightTex".into(), Value::Ints(1, vec![GROUND_UNIT])),
            ("cInlandWaterClusterFlowTex".into(), Value::Ints(1, vec![FLOW_UNIT])),
            ("cExpandFlowSrc".into(), Value::Ints(1, vec![FLOW_UNIT])),
        ];
        let heights = heights(gl, &lava);
        let mut own = Self {
            lava,
            surface,
            array,
            buffer,
            heights,
            flow: [(); 2].map(|()| Target::new(RGBA8, 1, false)),
            draws,
            cluster,
        };
        let made = own.make_flow(gl, texts, [across, deep], &strips);
        if made.is_err() {
            own.forget(gl);
        }
        made.map(|()| own)
    }

    fn make_flow(
        &mut self,
        gl: &Gl,
        texts: &Texts,
        size: [i32; 2],
        strips: &[(i32, i32)],
    ) -> Result<(), String> {
        for own in &mut self.flow {
            own.ready(gl, size, 0)?;
            gl.glBindTexture(TEXTURE_2D, own.colors[0]);
            for what in [TEXTURE_MIN_FILTER, TEXTURE_MAG_FILTER] {
                gl.glTexParameteri(TEXTURE_2D, what, NEAREST);
            }
        }
        let program = |vertex: &str, fragment: &str| Program::new(gl, vertex, fragment);
        let still = program(WHOLE, &texts.still)?;
        let [vertex, fragment] = &texts.flow;
        let mut strip = program(vertex, fragment)?;
        let expand = program(WHOLE, &texts.between[0])?;
        let dilate = program(WHOLE, &texts.between[1])?;
        gl.glDisable(DEPTH_TEST);
        gl.glDisable(CULL_FACE);
        gl.glDisable(BLEND);
        gl.glBindVertexArray(self.array);
        gl.glBindFramebuffer(FRAMEBUFFER, self.flow[0].buffer);
        gl.glViewport(0, 0, size[0], size[1]);
        gl.glUseProgram(still.id);
        // SAFETY: the context is current on this thread (`Gl::load`); the programs of this step
        // read no stream, and the array has at least the corners of a strip.
        unsafe { (gl.glDrawArrays)(TRIANGLES, 0, 3) };
        gl.glUseProgram(strip.id);
        strip.set(gl, &self.cluster);
        bind(gl, GROUND_UNIT, self.heights);
        gl.glEnable(BLEND);
        let left = ONE_MINUS_SRC1_ALPHA;
        gl.glBlendFuncSeparate(SRC1_ALPHA, left, SRC1_ALPHA, left);
        for &(first, count) in strips {
            // SAFETY: the context is current on this thread (`Gl::load`); the parts of `Lava`
            // lie in the corners that `upload` has filled.
            unsafe { (gl.glDrawArrays)(TRIANGLE_STRIP, first, count) };
        }
        gl.glDisable(BLEND);
        for mut own in [expand, dilate] {
            gl.glBindFramebuffer(FRAMEBUFFER, self.flow[1].buffer);
            gl.glUseProgram(own.id);
            own.set(gl, &self.cluster);
            bind(gl, FLOW_UNIT, self.flow[0].colors[0]);
            // SAFETY: the context is current on this thread (`Gl::load`); the programs of this
            // step read no stream, and the array has at least the corners of a strip.
            unsafe { (gl.glDrawArrays)(TRIANGLES, 0, 3) };
            gl.glUseProgram(0);
            gl.glDeleteProgram(own.id);
            self.flow.swap(0, 1);
        }
        gl.glDeleteProgram(still.id);
        gl.glDeleteProgram(strip.id);
        gl.glBindVertexArray(0);
        gl.glActiveTexture(TEXTURE0);
        gl.glEnable(DEPTH_TEST);
        Ok(())
    }

    /// Draw them into the scene that is bound, after its solid parts. *settings*: those of the
    /// scene, for its light; *pose*: how the ground they lie on has moved; *seconds*: of the clock
    /// of the model. Only the first picture of the target is drawn into.
    pub fn draw(
        &mut self,
        gl: &Gl,
        (projection, view): (&Matrix, &Matrix),
        settings: &Settings,
        pose: Option<&Matrix>,
        seconds: f64,
    ) {
        let own = &mut self.surface;
        gl.glUseProgram(own.id);
        own.set(gl, &self.cluster);
        let light = settings.iter();
        let light = light.filter(|own| SHARED.iter().any(|shared| own.0.starts_with(shared)));
        light.for_each(|(name, value)| own.set_one(gl, name, value));
        let into = into_scene(pose, self.lava.origin);
        let (moved, eye) = in_island(times(view, &into));
        let floats = |own: &[f64]| own.iter().map(|&own| own as f32).collect::<Vec<_>>();
        for (name, value) in [
            (
                "cCameraBuffer[0].CamPosition",
                Value::Floats(4, floats(&[eye[0], eye[1], eye[2], 1.0])),
            ),
            ("cCameraBuffer[0].MtxView", Value::Matrices4(floats(&moved))),
            ("u_into_scene", Value::Matrices4(floats(&into))),
            ("cCameraBuffer[0].MtxProj", Value::Matrices4(floats(projection))),
            ("cTimer", Value::Floats(4, floats(&[seconds, 0.0, 0.0, 0.0]))),
            ("cLavaTimer", number(self.lava.started + seconds)),
        ] {
            own.set_one(gl, name, &value);
        }
        bind(gl, FLOW_UNIT, self.flow[0].colors[0]);
        bind(gl, GROUND_UNIT, self.heights);
        gl.glColorMaski(1, 0, 0, 0, 0);
        gl.glEnable(DEPTH_TEST);
        gl.glDepthFunc(LESS);
        gl.glDepthMask(1);
        gl.glEnable(BLEND);
        gl.glBlendFuncSeparate(SRC_ALPHA, ONE_MINUS_SRC_ALPHA, ONE, ONE_MINUS_SRC_ALPHA);
        gl.glEnable(CULL_FACE);
        gl.glBindVertexArray(self.array);
        gl.glPatchParameteri(PATCH_VERTICES, 4);
        for &(flags, offset, first, count) in &self.draws {
            own.set_one(gl, "cIWFlags", &Value::Ints(1, vec![flags as i32]));
            own.set_one(gl, "cIWLavaFlowOffset", &number(offset));
            // SAFETY: the context is current on this thread (`Gl::load`); the parts of `Lava` lie
            // in the corners that `upload` has filled.
            unsafe { (gl.glDrawArrays)(PATCHES, first, count) };
        }
        gl.glColorMaski(1, 1, 1, 1, 1);
        gl.glDisable(CULL_FACE);
        gl.glDisable(BLEND);
        gl.glBindVertexArray(0);
        gl.glActiveTexture(TEXTURE0);
    }

    pub fn forget(&mut self, gl: &Gl) {
        gl.glDeleteProgram(self.surface.id);
        gl.deletes_texture(self.heights);
        gl.deletes_buffer(self.buffer);
        gl.deletes_array(self.array);
        self.flow.iter_mut().for_each(|own| own.forget(gl));
    }
}

fn number(own: f64) -> Value {
    Value::Floats(1, vec![own as f32])
}

fn bind(gl: &Gl, unit: i32, texture: u32) {
    gl.glActiveTexture(TEXTURE0 + unit as u32);
    gl.glBindTexture(TEXTURE_2D, texture);
}

fn upload(gl: &Gl, corners: &[f32]) -> (u32, u32) {
    let (mut array, mut buffer) = (0, 0);
    let step = size_of::<f32>() * CORNER_FLOATS;
    // Without a river there is one triangle of nothing: what draws three corners reads three.
    let nothing = [0.0; 3 * CORNER_FLOATS];
    let corners = if corners.is_empty() { &nothing } else { corners };
    gl.makes_array(&mut array);
    gl.makes_buffer(&mut buffer);
    gl.glBindVertexArray(array);
    gl.glBindBuffer(ARRAY_BUFFER, buffer);
    gl.fills_buffer(ARRAY_BUFFER, corners, STATIC_DRAW);
    let mut at = 0;
    for (place, count) in (0..).zip(PARTS) {
        gl.reads_floats(buffer, place, count, step, at);
        at += size_of::<f32>() * count as usize;
    }
    gl.glBindVertexArray(0);
    (array, buffer)
}

fn heights(gl: &Gl, lava: &Lava) -> u32 {
    let (own, mut texture) = (&lava.terrain, 0);
    let size = own.texels as i32;
    gl.makes_texture(&mut texture);
    gl.glActiveTexture(TEXTURE0);
    gl.glBindTexture(TEXTURE_2D, texture);
    gl.takes_flat(TEXTURE_2D, 0, R16_SNORM, [size; 2], (RED, SHORT), &own.heights);
    for (what, how) in [
        (TEXTURE_MIN_FILTER, LINEAR),
        (TEXTURE_MAG_FILTER, LINEAR),
        (WRAP_S, CLAMP_TO_EDGE),
        (WRAP_T, CLAMP_TO_EDGE),
    ] {
        gl.glTexParameteri(TEXTURE_2D, what, how);
    }
    texture
}

/// The way from the island's own space, which is not mirrored, into the scene.
fn into_scene(pose: Option<&Matrix>, origin: [f64; 3]) -> Matrix {
    let [x, y, z] = origin;
    #[rustfmt::skip]
    let own = [-1.0, 0.0, 0.0, 0.0,  0.0, 1.0, 0.0, 0.0,  0.0, 0.0, 1.0, 0.0,  x, -y, -z, 1.0];
    pose.map_or(own, |pose| times(pose, &own))
}

/// The view from the island's own space, and where its eye is there.
fn in_island(moved: Matrix) -> (Matrix, [f64; 3]) {
    let eye = std::array::from_fn(|axis| {
        -(0..3).map(|row| moved[4 * axis + row] * moved[12 + row]).sum::<f64>()
    });
    (moved, eye)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bit_becomes_a_truth_value() {
        let own =
            plain("\tconst float a  = (x.Flags & (B | C)) ? 1.0 : 0.0;\nif ((a & B) == 0 && c)");
        assert_eq!(
            own,
            "float a = ((x.Flags & (B | C)) != 0) ? 1.0 : 0.0;\nif ((a & B) == 0 && c)"
        );
    }

    #[test]
    fn a_statement_is_taken_out_whole() {
        let mut own = String::from("a = 1; float b =\n f(x, y); c;");
        statement(&mut own, " b =", "").unwrap();
        assert_eq!(own, "a = 1; c;");
    }

    #[test]
    fn the_eye_stands_beside_the_origin() {
        #[rustfmt::skip]
        let view = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., -5., 1.];
        let into = into_scene(None, [10.0, 0.0, 2.0]);
        assert_eq!(in_island(times(&view, &into)).1, [10.0, 0.0, 7.0]);
    }
}
