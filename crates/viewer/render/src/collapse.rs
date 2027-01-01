//! A building that is taken away, as each game draws it while it falls: the technique `GhostCollapse` of its own ghost.fx,
//! with the shipped text of its functions. Every number and formula of it is the game's; what stands here only calls them.
//!
//! Anno 1800 draws it three times (`Texts::passes`): the walls with rooms behind them, then what bursts off the walls, then
//! what crumbles off them later; and `GhostCollapseShadow` for the map of the sun. Anno 117 draws once what bursts off and
//! casts no shadow with it; the building itself is drawn besides, and fades (0x1424bb7b0).
//!
//! Who shows it hides the pieces from all other passes by the share in their row of the table of pieces (scene.vert,
//! `v_ghost`; 1 in Anno 1800, in Anno 117 how far the building has faded): only these passes do not ask for that. How far, how long, sinking and leaning are not of the shader, but in that table too.
//!
//! OURS: the ground is flat at one height, and what falls is cut off there, where the terrain of the games hides it. `PositionOS`, by which the noise and the rooms lie, is measured from where the
//! building stands and not from each of its models. Nothing tells the smoothing over time how these walls move.
use std::collections::BTreeSet;

use anno_files::game::{Game, Which};
use anno_files::ghost_noise::GhostNoise;
use anno_files::shader_text::ShaderText;

use crate::gl::*;
use crate::textures::Textures;
use crate::usual;
use crate::wind_text::spelled;

const GHOST: &str = "data/shaders/fx/ghost.fx";
const BASICS: &str = "data/shaders/include/functions.fxh";
/// Where the text belongs in the scene shader.
pub const PLACE: &str = "@FALL_FUNCTIONS@\n";
/// Which draw of the technique it is, by its offset; below 0: the walls with their rooms.
pub const OFFSET: &str = "u_fall_offset";
const ROOMS: f32 = -1.0;

/// One building, or one storey of it, at one moment.
#[derive(Clone, Debug, PartialEq)]
pub struct Collapse {
    /// Its pieces, numbered as in the table of pieces, from 0.
    pub pieces: BTreeSet<u32>,
    /// GetGhostTime: 0 to 1.5 (0x141e3bad0 in Anno 1800, 0x14257b168 in Anno 117).
    pub time: f64,
    /// Where it stands, x, y and z, and the radians it is turned about there, as `Planned::stands`.
    pub stands: [f64; 4],
    /// Half of its sides (GetGhostBoxExtents).
    pub extents: [f64; 3],
    /// How high the ground is.
    pub ground: f64,
}

/// What the shipped text calls our names for, in all shaders. Its functions get names of their own, because other shipped
/// text in the same shader has some of them too.
const ASKS: &str = "
#undef MUL
#undef float4x3
#undef saturate
#undef AbsPow
#undef Pow2
#undef LinearStep
#undef ToFloat3
#undef GammaToLinear
#define MUL(v, m) ((m) * (v))
#define float4x3 mat4x3
#define saturate fall_saturate
#define AbsPow fall_raised
#define Pow2 fall_square
#define LinearStep fall_step
#define ToFloat3 fall_three
#define GammaToLinear fall_linear
float saturate(float x) { return clamp(x, 0.0, 1.0); }
vec2 saturate(vec2 x) { return clamp(x, 0.0, 1.0); }
vec3 saturate(vec3 x) { return clamp(x, 0.0, 1.0); }
vec4 saturate(vec4 x) { return clamp(x, 0.0, 1.0); }
uniform sampler2D u_fall_rows;      // a row for each that falls: collapse.rs, `rows`
int g_fall = 0;                 // which one, from 1
vec4 fall_row(int at) { return texelFetch(u_fall_rows, ivec2(at, g_fall - 1), 0); }
float GetGhostTime(int instance) { return fall_row(0).w; }
float GetCurrGhostTime(int instance) { return fall_row(0).w; }
vec3 GetGhostBoxExtents(int instance) { return fall_row(1).xyz; }
// The package root mirrors the game's x.
vec3 fall_game(vec3 own) { return vec3(-own.x, own.y, own.z); }
vec3 fall_into(vec3 way) {      // out of the scene into the space of the building, as the game has it
    vec2 turn = fall_row(2).xy; // sine and cosine
    return vec3(way.z * turn.x - way.x * turn.y, way.y, way.x * turn.x + way.z * turn.y);
}
vec3 fall_out(vec3 way) {       // and back, into the game's scene
    vec2 turn = fall_row(2).xy;
    return vec3(way.x * turn.y - way.z * turn.x, way.y, way.x * turn.x + way.z * turn.y);
}
";

/// The same where corners move. Any height does for the ground that is over the 0.8 metres of a beach, which
/// `CollapseAnimate` takes for the lowest one: only heights over the ground count then.
const MOVES: &str = "
uniform sampler2D u_fall_pieces;
uniform float u_fall_offset;
flat out int v_fall;
out vec3 v_fall_at;             // PositionOS
out vec3 v_fall_way;            // NormalOS
struct FallCorner { vec3 Position; };
const float FALL_GROUND = 1.0;
float SampleTerrainHeightMap(vec3 at) { return FALL_GROUND; }
float SampleTerrainHeightMap(vec3 at, bool coarse) { return FALL_GROUND; }
";
/// What the vertex shaders call. *at*: where the table of pieces has the corner; *normal*: turned with its piece.
const FALLS: &str = "
void fall_moves(inout vec3 at, vec3 normal);
bool falls(inout vec3 at, vec3 normal, vec3 rest) {
    int piece = int(a_shifts.z + 0.5);
    // The rows end with the last piece that falls.
    bool is_told = piece / 512 < textureSize(u_fall_pieces, 0).y;
    v_fall = g_fall = is_told
        ? int(texelFetch(u_fall_pieces, ivec2(piece % 512, piece / 512), 0).r + 0.5) : 0;
    v_fall_at = v_fall_way = vec3(0.0);
    if (g_fall == 0) return false;
    v_fall_at = fall_into(rest - fall_row(0).xyz);
    v_fall_way = fall_into(turned_back(normal));
    v_ghost = 0.0;              // so only the other passes leave it out
    vec3 where = fall_game(at);
    where.y += FALL_GROUND - fall_row(1).w;
    fall_moves(where, fall_game(normal));
    where.y -= FALL_GROUND - fall_row(1).w;
    at = fall_game(where);
    // The ground hides what is below it. There is none in the picture, so it is cut off there.
    gl_ClipDistance[7] = at.y - fall_row(1).w;
    return true;
}
";
const TURNED_BACK: &str = "vec3 turned_back(vec3 way) {
    return way + 2.0 * cross(g_turned.xyz, cross(g_turned.xyz, way) - g_turned.w * way);
}
";

/// Where colours are told.
const SEES: &str = "
uniform float u_fall_offset;
uniform sampler2D u_fall_small, u_fall_many;
";
/// What cuts holes, there and in the map of the sun.
const CUTS: &str = "
flat in int v_fall;
in vec3 v_fall_at;
in vec3 v_fall_way;
uniform sampler3D u_fall_cube;
#undef SAMPLETEXTURE3D
#undef SAMPLETEXTURE3D_UPSCALED
#undef SAMPLETEXTURE2D_UPSCALED
#undef cNoiseTex
#undef cNoiseTex2
#undef cNoiseTex3D
#define SAMPLETEXTURE3D(picture, way, at) texture(picture, at)
#define SAMPLETEXTURE3D_UPSCALED(picture, way, at) texture(picture, at)
#define SAMPLETEXTURE2D_UPSCALED(picture, way, at) texture(picture, at)
#define cNoiseTex u_fall_small
#define cNoiseTex2 u_fall_many
#define cNoiseTex3D u_fall_cube
#define fall_clip(x) if ((x) < 0.0) g_hole = true
struct FallSeen {
    vec3 PositionOS, ViewDirOS, NormalOS, NormalWS, WorldMtx0, WorldMtx1, WorldMtx2;
    vec2 TexCoord;
    int InstanceID;
};
#define VSOutCollapseInterior FallSeen
";
/// *diffuse*: the picture as this game reads it. Gives back the colour in light; *normal*: in the scene.
const COLORS: &str = "
vec3 fall_colors(vec4 diffuse, vec2 uv, vec3 to_eye, inout vec3 normal) {
    g_fall = v_fall;
    FallSeen in_;
    in_.PositionOS = v_fall_at;
    in_.NormalOS = normalize(v_fall_way);
    in_.ViewDirOS = -normalize(fall_into(to_eye));
    in_.NormalWS = normalize(fall_game(normal));
    in_.WorldMtx0 = fall_out(vec3(1.0, 0.0, 0.0));
    in_.WorldMtx1 = fall_out(vec3(0.0, 1.0, 0.0));
    in_.WorldMtx2 = fall_out(vec3(0.0, 0.0, 1.0));
    in_.TexCoord = uv;
    in_.InstanceID = 0;
    vec3 way = in_.NormalWS;
    vec3 own = u_fall_offset < 0.0 ? fall_rooms(in_, diffuse, way) : fall_walls(in_, diffuse, u_fall_offset);
    normal = normalize(fall_game(way));
    return own;
}
";
const NO_ROOMS: &str =
    "vec3 fall_rooms(FallSeen in_, vec4 diffuse, inout vec3 way) { return vec3(0.0); }\n";

/// The head and the end of the depth shader: what falls has its own holes, and asks for nothing else (`psCollapseShadow`).
const CASTS: &str = "void main() {
    if (v_fall != 0) {
        g_fall = v_fall;
        CollapseDissolve(0, v_fall_at);
        if (fall_hole) discard;
        return;
    }
";

/// The text of one game for its shaders.
#[derive(Clone, Debug, PartialEq)]
pub struct Texts {
    seen: [String; 2],
    /// None: it casts no shadow while it falls.
    casts: Option<[String; 2]>,
    /// The offset of each draw, in their order; below 0: the walls with their rooms, of which only the front is drawn.
    pub passes: Vec<f32>,
}

/// *text* with one blank between its words.
fn tidy(text: &str) -> String {
    let lines = text.lines().map(|own| own.split_whitespace().collect::<Vec<_>>().join(" "));
    lines.filter(|own| !own.is_empty()).collect::<Vec<_>>().join("\n")
}

/// The text of a function, or what stands in one.
struct Body(ShaderText);

impl Body {
    fn of(effect: &ShaderText, name: &str) -> Result<Self, String> {
        Ok(Self(ShaderText::of(name, &tidy(&effect.function(name)?))))
    }

    /// From *from* to *to*, with both.
    fn part(&self, from: &str, to: &str) -> Result<String, String> {
        self.0.passage(from, to)
    }

    /// The number, or whatever else, that *name* is set to.
    fn set(&self, name: &str) -> Result<String, String> {
        self.0.between(&format!("{name} = "), ';').map(str::to_owned)
    }
}

/// GLSL makes no numbers of a comparison, and no vector of a number; and holes are cut last, as everywhere here
/// (`g_hole` of scene.frag). Err: the one that is NOT FOUND.
fn as_glsl(text: &str, ways: &[(&str, &str)]) -> Result<String, String> {
    let mut text = tidy(text);
    for (from, to) in ways {
        if text.matches(from).count() != 1 {
            return Err(format!("{from} in {GHOST}"));
        }
        text = text.replace(from, to);
    }
    let text = text.replace("clip(", "fall_clip(").replace("discard;", "g_hole = true;");
    Ok(text.lines().map(spelled).collect::<Vec<_>>().join("\n") + "\n")
}

/// The offsets of the draws of `GhostCollapse`, as its technique calls the vertex shaders.
fn passes(effect: &ShaderText) -> Option<Vec<f32>> {
    let technique = effect.code().split_once("technique GhostCollapse\n")?.1;
    let technique = technique.split_once("\n}")?.0;
    let calls = technique.split("SetVertexShader(").skip(1);
    let one = |own: &str| {
        if own.starts_with("vsCollapseInterior(") {
            return Some(ROOMS);
        }
        let offset = own.strip_prefix("vsCollapseExplode(")?.split_once(')')?.0;
        if offset.is_empty() { Some(0.0) } else { offset.parse().ok() }
    };
    calls.map(one).collect::<Option<Vec<_>>>().filter(|own| !own.is_empty())
}

/// What gives back `Albedo`, and the two numbers of its surface.
fn surface(body: &Body, of: &str) -> Result<(String, String), String> {
    let (gloss, metallic) =
        (body.set(&format!("{of}.Gloss"))?, body.set(&format!("{of}.Metallic"))?);
    let color = tidy(&body.set("brdfInput.Albedo")?);
    Ok((color, format!("const vec2 FALL_SURFACE = vec2({gloss}, {metallic});\n")))
}

impl Texts {
    /// Err: what was NOT FOUND.
    pub fn read(game: &Game) -> Result<Self, String> {
        let (effect, basics) = (ShaderText::read(game, GHOST)?, ShaderText::read(game, BASICS)?);
        Self::of(game.which, &effect, &basics)
    }

    fn of(which: Which, effect: &ShaderText, basics: &ShaderText) -> Result<Self, String> {
        let passes =
            passes(effect).ok_or_else(|| format!("the draws of GhostCollapse in {GHOST}"))?;
        let own = |name: &str| effect.function(name);
        let mut shared = ASKS.to_owned();
        let names: &[&str] = match which {
            Which::Anno1800 => &["ToFloat3", "AbsPow", "GammaToLinear"],
            Which::Anno117 => &["ToFloat3", "AbsPow", "Pow2", "LinearStep"],
        };
        for name in names {
            // Numbers of half the size have functions of their own there.
            let all = basics.function(name)?;
            all.lines().filter(|own| !own.contains("half")).for_each(|own| {
                shared.push_str(&own.replace("const ", ""));
                shared.push('\n');
            });
        }
        let dissolves = as_glsl(&own("CollapseDissolve")?, &[])?;
        let walls = Body::of(effect, "psCollapseExplode")?;
        let diffuse = "diffuse.rgb = max(vec3(0, 0, 0), diffuse.rgb);";
        let (moves, sees, casts) = match which {
            Which::Anno1800 => {
                let bursts = Body::of(effect, "vsCollapseExplode")?;
                // Between them only what follows the ground, which is flat here.
                let last = "positionWS.y -= offset";
                let first = bursts.part("float terrainHeightBase", last)?;
                let first = format!("{first} {};", bursts.0.between(last, ';')?);
                let ends = bursts.part("float terrainHeight = ", "- beneathTerrain;")?;
                let animate = as_glsl(&own("CollapseAnimate")?, &[])?;
                let bursts = as_glsl(&format!("{first}\n{ends}"), &[])?;
                let moves = format!(
                    "{animate}{FALLS}void fall_moves(inout vec3 positionWS, vec3 normalWS) {{\n\
                     if (u_fall_offset < 0.0) {{\n\
                     CollapseAnimate(positionWS, 0, v_fall_at, mat4x3(0.0));\nreturn;\n}}\n\
                     int instanceID = 0;\nfloat offset = u_fall_offset;\n\
                     FallCorner in_ = FallCorner(v_fall_at);\n{bursts}}}\n"
                );
                let casts = format!(
                    "{animate}{FALLS}void fall_moves(inout vec3 positionWS, vec3 normalWS) {{\n\
                     CollapseAnimate(positionWS, 0, v_fall_at, mat4x3(0.0));\n}}\n"
                );
                (moves, Self::rooms(effect, &walls, diffuse)?, Some(casts))
            }
            Which::Anno117 => {
                let bursts = as_glsl(&own("CollapseExplodePosition")?, &[])?;
                let moves = format!(
                    "{bursts}{FALLS}void fall_moves(inout vec3 positionWS, vec3 normalWS) {{\n\
                     CollapseExplodePosition(positionWS, GetCurrGhostTime(0), v_fall_at, normalWS);\n}}\n"
                );
                let first = walls.part("float facadeNoiseMask", "float t = ")?;
                let first = first.strip_suffix("float t = ").unwrap_or(&first);
                let holes = "float noiseSample = CollapseDissolve(instanceID, in_.PositionOS.xyz);";
                let holes = walls.part("float noiseSample", ";").map(|_| holes)?;
                let last = walls.part("clip(diffuse.a", diffuse)?;
                let (color, surface) = surface(&walls, "brdfInput")?;
                let body = as_glsl(&format!("{first}\n{holes}\n{last}"), &[])?;
                let sees = format!(
                    "{surface}{NO_ROOMS}vec3 fall_walls(FallSeen in_, vec4 diffuse, float offset) {{\n\
                     int instanceID = in_.InstanceID;\n{body}return {color};\n}}\n"
                );
                (moves, sees, None)
            }
        };
        let moving = |text: &str| format!("{shared}{MOVES}{TURNED_BACK}{text}");
        let seen = format!("{shared}{SEES}{CUTS}{dissolves}{sees}{COLORS}");
        let casts = casts.map(|own| {
            // The text of what burns has a `g_hole` of its own in that shader.
            let cuts = format!("bool g_hole = false;\n{shared}{CUTS}{dissolves}")
                .replace("g_hole", "fall_hole");
            [moving(&own), cuts]
        });
        Ok(Self { seen: [moving(&moves), seen], casts, passes })
    }

    /// The walls of Anno 1800 with their rooms, and what bursts off them.
    fn rooms(effect: &ShaderText, walls: &Body, last: &str) -> Result<String, String> {
        let own = |name: &str, ways| as_glsl(&effect.function(name)?, ways);
        let meets = own("RayIntersectInteriorPlanes", &[])?;
        let inside = own(
            "CollapseInteriorMapping",
            &[
                (
                    "any(fract(posScaled) > recWallSize)",
                    "float(any(greaterThan(fract(posScaled), recWallSize)))",
                ),
                ("(viewDirOS > 0)", "vec3(greaterThan(viewDirOS, vec3(0.0)))"),
                ("if (!isWall)", "if (isWall == 0.0)"),
            ],
        )?;
        let noise = own("GetFacadeNoiseMask", &[])?;
        let body = Body::of(effect, "psCollapseInterior")?;
        let (color, own_surface) = surface(&body, "pbrInput")?;
        let end = "if (applyObjectColor)"; // white here (0x14106be28 hands over 0xFFFFFFFF)
        let rooms = body.part("clip(diffuse.a", end)?;
        let rooms = rooms.strip_suffix(end).unwrap_or(&rooms);
        let rooms = as_glsl(rooms, &[("albedo = wallColor;", "albedo = vec3(wallColor);")])?;
        let (burst, same) = surface(walls, "pbrInput")?;
        if same != own_surface {
            return Err(format!("one surface for all of GhostCollapse in {GHOST}"));
        }
        let first = walls.part("float facadeNoiseMask", "if (offset > 0)")?;
        let later = walls.part("if (offset > 0)", "}")?;
        let first = first.strip_suffix("if (offset > 0)").unwrap_or(&first);
        let last = walls.part("clip(diffuse.a", last)?;
        let bursts = as_glsl(&format!("{first}\n{later}\n{last}"), &[])?;
        Ok(format!(
            "{own_surface}{meets}{inside}{noise}\
             vec3 fall_rooms(FallSeen in_, vec4 diffuse, inout vec3 way) {{\n\
             int instanceID = in_.InstanceID;\n{rooms}way = normalWS;\nreturn {color};\n}}\n\
             vec3 fall_walls(FallSeen in_, vec4 diffuse, float offset) {{\n\
             int instanceID = in_.InstanceID;\n{bursts}return {burst};\n}}\n"
        ))
    }

    pub fn casts(&self) -> bool {
        self.casts.is_some()
    }

    /// The *vertex* shader of the scene for what falls: all the rest of the model is in one point and not drawn.
    pub fn seen_from(&self, vertex: &str) -> String {
        moved(vertex, &self.seen[0], "position = vec3(0.0);")
    }

    /// What belongs at `PLACE` of the scene shader.
    pub fn seen(&self) -> &str {
        &self.seen[1]
    }

    /// The shaders of the sun's map, vertex and fragment, for a model of which something falls.
    pub fn casting(&self, [vertex, fragment]: [&str; 2]) -> [String; 2] {
        let Some([moves, cuts]) = &self.casts else { return [vertex.into(), fragment.into()] };
        let fragment = fragment.replace("\r\n", "\n");
        [
            moved(vertex, moves, ""),
            fragment.replacen("void main() {\n", &format!("{cuts}{CASTS}"), 1),
        ]
    }
}

/// That vertex shader with *text* before its `main`; *or*: what is done with a corner that does not fall.
fn moved(vertex: &str, text: &str, or: &str) -> String {
    let vertex = vertex.replace("\r\n", "\n");
    let normal = if vertex.contains("vec2 influence(int k)") {
        // Of the picture or of the shadow.
        if vertex.contains("plant_wind(posed, v_normal)") { "v_normal" } else { "normal" }
    } else {
        "rest_normal"
    };
    let line = "vec3 position = on_ground(";
    let at = vertex.find(line).map(|own| own + vertex[own..].find('\n').map_or(0, |end| end + 1));
    let (before, behind) = vertex.split_at(at.unwrap_or(0));
    let calls = format!(
        "    if (!falls(position, turned_apart({normal}), position - v_apart)) {{ {or} }}\n"
    );
    format!("{before}{calls}{behind}").replacen(
        "void main() {\n",
        &format!("{text}void main() {{\n"),
        1,
    )
}

/// What falls now, on the card.
pub struct Falls {
    texts: Texts,
    /// `u_fall_pieces`, `u_fall_rows`, `u_fall_small`, `u_fall_many`, `u_fall_cube`.
    pictures: [u32; 5],
    now: Vec<Collapse>,
}

const NAMES: [&str; 5] =
    ["u_fall_pieces", "u_fall_rows", "u_fall_small", "u_fall_many", "u_fall_cube"];
/// Pieces in a row, as the table of pieces has them.
const IN_ROW: usize = 512;
const WIDE: usize = 3;

/// Three texels each: where it stands and its time; its sides and the ground; how it is turned.
fn rows(all: &[Collapse]) -> Vec<[f32; 4]> {
    let one = |own: &Collapse| {
        let [x, y, z, turn] = own.stands;
        let [wide, high, deep] = own.extents;
        [[x, y, z, own.time], [wide, high, deep, own.ground], [turn.sin(), turn.cos(), 0.0, 0.0]]
    };
    all.iter().flat_map(one).map(|own| own.map(|own| own as f32)).collect()
}

/// For each piece, from 1, which of *all* it falls with, from 1; whole rows.
fn pieces(all: &[Collapse]) -> Vec<f32> {
    let most =
        all.iter().filter_map(|own| own.pieces.last()).max().map_or(0, |own| *own as usize + 2);
    let mut found = vec![0.0; most.div_ceil(IN_ROW).max(1) * IN_ROW];
    for (number, own) in all.iter().enumerate() {
        own.pieces.iter().for_each(|&piece| found[piece as usize + 1] = (number + 1) as f32);
    }
    found
}

impl Falls {
    /// Err: a picture that the card does not take.
    pub fn new(gl: &Gl, texts: Texts, noise: &GhostNoise) -> Result<Self, String> {
        let mut textures = Textures::new(gl, None);
        let mut one = |own: &[u8]| textures.shipped(gl, own).ok_or("a picture of noise");
        let (small, many) = (one(&noise.small)?, one(&noise.many)?);
        let mut own = [0; 3];
        // SAFETY: `gl` holds the functions of the context that is current on this thread; `own` has
        // room for the three names; `cube` has checked that each level has side * side * side bytes,
        // which the driver copies before the call ends.
        {
            gl.makes_textures(&mut own);
            gl.glActiveTexture(TEXTURE0);
            for table in &own[..2] {
                gl.glBindTexture(TEXTURE_2D, *table);
                gl.glTexParameteri(TEXTURE_2D, TEXTURE_MIN_FILTER, NEAREST);
                gl.glTexParameteri(TEXTURE_2D, TEXTURE_MAG_FILTER, NEAREST);
            }
            gl.glBindTexture(TEXTURE_3D, own[2]);
            for (level, texels) in noise.cube.levels.iter().enumerate() {
                let side = (noise.cube.side >> level).max(1) as i32;
                let form = (RED, UNSIGNED_BYTE);
                gl.takes_deep(TEXTURE_3D, level as i32, R8, [side; 3], form, texels);
            }
            // cLinearWrapSampler
            let ends = [WRAP_S, WRAP_T, WRAP_R].map(|own| (own, REPEAT));
            let ways = [(TEXTURE_MIN_FILTER, LINEAR_MIPMAP_LINEAR), (TEXTURE_MAG_FILTER, LINEAR)];
            let last = [(MAX_LEVEL, noise.cube.levels.len() as i32 - 1)];
            for (what, value) in ends.into_iter().chain(ways).chain(last) {
                gl.glTexParameteri(TEXTURE_3D, what, value);
            }
            gl.glBindTexture(TEXTURE_3D, 0);
        }
        let pictures = [own[0], own[1], small, many, own[2]];
        Ok(Self { texts, pictures, now: Vec::new() })
    }

    pub fn texts(&self) -> &Texts {
        &self.texts
    }

    pub fn is_empty(&self) -> bool {
        self.now.is_empty()
    }

    /// *all* fall from now on. Whether anything differs.
    pub fn takes(&mut self, gl: &Gl, all: &[Collapse]) -> bool {
        if self.now == all {
            return false;
        }
        let same = |(a, b): (&Collapse, &Collapse)| a.pieces == b.pieces;
        let is_known = self.now.len() == all.len() && self.now.iter().zip(all).all(same);
        self.now = all.to_vec();
        if all.is_empty() {
            return true;
        }
        // SAFETY: the context is current on this thread; *data* points at *count* texels of that *form*
        // in a list that lives until the call is over, and no more than *count* are read.
        let fill = |texture: u32, inside: i32, form: u32, wide: usize, count: usize, data| unsafe {
            gl.glActiveTexture(TEXTURE0);
            gl.glBindTexture(TEXTURE_2D, texture);
            let (wide, high) = (wide as i32, (count / wide) as i32);
            (gl.glTexImage2D)(TEXTURE_2D, 0, inside, wide, high, 0, form, FLOAT, data);
            gl.glBindTexture(TEXTURE_2D, 0);
        };
        if !is_known {
            let own = pieces(all);
            fill(self.pictures[0], R32F, RED, IN_ROW, own.len(), own.as_ptr().cast());
        }
        let own = rows(all);
        fill(self.pictures[1], RGBA32F, RGBA, WIDE, own.len(), own.as_ptr().cast());
        true
    }

    pub fn bind(&self, gl: &Gl) {
        for (name, own) in NAMES.into_iter().zip(self.pictures) {
            let kind = if name == "u_fall_cube" { TEXTURE_3D } else { TEXTURE_2D };
            // SAFETY: the context is current on this thread; no call takes a pointer.
            gl.glActiveTexture(TEXTURE0 + usual::unit(name).unwrap_or(0));
            gl.glBindTexture(kind, own);
        }
    }

    pub fn forget(&self, gl: &Gl) {
        // SAFETY: the context is current on this thread; the pointer and the length are of one array.
        gl.deletes_textures(&self.pictures);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::versions::{
        DEPTH_FRAGMENT, DEPTH_VERTEX, SKINNED_DEPTH_VERTEX, SKINNED_VERTEX, VERTEX,
    };

    fn one(pieces: &[u32], time: f64) -> Collapse {
        let pieces = pieces.iter().copied().collect();
        Collapse {
            pieces,
            time,
            stands: [1.0, 2.0, 3.0, 0.0],
            extents: [4.0, 5.0, 6.0],
            ground: 0.5,
        }
    }

    #[test]
    fn each_piece_knows_with_what_it_falls() {
        let all = [one(&[0, 511], 0.25), one(&[3], 1.5)];
        let found = pieces(&all);
        assert_eq!(
            (found.len(), found[1], found[4], found[512], found[2]),
            (1024, 1.0, 2.0, 1.0, 0.0)
        );
        assert_eq!(
            rows(&all)[..3],
            [[1.0, 2.0, 3.0, 0.25], [4.0, 5.0, 6.0, 0.5], [0.0, 1.0, 0.0, 0.0]]
        );
        assert_eq!(pieces(&[]).len(), IN_ROW);
    }

    #[test]
    fn a_corner_falls_after_its_piece_has_moved_it() {
        for vertex in [VERTEX, SKINNED_VERTEX, DEPTH_VERTEX, SKINNED_DEPTH_VERTEX] {
            let own = moved(vertex, "TEXT\n", "nothing();");
            let place = |what: &str| own.find(what).unwrap_or_else(|| panic!("{what}"));
            assert!(place("TEXT\nvoid main() {") < place("vec3 position = on_ground("));
            assert!(
                place("vec3 position = on_ground(") < place("if (!falls(position, turned_apart(")
            );
            assert_eq!(own.matches("if (!falls(").count(), 1);
        }
        assert_eq!(DEPTH_FRAGMENT.replace("\r\n", "\n").matches("void main() {\n").count(), 1);
    }

    #[test]
    fn the_draws_are_those_of_the_technique() {
        let text = "technique GhostCollapse\n{\n\tpass p0\n\t{\n\t\tSetVertexShader(vsCollapseInterior());\n\t}\n\
                    \tpass p1\n\t{\n\t\tSetVertexShader(vsCollapseExplode(0.25));\n\t}\n}\n";
        assert_eq!(passes(&ShaderText::of("x", text)), Some(vec![ROOMS, 0.25]));
        let text = "technique GhostCollapse\n{\n\tSetVertexShader(vsCollapseExplode());\n}\n";
        assert_eq!(passes(&ShaderText::of("x", text)), Some(vec![0.0]));
        assert_eq!(passes(&ShaderText::of("x", "technique GhostCollapse\n{\n}\n")), None);
    }

    #[test]
    #[ignore = "needs the installed games: ANNO_1800, ANNO_117"]
    fn the_games_have_their_text() {
        for (name, many, casts) in [("ANNO_1800", 3, true), ("ANNO_117", 1, false)] {
            let game = Game::open(std::env::var_os(name).unwrap().as_ref()).unwrap();
            let own = Texts::read(&game).unwrap();
            assert_eq!((own.passes.len(), own.casts()), (many, casts), "{name}");
            if let Some(folder) = std::env::var_os("ANNO_INTO") {
                let into =
                    |what: &str| std::path::Path::new(&folder).join(format!("{name}.{what}"));
                std::fs::write(into("vert"), &own.seen[0]).unwrap();
                std::fs::write(into("frag"), &own.seen[1]).unwrap();
            }
            for text in own.seen.iter().chain(own.casts.iter().flatten()) {
                let left = ["float3", "lerp(", "frac(", "const float offset"];
                assert!(left.iter().all(|own| !text.contains(own)), "{name}");
            }
        }
    }
}
